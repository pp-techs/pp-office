// Paint format: take the look of the text at the caret, give it to a selection.

import type { Editor } from "@tiptap/core";
import { LAYOUT_ATTRS } from "./format";
import { FORMATTING } from "./keys";

export interface CopiedFormat {
  marks: { type: string; attrs: Record<string, unknown> }[];
  /** The paragraph's kind and layout. */
  block: { type: string; attrs: Record<string, unknown> } | null;
}

const BLOCK_ATTRS = ["textAlign", ...LAYOUT_ATTRS];

export function copyFormat(editor: Editor): CopiedFormat {
  const { $from } = editor.state.selection;
  const marks = (editor.state.storedMarks ?? $from.marks()).filter((m) => FORMATTING.includes(m.type.name)).map((m) => ({ type: m.type.name, attrs: { ...m.attrs } }));
  const parent = $from.parent;
  const block = ["paragraph", "heading"].includes(parent.type.name) ? { type: parent.type.name, attrs: { ...parent.attrs } } : null;
  return { marks, block };
}

export function pasteFormat(editor: Editor, f: CopiedFormat) {
  let chain = editor.chain().focus();
  for (const name of FORMATTING) if (editor.schema.marks[name]) chain = chain.unsetMark(name);
  for (const m of f.marks) chain = chain.setMark(m.type, m.attrs);
  if (f.block) {
    const block = f.block;
    const layout = Object.fromEntries(BLOCK_ATTRS.map((k) => [k, block.attrs[k] ?? null]));
    chain = block.type === "heading" ? chain.setNode("heading", { level: block.attrs.level }) : chain.setNode("paragraph");
    chain = chain.command(({ tr, state }) => {
      const { from, to } = state.selection;
      state.doc.nodesBetween(from, to, (node, pos) => {
        if (node.type.name !== "paragraph" && node.type.name !== "heading") return true;
        tr.setNodeMarkup(pos, undefined, { ...node.attrs, ...layout });
        return false;
      });
      return true;
    });
  }
  return chain.run();
}
