// The ruler above the page, as in Google Docs: drag the margins of the page
// and the left indent of the paragraph at the caret.

import { useEditorState, type Editor } from "@tiptap/react";
import { useEffect, useRef, useState, type RefObject } from "react";
import { MIN_TEXT, type PageSetup } from "../text/page";

const PT_PER_MM = 72 / 25.4;
/** Margins and indents move in whole millimetres. */
const snap = (mm: number) => Math.round(mm);
/** Arrow keys move a handle by a quarter centimetre. */
const STEP = 2.5;

type Handle = "left" | "right" | "indent";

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
    const scroller = el.closest(".doc-scroll");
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
    scroller?.addEventListener("scroll", measure, { passive: true });
    window.addEventListener("resize", measure);
    return () => {
      ro.disconnect();
      scroller?.removeEventListener("scroll", measure);
      window.removeEventListener("resize", measure);
    };
  }, [sheet, bar]);
  return at;
}

export function Ruler({ editor, page, sheet, onPage }: { editor: Editor; page: PageSetup; sheet: RefObject<HTMLElement | null>; onPage: (p: PageSetup) => void }) {
  const bar = useRef<HTMLDivElement>(null);
  const at = useSheet(sheet, bar);
  const indentPt = useEditorState({
    editor,
    selector: ({ editor: e }) => {
      const { $from } = e.state.selection;
      for (let d = $from.depth; d > 0; d--) {
        const n = $from.node(d);
        if (n.type.name === "paragraph" || n.type.name === "heading") return (n.attrs.indent as number | null) ?? 0;
      }
      return 0;
    },
  });
  const [drag, setDrag] = useState<Drag | null>(null);
  const [guide, setGuide] = useState<{ x: number; y: number } | null>(null);

  const scale = at ? at.width / page.width : 0; // pixels per millimetre
  const text = page.width - page.left - page.right;
  const value = (h: Handle) => (drag?.handle === h ? drag.mm : h === "left" ? page.left : h === "right" ? page.right : indentPt / PT_PER_MM);
  const left = value("left");
  const right = value("right");
  const indent = value("indent");

  const limit = (h: Handle, mm: number) => {
    if (h === "left") return Math.max(0, Math.min(mm, page.width - page.right - MIN_TEXT));
    if (h === "right") return Math.max(0, Math.min(mm, page.width - page.left - MIN_TEXT));
    return Math.max(0, Math.min(mm, text - 5));
  };
  const commit = (h: Handle, mm: number) => {
    const v = limit(h, mm);
    if (h === "indent") {
      editor.chain().focus().setIndent(v * PT_PER_MM).run();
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
      return snap(fromEdge - page.left);
    };
    const move = (e: PointerEvent) => {
      const mm = limit(drag.handle, toMm(e.clientX));
      setDrag({ handle: drag.handle, mm });
      const edge = drag.handle === "right" ? page.width - mm : drag.handle === "left" ? mm : page.left + mm;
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
        // The right margin grows to the left.
        commit(h, value(h) + (h === "right" ? -dir : dir) * STEP);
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
    <div className="ruler-bar" ref={bar} aria-label="Thước kẻ">
      {at && (
        <div className="ruler" style={{ left: at.left, width: at.width }}>
          <div className="ruler-margin" style={{ left: 0, width: left * scale }} />
          <div className="ruler-margin" style={{ right: 0, width: right * scale }} />
          {ticks}
          {handle("left", "Lề trái", left * scale)}
          {handle("right", "Lề phải", (page.width - right) * scale)}
          {handle("indent", "Thụt lề trái", (left + indent) * scale)}
        </div>
      )}
      {guide && <div className="ruler-guide" style={{ left: guide.x, top: guide.y }} />}
    </div>
  );
}
