// One open workbook: the replica (WebAssembly) and its line to the server.
//
// Edits apply to the replica at once and are sent one transaction at a time;
// the replica itself reconciles them with what other people and agents did.

import { t } from "./i18n";
import init, { Workbook } from "./wasm/pp_office";
import { Connection, mayStill, type Status } from "./connection";
import { forget, orphans, Outbox } from "./outbox";
import type { CellInfo, Extra, Layout, Op, Peer, PeerSel, SheetInfo, Viewport } from "./types";

let wasmReady: Promise<unknown> | null = null;
function loadWasm() {
  wasmReady ??= init();
  return wasmReady;
}

/** A token the embedding page handed over (`embed.ts`); it wins over the address. */
let handed: string | null = null;
export function setToken(token: string) {
  handed = token;
}

/** Credentials and identity: from the embedding page, else the page's address. */
export function credentials(): { token: string | null; user: string } {
  const q = new URLSearchParams(location.search);
  let user = q.get("user") ?? "";
  if (!user) {
    try {
      user = localStorage.getItem("pp-office-user") ?? "";
      if (!user) {
        user = t("Khách {}", Math.floor(100 + Math.random() * 900));
        localStorage.setItem("pp-office-user", user);
      }
    } catch {
      user = t("Khách");
    }
  }
  return { token: handed ?? q.get("token"), user };
}

/** `fetch` of the API with the token in a header, not in the address. */
export function apiFetch(path: string, init: RequestInit = {}, extra: Record<string, string> = {}): Promise<Response> {
  const { token, user } = credentials();
  const q = new URLSearchParams(extra);
  const headers = new Headers(init.headers);
  if (token) headers.set("authorization", `Bearer ${token}`);
  else q.set("user", user);
  return fetch(`/api${path}?${q}`, { ...init, headers });
}

/** For what the browser loads by itself (images, downloads), which can only
 * carry the token in the address. */
export function apiUrl(path: string, extra: Record<string, string> = {}): string {
  const { token, user } = credentials();
  const q = new URLSearchParams(extra);
  if (token) q.set("token", token);
  else q.set("user", user);
  return `/api${path}?${q}`;
}

/** The address of a document's room, catching up from revision `since`. */
export function socketUrl(id: string, since: number): string {
  const { token, user } = credentials();
  const q = new URLSearchParams({ since: String(since) });
  if (!token) q.set("user", user);
  const proto = location.protocol === "https:" ? "wss" : "ws";
  return `${proto}://${location.host}/api/docs/${id}/ws?${q}`;
}

/** The token goes with the socket as a subprotocol. */
export function socketProtocols(): string[] {
  const { token } = credentials();
  return token ? ["pp-office", `bearer.${token}`] : [];
}

export async function api<T = any>(path: string, init?: RequestInit, extra?: Record<string, string>): Promise<T> {
  const res = await apiFetch(path, init, extra);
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

export type { Status };

type Events = {
  change: () => void;
  status: () => void;
  peers: () => void;
  error: (message: string) => void;
  reloaded: () => void;
  /** Somebody else inserted or removed rows or columns. */
  shift: (shifts: Shift[]) => void;
};

/** What a workbook tab keeps of its unconfirmed edits: they apply on top of
 * the workbook at `rev`, and edits made after them get ids from `next`. */
interface SheetBox {
  rev: number;
  next: number;
  entries: { id: number; tx: unknown }[];
}

export interface Shift {
  sheet: number;
  axis: "rows" | "cols";
  at: number;
  /** Positive: inserted before `at`. Negative: that many removed from `at`. */
  n: number;
  /** A move: the `n` from `at` went before what was index `to`. */
  to?: number | null;
}

export class Session {
  wb!: Workbook;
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
  /** Bumped on every change to the replica; readers cache against it. */
  version = 0;
  presence = new Map<string, PeerSel>();
  /** True when this replica shows an old revision and takes no edits. */
  readonly frozen: boolean;

  private line: Connection;
  /** Names this replica in the ids of its transactions (`client:id`). It
   * stays when the workbook is loaded again, and so do the ids: an edit sent
   * twice has one id, and the server applies it once. */
  private client = Math.random().toString(36).slice(2, 10);
  private outbox: Outbox<SheetBox> | null = null;
  private boxed = false;
  private storageRetry = 0;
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
    this.line = new Connection({
      url: () => socketUrl(this.id, this.wb.rev()),
      status: () => this.emit("status"),
      welcome: (msg, _others, frame) => {
        ({ write: this.canWrite, comment: this.canComment } = mayStill({ write: this.canWrite, comment: this.canComment }, msg.peer));
        this.presence.clear();
        this.feed(frame);
        if (this.lastSel) this.sendPresenceNow();
      },
      message: (msg, frame) => {
        if (msg.t !== "op" && msg.t !== "ack" && msg.t !== "reject") return;
        if (msg.t === "reject" && msg.reason === "storage") return this.storageFailed();
        if (msg.t === "ack") this.storageRetry = 0;
        this.feed(frame);
        if (msg.t === "reject" && msg.reason !== "stale" && msg.reason !== "duplicate") this.emit("error", rejectText(msg));
      },
      peers: () => this.emit("peers"),
      presence: (peer, sel) => {
        if (sel) this.presence.set(peer, sel);
        else this.presence.delete(peer);
        this.emit("peers");
      },
      left: (peer) => void this.presence.delete(peer),
      disconnected: () => {
        this.wb.connectionReset();
        this.presence.clear();
      },
      resync: () => void this.resync(),
      gone: () => this.emit("error", t("Bảng tính này đã bị xoá.")),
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

  static async open(id: string): Promise<Session> {
    await loadWasm();
    const recovered = await recover(id);
    const s = new Session(id, false);
    await s.load();
    s.keep();
    s.line.connect();
    if (recovered.sent) s.later(t("Đã lưu {} thay đổi chưa kịp gửi từ lần mở trước.", recovered.sent));
    if (recovered.lost) s.later(t("{} thay đổi từ lần mở trước không áp dụng được nữa.", recovered.lost));
    return s;
  }

  /** Starts keeping unconfirmed edits on disk, and warns before the tab closes with some. */
  private keep() {
    this.outbox = new Outbox<SheetBox>(this.id, this.client);
    window.addEventListener("beforeunload", this.warnUnsaved);
    this.persist();
  }

  private warnUnsaved = (e: BeforeUnloadEvent) => {
    if (this.pending > 0) e.preventDefault();
  };

  /** Writes down what waits, after every change to it. */
  private persist() {
    if (!this.outbox) return;
    const n = this.wb.pending();
    if (n === 0) {
      if (this.boxed) this.outbox.save(null);
      this.boxed = false;
      return;
    }
    let entries: SheetBox["entries"] = [];
    try {
      entries = JSON.parse(this.wb.pendingEntries());
    } catch {
      return;
    }
    this.outbox.save({ rev: this.wb.rev(), next: this.wb.nextId(), entries });
    this.boxed = true;
  }

  /** An error said once the page listens. */
  private later(message: string) {
    setTimeout(() => this.emit("error", message), 500);
  }

  /** The server could not write the edit down; nothing changed there. Send it again later. */
  private storageFailed() {
    if (this.storageRetry === 0) this.emit("error", t("Máy chủ chưa lưu được thay đổi; sẽ thử lại."));
    const wait = Math.min(30_000, 1000 * 2 ** this.storageRetry++);
    this.wb.connectionReset();
    this.emit("status");
    setTimeout(() => {
      if (!this.line.isClosed) this.line.restart();
    }, wait);
  }

  /**
   * Sends the edits of a tab that closed before the server confirmed them,
   * as that tab: same client, same ids. Resolves once they are confirmed (or
   * refused), or after `ms` with them still kept for the next time.
   */
  static async resume(id: string, client: string, box: SheetBox, ms = 20_000): Promise<{ sent: number; lost: number; done: boolean }> {
    const s = new Session(id, false);
    s.client = client;
    let res = await apiFetch(`/docs/${id}/versions/${box.rev}/snapshot`);
    let rev = box.rev;
    if (!res.ok) {
      // That revision cannot be had: carry the edits over the latest instead
      // (the server says which of them it already has).
      res = await apiFetch(`/docs/${id}/snapshot`);
      if (!res.ok) throw new Error(String(res.status));
      rev = Number(res.headers.get("x-rev") ?? 0);
    }
    s.wb = new Workbook(new Uint8Array(await res.arrayBuffer()), rev, client);
    let lost = 0;
    for (const e of box.entries) {
      try {
        s.wb.restore(e.id, JSON.stringify(e.tx));
      } catch {
        lost++;
      }
    }
    s.wb.skipTo(box.next);
    const total = box.entries.length - lost;
    s.keep();
    let rejected = 0;
    s.on("error", () => rejected++);
    s.line.connect();
    const done = await new Promise<boolean>((resolve) => {
      const check = () => {
        if (s.status === "online" && s.pending === 0) resolve(true);
      };
      const off = s.on("status", check);
      const off2 = s.on("change", check);
      setTimeout(() => {
        off();
        off2();
        resolve(false);
      }, ms);
    });
    s.close();
    return { sent: done ? total - rejected : 0, lost: lost + (done ? rejected : 0), done };
  }

  /** A read-only replica of the workbook as it was at `rev`. */
  static async at(id: string, rev: number): Promise<Session> {
    const s = new Session(id, true);
    await loadWasm();
    const res = await apiFetch(`/docs/${id}/versions/${rev}/snapshot`);
    if (!res.ok) throw new Error(t("không tải được phiên bản {}", rev));
    s.wb = new Workbook(new Uint8Array(await res.arrayBuffer()), rev, s.client);
    s.canWrite = false;
    s.canComment = false;
    return s;
  }

  /**
   * Loads the workbook from the server's snapshot. Edits of the replica being
   * replaced that the server never confirmed are applied again to the new one.
   */
  private async load(): Promise<number> {
    const res = await apiFetch(`/docs/${this.id}/snapshot`);
    if (!res.ok) {
      throw new Error(res.status === 404 ? t("Không tìm thấy bảng tính này.") : t("Không tải được bảng tính ({}).", res.status));
    }
    const rev = Number(res.headers.get("x-rev") ?? 0);
    this.canWrite = res.headers.get("x-can-write") !== "false";
    this.canComment = res.headers.get("x-access") !== "read";
    const bytes = new Uint8Array(await res.arrayBuffer());
    const old = this.wb as Workbook | undefined;
    let rescued: { id: number; tx: unknown }[] = [];
    let next = 1;
    try {
      rescued = old ? JSON.parse(old.pendingEntries()) : [];
      next = old?.nextId() ?? 1;
    } catch {
      /* nothing to rescue */
    }
    // The same client and the same ids: the server may already have the
    // oldest of them, and then says so instead of applying it twice.
    this.wb = new Workbook(bytes, rev, this.client);
    old?.free();
    let lost = 0;
    for (const e of rescued) {
      try {
        this.wb.restore(e.id, JSON.stringify(e.tx));
      } catch {
        lost++;
      }
    }
    this.wb.skipTo(next);
    this.persist();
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

  private feed(frame: string) {
    const out = JSON.parse(this.wb.receive(frame));
    if (out.resync) {
      void this.resync();
      return;
    }
    if (out.shifts?.length) this.emit("shift", out.shifts);
    this.persist();
    if (out.changed) this.bump();
    else this.emit("status");
    this.pump();
  }

  private pump() {
    if (this.status !== "online") return;
    const frame = this.wb.nextToSend();
    if (frame) this.line.send(frame);
  }

  private resyncing = false;
  /** The replica can no longer follow the server: start again from its snapshot. */
  private async resync() {
    if (this.resyncing) return;
    this.resyncing = true;
    this.line.suspend();
    this.wb.connectionReset();
    for (let attempt = 0; !this.line.isClosed; attempt++) {
      try {
        const lost = await this.load();
        if (lost > 0) this.emit("error", t("{} thay đổi chưa gửi không áp dụng lại được sau khi tải lại bảng tính.", lost));
        this.emit("reloaded");
        this.resyncing = false;
        this.line.resume();
        return;
      } catch (e) {
        if (attempt === 0) this.emit("error", String((e as Error).message ?? e));
        await new Promise((r) => setTimeout(r, Math.min(8000, 500 * 2 ** attempt)));
      }
    }
    this.resyncing = false;
  }

  close() {
    this.line.close();
    window.removeEventListener("beforeunload", this.warnUnsaved);
    this.outbox?.close();
  }

  // ---- editing ----

  /** Applies an edit made here. Returns false (and reports why) if it was refused. */
  apply(ops: Op[]): boolean {
    if (ops.length === 0) return true;
    const commenting = this.canComment && ops.every((o) => o.t === "extra" && o.kind === "comment" && o.value != null);
    if (!this.canWrite && !commenting) {
      this.emit("error", this.canComment ? t("Bạn chỉ có quyền nhận xét bảng tính này.") : t("Bạn chỉ có quyền xem bảng tính này."));
      return false;
    }
    try {
      this.wb.local(JSON.stringify(ops));
    } catch (e) {
      this.emit("error", String((e as Error).message ?? e));
      return false;
    }
    this.persist();
    this.bump();
    this.pump();
    return true;
  }

  undo() {
    if (!this.canWrite) return;
    try {
      if (this.wb.undo()) {
        this.persist();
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
        this.persist();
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
    if (this.lastSel) this.line.send(JSON.stringify({ t: "presence", sel: this.lastSel }));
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

/** Sends what tabs closed before the server confirmed. */
async function recover(id: string): Promise<{ sent: number; lost: number }> {
  const total = { sent: 0, lost: 0 };
  let found: Awaited<ReturnType<typeof orphans<SheetBox>>> = [];
  try {
    found = await orphans<SheetBox>(id);
  } catch {
    return total;
  }
  for (const o of found) {
    if (!o.data?.entries?.length) {
      forget(o.key);
      continue;
    }
    try {
      const r = await Session.resume(id, o.client, o.data);
      total.sent += r.sent;
      total.lost += r.lost;
    } catch {
      // Not reachable now: kept for the next time.
    }
  }
  return total;
}

function rejectText(msg: any): string {
  if (msg.reason === "invalid") return t("Thay đổi không áp dụng được: {}", msg.detail ?? "");
  if (msg.reason === "comment-only") return t("Bạn chỉ có quyền nhận xét bảng tính này.");
  if (msg.reason === "read-only") return t("Bạn chỉ có quyền xem bảng tính này.");
  return String(msg.detail ?? msg.reason);
}

export function newId(): string {
  return Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4);
}
