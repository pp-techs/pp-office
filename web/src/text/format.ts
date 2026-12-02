// Formatting beyond Markdown: fonts, sizes, paragraph spacing, page breaks,
// table borders, cell colours and column widths. Attribute names are what
// crates/text/src/yjs.rs reads.

import { Extension, Mark, Node, mergeAttributes, type Editor } from "@tiptap/core";
import { Table, TableCell, TableHeader } from "@tiptap/extension-table";
import { FontFamily } from "@tiptap/extension-text-style";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, Plugin, TextSelection, type Transaction } from "@tiptap/pm/state";
import { columnResizingPluginKey, selectedRect, TableMap } from "@tiptap/pm/tables";
import type { EditorView } from "@tiptap/pm/view";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    scripts: {
      toggleSuperscript: () => ReturnType;
      toggleSubscript: () => ReturnType;
    };
    paragraphLayout: {
      /** Line spacing as a multiple; null goes back to the default. */
      setLineHeight: (value: number | null) => ReturnType;
      /** Space before or after the paragraph, in points; null goes back to the default. */
      setSpacing: (side: "spaceBefore" | "spaceAfter", value: number | null) => ReturnType;
      /** Moves paragraphs in or out by one step (36pt); lists nest instead. */
      indent: (direction: 1 | -1) => ReturnType;
      /** The left indent of the selected paragraphs, in points; null or 0 removes it. */
      setIndent: (pt: number | null) => ReturnType;
      /** Indents in points, each left as it is when not given: `indent` where
       * the lines after the first start, `firstLine` from there (negative
       * hangs), `indentRight`. Null or 0 removes one. */
      setIndents: (indents: { indent?: number | null; firstLine?: number | null; indentRight?: number | null }) => ReturnType;
    };
    pageBreak: {
      setPageBreak: () => ReturnType;
    };
    textCase: {
      /** Google Docs' Định dạng › Văn bản › Viết hoa, on the selected text. */
      setTextCase: (kind: TextCase) => ReturnType;
    };
    borderlessTable: {
      toggleTableBorders: () => ReturnType;
      /** Lines of the table at the caret: width in points (0 draws none) and colour; null goes back to 1pt black. */
      setTableBorders: (width: number | null, color: string | null) => ReturnType;
      /** Width in CSS pixels of the columns the selection covers. */
      setColumnWidth: (px: number) => ReturnType;
    };
  }
}

/** The editor's look when a paragraph says nothing (Google Docs' defaults). */
export const DEFAULT_FONT = "Arial";
export const DEFAULT_SIZE = 11;
export const DEFAULT_LINE_HEIGHT = 1.15;
/** Each heading's default size in points, H1 first. */
export const HEADING_SIZES = [20, 16, 14, 12, 11, 11];
export const INDENT_STEP = 36;
/** Line spacing counts in the font's own line height, about 1.15 em, as in
 * Word and Google Docs; CSS counts in the font size. */
export const LINE_FACTOR = 1.15;

export const FONTS = ["Arial", "Times New Roman", "Calibri", "Cambria", "Georgia", "Verdana", "Tahoma", "Roboto", "Courier New", "Comic Sans MS"];
export const SIZES = [8, 9, 10, 11, 12, 14, 18, 24, 30, 36, 48, 60, 72, 96];
export const LINE_HEIGHTS: { label: string; value: number }[] = [
  { label: "Đơn", value: 1 },
  { label: "1,15", value: 1.15 },
  { label: "1,5", value: 1.5 },
  { label: "Gấp đôi", value: 2 },
];

function scriptMark(name: "superscript" | "subscript", tag: "sup" | "sub", other: string) {
  return Mark.create({
    name,
    excludes: other,
    parseHTML() {
      return [{ tag }, { style: `vertical-align=${name === "superscript" ? "super" : "sub"}` }];
    },
    renderHTML({ HTMLAttributes }) {
      return [tag, mergeAttributes(HTMLAttributes), 0];
    },
  });
}

export const Superscript = scriptMark("superscript", "sup", "subscript").extend({
  addCommands() {
    return { toggleSuperscript: () => ({ commands }) => commands.toggleMark(this.name) };
  },
});

export const Subscript = scriptMark("subscript", "sub", "superscript").extend({
  addCommands() {
    return { toggleSubscript: () => ({ commands }) => commands.toggleMark(this.name) };
  },
});

const LAYOUT_TYPES = ["paragraph", "heading"];

const num = (v: string | null | undefined) => {
  if (v == null || v === "") return null;
  const n = parseFloat(v);
  return Number.isFinite(n) ? n : null;
};

/** Points kept to a tenth; nothing for 0 (or a negative, unless it may be). */
const tenth = (pt: number | null | undefined, signed: boolean) => {
  if (pt == null || !Number.isFinite(pt)) return null;
  const v = Math.round(pt * 10) / 10;
  return v === 0 || (!signed && v < 0) ? null : v;
};

/** Line spacing, space around paragraphs and indentation, kept on the paragraph. */
export const ParagraphLayout = Extension.create({
  name: "paragraphLayout",
  addGlobalAttributes() {
    return [
      {
        types: LAYOUT_TYPES,
        attributes: {
          lineHeight: {
            default: null,
            parseHTML: (el) => {
              const v = el.style.lineHeight;
              const n = v && !v.endsWith("px") && !v.endsWith("%") ? num(v) : null;
              return n ? Math.round((n / LINE_FACTOR) * 100) / 100 : null;
            },
            renderHTML: (a) => (a.lineHeight ? { style: `line-height: ${Math.round(a.lineHeight * LINE_FACTOR * 1000) / 1000}` } : {}),
          },
          spaceBefore: {
            default: null,
            parseHTML: (el) => (el.style.marginTop.endsWith("pt") ? num(el.style.marginTop) : null),
            renderHTML: (a) => (a.spaceBefore != null ? { style: `margin-top: ${a.spaceBefore}pt` } : {}),
          },
          spaceAfter: {
            default: null,
            parseHTML: (el) => (el.style.marginBottom.endsWith("pt") ? num(el.style.marginBottom) : null),
            renderHTML: (a) => (a.spaceAfter != null ? { style: `margin-bottom: ${a.spaceAfter}pt` } : {}),
          },
          indent: {
            default: null,
            parseHTML: (el) => (el.style.marginLeft.endsWith("pt") ? num(el.style.marginLeft) : null),
            renderHTML: (a) => (a.indent ? { style: `margin-left: ${a.indent}pt` } : {}),
          },
          firstLine: {
            default: null,
            parseHTML: (el) => (el.style.textIndent.endsWith("pt") ? num(el.style.textIndent) || null : null),
            renderHTML: (a) => (a.firstLine ? { style: `text-indent: ${a.firstLine}pt` } : {}),
          },
          indentRight: {
            default: null,
            parseHTML: (el) => (el.style.marginRight.endsWith("pt") ? num(el.style.marginRight) || null : null),
            renderHTML: (a) => (a.indentRight ? { style: `margin-right: ${a.indentRight}pt` } : {}),
          },
        },
      },
    ];
  },
  addCommands() {
    const each =
      (fn: (attrs: Record<string, unknown>) => Record<string, unknown> | null) =>
      ({ tr, state, dispatch }: { tr: import("@tiptap/pm/state").Transaction; state: import("@tiptap/pm/state").EditorState; dispatch?: unknown }) => {
        const { from, to } = state.selection;
        let changed = false;
        state.doc.nodesBetween(from, to, (node, pos) => {
          if (!LAYOUT_TYPES.includes(node.type.name)) return true;
          const next = fn(node.attrs);
          if (next) {
            tr.setNodeMarkup(pos, undefined, { ...node.attrs, ...next });
            changed = true;
          }
          return false;
        });
        if (changed && dispatch) (dispatch as (tr: unknown) => void)(tr);
        return changed;
      };
    return {
      setLineHeight: (value) => each(() => ({ lineHeight: value })),
      setSpacing: (side, value) => each(() => ({ [side]: value })),
      setIndent: (pt) => each(() => ({ indent: tenth(pt, false) })),
      setIndents: (v) =>
        each(() => {
          const out: Record<string, unknown> = {};
          if (v.indent !== undefined) out.indent = tenth(v.indent, false);
          if (v.firstLine !== undefined) out.firstLine = tenth(v.firstLine, true);
          if (v.indentRight !== undefined) out.indentRight = tenth(v.indentRight, false);
          return out;
        }),
      indent:
        (direction) =>
        ({ editor, ...props }) => {
          // In a list the item nests, as Tab does.
          for (const item of ["taskItem", "listItem"]) {
            if (editor.isActive(item)) return direction > 0 ? editor.commands.sinkListItem(item) : editor.commands.liftListItem(item);
          }
          return each((a) => {
            const now = (a.indent as number | null) ?? 0;
            const next = Math.max(0, Math.min(now + direction * INDENT_STEP, INDENT_STEP * 12));
            return next === now ? null : { indent: next || null };
          })(props as never);
        },
    };
  },
});

/** A manual page break: printing and Word start a new page here. */
export const PageBreak = Node.create({
  name: "pageBreak",
  group: "block",
  atom: true,
  selectable: true,
  parseHTML() {
    return [{ tag: "div.page-break" }, { tag: "div[data-type=page-break]" }];
  },
  renderHTML() {
    return ["div", { class: "page-break", "data-type": "page-break", contenteditable: "false" }];
  },
  addCommands() {
    return {
      // The caret goes on to the new page, as in Google Docs, rather than
      // staying on the break, where typing would replace it.
      setPageBreak:
        () =>
        ({ chain }) =>
          chain()
            .insertContent({ type: this.name })
            .command(({ tr }) => {
              const sel = tr.selection;
              if (!(sel instanceof NodeSelection) || sel.node.type.name !== this.name) return true;
              const after = sel.to;
              const next = tr.doc.nodeAt(after);
              if (!next || !next.isTextblock) tr.insert(after, tr.doc.type.schema.nodes.paragraph.create());
              tr.setSelection(TextSelection.create(tr.doc, after + 1));
              return true;
            })
            .run(),
    };
  },
  addKeyboardShortcuts() {
    return { "Mod-Enter": () => this.editor.commands.setPageBreak() };
  },
});

const SERIF = /times|serif|cambria|georgia|garamond|book|roman|minion|palatino|mincho|song|ming/i;

/** The first family of a CSS list, unquoted: what the document keeps. */
export function firstFamily(css: string): string | null {
  const first = css.split(",")[0]?.trim().replace(/^["']|["']$/g, "");
  return first || null;
}

/** Fonts by name; one this computer lacks falls back to its kind (serif or not)
 * rather than the browser's default. The document keeps only the name. */
export const DocFontFamily = FontFamily.extend({
  addGlobalAttributes() {
    return [
      {
        types: ["textStyle"],
        attributes: {
          fontFamily: {
            default: null,
            parseHTML: (el) => (el.style.fontFamily ? firstFamily(el.style.fontFamily) : null),
            renderHTML: (a) => {
              const f = typeof a.fontFamily === "string" ? a.fontFamily.replace(/["';{}<>]/g, "") : "";
              if (!f) return {};
              return { style: `font-family: "${f}", ${SERIF.test(f) ? '"Times New Roman", serif' : "Arial, sans-serif"}` };
            },
          },
        },
      },
    ];
  },
});

/** `#rrggbb` from a CSS colour as the browser gives it (`rgb(…)` or hex), or null. */
export function hexColor(css: string | null | undefined): string | null {
  const v = (css ?? "").trim().toLowerCase();
  if (/^#[0-9a-f]{6}$/.test(v)) return v;
  if (/^#[0-9a-f]{3}$/.test(v)) return `#${[...v.slice(1)].map((c) => c + c).join("")}`;
  const m = /^rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)$/.exec(v);
  if (!m || (m[4] != null && Number(m[4]) === 0)) return null;
  return `#${m.slice(1, 4).map((x) => Number(x).toString(16).padStart(2, "0")).join("")}`;
}

/** The table's lines are 1pt black unless it says otherwise, as in Google Docs. */
export const DEFAULT_BORDER = { width: 1, color: "#000000" };

/** Where a table's cells start, as `TableMap` counts them, and its node. */
function tableAt(doc: PMNode, pos: number) {
  const table = doc.nodeAt(pos);
  return table && table.type.name === "table" ? { table, map: TableMap.get(table) } : null;
}

/** How wide the page draws each column, in CSS pixels: the width a cell keeps,
 * else what the browser laid out. */
export function columnWidths(view: EditorView, tablePos: number): number[] {
  const t = tableAt(view.state.doc, tablePos);
  if (!t) return [];
  const { table, map } = t;
  const scale = view.dom.offsetWidth ? view.dom.getBoundingClientRect().width / view.dom.offsetWidth : 1;
  const out: number[] = [];
  for (let col = 0; col < map.width; col++) {
    let width = 0;
    let measured = 0;
    for (let row = 0; row < map.height && !width; row++) {
      const at = map.map[row * map.width + col];
      const cell = table.nodeAt(at)!;
      const start = map.colCount(at);
      const kept = (cell.attrs.colwidth as number[] | null)?.[col - start];
      if (kept) width = kept;
      else if (!measured || cell.attrs.colspan === 1) {
        const dom = view.nodeDOM(tablePos + 1 + at);
        if (dom instanceof HTMLElement) {
          const w = dom.getBoundingClientRect().width / scale / cell.attrs.colspan;
          if (cell.attrs.colspan === 1 || !measured) measured = w;
        }
      }
    }
    out.push(Math.max(25, Math.round(width || measured || 100)));
  }
  return out;
}

/** Gives every cell of the table the widths of its columns. */
function keepWidths(tr: Transaction, tablePos: number, widths: number[]) {
  const t = tableAt(tr.doc, tablePos);
  if (!t) return tr;
  const seen = new Set<number>();
  for (const at of t.map.map) {
    if (seen.has(at)) continue;
    seen.add(at);
    const cell = t.table.nodeAt(at)!;
    const start = t.map.colCount(at);
    const next = widths.slice(start, start + cell.attrs.colspan);
    const now = cell.attrs.colwidth as number[] | null;
    if (now && now.length === next.length && now.every((w, i) => w === next[i])) continue;
    tr.setNodeMarkup(tablePos + 1 + at, undefined, { ...cell.attrs, colwidth: next });
  }
  return tr;
}

/** Tables with their own lines (or none: letterheads and layouts made with
 * tables) and columns as wide as they were dragged. */
export const DocTable = Table.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      borderless: {
        default: false,
        parseHTML: (el) => el.classList.contains("borderless"),
        renderHTML: (a) => (a.borderless ? { class: "borderless" } : {}),
      },
      borderColor: {
        default: null,
        parseHTML: (el) => hexColor(el.style.getPropertyValue("--tb-color")),
        renderHTML: (a) => (a.borderColor ? { style: `--tb-color: ${a.borderColor}` } : {}),
      },
      borderWidth: {
        default: null,
        parseHTML: (el) => num(el.style.getPropertyValue("--tb-width")),
        renderHTML: (a) => (a.borderWidth != null ? { style: `--tb-width: ${a.borderWidth}pt` } : {}),
      },
    };
  },
  addCommands() {
    return {
      ...this.parent?.(),
      toggleTableBorders:
        () =>
        ({ editor, commands }) =>
          commands.updateAttributes("table", { borderless: !editor.getAttributes("table").borderless }),
      setTableBorders:
        (width, color) =>
        ({ commands }) => {
          const c = hexColor(color);
          return commands.updateAttributes("table", {
            borderless: width === 0,
            borderWidth: width == null || width === 0 || width === DEFAULT_BORDER.width ? null : width,
            borderColor: !c || c === DEFAULT_BORDER.color ? null : c,
          });
        },
      setColumnWidth:
        (px) =>
        ({ state, tr, view, dispatch }) => {
          let rect;
          try {
            rect = selectedRect(state);
          } catch {
            return false;
          }
          if (dispatch) {
            const widths = columnWidths(view, rect.tableStart - 1);
            for (let c = rect.left; c < rect.right; c++) widths[c] = Math.max(25, Math.round(px));
            dispatch(keepWidths(tr, rect.tableStart - 1, widths));
          }
          return true;
        },
    };
  },
  addProseMirrorPlugins() {
    // Before a column is dragged, every column gets the width it is drawn at,
    // so the table keeps its shape and Word gets the same grid.
    const fill = new Plugin({
      props: {
        handleDOMEvents: {
          mousedown: (view, event) => {
            const handle = columnResizingPluginKey.getState(view.state)?.activeHandle ?? -1;
            if (handle < 0 || event.button !== 0) return false;
            const $cell = view.state.doc.resolve(handle);
            const tablePos = $cell.before($cell.depth - 1);
            const tr = keepWidths(view.state.tr, tablePos, columnWidths(view, tablePos));
            if (tr.docChanged) view.dispatch(tr);
            return false;
          },
        },
      },
    });
    return [fill, ...(this.parent?.() ?? [])];
  },
});

/** A cell's fill colour and where its text sits top to bottom. */
const cellAttributes = {
  background: {
    default: null,
    parseHTML: (el: HTMLElement) => hexColor(el.style.backgroundColor),
    renderHTML: (a: Record<string, unknown>) => (a.background ? { style: `background-color: ${a.background}` } : {}),
  },
  verticalAlign: {
    default: null,
    parseHTML: (el: HTMLElement) => (["middle", "bottom"].includes(el.style.verticalAlign) ? el.style.verticalAlign : null),
    renderHTML: (a: Record<string, unknown>) => (a.verticalAlign ? { style: `vertical-align: ${a.verticalAlign}` } : {}),
  },
};

export const DocTableCell = TableCell.extend({
  addAttributes() {
    return { ...this.parent?.(), ...cellAttributes };
  },
});

export const DocTableHeader = TableHeader.extend({
  addAttributes() {
    return { ...this.parent?.(), ...cellAttributes };
  },
});

/** The size in points the text at the caret has, as the toolbar shows it. */
export function currentSize(editor: Editor): number {
  const set = editor.getAttributes("textStyle").fontSize as string | undefined;
  const pt = set ? parseSize(set) : null;
  if (pt) return pt;
  for (let l = 1; l <= 6; l++) if (editor.isActive("heading", { level: l })) return HEADING_SIZES[l - 1];
  return DEFAULT_SIZE;
}

export function parseSize(css: string): number | null {
  const n = parseFloat(css);
  if (!Number.isFinite(n) || n <= 0) return null;
  return css.endsWith("px") ? Math.round(n * 0.75) : Math.round(n);
}

export function setSize(editor: Editor, pt: number) {
  const v = Math.max(1, Math.min(400, Math.round(pt)));
  const done = editor.chain().focus().setFontSize(`${v}pt`).run();
  // From the size box: the keyboard goes back to the page now, not a frame later.
  editor.view.focus();
  return done;
}

/** Google Docs' size steps for Ctrl+Shift+. and Ctrl+Shift+,. */
export function stepSize(editor: Editor, dir: 1 | -1) {
  const now = currentSize(editor);
  const next = dir > 0 ? (SIZES.find((s) => s > now) ?? now + 10) : ([...SIZES].reverse().find((s) => s < now) ?? Math.max(1, now - 1));
  return setSize(editor, next);
}

export type TextCase = "upper" | "lower" | "title";

const LETTER = /[\p{L}\p{N}]/u;

/** Changes the case of the selected text, each piece keeping its formatting. */
export const TextCaseCommand = Extension.create({
  name: "textCase",
  addCommands() {
    return {
      setTextCase:
        (kind) =>
        ({ state, tr, dispatch }) => {
          const { from, to, empty } = state.selection;
          if (empty) return false;
          const change = (text: string, before: string) => {
            if (kind === "upper") return text.toLocaleUpperCase("vi");
            if (kind === "lower") return text.toLocaleLowerCase("vi");
            let prev = before;
            let out = "";
            for (const ch of text) {
              out += LETTER.test(prev) ? ch.toLocaleLowerCase("vi") : ch.toLocaleUpperCase("vi");
              prev = ch;
            }
            return out;
          };
          const pieces: { from: number; to: number; text: string; node: PMNode }[] = [];
          state.doc.nodesBetween(from, to, (node, pos) => {
            if (!node.isText) return true;
            const start = Math.max(from, pos);
            const end = Math.min(to, pos + node.nodeSize);
            const $start = state.doc.resolve(start);
            // A word goes on from the text just before, within the paragraph.
            const before = start > $start.start() ? state.doc.textBetween(start - 1, start, " ", " ") : " ";
            const text = node.text!.slice(start - pos, end - pos);
            const next = change(text, before);
            if (next !== text) pieces.push({ from: start, to: end, text: next, node });
            return false;
          });
          if (!pieces.length) return false;
          if (dispatch) {
            for (const p of pieces.reverse()) tr.replaceWith(p.from, p.to, state.schema.text(p.text, p.node.marks));
            tr.setSelection(TextSelection.create(tr.doc, tr.mapping.map(from, -1), tr.mapping.map(to, 1)));
            dispatch(tr);
          }
          return true;
        },
    };
  },
});

export const FormatKeys = Extension.create({
  name: "formatKeys",
  addKeyboardShortcuts() {
    const e = () => this.editor;
    const heading = (level: number) => () => (level === 0 ? e().commands.setParagraph() : e().commands.setHeading({ level: level as 1 | 2 | 3 | 4 | 5 | 6 }));
    return {
      "Mod-.": () => e().commands.toggleSuperscript(),
      "Mod-,": () => e().commands.toggleSubscript(),
      "Mod-Shift-.": () => stepSize(e(), 1),
      "Mod-Shift-,": () => stepSize(e(), -1),
      // Shifted keys arrive as the character on some layouts.
      "Mod->": () => stepSize(e(), 1),
      "Mod-<": () => stepSize(e(), -1),
      "Mod-]": () => e().commands.indent(1),
      "Mod-[": () => e().commands.indent(-1),
      "Mod-Alt-0": heading(0),
      "Mod-Alt-1": heading(1),
      "Mod-Alt-2": heading(2),
      "Mod-Alt-3": heading(3),
      "Mod-Alt-4": heading(4),
      "Mod-Alt-5": heading(5),
      "Mod-Alt-6": heading(6),
      "Mod-Shift-7": () => e().commands.toggleOrderedList(),
      "Mod-Shift-8": () => e().commands.toggleBulletList(),
      "Mod-Shift-9": () => e().commands.toggleTaskList(),
    };
  },
});
