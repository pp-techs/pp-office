import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import { ChevronDown, Menu as MenuIcon, Plus } from "lucide-react";
import { useState } from "react";
import * as cmd from "../commands";
import type { SheetInfo } from "../types";
import { anchorOf, ColorGrid, keepFocus, Menu, type Anchor, type MenuItem } from "./kit";
import type { EditorCtx } from "./editor";

export function SheetTabs({ ctx }: { ctx: EditorCtx }) {
  const { session, grid, ui } = ctx;
  const sheets = session.sheets();
  const shown = sheets.filter((s) => !s.hidden);
  const [menu, setMenu] = useState<{ sheet: SheetInfo; anchor: Anchor } | null>(null);
  const [all, setAll] = useState<Anchor | null>(null);
  const [renaming, setRenaming] = useState<number | null>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const ro = !session.canWrite;

  const rename = (sheet: SheetInfo, name: string) => {
    setRenaming(null);
    name = name.trim();
    if (name && name !== sheet.name) session.apply([{ t: "renameSheet", sheet: sheet.id, name }]);
    grid.focus();
  };

  const items = (s: SheetInfo): MenuItem[] => {
    const pos = shown.findIndex((x) => x.id === s.id);
    return [
      { label: t("Xoá"), danger: true, disabled: ro || shown.length <= 1, onClick: () => ui.confirm(t("Xoá trang tính “{}”? Thao tác này không hoàn tác được.", s.name), () => session.apply([{ t: "deleteSheet", sheet: s.id }])) },
      { label: t("Nhân bản"), disabled: ro, onClick: () => cmd.duplicateSheet(ctx, s.id) },
      { label: t("Đổi tên"), disabled: ro, onClick: () => setRenaming(s.id) },
      {
        label: t("Đổi màu"),
        disabled: ro,
        render: (close) => (
          <ColorGrid
            value={s.color}
            onPick={(c) => {
              session.apply([{ t: "sheetColor", sheet: s.id, color: c }]);
              close();
            }}
          />
        ),
      },
      "sep",
      { label: t("Ẩn trang tính"), disabled: ro || shown.length <= 1, onClick: () => session.apply([{ t: "hideSheet", sheet: s.id, hidden: true }]) },
      { label: t("Di chuyển sang trái"), disabled: ro || pos <= 0, onClick: () => session.apply([{ t: "moveSheet", sheet: s.id, to: shown[pos - 1].index }]) },
      { label: t("Di chuyển sang phải"), disabled: ro || pos >= shown.length - 1, onClick: () => session.apply([{ t: "moveSheet", sheet: s.id, to: shown[pos + 1].index }]) },
    ];
  };

  return (
    <div className="tabs">
      <Button variant="ghost" size="icon" className="icon-btn" title={t("Thêm trang tính")} aria-label={t("Thêm trang tính")} disabled={ro} onMouseDown={keepFocus} onClick={() => cmd.addSheet(ctx)}>
        <Plus size={18} />
      </Button>
      <Button variant="ghost" size="icon" className="icon-btn" title={t("Tất cả trang tính")} aria-label={t("Tất cả trang tính")} onMouseDown={keepFocus} onClick={(e) => setAll(anchorOf(e.currentTarget))}>
        <MenuIcon size={16} />
      </Button>
      <div className="tabs-list" role="tablist">
        {shown.map((s) => {
          const active = s.id === grid.sheet;
          return (
            <div
              key={s.id}
              role="tab"
              aria-selected={active}
              className={`tab${active ? " active" : ""}${over === s.id && dragging !== s.id ? " over" : ""}`}
              draggable={!ro && renaming !== s.id}
              onDragStart={(e) => {
                setDragging(s.id);
                e.dataTransfer.effectAllowed = "move";
              }}
              onDragOver={(e) => {
                if (dragging == null) return;
                e.preventDefault();
                setOver(s.id);
              }}
              onDragEnd={() => {
                setDragging(null);
                setOver(null);
              }}
              onDrop={(e) => {
                e.preventDefault();
                if (dragging != null && dragging !== s.id) session.apply([{ t: "moveSheet", sheet: dragging, to: s.index }]);
                setDragging(null);
                setOver(null);
              }}
              onMouseDown={(e) => {
                if (renaming === s.id) return;
                if (e.button === 0) {
                  grid.setSheet(s.id);
                  grid.focus();
                }
              }}
              onDoubleClick={() => !ro && setRenaming(s.id)}
              onContextMenu={(e) => {
                e.preventDefault();
                grid.setSheet(s.id);
                setMenu({ sheet: s, anchor: { x: e.clientX, y: e.clientY } });
              }}
            >
              {s.color && <i className="tab-color" style={{ background: s.color }} />}
              {renaming === s.id ? (
                <input
                  autoFocus
                  defaultValue={s.name}
                  className="tab-rename"
                  onFocus={(e) => e.target.select()}
                  onBlur={(e) => rename(s, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") rename(s, e.currentTarget.value);
                    if (e.key === "Escape") {
                      setRenaming(null);
                      grid.focus();
                    }
                    e.stopPropagation();
                  }}
                />
              ) : (
                <span>{s.name}</span>
              )}
              {active && renaming !== s.id && (
                <button
                  type="button"
                  className="tab-more"
                  aria-label={t("Tuỳ chọn cho {}", s.name)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                  }}
                  onClick={(e) => setMenu({ sheet: s, anchor: anchorOf(e.currentTarget.parentElement!) })}
                >
                  <ChevronDown size={13} />
                </button>
              )}
            </div>
          );
        })}
      </div>
      {menu && (
        <Menu anchor={menu.anchor} items={items(menu.sheet)} onClose={() => setMenu(null)} />
      )}
      {all && (
        <Menu
          anchor={all}
            onClose={() => setAll(null)}
            items={sheets.map((s) => ({
              label: s.hidden ? t("{} (đang ẩn)", s.name) : s.name,
              checked: s.id === grid.sheet,
              onClick: () => {
                if (s.hidden) session.apply([{ t: "hideSheet", sheet: s.id, hidden: false }]);
                grid.setSheet(s.id);
                grid.focus();
              },
            }))}
        />
      )}
    </div>
  );
}
