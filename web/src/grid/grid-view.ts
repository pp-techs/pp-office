// The sheet on screen: a canvas that draws the visible cells, the selection,
// and one text box that is both the keyboard's target and the cell editor.

import { FunctionHelp } from "./function-help";
import { t } from "../i18n";
import { fontsLoaded } from "../fonts";
import { fits, type FilterValue, type RichValue, type ValidationValue } from "../extras";
import { newId, type Session, type Shift } from "../sync";
import { cellName, colName, inRect, MAX_COL, MAX_ROW, parseRect, rectName, rectOf, type Layout, type Op, type Rect, type RStyle } from "../types";
import { Axis } from "./axis";
import { CELL_PAD, DEFAULT_FONT_SIZE, fontOf, FONT_SCALE, LINE_HEIGHT, REF_COLORS, render, wrapLines } from "./render";
import { fillBox, formatRuns, lookAt, lookRuns, placeCaret, readBox, runsAfterEdit, selectIn, selectionOf, tidyRuns, typeInto, type Look, type Mark, type Run } from "./rich-edit";

export interface Selection {
  /** The last range is the one being extended; the active cell is in it. */
  ranges: Rect[];
  ar: number;
  ac: number;
}

export interface Editing {
  sheet: number;
  row: number;
  col: number;
  original: string;
  /** `quick`: started by typing, arrows leave the cell. `full`: arrows move the caret. */
  mode: "quick" | "full";
  source: "cell" | "bar";
  text: string;
  caret: number;
  /** The reference last put in by clicking cells, so the next click replaces it. */
  point: { start: number; end: number } | null;
}

type Events = {
  selection: () => void;
  edit: () => void;
  view: () => void;
  context: (e: { x: number; y: number; kind: "cell" | "row" | "col" }) => void;
  filter: (e: { id: string; col: number; x: number; y: number }) => void;
  dropdown: (e: { row: number; col: number; x: number; y: number; rule: ValidationValue }) => void;
  hover: (e: { row: number; col: number; x: number; y: number; w: number; h: number } | null) => void;
  command: (name: string) => void;
  notice: (text: string) => void;
};

interface Clip {
  id: string;
  doc: string;
  sheet: number;
  rect: Rect;
  data: unknown;
  cut: boolean;
  text: string;
}

/** What was last copied from a workbook in this tab. */
let clip: Clip | null = null;

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const MAX_PX = 15_000_000;

const REF_RE = /(?:(?:'[^']+'|[A-Za-z_][A-Za-z0-9_.]*)!)?\$?[A-Za-z]{1,3}\$?[0-9]{1,7}(?::\$?[A-Za-z]{1,3}\$?[0-9]{1,7})?/g;

export class GridView {
  readonly scroller: HTMLDivElement;
  readonly spacer: HTMLDivElement;
  readonly canvas: HTMLCanvasElement;
  readonly ctx: CanvasRenderingContext2D;
  readonly overlay: HTMLDivElement;
  /** Where charts and images are placed, in sheet coordinates times zoom. */
  readonly objects: HTMLDivElement;
  private objectsClip: HTMLDivElement;
  readonly input: HTMLTextAreaElement;
  /** The editor for a cell formatted in parts, which a text area cannot show. */
  private box: HTMLDivElement;
  /** That cell's formatting while it is edited: `shown` is what the box's
   * spans were made from, `runs` how the text looks now. */
  private rich: { id: string; value: RichValue; shown: Run[]; runs: Run[] } | null = null;
  /** The box's selection as last seen there. */
  private boxSel: { start: number; end: number } | null = null;

  sheet = 0;
  zoom = 1;
  sel: Selection = { ranges: [{ r1: 1, c1: 1, r2: 1, c2: 1 }], ar: 1, ac: 1 };
  private focusR = 1;
  private focusC = 1;
  editing: Editing | null = null;

  layout: Layout | null = null;
  cols = new Axis(100);
  rows = new Axis(21);
  merges: Rect[] = [];
  fr = 0;
  fc = 0;
  HW = 46;
  HH = 24;
  viewW = 0;
  viewH = 0;
  private extentRows = 200;
  private extentCols = 30;
  private layoutVersion = -1;
  private layoutSheet = -1;

  fillPreview: Rect | null = null;
  resizeGuide: { axis: "col" | "row"; at: number } | null = null;
  antPhase = 0;

  private raf = 0;
  private listeners: { [K in keyof Events]: Set<Events[K]> } = {
    selection: new Set(),
    edit: new Set(),
    view: new Set(),
    context: new Set(),
    filter: new Set(),
    dropdown: new Set(),
    hover: new Set(),
    command: new Set(),
    notice: new Set(),
  };
  private cleanup: (() => void)[] = [];
  private drag: null | {
    kind: "cells" | "cols" | "rows" | "fill" | "resizeCol" | "resizeRow" | "point" | "moveCols" | "moveRows";
    index?: number;
    start?: number;
    size?: number;
    x: number;
    y: number;
    timer?: number;
  } = null;
  private hoverKey = "";
  private help: FunctionHelp;
  private allowedCache = new Map<string, { version: number; values: string[] }>();

  constructor(readonly host: HTMLElement, public session: Session) {
    host.classList.add("grid-host");
    this.canvas = document.createElement("canvas");
    this.canvas.className = "grid-canvas";
    this.scroller = document.createElement("div");
    this.scroller.className = "grid-scroll";
    this.spacer = document.createElement("div");
    this.scroller.appendChild(this.spacer);
    this.overlay = document.createElement("div");
    this.overlay.className = "grid-overlay";
    this.objectsClip = document.createElement("div");
    this.objectsClip.className = "grid-objects-clip";
    this.objects = document.createElement("div");
    this.objects.className = "grid-objects";
    this.objectsClip.appendChild(this.objects);
    this.input = document.createElement("textarea");
    this.input.className = "grid-input idle";
    this.input.spellcheck = false;
    this.input.autocapitalize = "off";
    this.input.setAttribute("autocomplete", "off");
    this.input.setAttribute("autocorrect", "off");
    this.input.setAttribute("aria-label", t("Ô đang chọn"));
    this.box = document.createElement("div");
    this.box.className = "grid-input grid-rich idle";
    try {
      this.box.contentEditable = "plaintext-only";
    } catch {
      this.box.contentEditable = "true";
    }
    this.box.spellcheck = false;
    this.box.setAttribute("role", "textbox");
    this.box.setAttribute("aria-multiline", "true");
    this.box.setAttribute("aria-label", t("Ô đang chọn"));
    this.overlay.append(this.objectsClip, this.input, this.box);
    this.help = new FunctionHelp(this.overlay, (name, typed) => {
      const ed = this.editing;
      if (!ed) return;
      const open = this.input.value[ed.caret] === "(" ? "" : "(";
      this.input.setRangeText(name + open, ed.caret - typed, ed.caret, "end");
      this.onInput();
    });
    host.append(this.canvas, this.scroller, this.overlay);
    this.ctx = this.canvas.getContext("2d", { alpha: false })!;

    const sheets = session.sheets();
    this.sheet = (sheets.find((s) => !s.hidden) ?? sheets[0])?.id ?? 0;

    const on = (el: EventTarget, type: string, fn: (e: any) => void, opts?: AddEventListenerOptions) => {
      el.addEventListener(type, fn, opts);
      this.cleanup.push(() => el.removeEventListener(type, fn, opts));
    };
    on(this.scroller, "scroll", () => this.onScroll(), { passive: true });
    on(this.scroller, "mousedown", (e) => this.onMouseDown(e));
    on(this.scroller, "dblclick", (e) => this.onDoubleClick(e));
    on(this.scroller, "mousemove", (e) => this.onHoverMove(e));
    on(this.scroller, "mouseleave", () => this.setHover(null));
    on(this.scroller, "contextmenu", (e) => this.onContextMenu(e));
    on(this.overlay, "wheel", (e: WheelEvent) => this.scroller.scrollBy(e.deltaX, e.deltaY), { passive: true });
    on(this.input, "keydown", (e) => this.onKeyDown(e));
    on(this.input, "input", () => this.onInput());
    on(this.input, "compositionstart", () => {
      if (!this.editing) this.beginEdit("", "quick", "cell", false);
    });
    on(this.input, "copy", (e) => this.onCopy(e, false));
    on(this.input, "cut", (e) => this.onCopy(e, true));
    on(this.input, "paste", (e) => this.onPaste(e));
    on(this.input, "select", () => this.trackCaret());
    on(this.input, "keyup", () => this.trackCaret());
    on(this.input, "mouseup", () => this.trackCaret());
    on(this.box, "keydown", (e) => this.onKeyDown(e));
    on(this.box, "input", () => this.onBoxInput());
    on(this.box, "keyup", () => this.trackCaret());
    on(this.box, "mouseup", () => this.trackCaret());
    on(this.box, "paste", (e: ClipboardEvent) => {
      e.preventDefault();
      this.typeInBox((e.clipboardData?.getData("text/plain") ?? "").replace(/\r\n?/g, "\n"));
    });
    on(this.box, "drop", (e: DragEvent) => e.preventDefault());
    on(document, "selectionchange", () => {
      if (document.activeElement !== this.box || !this.boxShown()) return;
      const at = selectionOf(this.box);
      if (!at || (this.boxSel && at.start === this.boxSel.start && at.end === this.boxSel.end)) return;
      this.boxSel = at;
      // The toolbar shows how the selected part looks.
      this.emit("edit");
    });
    const ro = new ResizeObserver(() => this.resize());
    ro.observe(host);
    this.cleanup.push(() => ro.disconnect());
    this.cleanup.push(session.on("shift", (shifts) => this.follow(shifts)));
    this.cleanup.push(session.on("change", () => this.onChange()));
    this.cleanup.push(session.on("peers", () => this.invalidate()));
    this.cleanup.push(session.on("reloaded", () => this.onChange()));
    void document.fonts?.ready.then(() => this.invalidate());
    // A web font arrives after the first drawing.
    this.cleanup.push(fontsLoaded(() => this.invalidate()));

    this.resize();
    this.announce();
  }

  destroy() {
    cancelAnimationFrame(this.raf);
    for (const fn of this.cleanup) fn();
    this.host.replaceChildren();
  }

  on<K extends keyof Events>(event: K, fn: Events[K]): () => void {
    this.listeners[event].add(fn);
    return () => this.listeners[event].delete(fn);
  }

  private emit<K extends keyof Events>(event: K, ...args: Parameters<Events[K]>) {
    for (const fn of [...this.listeners[event]]) (fn as (...a: any[]) => void)(...args);
  }

  focus() {
    const target = this.boxShown() ? this.box : this.input;
    if (document.activeElement !== target) target.focus({ preventScroll: true });
  }

  private boxShown(): boolean {
    return !!this.rich && !this.box.classList.contains("idle");
  }

  // ---- geometry ----

  private refreshLayout() {
    if (this.layoutVersion === this.session.version && this.layoutSheet === this.sheet) return;
    this.layoutVersion = this.session.version;
    this.layoutSheet = this.sheet;
    const l = this.session.layout(this.sheet);
    this.layout = l;
    if (!l) return;
    const colOver: [number, number][] = [];
    for (const [min, max, w, hidden] of l.cols) for (let c = min; c <= max; c++) colOver.push([c, hidden ? 0 : w]);
    this.cols = new Axis(l.defaultColWidth, colOver);
    this.rows = new Axis(l.defaultRowHeight, l.rows.map(([r, h, hidden]) => [r, hidden ? 0 : h]));
    this.merges = l.merges.map(([r1, c1, r2, c2]) => ({ r1, c1, r2, c2 }));
    this.fr = l.frozenRows;
    this.fc = l.frozenCols;
    this.extentRows = Math.max(this.extentRows, Math.min(MAX_ROW, l.maxRow + 60));
    this.extentCols = Math.max(this.extentCols, Math.min(MAX_COL, l.maxCol + 8));
    this.sizeSpacer();
  }

  private sizeSpacer() {
    const z = this.zoom;
    const digits = String(Math.max(this.extentRows, 1000)).length;
    this.HW = Math.max(46, 16 + digits * 8);
    const w = this.HW + this.cols.pos(this.extentCols + 1) * z + 80;
    const h = this.HH + this.rows.pos(this.extentRows + 1) * z + 60;
    this.spacer.style.width = `${Math.min(MAX_PX, w)}px`;
    this.spacer.style.height = `${Math.min(MAX_PX, h)}px`;
  }

  private resize() {
    const w = this.scroller.clientWidth;
    const h = this.scroller.clientHeight;
    if (w === 0 || h === 0) return;
    this.viewW = w;
    this.viewH = h;
    const dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;
    // Setting the size cleared the canvas: a frame later would show it blank.
    this.draw();
  }

  get sx() {
    return this.scroller.scrollLeft;
  }
  get sy() {
    return this.scroller.scrollTop;
  }
  frozenW() {
    return this.cols.pos(this.fc + 1) * this.zoom;
  }
  frozenH() {
    return this.rows.pos(this.fr + 1) * this.zoom;
  }
  colLeft(c: number) {
    return this.colLeftIn(c, c > this.fc);
  }
  /** Where column `c` starts in a pane that scrolls sideways or in one that
   * does not, whichever side of the freeze line the column is on. */
  colLeftIn(c: number, scrolled: boolean) {
    return this.HW + this.cols.pos(c) * this.zoom - (scrolled ? this.sx : 0);
  }
  colW(c: number) {
    return this.cols.sizeOf(c) * this.zoom;
  }
  rowTop(r: number) {
    return this.rowTopIn(r, r > this.fr);
  }
  /** Where row `r` starts in a pane that scrolls down or in one that does not. */
  rowTopIn(r: number, scrolled: boolean) {
    return this.HH + this.rows.pos(r) * this.zoom - (scrolled ? this.sy : 0);
  }
  rowH(r: number) {
    return this.rows.sizeOf(r) * this.zoom;
  }

  /** The rows and columns of the scrolling part that are on screen. */
  visible(): Rect {
    const z = this.zoom;
    const c1 = Math.max(this.fc + 1, this.cols.at((this.frozenW() + this.sx) / z));
    const c2 = Math.min(MAX_COL, this.cols.at((this.viewW - this.HW + this.sx) / z));
    const r1 = Math.max(this.fr + 1, this.rows.at((this.frozenH() + this.sy) / z));
    const r2 = Math.min(MAX_ROW, this.rows.at((this.viewH - this.HH + this.sy) / z));
    return { r1, c1, r2: Math.max(r1, r2), c2: Math.max(c1, c2) };
  }

  private colAt(x: number): number {
    const z = this.zoom;
    const inFrozen = x < this.HW + this.frozenW();
    return Math.min(MAX_COL, this.cols.at((x - this.HW + (inFrozen ? 0 : this.sx)) / z));
  }

  private rowAt(y: number): number {
    const z = this.zoom;
    const inFrozen = y < this.HH + this.frozenH();
    return Math.min(MAX_ROW, this.rows.at((y - this.HH + (inFrozen ? 0 : this.sy)) / z));
  }

  mergeAt(r: number, c: number): Rect | null {
    for (const m of this.merges) if (r >= m.r1 && r <= m.r2 && c >= m.c1 && c <= m.c2) return m;
    return null;
  }

  /** The box of a cell (its whole merge) relative to the grid's corner. */
  cellBox(r: number, c: number) {
    const m = this.mergeAt(r, c) ?? { r1: r, c1: c, r2: r, c2: c };
    const x = this.colLeft(m.c1);
    const y = this.rowTop(m.r1);
    return { x, y, w: this.colLeft(m.c2) + this.colW(m.c2) - x, h: this.rowTop(m.r2) + this.rowH(m.r2) - y };
  }

  /** The same box in the page's coordinates, for menus and popovers. */
  cellClientBox(r: number, c: number) {
    const b = this.cellBox(r, c);
    const host = this.host.getBoundingClientRect();
    return { x: host.left + b.x, y: host.top + b.y, w: b.w, h: b.h };
  }

  private expand(rect: Rect): Rect {
    if ((rect.r1 === 1 && rect.r2 === MAX_ROW) || (rect.c1 === 1 && rect.c2 === MAX_COL)) return rect;
    let out = { ...rect };
    for (let again = true; again; ) {
      again = false;
      for (const m of this.merges) {
        if (m.r1 <= out.r2 && m.r2 >= out.r1 && m.c1 <= out.c2 && m.c2 >= out.c1) {
          if (m.r1 < out.r1 || m.r2 > out.r2 || m.c1 < out.c1 || m.c2 > out.c2) {
            out = { r1: Math.min(out.r1, m.r1), c1: Math.min(out.c1, m.c1), r2: Math.max(out.r2, m.r2), c2: Math.max(out.c2, m.c2) };
            again = true;
          }
        }
      }
    }
    return out;
  }

  // ---- drawing ----

  invalidate() {
    if (!this.raf) this.raf = requestAnimationFrame(() => this.draw());
  }

  private draw() {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.refreshLayout();
    render(this);
    this.placeObjects();
    this.placeEditor();
  }

  /**
   * Pictures and charts scroll with their cells: one anchored in a frozen row
   * or column stays, the others are cut off at the freeze line.
   */
  placeObjects() {
    const fw = this.frozenW();
    const fh = this.frozenH();
    for (const el of this.objects.children as HTMLCollectionOf<HTMLElement>) {
      const keepX = Number(el.dataset.c) <= this.fc;
      const keepY = Number(el.dataset.r) <= this.fr;
      const cutX = keepX || !this.fc ? 0 : Math.max(0, fw + this.sx - el.offsetLeft);
      const cutY = keepY || !this.fr ? 0 : Math.max(0, fh + this.sy - el.offsetTop);
      el.style.translate = `${keepX ? this.sx : 0}px ${keepY ? this.sy : 0}px`;
      el.style.zIndex = keepX || keepY ? "1" : "";
      // The other sides stay open for the tools that hang off the box.
      el.style.clipPath = cutX || cutY ? `inset(${cutY || -60}px -60px -60px ${cutX || -60}px)` : "";
    }
    this.objectsClip.style.left = `${this.HW}px`;
    this.objectsClip.style.top = `${this.HH}px`;
    this.objects.style.transform = `translate(${-this.sx}px, ${-this.sy}px)`;
  }

  private onScroll() {
    const v = this.visible();
    let grew = false;
    if (v.r2 > this.extentRows - 30 && this.extentRows < MAX_ROW) {
      this.extentRows = Math.min(MAX_ROW, this.extentRows + 300);
      grew = true;
    }
    if (v.c2 > this.extentCols - 4 && this.extentCols < MAX_COL) {
      this.extentCols = Math.min(MAX_COL, this.extentCols + 26);
      grew = true;
    }
    if (grew) this.sizeSpacer();
    this.invalidate();
    this.emit("view");
  }

  private onChange() {
    const sheets = this.session.sheets();
    if (!sheets.some((s) => s.id === this.sheet)) {
      this.sheet = (sheets.find((s) => !s.hidden) ?? sheets[0])?.id ?? 0;
      this.sel = { ranges: [{ r1: 1, c1: 1, r2: 1, c2: 1 }], ar: 1, ac: 1 };
      this.cancelEdit();
      this.announce();
    }
    this.refreshLayout();
    this.invalidate();
    this.emit("view");
  }

  /**
   * Rows or columns were inserted or removed by somebody else: the selection
   * and the cell being typed in stay on the cells they were on.
   */
  private follow(shifts: Shift[]) {
    const index = (s: Shift, i: number, max: number): number | null => {
      if (s.to != null) {
        if (i >= s.at && i < s.at + s.n) return i - s.at + (s.to > s.at ? s.to - s.n : s.to);
        if (i >= s.at + s.n && i < s.to) return i - s.n;
        return i >= s.to && i < s.at ? i + s.n : i;
      }
      if (s.n > 0) return i >= s.at ? Math.min(max, i + s.n) : i;
      const end = s.at - s.n;
      return i < s.at ? i : i < end ? null : i + s.n;
    };
    for (const s of shifts) {
      const rows = s.axis === "rows";
      const max = rows ? MAX_ROW : MAX_COL;
      const ed = this.editing;
      if (ed && ed.sheet === s.sheet) {
        const next = index(s, rows ? ed.row : ed.col, max);
        if (next == null) {
          this.cancelEdit();
          this.emit("notice", t("Ô bạn đang nhập đã bị người khác xoá."));
        } else if (rows) ed.row = next;
        else ed.col = next;
      }
      if (clip && clip.doc === this.session.id && clip.sheet === s.sheet) clip = null;
      if (s.sheet !== this.sheet) continue;
      const point = (i: number) => index(s, i, max) ?? Math.max(1, Math.min(max, s.at));
      const span = (a: number, b: number): [number, number] => {
        if (a === 1 && b === max) return [a, b];
        let lo = index(s, a, max) ?? s.at;
        let hi = index(s, b, max) ?? s.at - 1;
        if (s.to != null && hi < lo) [lo, hi] = [hi, lo];
        return hi < lo ? [Math.min(max, Math.max(1, lo)), Math.min(max, Math.max(1, lo))] : [lo, hi];
      };
      this.sel = {
        ar: rows ? point(this.sel.ar) : this.sel.ar,
        ac: rows ? this.sel.ac : point(this.sel.ac),
        ranges: this.sel.ranges.map((r) => {
          if (rows) {
            const [r1, r2] = span(r.r1, r.r2);
            return { ...r, r1, r2 };
          }
          const [c1, c2] = span(r.c1, r.c2);
          return { ...r, c1, c2 };
        }),
      };
      if (rows) this.focusR = point(this.focusR);
      else this.focusC = point(this.focusC);
    }
    this.announce();
    if (this.editing) this.emit("edit");
  }

  setSheet(id: number) {
    if (id === this.sheet) return;
    if (this.editing) this.commitEdit();
    this.sheet = id;
    this.sel = { ranges: [{ r1: 1, c1: 1, r2: 1, c2: 1 }], ar: 1, ac: 1 };
    this.focusR = 1;
    this.focusC = 1;
    this.extentRows = 200;
    this.extentCols = 30;
    this.layoutSheet = -1;
    this.refreshLayout();
    this.scroller.scrollTo(0, 0);
    this.invalidate();
    this.announce();
    this.emit("view");
  }

  setZoom(z: number) {
    z = Math.max(0.5, Math.min(2, z));
    if (z === this.zoom) return;
    this.zoom = z;
    this.sizeSpacer();
    this.invalidate();
    this.emit("view");
  }

  /** Sheet offsets (unscaled) of a cell's corner, for placing charts and images. */
  cellOrigin(r: number, c: number) {
    this.refreshLayout();
    return { x: this.cols.pos(c), y: this.rows.pos(r) };
  }

  /** The cell at a sheet offset (unscaled). */
  cellAtOffset(x: number, y: number) {
    return { r: this.rows.at(y), c: this.cols.at(x) };
  }

  // ---- selection ----

  primary(): Rect {
    return this.sel.ranges[this.sel.ranges.length - 1];
  }

  private announce() {
    const p = this.primary();
    this.session.setSelection({ sheet: this.sheet, ...p, ar: this.sel.ar, ac: this.sel.ac });
    this.invalidate();
    this.emit("selection");
  }

  select(rect: Rect, active?: { r: number; c: number }, opts: { add?: boolean; reveal?: boolean } = {}) {
    const r = this.expand(rect);
    let ar = active?.r ?? r.r1;
    let ac = active?.c ?? r.c1;
    const m = this.mergeAt(ar, ac);
    if (m) {
      ar = m.r1;
      ac = m.c1;
    }
    this.sel = { ranges: opts.add ? [...this.sel.ranges, r] : [r], ar, ac };
    this.focusR = rect.r2 === ar ? rect.r1 : rect.r2;
    this.focusC = rect.c2 === ac ? rect.c1 : rect.c2;
    if (opts.reveal !== false) this.ensureVisible(ar, ac);
    this.announce();
  }

  selectCell(r: number, c: number) {
    r = Math.max(1, Math.min(MAX_ROW, r));
    c = Math.max(1, Math.min(MAX_COL, c));
    const m = this.mergeAt(r, c);
    this.sel = { ranges: [m ?? { r1: r, c1: c, r2: r, c2: c }], ar: m ? m.r1 : r, ac: m ? m.c1 : c };
    this.focusR = r;
    this.focusC = c;
    this.ensureVisible(r, c);
    this.announce();
  }

  ensureVisible(r: number, c: number) {
    this.refreshLayout();
    const z = this.zoom;
    let grew = false;
    if (r > this.extentRows - 5) {
      this.extentRows = Math.min(MAX_ROW, r + 100);
      grew = true;
    }
    if (c > this.extentCols - 2) {
      this.extentCols = Math.min(MAX_COL, c + 10);
      grew = true;
    }
    if (grew) this.sizeSpacer();
    if (c > this.fc) {
      const left = this.cols.pos(c) * z;
      const right = left + this.cols.sizeOf(c) * z;
      const viewLeft = this.sx + this.frozenW();
      const viewRight = this.sx + this.viewW - this.HW;
      if (left < viewLeft) this.scroller.scrollLeft = left - this.frozenW();
      else if (right > viewRight) this.scroller.scrollLeft = Math.min(left - this.frozenW(), right - (this.viewW - this.HW) + 1);
    }
    if (r > this.fr) {
      const top = this.rows.pos(r) * z;
      const bottom = top + this.rows.sizeOf(r) * z;
      const viewTop = this.sy + this.frozenH();
      const viewBottom = this.sy + this.viewH - this.HH;
      if (top < viewTop) this.scroller.scrollTop = top - this.frozenH();
      else if (bottom > viewBottom) this.scroller.scrollTop = Math.min(top - this.frozenH(), bottom - (this.viewH - this.HH) + 1);
    }
  }

  private nextVisible(axis: Axis, i: number, d: number, max: number): number {
    let n = i + d;
    while (n >= 1 && n <= max && axis.hidden(n)) n += d;
    return n < 1 || n > max ? i : n;
  }

  private filledIn(r1: number, c1: number, r2: number, c2: number, byRow: boolean): Set<number> {
    const vp = this.session.viewport(this.sheet, r1, c1, r2, c2);
    const out = new Set<number>();
    for (const cell of vp?.cells ?? []) if (cell[2] !== "") out.add(byRow ? cell[0] : cell[1]);
    return out;
  }

  private jump(pos: number, d: number, filled: Set<number>, lo: number, hi: number): number {
    let x = pos;
    if (filled.has(x) && filled.has(x + d)) {
      while (filled.has(x + d)) x += d;
      return x;
    }
    x += d;
    while (x > lo && x < hi && !filled.has(x)) x += d;
    return Math.max(lo, Math.min(hi, x));
  }

  private edge(r: number, c: number, dr: number, dc: number): [number, number] {
    const info = this.session.sheet(this.sheet);
    const maxRow = Math.max(info?.maxRow ?? 1, r);
    const maxCol = Math.max(info?.maxCol ?? 1, c);
    if (dc) {
      const filled = this.filledIn(r, 1, r, maxCol + 1, false);
      return [r, this.jump(c, dc, filled, 1, Math.max(maxCol, Math.min(this.extentCols, 26)))];
    }
    const filled = this.filledIn(1, c, maxRow + 1, c, true);
    return [this.jump(r, dr, filled, 1, Math.max(maxRow, Math.min(this.extentRows, 1000))), c];
  }

  move(dr: number, dc: number, opts: { extend?: boolean; jump?: boolean } = {}) {
    this.refreshLayout();
    const { ar, ac } = this.sel;
    if (opts.extend) {
      let r = this.focusR;
      let c = this.focusC;
      if (opts.jump) [r, c] = this.edge(r, c, dr, dc);
      else {
        if (dr) r = this.nextVisible(this.rows, r, dr, MAX_ROW);
        if (dc) c = this.nextVisible(this.cols, c, dc, MAX_COL);
      }
      this.focusR = r;
      this.focusC = c;
      this.sel = { ranges: [this.expand(rectOf(ar, ac, r, c))], ar, ac };
      this.ensureVisible(r, c);
      this.announce();
      return;
    }
    const m = this.mergeAt(ar, ac);
    let r = ar;
    let c = ac;
    if (opts.jump) [r, c] = this.edge(r, c, dr, dc);
    else {
      if (dr > 0) r = this.nextVisible(this.rows, m ? m.r2 : r, 1, MAX_ROW);
      if (dr < 0) r = this.nextVisible(this.rows, m ? m.r1 : r, -1, MAX_ROW);
      if (dc > 0) c = this.nextVisible(this.cols, m ? m.c2 : c, 1, MAX_COL);
      if (dc < 0) c = this.nextVisible(this.cols, m ? m.c1 : c, -1, MAX_COL);
    }
    this.selectCell(r, c);
  }

  /** Enter and Tab: through the cells of a selected range, or on to the next cell. */
  /** Where a run of Tab presses began, and where the last one left the cursor. */
  private tabRun: { sheet: number; start: number; r: number; c: number } | null = null;

  private step(dr: number, dc: number) {
    const p = this.primary();
    const m = this.mergeAt(this.sel.ar, this.sel.ac);
    const single = (p.r1 === p.r2 && p.c1 === p.c2) || (m && m.r1 === p.r1 && m.r2 === p.r2 && m.c1 === p.c1 && m.c2 === p.c2);
    if (single || this.sel.ranges.length > 1 || p.r2 - p.r1 > 100000) {
      // As in Google Sheets: Enter after a row filled with Tab goes under the
      // cell that row began in, unless the cursor was moved some other way.
      const { ar, ac } = this.sel;
      const run = this.tabRun?.sheet === this.sheet && this.tabRun.r === ar && this.tabRun.c === ac ? this.tabRun : null;
      this.tabRun = null;
      if (run && dr > 0 && !dc) {
        this.selectCell(this.nextVisible(this.rows, ar, 1, MAX_ROW), run.start);
        return;
      }
      this.move(dr, dc);
      if (dc) this.tabRun = { sheet: this.sheet, start: run?.start ?? ac, r: this.sel.ar, c: this.sel.ac };
      return;
    }
    let r = this.sel.ar + dr;
    let c = this.sel.ac + dc;
    if (dc > 0 && c > p.c2) {
      c = p.c1;
      r = r >= p.r2 ? p.r1 : r + 1;
    } else if (dc < 0 && c < p.c1) {
      c = p.c2;
      r = r <= p.r1 ? p.r2 : r - 1;
    } else if (dr > 0 && r > p.r2) {
      r = p.r1;
      c = c >= p.c2 ? p.c1 : c + 1;
    } else if (dr < 0 && r < p.r1) {
      r = p.r2;
      c = c <= p.c1 ? p.c2 : c - 1;
    }
    this.sel = { ...this.sel, ar: r, ac: c };
    this.ensureVisible(r, c);
    this.announce();
  }

  // ---- the mouse ----

  private point(e: MouseEvent) {
    const b = this.host.getBoundingClientRect();
    return { x: e.clientX - b.left, y: e.clientY - b.top };
  }

  private hit(x: number, y: number) {
    this.refreshLayout();
    const z = this.zoom;
    const inColHeader = y < this.HH;
    const inRowHeader = x < this.HW;
    const col = inRowHeader ? 0 : this.colAt(x);
    const row = inColHeader ? 0 : this.rowAt(y);
    let resize: { axis: "col" | "row"; index: number } | null = null;
    if (inColHeader && !inRowHeader) {
      const left = this.colLeft(col);
      const right = left + this.colW(col);
      if (right - x <= 5) resize = { axis: "col", index: col };
      else if (x - left <= 4 && col > 1) {
        let prev = col - 1;
        while (prev > 1 && this.cols.hidden(prev)) prev--;
        resize = { axis: "col", index: this.cols.hidden(col - 1) ? col - 1 : prev };
      }
    } else if (inRowHeader && !inColHeader) {
      const top = this.rowTop(row);
      const bottom = top + this.rowH(row);
      if (bottom - y <= 4) resize = { axis: "row", index: row };
      else if (y - top <= 3 && row > 1) resize = { axis: "row", index: row - 1 };
    }
    let handle = false;
    if (!inColHeader && !inRowHeader && this.session.canWrite && !this.editing) {
      const p = this.primary();
      if (p.r2 < MAX_ROW && p.c2 < MAX_COL) {
        const hx = this.colLeft(p.c2) + this.colW(p.c2);
        const hy = this.rowTop(p.r2) + this.rowH(p.r2);
        handle = Math.abs(x - hx) <= 6 && Math.abs(y - hy) <= 6;
      }
    }
    void z;
    return { row, col, inColHeader, inRowHeader, resize, handle };
  }

  private onHoverMove(e: MouseEvent) {
    if (this.drag) return;
    const { x, y } = this.point(e);
    const h = this.hit(x, y);
    let cursor = "cell";
    if (h.resize) cursor = h.resize.axis === "col" ? "col-resize" : "row-resize";
    else if (h.handle) cursor = "crosshair";
    else if (h.inColHeader && h.inRowHeader) cursor = "default";
    else if (h.inColHeader) cursor = "s-resize";
    else if (h.inRowHeader) cursor = "e-resize";
    else if (this.decoAt(x, y, h.row, h.col)) cursor = "pointer";
    this.scroller.style.cursor = cursor;
    if (h.row > 0 && h.col > 0) this.setHover({ row: h.row, col: h.col });
    else this.setHover(null);
  }

  private setHover(cell: { row: number; col: number } | null) {
    const key = cell ? `${cell.row}:${cell.col}` : "";
    if (key === this.hoverKey) return;
    this.hoverKey = key;
    if (!cell) {
      this.emit("hover", null);
      return;
    }
    const m = this.mergeAt(cell.row, cell.col);
    const b = this.cellClientBox(cell.row, cell.col);
    this.emit("hover", { row: m ? m.r1 : cell.row, col: m ? m.c1 : cell.col, ...b });
  }

  /** A button drawn inside a cell: a filter's, a dropdown's, a checkbox. */
  private decoAt(x: number, y: number, row: number, col: number): { kind: "filter"; id: string } | { kind: "dropdown" | "checkbox"; rule: ValidationValue } | null {
    if (row < 1 || col < 1) return null;
    const z = this.zoom;
    const b = this.cellBox(row, col);
    const m = this.mergeAt(row, col);
    const r = m ? m.r1 : row;
    const c = m ? m.c1 : col;
    for (const e of this.session.extrasOf(this.sheet, "filter")) {
      const f = e.value as FilterValue;
      if (f.rect && r === f.rect.r1 && c >= f.rect.c1 && c <= f.rect.c2 && x >= b.x + b.w - 22 * z) return { kind: "filter", id: e.id };
    }
    for (const e of this.session.extrasOf(this.sheet, "validation")) {
      const v = e.value as ValidationValue;
      if (!v.rect || !inRect(v.rect, r, c)) continue;
      if (v.type === "checkbox") {
        if (Math.abs(x - (b.x + b.w / 2)) <= 10 * z && Math.abs(y - (b.y + b.h / 2)) <= 10 * z) return { kind: "checkbox", rule: v };
      } else if ((v.type === "list" || v.type === "range") && x >= b.x + b.w - 20 * z) {
        return { kind: "dropdown", rule: v };
      }
    }
    return null;
  }

  /** Shows the hidden rows next to `row`, when its arrow was clicked. */
  private showHidden(row: number): boolean {
    const step = row > 1 && this.rows.hidden(row - 1) ? -1 : row < MAX_ROW && this.rows.hidden(row + 1) ? 1 : 0;
    if (!step) return false;
    if (this.editing) this.commitEdit();
    let end = row + step;
    while (end + step >= 1 && end + step <= MAX_ROW && this.rows.hidden(end + step)) end += step;
    this.session.apply([{ t: "hideRows", sheet: this.sheet, from: Math.min(row + step, end), to: Math.max(row + step, end), hidden: false }]);
    return true;
  }

  private onMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    if (isMac && e.ctrlKey) return;
    const { x, y } = this.point(e);
    // The scrollbars belong to the browser.
    if (x >= this.scroller.clientWidth || y >= this.scroller.clientHeight) return;
    e.preventDefault();
    const h = this.hit(x, y);

    if (h.inRowHeader && !h.inColHeader && x <= 15 && this.session.canWrite && this.showHidden(h.row)) return;

    if (h.resize) {
      if (this.editing) this.commitEdit();
      const i = h.resize.index;
      this.drag = {
        kind: h.resize.axis === "col" ? "resizeCol" : "resizeRow",
        index: i,
        start: h.resize.axis === "col" ? this.colLeft(i) : this.rowTop(i),
        size: h.resize.axis === "col" ? this.cols.sizeOf(i) : this.rows.sizeOf(i),
        x,
        y,
      };
      this.trackDrag();
      return;
    }

    // While a formula is being typed, cells clicked become references in it.
    if (this.editing && h.row > 0 && h.col > 0 && this.canPoint()) {
      this.pointAnchor = { r: h.row, c: h.col };
      this.insertPoint({ r1: h.row, c1: h.col, r2: h.row, c2: h.col });
      this.drag = { kind: "point", x, y };
      this.trackDrag();
      return;
    }
    if (this.editing) this.commitEdit();
    this.focus();

    if (h.inColHeader && h.inRowHeader) {
      this.select({ r1: 1, c1: 1, r2: MAX_ROW, c2: MAX_COL }, { r: 1, c: 1 }, { reveal: false });
      return;
    }
    const add = isMac ? e.metaKey : e.ctrlKey;
    // Dragging a header that is already selected moves the selected lines.
    const p = this.primary();
    const picked = h.inColHeader
      ? p.r1 === 1 && p.r2 === MAX_ROW && h.col >= p.c1 && h.col <= p.c2
      : h.inRowHeader && p.c1 === 1 && p.c2 === MAX_COL && h.row >= p.r1 && h.row <= p.r2;
    if (picked && !add && !e.shiftKey && this.sel.ranges.length === 1 && this.session.canWrite) {
      this.drag = { kind: h.inColHeader ? "moveCols" : "moveRows", index: h.inColHeader ? h.col : h.row, start: h.inColHeader ? x : y, x, y };
      this.trackDrag();
      return;
    }
    if (h.inColHeader) {
      const from = e.shiftKey ? this.sel.ac : h.col;
      this.dragAnchor = { r: 1, c: from };
      this.select({ r1: 1, c1: Math.min(from, h.col), r2: MAX_ROW, c2: Math.max(from, h.col) }, { r: this.visible().r1, c: from }, { add, reveal: false });
      this.drag = { kind: "cols", x, y };
      this.trackDrag();
      return;
    }
    if (h.inRowHeader) {
      const from = e.shiftKey ? this.sel.ar : h.row;
      this.dragAnchor = { r: from, c: 1 };
      this.select({ r1: Math.min(from, h.row), c1: 1, r2: Math.max(from, h.row), c2: MAX_COL }, { r: from, c: this.visible().c1 }, { add, reveal: false });
      this.drag = { kind: "rows", x, y };
      this.trackDrag();
      return;
    }
    if (h.handle) {
      this.drag = { kind: "fill", x, y };
      this.trackDrag();
      return;
    }
    const deco = this.decoAt(x, y, h.row, h.col);
    if (deco && !e.shiftKey && !add) {
      const m = this.mergeAt(h.row, h.col);
      const r = m ? m.r1 : h.row;
      const c = m ? m.c1 : h.col;
      this.selectCell(r, c);
      const box = this.cellClientBox(r, c);
      if (deco.kind === "filter") this.emit("filter", { id: deco.id, col: c, x: box.x, y: box.y + box.h });
      else if (deco.kind === "dropdown") this.emit("dropdown", { row: r, col: c, x: box.x, y: box.y + box.h, rule: deco.rule });
      else {
        const on = this.session.cell(this.sheet, r, c).text.toUpperCase() === "TRUE";
        this.session.apply([{ t: "input", sheet: this.sheet, cells: [[r, c, on ? "FALSE" : "TRUE"]] }]);
      }
      return;
    }
    if (e.shiftKey) {
      this.dragAnchor = { r: this.sel.ar, c: this.sel.ac };
      this.sel = { ranges: [...this.sel.ranges.slice(0, -1), this.expand(rectOf(this.sel.ar, this.sel.ac, h.row, h.col))], ar: this.sel.ar, ac: this.sel.ac };
      this.focusR = h.row;
      this.focusC = h.col;
      this.announce();
    } else {
      this.dragAnchor = { r: h.row, c: h.col };
      const m = this.mergeAt(h.row, h.col);
      this.select(m ?? { r1: h.row, c1: h.col, r2: h.row, c2: h.col }, { r: h.row, c: h.col }, { add, reveal: false });
      this.focusR = h.row;
      this.focusC = h.col;
    }
    this.drag = { kind: "cells", x, y };
    this.trackDrag();
  }

  private dragAnchor = { r: 1, c: 1 };
  private pointAnchor = { r: 1, c: 1 };

  private trackDrag() {
    const move = (e: MouseEvent) => {
      if (!this.drag) return;
      const p = this.point(e);
      this.drag.x = p.x;
      this.drag.y = p.y;
      this.dragTo();
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      const d = this.drag;
      if (d?.timer) clearInterval(d.timer);
      this.drag = null;
      if (d) this.dragEnd(d);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    // Holding the pointer past an edge keeps scrolling.
    this.drag!.timer = window.setInterval(() => {
      const d = this.drag;
      if (!d || d.kind === "resizeCol" || d.kind === "resizeRow") return;
      let dx = 0;
      let dy = 0;
      if (d.kind !== "rows" && d.kind !== "moveRows") {
        if (d.x > this.viewW - 12) dx = 30;
        else if (d.x < this.HW + this.frozenW() + 4 && this.sx > 0) dx = -30;
      }
      if (d.kind !== "cols" && d.kind !== "moveCols") {
        if (d.y > this.viewH - 12) dy = 26;
        else if (d.y < this.HH + this.frozenH() + 4 && this.sy > 0) dy = -26;
      }
      if (dx || dy) {
        this.scroller.scrollBy(dx, dy);
        this.dragTo();
      }
    }, 40);
  }

  private dragTo() {
    const d = this.drag;
    if (!d) return;
    const x = Math.max(this.HW + 1, Math.min(this.viewW - 1, d.x));
    const y = Math.max(this.HH + 1, Math.min(this.viewH - 1, d.y));
    const row = this.rowAt(y);
    const col = this.colAt(x);
    const a = this.dragAnchor;
    switch (d.kind) {
      case "cells": {
        this.focusR = row;
        this.focusC = col;
        const next = this.expand(rectOf(a.r, a.c, row, col));
        this.sel = { ...this.sel, ranges: [...this.sel.ranges.slice(0, -1), next] };
        this.announce();
        break;
      }
      case "cols":
        this.sel = { ...this.sel, ranges: [...this.sel.ranges.slice(0, -1), { r1: 1, c1: Math.min(a.c, col), r2: MAX_ROW, c2: Math.max(a.c, col) }] };
        this.announce();
        break;
      case "rows":
        this.sel = { ...this.sel, ranges: [...this.sel.ranges.slice(0, -1), { r1: Math.min(a.r, row), c1: 1, r2: Math.max(a.r, row), c2: MAX_COL }] };
        this.announce();
        break;
      case "moveCols":
      case "moveRows": {
        const across = d.kind === "moveCols";
        if (Math.abs((across ? d.x : d.y) - d.start!) < 5) return;
        // Past the middle of a line means after it.
        const line = across ? col : row;
        const begin = across ? this.colLeft(line) : this.rowTop(line);
        const size = across ? this.colW(line) : this.rowH(line);
        d.size = (across ? x : y) > begin + size / 2 ? line + 1 : line;
        this.resizeGuide = { axis: across ? "col" : "row", at: d.size > line ? begin + size : begin };
        this.invalidate();
        break;
      }
      case "point":
        this.insertPoint(rectOf(this.pointAnchor.r, this.pointAnchor.c, row, col));
        break;
      case "fill": {
        const p = this.primary();
        // The fill goes the way the pointer went furthest.
        const down = row > p.r2 ? row - p.r2 : row < p.r1 ? p.r1 - row : 0;
        const across = col > p.c2 ? col - p.c2 : col < p.c1 ? p.c1 - col : 0;
        if (down === 0 && across === 0) this.fillPreview = null;
        else if (down >= across) this.fillPreview = { r1: Math.min(p.r1, row), c1: p.c1, r2: Math.max(p.r2, row), c2: p.c2 };
        else this.fillPreview = { r1: p.r1, c1: Math.min(p.c1, col), r2: p.r2, c2: Math.max(p.c2, col) };
        this.invalidate();
        break;
      }
      case "resizeCol":
        this.resizeGuide = { axis: "col", at: Math.max(d.start! + 3, d.x) };
        this.invalidate();
        break;
      case "resizeRow":
        this.resizeGuide = { axis: "row", at: Math.max(d.start! + 3, d.y) };
        this.invalidate();
        break;
    }
  }

  /** Moves the selected rows or columns before what is now line `to`. */
  moveLines(axis: "rows" | "cols", to: number) {
    const p = this.primary();
    const rows = axis === "rows";
    const at = rows ? p.r1 : p.c1;
    const n = (rows ? p.r2 : p.c2) - at + 1;
    if (to >= at && to <= at + n) return;
    if (!this.session.apply([{ t: rows ? "moveRows" : "moveCols", sheet: this.sheet, at, n, to }])) return;
    const first = to > at ? to - n : to;
    const last = first + n - 1;
    this.select(rows ? { ...p, r1: first, r2: last } : { ...p, c1: first, c2: last }, rows ? { r: first, c: this.sel.ac } : { r: this.sel.ar, c: first }, { reveal: false });
  }

  private dragEnd(d: NonNullable<GridView["drag"]>) {
    switch (d.kind) {
      case "moveCols":
      case "moveRows": {
        const rows = d.kind === "moveRows";
        this.resizeGuide = null;
        this.invalidate();
        if (d.size != null) this.moveLines(rows ? "rows" : "cols", d.size);
        // A click without a drag selects just that line.
        else if (rows) this.select({ r1: d.index!, c1: 1, r2: d.index!, c2: MAX_COL }, { r: d.index!, c: this.visible().c1 }, { reveal: false });
        else this.select({ r1: 1, c1: d.index!, r2: MAX_ROW, c2: d.index! }, { r: this.visible().r1, c: d.index! }, { reveal: false });
        break;
      }
      case "fill": {
        const to = this.fillPreview;
        this.fillPreview = null;
        const p = this.primary();
        if (to) {
          const rows = to.c1 === p.c1 && to.c2 === p.c2;
          const target = rows ? (to.r2 > p.r2 ? to.r2 : to.r1) : to.c2 > p.c2 ? to.c2 : to.c1;
          if (this.session.apply([{ t: "autofill", sheet: this.sheet, rect: p, to: target, axis: rows ? "rows" : "cols" }])) {
            this.sel = { ...this.sel, ranges: [to] };
            this.announce();
          }
        }
        this.invalidate();
        break;
      }
      case "resizeCol": {
        const guide = this.resizeGuide;
        this.resizeGuide = null;
        this.invalidate();
        if (!guide || Math.abs(d.x - (d.start! + d.size! * this.zoom)) < 2) break;
        const width = Math.max(4, Math.round((guide.at - d.start!) / this.zoom));
        this.sizeTracks("col", d.index!, width);
        break;
      }
      case "resizeRow": {
        const guide = this.resizeGuide;
        this.resizeGuide = null;
        this.invalidate();
        if (!guide || Math.abs(d.y - (d.start! + d.size! * this.zoom)) < 2) break;
        const height = Math.max(4, Math.round((guide.at - d.start!) / this.zoom));
        this.sizeTracks("row", d.index!, height);
        break;
      }
      case "point":
        this.refocusEditor();
        break;
    }
  }

  /** The rows or columns a resize of `index` applies to: all the selected ones, if it is one of them. */
  private tracks(axis: "col" | "row", index: number): [number, number][] {
    const spans: [number, number][] = [];
    for (const r of this.sel.ranges) {
      if (axis === "col" && r.r1 === 1 && r.r2 === MAX_ROW) spans.push([r.c1, r.c2]);
      if (axis === "row" && r.c1 === 1 && r.c2 === MAX_COL) spans.push([r.r1, r.r2]);
    }
    return spans.some(([a, b]) => index >= a && index <= b) ? spans : [[index, index]];
  }

  private sizeTracks(axis: "col" | "row", index: number, size: number) {
    const ops: Op[] = this.tracks(axis, index).map(([from, to]) =>
      axis === "col" ? { t: "colWidth", sheet: this.sheet, from, to, width: size } : { t: "rowHeight", sheet: this.sheet, from, to, height: size },
    );
    this.session.apply(ops);
  }

  private onDoubleClick(e: MouseEvent) {
    const { x, y } = this.point(e);
    const h = this.hit(x, y);
    if (h.resize) {
      this.autoFit(h.resize.axis, this.tracks(h.resize.axis, h.resize.index));
      return;
    }
    if (h.row < 1 || h.col < 1 || this.editing) return;
    if (this.decoAt(x, y, h.row, h.col)) return;
    this.beginEdit(null, "full", "cell", true);
  }

  /** Sizes columns to their widest text, rows to their tallest. */
  autoFit(axis: "col" | "row", spans: [number, number][]) {
    const info = this.session.sheet(this.sheet);
    if (!info) return;
    const ctx = this.ctx;
    const ops: Op[] = [];
    ctx.save();
    for (const [from, to] of spans) {
      const last = Math.min(to, axis === "col" ? info.maxCol : info.maxRow);
      for (let i = from; i <= last; i++) {
        const vp = axis === "col" ? this.session.viewport(this.sheet, 1, i, Math.min(info.maxRow, 20000), i) : this.session.viewport(this.sheet, i, 1, i, info.maxCol);
        if (!vp) continue;
        let best = 0;
        for (const [r, c, text, , sid] of vp.cells) {
          if (text === "" || this.mergeAt(r, c)) continue;
          const st = vp.styles[sid] ?? {};
          ctx.font = fontOf(st, 1);
          const px = (st.sz ?? DEFAULT_FONT_SIZE) * FONT_SCALE;
          if (axis === "col") {
            for (const line of text.split("\n")) best = Math.max(best, ctx.measureText(line).width + 12);
          } else {
            const lines = st.wr ? wrapLines(ctx, text, Math.max(8, this.cols.sizeOf(c) - 2 * CELL_PAD)) : text.split("\n");
            best = Math.max(best, lines.length * Math.round(px * LINE_HEIGHT) + 6);
          }
        }
        if (axis === "col") {
          if (best > 0) ops.push({ t: "colWidth", sheet: this.sheet, from: i, to: i, width: Math.min(600, Math.ceil(best)) });
        } else {
          ops.push({ t: "rowHeight", sheet: this.sheet, from: i, to: i, height: Math.max(this.rows.def, Math.min(400, Math.ceil(best))) });
        }
      }
    }
    ctx.restore();
    this.session.apply(ops);
  }

  private onContextMenu(e: MouseEvent) {
    e.preventDefault();
    const { x, y } = this.point(e);
    const h = this.hit(x, y);
    if (this.editing) this.commitEdit();
    this.focus();
    let kind: "cell" | "row" | "col" = "cell";
    if (h.inColHeader && !h.inRowHeader) {
      kind = "col";
      const inside = this.sel.ranges.some((r) => r.r1 === 1 && r.r2 === MAX_ROW && h.col >= r.c1 && h.col <= r.c2);
      if (!inside) this.select({ r1: 1, c1: h.col, r2: MAX_ROW, c2: h.col }, { r: this.visible().r1, c: h.col }, { reveal: false });
    } else if (h.inRowHeader && !h.inColHeader) {
      kind = "row";
      const inside = this.sel.ranges.some((r) => r.c1 === 1 && r.c2 === MAX_COL && h.row >= r.r1 && h.row <= r.r2);
      if (!inside) this.select({ r1: h.row, c1: 1, r2: h.row, c2: MAX_COL }, { r: h.row, c: this.visible().c1 }, { reveal: false });
    } else if (h.row > 0 && h.col > 0) {
      if (!this.sel.ranges.some((r) => inRect(r, h.row, h.col))) this.selectCell(h.row, h.col);
      const p = this.primary();
      if (p.r1 === 1 && p.r2 === MAX_ROW && !(p.c1 === 1 && p.c2 === MAX_COL)) kind = "col";
      else if (p.c1 === 1 && p.c2 === MAX_COL && !(p.r1 === 1 && p.r2 === MAX_ROW)) kind = "row";
    }
    this.emit("context", { x: e.clientX, y: e.clientY, kind });
  }

  // ---- editing ----

  private placeEditor() {
    const ed = this.editing;
    const input = this.boxShown() ? this.box : this.input;
    const row = ed ? ed.row : this.sel.ar;
    const col = ed ? ed.col : this.sel.ac;
    const b = this.cellBox(row, col);
    if (!ed || ed.sheet !== this.sheet) {
      input.style.left = `${Math.max(0, Math.min(this.viewW - 4, b.x))}px`;
      input.style.top = `${Math.max(0, Math.min(this.viewH - 4, b.y))}px`;
      return;
    }
    const z = this.zoom;
    const st = this.session.cell(ed.sheet, row, col).style ?? {};
    const font = fontOf(st, z);
    const px = (st.sz ?? DEFAULT_FONT_SIZE) * FONT_SCALE * z;
    const lineH = Math.round(px * LINE_HEIGHT);
    const ctx = this.ctx;
    ctx.save();
    ctx.font = font;
    const lines = ed.text.split("\n");
    const tw = Math.max(...lines.map((l) => ctx.measureText(l).width));
    ctx.restore();
    const maxW = Math.max(60, this.viewW - Math.max(b.x, this.HW) - 4);
    const w = Math.min(maxW, Math.max(b.w + 1, tw + 20 * z));
    const wrapped = Math.max(lines.length, Math.ceil((tw + 20 * z) / maxW));
    const hgt = Math.max(b.h + 1, wrapped * lineH + 6);
    input.style.left = `${b.x - 1}px`;
    input.style.top = `${b.y - 1}px`;
    input.style.width = `${w}px`;
    input.style.height = `${hgt}px`;
    input.style.font = font;
    input.style.lineHeight = `${lineH}px`;
    input.style.color = st.fc ?? "#1f1f1f";
    input.style.background = st.bg ?? "#fff";
    input.style.textAlign = st.ha === "r" ? "right" : st.ha === "c" ? "center" : "left";
    // The text where the cell draws it (render's `y0`), less the box's border.
    const total = wrapped * lineH;
    const y0 = total > b.h ? 1 : st.va === "t" ? 2 * z : st.va === "m" ? (b.h - total) / 2 : b.h - total - 2 * z;
    input.style.padding = `${Math.max(1, y0 - 1)}px ${CELL_PAD * z}px 0`;
    input.style.whiteSpace = w >= maxW ? "pre-wrap" : "pre";
    if (input === this.box) input.style.overflowWrap = "anywhere";
  }

  private readOnlyNotice() {
    this.emit("notice", t("Bạn chỉ có quyền xem bảng tính này."));
  }

  /**
   * Starts editing the active cell. `text` null keeps what the cell holds;
   * otherwise the cell's content is replaced by it.
   */
  beginEdit(text: string | null, mode: "quick" | "full", source: "cell" | "bar", setInput = true): boolean {
    if (this.editing) return true;
    if (!this.session.canWrite) {
      this.input.value = "";
      this.readOnlyNotice();
      return false;
    }
    const { ar: row, ac: col } = this.sel;
    const original = this.session.cell(this.sheet, row, col).input;
    const value = text ?? original;
    this.editing = { sheet: this.sheet, row, col, original, mode, source, text: value, caret: value.length, point: null };
    this.rich = text === null ? this.richAt(this.sheet, row, col, original) : null;
    if (this.rich) {
      this.input.value = value;
      fillBox(this.box, value, this.rich.runs, this.session.cell(this.sheet, row, col).style ?? {});
      this.box.classList.remove("idle");
      this.placeEditor();
      if (source === "cell") {
        this.box.focus({ preventScroll: true });
        placeCaret(this.box, value.length);
      }
    } else {
      this.input.classList.remove("idle");
      if (setInput) {
        this.input.value = value;
        if (source === "cell") this.input.setSelectionRange(value.length, value.length);
      }
    }
    this.ensureVisible(row, col);
    this.invalidate();
    this.emit("edit");
    return true;
  }

  /** The formula bar typed: the text and where its caret is. */
  setEditText(text: string, caret: number) {
    if (!this.editing && !this.beginEdit(null, "full", "bar")) return;
    const ed = this.editing!;
    ed.source = "bar";
    ed.mode = "full";
    if (ed.text !== text) ed.point = null;
    const before = ed.text;
    ed.text = text;
    ed.caret = caret;
    this.input.value = text;
    this.followText(before);
    this.invalidate();
    this.emit("edit");
  }

  /** The formula bar moved its caret without typing. */
  setEditCaret(caret: number) {
    const ed = this.editing;
    if (!ed || ed.caret === caret) return;
    ed.caret = caret;
    if (!ed.point || ed.point.end !== caret) ed.point = null;
  }

  private onInput() {
    const value = this.input.value;
    if (!this.editing) {
      // The grid handles Enter itself, so a bare line break here is the tail of
      // an Enter pressed elsewhere (name box, dialog) as focus came back. Taking
      // it as typing would replace the cell.
      if (/^[\r\n]+$/.test(value)) this.input.value = "";
      if (this.input.value === "") return;
      if (!this.beginEdit(value, "quick", "cell", false)) return;
    }
    const ed = this.editing!;
    ed.source = "cell";
    ed.text = value;
    ed.caret = this.input.selectionStart ?? value.length;
    ed.point = null;
    this.help.update(ed.text, ed.caret, this.input);
    this.invalidate();
    this.emit("edit");
  }

  private trackCaret() {
    const ed = this.editing;
    if (!ed) return;
    if (this.boxShown() && document.activeElement === this.box) ed.source = "cell";
    if (ed.source !== "cell") return;
    const caret = this.boxShown() ? (selectionOf(this.box)?.end ?? ed.text.length) : (this.input.selectionStart ?? ed.text.length);
    if (caret !== ed.caret) {
      ed.caret = caret;
      if (!ed.point || ed.point.end !== caret) ed.point = null;
      this.help.hide();
    }
  }

  private refocusEditor() {
    const ed = this.editing;
    if (!ed) return;
    if (ed.source === "cell") {
      this.focus();
      if (this.boxShown()) placeCaret(this.box, ed.caret);
      else this.input.setSelectionRange(ed.caret, ed.caret);
    }
    this.emit("edit");
  }

  /** Whether a click on a cell now should put a reference into the formula. */
  private canPoint(): boolean {
    const ed = this.editing;
    if (!ed || !ed.text.startsWith("=")) return false;
    if (ed.point && ed.point.end === ed.caret) return true;
    const before = ed.text.slice(0, ed.caret).trimEnd();
    const after = ed.text.slice(ed.caret);
    if (after !== "" && !/^[\s),+\-*/^&=<>;:]/.test(after)) return false;
    return /[=+\-*/^&(,<>;:]$/.test(before);
  }

  private insertPoint(rect: Rect) {
    const ed = this.editing;
    if (!ed) return;
    let ref = rectName(this.mergeAt(rect.r1, rect.c1) && rect.r1 === rect.r2 && rect.c1 === rect.c2 ? { r1: rect.r1, c1: rect.c1, r2: rect.r1, c2: rect.c1 } : rect);
    if (ed.sheet !== this.sheet) {
      const name = this.session.sheet(this.sheet)?.name ?? "";
      ref = (/^[A-Za-z_][A-Za-z0-9_]*$/.test(name) ? name : `'${name.replace(/'/g, "''")}'`) + "!" + ref;
    }
    const start = ed.point ? ed.point.start : ed.caret;
    const end = ed.point ? ed.point.end : ed.caret;
    ed.text = ed.text.slice(0, start) + ref + ed.text.slice(end);
    ed.caret = start + ref.length;
    ed.point = { start, end: ed.caret };
    this.help.hide();
    this.input.value = ed.text;
    this.followText(ed.text.slice(0, start) + ed.text.slice(ed.caret));
    this.invalidate();
    this.emit("edit");
  }

  /** The ranges the formula being typed mentions, to outline on the sheet. */
  editRefs(): { rect: Rect; color: string }[] {
    const ed = this.editing;
    if (!ed || !ed.text.startsWith("=")) return [];
    const out: { rect: Rect; color: string }[] = [];
    const here = this.session.sheet(this.sheet)?.name ?? "";
    const seen = new Map<string, string>();
    for (const m of ed.text.matchAll(REF_RE)) {
      const token = m[0];
      const bang = token.lastIndexOf("!");
      let sheetName: string | null = null;
      if (bang >= 0) {
        sheetName = token.slice(0, bang);
        if (sheetName.startsWith("'")) sheetName = sheetName.slice(1, -1).replace(/''/g, "'");
      }
      const key = token.replace(/\$/g, "").toUpperCase();
      if (!seen.has(key)) seen.set(key, REF_COLORS[seen.size % REF_COLORS.length]);
      const onThisSheet = sheetName == null ? ed.sheet === this.sheet : sheetName.toLowerCase() === here.toLowerCase();
      if (!onThisSheet) continue;
      const rect = parseRect(token.slice(bang + 1));
      if (rect) out.push({ rect, color: seen.get(key)! });
    }
    return out;
  }

  /** The formatting of a cell that holds `text`, if it is formatted in parts. */
  private richAt(sheet: number, row: number, col: number, text: string): GridView["rich"] {
    if (text === "" || text.startsWith("=")) return null;
    for (const e of this.session.extrasOf(sheet, "rich")) {
      const v = e.value as RichValue;
      if (v?.rect && v.rect.r1 === row && v.rect.c1 === col && v.text === text && v.runs?.length) {
        return { id: e.id, value: v, shown: v.runs, runs: v.runs };
      }
    }
    return null;
  }

  /** Reads what was typed in the box. */
  private onBoxInput() {
    const ed = this.editing;
    if (!ed || !this.rich) return;
    const now = readBox(this.box, this.rich.shown);
    this.rich.runs = now.runs;
    ed.source = "cell";
    ed.text = now.text;
    ed.caret = selectionOf(this.box)?.end ?? now.text.length;
    ed.point = null;
    this.input.value = now.text;
    this.invalidate();
    this.emit("edit");
  }

  /**
   * While a cell's text is edited, turns `mark` on or off for the selected
   * part of it, as Excel does. False when there is no such part: a formula,
   * or nothing selected in a cell without formatting, where the mark is for
   * the whole cell.
   */
  formatPart(mark: Mark): boolean {
    return this.formatSelected((runs, start, end, cell) => formatRuns(runs, start, end, mark, cell));
  }

  /** The same for a colour, size or font. */
  lookPart(look: Look): boolean {
    return this.formatSelected((runs, start, end, cell) => lookRuns(runs, start, end, look, cell));
  }

  /** How the selected text in the cell being edited looks, where its parts
   * are formatted; null otherwise. */
  partStyle(): RStyle | null {
    const ed = this.editing;
    if (!ed || !this.rich || !this.boxShown()) return null;
    const at = this.boxSel ?? { start: ed.caret, end: ed.caret };
    const cell = this.session.cell(ed.sheet, ed.row, ed.col).style ?? {};
    return lookAt(this.rich.runs, at.start === at.end ? Math.max(0, at.start - 1) : at.start, cell);
  }

  private formatSelected(change: (runs: Run[], start: number, end: number, cell: RStyle) => Run[]): boolean {
    const ed = this.editing;
    if (!ed || ed.text.startsWith("=")) return false;
    const boxed = this.boxShown();
    if (!boxed && ed.source !== "cell") return false;
    // A menu of the toolbar may have taken the focus, and the box its selection.
    const at = boxed ? (document.activeElement === this.box ? selectionOf(this.box) : this.boxSel) : { start: this.input.selectionStart ?? 0, end: this.input.selectionEnd ?? 0 };
    if (!at || at.start === at.end) return boxed;
    const cell = this.session.cell(ed.sheet, ed.row, ed.col).style ?? {};
    if (!this.rich) {
      // A plain cell: from now on it is edited in the box.
      const rect = { r1: ed.row, c1: ed.col, r2: ed.row, c2: ed.col };
      this.rich = { id: newId(), value: { rect, text: ed.text, runs: [] }, shown: [], runs: [{ t: ed.text }] };
      this.input.classList.add("idle");
      this.input.removeAttribute("style");
      this.box.classList.remove("idle");
    } else if (boxed) {
      this.rich.runs = readBox(this.box, this.rich.shown).runs;
    }
    const runs = change(this.rich.runs, at.start, at.end, cell);
    this.rich.shown = this.rich.runs = runs;
    fillBox(this.box, ed.text, runs, cell);
    ed.source = "cell";
    this.placeEditor();
    this.box.focus({ preventScroll: true });
    selectIn(this.box, at.start, at.end);
    this.boxSel = at;
    this.invalidate();
    this.emit("edit");
    return true;
  }

  /** Types `typed` over the box's selection. */
  private typeInBox(typed: string) {
    const ed = this.editing;
    if (!ed || !this.rich) return;
    const next = typeInto(this.box, this.rich.shown, this.session.cell(ed.sheet, ed.row, ed.col).style ?? {}, typed);
    this.rich.shown = this.rich.runs = next.runs;
    this.onBoxInput();
  }

  /** The text changed from `before` other than by typing in the box: the
   * formatting moves with it, and the box shows it. */
  private followText(before: string) {
    const ed = this.editing;
    if (!ed || !this.rich || before === ed.text) return;
    this.rich.runs = runsAfterEdit(this.rich.runs, before, ed.text);
    if (this.box.classList.contains("idle")) return;
    this.rich.shown = this.rich.runs;
    fillBox(this.box, ed.text, this.rich.runs, this.session.cell(ed.sheet, ed.row, ed.col).style ?? {});
    if (document.activeElement === this.box) placeCaret(this.box, ed.caret);
  }

  private closeBox() {
    const had = document.activeElement === this.box;
    this.rich = null;
    this.boxSel = null;
    this.box.replaceChildren();
    this.box.classList.add("idle");
    this.box.removeAttribute("style");
    if (had) this.input.focus({ preventScroll: true });
  }

  cancelEdit() {
    if (!this.editing) return;
    this.editing = null;
    this.closeBox();
    this.input.value = "";
    this.help.hide();
    this.input.classList.add("idle");
    this.input.removeAttribute("style");
    this.invalidate();
    this.emit("edit");
  }

  /** Writes what was typed. Returns false if a rule refused it (editing continues). */
  commitEdit(fill = false): boolean {
    const ed = this.editing;
    if (!ed) return true;
    const text = ed.text;
    const rule = this.ruleAt(ed.sheet, ed.row, ed.col);
    if (rule?.strict && !fits(rule, text, this.allowed(rule))) {
      this.emit("notice", t("Giá trị không hợp lệ cho ô {}.", cellName(ed.row, ed.col)));
      return false;
    }
    if (this.boxShown()) this.onBoxInput();
    const rich = this.rich;
    this.editing = null;
    this.closeBox();
    this.input.value = "";
    this.help.hide();
    this.input.classList.add("idle");
    this.input.removeAttribute("style");
    if (fill && ed.sheet === this.sheet) {
      const cells: [number, number, string][] = [];
      for (const r of this.sel.ranges) {
        const r2 = Math.min(r.r2, r.r1 + 5000);
        const c2 = Math.min(r.c2, r.c1 + 500);
        for (let row = r.r1; row <= r2; row++) for (let col = r.c1; col <= c2; col++) cells.push([row, col, text]);
      }
      this.session.apply([{ t: "input", sheet: ed.sheet, cells }]);
    } else if (rich) {
      // The formatting follows the text; a formula has none.
      const runs = text.startsWith("=") ? null : tidyRuns(rich.runs);
      const ops: Op[] = [];
      if (text !== ed.original) ops.push({ t: "input", sheet: ed.sheet, cells: [[ed.row, ed.col, text]] });
      const had = rich.value.runs.length > 0;
      if (runs ? text !== ed.original || JSON.stringify(runs) !== JSON.stringify(rich.value.runs) : had) {
        ops.push({ t: "extra", sheet: ed.sheet, kind: "rich", id: rich.id, value: runs ? { ...rich.value, text, runs } : null });
      }
      if (ops.length) this.session.apply(ops);
    } else if (text !== ed.original) {
      this.session.apply([{ t: "input", sheet: ed.sheet, cells: [[ed.row, ed.col, text]] }]);
    }
    if (ed.sheet !== this.sheet && this.session.sheet(ed.sheet)) {
      this.setSheet(ed.sheet);
      this.selectCell(ed.row, ed.col);
    }
    this.invalidate();
    this.emit("edit");
    return true;
  }

  ruleAt(sheet: number, row: number, col: number): ValidationValue | null {
    for (const e of this.session.extrasOf(sheet, "validation")) {
      const v = e.value as ValidationValue;
      if (v.rect && inRect(v.rect, row, col)) return v;
    }
    return null;
  }

  /** The values a list rule allows. */
  allowed(rule: ValidationValue): string[] | null {
    if (rule.type === "list") return rule.values ?? [];
    if (rule.type !== "range" || !rule.source) return null;
    const hit = this.allowedCache.get(rule.source);
    if (hit && hit.version === this.session.version) return hit.values;
    let sheet = this.sheet;
    let ref = rule.source;
    const bang = ref.lastIndexOf("!");
    if (bang >= 0) {
      let name = ref.slice(0, bang);
      if (name.startsWith("'")) name = name.slice(1, -1).replace(/''/g, "'");
      const found = this.session.sheets().find((s) => s.name.toLowerCase() === name.toLowerCase());
      if (!found) return null;
      sheet = found.id;
      ref = ref.slice(bang + 1);
    }
    const rect = parseRect(ref);
    if (!rect) return null;
    const info = this.session.sheet(sheet);
    const vp = this.session.viewport(sheet, rect.r1, rect.c1, Math.min(rect.r2, info?.maxRow ?? rect.r2), Math.min(rect.c2, info?.maxCol ?? rect.c2));
    const values = [...new Set((vp?.cells ?? []).map((c) => c[2]).filter((t) => t !== ""))];
    if (this.allowedCache.size > 50) this.allowedCache.clear();
    this.allowedCache.set(rule.source, { version: this.session.version, values });
    return values;
  }

  /** Cells in view whose content breaks a rule that only warns. */
  invalidMarks(r1: number, c1: number, r2: number, c2: number): [number, number][] {
    const rules = this.session.extrasOf(this.sheet, "validation");
    if (rules.length === 0) return [];
    const out: [number, number][] = [];
    for (const e of rules) {
      const v = e.value as ValidationValue;
      if (!v.rect || v.type === "checkbox" || v.rect.r1 > r2 || v.rect.r2 < r1 || v.rect.c1 > c2 || v.rect.c2 < c1) continue;
      const a = { r1: Math.max(r1, v.rect.r1), c1: Math.max(c1, v.rect.c1), r2: Math.min(r2, v.rect.r2), c2: Math.min(c2, v.rect.c2) };
      const vp = this.session.viewport(this.sheet, a.r1, a.c1, a.r2, a.c2);
      const allowed = this.allowed(v);
      for (const cell of vp?.cells ?? []) {
        if (cell[2] !== "" && cell[3] !== "e" && !fits(v, cell[2], allowed)) out.push([cell[0], cell[1]]);
      }
    }
    return out;
  }

  // ---- the keyboard ----

  private onKeyDown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    const mod = isMac ? e.metaKey : e.ctrlKey;
    if (this.editing) {
      this.editKey(e, mod);
      return;
    }
    const jump = mod;
    const extend = e.shiftKey;
    const done = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    switch (e.key) {
      case "ArrowUp":
        this.move(-1, 0, { extend, jump });
        return done();
      case "ArrowDown":
        if (e.altKey) {
          const rule = this.ruleAt(this.sheet, this.sel.ar, this.sel.ac);
          if (rule && (rule.type === "list" || rule.type === "range")) {
            const box = this.cellClientBox(this.sel.ar, this.sel.ac);
            this.emit("dropdown", { row: this.sel.ar, col: this.sel.ac, x: box.x, y: box.y + box.h, rule });
          }
          return done();
        }
        this.move(1, 0, { extend, jump });
        return done();
      case "ArrowLeft":
        this.move(0, -1, { extend, jump });
        return done();
      case "ArrowRight":
        this.move(0, 1, { extend, jump });
        return done();
      case "Tab":
        this.step(0, e.shiftKey ? -1 : 1);
        return done();
      case "Enter": {
        const p = this.primary();
        const m = this.mergeAt(this.sel.ar, this.sel.ac);
        const single = (p.r1 === p.r2 && p.c1 === p.c2) || (m && m.r1 === p.r1 && m.r2 === p.r2 && m.c1 === p.c1 && m.c2 === p.c2);
        if (single && !e.shiftKey) this.beginEdit(null, "full", "cell");
        else this.step(e.shiftKey ? -1 : 1, 0);
        return done();
      }
      case "F2":
        this.beginEdit(null, "full", "cell");
        return done();
      case "Backspace":
      case "Delete":
        this.clear("contents");
        return done();
      case "Escape":
        if (clip) {
          clip = null;
          this.invalidate();
        }
        return done();
      case "Home":
        if (mod) this.selectCell(1, 1);
        else if (extend) {
          this.focusC = 1;
          this.sel = { ranges: [this.expand(rectOf(this.sel.ar, this.sel.ac, this.focusR, 1))], ar: this.sel.ar, ac: this.sel.ac };
          this.ensureVisible(this.focusR, 1);
          this.announce();
        } else this.selectCell(this.sel.ar, 1);
        return done();
      case "End": {
        const info = this.session.sheet(this.sheet);
        if (mod) this.selectCell(Math.max(1, info?.maxRow ?? 1), Math.max(1, info?.maxCol ?? 1));
        else this.move(0, 1, { extend, jump: true });
        return done();
      }
      case "PageDown":
      case "PageUp": {
        const v = this.visible();
        const n = Math.max(1, v.r2 - v.r1 - 1) * (e.key === "PageDown" ? 1 : -1);
        this.scroller.scrollBy(0, n * this.rows.def * this.zoom);
        if (extend) {
          this.focusR = Math.max(1, Math.min(MAX_ROW, this.focusR + n));
          this.sel = { ranges: [this.expand(rectOf(this.sel.ar, this.sel.ac, this.focusR, this.focusC))], ar: this.sel.ar, ac: this.sel.ac };
          this.announce();
        } else this.selectCell(Math.max(1, this.sel.ar + n), this.sel.ac);
        return done();
      }
      case " ":
        if (e.shiftKey && !mod) {
          const p = this.primary();
          this.select({ r1: p.r1, c1: 1, r2: p.r2, c2: MAX_COL }, { r: this.sel.ar, c: this.sel.ac }, { reveal: false });
          return done();
        }
        if (mod && !e.shiftKey) {
          const p = this.primary();
          this.select({ r1: 1, c1: p.c1, r2: MAX_ROW, c2: p.c2 }, { r: this.sel.ar, c: this.sel.ac }, { reveal: false });
          return done();
        }
        if (this.ruleAt(this.sheet, this.sel.ar, this.sel.ac)?.type === "checkbox") {
          const on = this.session.cell(this.sheet, this.sel.ar, this.sel.ac).text.toUpperCase() === "TRUE";
          this.session.apply([{ t: "input", sheet: this.sheet, cells: [[this.sel.ar, this.sel.ac, on ? "FALSE" : "TRUE"]] }]);
          return done();
        }
        return;
    }
    if (!mod && !e.altKey) return;
    const key = e.key.toLowerCase();
    if (mod && !e.altKey) {
      switch (key) {
        case "z":
          if (e.shiftKey) this.session.redo();
          else this.session.undo();
          return done();
        case "y":
          this.session.redo();
          return done();
        case "a":
          this.select({ r1: 1, c1: 1, r2: MAX_ROW, c2: MAX_COL }, { r: this.sel.ar, c: this.sel.ac }, { reveal: false });
          return done();
        case "b":
          this.emit("command", "bold");
          return done();
        case "i":
          this.emit("command", "italic");
          return done();
        case "u":
          this.emit("command", "underline");
          return done();
        case "x":
          if (e.shiftKey) {
            this.emit("command", "strike");
            return done();
          }
          return;
        case "f":
          this.emit("command", "find");
          return done();
        case "h":
          this.emit("command", "replace");
          return done();
        case "k":
          this.emit("command", "link");
          return done();
        case "\\":
          this.clear("formats");
          return done();
        case "d":
          this.fill("down");
          return done();
        case "r":
          this.fill("right");
          return done();
        case "enter":
          this.fill("down");
          return done();
        case ";": {
          const d = new Date();
          const text = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
          this.session.apply([{ t: "input", sheet: this.sheet, cells: [[this.sel.ar, this.sel.ac, text]] }]);
          return done();
        }
        case "v":
          if (e.shiftKey) {
            this.emit("command", "pasteValues");
            return done();
          }
          return;
        case "s":
          this.emit("notice", t("Mọi thay đổi được lưu tự động."));
          return done();
        case "p":
          this.emit("command", "print");
          return done();
        case "/":
          this.emit("command", "shortcuts");
          return done();
      }
    }
    if (e.altKey && mod && key === "m") {
      this.emit("command", "comment");
      return done();
    }
  }

  private editKey(e: KeyboardEvent, mod: boolean) {
    const ed = this.editing!;
    const stop = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (this.help.key(e)) return;
    if (mod && !e.altKey) {
      const key = e.key.toLowerCase();
      const mark: Mark | null = e.shiftKey ? (key === "x" ? "st" : null) : key === "b" || key === "i" || key === "u" ? key : null;
      if (mark) {
        stop();
        if (!this.formatPart(mark)) this.emit("command", { b: "bold", i: "italic", u: "underline", st: "strike" }[mark]);
        return;
      }
    }
    switch (e.key) {
      case "Enter":
        if (e.altKey || (mod && e.shiftKey)) {
          if (this.boxShown()) {
            this.typeInBox("\n");
            return stop();
          }
          const s = this.input.selectionStart ?? ed.text.length;
          const t = this.input.selectionEnd ?? s;
          this.input.setRangeText("\n", s, t, "end");
          this.onInput();
          return stop();
        }
        stop();
        if (this.commitEdit(mod)) {
          if (!mod) this.step(e.shiftKey ? -1 : 1, 0);
        }
        return;
      case "Tab":
        stop();
        if (this.commitEdit()) this.step(0, e.shiftKey ? -1 : 1);
        return;
      case "Escape":
        stop();
        this.cancelEdit();
        return;
      case "F2":
        ed.mode = ed.mode === "full" ? "quick" : "full";
        return stop();
      case "F4":
        this.cycleAbsolute();
        return stop();
      case "ArrowUp":
      case "ArrowDown":
      case "ArrowLeft":
      case "ArrowRight":
        if (ed.mode === "quick" && !e.shiftKey && !mod) {
          stop();
          if (this.commitEdit()) {
            this.move(e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0, e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0);
          }
        }
        return;
    }
    e.stopPropagation();
  }

  /** F4: `A1` → `$A$1` → `A$1` → `$A1` for the reference at the caret. */
  private cycleAbsolute() {
    const ed = this.editing;
    if (!ed) return;
    for (const m of ed.text.matchAll(REF_RE)) {
      const start = m.index!;
      const end = start + m[0].length;
      if (ed.caret < start || ed.caret > end) continue;
      const bang = m[0].lastIndexOf("!");
      const prefix = m[0].slice(0, bang + 1);
      const next = m[0]
        .slice(bang + 1)
        .split(":")
        .map((part) => {
          const p = /^(\$?)([A-Za-z]+)(\$?)(\d+)$/.exec(part);
          if (!p) return part;
          const state = (p[1] ? 2 : 0) + (p[3] ? 1 : 0);
          const to = state === 0 ? 3 : state === 3 ? 1 : state === 1 ? 2 : 0;
          return `${to & 2 ? "$" : ""}${p[2]}${to & 1 ? "$" : ""}${p[4]}`;
        })
        .join(":");
      const before = ed.text;
      ed.text = ed.text.slice(0, start) + prefix + next + ed.text.slice(end);
      ed.caret = start + prefix.length + next.length;
      this.input.value = ed.text;
      if (ed.source === "cell") this.input.setSelectionRange(ed.caret, ed.caret);
      this.followText(before);
      this.invalidate();
      this.emit("edit");
      return;
    }
  }

  // ---- edits on the selection ----

  /** The selection's ranges, each cut back to where the sheet has cells if it spans whole rows or columns. */
  usedRanges(): Rect[] {
    const info = this.session.sheet(this.sheet);
    return this.sel.ranges.map((r) => ({
      r1: r.r1,
      c1: r.c1,
      r2: r.r2 === MAX_ROW ? Math.max(r.r1, info?.maxRow ?? 1) : r.r2,
      c2: r.c2 === MAX_COL ? Math.max(r.c1, info?.maxCol ?? 1) : r.c2,
    }));
  }

  clear(what: "contents" | "formats" | "all") {
    this.session.apply(this.sel.ranges.map((rect) => ({ t: "clear", sheet: this.sheet, rect, what })));
  }

  /** Copies the first row (or column) of the selection through the rest of it. */
  fill(dir: "down" | "right") {
    const p = this.usedRanges()[this.sel.ranges.length - 1];
    if (dir === "down" && p.r2 > p.r1) {
      this.session.apply([{ t: "autofill", sheet: this.sheet, rect: { ...p, r2: p.r1 }, to: p.r2, axis: "rows" }]);
    } else if (dir === "right" && p.c2 > p.c1) {
      this.session.apply([{ t: "autofill", sheet: this.sheet, rect: { ...p, c2: p.c1 }, to: p.c2, axis: "cols" }]);
    }
  }

  // ---- the clipboard ----

  copied(): Rect | null {
    return clip && clip.doc === this.session.id && clip.sheet === this.sheet ? clip.rect : null;
  }

  private onCopy(e: ClipboardEvent, cut: boolean) {
    if (this.editing) return;
    e.preventDefault();
    const rect = this.usedRanges()[this.sel.ranges.length - 1];
    if ((rect.r2 - rect.r1 + 1) * (rect.c2 - rect.c1 + 1) > 2_000_000) {
      this.emit("notice", t("Vùng chọn quá lớn để sao chép."));
      return;
    }
    if (cut && !this.session.canWrite) {
      this.readOnlyNotice();
      return;
    }
    let data: { csv: string; data: unknown };
    try {
      data = JSON.parse(this.session.wb.copy(this.sheet, rect.r1, rect.c1, rect.r2, rect.c2));
    } catch (err) {
      this.emit("notice", String((err as Error).message ?? err));
      return;
    }
    const shown = this.session.range(this.sheet, rect.r1, rect.c1, rect.r2, rect.c2, true).text ?? [];
    const rows: string[][] = [];
    for (let r = 0; r <= rect.r2 - rect.r1; r++) {
      const row: string[] = [];
      for (let c = 0; c <= rect.c2 - rect.c1; c++) row.push(shown[r]?.[c] ?? "");
      rows.push(row);
    }
    const text = rows.map((row) => row.map(tsvField).join("\t")).join("\n");
    const id = Math.random().toString(36).slice(2);
    clip = { id, doc: this.session.id, sheet: this.sheet, rect, data: data.data, cut, text };
    const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "<br>");
    const html = `<table data-pp-clip="${id}">${rows.map((row) => `<tr>${row.map((v) => `<td>${esc(v)}</td>`).join("")}</tr>`).join("")}</table>`;
    e.clipboardData?.setData("text/plain", text);
    e.clipboardData?.setData("text/html", html);
    this.invalidate();
  }

  private onPaste(e: ClipboardEvent) {
    if (this.editing) return;
    e.preventDefault();
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const html = e.clipboardData?.getData("text/html") ?? "";
    if (files.length > 0 && text === "") {
      this.pastedImage?.(files[0]);
      return;
    }
    this.paste(text, html, false);
  }

  /** Set by the page: what to do with an image pasted onto the sheet. */
  pastedImage: ((file: File) => void) | null = null;

  /** Pastes at the active cell: a copy from this workbook keeps formulas and formats, anything else arrives as typed text. */
  paste(text: string, html: string, valuesOnly: boolean) {
    if (!this.session.canWrite) {
      this.readOnlyNotice();
      return;
    }
    const { ar, ac } = this.sel;
    const p = this.primary();
    const id = /data-pp-clip="([^"]+)"/.exec(html)?.[1];
    const own = clip && clip.doc === this.session.id && (id === clip.id || (!id && text === clip.text)) && this.session.sheet(clip.sheet);
    if (own && clip && !valuesOnly) {
      const src = clip.rect;
      const h = src.r2 - src.r1 + 1;
      const w = src.c2 - src.c1 + 1;
      const target = { r1: p.r1, c1: p.c1, r2: Math.min(MAX_ROW, p.r1 + h - 1), c2: Math.min(MAX_COL, p.c1 + w - 1) };
      const ops: Op[] = [{ t: "paste", sheet: this.sheet, rect: target, srcSheet: clip.sheet, srcRect: src, data: clip.data, cut: clip.cut }];
      let result = target;
      // One copied cell fills the whole selection.
      const cells = (p.r2 - p.r1 + 1) * (p.c2 - p.c1 + 1);
      if (h === 1 && w === 1 && !clip.cut && cells > 1 && cells <= 200000 && !this.mergeAt(p.r1, p.c1)) {
        if (p.c2 > p.c1) ops.push({ t: "autofill", sheet: this.sheet, rect: target, to: p.c2, axis: "cols" });
        if (p.r2 > p.r1) ops.push({ t: "autofill", sheet: this.sheet, rect: { r1: p.r1, c1: p.c1, r2: p.r1, c2: p.c2 }, to: p.r2, axis: "rows" });
        result = p;
      }
      if (this.session.apply(ops)) {
        if (clip.cut) clip = null;
        this.select(result, { r: ar, c: ac });
      }
      return;
    }
    let rows = text !== "" ? parseTsv(text) : tableRows(html);
    if (rows.length === 0) return;
    if (rows.length > 1 && rows[rows.length - 1].length === 1 && rows[rows.length - 1][0] === "") rows = rows.slice(0, -1);
    const h = rows.length;
    const w = Math.max(...rows.map((r) => r.length));
    if (h * w > 500000) {
      this.emit("notice", t("Dữ liệu dán quá lớn."));
      return;
    }
    const cells: [number, number, string][] = [];
    let result: Rect;
    const selCells = (p.r2 - p.r1 + 1) * (p.c2 - p.c1 + 1);
    if (h === 1 && w === 1 && selCells > 1 && selCells <= 200000 && !this.mergeAt(p.r1, p.c1)) {
      for (let r = p.r1; r <= p.r2; r++) for (let c = p.c1; c <= p.c2; c++) cells.push([r, c, rows[0][0]]);
      result = p;
    } else {
      for (let r = 0; r < h; r++) {
        for (let c = 0; c < w; c++) {
          if (p.r1 + r > MAX_ROW || p.c1 + c > MAX_COL) continue;
          cells.push([p.r1 + r, p.c1 + c, rows[r][c] ?? ""]);
        }
      }
      result = { r1: p.r1, c1: p.c1, r2: Math.min(MAX_ROW, p.r1 + h - 1), c2: Math.min(MAX_COL, p.c1 + w - 1) };
    }
    if (this.session.apply([{ t: "input", sheet: this.sheet, cells }])) this.select(result, { r: ar, c: ac });
  }

  /** The text of the last copy made here, for "paste values". */
  copiedText(): string | null {
    return clip?.text ?? null;
  }

  /** The name of a column, for the page. */
  static colName = colName;
}

function tsvField(v: string): string {
  return /[\t\n"]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v;
}

/** Tab-separated text as spreadsheets put it on the clipboard: quoted fields may hold tabs and newlines. */
export function parseTsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let i = 0;
  const n = text.length;
  let atStart = true;
  while (i < n) {
    const ch = text[i];
    if (atStart && ch === '"') {
      const close = (() => {
        let j = i + 1;
        while (j < n) {
          if (text[j] === '"') {
            if (text[j + 1] === '"') j += 2;
            else return j;
          } else j++;
        }
        return -1;
      })();
      const after = close >= 0 ? text[close + 1] : "x";
      if (close >= 0 && (after === undefined || after === "\t" || after === "\n" || after === "\r")) {
        field = text.slice(i + 1, close).replace(/""/g, '"');
        i = close + 1;
        atStart = false;
        continue;
      }
    }
    atStart = false;
    if (ch === "\t") {
      row.push(field);
      field = "";
      atStart = true;
    } else if (ch === "\n" || ch === "\r") {
      if (ch === "\r" && text[i + 1] === "\n") i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
      atStart = true;
    } else field += ch;
    i++;
  }
  row.push(field);
  rows.push(row);
  return rows;
}

function tableRows(html: string): string[][] {
  if (!html) return [];
  const doc = new DOMParser().parseFromString(html, "text/html");
  const out: string[][] = [];
  for (const tr of doc.querySelectorAll("tr")) {
    out.push([...tr.querySelectorAll("td,th")].map((td) => (td.textContent ?? "").trim()));
  }
  return out;
}
