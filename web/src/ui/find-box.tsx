import { ChevronDown, ChevronUp, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { EditorCtx } from "./editor";

function escapeRe(s: string) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function FindBox({ ctx, replace, onClose }: { ctx: EditorCtx; replace: boolean; onClose: () => void }) {
  const { session, grid, ui } = ctx;
  const [query, setQuery] = useState("");
  const [to, setTo] = useState("");
  const [matchCase, setMatchCase] = useState(false);
  const [whole, setWhole] = useState(false);
  const [formulas, setFormulas] = useState(false);
  const [allSheets, setAllSheets] = useState(false);
  const [showReplace, setShowReplace] = useState(replace);
  const [at, setAt] = useState(-1);

  useEffect(() => setShowReplace(replace), [replace]);

  const hits = useMemo<[number, number, number][]>(() => {
    if (query === "") return [];
    return JSON.parse(session.wb.find(query, allSheets ? undefined : grid.sheet, matchCase, whole, formulas));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, matchCase, whole, formulas, allSheets, session.version, grid.sheet]);

  const show = (i: number) => {
    if (hits.length === 0) return;
    const n = ((i % hits.length) + hits.length) % hits.length;
    setAt(n);
    const [sheet, row, col] = hits[n];
    if (sheet !== grid.sheet) grid.setSheet(sheet);
    grid.selectCell(row, col);
  };

  const replaced = (input: string) => {
    if (whole) return to;
    return input.replace(new RegExp(escapeRe(query), matchCase ? "g" : "gi"), () => to);
  };

  const replaceOne = () => {
    if (hits.length === 0) return;
    const n = at < 0 ? 0 : at;
    const [sheet, row, col] = hits[n];
    const input = session.cell(sheet, row, col).input;
    const next = replaced(input);
    if (next !== input) session.apply([{ t: "input", sheet, cells: [[row, col, next]] }]);
    show(n);
  };

  const replaceAll = () => {
    const bySheet = new Map<number, [number, number, string][]>();
    let n = 0;
    for (const [sheet, row, col] of hits) {
      const input = session.cell(sheet, row, col).input;
      const next = replaced(input);
      if (next === input) continue;
      if (!bySheet.has(sheet)) bySheet.set(sheet, []);
      bySheet.get(sheet)!.push([row, col, next]);
      n++;
    }
    if (n === 0) {
      ui.notice("Không có gì để thay thế.");
      return;
    }
    if (session.apply([...bySheet].map(([sheet, cells]) => ({ t: "input", sheet, cells })))) ui.notice(`Đã thay thế ở ${n} ô.`);
  };

  return (
    <div className="findbox" role="search" onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <div className="find-row">
        <input
          autoFocus
          aria-label="Tìm"
          placeholder="Tìm trong trang tính"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setAt(-1);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") show(at + (e.shiftKey ? -1 : 1));
          }}
        />
        <span className="find-count">{query === "" ? "" : hits.length === 0 ? "0" : `${at < 0 ? "–" : at + 1}/${hits.length}${hits.length >= 5000 ? "+" : ""}`}</span>
        <button type="button" className="icon-btn" title="Kết quả trước" aria-label="Kết quả trước" onClick={() => show(at - 1)} disabled={hits.length === 0}>
          <ChevronUp size={16} />
        </button>
        <button type="button" className="icon-btn" title="Kết quả sau" aria-label="Kết quả sau" onClick={() => show(at + 1)} disabled={hits.length === 0}>
          <ChevronDown size={16} />
        </button>
        <button type="button" className="icon-btn" title="Đóng" aria-label="Đóng" onClick={onClose}>
          <X size={16} />
        </button>
      </div>
      {showReplace ? (
        <div className="find-row">
          <input aria-label="Thay bằng" placeholder="Thay bằng" value={to} onChange={(e) => setTo(e.target.value)} onKeyDown={(e) => e.key === "Enter" && replaceOne()} />
          <button type="button" className="btn" onClick={replaceOne} disabled={hits.length === 0 || !session.canWrite}>
            Thay
          </button>
          <button type="button" className="btn" onClick={replaceAll} disabled={hits.length === 0 || !session.canWrite}>
            Thay tất cả
          </button>
        </div>
      ) : (
        <button type="button" className="linklike" onClick={() => setShowReplace(true)}>
          Thay thế…
        </button>
      )}
      <div className="find-opts">
        <label>
          <input type="checkbox" checked={matchCase} onChange={(e) => setMatchCase(e.target.checked)} /> Phân biệt hoa thường
        </label>
        <label>
          <input type="checkbox" checked={whole} onChange={(e) => setWhole(e.target.checked)} /> Khớp cả ô
        </label>
        <label>
          <input type="checkbox" checked={formulas} onChange={(e) => setFormulas(e.target.checked)} /> Tìm trong công thức
        </label>
        <label>
          <input type="checkbox" checked={allSheets} onChange={(e) => setAllSheets(e.target.checked)} /> Mọi trang tính
        </label>
      </div>
    </div>
  );
}
