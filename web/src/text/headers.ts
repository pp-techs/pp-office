// Headers and footers: every page shows the same two, kept in the document's
// `header` and `footer` fragments (crates/text/src/lib.rs `HEADER`, `FOOTER`)
// and edited by small editors of their own (ui/page-frames.tsx). A page number
// is an inline node that shows the number of the page it is printed on.

import { Node } from "@tiptap/core";
import type { Editor } from "@tiptap/core";

export type Part = "header" | "footer";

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

/** A part's HTML as page `n` (from 1) shows it. */
export const withPageNumber = (html: string, n: number) => html.replace(NUMBER, `<span class="page-number" data-type="page-number">${n}</span>`);

/** Whether a part has anything to show. */
export const isEmpty = (e: Editor) => e.state.doc.childCount <= 1 && e.state.doc.textContent === "" && !hasNumber(e);

const hasNumber = (e: Editor) => {
  let found = false;
  e.state.doc.descendants((n) => {
    if (n.type.name === "pageNumber") found = true;
    return !found;
  });
  return found;
};

/** Puts a page number in a part: on the right of an empty one, as Google
 * Docs does, or after what is there. */
export function addPageNumber(e: Editor) {
  if (isEmpty(e)) {
    e.chain().setContent({ type: "doc", content: [{ type: "paragraph", attrs: { textAlign: "right" }, content: [{ type: "pageNumber" }] }] }).focus("end").run();
  } else {
    e.chain().focus("end").insertContent({ type: "pageNumber" }).run();
  }
}
