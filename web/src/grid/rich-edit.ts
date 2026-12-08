// Editing a cell whose text is formatted in parts (a `rich` object): the box
// shows each run in its own look, and the runs follow the text as it changes.

import type { RichValue } from "../extras";
import { DEFAULT_SHEET_FONT, ensureFont, stack } from "../fonts";
import { DEFAULT_FONT_SIZE } from "./render";
import type { RStyle } from "../types";

export type Run = RichValue["runs"][number];

const LOOK = ["b", "i", "u", "st", "fc", "sz", "fn"] as const;

function sameLook(a: Run, b: Run): boolean {
  return LOOK.every((k) => a[k] === b[k]);
}

/** Runs without empty ones and with neighbours of one look joined; null when
 * nothing is left that looks different from the cell. */
export function tidyRuns(runs: Run[]): Run[] | null {
  const out: Run[] = [];
  for (const run of runs) {
    if (run.t === "") continue;
    const last = out[out.length - 1];
    if (last && sameLook(last, run)) out[out.length - 1] = { ...last, t: last.t + run.t };
    else out.push({ ...run });
  }
  const plain = out.every((run) => LOOK.every((k) => run[k] === undefined));
  return out.length === 0 || plain ? null : out;
}

/** The runs for `after`, when `before` (which `runs` covers) became it: what
 * was kept keeps its look; what was typed takes the look of the text it
 * replaced, else of the text just before it (just after, at the start). */
export function runsAfterEdit(runs: Run[], before: string, after: string): Run[] {
  if (before === after) return runs;
  let head = 0;
  while (head < before.length && head < after.length && before[head] === after[head]) head++;
  let tail = 0;
  while (tail < before.length - head && tail < after.length - head && before[before.length - 1 - tail] === after[after.length - 1 - tail]) tail++;
  // The run each character of `before` is in.
  const looks: number[] = [];
  runs.forEach((run, n) => {
    for (let k = 0; k < run.t.length; k++) looks.push(n);
  });
  const typed = after.length - tail - head;
  // Typed over a selection: the look of what it replaced, as Excel does.
  const typedLook = before.length - tail > head ? looks[head] : head > 0 ? looks[head - 1] : looks[before.length - tail];
  const lookOf = (k: number) => (k < head ? looks[k] : k < head + typed ? typedLook : looks[before.length - tail + (k - head - typed)]);
  const out: Run[] = [];
  let open = -2;
  for (let k = 0; k < after.length; k++) {
    const look = lookOf(k) ?? -1;
    if (look !== open) {
      out.push({ ...(runs[look] ?? {}), t: "" });
      open = look;
    }
    out[out.length - 1].t += after[k];
  }
  return out;
}

/** The cell's style with what a run says differently. */
export function runStyle(run: Run, cell: RStyle): RStyle {
  const { t: _, b, i, u, st, ...rest } = run;
  const out: RStyle = { ...cell, ...rest };
  if (b !== undefined) out.b = b ? 1 : undefined;
  if (i !== undefined) out.i = i ? 1 : undefined;
  if (u !== undefined) out.u = u ? 1 : undefined;
  if (st !== undefined) out.st = st ? 1 : undefined;
  return out;
}

// ---- the box ----

/** Puts `text` in the box, one span per run, each sized against the cell. */
export function fillBox(box: HTMLElement, text: string, runs: Run[], cell: RStyle) {
  const nodes: Node[] = [];
  let at = 0;
  runs.forEach((run, n) => {
    const piece = text.slice(at, at + run.t.length);
    at += run.t.length;
    if (piece === "") return;
    const span = document.createElement("span");
    span.dataset.run = String(n);
    const st = runStyle(run, cell);
    span.style.fontWeight = st.b ? "bold" : "normal";
    span.style.fontStyle = st.i ? "italic" : "normal";
    span.style.textDecorationLine = [st.u ? "underline" : "", st.st ? "line-through" : ""].join(" ").trim() || "none";
    if (run.fc) span.style.color = run.fc;
    if (run.sz) span.style.fontSize = `${run.sz / (cell.sz ?? DEFAULT_FONT_SIZE)}em`;
    if (run.fn) {
      span.style.fontFamily = stack(run.fn);
      ensureFont(`12px ${stack(run.fn)}`);
    }
    span.textContent = piece;
    nodes.push(span);
  });
  if (at < text.length) nodes.push(document.createTextNode(text.slice(at)));
  // A line break at the very end shows only with something after it.
  if (text.endsWith("\n")) {
    const end = document.createElement("br");
    end.dataset.end = "";
    nodes.push(end);
  }
  box.replaceChildren(...nodes);
}

/** Calls `fn` for each piece under `root` in order: text, or a line break. */
function walk(root: Node, fn: (node: Node, text: string) => boolean | void) {
  const visit = (node: Node): boolean => {
    if (node.nodeType === Node.TEXT_NODE) return fn(node, (node as Text).data) === true;
    if (node instanceof HTMLBRElement) return node.dataset.end === undefined ? fn(node, "\n") === true : false;
    for (const child of Array.from(node.childNodes)) if (visit(child)) return true;
    // A block the browser made is a line of its own.
    if (node !== root && node instanceof HTMLElement && /^(DIV|P)$/.test(node.tagName) && node.nextSibling) return fn(node, "\n") === true;
    return false;
  };
  visit(root);
}

/** The box's text and runs (`shown`: the runs its spans were made from); text
 * the browser put outside every span takes the look of the text before it. */
export function readBox(box: HTMLElement, shown: Run[]): { text: string; runs: Run[] } {
  const out: Run[] = [];
  let text = "";
  let last: Run = shown[0] ?? { t: "" };
  walk(box, (node, piece) => {
    const span = (node instanceof HTMLElement ? node : node.parentElement)?.closest<HTMLElement>("[data-run]");
    const run = span && box.contains(span) ? shown[Number(span.dataset.run)] : undefined;
    if (run) last = run;
    out.push({ ...last, t: piece });
    text += piece;
  });
  return { text, runs: tidyRuns(out) ?? (text ? [{ t: text }] : []) };
}

/** How many characters of the box's text are before a point in it. */
function offsetOf(box: HTMLElement, node: Node, offset: number): number {
  const before = box.ownerDocument.createRange();
  before.selectNodeContents(box);
  before.setEnd(node, offset);
  let count = 0;
  walk(before.cloneContents(), (_, piece) => void (count += piece.length));
  return count;
}

/** The selection in the box as offsets into its text, or null if it is elsewhere. */
export function selectionOf(box: HTMLElement): { start: number; end: number } | null {
  const sel = box.ownerDocument.getSelection();
  if (!sel || sel.rangeCount === 0) return null;
  const range = sel.getRangeAt(0);
  if (!box.contains(range.startContainer) || !box.contains(range.endContainer)) return null;
  return { start: offsetOf(box, range.startContainer, range.startOffset), end: offsetOf(box, range.endContainer, range.endOffset) };
}

/** Puts the caret `offset` characters into the box. */
export function placeCaret(box: HTMLElement, offset: number) {
  selectIn(box, offset, offset);
}

/** Selects from `start` to `end` characters into the box. */
export function selectIn(box: HTMLElement, start: number, end: number) {
  const doc = box.ownerDocument;
  const range = doc.createRange();
  const at = (offset: number, set: (node: Node, offset: number) => void, before: (node: Node) => void) => {
    let left = offset;
    let done = false;
    walk(box, (node, piece) => {
      if (node.nodeType === Node.TEXT_NODE && left <= piece.length) {
        set(node, left);
        return (done = true);
      }
      if (left === 0 && node instanceof HTMLBRElement) {
        before(node);
        return (done = true);
      }
      left -= piece.length;
    });
    if (done) return;
    const tail = box.querySelector("br[data-end]");
    if (tail) before(tail);
    else set(box, box.childNodes.length);
  };
  at(start, (n, o) => range.setStart(n, o), (n) => range.setStartBefore(n));
  at(end, (n, o) => range.setEnd(n, o), (n) => range.setEndBefore(n));
  const sel = doc.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

export type Mark = "b" | "i" | "u" | "st";
export type Look = { key: "fc"; value: string } | { key: "sz"; value: number } | { key: "fn"; value: string };

/** The runs cut where `start` and `end` fall, each piece marked inside or not. */
function cut(runs: Run[], start: number, end: number): { run: Run; inside: boolean }[] {
  const out: { run: Run; inside: boolean }[] = [];
  let at = 0;
  for (const run of runs) {
    const len = run.t.length;
    const cuts = [at, Math.min(Math.max(start, at), at + len), Math.min(Math.max(end, at), at + len), at + len];
    for (let k = 0; k < 3; k++) {
      if (cuts[k + 1] > cuts[k]) out.push({ run: { ...run, t: run.t.slice(cuts[k] - at, cuts[k + 1] - at) }, inside: k === 1 });
    }
    at += len;
  }
  return out;
}

function joined(pieces: { run: Run }[]): Run[] {
  const runs = pieces.map((p) => p.run);
  const text = runs.map((r) => r.t).join("");
  return tidyRuns(runs) ?? (text ? [{ t: text }] : []);
}

/** Turns `mark` on from `start` to `end`, or off if all of that has it. A run
 * keeps only what differs from the cell. */
export function formatRuns(runs: Run[], start: number, end: number, mark: Mark, cell: RStyle): Run[] {
  const pieces = cut(runs, start, end);
  const has = (run: Run) => run[mark] ?? !!cell[mark];
  const on = !pieces.every((p) => !p.inside || has(p.run));
  for (const p of pieces) {
    if (!p.inside) continue;
    if (on === !!cell[mark]) delete p.run[mark];
    else p.run[mark] = on;
  }
  return joined(pieces);
}

/** Gives the text from `start` to `end` a colour, size or font; the cell's
 * own is no difference. */
export function lookRuns(runs: Run[], start: number, end: number, look: Look, cell: RStyle): Run[] {
  const own = { fc: cell.fc ?? "#000000", sz: cell.sz ?? DEFAULT_FONT_SIZE, fn: cell.fn ?? DEFAULT_SHEET_FONT }[look.key];
  const same = typeof own === "string" && typeof look.value === "string" ? own.toLowerCase() === look.value.toLowerCase() : own === look.value;
  const pieces = cut(runs, start, end);
  for (const p of pieces) {
    if (!p.inside) continue;
    if (same) delete p.run[look.key];
    else (p.run as Record<string, unknown>)[look.key] = look.value;
  }
  return joined(pieces);
}

/** How the text looks at `at` (the character after it, or before it at the end). */
export function lookAt(runs: Run[], at: number, cell: RStyle): RStyle {
  let pos = 0;
  let found: Run | undefined;
  for (const run of runs) {
    found = run;
    if (at < pos + run.t.length) break;
    pos += run.t.length;
  }
  return found ? runStyle(found, cell) : cell;
}

/** Puts `typed` in place of the selection, keeping the looks around it. */
export function typeInto(box: HTMLElement, shown: Run[], cell: RStyle, typed: string): { text: string; runs: Run[]; caret: number } {
  const now = readBox(box, shown);
  const at = selectionOf(box) ?? { start: now.text.length, end: now.text.length };
  const text = now.text.slice(0, at.start) + typed + now.text.slice(at.end);
  const runs = runsAfterEdit(now.runs, now.text, text);
  fillBox(box, text, runs, cell);
  placeCaret(box, at.start + typed.length);
  return { text, runs, caret: at.start + typed.length };
}
