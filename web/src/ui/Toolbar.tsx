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
import type { EditorCtx } from "./Editor";

export const FONTS = ["Inter", "Arial", "Helvetica", "Times New Roman", "Georgia", "Courier New", "Roboto Mono", "Verdana", "Tahoma", "Trebuchet MS"];
const SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];
export const ZOOMS = [50, 75, 90, 100, 125, 150, 200];
export const FUNCTIONS = ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"];

const BORDER_KINDS: [string, string, string][] = [
  ["All", "Tất cả đường viền", "M2 2h12v12H2zM8 2v12M2 8h12"],
  ["Inner", "Viền trong", "M8 2v12M2 8h12"],
  ["Outer", "Viền ngoài", "M2 2h12v12H2z"],
  ["CenterH", "Viền ngang giữa", "M2 8h12"],
  ["CenterV", "Viền dọc giữa", "M8 2v12"],
  ["Top", "Viền trên", "M2 2h12"],
  ["Bottom", "Viền dưới", "M2 14h12"],
  ["Left", "Viền trái", "M2 2v12"],
  ["Right", "Viền phải", "M14 2v12"],
  ["None", "Xoá đường viền", ""],
];

const BORDER_STYLES: [string, string][] = [
  ["thin", "Mảnh"],
  ["medium", "Vừa"],
  ["thick", "Dày"],
  ["dotted", "Chấm"],
  ["mediumdashed", "Gạch"],
  ["double", "Đôi"],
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
          Kiểu
          <select value={style} onChange={(e) => setStyle(e.target.value)}>
            {BORDER_STYLES.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
        </label>
        <label>
          Màu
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
  formatItems.push("sep", { label: "Định dạng số tuỳ chỉnh…", onClick: () => ui.dialog({ kind: "numfmt" }) });

  return (
    <Bar label="Thanh công cụ">
      <ToolGroup rank={0}>
        <Btn icon={<Undo2 size={16} />} title="Hoàn tác (Ctrl+Z)" onClick={() => session.undo()} disabled={ro || !session.wb.canUndo()} />
        <Btn icon={<Redo2 size={16} />} title="Làm lại (Ctrl+Y)" onClick={() => session.redo()} disabled={ro || !session.wb.canRedo()} />
        <Btn icon={<Paintbrush size={16} />} title="Sao chép định dạng" onClick={() => ui.paintFormat()} active={ui.painting} disabled={ro} />
        <Btn icon={<RemoveFormatting size={16} />} title="Xoá định dạng (Ctrl+\)" onClick={() => grid.clear("formats")} disabled={ro} />
        <Drop
          className="wide"
          title="Thu phóng"
          label={
            <>
              {Math.round(grid.zoom * 100)}% <ChevronDown size={12} />
            </>
          }
          items={ZOOMS.map((z) => ({ label: `${z}%`, checked: Math.round(grid.zoom * 100) === z, onClick: () => ui.zoom(z / 100) }))}
        />
      </ToolGroup>
      <ToolGroup rank={5}>
        <Btn icon={<span className="tb-text">₫</span>} title="Định dạng tiền tệ" onClick={() => cmd.setStyle(ctx, "num_fmt", '#,##0 "₫"')} disabled={ro} />
        <Btn icon={<Percent size={15} />} title="Định dạng phần trăm" onClick={() => cmd.setStyle(ctx, "num_fmt", "0.00%")} disabled={ro} />
        <Btn icon={<DecimalsArrowLeft size={16} />} title="Giảm số chữ số thập phân" onClick={() => cmd.changeDecimals(ctx, -1)} disabled={ro} />
        <Btn icon={<DecimalsArrowRight size={16} />} title="Tăng số chữ số thập phân" onClick={() => cmd.changeDecimals(ctx, 1)} disabled={ro} />
        <Drop
          className="wide"
          title="Định dạng số"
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
          title="Phông chữ"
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
        <Btn icon={<Minus size={14} />} title="Giảm cỡ chữ" onClick={() => cmd.setStyle(ctx, "font.size", String(Math.max(6, size - 1)))} disabled={ro} />
        <Drop className="size" title="Cỡ chữ" disabled={ro} label={<>{size}</>} items={SIZES.map((s) => ({ label: String(s), checked: s === size, onClick: () => cmd.setStyle(ctx, "font.size", String(s)) }))} />
        <Btn icon={<Plus size={14} />} title="Tăng cỡ chữ" onClick={() => cmd.setStyle(ctx, "font.size", String(Math.min(96, size + 1)))} disabled={ro} />
      </ToolGroup>
      <ToolGroup rank={1}>
        <Btn icon={<Bold size={16} />} title="Đậm (Ctrl+B)" onClick={() => cmd.toggle(ctx, "b")} active={!!st.b} disabled={ro} />
        <Btn icon={<Italic size={16} />} title="Nghiêng (Ctrl+I)" onClick={() => cmd.toggle(ctx, "i")} active={!!st.i} disabled={ro} />
        <Btn icon={<Underline size={16} />} title="Gạch chân (Ctrl+U)" onClick={() => cmd.toggle(ctx, "u")} active={!!st.u} disabled={ro} />
        <Btn icon={<Strikethrough size={16} />} title="Gạch ngang (Ctrl+Shift+X)" onClick={() => cmd.toggle(ctx, "st")} active={!!st.st} disabled={ro} />
        <Drop
          title="Màu chữ"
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
              noneLabel="Mặc định"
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
          title="Màu nền"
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
        <Drop title="Đường viền" disabled={ro} label={<Grid2x2 size={16} />}>
          {(close) => <BorderMenu ctx={ctx} close={close} />}
        </Drop>
        <Drop
          title="Gộp ô"
          disabled={ro}
          className={hasMerge ? "on" : ""}
          label={
            <>
              <TableCellsMerge size={16} /> <ChevronDown size={12} />
            </>
          }
          items={[
            { label: "Gộp tất cả", onClick: () => cmd.merge(ctx, "all") },
            { label: "Gộp theo hàng", onClick: () => cmd.merge(ctx, "across") },
            { label: "Gộp theo cột", onClick: () => cmd.merge(ctx, "down") },
            "sep",
            { label: "Huỷ gộp", disabled: !hasMerge, onClick: () => cmd.merge(ctx, "unmerge") },
          ]}
        />
      </ToolGroup>
      <ToolGroup rank={4}>
        <Drop
          title="Căn ngang"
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
                  ["left", "Trái", <AlignLeft size={16} />, "l"],
                  ["center", "Giữa", <AlignCenter size={16} />, "c"],
                  ["right", "Phải", <AlignRight size={16} />, "r"],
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
          title="Căn dọc"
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
                  ["top", "Trên", <AlignVerticalJustifyStart size={16} />, "t"],
                  ["center", "Giữa", <AlignVerticalJustifyCenter size={16} />, "m"],
                  ["bottom", "Dưới", <AlignVerticalJustifyEnd size={16} />, undefined],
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
        <Btn icon={<WrapText size={16} />} title="Xuống dòng tự động" onClick={() => ui.wrap(!st.wr)} active={!!st.wr} disabled={ro} />
      </ToolGroup>
      <ToolGroup rank={6}>
        <Btn icon={<Link size={16} />} title="Chèn liên kết (Ctrl+K)" onClick={() => ui.dialog({ kind: "link" })} disabled={ro} />
        <Btn icon={<MessageSquarePlus size={16} />} title="Thêm nhận xét (Ctrl+Alt+M)" onClick={() => ui.comment()} disabled={!session.canComment} />
        <Btn icon={<ChartColumn size={16} />} title="Chèn biểu đồ" onClick={() => ui.dialog({ kind: "chart" })} disabled={ro} />
        <Btn icon={<ListFilter size={16} />} title={filter ? "Xoá bộ lọc" : "Tạo bộ lọc"} onClick={() => cmd.toggleFilter(ctx)} active={!!filter} disabled={ro} />
        <Drop
          title="Hàm"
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
