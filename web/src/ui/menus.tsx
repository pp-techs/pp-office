// The menu bar and the right-click menus.

import { t } from "../i18n";
import { caps } from "../caps";
import { importFile } from "./import-file";
import {
  ArrowDownAZ,
  ArrowUpZA,
  ChartColumn,
  ClipboardPaste,
  Copy,
  Download,
  Eye,
  EyeOff,
  FilePlus,
  History,
  House,
  Image as ImageIcon,
  Keyboard,
  Link,
  ListChecks,
  ListFilter,
  MessageSquarePlus,
  Palette,
  Redo2,
  Scissors,
  Search,
  Tag,
  Trash2,
  Undo2,
  Upload,
  Printer,
} from "lucide-react";
import * as cmd from "../commands";
import { api, newId } from "../sync";
import { cellName, colName, MAX_COL, MAX_ROW, type Op } from "../types";
import { exportUrl, type EditorCtx } from "./editor";
import type { MenuItem } from "./kit";
import { FUNCTIONS, ZOOMS } from "./toolbar";

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const K = isMac ? "⌘" : "Ctrl+";

/** File > Print, and its shortcut. */
export function print({ ui }: EditorCtx) {
  ui.dialog({ kind: "print" });
}

function download(url: string) {
  const a = document.createElement("a");
  a.href = url;
  a.download = "";
  document.body.appendChild(a);
  a.click();
  a.remove();
}

/** Lets the person pick an .xlsx file and opens it as a new workbook. */

function sortItems(ctx: EditorCtx): MenuItem[] {
  const { grid } = ctx;
  const run = (desc: boolean) => {
    let rect = cmd.dataRegion(ctx);
    const filter = cmd.filterOf(ctx);
    if (filter && grid.sel.ar >= filter.value.rect.r1 && grid.sel.ar <= filter.value.rect.r2) rect = { ...filter.value.rect, r1: filter.value.rect.r1 + 1 };
    else if (grid.fr > 0 && rect.r1 <= grid.fr) rect = { ...rect, r1: grid.fr + 1 };
    if (rect.r2 < rect.r1) return;
    cmd.sortRange(ctx, rect, [{ col: grid.sel.ac, desc }]);
  };
  return [
    { label: t("Sắp xếp dải ô A → Z"), icon: <ArrowDownAZ size={15} />, onClick: () => run(false) },
    { label: t("Sắp xếp dải ô Z → A"), icon: <ArrowUpZA size={15} />, onClick: () => run(true) },
    { label: t("Sắp xếp nâng cao…"), onClick: () => ctx.ui.dialog({ kind: "sort" }) },
  ];
}

export function menuBar(ctx: EditorCtx): { label: string; items: MenuItem[] }[] {
  const { session, grid, ui } = ctx;
  const ro = !session.canWrite;
  const p = grid.primary();
  const layout = grid.layout;
  const cell = cmd.activeStyle(ctx);
  const st = cell.style ?? {};
  const rows = p.r2 - p.r1 + 1;
  const cols = p.c2 - p.c1 + 1;
  const filter = cmd.filterOf(ctx);
  // How the workbook writes numbers; formulas are always written 1,234.5.
  const vi = session.extrasOf(0, "settings").some((e) => e.id === "numberLocale" && e.value === "vi");
  const numberLocale = (value: "vi" | null) => session.apply([{ t: "extra", sheet: 0, kind: "settings", id: "numberLocale", value }]);

  const file: MenuItem[] = [
    ...(caps.admin
      ? ([
        {
          label: t("Bảng tính mới"),
          icon: <FilePlus size={15} />,
          onClick: async () => {
            try {
              const made = await api<{ id: string }>("/docs", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
              ui.open(made.id);
            } catch (e) {
              ui.notice(String((e as Error).message));
            }
          },
        },
        { label: t("Nhập tệp .xlsx, .docx hoặc .csv…"), icon: <Upload size={15} />, onClick: () => importFile(ui.open, ui.notice) },
        {
          label: t("Tạo bản sao"),
          icon: <Copy size={15} />,
          onClick: async () => {
            try {
              const made = await api<{ id: string }>(`/docs/${session.id}/versions/${session.wb.rev()}/copy`, { method: "POST" });
              ui.open(made.id);
            } catch (e) {
              ui.notice(String((e as Error).message));
            }
          },
        },
        "sep",
        ] as MenuItem[])
      : []),
    ...(caps.download
      ? ([
        {
          label: t("Tải xuống"),
          icon: <Download size={15} />,
          children: [
            { label: t("Microsoft Excel (.xlsx)"), onClick: () => download(exportUrl(session, "xlsx")) },
            { label: t("CSV (trang tính hiện tại)"), onClick: () => download(exportUrl(session, "csv", grid.sheet)) },
          ],
        },
        { label: t("In…"), icon: <Printer size={15} />, hint: `${K}P`, onClick: () => print(ctx) },
        "sep",
        ] as MenuItem[])
      : []),
    { label: t("Lịch sử phiên bản"), icon: <History size={15} />, disabled: session.frozen, onClick: () => ui.panel("history") },
    { label: t("Đặt tên phiên bản hiện tại…"), disabled: ro, onClick: () => ui.dialog({ kind: "nameVersion" }) },
    {
      label: t("Định dạng số"),
      children: [
        { label: t("Việt Nam (1.234,5)"), checked: vi, disabled: ro, onClick: () => numberLocale("vi") },
        { label: t("Quốc tế (1,234.5)"), checked: !vi, disabled: ro, onClick: () => numberLocale(null) },
      ],
    },
    ...(caps.admin ? (["sep", { label: t("Về danh sách bảng tính"), icon: <House size={15} />, onClick: ui.home }] as MenuItem[]) : []),
  ];

  const edit: MenuItem[] = [
    { label: t("Hoàn tác"), icon: <Undo2 size={15} />, hint: `${K}Z`, disabled: ro || !session.wb.canUndo(), onClick: () => session.undo() },
    { label: t("Làm lại"), icon: <Redo2 size={15} />, hint: `${K}Y`, disabled: ro || !session.wb.canRedo(), onClick: () => session.redo() },
    "sep",
    { label: t("Cắt"), icon: <Scissors size={15} />, hint: `${K}X`, disabled: ro, onClick: () => ui.copy(true) },
    { label: t("Sao chép"), icon: <Copy size={15} />, hint: `${K}C`, onClick: () => ui.copy(false) },
    { label: t("Dán"), icon: <ClipboardPaste size={15} />, hint: `${K}V`, disabled: ro, onClick: () => void ui.paste(false) },
    { label: t("Dán chỉ giá trị"), hint: `${K}${isMac ? "⇧" : "Shift+"}V`, disabled: ro, onClick: () => void ui.paste(true) },
    "sep",
    { label: t("Tìm và thay thế"), icon: <Search size={15} />, hint: `${K}H`, onClick: () => ui.find(true) },
    "sep",
    {
      label: t("Xoá"),
      icon: <Trash2 size={15} />,
      disabled: ro,
      children: [
        { label: t("Giá trị"), hint: t("Delete"), onClick: () => grid.clear("contents") },
        { label: t("Định dạng"), hint: `${K}\\`, onClick: () => grid.clear("formats") },
        { label: t("Tất cả"), onClick: () => grid.clear("all") },
      ],
    },
    { label: rows > 1 ? t("Xoá hàng {}–{}", p.r1, p.r2) : t("Xoá hàng {}", p.r1), disabled: ro || p.r2 === MAX_ROW, onClick: () => cmd.deleteRows(ctx) },
    { label: cols > 1 ? t("Xoá {} cột", cols) : t("Xoá cột"), disabled: ro || p.c2 === MAX_COL, onClick: () => cmd.deleteCols(ctx) },
  ];

  const view: MenuItem[] = [
    {
      label: t("Cố định"),
      children: [
        { label: t("Không cố định hàng"), checked: layout?.frozenRows === 0, onClick: () => cmd.freeze(ctx, 0, null) },
        { label: t("1 hàng"), checked: layout?.frozenRows === 1, onClick: () => cmd.freeze(ctx, 1, null) },
        { label: t("2 hàng"), checked: layout?.frozenRows === 2, onClick: () => cmd.freeze(ctx, 2, null) },
        { label: t("Đến hàng {}", grid.sel.ar), onClick: () => cmd.freeze(ctx, grid.sel.ar, null) },
        "sep",
        { label: t("Không cố định cột"), checked: layout?.frozenCols === 0, onClick: () => cmd.freeze(ctx, null, 0) },
        { label: t("1 cột"), checked: layout?.frozenCols === 1, onClick: () => cmd.freeze(ctx, null, 1) },
        { label: t("2 cột"), checked: layout?.frozenCols === 2, onClick: () => cmd.freeze(ctx, null, 2) },
        { label: t("Đến cột {}", colName(grid.sel.ac)), onClick: () => cmd.freeze(ctx, null, grid.sel.ac) },
      ],
    },
    { label: t("Đường lưới"), checked: layout?.gridlines ?? true, disabled: ro, onClick: () => session.apply([{ t: "gridlines", sheet: grid.sheet, show: !(layout?.gridlines ?? true) }]) },
    "sep",
    { label: t("Thu phóng"), children: ZOOMS.map((z) => ({ label: `${z}%`, checked: Math.round(grid.zoom * 100) === z, onClick: () => ui.zoom(z / 100) })) },
  ];

  const insert: MenuItem[] = [
    { label: rows > 1 ? t("{} hàng phía trên", rows) : t("Hàng phía trên"), disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
    { label: rows > 1 ? t("{} hàng phía dưới", rows) : t("Hàng phía dưới"), disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "below") },
    { label: cols > 1 ? t("{} cột bên trái", cols) : t("Cột bên trái"), disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
    { label: cols > 1 ? t("{} cột bên phải", cols) : t("Cột bên phải"), disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "right") },
    { label: t("Trang tính mới"), disabled: ro, onClick: () => cmd.addSheet(ctx) },
    "sep",
    { label: t("Biểu đồ"), icon: <ChartColumn size={15} />, disabled: ro, onClick: () => ui.dialog({ kind: "chart" }) },
    { label: t("Bảng tổng hợp"), disabled: ro, onClick: () => ui.dialog({ kind: "pivot" }) },
    { label: t("Hình ảnh…"), icon: <ImageIcon size={15} />, disabled: ro, onClick: () => ui.insertImage() },
    { label: t("Liên kết"), icon: <Link size={15} />, hint: `${K}K`, disabled: ro, onClick: () => ui.dialog({ kind: "link" }) },
    { label: t("Nhận xét"), icon: <MessageSquarePlus size={15} />, disabled: !session.canComment, onClick: () => ui.comment() },
    "sep",
    { label: t("Hộp kiểm"), icon: <ListChecks size={15} />, disabled: ro, onClick: () => insertCheckboxes(ctx) },
    { label: t("Danh sách thả xuống…"), disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: t("Hàm"), children: FUNCTIONS.map((f) => ({ label: f, onClick: () => ui.formula(f) })) },
  ];

  const format: MenuItem[] = [
    {
      label: t("Số"),
      disabled: ro,
      children: [
        ...cmd.NUMBER_FORMATS.map((f): MenuItem => ({ label: f.label, hint: f.sample, checked: (cell.numFmt ?? "general").toLowerCase() === f.fmt.toLowerCase(), onClick: () => cmd.setStyle(ctx, "num_fmt", f.fmt) })),
        "sep",
        { label: t("Tuỳ chỉnh…"), onClick: () => ui.dialog({ kind: "numfmt" }) },
      ],
    },
    {
      label: t("Văn bản"),
      disabled: ro,
      children: [
        { label: t("Đậm"), hint: `${K}B`, checked: !!st.b, onClick: () => cmd.toggle(ctx, "b") },
        { label: t("Nghiêng"), hint: `${K}I`, checked: !!st.i, onClick: () => cmd.toggle(ctx, "i") },
        { label: t("Gạch chân"), hint: `${K}U`, checked: !!st.u, onClick: () => cmd.toggle(ctx, "u") },
        { label: t("Gạch ngang"), checked: !!st.st, onClick: () => cmd.toggle(ctx, "st") },
      ],
    },
    {
      label: t("Căn chỉnh"),
      disabled: ro,
      children: [
        { label: t("Trái"), checked: st.ha === "l", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "left") },
        { label: t("Giữa"), checked: st.ha === "c", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "center") },
        { label: t("Phải"), checked: st.ha === "r", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "right") },
        "sep",
        { label: t("Trên"), checked: st.va === "t", onClick: () => cmd.setStyle(ctx, "alignment.vertical", "top") },
        { label: t("Giữa (dọc)"), checked: st.va === "m", onClick: () => cmd.setStyle(ctx, "alignment.vertical", "center") },
        { label: t("Dưới"), checked: !st.va, onClick: () => cmd.setStyle(ctx, "alignment.vertical", "bottom") },
      ],
    },
    { label: t("Xuống dòng tự động"), checked: !!st.wr, disabled: ro, onClick: () => ui.wrap(!st.wr) },
    {
      label: t("Gộp ô"),
      disabled: ro,
      children: [
        { label: t("Gộp tất cả"), onClick: () => cmd.merge(ctx, "all") },
        { label: t("Gộp theo hàng"), onClick: () => cmd.merge(ctx, "across") },
        { label: t("Gộp theo cột"), onClick: () => cmd.merge(ctx, "down") },
        { label: t("Huỷ gộp"), onClick: () => cmd.merge(ctx, "unmerge") },
      ],
    },
    "sep",
    { label: t("Định dạng có điều kiện"), icon: <Palette size={15} />, disabled: ro, onClick: () => ui.panel("cf") },
    "sep",
    { label: t("Xoá định dạng"), hint: `${K}\\`, disabled: ro, onClick: () => grid.clear("formats") },
  ];

  const data: MenuItem[] = [
    ...sortItems(ctx).map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
    "sep",
    { label: filter ? t("Xoá bộ lọc") : t("Tạo bộ lọc"), icon: <ListFilter size={15} />, disabled: ro, onClick: () => cmd.toggleFilter(ctx) },
    "sep",
    { label: t("Xác thực dữ liệu…"), icon: <ListChecks size={15} />, disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: t("Dải ô được đặt tên…"), icon: <Tag size={15} />, onClick: () => ui.dialog({ kind: "names" }) },
    "sep",
    { label: t("Xoá các hàng trùng lặp"), disabled: ro, onClick: () => removeDuplicates(ctx) },
    { label: t("Cắt khoảng trắng thừa"), disabled: ro, onClick: () => trimWhitespace(ctx) },
    { label: t("Tách văn bản thành cột"), disabled: ro, onClick: () => splitColumns(ctx) },
  ];

  const help: MenuItem[] = [{ label: t("Phím tắt"), icon: <Keyboard size={15} />, hint: `${K}/`, onClick: () => ui.dialog({ kind: "shortcuts" }) }];

  return [
    { label: t("Tệp"), items: file },
    { label: t("Chỉnh sửa"), items: edit },
    { label: t("Xem"), items: view },
    { label: t("Chèn"), items: insert },
    { label: t("Định dạng"), items: format },
    { label: t("Dữ liệu"), items: data },
    { label: t("Trợ giúp"), items: help },
  ];
}

export function contextItems(ctx: EditorCtx, kind: "cell" | "row" | "col"): MenuItem[] {
  const { session, grid, ui } = ctx;
  const ro = !session.canWrite;
  const p = grid.primary();
  const rows = p.r2 - p.r1 + 1;
  const cols = p.c2 - p.c1 + 1;
  const clip: MenuItem[] = [
    { label: t("Cắt"), icon: <Scissors size={15} />, hint: `${K}X`, disabled: ro, onClick: () => ui.copy(true) },
    { label: t("Sao chép"), icon: <Copy size={15} />, hint: `${K}C`, onClick: () => ui.copy(false) },
    { label: t("Dán"), icon: <ClipboardPaste size={15} />, hint: `${K}V`, disabled: ro, onClick: () => void ui.paste(false) },
    { label: t("Dán chỉ giá trị"), disabled: ro, onClick: () => void ui.paste(true) },
  ];
  if (kind === "row") {
    return [
      ...clip,
      "sep",
      { label: rows > 1 ? t("Chèn {} hàng phía trên", rows) : t("Chèn 1 hàng phía trên"), disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
      { label: rows > 1 ? t("Chèn {} hàng phía dưới", rows) : t("Chèn 1 hàng phía dưới"), disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "below") },
      { label: rows > 1 ? t("Xoá hàng {}–{}", p.r1, p.r2) : t("Xoá hàng"), danger: true, disabled: ro, onClick: () => cmd.deleteRows(ctx) },
      { label: t("Xoá nội dung hàng"), disabled: ro, onClick: () => grid.clear("contents") },
      { label: t("Di chuyển hàng lên"), disabled: ro || p.r1 === 1, onClick: () => grid.moveLines("rows", p.r1 - 1) },
      { label: t("Di chuyển hàng xuống"), disabled: ro, onClick: () => grid.moveLines("rows", p.r2 + 2) },
      "sep",
      { label: rows > 1 ? t("Ẩn các hàng") : t("Ẩn hàng"), icon: <EyeOff size={15} />, disabled: ro, onClick: () => cmd.hideRows(ctx, true) },
      { label: t("Hiện hàng bị ẩn"), icon: <Eye size={15} />, disabled: ro || !cmd.hasHidden(ctx, "rows"), onClick: () => cmd.hideRows(ctx, false) },
      { label: t("Đổi chiều cao hàng…"), disabled: ro, onClick: () => ui.dialog({ kind: "rowHeight" }) },
      { label: t("Vừa với nội dung"), disabled: ro, onClick: () => grid.autoFit("row", [[p.r1, Math.min(p.r2, p.r1 + 5000)]]) },
      "sep",
      { label: t("Cố định đến hàng {}", p.r2), disabled: ro, onClick: () => cmd.freeze(ctx, p.r2, null) },
    ];
  }
  if (kind === "col") {
    return [
      ...clip,
      "sep",
      { label: cols > 1 ? t("Chèn {} cột bên trái", cols) : t("Chèn 1 cột bên trái"), disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
      { label: cols > 1 ? t("Chèn {} cột bên phải", cols) : t("Chèn 1 cột bên phải"), disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "right") },
      { label: cols > 1 ? t("Xoá các cột") : t("Xoá cột"), danger: true, disabled: ro, onClick: () => cmd.deleteCols(ctx) },
      { label: t("Xoá nội dung cột"), disabled: ro, onClick: () => grid.clear("contents") },
      { label: t("Di chuyển cột sang trái"), disabled: ro || p.c1 === 1, onClick: () => grid.moveLines("cols", p.c1 - 1) },
      { label: t("Di chuyển cột sang phải"), disabled: ro, onClick: () => grid.moveLines("cols", p.c2 + 2) },
      "sep",
      { label: cols > 1 ? t("Ẩn các cột") : t("Ẩn cột"), icon: <EyeOff size={15} />, disabled: ro, onClick: () => cmd.hideCols(ctx, true) },
      { label: t("Hiện cột bị ẩn"), icon: <Eye size={15} />, disabled: ro || !cmd.hasHidden(ctx, "cols"), onClick: () => cmd.hideCols(ctx, false) },
      { label: t("Đổi chiều rộng cột…"), disabled: ro, onClick: () => ui.dialog({ kind: "colWidth" }) },
      { label: t("Vừa với nội dung"), disabled: ro, onClick: () => grid.autoFit("col", [[p.c1, p.c2]]) },
      "sep",
      ...sortItems(ctx)
        .slice(0, 2)
        .map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
      { label: t("Cố định đến cột {}", colName(p.c2)), disabled: ro, onClick: () => cmd.freeze(ctx, null, p.c2) },
    ];
  }
  return [
    ...clip,
    "sep",
    { label: rows > 1 ? t("Chèn {} hàng phía trên", rows) : t("Chèn hàng phía trên"), disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
    { label: cols > 1 ? t("Chèn {} cột bên trái", cols) : t("Chèn cột bên trái"), disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
    { label: rows > 1 ? t("Xoá hàng {}–{}", p.r1, p.r2) : t("Xoá hàng"), disabled: ro || rows > 100000, onClick: () => cmd.deleteRows(ctx) },
    { label: cols > 1 ? t("Xoá các cột") : t("Xoá cột"), disabled: ro || cols > 5000, onClick: () => cmd.deleteCols(ctx) },
    { label: t("Xoá nội dung"), hint: t("Delete"), disabled: ro, onClick: () => grid.clear("contents") },
    "sep",
    ...sortItems(ctx)
      .slice(0, 2)
      .map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
    "sep",
    { label: t("Chèn liên kết"), icon: <Link size={15} />, hint: `${K}K`, disabled: ro, onClick: () => ui.dialog({ kind: "link" }) },
    { label: t("Nhận xét"), icon: <MessageSquarePlus size={15} />, disabled: !session.canComment, onClick: () => ui.comment() },
    { label: t("Xác thực dữ liệu…"), disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: t("Định dạng có điều kiện"), disabled: ro, onClick: () => ui.panel("cf") },
  ];
}

function insertCheckboxes(ctx: EditorCtx) {
  const { session, grid } = ctx;
  const rect = grid.usedRanges()[grid.sel.ranges.length - 1];
  const cells: [number, number, string][] = [];
  const r2 = Math.min(rect.r2, rect.r1 + 2000);
  const c2 = Math.min(rect.c2, rect.c1 + 50);
  const have = new Set((session.viewport(grid.sheet, rect.r1, rect.c1, r2, c2)?.cells ?? []).filter((c) => c[2] !== "").map((c) => c[0] * 20000 + c[1]));
  for (let r = rect.r1; r <= r2; r++) for (let c = rect.c1; c <= c2; c++) if (!have.has(r * 20000 + c)) cells.push([r, c, "FALSE"]);
  const ops: Op[] = [{ t: "extra", sheet: grid.sheet, kind: "validation", id: newId(), value: { rect: { ...rect, r2, c2 }, type: "checkbox", strict: true } }];
  if (cells.length) ops.push({ t: "input", sheet: grid.sheet, cells });
  session.apply(ops);
}

/** Keeps the first of each set of identical rows in the data around the selection. */
function removeDuplicates(ctx: EditorCtx) {
  const { session, grid, ui } = ctx;
  const rect = cmd.dataRegion(ctx);
  const text = session.range(grid.sheet, rect.r1, rect.c1, rect.r2, rect.c2, true).text ?? [];
  const seen = new Set<string>();
  const drop: number[] = [];
  for (let i = 0; i <= rect.r2 - rect.r1; i++) {
    const key = JSON.stringify((text[i] ?? []).map((v) => v.trim().toLowerCase()));
    if (seen.has(key)) drop.push(rect.r1 + i);
    else seen.add(key);
  }
  if (drop.length === 0) {
    ui.notice(t("Không có hàng trùng lặp."));
    return;
  }
  // From the bottom up, so the rows still to remove keep their numbers.
  const ops: Op[] = [];
  for (let i = drop.length - 1; i >= 0; ) {
    let j = i;
    while (j > 0 && drop[j - 1] === drop[j] - 1) j--;
    ops.push({ t: "deleteRows", sheet: grid.sheet, at: drop[j], n: i - j + 1 });
    i = j - 1;
  }
  if (session.apply(ops)) ui.notice(t("Đã xoá {} hàng trùng lặp.", drop.length));
}

function trimWhitespace(ctx: EditorCtx) {
  const { session, grid, ui } = ctx;
  const cells: [number, number, string][] = [];
  for (const rect of grid.usedRanges()) {
    const data = session.range(grid.sheet, rect.r1, rect.c1, rect.r2, rect.c2);
    data.values.forEach((row, i) =>
      row.forEach((v, j) => {
        if (typeof v !== "string" || data.formulas[cellName(rect.r1 + i, rect.c1 + j)]) return;
        const t = v.replace(/\s+/g, " ").trim();
        if (t !== v) cells.push([rect.r1 + i, rect.c1 + j, t]);
      }),
    );
  }
  if (cells.length === 0) {
    ui.notice(t("Không có ô nào cần cắt khoảng trắng."));
    return;
  }
  if (session.apply([{ t: "input", sheet: grid.sheet, cells }])) ui.notice(t("Đã cắt khoảng trắng ở {} ô.", cells.length));
}

/** Splits the text of the selected column at its separator, into it and the columns to the right. */
function splitColumns(ctx: EditorCtx) {
  const { session, grid, ui } = ctx;
  const rect = grid.usedRanges()[0];
  if (rect.c1 !== rect.c2) {
    ui.notice(t("Hãy chọn các ô trong một cột để tách."));
    return;
  }
  const data = session.range(grid.sheet, rect.r1, rect.c1, rect.r2, rect.c2);
  const texts = data.values.map((row, i) => (typeof row[0] === "string" && !data.formulas[cellName(rect.r1 + i, rect.c1)] ? row[0] : ""));
  // As Google does it: the first of these that the text uses, else spaces.
  const separator = [",", ";", "\t"].find((s) => texts.some((v) => v.includes(s))) ?? " ";
  const cells: [number, number, string][] = [];
  texts.forEach((text, i) => {
    const pieces = text.split(separator).map((p) => p.trim());
    if (pieces.length > 1) pieces.forEach((p, j) => cells.push([rect.r1 + i, rect.c1 + j, p]));
  });
  if (cells.length === 0) ui.notice(t("Không có văn bản nào để tách."));
  else session.apply([{ t: "input", sheet: grid.sheet, cells }]);
}
