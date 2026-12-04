// The table of contents: a block that lists the document's headings as they
// are now, with the page each starts on in print layout, and goes to one when
// clicked. Only the block is kept; crates/text works the entries out again
// for exports.

import { t } from "../i18n";
import { Node } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, TextSelection } from "@tiptap/pm/state";
import { pageNumberAt } from "./pages";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    tableOfContents: {
      insertTableOfContents: () => ReturnType;
    };
  }
}

interface Entry {
  pos: number;
  level: number;
  title: string;
  page: number | null;
}

/** The top-level headings with text, as crates/text/src/model.rs `headings` lists them. */
function entries(doc: PMNode, pageAt: (pos: number) => number | null): Entry[] {
  const out: Entry[] = [];
  doc.forEach((node, pos) => {
    if (node.type.name !== "heading") return;
    const title = node.textContent.replace(/\n/g, " ");
    if (!title.trim()) return;
    out.push({ pos, level: node.attrs.level as number, title, page: pageAt(pos) });
  });
  return out;
}

export const TableOfContents = Node.create({
  name: "tableOfContents",
  group: "block",
  atom: true,
  selectable: true,
  parseHTML() {
    return [{ tag: "nav.toc" }, { tag: "div[data-type=table-of-contents]" }];
  },
  renderHTML() {
    return ["nav", { class: "toc", "data-type": "table-of-contents" }];
  },
  addCommands() {
    return {
      // The caret goes on past it, as after a page break.
      insertTableOfContents:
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
  addNodeView() {
    return ({ editor }) => {
      const dom = document.createElement("nav");
      dom.className = "toc";
      dom.contentEditable = "false";
      dom.setAttribute("aria-label", t("Mục lục"));
      let shown = "";
      const render = () => {
        const list = entries(editor.state.doc, (pos) => pageNumberAt(editor.state, pos));
        const key = JSON.stringify(list);
        if (key === shown) return;
        shown = key;
        dom.replaceChildren();
        if (!list.length) {
          const empty = document.createElement("p");
          empty.className = "toc-empty";
          empty.textContent = t("Thêm tiêu đề (Định dạng › Kiểu đoạn) để chúng hiện trong mục lục.");
          dom.append(empty);
          return;
        }
        for (const e of list) {
          const a = document.createElement("a");
          a.className = `toc-entry toc-${e.level}`;
          a.href = "#";
          a.addEventListener("mousedown", (ev) => ev.preventDefault());
          a.addEventListener("click", (ev) => {
            ev.preventDefault();
            // The heading may have moved since this was drawn.
            const now = entries(editor.state.doc, () => null).find((x) => x.title === e.title && x.level === e.level) ?? e;
            editor.chain().focus().setTextSelection(now.pos + 1).scrollIntoView().run();
          });
          const title = document.createElement("span");
          title.className = "toc-title";
          title.textContent = e.title;
          a.append(title);
          if (e.page != null) {
            const page = document.createElement("span");
            page.className = "toc-page";
            page.textContent = String(e.page);
            a.append(page);
          }
          dom.append(a);
        }
      };
      render();
      editor.on("transaction", render);
      return {
        dom,
        ignoreMutation: () => true,
        destroy: () => editor.off("transaction", render),
      };
    };
  },
});
