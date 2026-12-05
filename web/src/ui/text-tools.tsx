// Tools beside the page: find and replace, outline, word count, special
// characters, the link bubble, the list of shortcuts.

import { Button } from "@/components/ui/button";
import { locale, t } from "../i18n";
import { useEditorState, type Editor } from "@tiptap/react";
import { ChevronDown, ChevronUp, ExternalLink, Pencil, Unlink, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { findState } from "../text/find";
import { Dialog, keepFocus } from "./kit";
import { hint, keyLabel } from "../text/commands";

export function FindBar({ editor, replace: withReplace, focusKey, onClose }: { editor: Editor; replace: boolean; focusKey: number; onClose: () => void }) {
  const [query, setQuery] = useState(() => {
    const { from, to, empty } = editor.state.selection;
    return empty ? findState(editor.state).query : editor.state.doc.textBetween(from, to, " ").slice(0, 200);
  });
  const [replacement, setReplacement] = useState("");
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [regex, setRegex] = useState(false);
  const [showReplace, setShowReplace] = useState(withReplace);
  const input = useRef<HTMLInputElement>(null);
  const s = useEditorState({ editor, selector: ({ editor: e }) => ({ count: findState(e.state).matches.length, index: findState(e.state).index }) });

  useEffect(() => setShowReplace((v) => v || withReplace), [withReplace]);
  // Pressing Ctrl+F again comes back to the box.
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, [focusKey]);
  useEffect(() => {
    editor.commands.setFind(query, caseSensitive, regex);
  }, [editor, query, caseSensitive, regex]);
  useEffect(() => () => void editor.commands.clearFind(), [editor]);

  const close = () => {
    onClose();
    editor.view.focus();
  };
  const step = (dir: 1 | -1) => editor.commands.findStep(dir);
  return (
    <div className="find-bar" role="search" aria-label={t("Tìm trong tài liệu")}>
      <div className="find-row">
        <input
          ref={input}
          value={query}
          placeholder={t("Tìm trong tài liệu")}
          aria-label={t("Tìm")}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              step(e.shiftKey ? -1 : 1);
            } else if (e.key === "Escape") {
              e.preventDefault();
              close();
            }
          }}
        />
        <span className="find-count" aria-live="polite">
          {query ? (s.count ? `${s.index + 1} / ${s.count}` : t("0 kết quả")) : ""}
        </span>
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Kết quả trước (Shift+Enter)")} aria-label={t("Kết quả trước")} disabled={!s.count} onMouseDown={keepFocus} onClick={() => step(-1)}>
          <ChevronUp size={16} />
        </Button>
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Kết quả tiếp (Enter)")} aria-label={t("Kết quả tiếp")} disabled={!s.count} onMouseDown={keepFocus} onClick={() => step(1)}>
          <ChevronDown size={16} />
        </Button>
        <Button variant="ghost" size="icon" className="icon-btn" title={t("Đóng (Esc)")} aria-label={t("Đóng tìm kiếm")} onClick={close}>
          <X size={16} />
        </Button>
      </div>
      <div className="find-row find-options">
        <label>
          <input type="checkbox" checked={caseSensitive} onChange={(e) => setCaseSensitive(e.target.checked)} />{" "}{t("Khớp chữ hoa/thường")}
        </label>
        <label>
          <input type="checkbox" checked={regex} onChange={(e) => setRegex(e.target.checked)} />{" "}{t("Biểu thức chính quy")}
        </label>
        {!showReplace && editor.isEditable && (
          <button type="button" className="link-btn" onClick={() => setShowReplace(true)}>
            {t("Thay thế…")}
          </button>
        )}
      </div>
      {showReplace && editor.isEditable && (
        <div className="find-row find-replace">
          <input
            value={replacement}
            placeholder={t("Thay bằng")}
            aria-label={t("Thay bằng")}
            onChange={(e) => setReplacement(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                if (editor.commands.replaceMatch(replacement)) editor.commands.findStep(0);
              } else if (e.key === "Escape") {
                e.preventDefault();
                close();
              }
            }}
          />
          <Button variant="outline"
           
            className="btn"
            disabled={!s.count}
            onClick={() => {
              if (editor.commands.replaceMatch(replacement)) editor.commands.findStep(0);
            }}
          >
            {t("Thay thế")}
          </Button>
          <Button variant="outline" className="btn" disabled={!s.count} onClick={() => editor.commands.replaceAll(replacement)}>
            {t("Thay thế tất cả")}
          </Button>
        </div>
      )}
    </div>
  );
}

interface Heading {
  level: number;
  text: string;
  pos: number;
}

function headings(editor: Editor): Heading[] {
  const out: Heading[] = [];
  editor.state.doc.descendants((node, pos) => {
    if (node.type.name === "heading") {
      const text = node.textContent.trim();
      if (text) out.push({ level: node.attrs.level as number, text, pos });
      return false;
    }
    // Headings are top-level or in quotes; nothing else holds one.
    return node.type.name === "doc" || node.type.name === "blockquote";
  });
  return out;
}

/** The document's headings; a click goes there. */
export function OutlinePanel({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const list = useEditorState({ editor, selector: ({ editor: e }) => headings(e), equalityFn: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
  const at = useEditorState({ editor, selector: ({ editor: e }) => e.state.selection.from });
  const current = [...list].reverse().find((h) => h.pos < at)?.pos;
  const top = Math.min(...list.map((h) => h.level));
  return (
    <aside className="outline" aria-label={t("Dàn ý tài liệu")}>
      <div className="outline-head">
        <h2>{t("Dàn ý")}</h2>
        <Button variant="ghost" size="icon" className="icon-btn" aria-label={t("Đóng dàn ý")} onClick={onClose}>
          <X size={16} />
        </Button>
      </div>
      {list.length === 0 ? (
        <p className="muted">{t("Các tiêu đề bạn thêm vào tài liệu sẽ xuất hiện ở đây.")}</p>
      ) : (
        <nav>
          {list.map((h) => (
            <button
              key={h.pos}
              type="button"
              className={`outline-item${h.pos === current ? " on" : ""}`}
              style={{ paddingLeft: 8 + (h.level - top) * 12 }}
              onMouseDown={keepFocus}
              onClick={() => {
                editor.chain().setTextSelection(h.pos + 1).scrollIntoView().run();
                editor.view.focus();
                // Put the heading at the top, as Google Docs does.
                (editor.view.nodeDOM(h.pos) as HTMLElement | null)?.scrollIntoView({ block: "start" });
              }}
            >
              {h.text}
            </button>
          ))}
        </nav>
      )}
    </aside>
  );
}

export function countText(text: string) {
  const words = text.match(/[\p{L}\p{N}][\p{L}\p{N}\p{M}'’_-]*/gu)?.length ?? 0;
  const chars = [...text.replace(/\n/g, "")].length;
  const noSpace = [...text.replace(/\s/g, "")].length;
  return { words, chars, noSpace };
}

export function WordCountDialog({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const { from, to, empty } = editor.state.selection;
  const all = countText(editor.state.doc.textBetween(0, editor.state.doc.content.size, "\n", " "));
  const sel = empty ? null : countText(editor.state.doc.textBetween(from, to, "\n", " "));
  const row = (label: string, key: keyof typeof all) => (
    <tr>
      <th scope="row">{label}</th>
      <td>{sel ? t("{} trên {}", sel[key].toLocaleString(locale), all[key].toLocaleString(locale)) : all[key].toLocaleString(locale)}</td>
    </tr>
  );
  return (
    <Dialog
      title={t("Số từ")}
      onClose={onClose}
      width={360}
      footer={
        <Button className="btn primary" onClick={onClose}>
          {t("OK")}
        </Button>
      }
    >
      <table className="word-count">
        <tbody>
          {row(t("Từ"), "words")}
          {row(t("Ký tự"), "chars")}
          {row(t("Ký tự không kể khoảng trắng"), "noSpace")}
        </tbody>
      </table>
    </Dialog>
  );
}

const SPECIAL: { group: string; chars: [string, string][] }[] = [
  {
    group: t("Thường dùng"),
    chars: [
      ["©", t("bản quyền")], ["®", t("đã đăng ký")], ["™", t("nhãn hiệu")], ["§", t("điều mục")], ["¶", t("đoạn")], ["•", t("chấm tròn")], ["…", t("ba chấm")], ["–", t("gạch ngang ngắn")],
      ["—", t("gạch ngang dài")], ["°", t("độ")], ["№", t("số")], ["✓", t("dấu tích")], ["✗", t("dấu nhân")], ["★", t("ngôi sao")], ["☐", t("ô trống")], ["☑", t("ô đã chọn")],
    ],
  },
  {
    group: t("Dấu câu"),
    chars: [["“", t("ngoặc kép mở")], ["”", t("ngoặc kép đóng")], ["‘", t("nháy đơn mở")], ["’", t("nháy đơn đóng")], ["«", t("ngoặc góc mở")], ["»", t("ngoặc góc đóng")], ["¿", t("hỏi ngược")], ["¡", t("than ngược")], ["†", t("chữ thập")], ["‡", t("chữ thập kép")], ["※", t("ghi chú")], ["‰", t("phần nghìn")]],
  },
  {
    group: t("Tiền tệ"),
    chars: [["₫", t("đồng")], ["$", t("đô la")], ["€", "euro"], ["£", t("bảng anh")], ["¥", t("yên nhân dân tệ")], ["₩", "won"], ["฿", "baht"], ["₹", "rupee"], ["¢", "xu cent"], ["₿", "bitcoin"]],
  },
  {
    group: t("Toán học"),
    chars: [
      ["±", t("cộng trừ")], ["×", t("nhân")], ["÷", "chia"], ["≠", t("khác")], ["≈", t("xấp xỉ")], ["≤", t("nhỏ hơn hoặc bằng")], ["≥", t("lớn hơn hoặc bằng")], ["∞", t("vô cực")], ["√", t("căn")], ["∑", t("tổng")], ["∏", t("tích")], ["∫", t("tích phân")],
      ["∂", t("đạo hàm riêng")], ["∆", t("delta tam giác")], ["∈", t("thuộc")], ["∉", t("không thuộc")], ["∩", "giao"], ["∪", t("hợp")], ["⊂", t("tập con")], ["∀", t("với mọi")], ["∃", t("tồn tại")], ["¹", t("mũ một")], ["²", t("bình phương")], ["³", t("lập phương")],
      ["½", t("một phần hai")], ["¼", t("một phần tư")], ["¾", t("ba phần tư")], ["‰", t("phần nghìn")],
    ],
  },
  {
    group: t("Mũi tên"),
    chars: [["←", t("trái")], ["→", t("phải")], ["↑", t("lên")], ["↓", t("xuống")], ["↔", t("hai chiều")], ["⇐", t("kéo theo trái")], ["⇒", t("kéo theo")], ["⇔", t("tương đương")], ["↗", t("chéo lên")], ["↘", t("chéo xuống")], ["➜", t("mũi tên đậm")], ["↩", t("quay lại")]],
  },
  {
    group: t("Chữ Hy Lạp"),
    chars: [["α", "alpha"], ["β", "beta"], ["γ", "gamma"], ["δ", "delta"], ["ε", "epsilon"], ["θ", "theta"], ["λ", "lambda"], ["μ", "mu"], ["π", "pi"], ["σ", "sigma"], ["φ", "phi"], ["ω", "omega"], ["Ω", "omega hoa"], ["Σ", "sigma hoa"], ["Δ", "delta hoa"], ["Π", "pi hoa"]],
  },
];

const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/đ/g, "d").toLowerCase();

/** Picks a character to insert; stays open for more, as in Google Docs. */
export function SpecialCharsDialog({ editor, onClose }: { editor: Editor; onClose: () => void }) {
  const [q, setQ] = useState("");
  const [group, setGroup] = useState(0);
  const shown = q ? SPECIAL.flatMap((g) => g.chars).filter(([c, name]) => c === q || fold(name).includes(fold(q))) : SPECIAL[group].chars;
  return (
    <Dialog title={t("Ký tự đặc biệt")} onClose={onClose} width={420}>
      <div className="special-head">
        <select value={group} aria-label={t("Nhóm ký tự")} onChange={(e) => (setGroup(Number(e.target.value)), setQ(""))}>
          {SPECIAL.map((g, i) => (
            <option key={g.group} value={i}>
              {g.group}
            </option>
          ))}
        </select>
        <input value={q} placeholder={t("Tìm theo tên (vd: mũi tên, độ)")} aria-label={t("Tìm ký tự")} onChange={(e) => setQ(e.target.value)} />
      </div>
      <div className="special-grid">
        {[...new Map(shown.map((x) => [x[0], x])).values()].map(([c, name]) => (
          <button key={c} type="button" className="special-char" title={name} aria-label={`${c} ${name}`} onMouseDown={keepFocus} onClick={() => editor.chain().focus().insertContent(c).run()}>
            {c}
          </button>
        ))}
        {shown.length === 0 && <p className="muted">{t("Không có ký tự nào khớp.")}</p>}
      </div>
    </Dialog>
  );
}

/** Under a link the caret is in: where it goes, change it, remove it. */
export function LinkBubble({ editor, onEdit }: { editor: Editor; onEdit: () => void }) {
  const s = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      href: e.isActive("link") && e.isFocused ? ((e.getAttributes("link").href as string | undefined) ?? null) : null,
      at: e.state.selection.from,
    }),
  });
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!s.href) return setPos(null);
    const c = editor.view.coordsAtPos(s.at);
    setPos({ left: Math.max(8, Math.min(c.left, window.innerWidth - 340)), top: c.bottom + 6 });
  }, [s.href, s.at, editor]);
  if (!s.href || !pos) return null;
  const safe = /^(https?:|mailto:|tel:)/i.test(s.href);
  return createPortal(
    <div className="link-bubble" style={pos} role="dialog" aria-label={t("Liên kết")} onMouseDown={keepFocus}>
      {safe ? (
        <a href={s.href} target="_blank" rel="noopener noreferrer">
          <ExternalLink size={14} /> {s.href}
        </a>
      ) : (
        <span>{s.href}</span>
      )}
      {editor.isEditable && (
        <>
          <Button variant="ghost" size="icon" className="icon-btn" title={t("Sửa liên kết")} aria-label={t("Sửa liên kết")} onClick={onEdit}>
            <Pencil size={15} />
          </Button>
          <Button variant="ghost" size="icon" className="icon-btn" title={t("Gỡ liên kết")} aria-label={t("Gỡ liên kết")} onClick={() => editor.chain().focus().extendMarkRange("link").unsetLink().run()}>
            <Unlink size={15} />
          </Button>
        </>
      )}
    </div>,
    document.body,
  );
}

const SHORTCUTS: [string, string][] = [
  [t("Hoàn tác / Làm lại"), `${hint("undo")} / ${hint("redo")}`],
  [t("Tìm / Tìm và thay thế"), `${hint("find")} / ${hint("replace")}`],
  [t("In đậm, nghiêng, gạch chân"), `${hint("bold")}, ${hint("italic")}, ${hint("underline")}`],
  [t("Gạch ngang"), `${hint("strike")}`],
  [t("Chỉ số trên / dưới"), `${hint("superscript")} / ${hint("subscript")}`],
  [t("Tăng / giảm cỡ chữ"), `${hint("sizeUp")} / ${hint("sizeDown")}`],
  [t("Xoá định dạng"), `${hint("clearFormatting")}`],
  [t("Văn bản thường / Tiêu đề 1–6"), `${hint("normalText")} / ${hint("heading1")}–6`],
  [t("Căn trái, giữa, phải, đều"), `${hint("alignLeft")}, E, R, J`],
  [t("Tăng / giảm thụt lề"), `${hint("indent")} / ${hint("outdent")}`],
  [t("Danh sách đánh số, dấu đầu dòng, việc cần làm"), `${hint("orderedList")}, 8, 9`],
  [t("Liên kết"), `${hint("link")}`],
  [t("Nhận xét"), `${hint("comment")}`],
  [t("Ngắt trang"), `${hint("pageBreak")}`],
  [t("Ngắt dòng"), keyLabel("Shift-Enter")],
  [t("Số từ"), `${hint("wordCount")}`],
  ["In", `${hint("print")}`],
  [t("Danh sách phím tắt"), `${hint("shortcuts")}`],
];

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog title={t("Phím tắt")} onClose={onClose} width={480}>
      <table className="shortcuts">
        <tbody>
          {SHORTCUTS.map(([what, keys]) => (
            <tr key={what}>
              <td>{what}</td>
              <td>
                <kbd>{keys}</kbd>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </Dialog>
  );
}

