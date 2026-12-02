// Formatting beyond Markdown: fonts, sizes, paragraph spacing, page breaks,
// borderless tables. Attribute names are what crates/text/src/yjs.rs reads.

import { Extension, Mark, Node, mergeAttributes, type Editor } from "@tiptap/core";
import { Table } from "@tiptap/extension-table";
import { FontFamily } from "@tiptap/extension-text-style";
import { NodeSelection, TextSelection } from "@tiptap/pm/state";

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
    };
    pageBreak: {
      setPageBreak: () => ReturnType;
    };
    borderlessTable: {
      toggleTableBorders: () => ReturnType;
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

/** Tables that draw no lines: letterheads and layouts made with tables. */
export const DocTable = Table.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      borderless: {
        default: false,
        parseHTML: (el) => el.classList.contains("borderless"),
        renderHTML: (a) => (a.borderless ? { class: "borderless" } : {}),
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
    };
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
