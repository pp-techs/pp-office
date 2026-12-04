// The line to a document's room, the same for workbooks and text documents:
// opening and reopening it, its status, who else is there, and what a `reload`
// asks for. Each session keeps its own replica and decides what to send.

import { socketProtocols } from "./sync";
import type { Peer } from "./types";

export type Status = "connecting" | "online" | "offline";

export interface Socket {
  readyState: number;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onclose: (() => void) | null;
  onerror: (() => void) | null;
  send(text: string): void;
  close(): void;
}

/** What a session does about what happens on the line. `frame` is the message as it came. */
export interface Handlers {
  /** The address, asked again on each connect (it says where to catch up from). */
  url: () => string;
  status: () => void;
  /** Connected and caught up; `others` are the people already there. */
  welcome: (msg: any, others: { peer: Peer; sel?: unknown }[], frame: string) => void;
  /** Anything about edits: `op`, `update`, `ack`, `reject`, `renamed`. */
  message: (msg: any, frame: string) => void;
  peers: () => void;
  presence: (peer: string, sel: any) => void;
  left: (peer: string) => void;
  disconnected: () => void;
  /** The replica can no longer follow: take the document's state again. */
  resync: () => void;
  /** The document was deleted. */
  gone: () => void;
}

const OPEN = 1;

/** What may still be done once the server has said what `peer` may. */
export const mayStill = (now: { write: boolean; comment: boolean }, peer: { can_write?: boolean; access?: string } | undefined) => ({
  write: now.write && peer?.can_write !== false,
  comment: now.comment && peer?.access !== "read",
});

export class Connection {
  status: Status = "connecting";
  me: Peer | null = null;
  peers = new Map<string, Peer>();
  private ws: Socket | null = null;
  private closed = false;
  private retry = 0;

  constructor(
    private on: Handlers,
    private env: { open: (url: string) => Socket; later: (fn: () => void, ms: number) => unknown } = {
      open: (url) => new WebSocket(url, socketProtocols()) as unknown as Socket,
      later: (fn, ms) => setTimeout(fn, ms),
    },
  ) {}

  private setStatus(s: Status) {
    if (this.status !== s) {
      this.status = s;
      this.on.status();
    }
  }

  connect() {
    if (this.closed) return;
    this.setStatus(this.retry === 0 ? "connecting" : "offline");
    const ws = this.env.open(this.on.url());
    this.ws = ws;
    ws.onmessage = (ev) => this.receive(String(ev.data));
    ws.onclose = () => {
      // One that was let go of on purpose says nothing.
      if (this.ws !== ws) return;
      this.ws = null;
      this.peers.clear();
      this.on.disconnected();
      this.on.peers();
      this.setStatus("offline");
      if (!this.closed) this.env.later(() => this.connect(), Math.min(8000, 400 * 2 ** this.retry++));
    };
    ws.onerror = () => ws.close();
  }

  /** Sends if the line is open; says whether it did. */
  send(text: string): boolean {
    if (this.ws?.readyState !== OPEN) return false;
    this.ws.send(text);
    return true;
  }

  /** Closes the line so that it is opened again. */
  restart() {
    this.ws?.close();
  }

  /** Lets go of the line until `resume`. */
  suspend() {
    const ws = this.ws;
    this.ws = null;
    ws?.close();
    this.setStatus("offline");
  }

  resume() {
    this.retry = 0;
    this.connect();
  }

  close() {
    this.closed = true;
    const ws = this.ws;
    this.ws = null;
    ws?.close();
  }

  get isClosed() {
    return this.closed;
  }

  private receive(frame: string) {
    let msg: any;
    try {
      msg = JSON.parse(frame);
    } catch {
      return;
    }
    switch (msg.t) {
      case "welcome": {
        this.me = msg.peer;
        this.peers.clear();
        const others: { peer: Peer; sel?: unknown }[] = (msg.peers ?? []).filter((e: any) => e?.peer && e.peer.id !== msg.peer.id);
        for (const { peer } of others) this.peers.set(peer.id, peer);
        this.retry = 0;
        this.setStatus("online");
        this.on.welcome(msg, others, frame);
        for (const { peer, sel } of others) if (sel) this.on.presence(peer.id, sel);
        this.on.peers();
        break;
      }
      case "presence":
        this.on.presence(msg.peer, msg.sel);
        break;
      case "peer":
        if (msg.event === "join") this.peers.set(msg.peer.id, msg.peer);
        else {
          // A leave names the peer by its id alone.
          const gone = typeof msg.peer === "string" ? msg.peer : msg.peer?.id;
          this.peers.delete(gone);
          this.on.left(gone);
        }
        this.on.peers();
        break;
      case "reload":
        // The room was closed (the server is stopping, or nobody was in it):
        // the replica is still good, it only has to listen again.
        if (/closed|shutting down|unavailable/.test(String(msg.reason))) this.restart();
        else if (msg.reason === "not found") {
          this.close();
          this.peers.clear();
          this.on.disconnected();
          this.on.peers();
          this.setStatus("offline");
          this.on.gone();
        } else this.on.resync();
        break;
      case "pong":
        break;
      default:
        this.on.message(msg, frame);
    }
  }
}
