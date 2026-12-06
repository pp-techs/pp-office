// Dialogs for the page, paragraph spacing and tables.

import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { selectedRect } from "@tiptap/pm/tables";
import type { Editor } from "@tiptap/react";
import { useState } from "react";
import { columnWidths, DEFAULT_BORDER, DEFAULT_LINE_HEIGHT } from "../text/format";
import { DEFAULT_PAGE, MIN_TEXT, PAPER_MAX, PAPER_MIN, PAPERS, type PageSetup } from "../text/page";
import { Dialog } from "./kit";
import { cellBackground, paragraphAttrs } from "./text-menus";

const cm = (mm: number) => String(Math.round(mm * 100) / 1000).replace(".", ",");
const mm = (text: string) => {
  const n = parseFloat(text.replace(",", "."));
  return Number.isFinite(n) && n >= 0 ? Math.round(n * 100) / 10 : null;
};

export function PageSetupDialog({ setup, onSave, onClose }: { setup: PageSetup; onSave: (s: PageSetup) => void; onClose: () => void }) {
  const short = Math.min(setup.width, setup.height);
  const long = Math.max(setup.width, setup.height);
  const known = PAPERS.findIndex((p) => Math.abs(p.width - short) < 0.6 && Math.abs(p.height - long) < 0.6);
  // -1: a size typed in.
  const [paper, setPaper] = useState(known);
  const [landscape, setLandscape] = useState(setup.width > setup.height);
  const [size, setSize] = useState({ width: cm(setup.width), height: cm(setup.height) });
  const [margins, setMargins] = useState({ top: cm(setup.top), bottom: cm(setup.bottom), left: cm(setup.left), right: cm(setup.right) });
  const [color, setColor] = useState<string | null>(setup.color);
  const values = { top: mm(margins.top), bottom: mm(margins.bottom), left: mm(margins.left), right: mm(margins.right) };
  let w: number | null;
  let h: number | null;
  if (paper >= 0) {
    const p = PAPERS[paper];
    [w, h] = landscape ? [p.height, p.width] : [p.width, p.height];
  } else {
    w = mm(size.width);
    h = mm(size.height);
  }
  const sizeOk = w != null && h != null && w >= PAPER_MIN && h >= PAPER_MIN && w <= PAPER_MAX && h <= PAPER_MAX;
  const fits = sizeOk && Object.values(values).every((v) => v != null) && values.left! + values.right! <= w! - MIN_TEXT && values.top! + values.bottom! <= h! - MIN_TEXT;
  const save = () => {
    if (!fits) return;
    onClose();
    onSave({ width: w!, height: h!, top: values.top!, right: values.right!, bottom: values.bottom!, left: values.left!, color, firstPage: setup.firstPage, evenPages: setup.evenPages });
  };
  const enter = (e: React.KeyboardEvent) => e.key === "Enter" && (e.preventDefault(), save());
  const margin = (key: keyof typeof margins, label: string) => (
    <label className="field">
      <span>{label}</span>
      <span className="unit-input">
        <input value={margins[key]} inputMode="decimal" aria-invalid={values[key] == null} onChange={(e) => setMargins({ ...margins, [key]: e.target.value })} onKeyDown={enter} />
        <span>cm</span>
      </span>
    </label>
  );
  const choosePaper = (i: number) => {
    if (i < 0 && w != null && h != null) setSize({ width: cm(w), height: cm(h) });
    setPaper(i);
  };
  const turn = (to: boolean) => {
    // A typed size turns by swapping its sides.
    if (paper < 0 && to !== landscape) setSize({ width: size.height, height: size.width });
    setLandscape(to);
  };
  return (
    <Dialog
      title={t("Thiết lập trang")}
      onClose={onClose}
      width={440}
      footer={
        <>
          <Button variant="outline"
           
            className="btn left"
            onClick={() => {
              setPaper(0);
              setLandscape(false);
              const d = DEFAULT_PAGE;
              setMargins({ top: cm(d.top), bottom: cm(d.bottom), left: cm(d.left), right: cm(d.right) });
              setColor(null);
            }}
          >
            {t("Mặc định")}
          </Button>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" disabled={!fits} onClick={save}>
            {t("OK")}
          </Button>
        </>
      }
    >
      <div className="page-setup">
        <fieldset className="field">
          <legend>{t("Hướng")}</legend>
          <label className="radio">
            <input type="radio" name="orient" checked={!landscape} onChange={() => turn(false)} />
            <span>{t("Dọc")}</span>
          </label>
          <label className="radio">
            <input type="radio" name="orient" checked={landscape} onChange={() => turn(true)} />
            <span>{t("Ngang")}</span>
          </label>
        </fieldset>
        <label className="field">
          <span>{t("Khổ giấy")}</span>
          <select value={paper} onChange={(e) => choosePaper(Number(e.target.value))}>
            {PAPERS.map((x, i) => (
              <option key={x.label} value={i}>
                {x.label}
              </option>
            ))}
            <option value={-1}>{t("Tuỳ chỉnh")}</option>
          </select>
        </label>
        {paper < 0 && (
          <div className="page-margins">
            <span className="muted">{t("Kích thước (cm)")}</span>
            <label className="field">
              <span>{t("Rộng")}</span>
              <span className="unit-input">
                <input value={size.width} inputMode="decimal" aria-invalid={w == null} onChange={(e) => setSize({ ...size, width: e.target.value })} onKeyDown={enter} />
                <span>cm</span>
              </span>
            </label>
            <label className="field">
              <span>{t("Cao")}</span>
              <span className="unit-input">
                <input value={size.height} inputMode="decimal" aria-invalid={h == null} onChange={(e) => setSize({ ...size, height: e.target.value })} onKeyDown={enter} />
                <span>cm</span>
              </span>
            </label>
          </div>
        )}
        <div className="page-margins">
          <span className="muted">{t("Lề (cm)")}</span>
          {margin("top", t("Trên"))}
          {margin("bottom", t("Dưới"))}
          {margin("left", t("Trái"))}
          {margin("right", t("Phải"))}
        </div>
        <div className="field">
          <span>{t("Màu trang")}</span>
          <div className="table-fill">
            <input type="color" aria-label={t("Màu trang")} value={color ?? "#ffffff"} onChange={(e) => setColor(e.target.value.toLowerCase() === "#ffffff" ? null : e.target.value)} />
            {color && (
              <Button variant="outline" className="btn" onClick={() => setColor(null)}>
                {t("Trắng")}
              </Button>
            )}
          </div>
        </div>
        {!sizeOk && <p className="error-text">{t("Khổ giấy phải từ")}{" "}{PAPER_MIN / 10}{" "}{t("đến")}{" "}{PAPER_MAX / 10}{" "}{t("cm mỗi chiều.")}</p>}
        {sizeOk && !fits && <p className="error-text">{t("Lề quá lớn so với khổ giấy.")}</p>}
      </div>
    </Dialog>
  );
}

/** Line spacing and space around the paragraph, typed in. */
export function SpacingDialog({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const p = paragraphAttrs(editor);
  const [line, setLine] = useState(String(p.lineHeight ?? DEFAULT_LINE_HEIGHT).replace(".", ","));
  const [before, setBefore] = useState(String(p.spaceBefore ?? 0).replace(".", ","));
  const [after, setAfter] = useState(String(p.spaceAfter ?? 0).replace(".", ","));
  const parse = (t: string) => {
    const n = parseFloat(t.replace(",", "."));
    return Number.isFinite(n) && n >= 0 ? n : null;
  };
  const l = parse(line);
  const b = parse(before);
  const a = parse(after);
  const ok = l != null && l > 0 && l <= 10 && b != null && b <= 400 && a != null && a <= 400;
  const save = () => {
    if (!ok) return;
    onClose();
    editor
      .chain()
      .focus()
      .setLineHeight(Math.abs(l - DEFAULT_LINE_HEIGHT) < 0.001 ? null : l)
      .setSpacing("spaceBefore", b)
      .setSpacing("spaceAfter", a)
      .run();
  };
  const field = (label: string, value: string, set: (v: string) => void, auto = false) => (
    <label className="field">
      <span>{label}</span>
      <input autoFocus={auto} value={value} inputMode="decimal" onChange={(e) => set(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), save())} />
    </label>
  );
  return (
    <Dialog
      title={t("Khoảng cách tuỳ chỉnh")}
      onClose={onClose}
      width={360}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" disabled={!ok} onClick={save}>
            {t("Áp dụng")}
          </Button>
        </>
      }
    >
      {field(t("Giãn dòng (lần)"), line, setLine, true)}
      {field(t("Trước đoạn (pt)"), before, setBefore)}
      {field(t("Sau đoạn (pt)"), after, setAfter)}
    </Dialog>
  );
}

const BORDER_WIDTHS = [0, 0.5, 1, 1.5, 2, 3, 4.5, 6];
const PX_PER_CM = 96 / 2.54;

/** Google Docs' table properties: lines, the cells' fill and alignment, column width. */
export function TableDialog({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const table = editor.getAttributes("table");
  const cell = editor.isActive("tableHeader") ? editor.getAttributes("tableHeader") : editor.getAttributes("tableCell");
  const [width, setWidth] = useState<number>(table.borderless ? 0 : ((table.borderWidth as number | null) ?? DEFAULT_BORDER.width));
  const [color, setColor] = useState<string>((table.borderColor as string | null) ?? DEFAULT_BORDER.color);
  const [fill, setFill] = useState<string | null>(cellBackground(editor));
  const [valign, setValign] = useState<string>((cell.verticalAlign as string | null) ?? "top");
  const column = (() => {
    try {
      const rect = selectedRect(editor.state);
      return columnWidths(editor.view, rect.tableStart - 1)[rect.left] ?? null;
    } catch {
      return null;
    }
  })();
  const cmText = (px: number) => String(Math.round((px / PX_PER_CM) * 100) / 100).replace(".", ",");
  const [colText, setColText] = useState(column ? cmText(column) : "");
  const colCm = parseFloat(colText.replace(",", "."));
  const colOk = !colText || (Number.isFinite(colCm) && colCm >= 0.7 && colCm <= 100);
  const save = () => {
    if (!colOk) return;
    onClose();
    let chain = editor
      .chain()
      .focus()
      .setTableBorders(width, color)
      .setCellAttribute("background", fill)
      .setCellAttribute("verticalAlign", valign === "top" ? null : valign);
    if (column && colText && cmText(column) !== colText) chain = chain.setColumnWidth(colCm * PX_PER_CM);
    chain.run();
  };
  return (
    <Dialog
      title={t("Thuộc tính bảng")}
      onClose={onClose}
      width={400}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" disabled={!colOk} onClick={save}>
            {t("OK")}
          </Button>
        </>
      }
    >
      <div className="table-props">
        <h3>{t("Đường viền")}</h3>
        <label className="field">
          <span>{t("Độ dày")}</span>
          <select value={width} onChange={(e) => setWidth(Number(e.target.value))}>
            {BORDER_WIDTHS.map((w) => (
              <option key={w} value={w}>
                {w === 0 ? t("Không có viền") : `${String(w).replace(".", ",")} pt`}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("Màu viền")}</span>
          <input type="color" value={color} disabled={width === 0} onChange={(e) => setColor(e.target.value)} />
        </label>
        <h3>{t("Ô")}</h3>
        <div className="field">
          <span>{t("Màu nền ô")}</span>
          <div className="table-fill">
            <input type="color" aria-label={t("Màu nền ô")} value={fill ?? "#ffffff"} onChange={(e) => setFill(e.target.value)} />
            <label className="radio">
              <input type="checkbox" checked={!fill} onChange={(e) => setFill(e.target.checked ? null : "#f3f3f3")} />{" "}{t("Không có màu")}
            </label>
          </div>
        </div>
        <label className="field">
          <span>{t("Căn dọc")}</span>
          <select value={valign} onChange={(e) => setValign(e.target.value)}>
            <option value="top">{t("Trên")}</option>
            <option value="middle">{t("Giữa")}</option>
            <option value="bottom">{t("Dưới")}</option>
          </select>
        </label>
        {column != null && (
          <label className="field">
            <span>{t("Độ rộng cột (cm)")}</span>
            <input value={colText} inputMode="decimal" aria-invalid={!colOk} onChange={(e) => setColText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), save())} />
          </label>
        )}
      </div>
    </Dialog>
  );
}

const PT_PER_CM = 72 / 2.54;
const cmText = (pt: number) => String(Math.round((pt / PT_PER_CM) * 100) / 100).replace(".", ",");
const cmValue = (t: string) => {
  const n = parseFloat(t.trim().replace(",", "."));
  return t.trim() === "" ? 0 : Number.isFinite(n) && n >= 0 && n <= 50 ? n : null;
};

/** Google Docs' indent options. Its left indent is where the first line of a
 * hanging paragraph starts; the document keeps Word's (where the rest start). */
export function IndentDialog({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const p = paragraphAttrs(editor);
  const first = p.firstLine ?? 0;
  const [left, setLeft] = useState(cmText((p.indent ?? 0) + Math.min(first, 0)));
  const [right, setRight] = useState(cmText(p.indentRight ?? 0));
  const [special, setSpecial] = useState<"none" | "first" | "hanging">(first > 0 ? "first" : first < 0 ? "hanging" : "none");
  const [by, setBy] = useState(cmText(Math.abs(first) || 36));
  const l = cmValue(left);
  const r = cmValue(right);
  const b = cmValue(by);
  const ok = l != null && r != null && (special === "none" || b != null);
  const save = () => {
    if (!ok) return;
    onClose();
    const amount = special === "none" ? 0 : b! * PT_PER_CM;
    const indent = l * PT_PER_CM + (special === "hanging" ? amount : 0);
    editor
      .chain()
      .focus()
      .setIndents({ indent, firstLine: special === "hanging" ? -amount : amount, indentRight: r * PT_PER_CM })
      .run();
  };
  const enter = (e: React.KeyboardEvent) => e.key === "Enter" && (e.preventDefault(), save());
  return (
    <Dialog
      title={t("Tuỳ chọn thụt lề")}
      onClose={onClose}
      width={380}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" disabled={!ok} onClick={save}>
            {t("Áp dụng")}
          </Button>
        </>
      }
    >
      <label className="field">
        <span>{t("Thụt lề trái (cm)")}</span>
        <input autoFocus value={left} inputMode="decimal" aria-invalid={l == null} onChange={(e) => setLeft(e.target.value)} onKeyDown={enter} />
      </label>
      <label className="field">
        <span>{t("Thụt lề phải (cm)")}</span>
        <input value={right} inputMode="decimal" aria-invalid={r == null} onChange={(e) => setRight(e.target.value)} onKeyDown={enter} />
      </label>
      <label className="field">
        <span>{t("Thụt lề đặc biệt")}</span>
        <select value={special} onChange={(e) => setSpecial(e.target.value as typeof special)}>
          <option value="none">{t("Không")}</option>
          <option value="first">{t("Dòng đầu tiên")}</option>
          <option value="hanging">{t("Treo")}</option>
        </select>
      </label>
      {special !== "none" && (
        <label className="field">
          <span>{t("Khoảng thụt (cm)")}</span>
          <input value={by} inputMode="decimal" aria-invalid={b == null} onChange={(e) => setBy(e.target.value)} onKeyDown={enter} />
        </label>
      )}
    </Dialog>
  );
}
