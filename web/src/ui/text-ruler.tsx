// The ruler above the page, as in Google Docs: drag the margins of the page
// and the indents of the paragraph at the caret (left, first line, right).

import { t } from "../i18n";
import { useEditorState, type Editor } from "@tiptap/react";
import { useEffect, useRef, useState, type RefObject } from "react";
import { MIN_TEXT, px, type PageSetup } from "../text/page";
import { measureSheets } from "../text/pages";

const PT_PER_MM = 72 / 25.4;
/** Margins and indents move in whole millimetres. */
const snap = (mm: number) => Math.round(mm);
/** Arrow keys move a handle by a quarter centimetre. */
const STEP = 2.5;

type Handle = "left" | "right" | "indent" | "first" | "indentRight";

interface Drag {
  handle: Handle;
  mm: number;
}

/** Where the sheet is on screen, so the ruler lines up with it. */
function useSheet(sheet: RefObject<HTMLElement | null>, bar: RefObject<HTMLElement | null>) {
  const [at, setAt] = useState<{ left: number; width: number } | null>(null);
  // After the commit: the sheet's ref is set later than this component's.
  useEffect(() => {
    const el = sheet.current;
    const own = bar.current;
    if (!el || !own) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      const o = own.getBoundingClientRect();
      // The paper is inside the sheet's border.
      const b = (el.clientLeft * r.width) / (el.offsetWidth || r.width);
      const next = { left: r.left - o.left + b, width: r.width - 2 * b };
      setAt((prev) => (prev && Math.abs(prev.left - next.left) < 0.5 && Math.abs(prev.width - next.width) < 0.5 ? prev : next));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    ro.observe(own);
    // Any scroll may move the sheet.
    document.addEventListener("scroll", measure, { passive: true, capture: true });
    window.addEventListener("resize", measure);
    return () => {
      ro.disconnect();
      document.removeEventListener("scroll", measure, { capture: true });
      window.removeEventListener("resize", measure);
    };
  }, [sheet, bar]);
  return at;
}

export function Ruler({ editor, page, sheet, onPage }: { editor: Editor; page: PageSetup; sheet: RefObject<HTMLElement | null>; onPage: (p: PageSetup) => void }) {
  const bar = useRef<HTMLDivElement>(null);
  const at = useSheet(sheet, bar);
  // The paragraph at the caret's indents, in points.
  const para = useEditorState({
    editor,
    selector: ({ editor: e }) => {
      const { $from } = e.state.selection;
      for (let d = $from.depth; d > 0; d--) {
        const n = $from.node(d);
        if (n.type.name === "paragraph" || n.type.name === "heading")
          return { indent: (n.attrs.indent as number | null) ?? 0, first: (n.attrs.firstLine as number | null) ?? 0, right: (n.attrs.indentRight as number | null) ?? 0 };
      }
      return { indent: 0, first: 0, right: 0 };
    },
    equalityFn: (a, b) => !!a && !!b && a.indent === b.indent && a.first === b.first && a.right === b.right,
  });
  const [drag, setDrag] = useState<Drag | null>(null);
  const [guide, setGuide] = useState<{ x: number; y: number } | null>(null);

  const scale = at ? at.width / page.width : 0; // pixels per millimetre
  const text = page.width - page.left - page.right;
  // In millimetres: the margins from the paper's edges, the indents from the
  // margins (the first line's from the left margin too).
  const saved: Record<Handle, number> = {
    left: page.left,
    right: page.right,
    indent: para.indent / PT_PER_MM,
    first: (para.indent + para.first) / PT_PER_MM,
    indentRight: para.right / PT_PER_MM,
  };
  const value = (h: Handle) => (drag?.handle === h ? drag.mm : saved[h]);
  const left = value("left");
  const right = value("right");
  // The first line moves along with the left indent.
  const indent = value("indent");
  const first = drag?.handle === "indent" ? indent + (saved.first - saved.indent) : value("first");
  const indentRight = value("indentRight");

  const limit = (h: Handle, mm: number) => {
    if (h === "left") return Math.max(0, Math.min(mm, page.width - page.right - MIN_TEXT));
    if (h === "right") return Math.max(0, Math.min(mm, page.width - page.left - MIN_TEXT));
    if (h === "indentRight") return Math.max(0, Math.min(mm, text - Math.max(saved.indent, saved.first) - 10));
    return Math.max(0, Math.min(mm, text - saved.indentRight - 10));
  };
  const commit = (h: Handle, mm: number) => {
    const v = limit(h, mm);
    const pt = (x: number) => x * PT_PER_MM;
    if (h === "indent") {
      editor.chain().focus().setIndent(pt(v)).run();
    } else if (h === "first") {
      editor.chain().focus().setIndents({ firstLine: pt(v) - para.indent }).run();
    } else if (h === "indentRight") {
      editor.chain().focus().setIndents({ indentRight: pt(v) }).run();
    } else if (Math.abs(v - page[h]) > 0.01) {
      onPage({ ...page, [h]: v });
      editor.view.focus();
    }
  };

  // Dragging: the handle follows the pointer, a line shows where it would go.
  useEffect(() => {
    if (!drag || !at || !bar.current) return;
    const origin = bar.current.getBoundingClientRect().left + at.left;
    const toMm = (x: number) => {
      const fromEdge = (x - origin) / scale;
      if (drag.handle === "left") return snap(fromEdge);
      if (drag.handle === "right") return snap(page.width - fromEdge);
      if (drag.handle === "indentRight") return snap(page.width - page.right - fromEdge);
      return snap(fromEdge - page.left);
    };
    const move = (e: PointerEvent) => {
      const mm = limit(drag.handle, toMm(e.clientX));
      setDrag({ handle: drag.handle, mm });
      const edge = drag.handle === "right" ? page.width - mm : drag.handle === "left" ? mm : drag.handle === "indentRight" ? page.width - page.right - mm : page.left + mm;
      setGuide({ x: origin + edge * scale, y: bar.current!.getBoundingClientRect().bottom });
    };
    const up = (e: PointerEvent) => {
      commit(drag.handle, limit(drag.handle, toMm(e.clientX)));
      setDrag(null);
      setGuide(null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    // Only when a drag starts or ends.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drag?.handle, at, scale]);

  const handle = (h: Handle, label: string, x: number) => (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={0}
      aria-valuenow={Math.round(value(h) * 10) / 100}
      aria-valuetext={`${String(Math.round(value(h)) / 10).replace(".", ",")} cm`}
      title={label}
      className={`ruler-handle ${h}${drag?.handle === h ? " active" : ""}`}
      style={{ left: x }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        setDrag({ handle: h, mm: value(h) });
      }}
      onKeyDown={(e) => {
        const dir = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!dir) return;
        e.preventDefault();
        // The right margin and indent grow to the left.
        commit(h, value(h) + (h === "right" || h === "indentRight" ? -dir : dir) * STEP);
      }}
    />
  );

  const ticks = [];
  if (at) {
    // Every quarter centimetre, counted from the left margin as in Google Docs.
    for (let q = -Math.floor(left / 2.5); left + q * 2.5 <= page.width + 0.01; q++) {
      const x = (left + q * 2.5) * scale;
      if (q % 4 === 0) {
        if (q !== 0)
          ticks.push(
            <span key={q} className="ruler-num" style={{ left: x }}>
              {Math.abs(q / 4)}
            </span>,
          );
      } else ticks.push(<i key={q} className={q % 2 === 0 ? "ruler-tick half" : "ruler-tick"} style={{ left: x }} />);
    }
  }

  return (
    <div className="ruler-bar" ref={bar} aria-label={t("Thước kẻ")}>
      {at && (
        <div className="ruler" style={{ left: at.left, width: at.width }}>
          <div className="ruler-margin" style={{ left: 0, width: left * scale }} />
          <div className="ruler-margin" style={{ right: 0, width: right * scale }} />
          {ticks}
          {handle("left", t("Lề trái"), left * scale)}
          {handle("right", t("Lề phải"), (page.width - right) * scale)}
          {handle("indent", t("Thụt lề trái"), (left + indent) * scale)}
          {handle("first", t("Thụt dòng đầu"), (left + first) * scale)}
          {handle("indentRight", t("Thụt lề phải"), (page.width - right - indentRight) * scale)}
        </div>
      )}
      {guide && <div className="ruler-guide" style={{ left: guide.x, top: guide.y }} />}
    </div>
  );
}

type Side = "top" | "bottom";

/** The ruler on the left in print layout: the top and bottom margins of the
 * sheet in view. */
export function VerticalRuler({ page, sheet, zoom, onPage }: { page: PageSetup; sheet: RefObject<HTMLElement | null>; zoom: number; onPage: (p: PageSetup) => void }) {
  const bar = useRef<HTMLDivElement>(null);
  // Where the sheet in view starts, relative to the ruler, and how tall it is.
  const [at, setAt] = useState<{ top: number; height: number } | null>(null);
  const [drag, setDrag] = useState<{ side: Side; mm: number } | null>(null);
  const [guide, setGuide] = useState<{ x: number; y: number } | null>(null);

  useEffect(() => {
    const el = sheet.current;
    const own = bar.current;
    if (!el || !own) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      const o = own.getBoundingClientRect();
      const z = r.width / (el.offsetWidth || r.width);
      const height = px(page.height) * z;
      const paper = r.top + el.clientTop * z;
      // The sheet across the middle of the window; a grown one is taller than the paper.
      const middle = (o.top + o.height / 2 - paper) / z;
      const sheets = measureSheets(el, z);
      const current = [...sheets].reverse().find((s) => s.top <= middle) ?? sheets[0];
      const next = { top: paper + current.top * z - o.top, height };
      setAt((prev) => (prev && Math.abs(prev.top - next.top) < 0.5 && Math.abs(prev.height - next.height) < 0.5 ? prev : next));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    ro.observe(own);
    // Any scroll may move the sheet.
    document.addEventListener("scroll", measure, { passive: true, capture: true });
    return () => {
      ro.disconnect();
      document.removeEventListener("scroll", measure, { capture: true });
    };
  }, [sheet, page.height, zoom]);

  const scale = at ? at.height / page.height : 0;
  const value = (s: Side) => (drag?.side === s ? drag.mm : page[s]);
  const limit = (s: Side, mm: number) => Math.max(0, Math.min(mm, page.height - page[s === "top" ? "bottom" : "top"] - MIN_TEXT));
  const commit = (s: Side, mm: number) => {
    const v = limit(s, mm);
    if (Math.abs(v - page[s]) > 0.01) onPage({ ...page, [s]: v });
  };

  useEffect(() => {
    if (!drag || !at || !bar.current) return;
    const origin = bar.current.getBoundingClientRect().top + at.top;
    const toMm = (y: number) => snap(drag.side === "top" ? (y - origin) / scale : page.height - (y - origin) / scale);
    const move = (e: PointerEvent) => {
      const mm = limit(drag.side, toMm(e.clientY));
      setDrag({ side: drag.side, mm });
      setGuide({ x: bar.current!.getBoundingClientRect().right, y: origin + (drag.side === "top" ? mm : page.height - mm) * scale });
    };
    const up = (e: PointerEvent) => {
      commit(drag.side, limit(drag.side, toMm(e.clientY)));
      setDrag(null);
      setGuide(null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    // Only when a drag starts or ends.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drag?.side, at, scale]);

  const top = value("top");
  const bottom = value("bottom");
  const handle = (s: Side, label: string, y: number) => (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-orientation="vertical"
      aria-valuemin={0}
      aria-valuenow={Math.round(value(s) * 10) / 100}
      aria-valuetext={`${String(Math.round(value(s)) / 10).replace(".", ",")} cm`}
      title={label}
      className={`ruler-handle vertical${drag?.side === s ? " active" : ""}`}
      style={{ top: y }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        setDrag({ side: s, mm: value(s) });
      }}
      onKeyDown={(e) => {
        const dir = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (!dir) return;
        e.preventDefault();
        // The bottom margin grows upwards.
        commit(s, value(s) + (s === "bottom" ? -dir : dir) * STEP);
      }}
    />
  );
  const ticks = [];
  if (at) {
    for (let q = -Math.floor(top / 2.5); top + q * 2.5 <= page.height + 0.01; q++) {
      const y = (top + q * 2.5) * scale;
      if (q % 4 === 0) {
        if (q !== 0)
          ticks.push(
            <span key={q} className="ruler-num" style={{ top: y }}>
              {Math.abs(q / 4)}
            </span>,
          );
      } else ticks.push(<i key={q} className={q % 2 === 0 ? "ruler-tick half" : "ruler-tick"} style={{ top: y }} />);
    }
  }
  return (
    <div className="vruler-bar" ref={bar} aria-label={t("Thước dọc")}>
      {at && (
        <div className="ruler vertical" style={{ top: at.top, height: at.height }}>
          <div className="ruler-margin" style={{ top: 0, height: top * scale }} />
          <div className="ruler-margin" style={{ bottom: 0, height: bottom * scale }} />
          {ticks}
          {handle("top", t("Lề trên"), top * scale)}
          {handle("bottom", t("Lề dưới"), (page.height - bottom) * scale)}
        </div>
      )}
      {guide && <div className="ruler-guide horizontal" style={{ left: guide.x, top: guide.y }} />}
    </div>
  );
}
