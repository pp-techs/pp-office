// What the toolbar, the menus and the keyboard do, as ops on the selection.

import { t } from "./i18n";
import type { FilterValue } from "./extras";
import type { GridView } from "./grid/grid-view";
import { newId, type Session } from "./sync";
import { MAX_COL, MAX_ROW, rectName, type Op, type Rect } from "./types";

export interface Ctx {
  session: Session;
  grid: GridView;
}

const fullCols = (r: Rect) => r.r1 === 1 && r.r2 === MAX_ROW;
const fullRows = (r: Rect) => r.c1 === 1 && r.c2 === MAX_COL;

export function setStyle({ session, grid }: Ctx, path: string, value: string) {
  // While the cell's text is edited, a selected part of it.
  if (grid.editing) {
    const look = path === "font.color" ? { key: "fc" as const, value } : path === "font.size" ? { key: "sz" as const, value: Number(value) } : path === "font.name" ? { key: "fn" as const, value } : null;
    if (look && grid.lookPart(look)) return;
  }
  session.apply(grid.sel.ranges.map((rect) => ({ t: "style", sheet: grid.sheet, rect, path, value })));
}

export function activeStyle({ session, grid }: Ctx) {
  const cell = session.cell(grid.sheet, grid.sel.ar, grid.sel.ac);
  // While a cell formatted in parts is edited: how the selected part looks.
  const part = grid.partStyle();
  return part ? { ...cell, style: part } : cell;
}

export function toggle(ctx: Ctx, key: "b" | "i" | "u" | "st") {
  // While the cell's text is edited, a selected part of it.
  if (ctx.grid.editing && ctx.grid.formatPart(key)) return;
  const on = !!activeStyle(ctx).style?.[key];
  const path = { b: "font.b", i: "font.i", u: "font.u", st: "font.strike" }[key];
  setStyle(ctx, path, on ? "false" : "true");
}

export const NUMBER_FORMATS: { label: string; fmt: string; sample: string }[] = [
  { label: t("Tự động"), fmt: "general", sample: "" },
  { label: t("Số"), fmt: "#,##0.00", sample: "1,000.12" },
  { label: t("Số nguyên"), fmt: "#,##0", sample: "1,000" },
  { label: t("Phần trăm"), fmt: "0.00%", sample: "10.12%" },
  { label: t("Khoa học"), fmt: "0.00E+00", sample: "1.01E+03" },
  { label: t("Kế toán"), fmt: '_(* #,##0.00_);_(* (#,##0.00);_(* "-"??_);_(@_)', sample: "(1,000.12)" },
  { label: t("Tiền tệ (₫)"), fmt: '#,##0 "₫"', sample: "1,000 ₫" },
  { label: t("Tiền tệ ($)"), fmt: '"$"#,##0.00', sample: "$1,000.12" },
  { label: t("Tiền tệ (€)"), fmt: '"€"#,##0.00', sample: "€1,000.12" },
  { label: t("Ngày"), fmt: "dd/mm/yyyy", sample: "26/09/2026" },
  { label: t("Ngày (ISO)"), fmt: "yyyy-mm-dd", sample: "2026-09-26" },
  { label: t("Giờ"), fmt: "hh:mm:ss", sample: "15:59:00" },
  { label: t("Ngày giờ"), fmt: "dd/mm/yyyy hh:mm", sample: "26/09/2026 15:59" },
  { label: t("Văn bản"), fmt: "@", sample: "" },
];

/** One decimal place more or fewer in the active cell's number format. */
export function changeDecimals(ctx: Ctx, delta: number) {
  let fmt = activeStyle(ctx).numFmt ?? "general";
  if (fmt.toLowerCase() === "general") fmt = "0";
  // The first run of digits placeholders (and its decimals) is what changes.
  const m = /([#0,]*[0#])(\.(0+))?/.exec(fmt);
  if (!m) return;
  const decimals = Math.max(0, Math.min(15, (m[3]?.length ?? 0) + delta));
  const next = fmt.slice(0, m.index) + m[1] + (decimals > 0 ? "." + "0".repeat(decimals) : "") + fmt.slice(m.index + m[0].length);
  setStyle(ctx, "num_fmt", next);
}

export function setBorder({ session, grid }: Ctx, kind: string, style = "thin", color = "#000000") {
  session.apply(grid.sel.ranges.map((rect) => ({ t: "border", sheet: grid.sheet, rect, kind, style, color })));
}

export function merge({ session, grid }: Ctx, mode: "all" | "across" | "down" | "unmerge") {
  const ops: Op[] = grid.sel.ranges.map((rect) => (mode === "unmerge" ? { t: "unmerge", sheet: grid.sheet, rect } : { t: "merge", sheet: grid.sheet, rect, mode }));
  if (session.apply(ops)) grid.select(grid.primary(), { r: grid.primary().r1, c: grid.primary().c1 });
}

export function selectionHasMerge({ grid }: Ctx): boolean {
  return grid.sel.ranges.some((r) => grid.merges.some((m) => m.r1 <= r.r2 && m.r2 >= r.r1 && m.c1 <= r.c2 && m.c2 >= r.c1));
}

export function insertRows({ session, grid }: Ctx, where: "above" | "below") {
  const p = grid.primary();
  const n = Math.min(1000, p.r2 - p.r1 + 1);
  const at = where === "above" ? p.r1 : p.r2 + 1;
  if (session.apply([{ t: "insertRows", sheet: grid.sheet, at, n }]) && where === "below") {
    grid.select({ ...p, r1: at, r2: at + n - 1 }, undefined, { reveal: false });
  }
}

export function insertCols({ session, grid }: Ctx, where: "left" | "right") {
  const p = grid.primary();
  const n = Math.min(500, p.c2 - p.c1 + 1);
  const at = where === "left" ? p.c1 : p.c2 + 1;
  if (session.apply([{ t: "insertCols", sheet: grid.sheet, at, n }]) && where === "right") {
    grid.select({ ...p, c1: at, c2: at + n - 1 }, undefined, { reveal: false });
  }
}

export function deleteRows({ session, grid }: Ctx) {
  const p = grid.primary();
  if (fullCols(p)) return;
  if (session.apply([{ t: "deleteRows", sheet: grid.sheet, at: p.r1, n: p.r2 - p.r1 + 1 }])) grid.selectCell(p.r1, grid.sel.ac);
}

export function deleteCols({ session, grid }: Ctx) {
  const p = grid.primary();
  if (fullRows(p)) return;
  if (session.apply([{ t: "deleteCols", sheet: grid.sheet, at: p.c1, n: p.c2 - p.c1 + 1 }])) grid.selectCell(grid.sel.ar, p.c1);
}

export function hideRows({ session, grid }: Ctx, hidden: boolean) {
  const p = grid.primary();
  session.apply([{ t: "hideRows", sheet: grid.sheet, from: hidden ? p.r1 : Math.max(1, p.r1 - 1), to: hidden ? p.r2 : Math.min(MAX_ROW, p.r2 + 1), hidden }]);
}

export function hideCols({ session, grid }: Ctx, hidden: boolean) {
  const p = grid.primary();
  session.apply([{ t: "hideCols", sheet: grid.sheet, from: hidden ? p.c1 : Math.max(1, p.c1 - 1), to: hidden ? p.c2 : Math.min(MAX_COL, p.c2 + 1), hidden }]);
}

/** Whether rows (or columns) next to or inside the selection are hidden. */
export function hasHidden({ grid }: Ctx, axis: "rows" | "cols"): boolean {
  const p = grid.primary();
  const l = grid.layout;
  if (!l) return false;
  if (axis === "rows") return l.rows.some(([r, , hidden]) => hidden && r >= p.r1 - 1 && r <= p.r2 + 1);
  return l.cols.some(([min, max, , hidden]) => hidden && max >= p.c1 - 1 && min <= p.c2 + 1);
}

export function freeze({ session, grid }: Ctx, rows: number | null, cols: number | null) {
  const op: Op = { t: "freeze", sheet: grid.sheet };
  if (rows != null) op.rows = rows;
  if (cols != null) op.cols = cols;
  session.apply([op]);
}

/** The block of data around the active cell: what "sort" and "filter" act on when one cell is selected. */
export function dataRegion({ session, grid }: Ctx): Rect {
  const p = grid.usedRanges()[grid.sel.ranges.length - 1];
  if (p.r1 !== p.r2 || p.c1 !== p.c2) return p;
  const info = session.sheet(grid.sheet);
  const maxRow = Math.max(info?.maxRow ?? 1, p.r1);
  const maxCol = Math.max(info?.maxCol ?? 1, p.c1);
  const vp = session.viewport(grid.sheet, 1, 1, Math.min(maxRow, 50000), maxCol);
  const filled = new Set<number>();
  for (const c of vp?.cells ?? []) if (c[2] !== "") filled.add(c[0] * 20000 + c[1]);
  let { r1, c1, r2, c2 } = p;
  const rowHas = (r: number, a: number, b: number) => {
    for (let c = a; c <= b; c++) if (filled.has(r * 20000 + c)) return true;
    return false;
  };
  const colHas = (c: number, a: number, b: number) => {
    for (let r = a; r <= b; r++) if (filled.has(r * 20000 + c)) return true;
    return false;
  };
  for (let grew = true; grew; ) {
    grew = false;
    if (r1 > 1 && rowHas(r1 - 1, Math.max(1, c1 - 1), c2 + 1)) (r1--, (grew = true));
    if (r2 < maxRow && rowHas(r2 + 1, Math.max(1, c1 - 1), c2 + 1)) (r2++, (grew = true));
    if (c1 > 1 && colHas(c1 - 1, Math.max(1, r1 - 1), r2 + 1)) (c1--, (grew = true));
    if (c2 < maxCol && colHas(c2 + 1, Math.max(1, r1 - 1), r2 + 1)) (c2++, (grew = true));
  }
  return { r1, c1, r2, c2 };
}

export function sortRange({ session, grid }: Ctx, rect: Rect, keys: { col: number; desc: boolean }[]) {
  session.apply([{ t: "sort", sheet: grid.sheet, rect, keys }]);
}

// ---- filters ----

export function filterOf({ session, grid }: Ctx): { id: string; value: FilterValue } | null {
  const e = session.extrasOf(grid.sheet, "filter")[0];
  return e ? { id: e.id, value: e.value as FilterValue } : null;
}

/** The ops that hide exactly the rows a filter's criteria reject. */
export function filterOps({ session, grid }: Ctx, id: string, value: FilterValue | null, previous: FilterValue | null): Op[] {
  const ops: Op[] = [{ t: "extra", sheet: grid.sheet, kind: "filter", id, value }];
  const area = value?.rect ?? previous?.rect;
  if (!area) return ops;
  const info = session.sheet(grid.sheet);
  const last = Math.min(area.r2, Math.max(info?.maxRow ?? area.r1, area.r1));
  const first = area.r1 + 1;
  if (last < first) return ops;
  // Everything the old filter hid comes back, then the new one hides its rows.
  ops.push({ t: "hideRows", sheet: grid.sheet, from: first, to: Math.max(last, previous ? Math.min(previous.rect.r2, info?.maxRow ?? last) : last), hidden: false });
  if (!value) return ops;
  const active = Object.entries(value.cols ?? {}).filter(([, hide]) => hide.length > 0);
  if (active.length === 0) return ops;
  const text = session.range(grid.sheet, first, area.c1, last, area.c2, true).text ?? [];
  const hideSets = active.map(([off, hide]) => [Number(off), new Set(hide)] as const);
  let run: number | null = null;
  for (let r = first; r <= last + 1; r++) {
    const row = text[r - first] ?? [];
    const hidden = r <= last && hideSets.some(([off, set]) => set.has(row[off] ?? ""));
    if (hidden && run == null) run = r;
    if (!hidden && run != null) {
      ops.push({ t: "hideRows", sheet: grid.sheet, from: run, to: r - 1, hidden: true });
      run = null;
    }
  }
  return ops;
}

export function toggleFilter(ctx: Ctx) {
  const existing = filterOf(ctx);
  if (existing) {
    ctx.session.apply(filterOps(ctx, existing.id, null, existing.value));
    return;
  }
  const rect = dataRegion(ctx);
  ctx.session.apply(filterOps(ctx, newId(), { rect, cols: {} }, null));
}

// ---- sheets ----

export function addSheet({ session, grid }: Ctx) {
  const before = new Set(session.sheets().map((s) => s.id));
  if (session.apply([{ t: "addSheet" }])) {
    const added = session.sheets().find((s) => !before.has(s.id));
    if (added) grid.setSheet(added.id);
  }
}

export function duplicateSheet({ session, grid }: Ctx, sheet: number) {
  const before = new Set(session.sheets().map((s) => s.id));
  if (session.apply([{ t: "dupSheet", sheet }])) {
    const added = session.sheets().find((s) => !before.has(s.id));
    if (added) grid.setSheet(added.id);
  }
}

export function selectionLabel(grid: GridView): string {
  const p = grid.primary();
  if (p.r1 === p.r2 && p.c1 === p.c2) return rectName(p);
  const m = grid.mergeAt(grid.sel.ar, grid.sel.ac);
  if (m && m.r1 === p.r1 && m.r2 === p.r2 && m.c1 === p.c1 && m.c2 === p.c2) return rectName({ r1: p.r1, c1: p.c1, r2: p.r1, c2: p.c1 });
  return rectName(p);
}

/** A reference to a range that names its sheet, as formulas write it. */
export function qualified(session: Session, sheet: number, rect: Rect): string {
  const name = session.sheet(sheet)?.name ?? "";
  const q = /^[A-Za-z_][A-Za-z0-9_]*$/.test(name) ? name : `'${name.replace(/'/g, "''")}'`;
  return `${q}!${rectName(rect)}`;
}
