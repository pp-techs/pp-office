// Drawing a sheet on the canvas.

import type { CommentValue, FilterValue, RichValue, ValidationValue } from "../extras";
import { DEFAULT_SHEET_FONT, ensureFont, stack } from "../fonts";
import { colName, MAX_COL, MAX_ROW, type BorderSpec, type Rect, type RStyle, type VCell } from "../types";
import type { GridView } from "./grid-view";

/** Pixels for a point of font size, as in Google Sheets and Excel at 100%:
 * 10 pt is 13.3 px. */
export const FONT_SCALE = 4 / 3;
/** The size of text that has none of its own, as the server leaves it out. */
export const DEFAULT_FONT_SIZE = 10;
/** Space between a cell's edge and its text, as in Google Sheets. */
export const CELL_PAD = 3;
/** The distance between wrapped lines, for each pixel of font size. */
export const LINE_HEIGHT = 1.2;
const GRID = "#e1e3e6";
const HEADER_BG = "#f6f8f9";
const HEADER_LINE = "#c9ccd1";
const HEADER_TEXT = "#5f6368";
/** The thick gray bar where the frozen rows and columns end. */
const FREEZE_BAR = "#c4c7c5";
const SELECT = "#1a73e8";
/** How far left of the view cells are read, so long text can run into it. */
const OVERFLOW_COLS = 12;

export const REF_COLORS = ["#d93025", "#1a73e8", "#188038", "#e37400", "#9334e6", "#12858d", "#c5221f", "#b06000"];

const ICONS: Record<string, string> = {
  ArrowUp: "↑",
  ArrowRight: "→",
  ArrowDown: "↓",
  ArrowAngleUp: "↗",
  ArrowAngleDown: "↘",
  Circle: "●",
  TriangleUp: "△",
  TriangleDown: "▽",
  TriangleUpFilled: "▲",
  TriangleDownFilled: "▼",
  FlatRectangle: "▬",
  Rhombus: "◆",
  Flag: "⚑",
  Check: "✔",
  Cross: "✖",
  Exclamation: "!",
  Star: "★",
  Heart: "♥",
  ThumbsUp: "👍",
  ThumbsDown: "👎",
};

interface Pane {
  x: number;
  y: number;
  w: number;
  h: number;
  r1: number;
  r2: number;
  c1: number;
  c2: number;
}

export function fontOf(st: RStyle | undefined, zoom: number): string {
  const px = (st?.sz ?? DEFAULT_FONT_SIZE) * FONT_SCALE * zoom;
  const font = `${st?.i ? "italic " : ""}${st?.b ? "bold " : ""}${px}px ${stack(st?.fn ?? DEFAULT_SHEET_FONT)}`;
  ensureFont(font);
  return font;
}

export function wrapLines(ctx: CanvasRenderingContext2D, text: string, width: number): string[] {
  const out: string[] = [];
  for (const para of text.split("\n")) {
    if (para === "" || ctx.measureText(para).width <= width) {
      out.push(para);
      continue;
    }
    let line = "";
    for (const word of para.split(/(\s+)/)) {
      if (ctx.measureText(line + word).width <= width) {
        line += word;
        continue;
      }
      if (line.trim() !== "") out.push(line.trimEnd());
      line = "";
      let rest = word.trimStart();
      // A word longer than the cell is broken where it must be.
      while (rest !== "" && ctx.measureText(rest).width > width) {
        let n = 1;
        while (n < rest.length && ctx.measureText(rest.slice(0, n + 1)).width <= width) n++;
        out.push(rest.slice(0, n));
        rest = rest.slice(n);
      }
      line = rest;
    }
    if (line.trim() !== "" || out.length === 0) out.push(line.trimEnd());
  }
  return out;
}

/** A rich cell's lines, as pieces of text each with its style. Lines are
 * wrapped by the cell's own font, then cut where the runs change. */
function richLines(rich: RichValue, lines: string[], st: RStyle): { text: string; st: RStyle }[][] {
  const styles = rich.runs.map((run) => {
    const { t, b, i, u, st: strike, ...rest } = run;
    const out: RStyle = { ...st, ...rest };
    if (b !== undefined) out.b = b ? 1 : undefined;
    if (i !== undefined) out.i = i ? 1 : undefined;
    if (u !== undefined) out.u = u ? 1 : undefined;
    if (strike !== undefined) out.st = strike ? 1 : undefined;
    return { length: t.length, st: out };
  });
  let at = 0;
  return lines.map((line) => {
    const from = Math.max(at, rich.text.indexOf(line, at));
    at = from + line.length;
    const pieces: { text: string; st: RStyle }[] = [];
    let start = 0;
    for (const run of styles) {
      const a = Math.max(from, start);
      const b = Math.min(at, start + run.length);
      if (a < b) pieces.push({ text: rich.text.slice(a, b), st: run.st });
      start += run.length;
    }
    return pieces;
  });
}

function borderLine(ctx: CanvasRenderingContext2D, spec: BorderSpec, x1: number, y1: number, x2: number, y2: number) {
  const [style, color] = spec;
  ctx.strokeStyle = color;
  ctx.setLineDash([]);
  let width = 1;
  if (style === "medium" || style.startsWith("medium")) width = 2;
  if (style === "thick") width = 3;
  if (style === "dotted") ctx.setLineDash([1, 2]);
  // Excel's finest line, which it draws as fine dots.
  else if (style === "hair") ctx.setLineDash([1, 1]);
  else if (style.includes("dash")) ctx.setLineDash([4, 2]);
  ctx.lineWidth = width;
  const off = width % 2 === 1 ? 0.5 : 0;
  const horizontal = y1 === y2;
  ctx.beginPath();
  if (style === "double") {
    ctx.lineWidth = 1;
    if (horizontal) {
      ctx.moveTo(x1, y1 - 1 + 0.5);
      ctx.lineTo(x2, y2 - 1 + 0.5);
      ctx.moveTo(x1, y1 + 1 + 0.5);
      ctx.lineTo(x2, y2 + 1 + 0.5);
    } else {
      ctx.moveTo(x1 - 1 + 0.5, y1);
      ctx.lineTo(x2 - 1 + 0.5, y2);
      ctx.moveTo(x1 + 1 + 0.5, y1);
      ctx.lineTo(x2 + 1 + 0.5, y2);
    }
  } else if (horizontal) {
    ctx.moveTo(x1, y1 - off);
    ctx.lineTo(x2, y2 - off);
  } else {
    ctx.moveTo(x1 - off, y1);
    ctx.lineTo(x2 - off, y2);
  }
  ctx.stroke();
  ctx.setLineDash([]);
}

export function render(g: GridView) {
  const ctx = g.ctx;
  const W = g.viewW;
  const H = g.viewH;
  const dpr = window.devicePixelRatio || 1;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, W, H);
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, W, H);
  if (!g.layout) return;

  const { HW, HH } = g;
  const FW = g.frozenW();
  const FH = g.frozenH();
  const main = g.visible();

  const panes: Pane[] = [];
  const mainPane = { x: HW + FW, y: HH + FH, w: W - HW - FW, h: H - HH - FH, r1: main.r1, r2: main.r2, c1: main.c1, c2: main.c2 };
  if (mainPane.w > 0 && mainPane.h > 0) panes.push(mainPane);
  if (g.fc > 0) panes.push({ x: HW, y: HH + FH, w: FW, h: H - HH - FH, r1: main.r1, r2: main.r2, c1: 1, c2: g.fc });
  if (g.fr > 0) panes.push({ x: HW + FW, y: HH, w: W - HW - FW, h: FH, r1: 1, r2: g.fr, c1: main.c1, c2: main.c2 });
  if (g.fr > 0 && g.fc > 0) panes.push({ x: HW, y: HH, w: FW, h: FH, r1: 1, r2: g.fr, c1: 1, c2: g.fc });

  for (const p of panes) drawPane(g, p);
  drawHeaders(g, panes);

  // Where the frozen rows and columns end.
  ctx.fillStyle = FREEZE_BAR;
  if (g.fc > 0) ctx.fillRect(HW + FW - 2, 0, 4, H);
  if (g.fr > 0) ctx.fillRect(0, HH + FH - 2, W, 4);
}

// In a pane every column is placed the same way: scrolled in the panes that
// scroll sideways, not in the frozen ones, whichever side of the freeze line
// the column is on. What crosses the line (a merge, a selection) is then one
// box in each pane, cut at the pane's edge, and nothing of the other side's
// cells reaches into it.
function colIn(g: GridView, p: Pane, c: number) {
  return g.colLeftIn(c, p.c1 > g.fc);
}
function rowIn(g: GridView, p: Pane, r: number) {
  return g.rowTopIn(r, p.r1 > g.fr);
}

function drawPane(g: GridView, p: Pane) {
  const ctx = g.ctx;
  const z = g.zoom;
  const session = g.session;
  ctx.save();
  ctx.beginPath();
  ctx.rect(p.x, p.y, p.w, p.h);
  ctx.clip();

  // What to read: the pane, some columns to its left, and every merge that reaches in.
  let fr1 = p.r1;
  let fc1 = Math.max(1, p.c1 - OVERFLOW_COLS);
  let fr2 = p.r2;
  let fc2 = p.c2 + 1;
  const merges = g.merges.filter((m) => m.r1 <= p.r2 && m.r2 >= p.r1 && m.c1 <= p.c2 && m.c2 >= p.c1);
  const inMerge = new Map<number, Rect>();
  for (const m of merges) {
    fr1 = Math.min(fr1, m.r1);
    fc1 = Math.min(fc1, m.c1);
    for (let r = Math.max(m.r1, p.r1 - 1); r <= Math.min(m.r2, p.r2 + 1); r++) {
      for (let c = Math.max(m.c1, fc1); c <= Math.min(m.c2, fc2); c++) inMerge.set(r * 20000 + c, m);
    }
    inMerge.set(m.r1 * 20000 + m.c1, m);
  }
  const vp = session.viewport(g.sheet, fr1, fc1, fr2, fc2);
  if (!vp) {
    ctx.restore();
    return;
  }
  const styles = vp.styles;
  const links = new Set(vp.links.map(([r, c]) => r * 20000 + c));
  const filled = new Set<number>();
  for (const cell of vp.cells) if (cell[2] !== "") filled.add(cell[0] * 20000 + cell[1]);

  const boxOf = (r: number, c: number, m?: Rect) => {
    if (m) {
      const x = colIn(g, p, m.c1);
      const y = rowIn(g, p, m.r1);
      return { x, y, w: colIn(g, p, m.c2) + g.colW(m.c2) - x, h: rowIn(g, p, m.r2) + g.rowH(m.r2) - y };
    }
    return { x: colIn(g, p, c), y: rowIn(g, p, r), w: g.colW(c), h: g.rowH(r) };
  };

  // A cell on the other side of a freeze line is that pane's to draw: here
  // it would show through, or run its text across the line.
  const across = (r: number, c: number) => (c <= g.fc) !== (p.c1 <= g.fc) || (r <= g.fr) !== (p.r1 <= g.fr);

  // Fills that belong to whole columns and rows.
  for (const [min, max, sid] of vp.colStyles) {
    const bg = styles[sid]?.bg;
    if (!bg) continue;
    const a = Math.max(min, p.c1);
    const b = Math.min(max, p.c2);
    if (a > b) continue;
    ctx.fillStyle = bg;
    ctx.fillRect(colIn(g, p, a), p.y, colIn(g, p, b) + g.colW(b) - colIn(g, p, a), p.h);
  }
  for (const [r, sid] of vp.rowStyles) {
    const bg = styles[sid]?.bg;
    if (!bg || r < p.r1 || r > p.r2) continue;
    ctx.fillStyle = bg;
    ctx.fillRect(p.x, rowIn(g, p, r), p.w, g.rowH(r));
  }

  // Gridlines.
  if (g.layout!.gridlines) {
    ctx.fillStyle = GRID;
    for (let c = p.c1; c <= p.c2; c++) {
      const w = g.colW(c);
      if (w > 0) ctx.fillRect(Math.round(colIn(g, p, c) + w) - 1, p.y, 1, p.h);
    }
    for (let r = p.r1; r <= p.r2; r++) {
      const h = g.rowH(r);
      if (h > 0) ctx.fillRect(p.x, Math.round(rowIn(g, p, r) + h) - 1, p.w, 1);
    }
  }

  // Cell fills; a merged area is one box.
  for (const m of merges) {
    const b = boxOf(m.r1, m.c1, m);
    ctx.fillStyle = "#fff";
    ctx.fillRect(b.x, b.y, b.w - 1, b.h - 1);
  }
  for (const cell of vp.cells) {
    const [r, c, , , sid] = cell;
    if (c < p.c1 || c > p.c2 || r < p.r1 || r > p.r2) {
      if (!inMerge.has(r * 20000 + c)) continue;
    }
    const bg = styles[sid]?.bg;
    if (!bg) continue;
    const m = inMerge.get(r * 20000 + c);
    if (m && (m.r1 !== r || m.c1 !== c)) continue;
    const b = boxOf(r, c, m);
    if (b.w <= 0 || b.h <= 0) continue;
    ctx.fillStyle = bg;
    ctx.fillRect(Math.round(b.x), Math.round(b.y), Math.round(b.w), Math.round(b.h));
  }

  // Validations decide how some cells are drawn.
  const validations = session.extrasOf(g.sheet, "validation").map((e) => e.value as ValidationValue);
  const ruleAt = (r: number, c: number) => validations.find((v) => v.rect && r >= v.rect.r1 && r <= v.rect.r2 && c >= v.rect.c1 && c <= v.rect.c2);
  const filters = session.extrasOf(g.sheet, "filter").map((e) => e.value as FilterValue);
  const filterHead = (r: number, c: number) => filters.find((f) => f.rect && r === f.rect.r1 && c >= f.rect.c1 && c <= f.rect.c2);

  const rich = new Map<number, RichValue>();
  for (const e of session.extrasOf(g.sheet, "rich")) {
    const v = e.value as RichValue;
    if (v.rect && v.runs) rich.set(v.rect.r1 * 20000 + v.rect.c1, v);
  }

  // Text.
  let lastFont = "";
  for (const cell of vp.cells) {
    const [r, c, text, kind, sid, extra] = cell as VCell;
    if (r < p.r1 || r > p.r2 || across(r, c)) {
      if (!inMerge.has(r * 20000 + c)) continue;
    }
    const key = r * 20000 + c;
    const m = inMerge.get(key);
    if (m && (m.r1 !== r || m.c1 !== c)) continue;
    const b = boxOf(r, c, m);
    if (b.w <= 0 || b.h <= 0) continue;
    const st: RStyle = styles[sid] ?? {};
    const pad = CELL_PAD * z;

    if (extra?.bar) {
      const bar = extra.bar;
      const inner = b.w - 4;
      const axis = b.x + 2 + inner * Math.max(0, Math.min(1, bar.axis));
      const len = inner * Math.max(-1, Math.min(1, bar.v));
      ctx.fillStyle = (bar.v < 0 ? bar.neg : bar.color) ?? "#63a4f7";
      ctx.globalAlpha = 0.55;
      ctx.fillRect(len >= 0 ? axis : axis + len, b.y + 2, Math.abs(len), b.h - 5);
      ctx.globalAlpha = 1;
      if (!bar.show) continue;
    }

    const rule = validations.length ? ruleAt(r, c) : undefined;
    if (rule?.type === "checkbox" && (kind === "b" || text === "")) {
      drawCheckbox(ctx, b.x + b.w / 2, b.y + b.h / 2, 14 * z, text.toUpperCase() === "TRUE");
      continue;
    }
    if (text === "" && !extra?.icon) continue;

    const font = fontOf(st, z);
    if (font !== lastFont) {
      ctx.font = font;
      lastFont = font;
    }
    const px = (st.sz ?? DEFAULT_FONT_SIZE) * FONT_SCALE * z;
    const lineH = Math.round(px * LINE_HEIGHT);
    const isLink = links.has(key);
    let align = st.ha ?? (kind === "n" ? "r" : kind === "s" ? "l" : "c");
    let shown = text;
    let rightPad = pad;
    let leftPad = pad;
    if (rule && (rule.type === "list" || rule.type === "range")) rightPad += 14 * z;
    if (filterHead(r, c)) rightPad += 16 * z;
    if (extra?.icon) {
      if (!extra.icon.show) shown = "";
      leftPad += 16 * z;
    }
    const avail = b.w - leftPad - rightPad;
    let lines: string[];
    let clipX = b.x;
    let clipW = b.w;
    if (st.wr) {
      lines = wrapLines(ctx, shown, Math.max(avail, 8));
    } else {
      lines = shown.split("\n");
      const tw = Math.max(...lines.map((l) => ctx.measureText(l).width));
      if (tw > avail) {
        if (kind === "n") {
          const n = Math.max(1, Math.floor(avail / ctx.measureText("#").width));
          lines = ["#".repeat(n)];
          align = "l";
        } else if (kind === "s" && !m && !rule && !extra?.icon) {
          // Text runs over the empty cells beside it.
          const need = tw - avail;
          if (align === "l") {
            let cc = c;
            let got = 0;
            while (got < need && cc < fc2 + 4 && !filled.has(r * 20000 + cc + 1) && !inMerge.has(r * 20000 + cc + 1)) {
              cc++;
              got += g.colW(cc);
            }
            clipW = b.w + got;
          } else if (align === "r") {
            let cc = c;
            let got = 0;
            while (got < need && cc > 1 && !filled.has(r * 20000 + cc - 1) && !inMerge.has(r * 20000 + cc - 1)) {
              cc--;
              got += g.colW(cc);
            }
            clipX = b.x - got;
            clipW = b.w + got;
          } else {
            // Centred: half on each side, as far as the cells there are empty.
            let left = c;
            let right = c;
            let gotL = 0;
            let gotR = 0;
            while (gotL < need / 2 && left > 1 && !filled.has(r * 20000 + left - 1) && !inMerge.has(r * 20000 + left - 1)) {
              left--;
              gotL += g.colW(left);
            }
            while (gotR < need / 2 && right < fc2 + 4 && !filled.has(r * 20000 + right + 1) && !inMerge.has(r * 20000 + right + 1)) {
              right++;
              gotR += g.colW(right);
            }
            clipX = b.x - gotL;
            clipW = b.w + gotL + gotR;
          }
          if (clipW > b.w) {
            // The gridlines the text crosses are taken out.
            ctx.fillStyle = st.bg ?? "#fff";
            if (clipX < b.x) ctx.fillRect(clipX, b.y, b.x - clipX, b.h - 1);
            if (clipX + clipW > b.x + b.w) ctx.fillRect(b.x + b.w - 1, b.y, clipX + clipW - b.x - b.w, b.h - 1);
          }
        }
      }
    }
    if (clipX + clipW < p.x || clipX > p.x + p.w) continue;

    const total = lines.length * lineH;
    let y0: number;
    if (st.va === "t") y0 = b.y + 2 * z;
    else if (st.va === "m") y0 = b.y + (b.h - total) / 2;
    else y0 = b.y + b.h - total - 2 * z;
    if (total > b.h) y0 = b.y + 1;

    ctx.save();
    ctx.beginPath();
    ctx.rect(clipX, b.y, clipW - 1, b.h - 1);
    ctx.clip();
    if (extra?.icon) {
      ctx.fillStyle = extra.icon.color ?? "#5f6368";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(ICONS[extra.icon.icon] ?? "●", b.x + pad, b.y + b.h / 2);
    }
    const color = isLink && !st.fc ? "#1155cc" : st.fc ?? "#1f1f1f";
    ctx.fillStyle = color;
    ctx.textBaseline = "middle";
    ctx.textAlign = align === "l" ? "left" : align === "r" ? "right" : "center";
    const tx = align === "l" ? b.x + leftPad : align === "r" ? b.x + b.w - rightPad : b.x + leftPad + avail / 2;
    const parts = rich.get(key);
    if (parts && parts.text === text && shown === text) {
      ctx.textAlign = "left";
      richLines(parts, lines, st).forEach((pieces, i) => {
        const ly = Math.round(y0 + i * lineH + lineH / 2);
        const widths = pieces.map((piece) => {
          ctx.font = fontOf(piece.st, z);
          return ctx.measureText(piece.text).width;
        });
        const total = widths.reduce((a, w) => a + w, 0);
        let x = align === "l" ? tx : align === "r" ? tx - total : tx - total / 2;
        pieces.forEach((piece, n) => {
          const size = (piece.st.sz ?? DEFAULT_FONT_SIZE) * FONT_SCALE * z;
          ctx.font = fontOf(piece.st, z);
          ctx.fillStyle = piece.st.fc ?? color;
          ctx.fillText(piece.text, x, ly);
          if (piece.st.u) ctx.fillRect(x, ly + size * 0.5, widths[n], Math.max(1, size / 14));
          if (piece.st.st) ctx.fillRect(x, ly, widths[n], Math.max(1, size / 14));
          x += widths[n];
        });
      });
      lastFont = "";
      ctx.restore();
      continue;
    }
    for (let i = 0; i < lines.length; i++) {
      const ly = Math.round(y0 + i * lineH + lineH / 2);
      ctx.fillText(lines[i], tx, ly);
      if (st.u || st.st || isLink) {
        const lw = ctx.measureText(lines[i]).width;
        const lx = align === "l" ? tx : align === "r" ? tx - lw : tx - lw / 2;
        ctx.strokeStyle = color;
        ctx.lineWidth = Math.max(1, px / 14);
        ctx.beginPath();
        if (st.u || isLink) {
          ctx.moveTo(lx, ly + px * 0.5);
          ctx.lineTo(lx + lw, ly + px * 0.5);
        }
        if (st.st) {
          ctx.moveTo(lx, ly);
          ctx.lineTo(lx + lw, ly);
        }
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  // Borders.
  for (const cell of vp.cells) {
    const [r, c, , , sid] = cell;
    if (c < p.c1 - 1 || c > p.c2 + 1 || r < p.r1 - 1 || r > p.r2 + 1 || across(r, c)) continue;
    const st = styles[sid];
    if (!st || !(st.bt || st.br || st.bb || st.bl)) continue;
    // A merged area is one box. Its first cell's borders go round all of it;
    // the others only add the edges they have on its outline, since the lines
    // between the cells under it are gone.
    const m = inMerge.get(r * 20000 + c) ?? g.mergeAt(r, c);
    const first = !m || (r === m.r1 && c === m.c1);
    const x = Math.round(colIn(g, p, first && m ? m.c1 : c));
    const y = Math.round(rowIn(g, p, first && m ? m.r1 : r));
    const w = Math.round(colIn(g, p, first && m ? m.c2 : c) + g.colW(first && m ? m.c2 : c)) - x;
    const h = Math.round(rowIn(g, p, first && m ? m.r2 : r) + g.rowH(first && m ? m.r2 : r)) - y;
    if (w <= 0 || h <= 0) continue;
    if (st.bt && (first || r === m!.r1)) borderLine(ctx, st.bt, x - 1, y, x + w, y);
    if (st.bb && (first || r === m!.r2)) borderLine(ctx, st.bb, x - 1, y + h, x + w, y + h);
    if (st.bl && (first || c === m!.c1)) borderLine(ctx, st.bl, x, y - 1, x, y + h);
    if (st.br && (first || c === m!.c2)) borderLine(ctx, st.br, x + w, y - 1, x + w, y + h);
  }
  ctx.lineWidth = 1;

  // Marks the page adds: dropdown arrows, filter buttons, comment corners.
  for (const v of validations) {
    if (!v.rect || (v.type !== "list" && v.type !== "range")) continue;
    for (let r = Math.max(v.rect.r1, p.r1); r <= Math.min(v.rect.r2, p.r2); r++) {
      for (let c = Math.max(v.rect.c1, p.c1); c <= Math.min(v.rect.c2, p.c2); c++) {
        const m = inMerge.get(r * 20000 + c);
        if (m && (m.r1 !== r || m.c1 !== c)) continue;
        const b = boxOf(r, c, m);
        if (b.w < 20 * z || b.h <= 0) continue;
        drawCaret(ctx, b.x + b.w - 10 * z, b.y + b.h / 2, 4 * z, "#5f6368");
      }
    }
  }
  for (const f of filters) {
    if (!f.rect || f.rect.r1 < p.r1 || f.rect.r1 > p.r2) continue;
    for (let c = Math.max(f.rect.c1, p.c1); c <= Math.min(f.rect.c2, p.c2); c++) {
      const b = boxOf(f.rect.r1, c);
      if (b.w < 22 * z || b.h <= 0) continue;
      const active = (f.cols?.[String(c - f.rect.c1)]?.length ?? 0) > 0;
      const s = 16 * z;
      const bx = b.x + b.w - s - 3 * z;
      const by = b.y + (b.h - s) / 2;
      ctx.fillStyle = active ? "#188038" : "#fff";
      ctx.strokeStyle = active ? "#188038" : "#9aa0a6";
      roundRect(ctx, bx, by, s, s, 3 * z);
      ctx.fill();
      ctx.stroke();
      drawFunnel(ctx, bx + s / 2, by + s / 2, s * 0.3, active ? "#fff" : "#5f6368");
    }
    // The filtered range is outlined.
    const a = clampRect(f.rect, p);
    if (a) {
      const x = colIn(g, p, a.c1);
      const y = rowIn(g, p, a.r1);
      ctx.strokeStyle = "#188038";
      ctx.lineWidth = 1;
      ctx.strokeRect(x - 0.5, y - 0.5, colIn(g, p, a.c2) + g.colW(a.c2) - x, rowIn(g, p, a.r2) + g.rowH(a.r2) - y);
    }
  }
  for (const e of session.extrasOf(g.sheet, "comment")) {
    const v = e.value as CommentValue;
    if (!v.anchor || v.resolved) continue;
    const { r, c } = v.anchor;
    if (r < p.r1 || r > p.r2 || c < p.c1 || c > p.c2) continue;
    const m = inMerge.get(r * 20000 + c) ?? g.mergeAt(r, c);
    const b = boxOf(r, c, m ?? undefined);
    if (b.w <= 0 || b.h <= 0) continue;
    const s = 7 * z;
    ctx.fillStyle = "#f9ab00";
    ctx.beginPath();
    ctx.moveTo(b.x + b.w - 1 - s, b.y);
    ctx.lineTo(b.x + b.w - 1, b.y);
    ctx.lineTo(b.x + b.w - 1, b.y + s);
    ctx.closePath();
    ctx.fill();
  }

  drawOverlays(g, p);
  ctx.restore();
}

function clampRect(r: Rect, p: Pane): Rect | null {
  const out = { r1: Math.max(r.r1, p.r1 - 1), r2: Math.min(r.r2, p.r2 + 1), c1: Math.max(r.c1, p.c1 - 1), c2: Math.min(r.c2, p.c2 + 1) };
  if (out.r1 > out.r2 || out.c1 > out.c2) return null;
  if (out.r2 < p.r1 || out.r1 > p.r2 || out.c2 < p.c1 || out.c1 > p.c2) return null;
  return out;
}

/** The screen box of the part of `r` that is in or just outside the pane. */
function rangeBox(g: GridView, r: Rect, p: Pane) {
  const a = clampRect(r, p);
  if (!a) return null;
  const x = Math.round(colIn(g, p, a.c1));
  const y = Math.round(rowIn(g, p, a.r1));
  return { x, y, w: Math.round(colIn(g, p, a.c2) + g.colW(a.c2)) - x, h: Math.round(rowIn(g, p, a.r2) + g.rowH(a.r2)) - y };
}

function drawOverlays(g: GridView, p: Pane) {
  const ctx = g.ctx;
  const z = g.zoom;

  // Other people.
  for (const [peerId, sel] of g.session.presence) {
    if (sel.sheet !== g.sheet) continue;
    const peer = g.session.peers.get(peerId);
    if (!peer) continue;
    const range = rangeBox(g, sel, p);
    if (range && (sel.r1 !== sel.r2 || sel.c1 !== sel.c2)) {
      ctx.fillStyle = peer.color + "14";
      ctx.fillRect(range.x, range.y, range.w, range.h);
      ctx.strokeStyle = peer.color;
      ctx.lineWidth = 1;
      ctx.strokeRect(range.x - 0.5, range.y - 0.5, range.w, range.h);
    }
    const m = g.mergeAt(sel.ar, sel.ac);
    const b = rangeBox(g, m ?? { r1: sel.ar, c1: sel.ac, r2: sel.ar, c2: sel.ac }, p);
    if (!b) continue;
    ctx.strokeStyle = peer.color;
    ctx.lineWidth = 2;
    ctx.strokeRect(b.x, b.y, b.w - 1, b.h - 1);
    ctx.font = `500 ${10 * Math.max(1, z)}px Inter, system-ui, sans-serif`;
    const label = peer.name;
    const tw = ctx.measureText(label).width + 8;
    const lh = 15 * Math.max(1, z);
    const ly = b.y - lh >= p.y ? b.y - lh : b.y + b.h - 1;
    ctx.fillStyle = peer.color;
    ctx.fillRect(b.x + b.w - 1 - tw, ly, tw + 1, lh);
    ctx.fillStyle = "#fff";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(label, b.x + b.w - 1 - tw + 4, ly + lh / 2 + 0.5);
  }

  // The cells a formula being typed refers to.
  const refs = g.editRefs();
  for (const ref of refs) {
    const b = rangeBox(g, ref.rect, p);
    if (!b) continue;
    ctx.fillStyle = ref.color + "1a";
    ctx.fillRect(b.x, b.y, b.w, b.h);
    ctx.strokeStyle = ref.color;
    ctx.lineWidth = 2;
    ctx.setLineDash([5, 3]);
    ctx.strokeRect(b.x, b.y, b.w - 1, b.h - 1);
    ctx.setLineDash([]);
  }

  // The selection.
  const sel = g.sel;
  const active = g.mergeAt(sel.ar, sel.ac) ?? { r1: sel.ar, c1: sel.ac, r2: sel.ar, c2: sel.ac };
  for (let i = 0; i < sel.ranges.length; i++) {
    const r = sel.ranges[i];
    const single = r.r1 === active.r1 && r.r2 === active.r2 && r.c1 === active.c1 && r.c2 === active.c2;
    const b = rangeBox(g, r, p);
    if (!b) continue;
    if (!single) {
      ctx.fillStyle = "rgba(26,115,232,0.10)";
      ctx.fillRect(b.x, b.y, b.w - 1, b.h - 1);
      ctx.strokeStyle = SELECT;
      ctx.lineWidth = 1;
      ctx.strokeRect(b.x - 0.5, b.y - 0.5, b.w, b.h);
    }
  }
  const ab = rangeBox(g, active, p);
  if (ab && !g.editing) {
    // The active cell shows through the selection's tint.
    const single = sel.ranges.length === 1 && sel.ranges[0].r1 === active.r1 && sel.ranges[0].r2 === active.r2 && sel.ranges[0].c1 === active.c1 && sel.ranges[0].c2 === active.c2;
    ctx.strokeStyle = SELECT;
    ctx.lineWidth = 2;
    ctx.strokeRect(ab.x, ab.y, ab.w - 1, ab.h - 1);
    if (single) drawHandle(g, p, active);
  }
  if (!g.editing && !(sel.ranges.length === 1 && sameRect(sel.ranges[0], active))) {
    drawHandle(g, p, sel.ranges[sel.ranges.length - 1]);
  }

  // Where a fill being dragged will reach.
  if (g.fillPreview) {
    const b = rangeBox(g, g.fillPreview, p);
    if (b) {
      ctx.strokeStyle = "#5f6368";
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      ctx.strokeRect(b.x - 0.5, b.y - 0.5, b.w, b.h);
      ctx.setLineDash([]);
    }
  }

  // What was copied.
  const clip = g.copied();
  if (clip) {
    const b = rangeBox(g, clip, p);
    if (b) {
      ctx.strokeStyle = SELECT;
      ctx.lineWidth = 2;
      ctx.setLineDash([6, 4]);
      ctx.lineDashOffset = -g.antPhase;
      ctx.strokeRect(b.x, b.y, b.w - 1, b.h - 1);
      ctx.setLineDash([]);
      ctx.lineDashOffset = 0;
    }
  }

  // Cells that break a validation rule are marked.
  for (const mark of g.invalidMarks(p.r1, p.c1, p.r2, p.c2)) {
    const b = rangeBox(g, { r1: mark[0], c1: mark[1], r2: mark[0], c2: mark[1] }, p);
    if (!b) continue;
    ctx.fillStyle = "#d93025";
    ctx.beginPath();
    ctx.moveTo(b.x, b.y);
    ctx.lineTo(b.x + 7 * z, b.y);
    ctx.lineTo(b.x, b.y + 7 * z);
    ctx.closePath();
    ctx.fill();
  }
}

function sameRect(a: Rect, b: Rect) {
  return a.r1 === b.r1 && a.c1 === b.c1 && a.r2 === b.r2 && a.c2 === b.c2;
}

function drawHandle(g: GridView, p: Pane, r: Rect) {
  if (!g.session.canWrite || r.r2 >= MAX_ROW || r.c2 >= MAX_COL) return;
  if (r.r2 < p.r1 || r.r2 > p.r2 || r.c2 < p.c1 || r.c2 > p.c2) return;
  const ctx = g.ctx;
  const x = Math.round(colIn(g, p, r.c2) + g.colW(r.c2));
  const y = Math.round(rowIn(g, p, r.r2) + g.rowH(r.r2));
  ctx.fillStyle = "#fff";
  ctx.fillRect(x - 5, y - 5, 8, 8);
  ctx.fillStyle = SELECT;
  ctx.fillRect(x - 4, y - 4, 6, 6);
}

function drawHeaders(g: GridView, panes: Pane[]) {
  const ctx = g.ctx;
  const W = g.viewW;
  const H = g.viewH;
  const { HW, HH } = g;
  const z = g.zoom;
  const sel = g.sel;

  const colState = (c: number) => {
    let s = 0;
    for (const r of sel.ranges) {
      if (c >= r.c1 && c <= r.c2) s = Math.max(s, r.r1 === 1 && r.r2 === MAX_ROW ? 2 : 1);
    }
    return s;
  };
  const rowState = (r: number) => {
    let s = 0;
    for (const x of sel.ranges) {
      if (r >= x.r1 && r <= x.r2) s = Math.max(s, x.c1 === 1 && x.c2 === MAX_COL ? 2 : 1);
    }
    return s;
  };

  ctx.fillStyle = HEADER_BG;
  ctx.fillRect(0, 0, W, HH);
  ctx.fillRect(0, 0, HW, H);
  ctx.font = `${11 * Math.min(1.2, Math.max(0.9, z))}px Inter, system-ui, sans-serif`;
  ctx.textBaseline = "middle";
  ctx.textAlign = "center";

  const colBands = new Map<string, Pane>();
  const rowBands = new Map<string, Pane>();
  for (const p of panes) {
    colBands.set(`${p.c1}:${p.c2}`, p);
    rowBands.set(`${p.r1}:${p.r2}`, p);
  }
  for (const p of colBands.values()) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(p.x, 0, p.w, HH);
    ctx.clip();
    for (let c = p.c1; c <= p.c2; c++) {
      const w = g.colW(c);
      const x = Math.round(g.colLeft(c));
      if (w <= 0) {
        // A hidden column leaves a mark.
        ctx.fillStyle = "#80868b";
        ctx.fillRect(x - 2, 4, 3, HH - 8);
        continue;
      }
      const s = colState(c);
      if (s) {
        ctx.fillStyle = s === 2 ? SELECT : "#e3ebf8";
        ctx.fillRect(x, 0, w, HH);
      }
      ctx.fillStyle = s === 2 ? "#fff" : s === 1 ? "#174ea6" : HEADER_TEXT;
      if (w > 14) ctx.fillText(colName(c), x + w / 2, HH / 2 + 0.5);
      ctx.fillStyle = HEADER_LINE;
      ctx.fillRect(Math.round(x + w) - 1, 0, 1, HH);
    }
    ctx.restore();
  }
  for (const p of rowBands.values()) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, p.y, HW, p.h);
    ctx.clip();
    for (let r = p.r1; r <= p.r2; r++) {
      const h = g.rowH(r);
      const y = Math.round(g.rowTop(r));
      if (h <= 0) {
        ctx.fillStyle = "#80868b";
        ctx.fillRect(4, y - 2, HW - 8, 3);
        continue;
      }
      const s = rowState(r);
      if (s) {
        ctx.fillStyle = s === 2 ? SELECT : "#e3ebf8";
        ctx.fillRect(0, y, HW, h);
      }
      ctx.fillStyle = s === 2 ? "#fff" : s === 1 ? "#174ea6" : HEADER_TEXT;
      if (h > 9) ctx.fillText(String(r), HW / 2, y + h / 2 + 0.5);
      // Arrows beside hidden rows; a click on one shows them (GridView).
      if (h > 9 && r > 1 && g.rowH(r - 1) <= 0) ctx.fillText("▼", 8, y + h / 2 + 0.5);
      if (h > 9 && r < MAX_ROW && g.rowH(r + 1) <= 0) ctx.fillText("▲", 8, y + h / 2 + 0.5);
      ctx.fillStyle = HEADER_LINE;
      ctx.fillRect(0, Math.round(y + h) - 1, HW, 1);
    }
    ctx.restore();
  }
  // The corner.
  ctx.fillStyle = HEADER_BG;
  ctx.fillRect(0, 0, HW, HH);
  ctx.fillStyle = HEADER_LINE;
  ctx.fillRect(HW - 1, 0, 1, H);
  ctx.fillRect(0, HH - 1, W, 1);
  ctx.fillStyle = "#c4c7cc";
  ctx.beginPath();
  ctx.moveTo(HW - 5, HH - 5);
  ctx.lineTo(HW - 5, HH - 15);
  ctx.lineTo(HW - 15, HH - 5);
  ctx.closePath();
  ctx.fill();

  // A column or row being resized.
  if (g.resizeGuide) {
    ctx.fillStyle = SELECT;
    if (g.resizeGuide.axis === "col") ctx.fillRect(Math.round(g.resizeGuide.at) - 1, 0, 2, H);
    else ctx.fillRect(0, Math.round(g.resizeGuide.at) - 1, W, 2);
  }
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawCheckbox(ctx: CanvasRenderingContext2D, cx: number, cy: number, s: number, on: boolean) {
  const x = Math.round(cx - s / 2);
  const y = Math.round(cy - s / 2);
  roundRect(ctx, x, y, s, s, 2);
  if (on) {
    ctx.fillStyle = "#1a73e8";
    ctx.fill();
    ctx.strokeStyle = "#fff";
    ctx.lineWidth = Math.max(1.5, s / 8);
    ctx.beginPath();
    ctx.moveTo(x + s * 0.22, y + s * 0.52);
    ctx.lineTo(x + s * 0.42, y + s * 0.72);
    ctx.lineTo(x + s * 0.78, y + s * 0.3);
    ctx.stroke();
  } else {
    ctx.fillStyle = "#fff";
    ctx.fill();
    ctx.strokeStyle = "#5f6368";
    ctx.lineWidth = 1.5;
    ctx.stroke();
  }
  ctx.lineWidth = 1;
}

function drawCaret(ctx: CanvasRenderingContext2D, cx: number, cy: number, s: number, color: string) {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(cx - s, cy - s / 2);
  ctx.lineTo(cx + s, cy - s / 2);
  ctx.lineTo(cx, cy + s / 2 + 1);
  ctx.closePath();
  ctx.fill();
}

function drawFunnel(ctx: CanvasRenderingContext2D, cx: number, cy: number, s: number, color: string) {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(cx - s, cy - s * 0.8);
  ctx.lineTo(cx + s, cy - s * 0.8);
  ctx.lineTo(cx + s * 0.25, cy);
  ctx.lineTo(cx + s * 0.25, cy + s);
  ctx.lineTo(cx - s * 0.25, cy + s * 0.6);
  ctx.lineTo(cx - s * 0.25, cy);
  ctx.closePath();
  ctx.fill();
}
