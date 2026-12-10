// One open text document: a Yjs replica and its line to the server.
//
// Edits apply to the replica at once. Local updates are merged for a moment
// and sent with a client id; each stays in `unacked` until the server says it
// is on disk, and is sent again after a reconnect. Yjs makes repeats and
// reordering harmless, so there is no rebasing here, unlike workbooks.

import { t } from "./i18n";
import * as Y from "yjs";
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from "y-protocols/awareness";
import { Connection, mayStill, type Status } from "./connection";
import { apiFetch, apiUrl, socketUrl } from "./sync";
import { forget, orphans, Outbox } from "./outbox";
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

/** What a text tab keeps of its unconfirmed updates. */
interface TextBox {
  updates: Unacked[];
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
  /** What the server allows. */
  granted = true;
  /** The viewer chose to only read, though they may write. */
  viewing = false;
  get canWrite(): boolean {
    return this.granted && !this.viewing;
  }
  set canWrite(may: boolean) {
    this.granted = may;
  }
  setViewing(on: boolean) {
    if (this.viewing === on) return;
    this.viewing = on;
    this.emit("status");
  }
  /** True for writers too. */
  canComment = true;
  /** The highest revision this replica has seen. */
  rev = 0;
  readonly frozen: boolean;

  private line: Connection;
  private next = 0;
  private unacked = new Map<number, Unacked>();
  private batch: Uint8Array[] = [];
  private batchTimer: number | null = null;
  private awarenessTimer: number | null = null;
  /** Each peer's Yjs client id, so its cursor goes when it leaves. */
  private peerClient = new Map<string, number>();
  private listeners: { [K in keyof Events]: Set<Events[K]> } = { status: new Set(), peers: new Set(), error: new Set(), renamed: new Set() };
  private client = Math.random().toString(36).slice(2, 10);
  private outbox: Outbox<TextBox> | null = null;
  private storageRetry = 0;

  private constructor(readonly id: string, frozen: boolean) {
    this.frozen = frozen;
    this.line = new Connection({
      url: () => socketUrl(this.id, this.rev),
      status: () => this.emit("status"),
      welcome: (msg) => {
        ({ write: this.canWrite, comment: this.canComment } = mayStill({ write: this.canWrite, comment: this.canComment }, msg.peer));
        this.dropCursors();
        for (const op of msg.ops ?? []) this.applyRemote(op.u, op.rev);
        // Everything not yet confirmed goes again; the server knows the ids.
        for (const [id, u] of this.unacked) this.line.send(JSON.stringify({ t: "update", id, cid: u.cid, u: u.u }));
        this.flush();
        this.sendAwareness();
      },
      message: (msg) => this.receive(msg),
      peers: () => this.emit("peers"),
      presence: (peer, sel) => this.applyPresence(peer, sel),
      left: (peer) => {
        const client = this.peerClient.get(peer);
        if (client != null) removeAwarenessStates(this.awareness, [client], REMOTE);
        this.peerClient.delete(peer);
      },
      disconnected: () => this.dropCursors(),
      // Taking the whole state merges, so nothing local is lost.
      resync: () => void this.load(`/docs/${this.id}/snapshot`).then(() => this.line.restart(), (e) => this.emit("error", String(e.message ?? e))),
      gone: () => {
        this.close();
        this.emit("error", t("Tài liệu này đã bị xoá."));
      },
    });
  }

  get status(): Status {
    // A frozen replica has no line to wait for.
    return this.frozen ? "online" : this.line.status;
  }
  get me(): Peer | null {
    return this.line.me;
  }
  get peers(): Map<string, Peer> {
    return this.line.peers;
  }

  /** Where that person's cursor is, as their editor last said; null if it has not. */
  cursorOf(peer: string): unknown {
    const client = this.peerClient.get(peer);
    return (client == null ? null : this.awareness.getStates().get(client)?.cursor?.head) ?? null;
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
    s.outbox = new Outbox<TextBox>(id, s.client, () => s.flush());
    const taken = await s.adopt();
    s.line.connect();
    if (taken) setTimeout(() => s.emit("error", t("Đã khôi phục {} thay đổi chưa kịp gửi từ lần mở trước.", taken)), 500);
    return s;
  }

  /** A read-only replica of the document as it was at `rev`. */
  static async at(id: string, rev: number): Promise<TextSession> {
    const s = new TextSession(id, true);
    await s.load(`/docs/${id}/versions/${rev}/snapshot`);
    s.canWrite = false;
    s.canComment = false;
    return s;
  }

  /** Takes over the updates of tabs that closed before the server confirmed
   * them. Yjs merges repeats, and the server knows their ids. */
  private async adopt(): Promise<number> {
    let taken = 0;
    for (const o of await orphans<TextBox>(this.id).catch(() => [])) {
      for (const u of o.data?.updates ?? []) {
        try {
          Y.applyUpdate(this.doc, fromB64(u.u), REMOTE);
        } catch {
          continue;
        }
        this.unacked.set(++this.next, u);
        taken++;
      }
      this.persist();
      if (!this.outbox?.failed) forget(o.key);
    }
    return taken;
  }

  private persist() {
    this.outbox?.save(this.unacked.size ? { updates: [...this.unacked.values()] } : null);
  }

  /** Merges the server's state into the replica; nothing local is lost. */
  private async load(path: string) {
    const res = await apiFetch(path);
    if (!res.ok) throw new Error(res.status === 404 ? t("Không tìm thấy tài liệu này.") : t("Không tải được tài liệu ({}).", res.status));
    const kind = res.headers.get("x-kind");
    if (kind && kind !== "text") throw new Error(t("Đây không phải tài liệu văn bản."));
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

  /** Updates made here that the server has not confirmed. */
  get pending(): number {
    return this.unacked.size + (this.batch.length ? 1 : 0);
  }

  private warnUnsaved = (e: BeforeUnloadEvent) => {
    if (this.pending > 0) e.preventDefault();
  };

  // ---- the wire ----

  private receive(msg: any) {
    switch (msg.t) {
      case "update":
        this.applyRemote(msg.u, msg.rev);
        break;
      case "ack":
        this.unacked.delete(msg.id);
        this.storageRetry = 0;
        this.persist();
        this.rev = Math.max(this.rev, msg.rev ?? 0);
        this.emit("status");
        break;
      case "reject":
        if (msg.reason === "storage") {
          // Nothing was written; it stays to be sent again.
          this.storageFailed();
          break;
        }
        this.unacked.delete(msg.id);
        this.persist();
        if (msg.reason === "comment-only") {
          // This replica holds a change the server does not: start again from the server's.
          this.unacked.clear();
          this.persist();
          window.alert(t("Thay đổi vừa rồi vượt quá quyền nhận xét. Trang sẽ được tải lại."));
          location.reload();
        } else if (msg.reason === "read-only") {
          this.canWrite = false;
          this.emit("error", t("Bạn chỉ có quyền xem tài liệu này."));
        } else this.emit("error", t("Thay đổi không áp dụng được: {}", msg.detail ?? ""));
        this.emit("status");
        break;
      case "renamed":
        this.emit("renamed", String(msg.name));
        break;
    }
  }

  private storageFailed() {
    if (this.storageRetry === 0) this.emit("error", t("Máy chủ chưa lưu được thay đổi; sẽ thử lại."));
    const wait = Math.min(30_000, 1000 * 2 ** this.storageRetry++);
    this.emit("status");
    // Reconnecting sends every unconfirmed update again.
    setTimeout(() => {
      if (!this.line.isClosed) this.line.restart();
    }, wait);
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
    this.persist();
    if (this.status === "online") this.line.send(JSON.stringify({ t: "update", id, ...entry }));
  }

  // ---- cursors ----

  private sendAwareness() {
    this.awarenessTimer ??= window.setTimeout(() => {
      this.awarenessTimer = null;
      if (!this.awareness.getLocalState()) return;
      const aw = toB64(encodeAwarenessUpdate(this.awareness, [this.doc.clientID]));
      this.line.send(JSON.stringify({ t: "presence", sel: { client: this.doc.clientID, aw } }));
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

  private dropCursors() {
    const clients = [...this.awareness.getStates().keys()].filter((c) => c !== this.doc.clientID);
    if (clients.length) removeAwarenessStates(this.awareness, clients, REMOTE);
    this.peerClient.clear();
  }

  close() {
    this.flush();
    window.removeEventListener("beforeunload", this.warnUnsaved);
    this.outbox?.close();
    this.line.close();
    this.awareness.destroy();
  }
}

/** Uploads an image into the document; returns the `src` its node keeps. */
export async function uploadImage(id: string, file: Blob): Promise<string> {
  const res = await apiFetch(`/docs/${id}/assets`, { method: "POST", body: file });
  const body = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(body.error ?? t("Không tải ảnh lên được ({}).", res.status));
  return body.src;
}

/** The address an image `src` is shown from: stored images need credentials. */
export function imageUrl(id: string, src: string): string {
  return src.startsWith("asset:") ? apiUrl(`/docs/${id}/assets/${src.slice(6)}`) : src;
}
