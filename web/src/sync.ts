// One open workbook: the replica (WebAssembly) and its line to the server.
//
// Edits apply to the replica at once and are sent one transaction at a time;
// the replica itself reconciles them with what other people and agents did.

import init, { Workbook } from "./wasm/pp_office";
import type { CellInfo, Extra, Layout, Op, Peer, PeerSel, SheetInfo, Viewport } from "./types";

let wasmReady: Promise<unknown> | null = null;
function loadWasm() {
  wasmReady ??= init();
  return wasmReady;
}

/** Credentials and identity come from the page's address: `?token=…` from a host app. */
export function credentials(): { token: string | null; user: string } {
  const q = new URLSearchParams(location.search);
  let user = q.get("user") ?? "";
  if (!user) {
    try {
      user = localStorage.getItem("pp-office-user") ?? "";
      if (!user) {
        user = `Khách ${Math.floor(100 + Math.random() * 900)}`;
        localStorage.setItem("pp-office-user", user);
      }
    } catch {
      user = "Khách";
    }
  }
  return { token: q.get("token"), user };
}

export function apiUrl(path: string, extra: Record<string, string> = {}): string {
  const { token, user } = credentials();
  const q = new URLSearchParams(extra);
  if (token) q.set("token", token);
  else q.set("user", user);
  return `/api${path}?${q}`;
}

export async function api<T = any>(path: string, init?: RequestInit, extra?: Record<string, string>): Promise<T> {
  const res = await fetch(apiUrl(path, extra), init);
  if (!res.ok) {
    let message = `${res.status}`;
    try {
      const body = await res.json();
      message = body.error ?? message;
    } catch {
      /* not json */
    }
    throw new Error(message);
  }
  return res.json();
}

export type Status = "connecting" | "online" | "offline";

type Events = {
  change: () => void;
  status: () => void;
  peers: () => void;
  error: (message: string) => void;
  reloaded: () => void;
  /** Somebody else inserted or removed rows or columns. */
  shift: (shifts: Shift[]) => void;
};

export interface Shift {
  sheet: number;
  axis: "rows" | "cols";
  at: number;
  /** Positive: inserted before `at`. Negative: that many removed from `at`. */
  n: number;
}

export class Session {
  wb!: Workbook;
  canWrite = true;
  /** True for writers too. */
  canComment = true;
  status: Status = "connecting";
  /** Bumped on every change to the replica; readers cache against it. */
  version = 0;
  me: Peer | null = null;
  peers = new Map<string, Peer>();
  presence = new Map<string, PeerSel>();
  /** True when this replica shows an old revision and takes no edits. */
  readonly frozen: boolean;

  private ws: WebSocket | null = null;
  private closed = false;
  private retry = 0;
  /** Names this replica in the ids of its transactions; a fresh replica gets a fresh one, so ids are never reused. */
  private client = Math.random().toString(36).slice(2, 10);
  private listeners: { [K in keyof Events]: Set<Events[K]> } = {
    change: new Set(),
    status: new Set(),
    peers: new Set(),
    error: new Set(),
    reloaded: new Set(),
    shift: new Set(),
  };
  private cache = new Map<string, { version: number; value: any }>();
  private lastSel: PeerSel | null = null;
  private presenceTimer: number | null = null;

  private constructor(readonly id: string, frozen: boolean) {
    this.frozen = frozen;
  }

  static async open(id: string): Promise<Session> {
    const s = new Session(id, false);
    await loadWasm();
    await s.load();
    s.connect();
    return s;
  }

  /** A read-only replica of the workbook as it was at `rev`. */
  static async at(id: string, rev: number): Promise<Session> {
    const s = new Session(id, true);
    await loadWasm();
    const res = await fetch(apiUrl(`/docs/${id}/versions/${rev}/snapshot`));
    if (!res.ok) throw new Error(`không tải được phiên bản ${rev}`);
    s.wb = new Workbook(new Uint8Array(await res.arrayBuffer()), rev, s.client);
    s.canWrite = false;
    s.canComment = false;
    s.status = "online";
    return s;
  }

  /**
   * Loads the workbook from the server's snapshot. Edits of the replica being
   * replaced that the server never confirmed are applied again to the new one.
   */
  private async load(): Promise<number> {
    const res = await fetch(apiUrl(`/docs/${this.id}/snapshot`));
    if (!res.ok) {
      throw new Error(res.status === 404 ? "Không tìm thấy bảng tính này." : `Không tải được bảng tính (${res.status}).`);
    }
    const rev = Number(res.headers.get("x-rev") ?? 0);
    this.canWrite = res.headers.get("x-can-write") !== "false";
    this.canComment = res.headers.get("x-access") !== "read";
    const bytes = new Uint8Array(await res.arrayBuffer());
    const old = this.wb as Workbook | undefined;
    let rescued: unknown[] = [];
    try {
      rescued = old ? JSON.parse(old.pendingOps()) : [];
    } catch {
      /* nothing to rescue */
    }
    this.client = Math.random().toString(36).slice(2, 10);
    this.wb = new Workbook(bytes, rev, this.client);
    old?.free();
    let lost = 0;
    for (const tx of rescued) {
      try {
        this.wb.local(JSON.stringify(tx));
      } catch {
        lost++;
      }
    }
    this.bump();
    return lost;
  }

  on<K extends keyof Events>(event: K, fn: Events[K]): () => void {
    this.listeners[event].add(fn);
    return () => this.listeners[event].delete(fn);
  }

  private emit<K extends keyof Events>(event: K, ...args: Parameters<Events[K]>) {
    for (const fn of [...this.listeners[event]]) (fn as (...a: any[]) => void)(...args);
  }

  private bump() {
    this.version++;
    this.emit("change");
  }

  private setStatus(s: Status) {
    if (this.status !== s) {
      this.status = s;
      this.emit("status");
    }
  }

  // ---- the wire ----

  private connect() {
    if (this.closed || this.frozen) return;
    this.setStatus(this.retry === 0 ? "connecting" : "offline");
    const { token, user } = credentials();
    const q = new URLSearchParams({ since: String(this.wb.rev()) });
    if (token) q.set("token", token);
    else q.set("user", user);
    const proto = location.protocol === "https:" ? "wss" : "ws";
    const ws = new WebSocket(`${proto}://${location.host}/api/docs/${this.id}/ws?${q}`);
    this.ws = ws;
    ws.onmessage = (ev) => this.receive(String(ev.data));
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.wb.connectionReset();
      this.peers.clear();
      this.presence.clear();
      this.emit("peers");
      this.setStatus("offline");
      if (!this.closed) {
        const wait = Math.min(8000, 400 * 2 ** this.retry++);
        setTimeout(() => this.connect(), wait);
      }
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
        this.canWrite = this.canWrite && msg.peer?.can_write !== false;
        this.canComment = this.canComment && msg.peer?.access !== "read";
        this.peers.clear();
        this.presence.clear();
        for (const entry of msg.peers ?? []) {
          const p: Peer | undefined = entry?.peer;
          if (!p || p.id === msg.peer.id) continue;
          this.peers.set(p.id, p);
          if (entry.sel) this.presence.set(p.id, entry.sel);
        }
        this.retry = 0;
        this.emit("peers");
        this.setStatus("online");
        this.feed(frame);
        if (this.lastSel) this.sendPresenceNow();
        break;
      case "op":
      case "ack":
        this.feed(frame);
        break;
      case "reject":
        this.feed(frame);
        if (msg.reason !== "stale") this.emit("error", rejectText(msg));
        break;
      case "presence":
        if (msg.sel) this.presence.set(msg.peer, msg.sel);
        else this.presence.delete(msg.peer);
        this.emit("peers");
        break;
      case "peer":
        if (msg.event === "join") this.peers.set(msg.peer.id, msg.peer);
        else {
          // A leave names the peer by its id alone.
          const gone = typeof msg.peer === "string" ? msg.peer : msg.peer?.id;
          this.peers.delete(gone);
          this.presence.delete(gone);
        }
        this.emit("peers");
        break;
      case "reload":
        // The room was closed (the server is stopping, or nobody was in it):
        // this replica is still good, it only has to listen again.
        if (/closed|shutting down|unavailable/.test(String(msg.reason))) this.ws?.close();
        else if (msg.reason === "not found") {
          this.closed = true;
          this.ws?.close();
          this.setStatus("offline");
          this.emit("error", "Bảng tính này đã bị xoá.");
        } else void this.resync();
        break;
    }
  }

  private feed(frame: string) {
    const out = JSON.parse(this.wb.receive(frame));
    if (out.resync) {
      void this.resync();
      return;
    }
    if (out.shifts?.length) this.emit("shift", out.shifts);
    if (out.changed) this.bump();
    else this.emit("status");
    this.pump();
  }

  private pump() {
    const ws = this.ws;
    if (!ws || ws.readyState !== WebSocket.OPEN || this.status !== "online") return;
    const frame = this.wb.nextToSend();
    if (frame) ws.send(frame);
  }

  private resyncing = false;
  /** The replica can no longer follow the server: start again from its snapshot. */
  private async resync() {
    if (this.resyncing) return;
    this.resyncing = true;
    const ws = this.ws;
    this.ws = null;
    ws?.close();
    this.wb.connectionReset();
    this.setStatus("offline");
    for (let attempt = 0; !this.closed; attempt++) {
      try {
        const lost = await this.load();
        if (lost > 0) this.emit("error", `${lost} thay đổi chưa gửi không áp dụng lại được sau khi tải lại bảng tính.`);
        this.emit("reloaded");
        this.retry = 0;
        this.resyncing = false;
        this.connect();
        return;
      } catch (e) {
        if (attempt === 0) this.emit("error", String((e as Error).message ?? e));
        await new Promise((r) => setTimeout(r, Math.min(8000, 500 * 2 ** attempt)));
      }
    }
    this.resyncing = false;
  }

  close() {
    this.closed = true;
    this.ws?.close();
    this.ws = null;
  }

  // ---- editing ----

  /** Applies an edit made here. Returns false (and reports why) if it was refused. */
  apply(ops: Op[]): boolean {
    if (ops.length === 0) return true;
    const commenting = this.canComment && ops.every((o) => o.t === "extra" && o.kind === "comment" && o.value != null);
    if (!this.canWrite && !commenting) {
      this.emit("error", this.canComment ? "Bạn chỉ có quyền nhận xét bảng tính này." : "Bạn chỉ có quyền xem bảng tính này.");
      return false;
    }
    try {
      this.wb.local(JSON.stringify(ops));
    } catch (e) {
      this.emit("error", String((e as Error).message ?? e));
      return false;
    }
    this.bump();
    this.pump();
    return true;
  }

  undo() {
    if (!this.canWrite) return;
    try {
      if (this.wb.undo()) {
        this.bump();
        this.pump();
      }
    } catch (e) {
      this.emit("error", String((e as Error).message ?? e));
    }
  }

  redo() {
    if (!this.canWrite) return;
    try {
      if (this.wb.redo()) {
        this.bump();
        this.pump();
      }
    } catch (e) {
      this.emit("error", String((e as Error).message ?? e));
    }
  }

  get pending(): number {
    return this.wb.pending();
  }

  // ---- presence ----

  setSelection(sel: PeerSel) {
    this.lastSel = sel;
    if (this.presenceTimer == null) {
      this.presenceTimer = window.setTimeout(() => {
        this.presenceTimer = null;
        this.sendPresenceNow();
      }, 80);
    }
  }

  private sendPresenceNow() {
    if (this.ws?.readyState === WebSocket.OPEN && this.lastSel) {
      this.ws.send(JSON.stringify({ t: "presence", sel: this.lastSel }));
    }
  }

  // ---- reading (parsed and cached until the next change) ----

  private read<T>(key: string, make: () => string): T {
    const hit = this.cache.get(key);
    if (hit && hit.version === this.version) return hit.value;
    const value = JSON.parse(make());
    if (this.cache.size > 200) this.cache.clear();
    this.cache.set(key, { version: this.version, value });
    return value;
  }

  info(): { name: string; sheets: SheetInfo[] } {
    return this.read("sheets", () => this.wb.sheets());
  }

  sheets(): SheetInfo[] {
    return this.info().sheets;
  }

  sheet(id: number): SheetInfo | undefined {
    return this.sheets().find((s) => s.id === id);
  }

  layout(sheet: number): Layout | null {
    return this.read(`layout:${sheet}`, () => this.wb.layout(sheet));
  }

  viewport(sheet: number, r1: number, c1: number, r2: number, c2: number): Viewport | null {
    return this.read(`vp:${sheet}:${r1}:${c1}:${r2}:${c2}`, () => this.wb.viewport(sheet, r1, c1, r2, c2));
  }

  cell(sheet: number, row: number, col: number): CellInfo {
    return this.read(`cell:${sheet}:${row}:${col}`, () => this.wb.cell(sheet, row, col));
  }

  extras(): Extra[] {
    return this.read("extras", () => this.wb.extras());
  }

  extrasOf(sheet: number, kind: string): Extra[] {
    return this.extras().filter((e) => e.sheet === sheet && e.kind === kind);
  }

  names(): { name: string; scope: number | null; formula: string }[] {
    return this.read("names", () => this.wb.names());
  }

  cf(sheet: number): { index: number; range: string; rule: any; priority: number; format: any }[] {
    return this.read(`cf:${sheet}`, () => this.wb.cf(sheet)) ?? [];
  }

  range(sheet: number, r1: number, c1: number, r2: number, c2: number, formatted = false): { values: any[][]; formulas: Record<string, string>; text?: string[][] } {
    return JSON.parse(this.wb.range(sheet, r1, c1, r2, c2, formatted));
  }

  stats(sheet: number, r1: number, c1: number, r2: number, c2: number): { count: number; numbers: number; sum?: number; avg?: number; min?: number; max?: number } {
    return JSON.parse(this.wb.stats(sheet, r1, c1, r2, c2));
  }
}

function rejectText(msg: any): string {
  if (msg.reason === "invalid") return `Thay đổi không áp dụng được: ${msg.detail ?? ""}`;
  if (msg.reason === "comment-only") return "Bạn chỉ có quyền nhận xét bảng tính này.";
  if (msg.reason === "read-only") return "Bạn chỉ có quyền xem bảng tính này.";
  if (msg.reason === "storage") return "Máy chủ không lưu được thay đổi vừa rồi.";
  return String(msg.detail ?? msg.reason);
}

export function newId(): string {
  return Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4);
}
