// Charts and images: things that float over the cells.

import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { Chart, registerables, type ChartConfiguration } from "chart.js";
import { Pencil, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import type { ChartValue, ImageValue } from "../extras";
import type { Session } from "../sync";
import type { Extra } from "../types";
import type { EditorCtx } from "./editor";

Chart.register(...registerables);

const SERIES = ["#3b78e7", "#e8710a", "#188038", "#d93025", "#9334e6", "#12a4af", "#f2a600", "#7b8794"];

/** Reads an image file, scaled down so it is reasonable to keep in the workbook. */
export async function readImage(file: File): Promise<{ src: string; w: number; h: number } | null> {
  try {
    const bitmap = await createImageBitmap(file);
    const scale = Math.min(1, 1400 / Math.max(bitmap.width, bitmap.height));
    const w = Math.max(1, Math.round(bitmap.width * scale));
    const h = Math.max(1, Math.round(bitmap.height * scale));
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    canvas.getContext("2d")!.drawImage(bitmap, 0, 0, w, h);
    const keepAlpha = file.type === "image/png" || file.type === "image/gif" || file.type === "image/webp";
    let src = canvas.toDataURL(keepAlpha ? "image/png" : "image/jpeg", 0.85);
    if (src.length > 1_500_000) src = canvas.toDataURL("image/jpeg", 0.8);
    return { src, w, h };
  } catch {
    return null;
  }
}

function chartConfig(session: Session, sheet: number, v: ChartValue): ChartConfiguration {
  const info = session.sheet(sheet);
  const r = { ...v.rect, r2: Math.min(v.rect.r2, Math.max(info?.maxRow ?? 1, v.rect.r1)), c2: Math.min(v.rect.c2, Math.max(info?.maxCol ?? 1, v.rect.c1)) };
  const data = session.range(sheet, r.r1, r.c1, r.r2, r.c2, true);
  // Series along rows are read as if they ran down columns.
  const across = <T,>(m: T[][], n: number, k: number): T[][] => Array.from({ length: k }, (_, j) => Array.from({ length: n }, (_, i) => m[i]?.[j] as T));
  const height = r.r2 - r.r1 + 1;
  const width = r.c2 - r.c1 + 1;
  const values = v.byRow ? across(data.values, height, width) : data.values;
  const text = v.byRow ? across(data.text ?? [], height, width) : (data.text ?? []);
  const rows = v.byRow ? width : height;
  const cols = v.byRow ? height : width;
  const firstRow = v.headerRow ? 1 : 0;
  const firstCol = v.labelCol ? 1 : 0;
  const labels: string[] = [];
  for (let i = firstRow; i < rows; i++) labels.push(v.labelCol ? (text[i]?.[0] ?? "") : String(i - firstRow + 1));
  const num = (x: unknown) => (typeof x === "number" ? x : null);
  const series: { label: string; data: (number | null)[] }[] = [];
  for (let j = firstCol; j < cols; j++) {
    const points: (number | null)[] = [];
    for (let i = firstRow; i < rows; i++) points.push(num(values[i]?.[j]));
    series.push({ label: v.headerRow ? (text[0]?.[j] ?? "") : t("Chuỗi {}", j - firstCol + 1), data: points });
  }
  const title = { display: v.title !== "", text: v.title, font: { size: 14, weight: 600 as const }, color: "#1f1f1f" };
  const common = { responsive: true, maintainAspectRatio: false, animation: false as const };
  if (v.type === "pie" || v.type === "doughnut") {
    const s = series[0] ?? { label: "", data: [] };
    return {
      type: v.type,
      data: { labels, datasets: [{ label: s.label, data: s.data, backgroundColor: labels.map((_, i) => SERIES[i % SERIES.length]), borderColor: "#fff", borderWidth: 2 }] },
      options: { ...common, plugins: { title, legend: { position: "right" } } },
    };
  }
  if (v.type === "scatter") {
    // The first column is x; every other column is a series of y values.
    const xs: (number | null)[] = [];
    for (let i = firstRow; i < rows; i++) xs.push(num(values[i]?.[0]));
    const ys = v.labelCol ? series : series.slice(1);
    return {
      type: "scatter",
      data: {
        datasets: ys.map((s, k) => ({
          label: s.label,
          data: s.data.map((y, i) => ({ x: xs[i] ?? i + 1, y: y ?? NaN })).filter((p) => !Number.isNaN(p.y)),
          backgroundColor: SERIES[k % SERIES.length],
        })),
      },
      options: { ...common, plugins: { title, legend: { display: ys.length > 1, position: "bottom" } } },
    };
  }
  const horizontal = v.type === "bar";
  const kind = v.type === "column" || v.type === "bar" ? "bar" : "line";
  return {
    type: kind,
    data: {
      labels,
      datasets: series.map((s, k) => ({
        label: s.label,
        data: s.data,
        backgroundColor: v.type === "area" ? SERIES[k % SERIES.length] + "55" : SERIES[k % SERIES.length],
        borderColor: SERIES[k % SERIES.length],
        borderWidth: kind === "line" ? 2 : 0,
        fill: v.type === "area",
        tension: 0.25,
        pointRadius: kind === "line" ? 2.5 : 0,
        borderRadius: kind === "bar" ? 3 : 0,
      })),
    },
    options: {
      ...common,
      indexAxis: horizontal ? "y" : "x",
      plugins: { title, legend: { display: series.length > 1 || v.headerRow, position: "bottom" } },
      scales: {
        x: { stacked: !!v.stacked, grid: { display: horizontal, color: "#eceef1" } },
        y: { stacked: !!v.stacked, grid: { display: !horizontal, color: "#eceef1" }, beginAtZero: true },
      },
    },
  } as ChartConfiguration;
}

/** The chart as a picture, for paper. */
export function chartImage(session: Session, sheet: number, value: ChartValue): string {
  const canvas = document.createElement("canvas");
  canvas.width = value.w;
  canvas.height = value.h;
  const config = chartConfig(session, sheet, value);
  const chart = new Chart(canvas, { ...config, options: { ...config.options, responsive: false, devicePixelRatio: 2 } } as ChartConfiguration);
  const picture = canvas.toDataURL("image/png");
  chart.destroy();
  return picture;
}

function ChartView({ ctx, value }: { ctx: EditorCtx; value: ChartValue }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const chart = useRef<Chart | null>(null);
  const version = ctx.session.version;
  const shape = JSON.stringify(value);
  // Worked out again only when the workbook or the chart's settings change.
  const key = useMemo(() => JSON.stringify(chartConfig(ctx.session, ctx.grid.sheet, value)), [version, shape]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!canvas.current) return;
    chart.current?.destroy();
    chart.current = new Chart(canvas.current, JSON.parse(key));
    return () => {
      chart.current?.destroy();
      chart.current = null;
    };
  }, [key]);
  return <canvas ref={canvas} role="img" aria-label={value.title || t("Biểu đồ")} />;
}

function Floating({ ctx, extra, selected, onSelect, onEdit }: { ctx: EditorCtx; extra: Extra; selected: boolean; onSelect: () => void; onEdit?: () => void }) {
  const { session, grid } = ctx;
  const v = extra.value as ChartValue | ImageValue;
  const z = grid.zoom;
  const [live, setLive] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  const origin = grid.cellOrigin(v.anchor.r, v.anchor.c);
  const box = live ?? { x: origin.x + (v.dx ?? 0), y: origin.y + (v.dy ?? 0), w: v.w, h: v.h };
  const ro = !session.canWrite;

  const start = (e: React.MouseEvent, mode: "move" | "size") => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    if (mode === "move") (e.currentTarget as HTMLElement).focus({ preventScroll: true });
    onSelect();
    if (ro) return;
    const from = { x: e.clientX, y: e.clientY };
    const first = { ...box };
    let last = first;
    const move = (ev: MouseEvent) => {
      const dx = (ev.clientX - from.x) / z;
      const dy = (ev.clientY - from.y) / z;
      last = mode === "move" ? { ...first, x: Math.max(0, first.x + dx), y: Math.max(0, first.y + dy) } : { ...first, w: Math.max(80, first.w + dx), h: Math.max(60, first.h + dy) };
      setLive(last);
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      setLive(null);
      if (last === first) return;
      const cell = grid.cellAtOffset(last.x, last.y);
      const o = grid.cellOrigin(cell.r, cell.c);
      session.apply([{ t: "extra", sheet: extra.sheet, kind: extra.kind, id: extra.id, value: { ...v, anchor: cell, dx: Math.round(last.x - o.x), dy: Math.round(last.y - o.y), w: Math.round(last.w), h: Math.round(last.h) } }]);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };

  const remove = () => session.apply([{ t: "extra", sheet: extra.sheet, kind: extra.kind, id: extra.id, value: null }]);

  return (
    <div
      data-r={v.anchor.r}
      data-c={v.anchor.c}
      className={`object${selected ? " selected" : ""} ${extra.kind}`}
      style={{ left: box.x * z, top: box.y * z, width: box.w * z, height: box.h * z }}
      tabIndex={0}
      onMouseDown={(e) => start(e, "move")}
      onDoubleClick={onEdit}
      onKeyDown={(e) => {
        if ((e.key === "Delete" || e.key === "Backspace") && !ro) {
          e.preventDefault();
          remove();
          grid.focus();
        }
        if (e.key === "Escape") grid.focus();
        e.stopPropagation();
      }}
    >
      {extra.kind === "chart" ? <ChartView ctx={ctx} value={v as ChartValue} /> : <img src={(v as ImageValue).src} alt="" draggable={false} />}
      {selected && !ro && (
        <>
          <div className="object-tools" onMouseDown={(e) => e.stopPropagation()}>
            {onEdit && (
              <Button variant="ghost" size="icon" className="icon-btn" title={t("Sửa biểu đồ")} aria-label={t("Sửa biểu đồ")} onClick={onEdit}>
                <Pencil size={14} />
              </Button>
            )}
            <Button variant="ghost" size="icon" className="icon-btn" title={t("Xoá")} aria-label={t("Xoá")} onClick={remove}>
              <Trash2 size={14} />
            </Button>
          </div>
          <div className="object-size" onMouseDown={(e) => start(e, "size")} />
        </>
      )}
    </div>
  );
}

export function Objects({ ctx, onEditChart }: { ctx: EditorCtx; onEditChart: (id: string) => void }) {
  const { session, grid } = ctx;
  const [selected, setSelected] = useState<string | null>(null);
  // Clicking the sheet lets go of the selected object.
  useEffect(() => grid.on("selection", () => setSelected(null)), [grid]);
  const items = session.extras().filter((e) => e.sheet === grid.sheet && (e.kind === "chart" || e.kind === "image") && e.value?.anchor);
  // A box just drawn has to be put on its side of the freeze lines.
  useLayoutEffect(() => grid.placeObjects());
  return createPortal(
    <>
      {items.map((e) => (
        <Floating
          key={e.id}
          ctx={ctx}
          extra={e}
          selected={selected === e.id}
          onSelect={() => {
            if (grid.editing) grid.commitEdit();
            setSelected(e.id);
          }}
          onEdit={e.kind === "chart" ? () => onEditChart(e.id) : undefined}
        />
      ))}
    </>,
    grid.objects,
  );
}
