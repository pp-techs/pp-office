import { t } from "../i18n";
import { useEffect, useRef, useState } from "react";
import { selectionLabel } from "../commands";
import { FunctionHelp } from "../grid/function-help";
import { colName, parseRect } from "../types";
import type { EditorCtx } from "./editor";

/** Splits `'My sheet'!A1:B2` into the sheet's name and the range. */
export function splitRef(ref: string): { sheet: string | null; range: string } {
  const bang = ref.lastIndexOf("!");
  if (bang < 0) return { sheet: null, range: ref };
  let sheet = ref.slice(0, bang);
  if (sheet.startsWith("'")) sheet = sheet.slice(1, -1).replace(/''/g, "'");
  return { sheet, range: ref.slice(bang + 1) };
}

/** Goes to a reference or a named range. Returns false if the text is neither. */
export function goTo(ctx: EditorCtx, text: string): boolean {
  const { session, grid } = ctx;
  let target = text.trim();
  if (target.startsWith("=")) target = target.slice(1);
  const named = session.names().find((n) => n.name.toLowerCase() === target.toLowerCase());
  if (named) target = named.formula.replace(/^=/, "");
  const { sheet, range } = splitRef(target);
  const rect = parseRect(range.replace(/\$/g, ""));
  if (!rect) return false;
  if (sheet != null) {
    const found = session.sheets().find((s) => s.name.toLowerCase() === sheet.toLowerCase());
    if (!found) return false;
    grid.setSheet(found.id);
  }
  grid.select(rect);
  return true;
}

export function FormulaBar({ ctx }: { ctx: EditorCtx }) {
  const { session, grid } = ctx;
  const bar = useRef<HTMLTextAreaElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const help = useRef<FunctionHelp | null>(null);
  useEffect(() => {
    const list = new FunctionHelp(box.current!, (name, typed) => {
      const el = bar.current!;
      const caret = el.selectionStart;
      el.setRangeText(name + (el.value[caret] === "(" ? "" : "("), caret - typed, caret, "end");
      grid.setEditText(el.value, el.selectionStart);
    });
    help.current = list;
    return () => list.remove();
  }, [grid]);
  const [name, setName] = useState<string | null>(null);
  const ed = grid.editing;
  const cell = session.cell(grid.sheet, grid.sel.ar, grid.sel.ac);
  const value = ed ? ed.text : (cell.input ?? "");
  const caret = ed?.source === "bar" ? ed.caret : -1;

  // One line, so the grid below keeps its size whatever the cell holds. While
  // typed in, it grows over the grid.
  const [focused, setFocused] = useState(false);
  useEffect(() => {
    const el = bar.current;
    if (!el) return;
    if (el.value !== value) el.value = value;
    if (caret >= 0 && document.activeElement === el && el.selectionStart !== caret) el.setSelectionRange(caret, caret);
    el.style.height = "";
    if (focused) el.style.height = `${Math.min(120, Math.max(26, el.scrollHeight))}px`;
    else el.scrollTop = 0;
  }, [value, caret, focused]);

  const label = selectionLabel(grid);
  return (
    <div ref={box} className="formulabar">
      <input
        className="namebox"
        aria-label={t("Ô hoặc dải ô")}
        value={name ?? label}
        spellCheck={false}
        onFocus={(e) => {
          setName(label);
          e.target.select();
        }}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => setName(null)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            const text = (name ?? "").trim();
            if (text === "") return;
            if (!goTo(ctx, text)) {
              // A new word names the selection.
              if (/^[A-Za-z_][A-Za-z0-9_.]*$/.test(text) && session.canWrite) {
                const sheetName = session.sheet(grid.sheet)?.name ?? "";
                const q = /^[A-Za-z_][A-Za-z0-9_]*$/.test(sheetName) ? sheetName : `'${sheetName.replace(/'/g, "''")}'`;
                const p = grid.primary();
                const abs = (r: number, c: number) => `$${colName(c)}$${r}`;
                const formula = `${q}!${abs(p.r1, p.c1)}${p.r1 === p.r2 && p.c1 === p.c2 ? "" : ":" + abs(p.r2, p.c2)}`;
                if (session.apply([{ t: "nameSet", name: text, formula }])) ctx.ui.notice(t("Đã đặt tên “{}” cho {}.", text, label));
              } else ctx.ui.notice(t("Không tìm thấy ô hoặc dải ô này."));
            }
            setName(null);
            grid.focus();
          } else if (e.key === "Escape") {
            setName(null);
            grid.focus();
          }
        }}
      />
      <span className="fx" aria-hidden>
        fx
      </span>
      <textarea
        ref={bar}
        className="formula-input"
        aria-label={t("Thanh công thức")}
        rows={1}
        spellCheck={false}
        readOnly={!session.canWrite}
        onBlur={() => {
          setFocused(false);
          help.current?.hide();
        }}
        onClick={() => help.current?.hide()}
        onFocus={(e) => {
          setFocused(true);
          if (!session.canWrite) return;
          grid.setEditText(e.target.value, e.target.selectionStart ?? e.target.value.length);
        }}
        onInput={(e) => {
          const el = e.currentTarget;
          const caret = el.selectionStart ?? el.value.length;
          grid.setEditText(el.value, caret);
          if (!el.readOnly) help.current?.update(el.value, caret, el);
        }}
        onSelect={(e) => grid.setEditCaret(e.currentTarget.selectionStart ?? 0)}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (help.current?.key(e.nativeEvent)) return;
          if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) help.current?.hide();
          if (e.key === "Enter" && !e.altKey) {
            e.preventDefault();
            if (grid.commitEdit()) {
              grid.move(e.shiftKey ? -1 : 1, 0);
              grid.focus();
            }
          } else if (e.key === "Enter" && e.altKey) {
            e.preventDefault();
            const el = e.currentTarget;
            el.setRangeText("\n", el.selectionStart, el.selectionEnd, "end");
            grid.setEditText(el.value, el.selectionStart);
          } else if (e.key === "Escape") {
            e.preventDefault();
            grid.cancelEdit();
            grid.focus();
          } else if (e.key === "Tab") {
            e.preventDefault();
            if (grid.commitEdit()) {
              grid.move(0, e.shiftKey ? -1 : 1);
              grid.focus();
            }
          }
        }}
      />
    </div>
  );
}
