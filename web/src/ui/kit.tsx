// Small building blocks: popovers, menus, dialogs, a colour picker.

import { t } from "../i18n";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Menubar, MenubarContent, MenubarMenu, MenubarTrigger } from "@/components/ui/menubar";
import { Popover as PopoverRoot, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Dialog as DialogRoot, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Check, EllipsisVertical, X } from "lucide-react";
import { Children, createContext, isValidElement, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactElement, type ReactNode } from "react";

/** Keeps the keyboard where it is (in the sheet) when a control is pressed. */
export const keepFocus = (e: React.MouseEvent) => e.preventDefault();

export interface Anchor {
  x: number;
  y: number;
  /** Width of what the popover hangs from: lets it line up on the right if needed. */
  w?: number;
  h?: number;
}

export function anchorOf(el: Element, side: "below" | "right" = "below"): Anchor {
  const b = el.getBoundingClientRect();
  return side === "below" ? { x: b.left, y: b.bottom + 2, w: b.width, h: b.height } : { x: b.right, y: b.top, w: b.width, h: b.height };
}

/** A point or box on the screen, as something to hang a popup from. */
const virtual = ({ x, y, w = 0, h = 0 }: Anchor, side: "below" | "right") => ({
  getBoundingClientRect: () => (side === "below" ? new DOMRect(x, y - h, w, h) : new DOMRect(x - w, y, w, h)),
});

export function Popover({
  anchor,
  onClose,
  children,
  className,
  side = "below",
  modal = true,
}: {
  anchor: Anchor;
  onClose: () => void;
  children: ReactNode;
  className?: string;
  side?: "below" | "right";
  /** Closed by a press outside and by Escape. */
  modal?: boolean;
}) {
  return (
    <PopoverRoot open onOpenChange={(open) => !open && modal && onClose()}>
      {/* The keyboard stays where it is (the sheet) unless a field asks for it. */}
      <PopoverContent anchor={virtual(anchor, side)} side={side === "below" ? "bottom" : "right"} align="start" sideOffset={0} initialFocus={false} finalFocus={false} className={`popover ${className ?? ""}`}>
        {children}
      </PopoverContent>
    </PopoverRoot>
  );
}

/* A menu's content is taken off the page the moment it closes (`open &&`): the
 * library would keep it, and the keyboard with it, for another frame, and a key
 * pressed then would be lost. */

/** Gives the keyboard back as the menu goes, unless something else has it by
 * then (a dialog, a field the item opened). */
function GiveBack({ held }: { held: { current: HTMLElement | null } }) {
  useLayoutEffect(
    () => () => {
      const at = document.activeElement;
      if ((!at || at === document.body || at.closest('[role="menu"]')) && !document.querySelector('[role="dialog"]')) held.current?.focus({ preventScroll: true });
    },
    [held],
  );
  return null;
}

function useHeld() {
  const held = useRef<HTMLElement | null>(null);
  const hold = () => {
    const el = document.activeElement as HTMLElement | null;
    if (el && !el.closest('[role="menu"],[role="menubar"]')) held.current = el;
  };
  return [held, hold] as const;
}

/** Where the keyboard was before the menu took it. */
const Held = createContext<{ current: HTMLElement | null }>({ current: null });

/** A menu at a point: context menus and lists the grid opens. */
export function Menu({ anchor, items, onClose }: { anchor: Anchor; items: MenuItem[]; onClose: () => void }) {
  const [held, hold] = useHeld();
  useState(hold);
  return (
    <DropdownMenu open onOpenChange={(open) => !open && onClose()}>
      <DropdownMenuContent anchor={virtual(anchor, "below")} sideOffset={0} collisionAvoidance={{ side: "shift", align: "shift", fallbackAxisSide: "none" }} className="menu" finalFocus={false}>
        <GiveBack held={held} />
        <Held value={held}>
          <MenuItems items={items} />
        </Held>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** The editors' menu bar. `items` is read when its menu opens. */
export function AppMenubar({ label, menus }: { label: string; menus: { label: string; items: () => MenuItem[] }[] }) {
  const [held, hold] = useHeld();
  return (
    <Menubar className="menubar" aria-label={label} modal={false} onPointerDownCapture={hold} onFocusCapture={(e) => e.relatedTarget && !e.currentTarget.contains(e.relatedTarget) && (held.current = e.relatedTarget as HTMLElement)}>
      {menus.map((m) => (
        <MenubarMenu key={m.label}>
          <MenubarTrigger className="menubar-item" onMouseDown={keepFocus}>
            {m.label}
          </MenubarTrigger>
          <MenubarContent className="menu" sideOffset={1} alignOffset={0} finalFocus={() => (document.querySelector('[role="dialog"]') ? false : (held.current ?? false))}>
            <Held value={held}>
              <LazyItems items={m.items} />
            </Held>
          </MenubarContent>
        </MenubarMenu>
      ))}
    </Menubar>
  );
}

function LazyItems({ items }: { items: () => MenuItem[] }) {
  return <MenuItems items={items()} />;
}

export type MenuItem =
  | "sep"
  | {
      label: string;
      /** CSS `font-family` and weight to write the label in. */
      font?: string;
      weight?: number;
      /** More to write the label in: size, colour, italic. */
      look?: React.CSSProperties;
      icon?: ReactNode;
      hint?: string;
      onClick?: () => void;
      disabled?: boolean;
      checked?: boolean;
      danger?: boolean;
      /** With `onClick` too, a click on the row does that and closes the menu;
       * hovering (or →) still opens these. */
      children?: MenuItem[];
      /** Free content instead of a row (a colour grid, for instance). */
      render?: (close: () => void) => ReactNode;
    };

export function MenuItems({ items }: { items: MenuItem[] }) {
  const held = useContext(Held);
  // At once, not when the menu has gone: a key pressed in between must not be
  // lost. What the item does may then move the keyboard elsewhere.
  const pick = (onClick?: () => void) => {
    held.current?.focus({ preventScroll: true });
    onClick?.();
  };
  const closer = useRef<HTMLDivElement>(null);
  const hasIcons = items.some((i) => i !== "sep" && (i.icon || i.checked !== undefined));
  return (
    <>
      {items.map((item, i) => {
        if (item === "sep") return <DropdownMenuSeparator key={i} />;
        if (item.render && !item.label) return <CustomItem key={i} render={item.render} />;
        const body = (
          <>
            {hasIcons && <span className="menu-icon">{item.checked ? <Check size={15} /> : item.icon}</span>}
            <span className="menu-label" style={item.font || item.look ? { ...(item.font ? { fontFamily: item.font, fontWeight: item.weight } : {}), ...item.look } : undefined}>{item.label}</span>
            {item.hint && <span className="menu-hint">{item.hint}</span>}
          </>
        );
        if (item.children || item.render)
          return (
            <DropdownMenuSub key={i}>
              <DropdownMenuSubTrigger
                className="menu-item"
                disabled={item.disabled}
                onClick={(e) => {
                  // A finger cannot hover: its tap has to open the submenu.
                  if (!item.onClick || (e.nativeEvent as PointerEvent).pointerType === "touch") return;
                  e.preventBaseUIHandler();
                  pick(item.onClick);
                  closer.current?.click();
                }}
              >
                {body}
              </DropdownMenuSubTrigger>
              <DropdownMenuSubContent className="menu">{item.children ? <MenuItems items={item.children} /> : <CustomItem render={item.render!} />}</DropdownMenuSubContent>
            </DropdownMenuSub>
          );
        return (
          <DropdownMenuItem key={i} className="menu-item" variant={item.danger ? "destructive" : "default"} disabled={item.disabled} onClick={() => pick(item.onClick)}>
            {body}
          </DropdownMenuItem>
        );
      })}
      {items.some((i) => i !== "sep" && i.children && i.onClick) && <DropdownMenuItem ref={closer} className="tw:hidden" aria-hidden />}
    </>
  );
}

/** Free content inside a menu; `close` closes the whole menu. */
function CustomItem({ render }: { render: (close: () => void) => ReactNode }) {
  const closer = useRef<HTMLDivElement>(null);
  return (
    <>
      <div onMouseDown={keepFocus}>{render(() => closer.current?.click())}</div>
      <DropdownMenuItem ref={closer} className="tw:hidden" aria-hidden />
    </>
  );
}

/** A toolbar button that opens something below it. */
export function Drop({
  label,
  title,
  className,
  children,
  items,
  disabled,
  width,
}: {
  label: ReactNode;
  title?: string;
  className?: string;
  children?: (close: () => void) => ReactNode;
  items?: MenuItem[] | (() => MenuItem[]);
  disabled?: boolean;
  width?: number;
}) {
  const [open, setOpen] = useState(false);
  const [held, hold] = useHeld();
  const trigger = <Button variant="toolbar" size="toolbar" className={`tb-btn ${className ?? ""}${open ? " active" : ""}`} title={title} aria-label={title} disabled={disabled} style={width ? { width } : undefined} onPointerDownCapture={hold} onMouseDown={keepFocus} />;
  if (items)
    return (
      <DropdownMenu open={open} onOpenChange={setOpen} modal={false}>
        <DropdownMenuTrigger render={trigger}>{label}</DropdownMenuTrigger>
        {open && (
          <DropdownMenuContent className="menu" finalFocus={false}>
            <GiveBack held={held} />
            <Held value={held}>
              <MenuItems items={typeof items === "function" ? items() : items} />
            </Held>
          </DropdownMenuContent>
        )}
      </DropdownMenu>
    );
  return (
    <PopoverRoot open={open} onOpenChange={setOpen}>
      <PopoverTrigger render={trigger}>{label}</PopoverTrigger>
      <PopoverContent align="start" initialFocus={false} finalFocus={false} className="popover">
        <div onMouseDown={(e) => (e.target as Element).closest("input,select,textarea") || e.preventDefault()}>{children?.(() => setOpen(false))}</div>
      </PopoverContent>
    </PopoverRoot>
  );
}

/** Controls that stay together on a toolbar. The higher the `rank`, the
 * sooner the group moves behind "⋮"; rank 0 always stays. */
export function ToolGroup({ children }: { rank: number; children: ReactNode }) {
  return <>{children}</>;
}

/** A separator with its margins, and the "⋮" button, in pixels. */
const SEP = 13;
const MORE = 30;
/** The room kept at the right end for `trailing`. */
const TRAILING = 36;

/** One row of `ToolGroup`s. Those that do not fit are shown in a row of their
 * own under the "⋮" button. */
export function Toolbar({ label, children, trailing }: { label: string; children: ReactNode; trailing?: ReactNode }) {
  const groups = Children.toArray(children).filter(isValidElement) as ReactElement<{ rank: number }>[];
  const bar = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLDivElement>(null);
  /** Each group's width as last drawn, here or under "⋮". */
  const widths = useRef<number[]>([]);
  const [room, setRoom] = useState(Infinity);
  const [hidden, setHidden] = useState("");
  const [open, setOpen] = useState(false);

  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const read = () => {
      const css = getComputedStyle(el);
      setRoom(el.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight) - (trailing ? TRAILING : 0));
    };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, [!!trailing]);

  useLayoutEffect(() => {
    for (const root of [bar.current, row.current]) {
      root?.querySelectorAll<HTMLElement>(":scope > [data-group]").forEach((g) => {
        if (g.offsetWidth) widths.current[Number(g.dataset.group)] = g.offsetWidth;
      });
    }
    const width = (i: number) => (widths.current[i] ?? 0) + SEP;
    const out: number[] = [];
    if (groups.reduce((sum, _, i) => sum + width(i), -SEP) > room) {
      let used = MORE;
      let full = false;
      for (const i of groups.map((_, i) => i).sort((a, b) => groups[a].props.rank - groups[b].props.rank || a - b)) {
        full ||= groups[i].props.rank > 0 && used + width(i) > room;
        if (full) out.push(i);
        else used += width(i);
      }
    }
    const next = out.sort((a, b) => a - b).join(",");
    if (next !== hidden) setHidden(next);
    if (!next && open) setOpen(false);
  });

  const out = new Set(hidden ? hidden.split(",").map(Number) : []);
  const draw = (inside: boolean) =>
    groups
      .map((g, i) => ({ g, i }))
      .filter(({ i }) => out.has(i) === inside)
      .flatMap(({ g, i }, n) => [
        n > 0 && <span key={`sep${i}`} className="tb-sep" />,
        <div key={i} className="tb-group" data-group={i}>
          {g}
        </div>,
      ]);

  return (
    <div ref={bar} className="toolbar" role="toolbar" aria-label={label}>
      {draw(false)}
      {out.size > 0 && (
        <PopoverRoot open={open} onOpenChange={setOpen}>
          <PopoverTrigger render={<Button variant="toolbar" size="toolbar" className={`tb-btn tb-more${open ? " active" : ""}`} title={t("Thêm")} aria-label={t("Thêm")} onMouseDown={keepFocus} />}>
            <EllipsisVertical size={17} />
          </PopoverTrigger>
          <PopoverContent align="end" initialFocus={false} finalFocus={false} className="popover tb-overflow">
            <div ref={row} className="tb-overflow-row" role="toolbar" aria-label={t("{}: thêm", label)} onMouseDown={(e) => (e.target as Element).closest("input,select,textarea") || e.preventDefault()}>
              {draw(true)}
            </div>
          </PopoverContent>
        </PopoverRoot>
      )}
      {trailing && <div className="tb-trailing">{trailing}</div>}
    </div>
  );
}

export function Btn({ icon, title, onClick, active, disabled, className }: { icon: ReactNode; title: string; onClick: () => void; active?: boolean; disabled?: boolean; className?: string }) {
  return (
    <Button variant="toolbar" size="toolbar" className={`tb-btn ${className ?? ""}${active ? " on" : ""}`} title={title} aria-label={title} aria-pressed={active} disabled={disabled} onMouseDown={keepFocus} onClick={onClick}>
      {icon}
    </Button>
  );
}

const PALETTE = [
  ["#000000", "#434343", "#666666", "#999999", "#b7b7b7", "#cccccc", "#d9d9d9", "#efefef", "#f3f3f3", "#ffffff"],
  ["#980000", "#ff0000", "#ff9900", "#ffff00", "#00ff00", "#00ffff", "#4a86e8", "#0000ff", "#9900ff", "#ff00ff"],
  ["#e6b8af", "#f4cccc", "#fce5cd", "#fff2cc", "#d9ead3", "#d0e0e3", "#c9daf8", "#cfe2f3", "#d9d2e9", "#ead1dc"],
  ["#dd7e6b", "#ea9999", "#f9cb9c", "#ffe599", "#b6d7a8", "#a2c4c9", "#a4c2f4", "#9fc5e8", "#b4a7d6", "#d5a6bd"],
  ["#cc4125", "#e06666", "#f6b26b", "#ffd966", "#93c47d", "#76a5af", "#6d9eeb", "#6fa8dc", "#8e7cc3", "#c27ba0"],
  ["#a61c00", "#cc0000", "#e69138", "#f1c232", "#6aa84f", "#45818e", "#3c78d8", "#3d85c6", "#674ea7", "#a64d79"],
  ["#85200c", "#990000", "#b45f06", "#bf9000", "#38761d", "#134f5c", "#1155cc", "#0b5394", "#351c75", "#741b47"],
  ["#5b0f00", "#660000", "#783f04", "#7f6000", "#274e13", "#0c343d", "#1c4587", "#073763", "#20124d", "#4c1130"],
];

export function ColorGrid({ value, onPick, noneLabel = t("Không màu") }: { value?: string | null; onPick: (color: string | null) => void; noneLabel?: string }) {
  return (
    <div className="colors">
      <button type="button" className="colors-none" onMouseDown={keepFocus} onClick={() => onPick(null)}>
        <X size={14} /> {noneLabel}
      </button>
      {PALETTE.map((row, i) => (
        <div key={i} className="colors-row">
          {row.map((c) => (
            <button
              key={c}
              type="button"
              className={`swatch${value?.toLowerCase() === c ? " on" : ""}`}
              style={{ background: c }}
              title={c}
              aria-label={c}
              onMouseDown={keepFocus}
              onClick={() => onPick(c)}
            />
          ))}
        </div>
      ))}
      <label className="colors-custom">
        {t("Màu khác")}
        <input type="color" defaultValue={value ?? "#1a73e8"} onChange={(e) => onPick(e.target.value)} />
      </label>
    </div>
  );
}

export function Dialog({ title, onClose, children, footer, width = 440 }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; width?: number }) {
  return (
    <DialogRoot open onOpenChange={(open) => !open && onClose()}>
      <DialogContent showCloseButton={false} className="dialog" style={{ width }}>
        <div className="dialog-head">
          <DialogTitle render={<h2 />}>{title}</DialogTitle>
          <Button variant="ghost" size="icon" className="icon-btn" onClick={onClose} aria-label={t("Đóng")}>
            <X size={18} />
          </Button>
        </div>
        <div className="dialog-body">{children}</div>
        {footer && <div className="dialog-foot">{footer}</div>}
      </DialogContent>
    </DialogRoot>
  );
}

export function Panel({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  return (
    <aside className="panel">
      <div className="panel-head">
        <h2>{title}</h2>
        <Button variant="ghost" size="icon" className="icon-btn" onClick={onClose} aria-label={t("Đóng")}>
          <X size={18} />
        </Button>
      </div>
      <div className="panel-body">{children}</div>
    </aside>
  );
}

/** A text prompt as a dialog. */
export function Prompt({ title, label, initial, onSubmit, onClose, action = t("Lưu") }: { title: string; label: string; initial: string; onSubmit: (value: string) => void; onClose: () => void; action?: string }) {
  const [value, setValue] = useState(initial);
  const submit = () => {
    if (value.trim() === "") return;
    onClose();
    onSubmit(value.trim());
  };
  return (
    <Dialog
      title={title}
      onClose={onClose}
      width={380}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" onClick={submit}>
            {action}
          </Button>
        </>
      }
    >
      <label className="field">
        <span>{label}</span>
        <input autoFocus value={value} onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), submit())} onFocus={(e) => e.target.select()} />
      </label>
    </Dialog>
  );
}

export function initials(name: string | undefined): string {
  const parts = (name ?? "?").trim().split(/\s+/);
  return ((parts[0]?.[0] ?? "?") + (parts.length > 1 ? parts[parts.length - 1][0] : "")).toUpperCase();
}
