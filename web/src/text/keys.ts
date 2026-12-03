// Keys that behave the way Google Docs users expect.

import { Extension, type Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import type { EditorView } from "@tiptap/pm/view";

/** Blocks the caret can leave on its own: the document needs no empty paragraph after them.
 * After anything else (a table, an image, a rule) it keeps one to type into. */
export const TRAILING_NOT_NEEDED = ["paragraph", "heading", "bulletList", "orderedList", "taskList", "blockquote", "codeBlock"];

/** Moves the caret (or the selection's end) to the edge of the line it is on,
 * as the browser lays the line out, and tells the editor at once so that keys
 * typed right after land there. */
function toLineEdge(view: EditorView, direction: "backward" | "forward", alter: "move" | "extend") {
  const sel = view.dom.ownerDocument.getSelection();
  if (!sel?.modify || !sel.focusNode || !view.dom.contains(sel.focusNode)) return false;
  sel.modify(alter, direction, "lineboundary");
  if (!sel.focusNode || !sel.anchorNode || !view.dom.contains(sel.focusNode)) return true;
  try {
    const head = view.posAtDOM(sel.focusNode, sel.focusOffset);
    const anchor = alter === "extend" ? view.state.selection.anchor : head;
    view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, anchor, head)).scrollIntoView());
  } catch {
    // The browser's selection stays; the editor reads it back by itself.
  }
  return true;
}

/** Marks that are formatting. Links and comments are content and stay. */
export const FORMATTING = ["bold", "italic", "underline", "strike", "code", "textStyle", "highlight", "superscript", "subscript"];
/** The other marks: what the text means rather than how it looks. */
export const CONTENT_MARKS = ["link", "comment"];

/** Google Docs' "clear formatting": text formatting goes, links and comments stay. */
export function clearFormatting(editor: Editor) {
  let chain = editor.chain().focus();
  for (const name of FORMATTING) if (editor.schema.marks[name]) chain = chain.unsetMark(name, { extendEmptyMarkRange: true });
  return chain.run();
}

export const DocKeys = Extension.create({
  name: "docKeys",
  // Below lists and tables, which take Tab first.
  priority: 50,

  addKeyboardShortcuts() {
    const inList = () => this.editor.isActive("listItem") || this.editor.isActive("taskItem");
    return {
      // Tab never leaves the page: in a list it nests (handled above), elsewhere it is a tab.
      Tab: () => (inList() ? true : this.editor.commands.insertContent("\t")),
      "Shift-Tab": () => true,
      "Mod-y": () => this.editor.commands.redo(),
      // Start and end of the line, as everywhere in Google Docs; a Mac's
      // browser would scroll the page instead.
      Home: () => toLineEdge(this.editor.view, "backward", "move"),
      End: () => toLineEdge(this.editor.view, "forward", "move"),
      "Shift-Home": () => toLineEdge(this.editor.view, "backward", "extend"),
      "Shift-End": () => toLineEdge(this.editor.view, "forward", "extend"),
      "Mod-\\": () => clearFormatting(this.editor),
      "Mod-Shift-x": () => this.editor.commands.toggleStrike(),
      "Alt-Shift-5": () => this.editor.commands.toggleStrike(),
      // Backspace in an empty paragraph right after a table goes into the table.
      Backspace: () => {
        const { state, view } = this.editor;
        const { $from, empty } = state.selection;
        if (!empty || $from.parent.type.name !== "paragraph" || $from.parent.content.size > 0 || $from.depth !== 1) return false;
        const index = $from.index(0);
        if (index === 0) return false;
        const before = state.doc.child(index - 1);
        if (before.type.name !== "table") return false;
        const paraStart = $from.before(1);
        const isLast = index === state.doc.childCount - 1;
        let tr = state.tr;
        if (!isLast) tr = tr.delete(paraStart, paraStart + $from.parent.nodeSize);
        // The end of the table's last cell: just inside its closing tokens.
        const tableEnd = paraStart;
        const target = TextSelection.near(tr.doc.resolve(tableEnd - 1), -1);
        view.dispatch(tr.setSelection(target).scrollIntoView());
        return true;
      },
    };
  },
});
