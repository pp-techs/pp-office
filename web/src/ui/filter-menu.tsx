import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { ArrowDownAZ, ArrowUpZA } from "lucide-react";
import { useMemo, useState } from "react";
import * as cmd from "../commands";
import type { FilterValue } from "../extras";
import { Popover, type Anchor } from "./kit";
import type { EditorCtx } from "./editor";

export function FilterMenu({ ctx, id, col, anchor, onClose }: { ctx: EditorCtx; id: string; col: number; anchor: Anchor; onClose: () => void }) {
  const { session, grid } = ctx;
  const extra = session.extrasOf(grid.sheet, "filter").find((e) => e.id === id);
  const filter = extra?.value as FilterValue | undefined;
  const values = useMemo<[string, number][]>(() => {
    if (!filter) return [];
    return JSON.parse(session.wb.distinct(grid.sheet, col, filter.rect.r1 + 1, filter.rect.r2));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, col, session.version]);
  const off = filter ? String(col - filter.rect.c1) : "0";
  const [hidden, setHidden] = useState<Set<string>>(() => new Set(filter?.cols?.[off] ?? []));
  const [query, setQuery] = useState("");
  if (!filter) return null;

  const shown = values.filter(([v]) => v.toLowerCase().includes(query.toLowerCase()));
  const apply = () => {
    const cols = { ...(filter.cols ?? {}) };
    if (hidden.size) cols[off] = [...hidden];
    else delete cols[off];
    session.apply(cmd.filterOps(ctx, id, { ...filter, cols }, filter));
    onClose();
  };
  const sort = (desc: boolean) => {
    const rect = { ...filter.rect, r1: filter.rect.r1 + 1 };
    if (rect.r2 >= rect.r1) cmd.sortRange(ctx, rect, [{ col, desc }]);
    onClose();
  };

  return (
    <Popover anchor={anchor} onClose={onClose} className="filter-menu">
      <button type="button" className="menu-item" onClick={() => sort(false)}>
        <span className="menu-icon">
          <ArrowDownAZ size={15} />
        </span>
        <span className="menu-label">{t("Sắp xếp A → Z")}</span>
      </button>
      <button type="button" className="menu-item" onClick={() => sort(true)}>
        <span className="menu-icon">
          <ArrowUpZA size={15} />
        </span>
        <span className="menu-label">{t("Sắp xếp Z → A")}</span>
      </button>
      <div className="menu-sep" />
      <div className="filter-tools">
        <button type="button" className="linklike" onClick={() => setHidden(new Set())}>
          {t("Chọn tất cả")}
        </button>
        <button type="button" className="linklike" onClick={() => setHidden(new Set(values.map(([v]) => v)))}>
          {t("Bỏ chọn")}
        </button>
      </div>
      <input className="filter-search" placeholder={t("Tìm giá trị…")} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
      <div className="filter-list">
        {shown.slice(0, 1000).map(([v, n]) => (
          <label key={v}>
            <input
              type="checkbox"
              checked={!hidden.has(v)}
              onChange={(e) => {
                const next = new Set(hidden);
                if (e.target.checked) next.delete(v);
                else next.add(v);
                setHidden(next);
              }}
            />
            <span>{v === "" ? t("(Trống)") : v}</span>
            <small>{n}</small>
          </label>
        ))}
        {shown.length === 0 && <p className="muted">{t("Không có giá trị nào.")}</p>}
      </div>
      <div className="filter-foot">
        <Button variant="outline" className="btn" onClick={onClose}>
          {t("Huỷ")}
        </Button>
        <Button className="btn primary" onClick={apply}>
          {t("Áp dụng")}
        </Button>
      </div>
    </Popover>
  );
}
