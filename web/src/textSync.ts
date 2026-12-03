// One open text document: a Yjs replica and its line to the server.
//
// Edits apply to the replica at once. Local updates are merged for a moment
// and sent with a client id; each stays in `unacked` until the server says it
// is on disk, and is sent again after a reconnect. Yjs makes repeats and
// reordering harmless, so there is no rebasing here, unlike workbooks.

import * as Y from "yjs";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from "y-protocols/awareness";
import { apiUrl, credentials, type Status } from "./sync";
import type { Peer } from "./types";

/** Origin of changes that came from the server, so they are not sent back. */
export const REMOTE = "remote";
/** The Yjs field the editor binds to; the server reads the same one. */
export const FIELD = "default";

type Events = {
  status: () => void;
  peers: () => void;
  error: (message: string) => void;
  renamed: (name: string) => void;
};

interface Unacked {
  cid: string;
  u: string;
}

const toB64 = (u: Uint8Array) => {
  let s = "";
  for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode(...u.subarray(i, i + 0x8000));
  return btoa(s);
};
const fromB64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

export class TextSession {
  readonly doc = new Y.Doc();
  readonly awareness = new Awareness(this.doc);
  canWrite = true;
  /** True for writers too. */
  canComment = true;
  status: Status = "connecting";
  me: Peer | null = null;
  peers = new Map<string, Peer>();
  /** The highest revision this replica has seen. */
  rev = 0;
  readonly frozen: boolean;

  private ws: WebSocket | null = null;
  private closed = false;
  private retry = 0;
  private next = 0;
  private unacked = new Map<number, Unacked>();
  private batch: Uint8Array[] = [];
  private batchTimer: number | null = null;
  private awarenessTimer: number | null = null;
  /** Each peer's Yjs client id, so its cursor goes when it leaves. */
  private peerClient = new Map<string, number>();
  private listeners: { [K in keyof Events]: Set<Events[K]> } = { status: new Set(), peers: new Set(), error: new Set(), renamed: new Set() };
  private client = Math.random().toString(36).slice(2, 10);

  private constructor(readonly id: string, frozen: boolean) {
    this.frozen = frozen;
  }

  static async open(id: string): Promise<TextSession> {
    const s = new TextSession(id, false);
    await s.load(`/docs/${id}/snapshot`);
    s.doc.on("update", (u: Uint8Array, origin: unknown) => {
      if (origin !== REMOTE) s.queue(u);
    });
    s.awareness.on("update", ({ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] }, origin: unknown) => {
      if (origin === REMOTE) return;
      if ([...added, ...updated, ...removed].includes(s.doc.clientID)) s.sendAwareness();
    });
    window.addEventListener("beforeunload", s.warnUnsaved);
    s.connect();
    return s;
  }

  /** A read-only replica of the document as it was at `rev`. */
  static async at(id: string, rev: number): Promise<TextSession> {
    const s = new TextSession(id, true);
    await s.load(`/docs/${id}/versions/${rev}/snapshot`);
    s.canWrite = false;
    s.canComment = false;
    s.status = "online";
    return s;
  }

  /** Merges the server's state into the replica; nothing local is lost. */
  private async load(path: string) {
    const res = await fetch(apiUrl(path));
    if (!res.ok) throw new Error(res.status === 404 ? "Không tìm thấy tài liệu này." : `Không tải được tài liệu (${res.status}).`);
    const kind = res.headers.get("x-kind");
    if (kind && kind !== "text") throw new Error("Đây không phải tài liệu văn bản.");
    this.rev = Math.max(this.rev, Number(res.headers.get("x-rev") ?? 0));
    if (res.headers.get("x-can-write") === "false") this.canWrite = false;
    if (res.headers.get("x-access") === "read") this.canComment = false;
    Y.applyUpdate(this.doc, new Uint8Array(await res.arrayBuffer()), REMOTE);
  }

  on<K extends keyof Events>(event: K, fn: Events[K]): () => void {
    this.listeners[event].add(fn);
    return () => this.listeners[event].delete(fn);
  }

  private emit<K extends keyof Events>(event: K, ...args: Parameters<Events[K]>) {
    for (const fn of [...this.listeners[event]]) (fn as (...a: any[]) => void)(...args);
  }

  private setStatus(s: Status) {
    if (this.status !== s) {
      this.status = s;
      this.emit("status");
    }
  }

  /** Updates made here that the server has not confirmed. */
  get pending(): number {
    return this.unacked.size + (this.batch.length ? 1 : 0);
  }

  private warnUnsaved = (e: BeforeUnloadEvent) => {
    if (this.pending > 0) e.preventDefault();
  };

  // ---- the wire ----

  private connect() {
    if (this.closed || this.frozen) return;
    this.setStatus(this.retry === 0 ? "connecting" : "offline");
    const { token, user } = credentials();
    const q = new URLSearchParams({ since: String(this.rev) });
    if (token) q.set("token", token);
    else q.set("user", user);
    const proto = location.protocol === "https:" ? "wss" : "ws";
    const ws = new WebSocket(`${proto}://${location.host}/api/docs/${this.id}/ws?${q}`);
    this.ws = ws;
    ws.onmessage = (ev) => this.receive(String(ev.data));
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.dropPeers();
      this.setStatus("offline");
      if (!this.closed) setTimeout(() => this.connect(), Math.min(8000, 400 * 2 ** this.retry++));
    };
    ws.onerror = () => ws.close();
  }

  private receive(frame: string) {
    let msg: any;
    try {
      msg = JSON.parse(frame);
    } catch {
      return;
    }
    switch (msg.t) {
      case "welcome":
        this.me = msg.peer;
        if (msg.peer?.can_write === false) this.canWrite = false;
        if (msg.peer?.access === "read") this.canComment = false;
        this.dropPeers();
        for (const entry of msg.peers ?? []) {
          const p: Peer | undefined = entry?.peer;
          if (!p || p.id === msg.peer.id) continue;
          this.peers.set(p.id, p);
          if (entry.sel) this.applyPresence(p.id, entry.sel);
        }
        for (const op of msg.ops ?? []) this.applyRemote(op.u, op.rev);
        this.retry = 0;
        this.setStatus("online");
        this.emit("peers");
        // Everything not yet confirmed goes again; the server knows the ids.
        for (const [id, u] of this.unacked) this.ws?.send(JSON.stringify({ t: "update", id, cid: u.cid, u: u.u }));
        this.flush();
        this.sendAwareness();
        break;
      case "update":
        this.applyRemote(msg.u, msg.rev);
        break;
      case "ack":
        this.unacked.delete(msg.id);
        this.rev = Math.max(this.rev, msg.rev ?? 0);
        this.emit("status");
        break;
      case "reject":
        this.unacked.delete(msg.id);
        if (msg.detail === "you may only comment") {
          // This replica holds a change the server does not: start again from the server's.
          this.unacked.clear();
          window.alert("Thay đổi vừa rồi vượt quá quyền nhận xét. Trang sẽ được tải lại.");
          location.reload();
        } else if (msg.detail === "read-only") {
          this.canWrite = false;
          this.emit("error", "Bạn chỉ có quyền xem tài liệu này.");
        } else if (msg.reason === "storage") this.emit("error", "Máy chủ không lưu được thay đổi vừa rồi. Tải lại trang để tiếp tục.");
        else this.emit("error", `Thay đổi không áp dụng được: ${msg.detail ?? ""}`);
        this.emit("status");
        break;
      case "presence":
        this.applyPresence(msg.peer, msg.sel);
        break;
      case "peer":
        if (msg.event === "join") this.peers.set(msg.peer.id, msg.peer);
        else {
          const gone = typeof msg.peer === "string" ? msg.peer : msg.peer?.id;
          this.peers.delete(gone);
          const client = this.peerClient.get(gone);
          if (client != null) removeAwarenessStates(this.awareness, [client], REMOTE);
          this.peerClient.delete(gone);
        }
        this.emit("peers");
        break;
      case "renamed":
        this.emit("renamed", String(msg.name));
        break;
      case "reload":
        if (msg.reason === "not found") {
          this.close();
          this.setStatus("offline");
          this.emit("error", "Tài liệu này đã bị xoá.");
        } else if (msg.reason === "behind") {
          // Too far behind for the log: take the whole state, which merges.
          void this.load(`/docs/${this.id}/snapshot`).then(() => this.ws?.close(), (e) => this.emit("error", String(e.message ?? e)));
        } else this.ws?.close();
        break;
    }
  }

  private applyRemote(u: string, rev: number) {
    Y.applyUpdate(this.doc, fromB64(u), REMOTE);
    this.rev = Math.max(this.rev, rev ?? 0);
  }

  private queue(u: Uint8Array) {
    this.batch.push(u);
    this.emit("status");
    this.batchTimer ??= window.setTimeout(() => this.flush(), 40);
  }

  private flush() {
    if (this.batchTimer != null) {
      clearTimeout(this.batchTimer);
      this.batchTimer = null;
    }
    if (this.batch.length === 0) return;
    const u = this.batch.length === 1 ? this.batch[0] : Y.mergeUpdates(this.batch);
    this.batch = [];
    const id = ++this.next;
    const entry = { cid: `${this.client}-${id}`, u: toB64(u) };
    this.unacked.set(id, entry);
    if (this.ws?.readyState === WebSocket.OPEN && this.status === "online") this.ws.send(JSON.stringify({ t: "update", id, ...entry }));
  }

  // ---- cursors ----

  private sendAwareness() {
    this.awarenessTimer ??= window.setTimeout(() => {
      this.awarenessTimer = null;
      if (this.ws?.readyState !== WebSocket.OPEN || !this.awareness.getLocalState()) return;
      const aw = toB64(encodeAwarenessUpdate(this.awareness, [this.doc.clientID]));
      this.ws.send(JSON.stringify({ t: "presence", sel: { client: this.doc.clientID, aw } }));
    }, 60);
  }

  private applyPresence(peer: string, sel: any) {
    if (!sel?.aw) return;
    if (typeof sel.client === "number") this.peerClient.set(peer, sel.client);
    try {
      applyAwarenessUpdate(this.awareness, fromB64(sel.aw), REMOTE);
    } catch {
      /* a malformed cursor is only a cursor */
    }
  }

  private dropPeers() {
    const clients = [...this.awareness.getStates().keys()].filter((c) => c !== this.doc.clientID);
    if (clients.length) removeAwarenessStates(this.awareness, clients, REMOTE);
    this.peers.clear();
    this.peerClient.clear();
    this.emit("peers");
  }

  close() {
    this.closed = true;
    this.flush();
    window.removeEventListener("beforeunload", this.warnUnsaved);
    const ws = this.ws;
    this.ws = null;
    ws?.close();
    this.awareness.destroy();
  }
}

/** Uploads an image into the document; returns the `src` its node keeps. */
export async function uploadImage(id: string, file: Blob): Promise<string> {
  const res = await fetch(apiUrl(`/docs/${id}/assets`), { method: "POST", body: file });
  const body = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(body.error ?? `Không tải ảnh lên được (${res.status}).`);
  return body.src;
}

/** The address an image `src` is shown from: stored images need credentials. */
export function imageUrl(id: string, src: string): string {
  return src.startsWith("asset:") ? apiUrl(`/docs/${id}/assets/${src.slice(6)}`) : src;
}
