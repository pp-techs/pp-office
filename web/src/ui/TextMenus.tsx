// The document's menu bar: Tệp, Chỉnh sửa, Xem, Chèn, Định dạng.

import type { Editor } from "@tiptap/react";
import { useRef, useState } from "react";
import { DEFAULT_LINE_HEIGHT, LINE_HEIGHTS, stepSize } from "../text/format";
import { clearFormatting } from "../text/keys";
import type { Part } from "../text/headers";
import { ColorGrid, keepFocus, MenuList, Popover, type Anchor, type MenuItem } from "./kit";

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
export const K = isMac ? "⌘" : "Ctrl+";
export const ALT = isMac ? "⌥" : "Alt+";
export const SHIFT = isMac ? "⇧" : "Shift+";

export const ZOOMS = [50, 75, 90, 100, 125, 150, 200];

/** What the menus can do beyond the editor itself. */
export interface DocActions {
  editor: Editor;
  newDoc: () => void;
  home: () => void;
  importFile: () => void;
  download: (kind: "docx" | "md" | "html") => void;
  pageSetup: () => void;
  history: () => void;
  comments: () => void;
  link: () => void;
  image: () => void;
  comment: () => void;
  zoom: number;
  setZoom: (zoom: number) => void;
  find: (replace: boolean) => void;
  outline: boolean;
  toggleOutline: () => void;
  wordCount: () => void;
  specialChars: () => void;
  shortcuts: () => void;
  tableProps: () => void;
  paged: boolean;
  togglePaged: () => void;
  ruler: boolean;
  toggleRuler: () => void;
  indentOptions: () => void;
  /** Edits the header or footer (print layout only). */
  headerFooter: (part: Part) => void;
  pageNumber: (part: Part) => void;
}

export const STYLES: { label: string; level: number }[] = [
  { label: "Văn bản thường", level: 0 },
  { label: "Tiêu đề 1", level: 1 },
  { label: "Tiêu đề 2", level: 2 },
  { label: "Tiêu đề 3", level: 3 },
  { label: "Tiêu đề 4", level: 4 },
  { label: "Tiêu đề 5", level: 5 },
  { label: "Tiêu đề 6", level: 6 },
];

export function headingLevel(editor: Editor) {
  return [1, 2, 3, 4, 5, 6].find((l) => editor.isActive("heading", { level: l })) ?? 0;
}

export function setStyle(editor: Editor, level: number) {
  const c = editor.chain().focus();
  return (level === 0 ? c.setParagraph() : c.setHeading({ level: level as 1 | 2 | 3 | 4 | 5 | 6 })).run();
}

export function styleItems(editor: Editor): MenuItem[] {
  const now = headingLevel(editor);
  return STYLES.map((x) => ({ label: x.label, checked: now === x.level, hint: `${K}${ALT}${x.level}`, onClick: () => setStyle(editor, x.level) }));
}

/** The paragraph the caret is in: its line spacing and space around it. */
export function paragraphAttrs(editor: Editor): {
  lineHeight: number | null;
  spaceBefore: number | null;
  spaceAfter: number | null;
  indent: number | null;
  firstLine: number | null;
  indentRight: number | null;
} {
  const at = editor.isActive("heading") ? editor.getAttributes("heading") : editor.getAttributes("paragraph");
  return {
    lineHeight: at.lineHeight ?? null,
    spaceBefore: at.spaceBefore ?? null,
    spaceAfter: at.spaceAfter ?? null,
    indent: at.indent ?? null,
    firstLine: at.firstLine ?? null,
    indentRight: at.indentRight ?? null,
  };
}

export function spacingItems(editor: Editor, custom: () => void): MenuItem[] {
  const p = paragraphAttrs(editor);
  const line = p.lineHeight ?? DEFAULT_LINE_HEIGHT;
  const c = () => editor.chain().focus();
  // Google Docs adds 10pt; a heading's own spacing counts as space.
  const hasBefore = (p.spaceBefore ?? (editor.isActive("heading") ? 1 : 0)) > 0;
  const hasAfter = (p.spaceAfter ?? (editor.isActive("heading") ? 1 : 0)) > 0;
  return [
    ...LINE_HEIGHTS.map((l) => ({ label: l.label, checked: Math.abs(line - l.value) < 0.001, onClick: () => c().setLineHeight(l.value === DEFAULT_LINE_HEIGHT ? null : l.value).run() })),
    { label: "Khoảng cách tuỳ chỉnh…", onClick: custom },
    "sep",
    hasBefore
      ? { label: "Xoá khoảng trắng trước đoạn", onClick: () => c().setSpacing("spaceBefore", 0).run() }
      : { label: "Thêm khoảng trắng trước đoạn", onClick: () => c().setSpacing("spaceBefore", 10).run() },
    hasAfter
      ? { label: "Xoá khoảng trắng sau đoạn", onClick: () => c().setSpacing("spaceAfter", 0).run() }
      : { label: "Thêm khoảng trắng sau đoạn", onClick: () => c().setSpacing("spaceAfter", 10).run() },
  ];
}

/** The fill colour of the cell at the caret (or the first selected one). */
export function cellBackground(editor: Editor): string | null {
  const a = editor.isActive("tableHeader") ? editor.getAttributes("tableHeader") : editor.getAttributes("tableCell");
  return (a.background as string | undefined) ?? null;
}

export function tableItems(editor: Editor, onProps?: () => void): MenuItem[] {
  const c = () => editor.chain().focus();
  const inTable = editor.isActive("table");
  const borderless = !!editor.getAttributes("table").borderless;
  return [
    ...(onProps ? [{ label: "Thuộc tính bảng…", disabled: !inTable, onClick: onProps }] : []),
    {
      label: "Màu nền ô",
      disabled: !inTable,
      render: (close: () => void) => (
        <ColorGrid
          value={cellBackground(editor)}
          onPick={(color) => {
            c().setCellAttribute("background", color).run();
            close();
          }}
        />
      ),
    },
    "sep",
    { label: "Thêm hàng phía trên", disabled: !inTable, onClick: () => c().addRowBefore().run() },
    { label: "Thêm hàng phía dưới", disabled: !inTable, onClick: () => c().addRowAfter().run() },
    { label: "Thêm cột bên trái", disabled: !inTable, onClick: () => c().addColumnBefore().run() },
    { label: "Thêm cột bên phải", disabled: !inTable, onClick: () => c().addColumnAfter().run() },
    "sep",
    { label: "Gộp hoặc tách ô", disabled: !inTable, onClick: () => c().mergeOrSplit().run() },
    { label: "Bật/tắt hàng tiêu đề", disabled: !inTable, onClick: () => c().toggleHeaderRow().run() },
    { label: borderless ? "Hiện đường viền bảng" : "Ẩn đường viền bảng", disabled: !inTable, onClick: () => c().toggleTableBorders().run() },
    "sep",
    { label: "Xoá hàng", disabled: !inTable, onClick: () => c().deleteRow().run() },
    { label: "Xoá cột", disabled: !inTable, onClick: () => c().deleteColumn().run() },
    { label: "Xoá bảng", disabled: !inTable, danger: true, onClick: () => c().deleteTable().run() },
  ];
}

export function alignItems(editor: Editor, onIndentOptions?: () => void): MenuItem[] {
  const c = () => editor.chain().focus();
  const now = ["center", "right", "justify"].find((a) => editor.isActive({ textAlign: a })) ?? "left";
  return [
    { label: "Căn trái", checked: now === "left", hint: `${K}${SHIFT}L`, onClick: () => c().setTextAlign("left").run() },
    { label: "Căn giữa", checked: now === "center", hint: `${K}${SHIFT}E`, onClick: () => c().setTextAlign("center").run() },
    { label: "Căn phải", checked: now === "right", hint: `${K}${SHIFT}R`, onClick: () => c().setTextAlign("right").run() },
    { label: "Căn đều", checked: now === "justify", hint: `${K}${SHIFT}J`, onClick: () => c().setTextAlign("justify").run() },
    "sep",
    { label: "Tăng thụt lề", hint: `${K}]`, onClick: () => c().indent(1).run() },
    { label: "Giảm thụt lề", hint: `${K}[`, onClick: () => c().indent(-1).run() },
    ...(onIndentOptions ? [{ label: "Tuỳ chọn thụt lề…", onClick: onIndentOptions }] : []),
  ];
}

function menus(a: DocActions, spacingDialog: () => void): { label: string; items: () => MenuItem[] }[] {
  const e = a.editor;
  const c = () => e.chain().focus();
  return [
    {
      label: "Tệp",
      items: () => [
        { label: "Tài liệu mới", onClick: a.newDoc },
        { label: "Mở danh sách tài liệu", onClick: a.home },
        { label: "Nhập tệp .docx hoặc .xlsx", onClick: a.importFile },
        "sep",
        {
          label: "Tải xuống",
          children: [
            { label: "Word (.docx)", onClick: () => a.download("docx") },
            { label: "Markdown (.md)", onClick: () => a.download("md") },
            { label: "Trang web (.html)", onClick: () => a.download("html") },
            { label: "PDF (in thành PDF)", onClick: () => window.print() },
          ],
        },
        { label: "Lịch sử phiên bản", onClick: a.history },
        "sep",
        { label: "Thiết lập trang…", onClick: a.pageSetup },
        { label: "In", hint: `${K}P`, onClick: () => window.print() },
      ],
    },
    {
      label: "Chỉnh sửa",
      items: () => [
        { label: "Hoàn tác", hint: `${K}Z`, disabled: !e.can().undo(), onClick: () => c().undo().run() },
        { label: "Làm lại", hint: `${K}Y`, disabled: !e.can().redo(), onClick: () => c().redo().run() },
        "sep",
        { label: "Chọn tất cả", hint: `${K}A`, onClick: () => c().selectAll().run() },
        "sep",
        { label: "Tìm và thay thế", hint: `${K}${SHIFT}H`, onClick: () => a.find(true) },
      ],
    },
    {
      label: "Xem",
      items: () => [
        { label: "Thu phóng", children: ZOOMS.map((z) => ({ label: `${z}%`, checked: a.zoom === z, onClick: () => a.setZoom(z) })) },
        { label: "Bố cục in", checked: a.paged, onClick: a.togglePaged },
        { label: "Hiện thước kẻ", checked: a.ruler, onClick: a.toggleRuler },
        { label: "Hiện dàn ý", checked: a.outline, onClick: a.toggleOutline },
        { label: "Nhận xét", onClick: a.comments },
        "sep",
        {
          label: "Toàn màn hình",
          onClick: () => void (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen()).catch(() => {}),
        },
      ],
    },
    {
      label: "Chèn",
      items: () => [
        { label: "Hình ảnh", onClick: a.image },
        { label: "Bảng", disabled: e.isActive("table"), onClick: () => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run() },
        { label: "Đường kẻ ngang", onClick: () => c().setHorizontalRule().run() },
        "sep",
        { label: "Liên kết", hint: `${K}K`, onClick: a.link },
        { label: "Nhận xét", hint: `${K}${ALT}M`, onClick: a.comment },
        "sep",
        { label: "Ký tự đặc biệt…", onClick: a.specialChars },
        { label: "Ngắt trang", hint: `${K}Enter`, onClick: () => c().setPageBreak().run() },
        { label: "Mục lục", onClick: () => c().insertTableOfContents().run() },
        {
          label: "Đầu trang và chân trang",
          disabled: !a.paged,
          children: [
            { label: "Đầu trang", onClick: () => a.headerFooter("header") },
            { label: "Chân trang", onClick: () => a.headerFooter("footer") },
          ],
        },
        {
          label: "Số trang",
          disabled: !a.paged,
          children: [
            { label: "Ở đầu trang", onClick: () => a.pageNumber("header") },
            { label: "Ở chân trang", onClick: () => a.pageNumber("footer") },
          ],
        },
        { label: "Khối mã", onClick: () => c().toggleCodeBlock().run() },
      ],
    },
    {
      label: "Định dạng",
      items: () => [
        {
          label: "Văn bản",
          children: [
            { label: "In đậm", hint: `${K}B`, checked: e.isActive("bold"), onClick: () => c().toggleBold().run() },
            { label: "In nghiêng", hint: `${K}I`, checked: e.isActive("italic"), onClick: () => c().toggleItalic().run() },
            { label: "Gạch chân", hint: `${K}U`, checked: e.isActive("underline"), onClick: () => c().toggleUnderline().run() },
            { label: "Gạch ngang", hint: `${ALT}${SHIFT}5`, checked: e.isActive("strike"), onClick: () => c().toggleStrike().run() },
            { label: "Chỉ số trên", hint: `${K}.`, checked: e.isActive("superscript"), onClick: () => c().toggleSuperscript().run() },
            { label: "Chỉ số dưới", hint: `${K},`, checked: e.isActive("subscript"), onClick: () => c().toggleSubscript().run() },
            { label: "Mã trong dòng", hint: `${K}E`, checked: e.isActive("code"), onClick: () => c().toggleCode().run() },
            {
              label: "Viết hoa",
              children: [
                { label: "chữ thường", onClick: () => c().setTextCase("lower").run() },
                { label: "CHỮ HOA", onClick: () => c().setTextCase("upper").run() },
                { label: "Viết Hoa Chữ Đầu", onClick: () => c().setTextCase("title").run() },
              ],
            },
            "sep",
            { label: "Tăng cỡ chữ", hint: `${K}${SHIFT}.`, onClick: () => stepSize(e, 1) },
            { label: "Giảm cỡ chữ", hint: `${K}${SHIFT},`, onClick: () => stepSize(e, -1) },
          ],
        },
        { label: "Kiểu đoạn", children: styleItems(e) },
        { label: "Căn chỉnh và thụt lề", children: alignItems(e, a.indentOptions) },
        { label: "Giãn dòng và đoạn", children: spacingItems(e, spacingDialog) },
        {
          label: "Danh sách",
          children: [
            { label: "Danh sách dấu đầu dòng", hint: `${K}${SHIFT}8`, checked: e.isActive("bulletList"), onClick: () => c().toggleBulletList().run() },
            { label: "Danh sách đánh số", hint: `${K}${SHIFT}7`, checked: e.isActive("orderedList"), onClick: () => c().toggleOrderedList().run() },
            { label: "Danh sách việc cần làm", hint: `${K}${SHIFT}9`, checked: e.isActive("taskList"), onClick: () => c().toggleTaskList().run() },
          ],
        },
        { label: "Bảng", children: tableItems(e, a.tableProps) },
        { label: "Trích dẫn", checked: e.isActive("blockquote"), onClick: () => c().toggleBlockquote().run() },
        "sep",
        { label: "Xoá định dạng", hint: `${K}\\`, onClick: () => clearFormatting(e) },
      ],
    },
    {
      label: "Công cụ",
      items: () => [{ label: "Số từ", hint: `${K}${SHIFT}C`, onClick: a.wordCount }],
    },
    {
      label: "Trợ giúp",
      items: () => [{ label: "Phím tắt", hint: `${K}/`, onClick: a.shortcuts }],
    },
  ];
}

export function DocMenuBar({ actions, onSpacing }: { actions: DocActions; onSpacing: () => void }) {
  const [menu, setMenu] = useState<{ index: number; anchor: Anchor } | null>(null);
  const bar = menus(actions, onSpacing);
  // The press that closed a menu must not open it again.
  const closed = useRef({ index: -1, at: 0 });
  const close = () => {
    if (menu) closed.current = { index: menu.index, at: Date.now() };
    setMenu(null);
  };
  const at = (el: Element) => {
    const b = el.getBoundingClientRect();
    return { x: b.left, y: b.bottom + 1 };
  };
  return (
    <>
      <nav className="menubar" aria-label="Trình đơn">
        {bar.map((m, i) => (
          <button
            key={m.label}
            type="button"
            className={`menubar-item${menu?.index === i ? " open" : ""}`}
            onMouseDown={keepFocus}
            onClick={(e) => {
              if (closed.current.index === i && Date.now() - closed.current.at < 250) return;
              setMenu(menu?.index === i ? null : { index: i, anchor: at(e.currentTarget) });
            }}
            onMouseEnter={(e) => menu && menu.index !== i && setMenu({ index: i, anchor: at(e.currentTarget) })}
          >
            {m.label}
          </button>
        ))}
      </nav>
      {menu && (
        <Popover anchor={menu.anchor} onClose={close}>
          <MenuList items={bar[menu.index].items()} onClose={() => setMenu(null)} />
        </Popover>
      )}
    </>
  );
}
