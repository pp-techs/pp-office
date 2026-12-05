// Headers and footers: every page shows the same two (but for a first page
// that has its own), kept in the document's `header` and `footer` fragments (crates/text/src/lib.rs `HEADER`, `FOOTER`)
// and edited by small editors of their own (ui/page-frames.tsx). A page number
// is an inline node that shows the number of the page it is printed on.

import { Node } from "@tiptap/core";
import type { Editor } from "@tiptap/core";

export type Edge = "header" | "footer";
/** A part's Yjs fragment: every page's, or a first or even page's own. */
export type Part = Edge | "firstHeader" | "firstFooter" | "evenHeader" | "evenFooter";

export const partOf = (edge: Edge, own: "first" | "even" | null): Part => (own ? `${own}${edge === "header" ? "Header" : "Footer"}` : edge);

export const PageNumber = Node.create({
  name: "pageNumber",
  group: "inline",
  inline: true,
  atom: true,
  selectable: false,
  parseHTML() {
    return [{ tag: "span[data-type=page-number]" }];
  },
  renderHTML() {
    // The number is filled in where the part is shown (CSS counter or text).
    return ["span", { class: "page-number", "data-type": "page-number" }];
  },
  renderText: () => "#",
});

const NUMBER = /<span class="page-number" data-type="page-number"><\/span>/g;

export const PageCount = Node.create({
  name: "pageCount",
  group: "inline",
  inline: true,
  atom: true,
  selectable: false,
  parseHTML() {
    return [{ tag: "span[data-type=page-count]" }];
  },
  renderHTML() {
    return ["span", { class: "page-count", "data-type": "page-count" }];
  },
  renderText: () => "#",
});

const COUNT = /<span class="page-count" data-type="page-count"><\/span>/g;

/** A part's HTML as page `n` (from 1) of `total` shows it. */
export const withPageNumber = (html: string, n: number, total: number) =>
  html
    .replace(NUMBER, `<span class="page-number" data-type="page-number">${n}</span>`)
    .replace(COUNT, `<span class="page-count" data-type="page-count">${total}</span>`);

/** Whether a part has anything to show. */
export const isEmpty = (e: Editor) => e.state.doc.childCount <= 1 && e.state.doc.textContent === "" && !hasNumber(e);

const hasNumber = (e: Editor) => {
  let found = false;
  e.state.doc.descendants((n) => {
    if (n.type.name === "pageNumber" || n.type.name === "pageCount") found = true;
    return !found;
  });
  return found;
};

/** Puts a page number in a part: on the right of an empty one, as Google
 * Docs does, or after what is there. */
export function addPageNumber(e: Editor, type: "pageNumber" | "pageCount" = "pageNumber") {
  if (isEmpty(e)) {
    e.chain().setContent({ type: "doc", content: [{ type: "paragraph", attrs: { textAlign: "right" }, content: [{ type }] }] }).focus("end").run();
  } else {
    e.chain().focus("end").insertContent({ type }).run();
  }
}
