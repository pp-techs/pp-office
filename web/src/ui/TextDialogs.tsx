// Dialogs for the page and for paragraph spacing.

import type { Editor } from "@tiptap/react";
import { useState } from "react";
import { DEFAULT_LINE_HEIGHT } from "../text/format";
import { DEFAULT_PAGE, PAPERS, type PageSetup } from "../text/page";
import { Dialog } from "./kit";
import { paragraphAttrs } from "./TextMenus";

const cm = (mm: number) => String(Math.round(mm * 100) / 1000).replace(".", ",");
const mm = (text: string) => {
  const n = parseFloat(text.replace(",", "."));
  return Number.isFinite(n) && n >= 0 ? Math.round(n * 100) / 10 : null;
};

export function PageSetupDialog({ setup, onSave, onClose }: { setup: PageSetup; onSave: (s: PageSetup) => void; onClose: () => void }) {
  const landscape0 = setup.width > setup.height;
  const short = Math.min(setup.width, setup.height);
  const long = Math.max(setup.width, setup.height);
  const known = PAPERS.findIndex((p) => Math.abs(p.width - short) < 0.6 && Math.abs(p.height - long) < 0.6);
  const [paper, setPaper] = useState(known >= 0 ? known : 0);
  const [landscape, setLandscape] = useState(landscape0);
  const [margins, setMargins] = useState({ top: cm(setup.top), bottom: cm(setup.bottom), left: cm(setup.left), right: cm(setup.right) });
  const values = { top: mm(margins.top), bottom: mm(margins.bottom), left: mm(margins.left), right: mm(margins.right) };
  const p = PAPERS[paper];
  const [w, h] = landscape ? [p.height, p.width] : [p.width, p.height];
  const fits = Object.values(values).every((v) => v != null) && values.left! + values.right! < w - 20 && values.top! + values.bottom! < h - 20;
  const save = () => {
    if (!fits) return;
    onClose();
    onSave({ width: w, height: h, top: values.top!, right: values.right!, bottom: values.bottom!, left: values.left! });
  };
  const margin = (key: keyof typeof margins, label: string) => (
    <label className="field">
      <span>{label}</span>
      <input value={margins[key]} inputMode="decimal" aria-invalid={values[key] == null} onChange={(e) => setMargins({ ...margins, [key]: e.target.value })} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), save())} />
    </label>
  );
  return (
    <Dialog
      title="Thiết lập trang"
      onClose={onClose}
      width={420}
      footer={
        <>
          <button
            type="button"
            className="btn left"
            onClick={() => {
              setPaper(0);
              setLandscape(false);
              const d = DEFAULT_PAGE;
              setMargins({ top: cm(d.top), bottom: cm(d.bottom), left: cm(d.left), right: cm(d.right) });
            }}
          >
            Mặc định
          </button>
          <button type="button" className="btn" onClick={onClose}>
            Huỷ
          </button>
          <button type="button" className="btn primary" disabled={!fits} onClick={save}>
            OK
          </button>
        </>
      }
    >
      <div className="page-setup">
        <fieldset className="field">
          <legend>Hướng</legend>
          <label className="radio">
            <input type="radio" name="orient" checked={!landscape} onChange={() => setLandscape(false)} /> Dọc
          </label>
          <label className="radio">
            <input type="radio" name="orient" checked={landscape} onChange={() => setLandscape(true)} /> Ngang
          </label>
        </fieldset>
        <label className="field">
          <span>Khổ giấy</span>
          <select value={paper} onChange={(e) => setPaper(Number(e.target.value))}>
            {PAPERS.map((x, i) => (
              <option key={x.label} value={i}>
                {x.label}
              </option>
            ))}
          </select>
        </label>
        <div className="page-margins">
          <span className="muted">Lề (cm)</span>
          {margin("top", "Trên")}
          {margin("bottom", "Dưới")}
          {margin("left", "Trái")}
          {margin("right", "Phải")}
        </div>
        {!fits && <p className="error-text">Lề quá lớn so với khổ giấy.</p>}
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
      title="Khoảng cách tuỳ chỉnh"
      onClose={onClose}
      width={360}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Huỷ
          </button>
          <button type="button" className="btn primary" disabled={!ok} onClick={save}>
            Áp dụng
          </button>
        </>
      }
    >
      {field("Giãn dòng (lần)", line, setLine, true)}
      {field("Trước đoạn (pt)", before, setBefore)}
      {field("Sau đoạn (pt)", after, setAfter)}
    </Dialog>
  );
}
