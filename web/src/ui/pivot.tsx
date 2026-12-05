// A pivot table made of formulas: it needs nothing the file format lacks, and
// follows the data by itself.

import { useState } from "react";
import { Button } from "@/components/ui/button";
import * as cmd from "../commands";
import { t } from "../i18n";
import { colName } from "../types";
import type { EditorCtx } from "./editor";
import { Dialog } from "./kit";

const SUMMARIES = {
  SUM: ["SUMIFS", "SUM"],
  COUNTA: ["COUNTIFS", "COUNTA"],
  AVERAGE: ["AVERAGEIFS", "AVERAGE"],
  MIN: ["MINIFS", "MIN"],
  MAX: ["MAXIFS", "MAX"],
} as const;

export function PivotDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid, ui } = ctx;
  // Fixed when the dialog opens: the first row of the data names its columns.
  const [source] = useState(() => ({ rect: cmd.dataRegion(ctx), sheet: grid.sheet }));
  const { rect, sheet } = source;
  const heads = Array.from({ length: rect.c2 - rect.c1 + 1 }, (_, i) => session.cell(sheet, rect.r1, rect.c1 + i).text || colName(rect.c1 + i));
  const [by, setBy] = useState(0);
  const [of, setOf] = useState(Math.min(1, heads.length - 1));
  const [summary, setSummary] = useState<keyof typeof SUMMARIES>("SUM");

  const create = () => {
    const name = session.sheet(sheet)?.name ?? "";
    const column = (i: number) => {
      const c = colName(rect.c1 + i);
      return `'${name.replace(/'/g, "''")}'!$${c}$${rect.r1 + 1}:$${c}$${rect.r2}`;
    };
    const keys = column(by);
    const values = column(of);
    const groups = `SORT(UNIQUE(FILTER(${keys},${keys}<>"")))`;
    const [each, all] = SUMMARIES[summary];
    const one = each === "COUNTIFS" ? `COUNTIFS(${keys},g,${values},"<>")` : `${each}(${values},${keys},g)`;
    // One group at a time: the engine does not spread an array of criteria here.
    const grouped = `MAP(${groups},LAMBDA(g,${one}))`;
    const total = t("Tổng cộng");
    const before = new Set(session.sheets().map((s) => s.id));
    if (!session.apply([{ t: "addSheet" }])) return;
    const added = session.sheets().find((s) => !before.has(s.id));
    if (!added) return;
    session.apply([
      {
        t: "input",
        sheet: added.id,
        cells: [
          [1, 1, `'${heads[by]}`],
          [1, 2, `'${summary}: ${heads[of]}`],
          [2, 1, `=VSTACK(${groups},"${total}")`],
          [2, 2, `=VSTACK(${grouped},${all}(${values}))`],
        ],
      },
    ]);
    grid.setSheet(added.id);
    onClose();
    ui.notice(t("Đã tạo bảng tổng hợp ở trang tính mới."));
  };

  const pick = (label: string, value: number, set: (v: number) => void) => (
    <label className="field">
      <span>{label}</span>
      <select value={value} onChange={(e) => set(Number(e.target.value))}>
        {heads.map((h, i) => (
          <option key={i} value={i}>
            {h}
          </option>
        ))}
      </select>
    </label>
  );

  return (
    <Dialog
      title={t("Bảng tổng hợp")}
      onClose={onClose}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" onClick={create} disabled={rect.r2 <= rect.r1}>
            {t("Tạo")}
          </Button>
        </>
      }
    >
      {pick(t("Nhóm theo"), by, setBy)}
      {pick(t("Giá trị"), of, setOf)}
      <label className="field">
        <span>{t("Tóm tắt bằng")}</span>
        <select value={summary} onChange={(e) => setSummary(e.target.value as keyof typeof SUMMARIES)}>
          {Object.keys(SUMMARIES).map((s) => (
            <option key={s}>{s}</option>
          ))}
        </select>
      </label>
      {rect.r2 <= rect.r1 && <p className="muted">{t("Hãy chọn dữ liệu có dòng tiêu đề trước.")}</p>}
    </Dialog>
  );
}
