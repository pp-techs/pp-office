import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { parseRect, rectName } from "../types";
import { Panel } from "./kit";
import type { EditorCtx } from "./editor";

type Kind =
  | "notBlank"
  | "blank"
  | "contains"
  | "notContains"
  | "begins"
  | "ends"
  | "textIs"
  | "gt"
  | "gte"
  | "lt"
  | "lte"
  | "eq"
  | "neq"
  | "between"
  | "notBetween"
  | "duplicate"
  | "unique"
  | "above"
  | "below"
  | "top"
  | "bottom"
  | "formula"
  | "scale"
  | "bar";

const KINDS: [Kind, string, number][] = [
  ["notBlank", t("Ô không trống"), 0],
  ["blank", t("Ô trống"), 0],
  ["contains", t("Văn bản chứa"), 1],
  ["notContains", t("Văn bản không chứa"), 1],
  ["begins", t("Văn bản bắt đầu bằng"), 1],
  ["ends", t("Văn bản kết thúc bằng"), 1],
  ["textIs", t("Văn bản chính xác là"), 1],
  ["gt", t("Lớn hơn"), 1],
  ["gte", t("Lớn hơn hoặc bằng"), 1],
  ["lt", t("Nhỏ hơn"), 1],
  ["lte", t("Nhỏ hơn hoặc bằng"), 1],
  ["eq", t("Bằng"), 1],
  ["neq", t("Khác"), 1],
  ["between", t("Trong khoảng"), 2],
  ["notBetween", t("Ngoài khoảng"), 2],
  ["duplicate", t("Giá trị trùng lặp"), 0],
  ["unique", t("Giá trị duy nhất"), 0],
  ["above", t("Trên trung bình"), 0],
  ["below", t("Dưới trung bình"), 0],
  ["top", t("N giá trị lớn nhất"), 1],
  ["bottom", t("N giá trị nhỏ nhất"), 1],
  ["formula", t("Công thức tuỳ chỉnh"), 1],
  ["scale", t("Thang màu"), 0],
  ["bar", t("Thanh dữ liệu"), 0],
];

const TEXT_OPS: Partial<Record<Kind, string>> = { contains: "Contains", notContains: "DoesNotContain", begins: "BeginsWith", ends: "EndsWith", textIs: "Equals" };
const VALUE_OPS: Partial<Record<Kind, string>> = { gt: "GreaterThan", gte: "GreaterThanOrEqual", lt: "LessThan", lte: "LessThanOrEqual", eq: "Equal", neq: "NotEqual", between: "Between", notBetween: "NotBetween" };

interface Form {
  index: number | null;
  range: string;
  kind: Kind;
  a: string;
  b: string;
  fill: string;
  color: string;
  bold: boolean;
  italic: boolean;
  low: string;
  high: string;
}

const PRESETS: [string, string][] = [
  ["#b7e1cd", "#0b5a37"],
  ["#fce8b2", "#7a5200"],
  ["#f4c7c3", "#8a1c14"],
  ["#c9daf8", "#1c4587"],
  ["#d9d2e9", "#351c75"],
];

function toRule(f: Form): any {
  const format = {
    font: { b: f.bold || undefined, i: f.italic || undefined, color: f.color || undefined },
    fill: f.fill ? { color: f.fill } : null,
    border: null,
    num_fmt: null,
    alignment: null,
  };
  const base = { format, stop_if_true: false };
  switch (f.kind) {
    case "blank":
      return { type: "Blanks", ...base };
    case "notBlank":
      return { type: "NotBlanks", ...base };
    case "duplicate":
      return { type: "DuplicateValues", ...base };
    case "unique":
      return { type: "UniqueValues", ...base };
    case "above":
      return { type: "AboveAverage", ...base };
    case "below":
      return { type: "BelowAverage", ...base };
    case "top":
      return { type: "Top10", rank: Math.max(1, Number(f.a) || 10), percent: false, ...base };
    case "bottom":
      return { type: "Bottom10", rank: Math.max(1, Number(f.a) || 10), percent: false, ...base };
    case "formula":
      return { type: "Formula", formula: f.a.replace(/^=/, ""), ...base };
    case "scale":
      return {
        type: "ColorScale",
        thresholds: [
          { cfvo: "Min", color: f.low },
          { cfvo: "Max", color: f.high },
        ],
      };
    case "bar":
      return { type: "DataBar", min: null, max: null, positive_color: f.high, negative_color: "#e06666", is_gradient: false, show_value: true };
    default:
      if (TEXT_OPS[f.kind]) return { type: "Text", operator: TEXT_OPS[f.kind], value: f.a, ...base };
      return { type: "CellIs", operator: VALUE_OPS[f.kind], formula: f.a, formula2: f.kind === "between" || f.kind === "notBetween" ? f.b : null, ...base };
  }
}

function fromRule(index: number, range: string, rule: any, format: any): Form {
  const f: Form = {
    index,
    range,
    kind: "notBlank",
    a: "",
    b: "",
    fill: typeof format?.fill?.color === "string" ? format.fill.color : "",
    color: typeof format?.font?.color === "string" ? format.font.color : "",
    bold: !!format?.font?.b,
    italic: !!format?.font?.i,
    low: "#ffffff",
    high: "#57bb8a",
  };
  const back = (map: Partial<Record<Kind, string>>, v: string) => (Object.entries(map).find(([, x]) => x === v)?.[0] ?? "notBlank") as Kind;
  switch (rule?.type) {
    case "Blanks":
      f.kind = "blank";
      break;
    case "NotBlanks":
      f.kind = "notBlank";
      break;
    case "DuplicateValues":
      f.kind = "duplicate";
      break;
    case "UniqueValues":
      f.kind = "unique";
      break;
    case "AboveAverage":
      f.kind = "above";
      break;
    case "BelowAverage":
      f.kind = "below";
      break;
    case "Top10":
      f.kind = "top";
      f.a = String(rule.rank);
      break;
    case "Bottom10":
      f.kind = "bottom";
      f.a = String(rule.rank);
      break;
    case "Formula":
      f.kind = "formula";
      f.a = "=" + rule.formula;
      break;
    case "Text":
      f.kind = back(TEXT_OPS, rule.operator);
      f.a = rule.value;
      break;
    case "CellIs":
      f.kind = back(VALUE_OPS, rule.operator);
      f.a = rule.formula;
      f.b = rule.formula2 ?? "";
      break;
    case "ColorScale":
      f.kind = "scale";
      f.low = typeof rule.thresholds?.[0]?.color === "string" ? rule.thresholds[0].color : f.low;
      f.high = typeof rule.thresholds?.at(-1)?.color === "string" ? rule.thresholds.at(-1).color : f.high;
      break;
    case "DataBar":
      f.kind = "bar";
      f.high = typeof rule.positive_color === "string" ? rule.positive_color : "#63a4f7";
      break;
  }
  return f;
}

function label(rule: any): string {
  const f = fromRule(0, "", rule, null);
  const name = KINDS.find(([k]) => k === f.kind)?.[1] ?? rule?.type ?? "";
  if (f.kind === "between" || f.kind === "notBetween") return t("{} {} và {}", name, f.a, f.b);
  return f.a ? `${name} ${f.a}` : name;
}

export function CondFormatPanel({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const rules = session.cf(grid.sheet);
  const [form, setForm] = useState<Form | null>(null);
  const ro = !session.canWrite;

  const blank = (): Form => ({
    index: null,
    range: rectName(grid.usedRanges()[grid.sel.ranges.length - 1]),
    kind: "gt",
    a: "",
    b: "",
    fill: PRESETS[0][0],
    color: PRESETS[0][1],
    bold: false,
    italic: false,
    low: "#ffffff",
    high: "#57bb8a",
  });

  const save = () => {
    if (!form || !parseRect(form.range)) return;
    const rule = toRule(form);
    const ok =
      form.index == null ? session.apply([{ t: "cfAdd", sheet: grid.sheet, range: form.range.toUpperCase(), rule }]) : session.apply([{ t: "cfUpdate", sheet: grid.sheet, index: form.index, range: form.range.toUpperCase(), rule }]);
    if (ok) setForm(null);
  };

  if (form) {
    const args = KINDS.find(([k]) => k === form.kind)?.[2] ?? 0;
    const styled = form.kind !== "scale" && form.kind !== "bar";
    const set = (patch: Partial<Form>) => setForm({ ...form, ...patch });
    return (
      <Panel title={form.index == null ? t("Quy tắc mới") : t("Sửa quy tắc")} onClose={onClose}>
        <label className="field">
          <span>{t("Áp dụng cho dải ô")}</span>
          <input value={form.range} onChange={(e) => set({ range: e.target.value })} className={parseRect(form.range) ? "" : "bad"} />
        </label>
        <button type="button" className="linklike" onClick={() => set({ range: rectName(grid.usedRanges()[grid.sel.ranges.length - 1]) })}>
          {t("Dùng vùng đang chọn")}
        </button>
        <label className="field">
          <span>{t("Định dạng ô nếu…")}</span>
          <select value={form.kind} onChange={(e) => set({ kind: e.target.value as Kind })}>
            {KINDS.map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
          </select>
        </label>
        {args >= 1 && (
          <div className="field-row">
            <input aria-label={t("Giá trị")} placeholder={form.kind === "formula" ? "=A1>100" : form.kind === "top" || form.kind === "bottom" ? "10" : t("Giá trị")} value={form.a} onChange={(e) => set({ a: e.target.value })} />
            {args === 2 && <input aria-label={t("Giá trị thứ hai")} placeholder={t("và")} value={form.b} onChange={(e) => set({ b: e.target.value })} />}
          </div>
        )}
        {styled ? (
          <>
            <div className="cf-presets">
              {PRESETS.map(([fill, color]) => (
                <button key={fill} type="button" style={{ background: fill, color }} className={form.fill === fill ? "on" : ""} onClick={() => set({ fill, color })}>
                  {t("Abc")}
                </button>
              ))}
            </div>
            <div className="field-row">
              <label className="check">
                {t("Nền")}{" "}<input type="color" value={form.fill || "#ffffff"} onChange={(e) => set({ fill: e.target.value })} />
              </label>
              <label className="check">
                {t("Chữ")}{" "}<input type="color" value={form.color || "#000000"} onChange={(e) => set({ color: e.target.value })} />
              </label>
              <label className="check">
                <input type="checkbox" checked={form.bold} onChange={(e) => set({ bold: e.target.checked })} />{" "}{t("Đậm")}
              </label>
              <label className="check">
                <input type="checkbox" checked={form.italic} onChange={(e) => set({ italic: e.target.checked })} />{" "}{t("Nghiêng")}
              </label>
            </div>
          </>
        ) : (
          <div className="field-row">
            {form.kind === "scale" && (
              <label className="check">
                {t("Thấp nhất")}{" "}<input type="color" value={form.low} onChange={(e) => set({ low: e.target.value })} />
              </label>
            )}
            <label className="check">
              {form.kind === "scale" ? t("Cao nhất") : t("Màu thanh")} <input type="color" value={form.high} onChange={(e) => set({ high: e.target.value })} />
            </label>
          </div>
        )}
        <div className="panel-foot">
          <Button variant="outline" className="btn" onClick={() => setForm(null)}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" onClick={save} disabled={!parseRect(form.range)}>
            {t("Xong")}
          </Button>
        </div>
      </Panel>
    );
  }

  return (
    <Panel title={t("Định dạng có điều kiện")} onClose={onClose}>
      {rules.length === 0 && <p className="muted">{t("Trang tính này chưa có quy tắc nào.")}</p>}
      {rules.map((r) => (
        <div key={r.index} className="cf-rule">
          <span
            className="cf-sample"
            style={{
              background: typeof r.format?.fill?.color === "string" ? r.format.fill.color : r.rule?.type === "ColorScale" ? `linear-gradient(90deg, ${r.rule.thresholds?.[0]?.color ?? "#fff"}, ${r.rule.thresholds?.at(-1)?.color ?? "#57bb8a"})` : "#f1f3f4",
              color: typeof r.format?.font?.color === "string" ? r.format.font.color : "#1f1f1f",
              fontWeight: r.format?.font?.b ? 600 : 400,
            }}
          >
            123
          </span>
          <span className="cf-text">
            <b>{label(r.rule)}</b>
            <small>{r.range}</small>
          </span>
          {!ro && (
            <>
              <Button variant="ghost" size="icon" className="icon-btn" title={t("Sửa")} aria-label={t("Sửa quy tắc")} onClick={() => setForm(fromRule(r.index, r.range, r.rule, r.format))}>
                <Pencil size={14} />
              </Button>
              <Button variant="ghost" size="icon" className="icon-btn" title={t("Xoá")} aria-label={t("Xoá quy tắc")} onClick={() => session.apply([{ t: "cfDelete", sheet: grid.sheet, index: r.index }])}>
                <Trash2 size={14} />
              </Button>
            </>
          )}
        </div>
      ))}
      {!ro && (
        <Button variant="outline" className="btn" onClick={() => setForm(blank())}>
          <Plus size={15} />{" "}{t("Thêm quy tắc")}
        </Button>
      )}
    </Panel>
  );
}
