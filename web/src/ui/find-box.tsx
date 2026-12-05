import { Button } from "@/components/ui/button";
import { t } from "../i18n";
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
  const [regex, setRegex] = useState(false);
  const [allSheets, setAllSheets] = useState(false);
  const [showReplace, setShowReplace] = useState(replace);
  const [at, setAt] = useState(-1);

  useEffect(() => setShowReplace(replace), [replace]);

  const hits = useMemo<[number, number, number][]>(() => {
    if (query === "") return [];
    return JSON.parse(session.wb.find(query, allSheets ? undefined : grid.sheet, matchCase, whole, formulas, regex));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, matchCase, whole, formulas, regex, allSheets, session.version, grid.sheet]);

  const show = (i: number) => {
    if (hits.length === 0) return;
    const n = ((i % hits.length) + hits.length) % hits.length;
    setAt(n);
    const [sheet, row, col] = hits[n];
    if (sheet !== grid.sheet) grid.setSheet(sheet);
    grid.selectCell(row, col);
  };

  const replaced = (input: string) => {
    const flags = matchCase ? "g" : "gi";
    if (regex) {
      try {
        // Here `$1` in the replacement is the first group.
        return input.replace(new RegExp(whole ? `^(?:${query})$` : query, flags), to);
      } catch {
        return input;
      }
    }
    if (whole) return to;
    return input.replace(new RegExp(escapeRe(query), flags), () => to);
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
      ui.notice(t("Không có gì để thay thế."));
      return;
    }
    if (session.apply([...bySheet].map(([sheet, cells]) => ({ t: "input", sheet, cells })))) ui.notice(t("Đã thay thế ở {} ô.", n));
  };

  return (
    <div className="findbox" role="search" onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <div className="find-row">
        <input
          autoFocus
          aria-label={t("Tìm")}
          placeholder={t("Tìm trong trang tính")}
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
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Kết quả trước")} aria-label={t("Kết quả trước")} onClick={() => show(at - 1)} disabled={hits.length === 0}>
          <ChevronUp size={16} />
        </Button>
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Kết quả sau")} aria-label={t("Kết quả sau")} onClick={() => show(at + 1)} disabled={hits.length === 0}>
          <ChevronDown size={16} />
        </Button>
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Đóng")} aria-label={t("Đóng")} onClick={onClose}>
          <X size={16} />
        </Button>
      </div>
      {showReplace ? (
        <div className="find-row">
          <input aria-label={t("Thay bằng")} placeholder={t("Thay bằng")} value={to} onChange={(e) => setTo(e.target.value)} onKeyDown={(e) => e.key === "Enter" && replaceOne()} />
          <Button variant="outline" className="btn" onClick={replaceOne} disabled={hits.length === 0 || !session.canWrite}>
            {t("Thay")}
          </Button>
          <Button variant="outline" className="btn" onClick={replaceAll} disabled={hits.length === 0 || !session.canWrite}>
            {t("Thay tất cả")}
          </Button>
        </div>
      ) : (
        <button type="button" className="linklike" onClick={() => setShowReplace(true)}>
          {t("Thay thế…")}
        </button>
      )}
      <div className="find-opts">
        <label>
          <input type="checkbox" checked={matchCase} onChange={(e) => setMatchCase(e.target.checked)} />{" "}{t("Phân biệt hoa thường")}
        </label>
        <label>
          <input type="checkbox" checked={whole} onChange={(e) => setWhole(e.target.checked)} />{" "}{t("Khớp cả ô")}
        </label>
        <label>
          <input type="checkbox" checked={regex} onChange={(e) => setRegex(e.target.checked)} />{" "}{t("Biểu thức chính quy")}
        </label>
        <label>
          <input type="checkbox" checked={formulas} onChange={(e) => setFormulas(e.target.checked)} />{" "}{t("Tìm trong công thức")}
        </label>
        <label>
          <input type="checkbox" checked={allSheets} onChange={(e) => setAllSheets(e.target.checked)} />{" "}{t("Mọi trang tính")}
        </label>
      </div>
    </div>
  );
}
