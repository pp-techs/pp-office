import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { Trash2 } from "lucide-react";
import { useState } from "react";
import * as cmd from "../commands";
import { describe, type ChartType, type ChartValue, type ValidationType, type ValidationValue } from "../extras";
import { newId } from "../sync";
import { colName, parseRect, rectName, type Op, type Rect } from "../types";
import { goTo } from "./formula-bar";
import { Dialog } from "./kit";
import type { EditorCtx } from "./editor";

function Foot({ onClose, onOk, ok = t("Lưu"), disabled }: { onClose: () => void; onOk: () => void; ok?: string; disabled?: boolean }) {
  return (
    <>
      <Button variant="outline" className="btn" onClick={onClose}>
        {t("Huỷ")}
      </Button>
      <Button className="btn primary" onClick={onOk} disabled={disabled}>
        {ok}
      </Button>
    </>
  );
}

export function LinkDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const { ar: row, ac: col } = grid.sel;
  const cell = session.cell(grid.sheet, row, col);
  const [target, setTarget] = useState(cell.link ? (cell.link.type === "External" ? cell.link.target : cell.link.location) : "");
  const [label, setLabel] = useState(cell.text);
  const save = () => {
    const t = target.trim();
    if (t === "") {
      if (cell.link) session.apply([{ t: "link", sheet: grid.sheet, row, col, link: null }]);
      onClose();
      return;
    }
    // Something like Sheet2!A1 points inside the workbook.
    const internal = /^[^:/]+![A-Za-z$]+[0-9$]+/.test(t) || (parseRect(t) != null && !t.includes("."));
    const link = internal ? { type: "Internal", location: t } : { type: "External", target: /^[a-z][a-z0-9+.-]*:/i.test(t) ? t : `https://${t}`, tooltip: null };
    const op: Op = { t: "link", sheet: grid.sheet, row, col, link };
    const text = label.trim();
    if (text !== "" && text !== cell.text) op.label = text;
    else if (cell.text === "") op.label = t;
    if (session.apply([op])) onClose();
  };
  return (
    <Dialog title={t("Liên kết")} onClose={onClose} footer={<Foot onClose={onClose} onOk={save} ok={t("Áp dụng")} />}>
      <label className="field">
        <span>{t("Văn bản hiển thị")}</span>
        <input value={label} onChange={(e) => setLabel(e.target.value)} />
      </label>
      <label className="field">
        <span>{t("Địa chỉ web, email hoặc ô (ví dụ Sheet2!A1)")}</span>
        <input autoFocus value={target} placeholder="https://…" onChange={(e) => setTarget(e.target.value)} onKeyDown={(e) => e.key === "Enter" && save()} />
      </label>
      {cell.link && <p className="muted">{t("Để trống địa chỉ để gỡ liên kết.")}</p>}
    </Dialog>
  );
}

const CHART_TYPES: [ChartType, string][] = [
  ["column", t("Cột")],
  ["bar", "Thanh ngang"],
  ["line", t("Đường")],
  ["area", t("Vùng")],
  ["pie", t("Tròn")],
  ["doughnut", t("Vành khuyên")],
  ["scatter", t("Phân tán")],
];

export function ChartDialog({ ctx, id, onClose }: { ctx: EditorCtx; id?: string; onClose: () => void }) {
  const { session, grid } = ctx;
  const existing = id ? (session.extrasOf(grid.sheet, "chart").find((e) => e.id === id)?.value as ChartValue | undefined) : undefined;
  const region = existing?.rect ?? cmd.dataRegion(ctx);
  const [range, setRange] = useState(rectName(region));
  const [type, setType] = useState<ChartType>(existing?.type ?? "column");
  const [title, setTitle] = useState(existing?.title ?? "");
  const guess = () => {
    const first = session.range(grid.sheet, region.r1, region.c1, region.r1, region.c2).values[0] ?? [];
    return first.length > 0 && first.every((v) => typeof v === "string" || v == null) && region.r2 > region.r1;
  };
  const guessLabels = () => {
    if (region.c2 === region.c1) return false;
    const col = session.range(grid.sheet, Math.min(region.r2, region.r1 + 1), region.c1, Math.min(region.r2, region.r1 + 5), region.c1).values;
    return col.some((r) => typeof r[0] === "string");
  };
  const [headerRow, setHeaderRow] = useState(existing?.headerRow ?? guess());
  const [labelCol, setLabelCol] = useState(existing?.labelCol ?? guessLabels());
  const [stacked, setStacked] = useState(existing?.stacked ?? false);
  const [byRow, setByRow] = useState(existing?.byRow ?? false);
  const rect = parseRect(range);
  const save = () => {
    if (!rect) return;
    const v = grid.visible();
    const value: ChartValue = {
      anchor: existing?.anchor ?? { r: Math.max(v.r1 + 1, 1), c: Math.min(Math.max(rect.c2 + 2, v.c1 + 1), v.c2) },
      dx: existing?.dx ?? 0,
      dy: existing?.dy ?? 0,
      w: existing?.w ?? 520,
      h: existing?.h ?? 320,
      type,
      rect,
      title,
      headerRow,
      labelCol,
      stacked,
      ...(byRow ? { byRow } : {}),
    };
    if (session.apply([{ t: "extra", sheet: grid.sheet, kind: "chart", id: id ?? newId(), value }])) onClose();
  };
  return (
    <Dialog title={id ? t("Sửa biểu đồ") : t("Chèn biểu đồ")} onClose={onClose} footer={<Foot onClose={onClose} onOk={save} ok={id ? t("Lưu") : t("Chèn")} disabled={!rect} />}>
      <label className="field">
        <span>{t("Dải dữ liệu")}</span>
        <input autoFocus value={range} onChange={(e) => setRange(e.target.value)} className={rect ? "" : "bad"} />
      </label>
      <label className="field">
        <span>{t("Loại biểu đồ")}</span>
        <select value={type} onChange={(e) => setType(e.target.value as ChartType)}>
          {CHART_TYPES.map(([v, l]) => (
            <option key={v} value={v}>
              {l}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        <span>{t("Tiêu đề")}</span>
        <input value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <label className="check">
        <input type="checkbox" checked={byRow} onChange={(e) => setByRow(e.target.checked)} />{" "}{t("Chuỗi theo hàng")}
      </label>
      <label className="check">
        <input type="checkbox" checked={headerRow} onChange={(e) => setHeaderRow(e.target.checked)} />{" "}
        {byRow ? t("Cột đầu tiên là tên chuỗi") : t("Hàng đầu tiên là tên chuỗi")}
      </label>
      <label className="check">
        <input type="checkbox" checked={labelCol} onChange={(e) => setLabelCol(e.target.checked)} />{" "}
        {byRow ? t("Hàng đầu tiên là nhãn") : t("Cột đầu tiên là nhãn")}
      </label>
      {(type === "column" || type === "bar" || type === "area") && (
        <label className="check">
          <input type="checkbox" checked={stacked} onChange={(e) => setStacked(e.target.checked)} />{" "}{t("Xếp chồng")}
        </label>
      )}
    </Dialog>
  );
}

const VALIDATION_TYPES: [ValidationType, string][] = [
  ["list", t("Danh sách thả xuống")],
  ["range", t("Danh sách từ một dải ô")],
  ["checkbox", t("Hộp kiểm")],
  ["number", t("Số")],
  ["textLength", t("Độ dài văn bản")],
  ["date", t("Ngày")],
];

const OPS: [NonNullable<ValidationValue["op"]>, string][] = [
  ["between", t("trong khoảng")],
  ["notBetween", t("ngoài khoảng")],
  ["gt", t("lớn hơn")],
  ["gte", t("lớn hơn hoặc bằng")],
  ["lt", t("nhỏ hơn")],
  ["lte", t("nhỏ hơn hoặc bằng")],
  ["eq", t("bằng")],
  ["neq", t("khác")],
];

export function ValidationDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const sel = grid.usedRanges()[grid.sel.ranges.length - 1];
  const rules = session.extrasOf(grid.sheet, "validation");
  const hit = rules.find((e) => {
    const r = (e.value as ValidationValue).rect;
    return r && grid.sel.ar >= r.r1 && grid.sel.ar <= r.r2 && grid.sel.ac >= r.c1 && grid.sel.ac <= r.c2;
  });
  const old = hit?.value as ValidationValue | undefined;
  const [range, setRange] = useState(rectName(old?.rect ?? sel));
  const [type, setType] = useState<ValidationType>(old?.type ?? "list");
  const [values, setValues] = useState((old?.values ?? []).join("\n"));
  const [source, setSource] = useState(old?.source ?? "");
  const [op, setOp] = useState<NonNullable<ValidationValue["op"]>>(old?.op ?? "between");
  const [a, setA] = useState(old?.a ?? "");
  const [b, setB] = useState(old?.b ?? "");
  const [strict, setStrict] = useState(old?.strict ?? true);
  const rect = parseRect(range);
  const two = op === "between" || op === "notBetween";
  const save = () => {
    if (!rect) return;
    const value: ValidationValue = { rect, type, strict };
    if (type === "list")
      value.values = values
        .split(/\n|,/)
        .map((v) => v.trim())
        .filter(Boolean);
    if (type === "range") value.source = source.trim();
    if (type === "number" && old?.integer) value.integer = true;
    if (type === "number" || type === "textLength" || type === "date") {
      value.op = op;
      value.a = a.trim();
      if (two) value.b = b.trim();
    }
    if (session.apply([{ t: "extra", sheet: grid.sheet, kind: "validation", id: hit?.id ?? newId(), value }])) onClose();
  };
  return (
    <Dialog
      title={t("Xác thực dữ liệu")}
      onClose={onClose}
      footer={
        <>
          {hit && (
            <Button variant="destructive" className="btn danger left" onClick={() => (session.apply([{ t: "extra", sheet: grid.sheet, kind: "validation", id: hit.id, value: null }]), onClose())}>
              {t("Xoá quy tắc")}
            </Button>
          )}
          <Foot onClose={onClose} onOk={save} disabled={!rect} />
        </>
      }
    >
      <label className="field">
        <span>{t("Áp dụng cho dải ô")}</span>
        <input value={range} onChange={(e) => setRange(e.target.value)} className={rect ? "" : "bad"} />
      </label>
      <label className="field">
        <span>{t("Tiêu chí")}</span>
        <select value={type} onChange={(e) => setType(e.target.value as ValidationType)}>
          {VALIDATION_TYPES.map(([v, l]) => (
            <option key={v} value={v}>
              {l}
            </option>
          ))}
        </select>
      </label>
      {type === "list" && (
        <label className="field">
          <span>{t("Các giá trị (mỗi dòng một giá trị)")}</span>
          <textarea rows={5} value={values} onChange={(e) => setValues(e.target.value)} />
        </label>
      )}
      {type === "range" && (
        <label className="field">
          <span>{t("Dải ô chứa các giá trị (ví dụ Sheet2!A1:A20)")}</span>
          <input value={source} onChange={(e) => setSource(e.target.value)} />
        </label>
      )}
      {(type === "number" || type === "textLength" || type === "date") && (
        <div className="field-row">
          <select value={op} onChange={(e) => setOp(e.target.value as typeof op)} aria-label={t("Phép so sánh")}>
            {OPS.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
          <input aria-label={t("Giá trị")} type={type === "date" ? "date" : "text"} value={a} onChange={(e) => setA(e.target.value)} />
          {two && <input aria-label={t("Giá trị thứ hai")} type={type === "date" ? "date" : "text"} value={b} onChange={(e) => setB(e.target.value)} />}
        </div>
      )}
      {type !== "checkbox" && (
        <label className="check">
          <input type="checkbox" checked={strict} onChange={(e) => setStrict(e.target.checked)} />{" "}{t("Từ chối dữ liệu không hợp lệ (bỏ chọn để chỉ cảnh báo)")}
        </label>
      )}
      {rules.length > 0 && (
        <div className="rule-list">
          <h3>{t("Quy tắc trên trang tính này")}</h3>
          {rules.map((e) => {
            const v = e.value as ValidationValue;
            return (
              <div key={e.id} className="rule">
                <span>
                  <b>{v.rect ? rectName(v.rect) : "?"}</b> — {describe(v)}
                </span>
                <Button variant="ghost" size="icon" className="icon-btn" aria-label={t("Xoá quy tắc")} title={t("Xoá quy tắc")} onClick={() => session.apply([{ t: "extra", sheet: grid.sheet, kind: "validation", id: e.id, value: null }])}>
                  <Trash2 size={14} />
                </Button>
              </div>
            );
          })}
        </div>
      )}
    </Dialog>
  );
}

export function NamesDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const names = session.names();
  const p = grid.primary();
  const abs = (r: Rect) => (r.r1 === r.r2 && r.c1 === r.c2 ? `$${colName(r.c1)}$${r.r1}` : `$${colName(r.c1)}$${r.r1}:$${colName(r.c2)}$${r.r2}`);
  const sheetName = session.sheet(grid.sheet)?.name ?? "";
  const q = /^[A-Za-z_][A-Za-z0-9_]*$/.test(sheetName) ? sheetName : `'${sheetName.replace(/'/g, "''")}'`;
  const [name, setName] = useState("");
  const [formula, setFormula] = useState(`${q}!${abs(grid.usedRanges()[grid.sel.ranges.length - 1] ?? p)}`);
  const ok = /^[A-Za-z_][A-Za-z0-9_.]*$/.test(name) && !parseRect(name) && formula.trim() !== "";
  return (
    <Dialog title={t("Dải ô được đặt tên")} onClose={onClose} width={480}>
      {names.length === 0 && <p className="muted">{t("Chưa có tên nào. Tên dùng được trong công thức, ví dụ =SUM(DoanhThu).")}</p>}
      <div className="rule-list">
        {names.map((n) => (
          <div key={`${n.name}:${n.scope}`} className="rule">
            <button
              type="button"
              className="linklike"
              onClick={() => {
                goTo(ctx, n.formula);
                onClose();
              }}
            >
              <b>{n.name}</b> — {n.formula}
            </button>
            {session.canWrite && (
              <Button variant="ghost" size="icon" className="icon-btn" aria-label={t("Xoá tên {}", n.name)} title={t("Xoá")} onClick={() => session.apply([{ t: "nameSet", name: n.name, scope: n.scope ?? undefined, formula: null }])}>
                <Trash2 size={14} />
              </Button>
            )}
          </div>
        ))}
      </div>
      {session.canWrite && (
        <>
          <h3>{t("Thêm tên")}</h3>
          <div className="field-row">
            <input aria-label={t("Tên")} placeholder={t("Tên (không dấu cách)")} value={name} onChange={(e) => setName(e.target.value)} />
            <input aria-label={t("Dải ô")} value={formula} onChange={(e) => setFormula(e.target.value)} />
            <Button
             
              className="btn primary"
              disabled={!ok}
              onClick={() => {
                if (session.apply([{ t: "nameSet", name, formula: formula.trim().replace(/^=/, "") }])) setName("");
              }}
            >
              {t("Thêm")}
            </Button>
          </div>
        </>
      )}
    </Dialog>
  );
}

export function SortDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const region = cmd.dataRegion(ctx);
  const [range, setRange] = useState(rectName(region));
  const [header, setHeader] = useState(true);
  const [keys, setKeys] = useState<{ col: number; desc: boolean }[]>([{ col: Math.min(Math.max(grid.sel.ac, region.c1), region.c2), desc: false }]);
  const rect = parseRect(range);
  const heads = rect && header ? (session.range(grid.sheet, rect.r1, rect.c1, rect.r1, rect.c2, true).text?.[0] ?? []) : [];
  const cols: number[] = [];
  if (rect) for (let c = rect.c1; c <= Math.min(rect.c2, rect.c1 + 200); c++) cols.push(c);
  const save = () => {
    if (!rect) return;
    const body = header ? { ...rect, r1: rect.r1 + 1 } : rect;
    if (body.r2 < body.r1) return;
    cmd.sortRange(ctx, body, keys);
    onClose();
  };
  return (
    <Dialog title={t("Sắp xếp dải ô")} onClose={onClose} footer={<Foot onClose={onClose} onOk={save} ok={t("Sắp xếp")} disabled={!rect} />}>
      <label className="field">
        <span>{t("Dải ô")}</span>
        <input value={range} onChange={(e) => setRange(e.target.value)} className={rect ? "" : "bad"} />
      </label>
      <label className="check">
        <input type="checkbox" checked={header} onChange={(e) => setHeader(e.target.checked)} />{" "}{t("Dữ liệu có hàng tiêu đề")}
      </label>
      {keys.map((k, i) => (
        <div className="field-row" key={i}>
          <select aria-label={t("Cột sắp xếp")} value={k.col} onChange={(e) => setKeys(keys.map((x, j) => (j === i ? { ...x, col: Number(e.target.value) } : x)))}>
            {cols.map((c) => (
              <option key={c} value={c}>
                {heads[c - (rect?.c1 ?? 1)] ? t("{} (cột {})", heads[c - rect!.c1], colName(c)) : t("Cột {}", colName(c))}
              </option>
            ))}
          </select>
          <select aria-label={t("Thứ tự")} value={k.desc ? "d" : "a"} onChange={(e) => setKeys(keys.map((x, j) => (j === i ? { ...x, desc: e.target.value === "d" } : x)))}>
            <option value="a">A → Z</option>
            <option value="d">Z → A</option>
          </select>
          {keys.length > 1 && (
            <Button variant="ghost" size="icon" className="icon-btn" aria-label={t("Bỏ cột sắp xếp")} onClick={() => setKeys(keys.filter((_, j) => j !== i))}>
              <Trash2 size={14} />
            </Button>
          )}
        </div>
      ))}
      <button type="button" className="linklike" onClick={() => setKeys([...keys, { col: cols[0] ?? 1, desc: false }])}>
        {t("Thêm cột sắp xếp")}
      </button>
    </Dialog>
  );
}

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const M = isMac ? "⌘" : "Ctrl";
const SHORTCUTS: [string, string][] = [
  [`${M}+Z / ${M}+Y`, t("Hoàn tác / Làm lại")],
  [`${M}+C / ${M}+X / ${M}+V`, t("Sao chép / Cắt / Dán")],
  [`${M}+Shift+V`, t("Dán chỉ giá trị")],
  [`${M}+B / I / U`, t("Đậm / Nghiêng / Gạch chân")],
  [`${M}+Shift+X`, t("Gạch ngang")],
  [`${M}+\\`, t("Xoá định dạng")],
  [`${M}+F / ${M}+H`, t("Tìm / Tìm và thay thế")],
  [`${M}+K`, t("Chèn liên kết")],
  [`${M}+Alt+M`, t("Thêm nhận xét")],
  [`${M}+A`, t("Chọn tất cả")],
  ["Shift+Space / " + M + "+Space", t("Chọn hàng / Chọn cột")],
  [t("{}+Mũi tên", M), t("Tới mép vùng dữ liệu")],
  [t("Shift+Mũi tên"), t("Mở rộng vùng chọn")],
  ["Enter / F2", t("Sửa ô")],
  ["Alt+Enter", t("Xuống dòng trong ô")],
  [`${M}+Enter`, t("Điền vùng chọn bằng nội dung đang nhập")],
  [`${M}+D / ${M}+R`, t("Điền xuống / Điền sang phải")],
  [`${M}+;`, t("Chèn ngày hôm nay")],
  ["F4", t("Đổi kiểu tham chiếu ($A$1) khi sửa công thức")],
  ["Alt+↓", t("Mở danh sách thả xuống")],
  ["Delete", t("Xoá nội dung")],
  ["Esc", t("Huỷ sửa ô")],
];

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog title={t("Phím tắt")} onClose={onClose} width={520}>
      <table className="shortcuts">
        <tbody>
          {SHORTCUTS.map(([k, d]) => (
            <tr key={k}>
              <td>
                <kbd>{k}</kbd>
              </td>
              <td>{d}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Dialog>
  );
}
