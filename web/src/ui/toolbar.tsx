import { t } from "../i18n";
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  AlignVerticalJustifyCenter,
  AlignVerticalJustifyEnd,
  AlignVerticalJustifyStart,
  Baseline,
  Bold,
  ChartColumn,
  ChevronDown,
  DecimalsArrowLeft,
  DecimalsArrowRight,
  Grid2x2,
  Italic,
  Link,
  ListFilter,
  MessageSquarePlus,
  Minus,
  PaintBucket,
  Paintbrush,
  Percent,
  Plus,
  Redo2,
  RemoveFormatting,
  Sigma,
  Strikethrough,
  TableCellsMerge,
  Underline,
  Undo2,
  WrapText,
} from "lucide-react";
import { useState } from "react";
import * as cmd from "../commands";
import { Btn, ColorGrid, Drop, keepFocus, ToolGroup, Toolbar as Bar, type MenuItem } from "./kit";
import type { EditorCtx } from "./editor";

export const FONTS = ["Inter", "Arial", "Helvetica", "Times New Roman", "Georgia", "Courier New", "Roboto Mono", "Verdana", "Tahoma", "Trebuchet MS"];
const SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];
export const ZOOMS = [50, 75, 90, 100, 125, 150, 200];
export const FUNCTIONS = ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"];

const BORDER_KINDS: [string, string, string][] = [
  ["All", t("Tất cả đường viền"), "M2 2h12v12H2zM8 2v12M2 8h12"],
  ["Inner", t("Viền trong"), "M8 2v12M2 8h12"],
  ["Outer", t("Viền ngoài"), "M2 2h12v12H2z"],
  ["CenterH", t("Viền ngang giữa"), "M2 8h12"],
  ["CenterV", t("Viền dọc giữa"), "M8 2v12"],
  ["Top", t("Viền trên"), "M2 2h12"],
  ["Bottom", t("Viền dưới"), "M2 14h12"],
  ["Left", t("Viền trái"), "M2 2v12"],
  ["Right", t("Viền phải"), "M14 2v12"],
  ["None", t("Xoá đường viền"), ""],
];

const BORDER_STYLES: [string, string][] = [
  ["thin", t("Mảnh")],
  ["medium", t("Vừa")],
  ["thick", t("Dày")],
  ["dotted", t("Chấm")],
  ["mediumdashed", t("Gạch")],
  ["double", t("Đôi")],
];

function BorderMenu({ ctx, close }: { ctx: EditorCtx; close: () => void }) {
  const [style, setStyle] = useState("thin");
  const [color, setColor] = useState("#000000");
  return (
    <div className="border-menu">
      <div className="border-kinds">
        {BORDER_KINDS.map(([kind, title, path]) => (
          <button
            key={kind}
            type="button"
            className="tb-btn"
            title={title}
            aria-label={title}
            onMouseDown={keepFocus}
            onClick={() => {
              cmd.setBorder(ctx, kind, style, color);
              close();
            }}
          >
            <svg width="18" height="18" viewBox="0 0 16 16" fill="none">
              <path d="M2 2h12v12H2zM8 2v12M2 8h12" stroke="#c4c7cc" strokeWidth="1" strokeDasharray="1.5 1.5" />
              {path && <path d={path} stroke="#1f1f1f" strokeWidth="1.6" />}
            </svg>
          </button>
        ))}
      </div>
      <div className="border-opts">
        <label>
          {t("Kiểu")}
          <select value={style} onChange={(e) => setStyle(e.target.value)}>
            {BORDER_STYLES.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t("Màu")}
          <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
        </label>
      </div>
    </div>
  );
}

export function Toolbar({ ctx }: { ctx: EditorCtx }) {
  const { session, grid, ui } = ctx;
  const cell = cmd.activeStyle(ctx);
  const st = cell.style ?? {};
  const ro = !session.canWrite;
  const size = st.sz ?? 12;
  const font = st.fn ?? "Inter";
  const hasMerge = cmd.selectionHasMerge(ctx);
  const filter = cmd.filterOf(ctx);
  const hAlign = st.ha ?? "";

  const formatItems: MenuItem[] = cmd.NUMBER_FORMATS.map((f) => ({
    label: f.label,
    hint: f.sample,
    checked: (cell.numFmt ?? "general").toLowerCase() === f.fmt.toLowerCase(),
    onClick: () => cmd.setStyle(ctx, "num_fmt", f.fmt),
  }));
  formatItems.push("sep", { label: t("Định dạng số tuỳ chỉnh…"), onClick: () => ui.dialog({ kind: "numfmt" }) });

  return (
    <Bar label={t("Thanh công cụ")}>
      <ToolGroup rank={0}>
        <Btn icon={<Undo2 size={16} />} title={t("Hoàn tác (Ctrl+Z)")} onClick={() => session.undo()} disabled={ro || !session.wb.canUndo()} />
        <Btn icon={<Redo2 size={16} />} title={t("Làm lại (Ctrl+Y)")} onClick={() => session.redo()} disabled={ro || !session.wb.canRedo()} />
        <Btn icon={<Paintbrush size={16} />} title={t("Sao chép định dạng")} onClick={() => ui.paintFormat()} active={ui.painting} disabled={ro} />
        <Btn icon={<RemoveFormatting size={16} />} title={t("Xoá định dạng (Ctrl+\\)")} onClick={() => grid.clear("formats")} disabled={ro} />
        <Drop
          className="wide"
          title={t("Thu phóng")}
          label={
            <>
              {Math.round(grid.zoom * 100)}% <ChevronDown size={12} />
            </>
          }
          items={ZOOMS.map((z) => ({ label: `${z}%`, checked: Math.round(grid.zoom * 100) === z, onClick: () => ui.zoom(z / 100) }))}
        />
      </ToolGroup>
      <ToolGroup rank={5}>
        <Btn icon={<span className="tb-text">₫</span>} title={t("Định dạng tiền tệ")} onClick={() => cmd.setStyle(ctx, "num_fmt", '#,##0 "₫"')} disabled={ro} />
        <Btn icon={<Percent size={15} />} title={t("Định dạng phần trăm")} onClick={() => cmd.setStyle(ctx, "num_fmt", "0.00%")} disabled={ro} />
        <Btn icon={<DecimalsArrowLeft size={16} />} title={t("Giảm số chữ số thập phân")} onClick={() => cmd.changeDecimals(ctx, -1)} disabled={ro} />
        <Btn icon={<DecimalsArrowRight size={16} />} title={t("Tăng số chữ số thập phân")} onClick={() => cmd.changeDecimals(ctx, 1)} disabled={ro} />
        <Drop
          className="wide"
          title={t("Định dạng số")}
          disabled={ro}
          label={
            <>
              123 <ChevronDown size={12} />
            </>
          }
          items={formatItems}
        />
      </ToolGroup>
      <ToolGroup rank={2}>
        <Drop
          className="wide font"
          title={t("Phông chữ")}
          disabled={ro}
          label={
            <>
              <span className="tb-ellipsis">{font}</span> <ChevronDown size={12} />
            </>
          }
          items={FONTS.map((f) => ({ label: f, checked: f === font, onClick: () => cmd.setStyle(ctx, "font.name", f) }))}
        />
      </ToolGroup>
      <ToolGroup rank={2}>
        <Btn icon={<Minus size={14} />} title={t("Giảm cỡ chữ")} onClick={() => cmd.setStyle(ctx, "font.size", String(Math.max(6, size - 1)))} disabled={ro} />
        <Drop className="size" title={t("Cỡ chữ")} disabled={ro} label={<>{size}</>} items={SIZES.map((s) => ({ label: String(s), checked: s === size, onClick: () => cmd.setStyle(ctx, "font.size", String(s)) }))} />
        <Btn icon={<Plus size={14} />} title={t("Tăng cỡ chữ")} onClick={() => cmd.setStyle(ctx, "font.size", String(Math.min(96, size + 1)))} disabled={ro} />
      </ToolGroup>
      <ToolGroup rank={1}>
        <Btn icon={<Bold size={16} />} title={t("Đậm (Ctrl+B)")} onClick={() => cmd.toggle(ctx, "b")} active={!!st.b} disabled={ro} />
        <Btn icon={<Italic size={16} />} title={t("Nghiêng (Ctrl+I)")} onClick={() => cmd.toggle(ctx, "i")} active={!!st.i} disabled={ro} />
        <Btn icon={<Underline size={16} />} title={t("Gạch chân (Ctrl+U)")} onClick={() => cmd.toggle(ctx, "u")} active={!!st.u} disabled={ro} />
        <Btn icon={<Strikethrough size={16} />} title={t("Gạch ngang (Ctrl+Shift+X)")} onClick={() => cmd.toggle(ctx, "st")} active={!!st.st} disabled={ro} />
        <Drop
          title={t("Màu chữ")}
          disabled={ro}
          label={
            <span className="tb-color">
              <Baseline size={16} />
              <i style={{ background: st.fc ?? "#000" }} />
            </span>
          }
        >
          {(close) => (
            <ColorGrid
              value={st.fc}
              noneLabel={t("Mặc định")}
              onPick={(c) => {
                cmd.setStyle(ctx, "font.color", c ?? "#000000");
                close();
              }}
            />
          )}
        </Drop>
      </ToolGroup>
      <ToolGroup rank={3}>
        <Drop
          title={t("Màu nền")}
          disabled={ro}
          label={
            <span className="tb-color">
              <PaintBucket size={16} />
              <i style={{ background: st.bg ?? "#fff" }} />
            </span>
          }
        >
          {(close) => (
            <ColorGrid
              value={st.bg}
              onPick={(c) => {
                cmd.setStyle(ctx, "fill.color", c ?? "");
                close();
              }}
            />
          )}
        </Drop>
        <Drop title={t("Đường viền")} disabled={ro} label={<Grid2x2 size={16} />}>
          {(close) => <BorderMenu ctx={ctx} close={close} />}
        </Drop>
        <Drop
          title={t("Gộp ô")}
          disabled={ro}
          className={hasMerge ? "on" : ""}
          label={
            <>
              <TableCellsMerge size={16} /> <ChevronDown size={12} />
            </>
          }
          items={[
            { label: t("Gộp tất cả"), onClick: () => cmd.merge(ctx, "all") },
            { label: t("Gộp theo hàng"), onClick: () => cmd.merge(ctx, "across") },
            { label: t("Gộp theo cột"), onClick: () => cmd.merge(ctx, "down") },
            "sep",
            { label: t("Huỷ gộp"), disabled: !hasMerge, onClick: () => cmd.merge(ctx, "unmerge") },
          ]}
        />
      </ToolGroup>
      <ToolGroup rank={4}>
        <Drop
          title={t("Căn ngang")}
          disabled={ro}
          label={
            <>
              {hAlign === "c" ? <AlignCenter size={16} /> : hAlign === "r" ? <AlignRight size={16} /> : <AlignLeft size={16} />} <ChevronDown size={12} />
            </>
          }
        >
          {(close) => (
            <div className="tb-row">
              {(
                [
                  ["left", t("Trái"), <AlignLeft size={16} />, "l"],
                  ["center", t("Giữa"), <AlignCenter size={16} />, "c"],
                  ["right", t("Phải"), <AlignRight size={16} />, "r"],
                ] as const
              ).map(([v, title, icon, k]) => (
                <Btn
                  key={v}
                  icon={icon}
                  title={title}
                  active={hAlign === k}
                  onClick={() => {
                    cmd.setStyle(ctx, "alignment.horizontal", hAlign === k ? "general" : v);
                    close();
                  }}
                />
              ))}
            </div>
          )}
        </Drop>
        <Drop
          title={t("Căn dọc")}
          disabled={ro}
          label={
            <>
              {st.va === "t" ? <AlignVerticalJustifyStart size={16} /> : st.va === "m" ? <AlignVerticalJustifyCenter size={16} /> : <AlignVerticalJustifyEnd size={16} />} <ChevronDown size={12} />
            </>
          }
        >
          {(close) => (
            <div className="tb-row">
              {(
                [
                  ["top", t("Trên"), <AlignVerticalJustifyStart size={16} />, "t"],
                  ["center", t("Giữa"), <AlignVerticalJustifyCenter size={16} />, "m"],
                  ["bottom", t("Dưới"), <AlignVerticalJustifyEnd size={16} />, undefined],
                ] as const
              ).map(([v, title, icon, k]) => (
                <Btn
                  key={v}
                  icon={icon}
                  title={title}
                  active={st.va === k}
                  onClick={() => {
                    cmd.setStyle(ctx, "alignment.vertical", v);
                    close();
                  }}
                />
              ))}
            </div>
          )}
        </Drop>
        <Btn icon={<WrapText size={16} />} title={t("Xuống dòng tự động")} onClick={() => ui.wrap(!st.wr)} active={!!st.wr} disabled={ro} />
      </ToolGroup>
      <ToolGroup rank={6}>
        <Btn icon={<Link size={16} />} title={t("Chèn liên kết (Ctrl+K)")} onClick={() => ui.dialog({ kind: "link" })} disabled={ro} />
        <Btn icon={<MessageSquarePlus size={16} />} title={t("Thêm nhận xét (Ctrl+Alt+M)")} onClick={() => ui.comment()} disabled={!session.canComment} />
        <Btn icon={<ChartColumn size={16} />} title={t("Chèn biểu đồ")} onClick={() => ui.dialog({ kind: "chart" })} disabled={ro} />
        <Btn icon={<ListFilter size={16} />} title={filter ? t("Xoá bộ lọc") : t("Tạo bộ lọc")} onClick={() => cmd.toggleFilter(ctx)} active={!!filter} disabled={ro} />
        <Drop
          title={t("Hàm")}
          disabled={ro}
          label={
            <>
              <Sigma size={16} /> <ChevronDown size={12} />
            </>
          }
          items={FUNCTIONS.map((f) => ({ label: f, onClick: () => ui.formula(f) }))}
        />
      </ToolGroup>
    </Bar>
  );
}
