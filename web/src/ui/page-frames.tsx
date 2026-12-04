// The header and footer on every sheet in print layout. Each sheet shows a
// copy; a double click edits the part right there, in its own editor bound to
// the document's `header` or `footer` fragment, and Escape goes back to the
// body. Printing uses @page margin boxes instead (as crates/text/src/html.rs).

import { t } from "../i18n";
import type { Editor as Tiptap } from "@tiptap/react";
import { EditorContent, useEditor } from "@tiptap/react";
import { useCallback, useEffect, useLayoutEffect, useState, type RefObject } from "react";
import { flushSync } from "react-dom";
import { extensions } from "../text/extensions";
import { addPageNumber, withPageNumber, type Part } from "../text/headers";
import { px, type PageSetup } from "../text/page";
import { measureSheets, type Sheet } from "../text/pages";
import type { TextSession } from "../text-sync";

/** What the menus can do with the parts. */
export interface FramesControl {
  /** Edits a part on the page the caret is on. */
  edit: (part: Part) => void;
  pageNumber: (part: Part) => void;
}

/** How far a part sits from the paper's edge: Word's and Google Docs' half inch,
 * or the whole margin when that is smaller. */
const distance = (margin: number) => Math.min(px(12.7), margin);

/** How tall each part needs its margin to be, in millimetres: 0 when empty. A
 * part taller than its margin pushes the text away, as in Word. */
export interface Reserve {
  top: number;
  bottom: number;
}

const sameSheets = (a: Sheet[], b: Sheet[]) => a.length === b.length && a.every((s, i) => Math.abs(s.top - b[i].top) < 0.5 && Math.abs(s.bottom - b[i].bottom) < 0.5);

/** The text of a part for a CSS margin box, the page number as `counter(page)`. */
function marginContent(e: Tiptap | null): { side: string; content: string } | null {
  if (!e) return null;
  const parts: string[] = [];
  let text = "";
  const flush = () => {
    if (text) parts.push(`"${text.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, "\\A ").replace(/</g, "\\3C ")}"`);
    text = "";
  };
  let side = "left";
  e.state.doc.forEach((block, _o, i) => {
    if (i === 0) side = ({ center: "center", right: "right" } as Record<string, string>)[block.attrs.textAlign as string] ?? "left";
    else text += "\n";
    block.descendants((n) => {
      if (n.isText) text += n.text;
      else if (n.type.name === "hardBreak") text += "\n";
      else if (n.type.name === "pageNumber") {
        flush();
        parts.push("counter(page)");
      }
      return true;
    });
  });
  flush();
  return parts.length ? { side, content: parts.join(" ") } : null;
}

export function PageFrames({
  editor,
  session,
  user,
  page,
  margins,
  zoom,
  paged,
  editable,
  sheet,
  control,
  onEditing,
  onReserve,
}: {
  editor: Tiptap;
  session: TextSession;
  user: { name: string; color: string };
  page: PageSetup;
  /** The page's top and bottom margins once the parts have their room. */
  margins: Reserve;
  zoom: number;
  paged: boolean;
  editable: boolean;
  sheet: RefObject<HTMLDivElement | null>;
  control: RefObject<FramesControl | null>;
  /** The part's editor while one is edited, for the toolbar. */
  onEditing: (e: Tiptap | null) => void;
  onReserve: (r: Reserve) => void;
}) {
  const [editing, setEditing] = useState<{ part: Part; page: number } | null>(null);
  const stop = useCallback(() => {
    setEditing(null);
    // Now, not a frame later: keys typed right away belong to the body.
    editor.view.focus();
  }, [editor]);
  const partEditor = (part: Part) => ({
    extensions: extensions(session, user, part),
    editable,
    editorProps: {
      attributes: { class: "hf-body", role: "textbox", "aria-multiline": "true", "aria-label": part === "header" ? t("Đầu trang") : t("Chân trang"), spellcheck: "true", lang: "vi" },
      handleKeyDown: (_v: unknown, e: KeyboardEvent) => {
        if (e.key !== "Escape") return false;
        e.preventDefault();
        stop();
        return true;
      },
    },
  });
  const header = useEditor(partEditor("header"), [session]);
  const footer = useEditor(partEditor("footer"), [session]);
  const parts = { header, footer };
  const active = editing ? parts[editing.part] : null;
  useEffect(() => onEditing(active), [active, onEditing]);

  // What each part shows, as HTML.
  const [html, setHtml] = useState({ header: "", footer: "" });
  useEffect(() => {
    if (!header || !footer) return;
    const read = () => setHtml((h) => (h.header === header.getHTML() && h.footer === footer.getHTML() ? h : { header: header.getHTML(), footer: footer.getHTML() }));
    read();
    header.on("transaction", read);
    footer.on("transaction", read);
    return () => {
      header.off("transaction", read);
      footer.off("transaction", read);
    };
  }, [header, footer]);

  // Where the sheets are, after every layout of the body.
  const [sheets, setSheets] = useState<Sheet[]>([]);
  useLayoutEffect(() => {
    const el = sheet.current;
    if (!el || !paged) return setSheets([]);
    let frame = 0;
    const run = () => {
      frame = 0;
      const next = measureSheets(el, zoom / 100);
      setSheets((s) => (sameSheets(s, next) ? s : next));
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(run);
    };
    run();
    editor.on("transaction", schedule);
    const resize = new ResizeObserver(schedule);
    resize.observe(el);
    return () => {
      cancelAnimationFrame(frame);
      editor.off("transaction", schedule);
      resize.disconnect();
    };
  }, [editor, sheet, paged, zoom, page]);

  // The height of what the parts show, read from the first sheet's copies.
  useLayoutEffect(() => {
    const el = sheet.current;
    if (!el) return;
    const need = (part: Part, margin: number) => {
      const copy = el.querySelector<HTMLElement>(`.page-${part}`);
      if (!copy || !copy.textContent?.trim()) return 0;
      const height = [...copy.children].reduce((sum, c) => sum + (c as HTMLElement).offsetHeight, 0);
      return (distance(px(margin)) + height) / px(1);
    };
    onReserve({ top: need("header", page.top), bottom: need("footer", page.bottom) });
  }, [sheet, sheets, html, page, onReserve]);

  // Back to the body when it is clicked, or when the sheets go away.
  useEffect(() => {
    const leave = () => setEditing(null);
    editor.on("focus", leave);
    return () => void editor.off("focus", leave);
  }, [editor]);
  useEffect(() => {
    if (!paged) setEditing(null);
  }, [paged]);

  const edit = useCallback(
    (part: Part, at: number, point?: { left: number; top: number }) => {
      const ed = parts[part];
      if (!editable || !ed) return;
      // Shown and focused now: keys typed right away belong to the part.
      flushSync(() => setEditing({ part, page: at }));
      ed.view.focus();
      // The caret goes where the double click was, or to the end.
      const pos = point && ed.view.posAtCoords(point)?.pos;
      ed.commands.focus(pos ?? "end");
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [editable, header, footer],
  );

  // The page the body's caret is on.
  const caretPage = useCallback(() => {
    const el = sheet.current;
    if (!el) return 0;
    const y = editor.view.coordsAtPos(editor.state.selection.from).top;
    const base = el.getBoundingClientRect().top;
    const z = zoom / 100;
    const i = sheets.findIndex((s) => (y - base) / z < s.bottom);
    return i < 0 ? Math.max(0, sheets.length - 1) : i;
  }, [editor, sheet, sheets, zoom]);

  useEffect(() => {
    control.current = {
      edit: (part) => edit(part, caretPage()),
      pageNumber: (part) => {
        const e = parts[part];
        if (!e) return;
        flushSync(() => setEditing({ part, page: caretPage() }));
        e.view.focus();
        addPageNumber(e);
      },
    };
    return () => void (control.current = null);
  });

  const textWidth = px(page.width - page.left - page.right);
  const geometry = (part: Part, s: Sheet): React.CSSProperties =>
    part === "header"
      ? { top: s.top, left: px(page.left), width: textWidth, height: px(margins.top), paddingTop: distance(px(page.top)) }
      : { top: s.bottom - px(margins.bottom), left: px(page.left), width: textWidth, height: px(margins.bottom), paddingBottom: distance(px(page.bottom)) };

  const print = [marginContent(header) && { edge: "top", ...marginContent(header)! }, marginContent(footer) && { edge: "bottom", ...marginContent(footer)! }]
    .filter((b): b is { edge: string; side: string; content: string } => !!b)
    .map((b) => `@${b.edge}-${b.side}{content:${b.content}}`)
    .join("");

  return (
    <div className="page-frames" aria-hidden={!editing}>
      {paged &&
        sheets.flatMap((s, i) =>
          (["header", "footer"] as const).map((part) => (
            <div
              key={`${part}:${i}`}
              className={`page-${part}${editing?.part === part && editing.page === i ? " covered" : ""}`}
              style={geometry(part, s)}
              onMouseDown={(e) => e.preventDefault()}
              onDoubleClick={(e) => {
                e.preventDefault();
                edit(part, i, { left: e.clientX, top: e.clientY });
              }}
              dangerouslySetInnerHTML={{ __html: withPageNumber(html[part], i + 1) }}
            />
          )),
        )}
      {(["header", "footer"] as const).map((part) => {
        const at = editing?.part === part ? sheets[editing.page] : undefined;
        return (
          <div
            key={part}
            className={`hf-live hf-${part}`}
            hidden={!at}
            style={at ? { ...geometry(part, at), counterReset: `pp-page ${editing!.page + 1}` } : undefined}
          >
            <span className="hf-label">{part === "header" ? t("Đầu trang") : t("Chân trang")}</span>
            <EditorContent editor={parts[part]} />
          </div>
        );
      })}
      {print && <style>{`@page{font:9pt Arial,Helvetica,Arimo,sans-serif;white-space:pre-wrap;${print}}`}</style>}
    </div>
  );
}
