// Print layout: the page is shown as sheets of paper, as in Google Docs.
//
// Nothing is added to the document. After each layout the plugin measures the
// blocks (list items count one by one) and puts a gap before the first block
// that would cross the bottom of a page: the rest of that page, its bottom
// margin, a grey band and the next page's top margin. A manual page break
// ends its page the same way. A block taller than a page is not split; its
// page grows instead.

import { Extension } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

/** Page geometry in CSS pixels; `null` turns the layout off. */
export interface PageMetrics {
  height: number;
  top: number;
  right: number;
  bottom: number;
  left: number;
  /** The page's CSS zoom, as a factor. */
  zoom: number;
}

interface Gap {
  pos: number;
  /** White space left on the page the gap ends. */
  rest: number;
  /** How far the block after it is indented from the text's left edge. */
  inset: number;
}

interface PagesState {
  metrics: PageMetrics | null;
  gaps: Gap[];
  /** White space that fills the last page. */
  end: number;
  decorations: DecorationSet;
}

export const pagesKey = new PluginKey<PagesState>("pages");

/** The band between two sheets, in pixels. */
export const SHEET_GAP = 12;

const LISTS = ["bulletList", "orderedList", "taskList"];

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    pages: {
      setPageMetrics: (metrics: PageMetrics | null) => ReturnType;
    };
  }
}

function gapWidget(m: PageMetrics, g: Gap) {
  return () => {
    const el = document.createElement("div");
    el.className = "page-gap";
    el.contentEditable = "false";
    el.style.marginLeft = `${-(m.left + g.inset + 1)}px`;
    el.style.marginRight = `${-(m.right + 1)}px`;
    const rest = document.createElement("div");
    rest.className = "page-rest";
    rest.style.height = `${Math.max(0, g.rest) + m.bottom}px`;
    const band = document.createElement("div");
    band.className = "page-band";
    band.style.height = `${SHEET_GAP}px`;
    const next = document.createElement("div");
    next.className = "page-rest";
    next.style.height = `${m.top}px`;
    el.append(rest, band, next);
    return el;
  };
}

function decorate(doc: PMNode, s: Omit<PagesState, "decorations">) {
  const m = s.metrics;
  if (!m) return DecorationSet.empty;
  const decos = s.gaps.map((g) => Decoration.widget(g.pos, gapWidget(m, g), { side: -1, key: `gap:${g.pos}:${Math.round(g.rest)}:${Math.round(g.inset)}`, ignoreSelection: true }));
  const end = document.createElement("div");
  end.className = "page-end";
  end.style.height = `${Math.max(0, s.end)}px`;
  decos.push(Decoration.widget(doc.content.size, () => end, { side: 1, key: `end:${Math.round(s.end)}`, ignoreSelection: true }));
  return DecorationSet.create(doc, decos);
}

interface Unit {
  pos: number;
  el: HTMLElement;
  /** A manual page break: its page ends after it. */
  breaks: boolean;
}


function units(view: EditorView): Unit[] {
  const out: Unit[] = [];
  view.state.doc.forEach((node, offset) => {
    if (LISTS.includes(node.type.name)) {
      node.forEach((_item, itemOffset) => {
        const pos = offset + 1 + itemOffset;
        const el = view.nodeDOM(pos);
        if (el instanceof HTMLElement) out.push({ pos, el, breaks: false });
      });
      return;
    }
    const el = view.nodeDOM(offset);
    if (el instanceof HTMLElement) out.push({ pos: offset, el, breaks: node.type.name === "pageBreak" });
  });
  return out;
}

const px = (v: string) => parseFloat(v) || 0;

/** Where the gaps go. Positions count as if no gap were there; a page starts at
 * the margin above its first block and ends at the margin below its last. */
function measure(view: EditorView, m: PageMetrics): { gaps: Gap[]; end: number } {
  const root = view.dom.getBoundingClientRect();
  const zoom = m.zoom || 1;
  const gapEls = [...view.dom.querySelectorAll<HTMLElement>(".page-gap")].map((g) => {
    const r = g.getBoundingClientRect();
    return { top: r.top, height: r.height / zoom };
  });
  const y = (clientY: number) => {
    let shift = 0;
    for (const g of gapEls) if (g.top < clientY - 0.5) shift += g.height;
    return (clientY - root.top) / zoom - shift;
  };
  const gaps: Gap[] = [];
  let pageTop = 0;
  /** Where the page's text ends so far: the last block and the space after it. */
  let used = 0;
  let broken = false; // a page break ended the page
  for (const u of units(view)) {
    const r = u.el.getBoundingClientRect();
    if (!r.height && !u.breaks) continue;
    const css = getComputedStyle(u.el);
    const top = y(r.top) - px(css.marginTop);
    const bottom = y(r.bottom);
    const inset = (r.left - root.left) / zoom - px(css.marginLeft);
    if (broken || (bottom - pageTop > m.height + 0.5 && top > pageTop + 0.5)) {
      gaps.push({ pos: u.pos, rest: pageTop + m.height - used, inset });
      pageTop = top;
      broken = false;
    }
    used = bottom + px(css.marginBottom);
    if (u.breaks) broken = true;
  }
  // A page break at the very end still starts a page.
  if (broken) {
    gaps.push({ pos: view.state.doc.content.size, rest: pageTop + m.height - used, inset: 0 });
    pageTop = used;
  }
  return { gaps, end: pageTop + m.height - used };
}

const same = (a: Gap[], b: Gap[]) => a.length === b.length && a.every((g, i) => g.pos === b[i].pos && Math.abs(g.rest - b[i].rest) < 1 && Math.abs(g.inset - b[i].inset) < 1);

export const Pages = Extension.create({
  name: "pages",
  addCommands() {
    return {
      setPageMetrics:
        (metrics) =>
        ({ tr, dispatch }) => {
          if (dispatch) dispatch(tr.setMeta(pagesKey, { metrics }).setMeta("addToHistory", false));
          return true;
        },
    };
  },
  addProseMirrorPlugins() {
    return [
      new Plugin<PagesState>({
        key: pagesKey,
        state: {
          init: () => ({ metrics: null, gaps: [], end: 0, decorations: DecorationSet.empty }),
          apply(tr, prev, _old, state) {
            const meta = tr.getMeta(pagesKey) as Partial<PagesState> | undefined;
            if (meta) {
              const next = { ...prev, ...meta };
              return { ...next, decorations: decorate(state.doc, next) };
            }
            if (!tr.docChanged) return prev;
            // Until measured again, keep the gaps where they were.
            const gaps = prev.gaps.map((g) => ({ ...g, pos: tr.mapping.map(g.pos, -1) }));
            const next = { ...prev, gaps };
            return { ...next, decorations: prev.metrics ? decorate(state.doc, next) : DecorationSet.empty };
          },
        },
        props: {
          decorations: (state) => pagesKey.getState(state)?.decorations,
        },
        view(view) {
          let frame = 0;
          // Measuring again after its own gaps settles at once; a block right on
          // the edge must not make it go back and forth.
          let streak = 0;
          const run = () => {
            frame = 0;
            const s = pagesKey.getState(view.state);
            if (!s?.metrics || view.isDestroyed) return;
            const next = measure(view, s.metrics);
            if (same(next.gaps, s.gaps) && Math.abs(next.end - s.end) < 1) return;
            if (++streak > 4) return;
            view.dispatch(view.state.tr.setMeta(pagesKey, next).setMeta("addToHistory", false));
          };
          const schedule = () => {
            if (!frame) frame = requestAnimationFrame(run);
          };
          // Images arriving, fonts loading, the window changing width.
          const resize = new ResizeObserver(() => {
            streak = 0;
            schedule();
          });
          resize.observe(view.dom);
          view.dom.addEventListener("load", schedule, true);
          schedule();
          return {
            update(v, prev) {
              if (v.state.doc !== prev.doc || pagesKey.getState(v.state)?.metrics !== pagesKey.getState(prev)?.metrics) streak = 0;
              schedule();
            },
            destroy() {
              cancelAnimationFrame(frame);
              resize.disconnect();
              view.dom.removeEventListener("load", schedule, true);
            },
          };
        },
      }),
    ];
  },
});
