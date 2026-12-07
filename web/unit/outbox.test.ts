import { beforeEach, expect, test } from "bun:test";

// A browser without Web Locks: tabs are told apart by `pagehide` and silence.
class Memory {
  map = new Map<string, string>();
  get length() {
    return this.map.size;
  }
  key(i: number) {
    return [...this.map.keys()][i] ?? null;
  }
  getItem(k: string) {
    return this.map.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.map.set(k, v);
  }
  removeItem(k: string) {
    this.map.delete(k);
  }
}
const listeners = new Map<string, Set<(e: any) => void>>();
const memory = new Memory();
(globalThis as any).window = {
  localStorage: memory,
  addEventListener: (t: string, f: any) => (listeners.get(t) ?? listeners.set(t, new Set()).get(t)!).add(f),
  removeEventListener: (t: string, f: any) => listeners.get(t)?.delete(f),
  setInterval: () => 0,
};
(globalThis as any).navigator = {};
const fire = (t: string, e: object = {}) => listeners.get(t)?.forEach((f) => f(e));

const { Outbox, orphans, forget } = await import("../src/outbox");

beforeEach(() => {
  memory.map.clear();
  listeners.clear();
});

test("a tab that is still open keeps its box", async () => {
  const box = new Outbox<number[]>("doc", "a");
  box.save([1]);
  expect(await orphans("doc")).toEqual([]);
});

test("a closed tab leaves its edits for the next one", async () => {
  const box = new Outbox<number[]>("doc", "a");
  box.save([1, 2]);
  fire("pagehide");
  const found = await orphans<number[]>("doc");
  expect(found.map((o) => [o.client, o.data])).toEqual([["a", [1, 2]]]);
  forget(found[0].key);
  expect(await orphans("doc")).toEqual([]);
});

test("a tab that finished its work leaves nothing", async () => {
  const box = new Outbox<number[]>("doc", "a");
  box.save([1]);
  box.save(null);
  box.close();
  expect(await orphans("doc")).toEqual([]);
});

test("a replica closed with edits waiting leaves them", async () => {
  const box = new Outbox<number[]>("doc", "a");
  box.save([3]);
  box.close();
  expect((await orphans<number[]>("doc")).map((o) => o.data)).toEqual([[3]]);
});

test("only the document's own boxes, and silent ones count as gone", async () => {
  memory.setItem("pp-office:outbox:other:x", JSON.stringify({ at: Date.now() - 600_000, data: [9] }));
  memory.setItem("pp-office:outbox:doc:old", JSON.stringify({ at: Date.now() - 600_000, data: [7] }));
  memory.setItem("pp-office:outbox:doc:new", JSON.stringify({ at: Date.now(), data: [8] }));
  expect((await orphans<number[]>("doc")).map((o) => o.client)).toEqual(["old"]);
});

test("boxes nobody came back for are dropped", async () => {
  memory.setItem("pp-office:outbox:doc:ancient", JSON.stringify({ at: Date.now() - 40 * 24 * 3600_000, data: [1] }));
  expect(await orphans("doc")).toEqual([]);
  expect(memory.length).toBe(0);
});

test("the gathered edits are saved as the tab goes", async () => {
  let gathered = [1];
  const box: InstanceType<typeof Outbox<number[]>> = new Outbox<number[]>("doc", "a", () => box.save(gathered));
  box.save([1]);
  gathered = [1, 2];
  fire("pagehide");
  expect((await orphans<number[]>("doc")).map((o) => o.data)).toEqual([[1, 2]]);
});
