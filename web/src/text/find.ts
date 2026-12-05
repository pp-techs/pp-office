// Find and replace: matches are marked on the page for this person only.

import { Extension } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey, TextSelection, type EditorState, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

export interface Match {
  from: number;
  to: number;
  /** What the groups of a regular expression caught, the whole match first. */
  groups?: string[];
}

interface FindState {
  query: string;
  caseSensitive: boolean;
  regex: boolean;
  matches: Match[];
  /** The match the person is on, or -1. */
  index: number;
  decorations: DecorationSet;
}

export const findKey = new PluginKey<FindState>("find");

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    find: {
      setFind: (query: string, caseSensitive?: boolean, regex?: boolean) => ReturnType;
      /** To the next (1) or previous (-1) match, or back onto the current one (0). */
      findStep: (dir: 1 | 0 | -1) => ReturnType;
      replaceMatch: (text: string) => ReturnType;
      replaceAll: (text: string) => ReturnType;
      clearFind: () => ReturnType;
    };
  }
}

/** Every place the query occurs, inside each paragraph's text (across formatting). */
export function findAll(doc: PMNode, query: string, caseSensitive: boolean, regex = false): Match[] {
  if (!query) return [];
  let pattern: RegExp;
  try {
    pattern = new RegExp(regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), caseSensitive ? "g" : "gi");
  } catch {
    // Still being typed.
    return [];
  }
  const out: Match[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    // The paragraph's text, with where each character sits in the document.
    let text = "";
    const at: number[] = [];
    node.forEach((child, offset) => {
      if (child.isText) {
        for (let i = 0; i < child.text!.length; i++) at.push(pos + 1 + offset + i);
        text += child.text;
      } else {
        // A line break or image keeps matches apart.
        text += "\n";
        at.push(-1);
      }
    });
    for (const m of text.matchAll(pattern)) {
      const length = m[0].length;
      if (!length) continue;
      const from = at[m.index];
      const last = at[m.index + length - 1];
      if (from >= 0 && last >= 0 && last - from === length - 1) out.push({ from, to: last + 1, groups: regex ? [...m] : undefined });
    }
    return false;
  });
  return out;
}

/** With a regular expression, `$1` in the replacement is its first group. */
function replacement(text: string, m: Match): string {
  return m.groups ? text.replace(/\$(\$|\d)/g, (_, k) => (k === "$" ? "$" : (m.groups![Number(k)] ?? ""))) : text;
}

function decorate(doc: PMNode, matches: Match[], index: number) {
  return DecorationSet.create(
    doc,
    matches.map((m, i) => Decoration.inline(m.from, m.to, { class: i === index ? "find-match current" : "find-match" })),
  );
}

function build(doc: PMNode, query: string, caseSensitive: boolean, regex: boolean, near: number | null, keep?: number): FindState {
  const matches = findAll(doc, query, caseSensitive, regex);
  let index = -1;
  if (matches.length) {
    if (keep != null) index = Math.min(keep, matches.length - 1);
    else if (near != null) index = Math.max(0, matches.findIndex((m) => m.to >= near));
    else index = 0;
  }
  return { query, caseSensitive, regex, matches, index, decorations: decorate(doc, matches, index) };
}

const EMPTY: FindState = { query: "", caseSensitive: false, regex: false, matches: [], index: -1, decorations: DecorationSet.empty };

export function findState(state: EditorState): FindState {
  return findKey.getState(state) ?? EMPTY;
}

/** Moves the selection onto the current match and brings it into view. */
function select(tr: Transaction, s: FindState) {
  const m = s.matches[s.index];
  if (m) tr.setSelection(TextSelection.create(tr.doc, m.from, m.to)).scrollIntoView();
  return tr;
}

export const Find = Extension.create({
  name: "find",
  addProseMirrorPlugins() {
    return [
      new Plugin<FindState>({
        key: findKey,
        state: {
          init: () => EMPTY,
          apply(tr, prev) {
            const meta = tr.getMeta(findKey) as Partial<FindState> | undefined;
            if (meta) return build(tr.doc, meta.query ?? prev.query, meta.caseSensitive ?? prev.caseSensitive, meta.regex ?? prev.regex, tr.selection.from, meta.index);
            if (!tr.docChanged || !prev.query) return prev;
            return build(tr.doc, prev.query, prev.caseSensitive, prev.regex, null, prev.index);
          },
        },
        props: {
          decorations: (state) => findKey.getState(state)?.decorations,
        },
      }),
    ];
  },
  addCommands() {
    return {
      // The first match after the caret becomes current and comes into view.
      setFind:
        (query, caseSensitive, regex) =>
        ({ state, tr, dispatch }) => {
          const cs = caseSensitive ?? findState(state).caseSensitive;
          const re = regex ?? findState(state).regex;
          const s = build(state.doc, query, cs, re, state.selection.from);
          if (dispatch) dispatch(select(tr.setMeta(findKey, { query, caseSensitive: cs, regex: re, index: s.index }), s));
          return true;
        },
      findStep:
        (dir) =>
        ({ state, tr, dispatch }) => {
          const s = findState(state);
          if (!s.matches.length) return false;
          const index = (Math.max(s.index, 0) + dir + s.matches.length) % s.matches.length;
          if (dispatch) dispatch(select(tr.setMeta(findKey, { index }), { ...s, index }));
          return true;
        },
      replaceMatch:
        (text) =>
        ({ state, tr, dispatch }) => {
          const s = findState(state);
          const m = s.matches[s.index];
          if (!m) return false;
          if (dispatch) {
            tr.insertText(replacement(text, m), m.from, m.to);
            // Stay on the match that now comes next.
            tr.setMeta(findKey, { index: s.index });
            dispatch(tr);
          }
          return true;
        },
      replaceAll:
        (text) =>
        ({ state, tr, dispatch }) => {
          const s = findState(state);
          if (!s.matches.length) return false;
          if (dispatch) {
            for (const m of [...s.matches].reverse()) tr.insertText(replacement(text, m), m.from, m.to);
            dispatch(tr.setMeta(findKey, {}));
          }
          return true;
        },
      clearFind:
        () =>
        ({ tr, dispatch }) => {
          if (dispatch) dispatch(tr.setMeta(findKey, { query: "" }));
          return true;
        },
    };
  },
});
