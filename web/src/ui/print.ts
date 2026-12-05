// Printing a sheet: its used cells as a plain table, which the browser lays
// out on paper (or saves as PDF).

import type { ChartValue, ImageValue } from "../extras";
import type { Session } from "../sync";
import type { BorderSpec, RStyle } from "../types";
import { chartImage } from "./objects";

const MAX_CELLS = 200_000;

function border(spec?: BorderSpec): string {
  if (!spec) return "";
  const [line, color] = spec;
  const width = line === "thick" ? 3 : line.startsWith("medium") ? 2 : 1;
  const look = line === "dotted" ? "dotted" : line.includes("ash") ? "dashed" : line === "double" ? "double" : "solid";
  return `${look === "double" ? 3 : width}px ${look} ${color}`;
}

function dress(cell: HTMLTableCellElement, s: RStyle, number: boolean) {
  const css = cell.style;
  if (s.b) css.fontWeight = "700";
  if (s.i) css.fontStyle = "italic";
  const lines = [s.u && "underline", s.st && "line-through"].filter(Boolean).join(" ");
  if (lines) css.textDecoration = lines;
  if (s.sz) css.fontSize = `${s.sz}pt`;
  if (s.fn) css.fontFamily = `"${s.fn}", sans-serif`;
  if (s.fc) css.color = s.fc;
  if (s.bg) css.backgroundColor = s.bg;
  css.textAlign = s.ha === "c" ? "center" : s.ha === "r" || (!s.ha && number) ? "right" : "left";
  css.verticalAlign = s.va === "t" ? "top" : s.va === "m" ? "middle" : "bottom";
  if (s.wr) css.whiteSpace = "pre-wrap";
  if (s.bt) css.borderTop = border(s.bt);
  if (s.br) css.borderRight = border(s.br);
  if (s.bb) css.borderBottom = border(s.bb);
  if (s.bl) css.borderLeft = border(s.bl);
}

/** The table of a sheet, or null when it is too large to lay out. */
function table(session: Session, sheet: number, gridlines: boolean): HTMLTableElement | null {
  const layout = session.layout(sheet);
  if (!layout) return null;
  const rows = Math.max(1, layout.maxRow);
  const cols = Math.max(1, layout.maxCol);
  if (rows * cols > MAX_CELLS) return null;
  const view = session.viewport(sheet, 1, 1, rows, cols);
  const cells = new Map((view?.cells ?? []).map((c) => [`${c[0]}:${c[1]}`, c]));

  const widths = new Map<number, number>();
  for (const [min, max, width, hidden] of layout.cols) for (let c = min; c <= Math.min(max, cols); c++) widths.set(c, hidden ? 0 : width);
  const hidden = new Set(layout.rows.filter(([, , h]) => h).map(([r]) => r));
  const heights = new Map(layout.rows.map(([r, h]) => [r, h]));
  const shownCols = Array.from({ length: cols }, (_, i) => i + 1).filter((c) => widths.get(c) !== 0);

  const el = document.createElement("table");
  el.className = gridlines ? "print-sheet lined" : "print-sheet";
  const group = el.appendChild(document.createElement("colgroup"));
  let total = 0;
  for (const c of shownCols) {
    const width = widths.get(c) ?? layout.defaultColWidth;
    group.appendChild(document.createElement("col")).style.width = `${width}px`;
    total += width;
  }
  el.style.width = `${total}px`;

  // Frozen rows go in the table's head, which is repeated on every page,
  // unless a merge reaches across the freeze line.
  const frozen = layout.merges.some(([r1, , r2]) => r1 <= layout.frozenRows && r2 > layout.frozenRows) ? 0 : layout.frozenRows;
  const head = frozen > 0 ? el.appendChild(document.createElement("thead")) : null;
  const body = el.appendChild(document.createElement("tbody"));
  for (let r = 1; r <= rows; r++) {
    if (hidden.has(r)) continue;
    const tr = (head && r <= frozen ? head : body).appendChild(document.createElement("tr"));
    tr.style.height = `${heights.get(r) ?? layout.defaultRowHeight}px`;
    for (const c of shownCols) {
      const merge = layout.merges.find(([r1, c1, r2, c2]) => r >= r1 && r <= r2 && c >= c1 && c <= c2);
      // A merge is drawn once, at its first cell that shows.
      let spanRows = 1;
      let spanCols = 1;
      let at = `${r}:${c}`;
      if (merge) {
        const [r1, c1, r2, c2] = merge;
        const inRows = Array.from({ length: r2 - r1 + 1 }, (_, i) => r1 + i).filter((x) => !hidden.has(x));
        const inCols = shownCols.filter((x) => x >= c1 && x <= c2);
        if (r !== inRows[0] || c !== inCols[0]) continue;
        spanRows = inRows.length;
        spanCols = inCols.length;
        at = `${r1}:${c1}`;
      }
      const td = tr.appendChild(document.createElement("td"));
      if (spanRows > 1) td.rowSpan = spanRows;
      if (spanCols > 1) td.colSpan = spanCols;
      const cell = cells.get(at);
      if (!cell) continue;
      td.textContent = cell[2];
      dress(td, view!.styles[cell[4]] ?? {}, cell[3] === "n");
    }
  }
  return el;
}

/** The charts and images of a sheet, placed as they float over the cells. */
function pictures(session: Session, sheet: number): HTMLImageElement[] {
  const layout = session.layout(sheet);
  if (!layout) return [];
  const width = (c: number) => {
    const col = layout.cols.find(([min, max]) => c >= min && c <= max);
    return col ? (col[3] ? 0 : col[2]) : layout.defaultColWidth;
  };
  const rows = new Map(layout.rows.map(([r, h, hidden]) => [r, hidden ? 0 : h]));
  const before = (n: number, size: (i: number) => number) => Array.from({ length: n - 1 }, (_, i) => size(i + 1)).reduce((a, b) => a + b, 0);
  return session
    .extras()
    .filter((e) => e.sheet === sheet && (e.kind === "chart" || e.kind === "image") && e.value?.anchor)
    .map((e) => {
      const v = e.value as ChartValue | ImageValue;
      const img = document.createElement("img");
      img.alt = (v as ChartValue).title ?? "";
      img.src = e.kind === "chart" ? chartImage(session, sheet, v as ChartValue) : (v as ImageValue).src;
      img.style.left = `${before(v.anchor.c, width) + (v.dx ?? 0)}px`;
      img.style.top = `${before(v.anchor.r, (r) => rows.get(r) ?? layout.defaultRowHeight) + (v.dy ?? 0)}px`;
      img.style.width = `${v.w}px`;
      img.style.height = `${v.h}px`;
      return img;
    });
}

export interface PrintOptions {
  landscape: boolean;
  /** Shrinks a sheet wider than the paper until it fits. */
  fitWidth: boolean;
  gridlines: boolean;
}

const MARGIN_MM = 10;

/** Opens the browser's print dialog on the sheet. False when it is too large. */
export function printSheet(session: Session, sheet: number, { landscape, fitWidth, gridlines }: PrintOptions): boolean {
  const sheetTable = table(session, sheet, gridlines);
  if (!sheetTable) return false;
  document.querySelector(".print-root")?.remove();
  const root = document.createElement("div");
  root.className = "print-root";
  const paper = root.appendChild(document.createElement("div"));
  const floating = pictures(session, sheet);
  paper.append(sheetTable, ...floating);
  // Room for what floats past the last used cell.
  paper.style.minHeight = `${Math.max(0, ...floating.map((i) => parseFloat(i.style.top) + parseFloat(i.style.height)))}px`;
  document.body.append(root);
  const style = root.appendChild(document.createElement("style"));
  style.textContent = `@page{size:A4 ${landscape ? "landscape" : "portrait"};margin:${MARGIN_MM}mm}`;
  if (fitWidth) {
    // A4's side that lies across the paper, inside the margins, in CSS pixels.
    const room = (((landscape ? 297 : 210) - 2 * MARGIN_MM) * 96) / 25.4;
    const wide = Math.max(parseFloat(sheetTable.style.width), ...floating.map((i) => parseFloat(i.style.left) + parseFloat(i.style.width)));
    if (wide > room) paper.style.zoom = String(room / wide);
  }
  window.addEventListener("afterprint", () => root.remove(), { once: true });
  // A picture not yet decoded would print as a blank.
  void Promise.allSettled(floating.map((i) => i.decode())).then(() => window.print());
  return true;
}
