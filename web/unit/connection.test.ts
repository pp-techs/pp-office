// The socket lifecycle both editors share, with a socket and a clock of our own.
import { expect, test } from "bun:test";
import { Connection, mayStill, type Socket } from "../src/connection";

function rig() {
  const sockets: (Socket & { sent: string[]; closed: boolean })[] = [];
  const waits: number[] = [];
  let due: (() => void) | null = null;
  const seen: string[] = [];
  const connection = new Connection(
    {
      url: () => "ws://x",
      status: () => seen.push(connection.status),
      welcome: (_msg, others) => seen.push(`welcome:${others.map((o) => o.peer.id)}`),
      message: (msg) => seen.push(msg.t),
      peers: () => {},
      presence: (id, sel) => seen.push(`presence:${id}:${sel}`),
      left: (id) => seen.push(`left:${id}`),
      disconnected: () => seen.push("disconnected"),
      resync: () => seen.push("resync"),
      gone: () => seen.push("gone"),
    },
    {
      open: () => {
        const s = { sent: [] as string[], closed: false, readyState: 1, onmessage: null, onclose: null, onerror: null, send: (t: string) => void s.sent.push(t), close: () => ((s.closed = true), (s.readyState = 3), s.onclose?.()) } as Socket & { sent: string[]; closed: boolean };
        sockets.push(s);
        return s;
      },
      later: (fn, ms) => ((due = fn), waits.push(ms)),
    },
  );
  const last = () => sockets[sockets.length - 1];
  const hear = (msg: object) => last().onmessage?.({ data: JSON.stringify(msg) });
  const welcome = (peers: object[] = []) => hear({ t: "welcome", peer: { id: "me" }, peers });
  const tick = () => {
    const fn = due;
    due = null;
    fn?.();
  };
  return { connection, sockets, waits, seen, last, hear, welcome, tick };
}

test("a lost line is opened again, waiting longer each time until welcomed", () => {
  const r = rig();
  r.connection.connect();
  for (let i = 0; i < 6; i++) {
    r.last().close();
    r.tick();
  }
  expect(r.waits).toEqual([400, 800, 1600, 3200, 6400, 8000]);
  r.welcome();
  expect(r.connection.status).toBe("online");
  r.last().close();
  expect(r.waits.at(-1)).toBe(400);
});

test("the roster follows who joins and leaves, without oneself", () => {
  const r = rig();
  r.connection.connect();
  r.welcome([{ peer: { id: "me" } }, { peer: { id: "a" }, sel: 1 }]);
  r.hear({ t: "peer", event: "join", peer: { id: "b" } });
  r.hear({ t: "peer", event: "leave", peer: "a" });
  expect([...r.connection.peers.keys()]).toEqual(["b"]);
  expect(r.seen).toContain("presence:a:1");
  expect(r.seen).toContain("left:a");
  r.last().close();
  expect(r.connection.peers.size).toBe(0);
});

test("a reload says whether to listen again, start over or give up", () => {
  for (const [reason, then] of [["closed", "again"], ["the server is shutting down", "again"], ["room unavailable", "again"], ["behind", "resync"], ["bad frame: x", "resync"], ["not found", "gone"]]) {
    const r = rig();
    r.connection.connect();
    r.hear({ t: "reload", reason });
    r.tick();
    if (then === "again") expect(r.sockets.length).toBe(2);
    else expect(r.seen).toContain(then);
    // A deleted document's line is also a lost line: cursors and pending sends go.
    if (then === "gone") expect(r.seen).toContain("disconnected");
    if (then === "gone") expect(r.sockets.length).toBe(1);
  }
});

test("a suspended or closed connection stays closed until resumed", () => {
  const r = rig();
  r.connection.connect();
  r.welcome();
  r.connection.suspend();
  r.tick();
  expect([r.sockets.length, r.connection.status, r.connection.send("x")]).toEqual([1, "offline", false]);
  r.connection.resume();
  expect(r.sockets.length).toBe(2);
  r.connection.close();
  r.tick();
  expect(r.sockets.length).toBe(2);
});

test("what the server says only ever lowers what this person may do", () => {
  const all = { write: true, comment: true };
  expect(mayStill(all, { can_write: false, access: "comment" })).toEqual({ write: false, comment: true });
  expect(mayStill(all, { can_write: false, access: "read" })).toEqual({ write: false, comment: false });
  expect(mayStill({ write: false, comment: false }, { can_write: true, access: "write" })).toEqual({ write: false, comment: false });
});
