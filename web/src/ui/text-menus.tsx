// The document's menu bar: Tệp, Chỉnh sửa, Xem, Chèn, Định dạng.

import { caps } from "../caps";
import type { Editor } from "@tiptap/react";
import { useRef, useState } from "react";
import { allowed, COMMANDS, hint, type Access, type Command, type CommandHost, type CommandId } from "../text/commands";
import { DEFAULT_LINE_HEIGHT, LINE_HEIGHTS } from "../text/format";
import type { Part } from "../text/headers";
import { ColorGrid, keepFocus, MenuList, Popover, type Anchor, type MenuItem } from "./kit";

export const ZOOMS = [50, 75, 90, 100, 125, 150, 200];

/** What the menus can do beyond the editor itself. */
export interface DocActions extends CommandHost {
  editor: Editor;
  /** What this person may do: commands above it are greyed out. */
  access: Access;
  newDoc: () => void;
  home: () => void;
  importFile: () => void;
  download: (kind: "docx" | "md" | "html") => void;
  pageSetup: () => void;
  history: () => void;
  comments: () => void;
  image: () => void;
  zoom: number;
  setZoom: (zoom: number) => void;
  outline: boolean;
  toggleOutline: () => void;
  specialChars: () => void;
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

/** A command as a menu row. `host` is only needed by the page's own commands. */
function item(editor: Editor, id: CommandId, host?: CommandHost, access: Access = "write", label?: string): Exclude<MenuItem, "sep"> {
  const command: Command = COMMANDS[id];
  return {
    label: label ?? command.label,
    hint: hint(id),
    ...(command.checked ? { checked: command.checked(editor) } : {}),
    disabled: !allowed(id, access) || !!command.disabled?.(editor),
    onClick: () => command.run(editor, host!),
  };
}

const STYLE_COMMANDS: CommandId[] = ["normalText", "heading1", "heading2", "heading3", "heading4", "heading5", "heading6"];

export function styleItems(editor: Editor): MenuItem[] {
  return STYLE_COMMANDS.map((id) => item(editor, id));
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
  return [
    ...(["alignLeft", "alignCenter", "alignRight", "alignJustify"] as const).map((id) => item(editor, id)),
    "sep",
    item(editor, "indent"),
    item(editor, "outdent"),
    ...(onIndentOptions ? [{ label: "Tuỳ chọn thụt lề…", onClick: onIndentOptions }] : []),
  ];
}

function menus(a: DocActions, spacingDialog: () => void): { label: string; items: () => MenuItem[] }[] {
  const e = a.editor;
  const c = () => e.chain().focus();
  const run = (id: CommandId, label?: string) => item(e, id, a, a.access, label);
  /** For rows that change the document and are not commands. */
  const ro = a.access !== "write";
  return [
    {
      label: "Tệp",
      items: () => [
        ...(caps.admin
          ? ([
              { label: "Tài liệu mới", onClick: a.newDoc },
              { label: "Mở danh sách tài liệu", onClick: a.home },
              { label: "Nhập tệp .docx hoặc .xlsx", onClick: a.importFile },
              "sep",
            ] as MenuItem[])
          : []),
        ...(caps.download
          ? ([
              {
                label: "Tải xuống",
                children: [
                  { label: "Word (.docx)", onClick: () => a.download("docx") },
                  { label: "Markdown (.md)", onClick: () => a.download("md") },
                  { label: "Trang web (.html)", onClick: () => a.download("html") },
                  { label: "PDF (in thành PDF)", onClick: () => window.print() },
                ],
              },
            ] as MenuItem[])
          : []),
        { label: "Lịch sử phiên bản", onClick: a.history },
        "sep",
        { label: "Thiết lập trang…", disabled: ro, onClick: a.pageSetup },
        run("print"),
      ],
    },
    {
      label: "Chỉnh sửa",
      items: () => [
        run("undo"),
        run("redo"),
        "sep",
        run("selectAll"),
        "sep",
        ro ? run("find") : run("replace"),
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
        { label: "Hình ảnh", disabled: ro, onClick: a.image },
        { label: "Bảng", disabled: ro || e.isActive("table"), onClick: () => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run() },
        { label: "Đường kẻ ngang", disabled: ro, onClick: () => c().setHorizontalRule().run() },
        "sep",
        // No tick here: in this menu these insert.
        { ...run("link"), checked: undefined },
        run("comment"),
        "sep",
        { label: "Ký tự đặc biệt…", disabled: ro, onClick: a.specialChars },
        run("pageBreak"),
        { label: "Mục lục", disabled: ro, onClick: () => c().insertTableOfContents().run() },
        {
          label: "Đầu trang và chân trang",
          disabled: ro || !a.paged,
          children: [
            { label: "Đầu trang", onClick: () => a.headerFooter("header") },
            { label: "Chân trang", onClick: () => a.headerFooter("footer") },
          ],
        },
        {
          label: "Số trang",
          disabled: ro || !a.paged,
          children: [
            { label: "Ở đầu trang", onClick: () => a.pageNumber("header") },
            { label: "Ở chân trang", onClick: () => a.pageNumber("footer") },
          ],
        },
        { label: "Khối mã", disabled: ro, onClick: () => c().toggleCodeBlock().run() },
      ],
    },
    {
      label: "Định dạng",
      items: () => [
        {
          label: "Văn bản",
          disabled: ro,
          children: [
            ...(["bold", "italic", "underline", "strike", "superscript", "subscript", "code"] as const).map((id) => run(id)),
            {
              label: "Viết hoa",
              children: [
                { label: "chữ thường", onClick: () => c().setTextCase("lower").run() },
                { label: "CHỮ HOA", onClick: () => c().setTextCase("upper").run() },
                { label: "Viết Hoa Chữ Đầu", onClick: () => c().setTextCase("title").run() },
              ],
            },
            "sep",
            run("sizeUp"),
            run("sizeDown"),
          ],
        },
        { label: "Kiểu đoạn", disabled: ro, children: styleItems(e) },
        { label: "Căn chỉnh và thụt lề", disabled: ro, children: alignItems(e, a.indentOptions) },
        { label: "Giãn dòng và đoạn", disabled: ro, children: spacingItems(e, spacingDialog) },
        {
          label: "Danh sách",
          disabled: ro,
          children: (["bulletList", "orderedList", "taskList"] as const).map((id) => run(id)),
        },
        { label: "Bảng", disabled: ro, children: tableItems(e, a.tableProps) },
        { label: "Trích dẫn", disabled: ro, checked: e.isActive("blockquote"), onClick: () => c().toggleBlockquote().run() },
        "sep",
        run("clearFormatting"),
      ],
    },
    {
      label: "Công cụ",
      items: () => [run("wordCount")],
    },
    {
      label: "Trợ giúp",
      items: () => [run("shortcuts")],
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
