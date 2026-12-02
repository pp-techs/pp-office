// The menu bar and the right-click menus.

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
} from "lucide-react";
import * as cmd from "../commands";
import { api, newId } from "../sync";
import { cellName, colName, MAX_COL, MAX_ROW, type Op } from "../types";
import { exportUrl, type EditorCtx } from "./Editor";
import type { MenuItem } from "./kit";
import { FUNCTIONS, ZOOMS } from "./Toolbar";

const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
const K = isMac ? "⌘" : "Ctrl+";

function download(url: string) {
  const a = document.createElement("a");
  a.href = url;
  a.download = "";
  document.body.appendChild(a);
  a.click();
  a.remove();
}

/** Lets the person pick an .xlsx file and opens it as a new workbook. */
export function importXlsx(onDone: (id: string) => void, onError: (text: string) => void) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      const made = await api<{ id: string }>("/docs/import", { method: "POST", headers: { "content-type": "application/octet-stream" }, body: file }, { name: file.name });
      onDone(made.id);
    } catch (e) {
      onError(`Không nhập được tệp: ${(e as Error).message}`);
    }
  };
  input.click();
}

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
    { label: "Sắp xếp dải ô A → Z", icon: <ArrowDownAZ size={15} />, onClick: () => run(false) },
    { label: "Sắp xếp dải ô Z → A", icon: <ArrowUpZA size={15} />, onClick: () => run(true) },
    { label: "Sắp xếp nâng cao…", onClick: () => ctx.ui.dialog({ kind: "sort" }) },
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

  const file: MenuItem[] = [
    {
      label: "Bảng tính mới",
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
    { label: "Nhập tệp .xlsx…", icon: <Upload size={15} />, onClick: () => importXlsx(ui.open, ui.notice) },
    {
      label: "Tạo bản sao",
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
    {
      label: "Tải xuống",
      icon: <Download size={15} />,
      children: [
        { label: "Microsoft Excel (.xlsx)", onClick: () => download(exportUrl(session, "xlsx")) },
        { label: "CSV (trang tính hiện tại)", onClick: () => download(exportUrl(session, "csv", grid.sheet)) },
      ],
    },
    "sep",
    { label: "Lịch sử phiên bản", icon: <History size={15} />, disabled: session.frozen, onClick: () => ui.panel("history") },
    { label: "Đặt tên phiên bản hiện tại…", disabled: ro, onClick: () => ui.dialog({ kind: "nameVersion" }) },
    "sep",
    { label: "Về danh sách bảng tính", icon: <House size={15} />, onClick: ui.home },
  ];

  const edit: MenuItem[] = [
    { label: "Hoàn tác", icon: <Undo2 size={15} />, hint: `${K}Z`, disabled: ro || !session.wb.canUndo(), onClick: () => session.undo() },
    { label: "Làm lại", icon: <Redo2 size={15} />, hint: `${K}Y`, disabled: ro || !session.wb.canRedo(), onClick: () => session.redo() },
    "sep",
    { label: "Cắt", icon: <Scissors size={15} />, hint: `${K}X`, disabled: ro, onClick: () => ui.copy(true) },
    { label: "Sao chép", icon: <Copy size={15} />, hint: `${K}C`, onClick: () => ui.copy(false) },
    { label: "Dán", icon: <ClipboardPaste size={15} />, hint: `${K}V`, disabled: ro, onClick: () => void ui.paste(false) },
    { label: "Dán chỉ giá trị", hint: `${K}${isMac ? "⇧" : "Shift+"}V`, disabled: ro, onClick: () => void ui.paste(true) },
    "sep",
    { label: "Tìm và thay thế", icon: <Search size={15} />, hint: `${K}H`, onClick: () => ui.find(true) },
    "sep",
    {
      label: "Xoá",
      icon: <Trash2 size={15} />,
      disabled: ro,
      children: [
        { label: "Giá trị", hint: "Delete", onClick: () => grid.clear("contents") },
        { label: "Định dạng", hint: `${K}\\`, onClick: () => grid.clear("formats") },
        { label: "Tất cả", onClick: () => grid.clear("all") },
      ],
    },
    { label: rows > 1 ? `Xoá hàng ${p.r1}–${p.r2}` : `Xoá hàng ${p.r1}`, disabled: ro || p.r2 === MAX_ROW, onClick: () => cmd.deleteRows(ctx) },
    { label: cols > 1 ? `Xoá ${cols} cột` : "Xoá cột", disabled: ro || p.c2 === MAX_COL, onClick: () => cmd.deleteCols(ctx) },
  ];

  const view: MenuItem[] = [
    {
      label: "Cố định",
      children: [
        { label: "Không cố định hàng", checked: layout?.frozenRows === 0, onClick: () => cmd.freeze(ctx, 0, null) },
        { label: "1 hàng", checked: layout?.frozenRows === 1, onClick: () => cmd.freeze(ctx, 1, null) },
        { label: "2 hàng", checked: layout?.frozenRows === 2, onClick: () => cmd.freeze(ctx, 2, null) },
        { label: `Đến hàng ${grid.sel.ar}`, onClick: () => cmd.freeze(ctx, grid.sel.ar, null) },
        "sep",
        { label: "Không cố định cột", checked: layout?.frozenCols === 0, onClick: () => cmd.freeze(ctx, null, 0) },
        { label: "1 cột", checked: layout?.frozenCols === 1, onClick: () => cmd.freeze(ctx, null, 1) },
        { label: "2 cột", checked: layout?.frozenCols === 2, onClick: () => cmd.freeze(ctx, null, 2) },
        { label: `Đến cột ${colName(grid.sel.ac)}`, onClick: () => cmd.freeze(ctx, null, grid.sel.ac) },
      ],
    },
    { label: "Đường lưới", checked: layout?.gridlines ?? true, disabled: ro, onClick: () => session.apply([{ t: "gridlines", sheet: grid.sheet, show: !(layout?.gridlines ?? true) }]) },
    "sep",
    { label: "Thu phóng", children: ZOOMS.map((z) => ({ label: `${z}%`, checked: Math.round(grid.zoom * 100) === z, onClick: () => ui.zoom(z / 100) })) },
  ];

  const insert: MenuItem[] = [
    { label: rows > 1 ? `${rows} hàng phía trên` : "Hàng phía trên", disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
    { label: rows > 1 ? `${rows} hàng phía dưới` : "Hàng phía dưới", disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "below") },
    { label: cols > 1 ? `${cols} cột bên trái` : "Cột bên trái", disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
    { label: cols > 1 ? `${cols} cột bên phải` : "Cột bên phải", disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "right") },
    { label: "Trang tính mới", disabled: ro, onClick: () => cmd.addSheet(ctx) },
    "sep",
    { label: "Biểu đồ", icon: <ChartColumn size={15} />, disabled: ro, onClick: () => ui.dialog({ kind: "chart" }) },
    { label: "Hình ảnh…", icon: <ImageIcon size={15} />, disabled: ro, onClick: () => ui.insertImage() },
    { label: "Liên kết", icon: <Link size={15} />, hint: `${K}K`, disabled: ro, onClick: () => ui.dialog({ kind: "link" }) },
    { label: "Nhận xét", icon: <MessageSquarePlus size={15} />, disabled: ro, onClick: () => ui.comment() },
    "sep",
    { label: "Hộp kiểm", icon: <ListChecks size={15} />, disabled: ro, onClick: () => insertCheckboxes(ctx) },
    { label: "Danh sách thả xuống…", disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: "Hàm", children: FUNCTIONS.map((f) => ({ label: f, onClick: () => ui.formula(f) })) },
  ];

  const format: MenuItem[] = [
    {
      label: "Số",
      disabled: ro,
      children: [
        ...cmd.NUMBER_FORMATS.map((f): MenuItem => ({ label: f.label, hint: f.sample, checked: (cell.numFmt ?? "general").toLowerCase() === f.fmt.toLowerCase(), onClick: () => cmd.setStyle(ctx, "num_fmt", f.fmt) })),
        "sep",
        { label: "Tuỳ chỉnh…", onClick: () => ui.dialog({ kind: "numfmt" }) },
      ],
    },
    {
      label: "Văn bản",
      disabled: ro,
      children: [
        { label: "Đậm", hint: `${K}B`, checked: !!st.b, onClick: () => cmd.toggle(ctx, "b") },
        { label: "Nghiêng", hint: `${K}I`, checked: !!st.i, onClick: () => cmd.toggle(ctx, "i") },
        { label: "Gạch chân", hint: `${K}U`, checked: !!st.u, onClick: () => cmd.toggle(ctx, "u") },
        { label: "Gạch ngang", checked: !!st.st, onClick: () => cmd.toggle(ctx, "st") },
      ],
    },
    {
      label: "Căn chỉnh",
      disabled: ro,
      children: [
        { label: "Trái", checked: st.ha === "l", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "left") },
        { label: "Giữa", checked: st.ha === "c", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "center") },
        { label: "Phải", checked: st.ha === "r", onClick: () => cmd.setStyle(ctx, "alignment.horizontal", "right") },
        "sep",
        { label: "Trên", checked: st.va === "t", onClick: () => cmd.setStyle(ctx, "alignment.vertical", "top") },
        { label: "Giữa (dọc)", checked: st.va === "m", onClick: () => cmd.setStyle(ctx, "alignment.vertical", "center") },
        { label: "Dưới", checked: !st.va, onClick: () => cmd.setStyle(ctx, "alignment.vertical", "bottom") },
      ],
    },
    { label: "Xuống dòng tự động", checked: !!st.wr, disabled: ro, onClick: () => ui.wrap(!st.wr) },
    {
      label: "Gộp ô",
      disabled: ro,
      children: [
        { label: "Gộp tất cả", onClick: () => cmd.merge(ctx, "all") },
        { label: "Gộp theo hàng", onClick: () => cmd.merge(ctx, "across") },
        { label: "Gộp theo cột", onClick: () => cmd.merge(ctx, "down") },
        { label: "Huỷ gộp", onClick: () => cmd.merge(ctx, "unmerge") },
      ],
    },
    "sep",
    { label: "Định dạng có điều kiện", icon: <Palette size={15} />, disabled: ro, onClick: () => ui.panel("cf") },
    "sep",
    { label: "Xoá định dạng", hint: `${K}\\`, disabled: ro, onClick: () => grid.clear("formats") },
  ];

  const data: MenuItem[] = [
    ...sortItems(ctx).map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
    "sep",
    { label: filter ? "Xoá bộ lọc" : "Tạo bộ lọc", icon: <ListFilter size={15} />, disabled: ro, onClick: () => cmd.toggleFilter(ctx) },
    "sep",
    { label: "Xác thực dữ liệu…", icon: <ListChecks size={15} />, disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: "Dải ô được đặt tên…", icon: <Tag size={15} />, onClick: () => ui.dialog({ kind: "names" }) },
    "sep",
    { label: "Xoá các hàng trùng lặp", disabled: ro, onClick: () => removeDuplicates(ctx) },
    { label: "Cắt khoảng trắng thừa", disabled: ro, onClick: () => trimWhitespace(ctx) },
  ];

  const help: MenuItem[] = [{ label: "Phím tắt", icon: <Keyboard size={15} />, hint: `${K}/`, onClick: () => ui.dialog({ kind: "shortcuts" }) }];

  return [
    { label: "Tệp", items: file },
    { label: "Chỉnh sửa", items: edit },
    { label: "Xem", items: view },
    { label: "Chèn", items: insert },
    { label: "Định dạng", items: format },
    { label: "Dữ liệu", items: data },
    { label: "Trợ giúp", items: help },
  ];
}

export function contextItems(ctx: EditorCtx, kind: "cell" | "row" | "col"): MenuItem[] {
  const { session, grid, ui } = ctx;
  const ro = !session.canWrite;
  const p = grid.primary();
  const rows = p.r2 - p.r1 + 1;
  const cols = p.c2 - p.c1 + 1;
  const clip: MenuItem[] = [
    { label: "Cắt", icon: <Scissors size={15} />, hint: `${K}X`, disabled: ro, onClick: () => ui.copy(true) },
    { label: "Sao chép", icon: <Copy size={15} />, hint: `${K}C`, onClick: () => ui.copy(false) },
    { label: "Dán", icon: <ClipboardPaste size={15} />, hint: `${K}V`, disabled: ro, onClick: () => void ui.paste(false) },
    { label: "Dán chỉ giá trị", disabled: ro, onClick: () => void ui.paste(true) },
  ];
  if (kind === "row") {
    return [
      ...clip,
      "sep",
      { label: rows > 1 ? `Chèn ${rows} hàng phía trên` : "Chèn 1 hàng phía trên", disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
      { label: rows > 1 ? `Chèn ${rows} hàng phía dưới` : "Chèn 1 hàng phía dưới", disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "below") },
      { label: rows > 1 ? `Xoá hàng ${p.r1}–${p.r2}` : "Xoá hàng", danger: true, disabled: ro, onClick: () => cmd.deleteRows(ctx) },
      { label: "Xoá nội dung hàng", disabled: ro, onClick: () => grid.clear("contents") },
      "sep",
      { label: rows > 1 ? "Ẩn các hàng" : "Ẩn hàng", icon: <EyeOff size={15} />, disabled: ro, onClick: () => cmd.hideRows(ctx, true) },
      { label: "Hiện hàng bị ẩn", icon: <Eye size={15} />, disabled: ro || !cmd.hasHidden(ctx, "rows"), onClick: () => cmd.hideRows(ctx, false) },
      { label: "Đổi chiều cao hàng…", disabled: ro, onClick: () => ui.dialog({ kind: "rowHeight" }) },
      { label: "Vừa với nội dung", disabled: ro, onClick: () => grid.autoFit("row", [[p.r1, Math.min(p.r2, p.r1 + 5000)]]) },
      "sep",
      { label: `Cố định đến hàng ${p.r2}`, disabled: ro, onClick: () => cmd.freeze(ctx, p.r2, null) },
    ];
  }
  if (kind === "col") {
    return [
      ...clip,
      "sep",
      { label: cols > 1 ? `Chèn ${cols} cột bên trái` : "Chèn 1 cột bên trái", disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
      { label: cols > 1 ? `Chèn ${cols} cột bên phải` : "Chèn 1 cột bên phải", disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "right") },
      { label: cols > 1 ? "Xoá các cột" : "Xoá cột", danger: true, disabled: ro, onClick: () => cmd.deleteCols(ctx) },
      { label: "Xoá nội dung cột", disabled: ro, onClick: () => grid.clear("contents") },
      "sep",
      { label: cols > 1 ? "Ẩn các cột" : "Ẩn cột", icon: <EyeOff size={15} />, disabled: ro, onClick: () => cmd.hideCols(ctx, true) },
      { label: "Hiện cột bị ẩn", icon: <Eye size={15} />, disabled: ro || !cmd.hasHidden(ctx, "cols"), onClick: () => cmd.hideCols(ctx, false) },
      { label: "Đổi chiều rộng cột…", disabled: ro, onClick: () => ui.dialog({ kind: "colWidth" }) },
      { label: "Vừa với nội dung", disabled: ro, onClick: () => grid.autoFit("col", [[p.c1, p.c2]]) },
      "sep",
      ...sortItems(ctx)
        .slice(0, 2)
        .map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
      { label: `Cố định đến cột ${colName(p.c2)}`, disabled: ro, onClick: () => cmd.freeze(ctx, null, p.c2) },
    ];
  }
  return [
    ...clip,
    "sep",
    { label: rows > 1 ? `Chèn ${rows} hàng phía trên` : "Chèn hàng phía trên", disabled: ro || rows > 1000, onClick: () => cmd.insertRows(ctx, "above") },
    { label: cols > 1 ? `Chèn ${cols} cột bên trái` : "Chèn cột bên trái", disabled: ro || cols > 500, onClick: () => cmd.insertCols(ctx, "left") },
    { label: rows > 1 ? `Xoá hàng ${p.r1}–${p.r2}` : "Xoá hàng", disabled: ro || rows > 100000, onClick: () => cmd.deleteRows(ctx) },
    { label: cols > 1 ? "Xoá các cột" : "Xoá cột", disabled: ro || cols > 5000, onClick: () => cmd.deleteCols(ctx) },
    { label: "Xoá nội dung", hint: "Delete", disabled: ro, onClick: () => grid.clear("contents") },
    "sep",
    ...sortItems(ctx)
      .slice(0, 2)
      .map((i) => (i === "sep" ? i : { ...i, disabled: ro })),
    "sep",
    { label: "Chèn liên kết", icon: <Link size={15} />, hint: `${K}K`, disabled: ro, onClick: () => ui.dialog({ kind: "link" }) },
    { label: "Nhận xét", icon: <MessageSquarePlus size={15} />, disabled: ro, onClick: () => ui.comment() },
    { label: "Xác thực dữ liệu…", disabled: ro, onClick: () => ui.dialog({ kind: "validation" }) },
    { label: "Định dạng có điều kiện", disabled: ro, onClick: () => ui.panel("cf") },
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
    ui.notice("Không có hàng trùng lặp.");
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
  if (session.apply(ops)) ui.notice(`Đã xoá ${drop.length} hàng trùng lặp.`);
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
    ui.notice("Không có ô nào cần cắt khoảng trắng.");
    return;
  }
  if (session.apply([{ t: "input", sheet: grid.sheet, cells }])) ui.notice(`Đã cắt khoảng trắng ở ${cells.length} ô.`);
}
