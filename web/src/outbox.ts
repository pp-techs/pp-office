// Edits a tab has made that the server has not confirmed, kept in the
// browser's storage so that they outlive the tab: closed, reloaded, crashed,
// or its frame taken away by the page that embedded it.
//
// Each open replica keeps one box, under its document and its client id (the
// prefix of the ids its edits are sent with). A box whose tab is gone is an
// orphan: the next tab that opens the document sends its edits again, under
// their own ids, so the server applies each one once whoever sends it.
//
// A tab is gone when it said so (`pagehide`), when it no longer holds its box's
// lock (Web Locks, where the browser has them), or when it has not touched the
// box for a while.

const PREFIX = "pp-office:outbox:";
/** Without Web Locks: how long a silent box still counts as its tab's. */
const SILENT = 3 * 60_000;
const BEAT = 20_000;
/** Boxes nobody came back for are dropped after this long. */
const FORGOTTEN = 30 * 24 * 3600_000;

interface Stored<T> {
  at: number;
  closed?: boolean;
  data: T;
}

export interface Orphan<T> {
  key: string;
  client: string;
  data: T;
}

function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

const locks = (): LockManager | null => (typeof navigator !== "undefined" && navigator.locks) || null;

const keyOf = (doc: string, client: string) => `${PREFIX}${doc}:${client}`;

function read<T>(key: string): Stored<T> | null {
  try {
    const raw = storage()?.getItem(key);
    return raw ? (JSON.parse(raw) as Stored<T>) : null;
  } catch {
    return null;
  }
}

export class Outbox<T> {
  readonly key: string;
  private data: T | null = null;
  private closed = false;
  private release: (() => void) | null = null;
  private timer: number | null = null;
  /** The last write failed (storage full or refused). */
  failed = false;

  /** `beforeHide` runs as the tab goes, to save what is still being gathered. */
  constructor(doc: string, client: string, private beforeHide?: () => void) {
    this.key = keyOf(doc, client);
    const lm = locks();
    if (lm) {
      // Held for the life of this replica; the browser lets go when the tab goes.
      void lm
        .request(this.key, () => new Promise<void>((r) => (this.release = r)))
        .catch(() => {});
    }
    window.addEventListener("pagehide", this.hide);
    window.addEventListener("pageshow", this.show);
  }

  /** Keeps `data` (`null`: nothing waits any more). Written at once. */
  save(data: T | null) {
    this.data = data;
    this.write();
    if (data != null && this.timer == null && !this.closed) this.timer = window.setInterval(() => this.write(), BEAT);
    if (data == null && this.timer != null) {
      clearInterval(this.timer);
      this.timer = null;
    }
  }

  private write(closed = false) {
    const s = storage();
    if (!s) return;
    try {
      if (this.data == null) s.removeItem(this.key);
      else s.setItem(this.key, JSON.stringify({ at: Date.now(), closed: closed || undefined, data: this.data } satisfies Stored<T>));
      this.failed = false;
    } catch {
      this.failed = true;
    }
  }

  private hide = () => {
    this.beforeHide?.();
    this.write(true);
  };
  // Back from the back-forward cache: the box is this tab's again.
  private show = (e: PageTransitionEvent) => {
    if (e.persisted && !this.closed) this.write();
  };

  /** This replica is done; what still waits is left for the next tab. */
  close() {
    if (this.closed) return;
    this.closed = true;
    if (this.timer != null) clearInterval(this.timer);
    this.timer = null;
    this.write(true);
    window.removeEventListener("pagehide", this.hide);
    window.removeEventListener("pageshow", this.show);
    this.release?.();
  }
}

/** The boxes of `doc` whose tabs are gone, oldest first. */
export async function orphans<T>(doc: string): Promise<Orphan<T>[]> {
  const s = storage();
  if (!s) return [];
  const mine = `${PREFIX}${doc}:`;
  let held: Set<string> | null = null;
  try {
    const state = await locks()?.query();
    if (state) held = new Set([...(state.held ?? []), ...(state.pending ?? [])].map((l) => l.name ?? ""));
  } catch {
    held = null;
  }
  const now = Date.now();
  const found: (Orphan<T> & { at: number })[] = [];
  for (let i = s.length - 1; i >= 0; i--) {
    const key = s.key(i);
    if (!key?.startsWith(PREFIX)) continue;
    const box = read<T>(key);
    if (!box || now - box.at > FORGOTTEN) {
      try {
        s.removeItem(key);
      } catch {
        /* nothing to do */
      }
      continue;
    }
    if (!key.startsWith(mine)) continue;
    const alive = held ? held.has(key) : !box.closed && now - box.at < SILENT;
    if (!alive) found.push({ key, client: key.slice(mine.length), data: box.data, at: box.at });
  }
  return found.sort((a, b) => a.at - b.at).map(({ key, client, data }) => ({ key, client, data }));
}

/** Forgets an orphan once its edits are this tab's to send. */
export function forget(key: string) {
  try {
    storage()?.removeItem(key);
  } catch {
    /* nothing to do */
  }
}
