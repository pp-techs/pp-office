// The shapes the core hands to the page, and the ops the page hands back.

export interface Rect {
  r1: number;
  c1: number;
  r2: number;
  c2: number;
}

export type Op = { t: string; [key: string]: unknown };

export interface SheetInfo {
  id: number;
  index: number;
  name: string;
  hidden: boolean;
  color: string | null;
  frozenRows: number;
  frozenCols: number;
  gridlines: boolean;
  maxRow: number;
  maxCol: number;
}

export interface Layout {
  cols: [number, number, number, boolean][];
  rows: [number, number, boolean][];
  merges: [number, number, number, number][];
  frozenRows: number;
  frozenCols: number;
  gridlines: boolean;
  maxRow: number;
  maxCol: number;
  defaultColWidth: number;
  defaultRowHeight: number;
}

export type BorderSpec = [string, string];

export interface RStyle {
  b?: 1;
  i?: 1;
  u?: 1;
  st?: 1;
  sz?: number;
  fn?: string;
  fc?: string;
  bg?: string;
  ha?: "l" | "c" | "r";
  va?: "t" | "m";
  wr?: 1;
  bt?: BorderSpec;
  br?: BorderSpec;
  bb?: BorderSpec;
  bl?: BorderSpec;
  nf?: string;
}

export interface CellExtra {
  bar?: { v: number; axis: number; color: string | null; neg: string | null; show: boolean };
  icon?: { icon: string; color: string | null; show: boolean };
}

export type VCell = [number, number, string, "n" | "s" | "b" | "e", number, CellExtra?];

export interface Viewport {
  cells: VCell[];
  styles: RStyle[];
  colStyles: [number, number, number][];
  rowStyles: [number, number][];
  links: [number, number][];
}

export interface CellInfo {
  input: string;
  text: string;
  formula: string | null;
  style: RStyle | null;
  numFmt: string | null;
  link: { type: "External"; target: string } | { type: "Internal"; location: string } | null;
  merge: [number, number, number, number] | null;
}

export interface Extra {
  sheet: number;
  kind: string;
  id: string;
  value: any;
}

export interface Peer {
  id: string;
  user: string;
  name: string;
  color: string;
  can_write: boolean;
}

export interface PeerSel {
  sheet: number;
  r1: number;
  c1: number;
  r2: number;
  c2: number;
  ar: number;
  ac: number;
}

export const MAX_ROW = 1048576;
export const MAX_COL = 16384;

export function colName(col: number): string {
  let s = "";
  while (col > 0) {
    const rem = (col - 1) % 26;
    s = String.fromCharCode(65 + rem) + s;
    col = Math.floor((col - 1) / 26);
  }
  return s;
}

export function cellName(r: number, c: number): string {
  return colName(c) + r;
}

export function rectName(r: Rect): string {
  if (r.r1 === r.r2 && r.c1 === r.c2) return cellName(r.r1, r.c1);
  if (r.r1 === 1 && r.r2 === MAX_ROW) return `${colName(r.c1)}:${colName(r.c2)}`;
  if (r.c1 === 1 && r.c2 === MAX_COL) return `${r.r1}:${r.r2}`;
  return `${cellName(r.r1, r.c1)}:${cellName(r.r2, r.c2)}`;
}

/** Parses `B7`, `A1:C10`, `B:B`, `2:5` (no sheet name). */
export function parseRect(text: string): Rect | null {
  const m = /^\s*\$?([A-Za-z]{0,3})\$?(\d*)(?::\$?([A-Za-z]{0,3})\$?(\d*))?\s*$/.exec(text);
  if (!m) return null;
  const col = (s: string) => {
    let n = 0;
    for (const ch of s.toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
    return n;
  };
  const [, a, b, c, d] = m;
  if (!a && !b) return null;
  const hasEnd = c !== undefined || d !== undefined;
  const c1 = a ? col(a) : 0;
  const r1 = b ? parseInt(b, 10) : 0;
  const c2 = hasEnd ? (c ? col(c) : 0) : c1;
  const r2 = hasEnd ? (d ? parseInt(d, 10) : 0) : r1;
  if ((c1 === 0) !== (c2 === 0) || (r1 === 0) !== (r2 === 0)) return null;
  const rect = {
    r1: r1 === 0 ? 1 : Math.min(r1, r2),
    r2: r1 === 0 ? MAX_ROW : Math.max(r1, r2),
    c1: c1 === 0 ? 1 : Math.min(c1, c2),
    c2: c1 === 0 ? MAX_COL : Math.max(c1, c2),
  };
  if (rect.r2 > MAX_ROW || rect.c2 > MAX_COL || rect.r1 < 1 || rect.c1 < 1) return null;
  return rect;
}

export function rectOf(r1: number, c1: number, r2: number, c2: number): Rect {
  return { r1: Math.min(r1, r2), c1: Math.min(c1, c2), r2: Math.max(r1, r2), c2: Math.max(c1, c2) };
}

export function inRect(r: Rect, row: number, col: number): boolean {
  return row >= r.r1 && row <= r.r2 && col >= r.c1 && col <= r.c2;
}
