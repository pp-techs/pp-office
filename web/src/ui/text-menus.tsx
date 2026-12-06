// The document's menu bar: Tệp, Chỉnh sửa, Xem, Chèn, Định dạng.

import { t } from "../i18n";
import { caps } from "../caps";
import type { Editor } from "@tiptap/react";
import { allowed, COMMANDS, hint, type Access, type Command, type CommandHost, type CommandId } from "../text/commands";
import { DEFAULT_LINE_HEIGHT, LINE_HEIGHTS } from "../text/format";
import type { Edge } from "../text/headers";
import { AppMenubar, ColorGrid, type MenuItem } from "./kit";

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
  headerFooter: (part: Edge) => void;
  firstPage: boolean;
  toggleFirstPage: () => void;
  evenPages: boolean;
  toggleEvenPages: () => void;
  pageNumber: (part: Edge, total?: boolean) => void;
}

export const STYLES: { label: string; level: number }[] = [
  { label: t("Văn bản thường"), level: 0 },
  { label: t("Tiêu đề 1"), level: 1 },
  { label: t("Tiêu đề 2"), level: 2 },
  { label: t("Tiêu đề 3"), level: 3 },
  { label: t("Tiêu đề 4"), level: 4 },
  { label: t("Tiêu đề 5"), level: 5 },
  { label: t("Tiêu đề 6"), level: 6 },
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

/** Each style written as it will look, as Google's list does. */
const STYLE_LOOK: Record<string, React.CSSProperties> = {
  normalText: { fontSize: 14 },
  heading1: { fontSize: 24, lineHeight: 1.2 },
  heading2: { fontSize: 20, lineHeight: 1.2 },
  heading3: { fontSize: 17, color: "#434343", lineHeight: 1.2 },
  heading4: { fontSize: 15, color: "#666666", lineHeight: 1.2 },
  heading5: { fontSize: 14, color: "#666666", lineHeight: 1.2 },
  heading6: { fontSize: 14, color: "#666666", fontStyle: "italic", lineHeight: 1.2 },
};

export function styleItems(editor: Editor): MenuItem[] {
  return STYLE_COMMANDS.map((id) => {
    return { ...item(editor, id), look: STYLE_LOOK[id] };
  });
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
    { label: t("Khoảng cách tuỳ chỉnh…"), onClick: custom },
    "sep",
    hasBefore
      ? { label: t("Xoá khoảng trắng trước đoạn"), onClick: () => c().setSpacing("spaceBefore", 0).run() }
      : { label: t("Thêm khoảng trắng trước đoạn"), onClick: () => c().setSpacing("spaceBefore", 10).run() },
    hasAfter
      ? { label: t("Xoá khoảng trắng sau đoạn"), onClick: () => c().setSpacing("spaceAfter", 0).run() }
      : { label: t("Thêm khoảng trắng sau đoạn"), onClick: () => c().setSpacing("spaceAfter", 10).run() },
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
    ...(onProps ? [{ label: t("Thuộc tính bảng…"), disabled: !inTable, onClick: onProps }] : []),
    {
      label: t("Màu nền ô"),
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
    { label: t("Thêm hàng phía trên"), disabled: !inTable, onClick: () => c().addRowBefore().run() },
    { label: t("Thêm hàng phía dưới"), disabled: !inTable, onClick: () => c().addRowAfter().run() },
    { label: t("Thêm cột bên trái"), disabled: !inTable, onClick: () => c().addColumnBefore().run() },
    { label: t("Thêm cột bên phải"), disabled: !inTable, onClick: () => c().addColumnAfter().run() },
    "sep",
    { label: t("Gộp hoặc tách ô"), disabled: !inTable, onClick: () => c().mergeOrSplit().run() },
    { label: t("Bật/tắt hàng tiêu đề"), disabled: !inTable, onClick: () => c().toggleHeaderRow().run() },
    { label: borderless ? t("Hiện đường viền bảng") : t("Ẩn đường viền bảng"), disabled: !inTable, onClick: () => c().toggleTableBorders().run() },
    "sep",
    { label: t("Xoá hàng"), disabled: !inTable, onClick: () => c().deleteRow().run() },
    { label: t("Xoá cột"), disabled: !inTable, onClick: () => c().deleteColumn().run() },
    { label: t("Xoá bảng"), disabled: !inTable, danger: true, onClick: () => c().deleteTable().run() },
  ];
}

export function alignItems(editor: Editor, onIndentOptions?: () => void): MenuItem[] {
  return [
    ...(["alignLeft", "alignCenter", "alignRight", "alignJustify"] as const).map((id) => item(editor, id)),
    "sep",
    item(editor, "indent"),
    item(editor, "outdent"),
    ...(onIndentOptions ? [{ label: t("Tuỳ chọn thụt lề…"), onClick: onIndentOptions }] : []),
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
      label: t("Tệp"),
      items: () => [
        ...(caps.admin
          ? ([
              { label: t("Tài liệu mới"), onClick: a.newDoc },
              { label: t("Mở danh sách tài liệu"), onClick: a.home },
              { label: t("Nhập tệp .docx, .xlsx hoặc .csv"), onClick: a.importFile },
              "sep",
            ] as MenuItem[])
          : []),
        ...(caps.download
          ? ([
              {
                label: t("Tải xuống"),
                children: [
                  { label: t("Word (.docx)"), onClick: () => a.download("docx") },
                  { label: t("Markdown (.md)"), onClick: () => a.download("md") },
                  { label: t("Trang web (.html)"), onClick: () => a.download("html") },
                  { label: t("PDF (in thành PDF)"), onClick: () => window.print() },
                ],
              },
            ] as MenuItem[])
          : []),
        { label: t("Lịch sử phiên bản"), onClick: a.history },
        "sep",
        { label: t("Thiết lập trang…"), disabled: ro, onClick: a.pageSetup },
        run("print"),
      ],
    },
    {
      label: t("Chỉnh sửa"),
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
      label: t("Xem"),
      items: () => [
        { label: t("Thu phóng"), children: ZOOMS.map((z) => ({ label: `${z}%`, checked: a.zoom === z, onClick: () => a.setZoom(z) })) },
        { label: t("Bố cục in"), checked: a.paged, onClick: a.togglePaged },
        { label: t("Hiện thước kẻ"), checked: a.ruler, onClick: a.toggleRuler },
        { label: t("Hiện dàn ý"), checked: a.outline, onClick: a.toggleOutline },
        { label: t("Nhận xét"), onClick: a.comments },
        "sep",
        {
          label: t("Toàn màn hình"),
          onClick: () => void (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen()).catch(() => {}),
        },
      ],
    },
    {
      label: t("Chèn"),
      items: () => [
        { label: t("Hình ảnh"), disabled: ro, onClick: a.image },
        { label: t("Bảng"), disabled: ro || e.isActive("table"), onClick: () => c().insertTable({ rows: 3, cols: 3, withHeaderRow: false }).run() },
        { label: t("Đường kẻ ngang"), disabled: ro, onClick: () => c().setHorizontalRule().run() },
        "sep",
        // No tick here: in this menu these insert.
        { ...run("link"), checked: undefined },
        run("comment"),
        "sep",
        { label: t("Ký tự đặc biệt…"), disabled: ro, onClick: a.specialChars },
        run("pageBreak"),
        { label: t("Mục lục"), disabled: ro, onClick: () => c().insertTableOfContents().run() },
        {
          label: t("Đầu trang và chân trang"),
          disabled: ro || !a.paged,
          children: [
            { label: t("Đầu trang"), onClick: () => a.headerFooter("header") },
            { label: t("Chân trang"), onClick: () => a.headerFooter("footer") },
            "sep",
            { label: t("Khác biệt ở trang đầu tiên"), checked: a.firstPage, onClick: a.toggleFirstPage },
            { label: t("Khác biệt ở trang chẵn và lẻ"), checked: a.evenPages, onClick: a.toggleEvenPages },
          ],
        },
        {
          label: t("Số trang"),
          disabled: ro || !a.paged,
          children: [
            { label: t("Ở đầu trang"), onClick: () => a.pageNumber("header") },
            { label: t("Ở chân trang"), onClick: () => a.pageNumber("footer") },
            { label: t("Tổng số trang ở chân trang"), onClick: () => a.pageNumber("footer", true) },
          ],
        },
        { label: t("Khối mã"), disabled: ro, onClick: () => c().toggleCodeBlock().run() },
      ],
    },
    {
      label: t("Định dạng"),
      items: () => [
        {
          label: t("Văn bản"),
          disabled: ro,
          children: [
            ...(["bold", "italic", "underline", "strike", "superscript", "subscript", "code"] as const).map((id) => run(id)),
            {
              label: t("Viết hoa"),
              children: [
                { label: t("chữ thường"), onClick: () => c().setTextCase("lower").run() },
                { label: t("CHỮ HOA"), onClick: () => c().setTextCase("upper").run() },
                { label: t("Viết Hoa Chữ Đầu"), onClick: () => c().setTextCase("title").run() },
              ],
            },
            "sep",
            run("sizeUp"),
            run("sizeDown"),
          ],
        },
        { label: t("Kiểu đoạn"), disabled: ro, children: styleItems(e) },
        { label: t("Căn chỉnh và thụt lề"), disabled: ro, children: alignItems(e, a.indentOptions) },
        { label: t("Giãn dòng và đoạn"), disabled: ro, children: spacingItems(e, spacingDialog) },
        {
          label: t("Danh sách"),
          disabled: ro,
          children: (["bulletList", "orderedList", "taskList"] as const).map((id) => run(id)),
        },
        { label: t("Bảng"), disabled: ro, children: tableItems(e, a.tableProps) },
        { label: t("Trích dẫn"), disabled: ro, checked: e.isActive("blockquote"), onClick: () => c().toggleBlockquote().run() },
        "sep",
        run("clearFormatting"),
      ],
    },
    {
      label: t("Công cụ"),
      items: () => [run("wordCount")],
    },
    {
      label: t("Trợ giúp"),
      items: () => [run("shortcuts")],
    },
  ];
}

export function DocMenuBar({ actions, onSpacing }: { actions: DocActions; onSpacing: () => void }) {
  return <AppMenubar label={t("Trình đơn")} menus={menus(actions, onSpacing)} />;
}
