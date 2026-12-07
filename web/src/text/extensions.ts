// The editor's schema. Node and mark names, and the attributes they keep, are
// what the server reads and writes (crates/text/src/yjs.rs): change them on
// both sides together.

import { t } from "../i18n";
import { Mark, mergeAttributes } from "@tiptap/core";
import Collaboration from "@tiptap/extension-collaboration";
import CollaborationCaret from "@tiptap/extension-collaboration-caret";
import Highlight from "@tiptap/extension-highlight";
import Image from "@tiptap/extension-image";
import Link from "@tiptap/extension-link";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableRow } from "@tiptap/extension-table";
import TextAlign from "@tiptap/extension-text-align";
import { Color, FontSize, TextStyle } from "@tiptap/extension-text-style";
import { CharacterCount, Placeholder } from "@tiptap/extensions";
import StarterKit from "@tiptap/starter-kit";
import { FIELD, imageUrl, type TextSession } from "../text-sync";
import { DocFontFamily, DocTable, DocTableCell, DocTableHeader, TextCaseCommand, PageBreak, ParagraphLayout, Subscript, Superscript } from "./format";
import { CommandKeys } from "./commands";
import { Find } from "./find";
import { Pages } from "./pages";
import { TableOfContents } from "./toc";
import { PageCount, PageNumber, type Part } from "./headers";
import { DocKeys, TRAILING_NOT_NEEDED } from "./keys";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    comment: {
      setComment: (id: string) => ReturnType;
      unsetComment: (id: string) => ReturnType;
    };
  }
}

/** A stretch of text a comment thread is about. Threads live in the `comments` map. */
export const CommentMark = Mark.create({
  name: "comment",
  inclusive: false,
  addAttributes() {
    return { id: { default: null, parseHTML: (el) => el.getAttribute("data-comment"), renderHTML: (a) => ({ "data-comment": a.id }) } };
  },
  parseHTML() {
    return [{ tag: "span[data-comment]" }];
  },
  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes(HTMLAttributes, { class: "comment-mark" }), 0];
  },
  addCommands() {
    return {
      setComment:
        (id) =>
        ({ commands }) =>
          commands.setMark(this.name, { id }),
      unsetComment:
        (id) =>
        ({ tr, state, dispatch }) => {
          const type = state.schema.marks.comment;
          state.doc.descendants((node, pos) => {
            const mark = node.marks.find((m) => m.type === type && m.attrs.id === id);
            if (mark) tr.removeMark(pos, pos + node.nodeSize, mark);
          });
          if (dispatch) dispatch(tr);
          return true;
        },
    };
  },
});

const ASSET_URL = /\/api\/docs\/([A-Za-z0-9_-]+)\/assets\/([0-9a-f]{8,64})/;

const RESIZE = { enabled: true, directions: ["bottom-right", "bottom-left", "top-right", "top-left"], minWidth: 24, minHeight: 24, alwaysPreserveAspectRatio: true } as const;

/** Images stored with the document keep `asset:<hash>`; the page shows them through the API. */
function assetImage(docId: string) {
  return assetImageBase(docId).configure({ inline: false, allowBase64: false, resize: { ...RESIZE, directions: [...RESIZE.directions] } });
}

/** A picture in the line, beside text or other pictures, as Word and Google
 * Docs place them. Pasted images still arrive as blocks; only this editor's
 * own copies (marked `data-inline`) come back in the line. */
function inlineAssetImage(docId: string) {
  return assetImageBase(docId)
    .extend({
      name: "inlineImage",
      parseHTML: () => [{ tag: "img[src][data-inline]:not([src^=\"data:\"])", priority: 60 }],
      renderHTML({ HTMLAttributes }) {
        return ["img", mergeAttributes(this.options.HTMLAttributes, HTMLAttributes, { "data-inline": "" })];
      },
      addCommands: () => ({}),
      addInputRules: () => [],
    })
    .configure({ inline: true, allowBase64: false, resize: { ...RESIZE, directions: [...RESIZE.directions] } });
}

function assetImageBase(docId: string) {
  return Image.extend({
    addAttributes() {
      return {
        ...this.parent?.(),
        src: {
          default: null,
          parseHTML: (el) => {
            const src = el.getAttribute("src");
            const m = src ? ASSET_URL.exec(src) : null;
            return m && m[1] === docId ? `asset:${m[2]}` : src;
          },
          renderHTML: (a) => ({ src: a.src ? imageUrl(docId, a.src) : null }),
        },
      };
    },
  });
}

/** The editor's extensions; with `part`, for that header or footer: the same
 * schema, without what only the body has (pages, carets, counts). */
export function extensions(session: TextSession, user: { name: string; color: string }, part?: Part) {
  const body = !part;
  return [
    StarterKit.configure({
      // Collaboration brings its own undo, which only undoes this person's edits.
      undoRedo: false,
      link: false,
      heading: { levels: [1, 2, 3, 4, 5, 6] },
      // An empty paragraph to type into only after blocks the caret cannot leave.
      trailingNode: { node: "paragraph", notAfter: TRAILING_NOT_NEEDED },
    }),
    // Typing right after a link does not extend it, as in Google Docs.
    Link.extend({ inclusive: () => false }).configure({ openOnClick: false, autolink: true, defaultProtocol: "https" }),
    DocKeys,
    TextStyle,
    Color,
    DocFontFamily,
    FontSize,
    Superscript,
    Subscript,
    ParagraphLayout,
    // Before hard breaks, which also want Mod-Enter.
    PageBreak.extend({ priority: 110 }),
    CommandKeys,
    TextCaseCommand,
    ...(body ? [Find, Pages] : []),
    TableOfContents,
    PageNumber,
    PageCount,
    Highlight.configure({ multicolor: true }),
    TextAlign.configure({ types: ["heading", "paragraph"] }),
    TaskList,
    TaskItem.configure({ nested: true }),
    // Column borders can be dragged; the widths stay with the cells.
    DocTable.configure({ resizable: true, cellMinWidth: 25 }),
    TableRow,
    DocTableHeader,
    DocTableCell,
    assetImage(session.id),
    inlineAssetImage(session.id),
    CommentMark,
    ...(body ? [Placeholder.configure({ placeholder: t("Bắt đầu soạn thảo…") }), CharacterCount] : []),
    Collaboration.configure({ document: session.doc, field: part ?? FIELD }),
    ...(session.frozen || !body ? [] : [CollaborationCaret.configure({ provider: { awareness: session.awareness }, user })]),
  ];
}
