// What the page keeps on a sheet beyond cells: filters, validations, comments,
// charts, images. The core stores them as keyed JSON and moves their `rect`
// and `anchor` when rows and columns are inserted or removed.

import { t } from "./i18n";
import type { Rect } from "./types";

export interface FilterValue {
  rect: Rect;
  /** Hidden display values by column offset from `rect.c1`. */
  cols: Record<string, string[]>;
}

export type ValidationType = "list" | "range" | "checkbox" | "number" | "textLength" | "date";

export interface ValidationValue {
  rect: Rect;
  type: ValidationType;
  /** `list`: the allowed values. */
  values?: string[];
  /** `range`: a reference such as `Sheet2!A1:A20` whose cells are the allowed values. */
  source?: string;
  /** `number`, `textLength`, `date`. */
  op?: "between" | "notBetween" | "gt" | "gte" | "lt" | "lte" | "eq" | "neq";
  a?: string;
  b?: string;
  /** `number`: only whole numbers. */
  integer?: boolean;
  /** Refuse what does not fit instead of only marking it. */
  strict: boolean;
}

/** Formatting of parts of one cell's text (from `.xlsx`). A run holds only
 * what differs from the cell's style. Applies while the cell shows `text`. */
export interface RichValue {
  rect: Rect;
  text: string;
  runs: { t: string; b?: boolean; i?: boolean; u?: boolean; st?: boolean; fc?: string; sz?: number; fn?: string }[];
}

export interface CommentItem {
  author: string;
  text: string;
  ts: number;
}

export interface CommentValue {
  anchor: { r: number; c: number };
  items: CommentItem[];
  resolved?: boolean;
}

export type ChartType = "column" | "bar" | "line" | "area" | "pie" | "doughnut" | "scatter";

export interface ChartValue {
  anchor: { r: number; c: number };
  dx: number;
  dy: number;
  w: number;
  h: number;
  type: ChartType;
  /** The data. */
  rect: Rect;
  title: string;
  headerRow: boolean;
  labelCol: boolean;
  stacked?: boolean;
  /** Series run along rows, as Excel can have them: the range is read across,
   * so `headerRow` is then the first column (names) and `labelCol` the first row (labels). */
  byRow?: boolean;
}

export interface ImageValue {
  anchor: { r: number; c: number };
  dx: number;
  dy: number;
  w: number;
  h: number;
  src: string;
}

function num(s: string | undefined): number | null {
  if (s == null || s.trim() === "") return null;
  const n = Number(s.replace(/,/g, ""));
  return Number.isFinite(n) ? n : null;
}

function compare(op: ValidationValue["op"], v: number, a: number | null, b: number | null): boolean {
  if (a == null) return true;
  switch (op) {
    case "between":
      return b == null ? v >= a : v >= a && v <= b;
    case "notBetween":
      return b == null ? v < a : v < a || v > b;
    case "gt":
      return v > a;
    case "gte":
      return v >= a;
    case "lt":
      return v < a;
    case "lte":
      return v <= a;
    case "eq":
      return v === a;
    case "neq":
      return v !== a;
    default:
      return true;
  }
}

/** Whether what a person typed fits the rule. Empty input always does. */
export function fits(rule: ValidationValue, input: string, allowed: string[] | null): boolean {
  const text = input.trim();
  if (text === "") return true;
  if (text.startsWith("=")) return true;
  switch (rule.type) {
    case "list":
    case "range":
      return allowed == null || allowed.some((v) => v.trim().toLowerCase() === text.toLowerCase());
    case "checkbox":
      return /^(true|false)$/i.test(text);
    case "number": {
      const v = num(text);
      return v != null && (!rule.integer || Number.isInteger(v)) && compare(rule.op, v, num(rule.a), num(rule.b));
    }
    case "textLength":
      return compare(rule.op, text.length, num(rule.a), num(rule.b));
    case "date": {
      const t = Date.parse(text);
      if (Number.isNaN(t)) return false;
      const a = rule.a ? Date.parse(rule.a) : NaN;
      const b = rule.b ? Date.parse(rule.b) : NaN;
      return compare(rule.op, t, Number.isNaN(a) ? null : a, Number.isNaN(b) ? null : b);
    }
  }
}

export function describe(rule: ValidationValue): string {
  const ops: Record<string, string> = {
    between: t("trong khoảng"),
    notBetween: t("ngoài khoảng"),
    gt: t("lớn hơn"),
    gte: t("lớn hơn hoặc bằng"),
    lt: t("nhỏ hơn"),
    lte: t("nhỏ hơn hoặc bằng"),
    eq: t("bằng"),
    neq: t("khác"),
  };
  const cond = `${ops[rule.op ?? "between"]} ${rule.a ?? ""}${rule.b && (rule.op === "between" || rule.op === "notBetween") ? t(" và {}", rule.b) : ""}`;
  switch (rule.type) {
    case "list":
      return t("Một trong: {}", (rule.values ?? []).join(", "));
    case "range":
      return t("Một giá trị trong {}", rule.source ?? "");
    case "checkbox":
      return t("Hộp kiểm");
    case "number":
      return `${rule.integer ? t("Số nguyên") : t("Số")} ${cond}`;
    case "textLength":
      return t("Độ dài văn bản {}", cond);
    case "date":
      return t("Ngày {}", cond);
  }
}
