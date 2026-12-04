// Small building blocks: popovers, menus, dialogs, a colour picker.

import { Check, ChevronRight, EllipsisVertical, X } from "lucide-react";
import { Children, isValidElement, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";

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
  modal?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let left = anchor.x;
    let top = anchor.y;
    if (left + w > window.innerWidth - 8) {
      left = side === "right" ? anchor.x - (anchor.w ?? 0) - w : Math.max(8, window.innerWidth - 8 - w);
    }
    if (top + h > window.innerHeight - 8) {
      const above = anchor.y - (anchor.h ?? 0) - h - 4;
      top = side === "below" && above >= 8 ? above : Math.max(8, window.innerHeight - 8 - h);
    }
    setPos({ left: Math.max(8, left), top: Math.max(8, top) });
  }, [anchor.x, anchor.y, anchor.w, anchor.h, side]);

  useEffect(() => {
    if (!modal) return;
    const down = (e: MouseEvent) => {
      const t = e.target as Element | null;
      // A press in this one or one opened from it (later in the page) keeps it.
      const hit = t?.closest(".popover");
      if (hit && ref.current && (hit === ref.current || ref.current.compareDocumentPosition(hit) & Node.DOCUMENT_POSITION_FOLLOWING)) return;
      onClose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    document.addEventListener("mousedown", down, true);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("mousedown", down, true);
      document.removeEventListener("keydown", key, true);
    };
  }, [onClose, modal]);

  const style: CSSProperties = pos ? { left: pos.left, top: pos.top } : { left: anchor.x, top: anchor.y, visibility: "hidden" };
  return createPortal(
    <div ref={ref} className={`popover ${className ?? ""}`} style={style}>
      {children}
    </div>,
    document.body,
  );
}

export type MenuItem =
  | "sep"
  | {
      label: string;
      icon?: ReactNode;
      hint?: string;
      onClick?: () => void;
      disabled?: boolean;
      checked?: boolean;
      danger?: boolean;
      children?: MenuItem[];
      /** Free content instead of a row (a colour grid, for instance). */
      render?: (close: () => void) => ReactNode;
    };

export function MenuList({ items, onClose }: { items: MenuItem[]; onClose: () => void }) {
  const [sub, setSub] = useState<{ index: number; anchor: Anchor } | null>(null);
  const hasIcons = items.some((i) => i !== "sep" && (i.icon || i.checked !== undefined));
  return (
    <div className="menu" role="menu" onMouseDown={keepFocus}>
      {items.map((item, i) => {
        if (item === "sep") return <div key={i} className="menu-sep" />;
        if (item.render && !item.label) return <div key={i}>{item.render(onClose)}</div>;
        const open = sub?.index === i;
        return (
          <div
            key={i}
            role="menuitem"
            aria-disabled={item.disabled || undefined}
            className={`menu-item${item.disabled ? " disabled" : ""}${item.danger ? " danger" : ""}${open ? " open" : ""}`}
            onMouseEnter={(e) => {
              if (!item.disabled && (item.children || item.render)) setSub({ index: i, anchor: anchorOf(e.currentTarget, "right") });
              else setSub(null);
            }}
            onClick={() => {
              if (item.disabled || item.children || item.render) return;
              onClose();
              item.onClick?.();
            }}
          >
            {hasIcons && <span className="menu-icon">{item.checked ? <Check size={15} /> : item.icon}</span>}
            <span className="menu-label">{item.label}</span>
            {item.hint && <span className="menu-hint">{item.hint}</span>}
            {(item.children || item.render) && <ChevronRight size={14} className="menu-more" />}
            {open && sub && (
              <Popover anchor={sub.anchor} side="right" onClose={() => setSub(null)} modal={false}>
                {item.children ? <MenuList items={item.children} onClose={onClose} /> : <div onMouseDown={keepFocus}>{item.render!(onClose)}</div>}
              </Popover>
            )}
          </div>
        );
      })}
    </div>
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
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const closedAt = useRef(0);
  // Closed by a press outside: that press must not open it again.
  const dismiss = () => {
    closedAt.current = Date.now();
    setAnchor(null);
  };
  // Closed by picking something in it: free to open again at once.
  const close = () => setAnchor(null);
  return (
    <>
      <button
        type="button"
        className={`tb-btn ${className ?? ""}${anchor ? " active" : ""}`}
        title={title}
        aria-label={title}
        disabled={disabled}
        style={width ? { width } : undefined}
        onMouseDown={keepFocus}
        onClick={(e) => {
          // The press that closed the popover must not open it again.
          if (Date.now() - closedAt.current < 250) return;
          setAnchor(anchor ? null : anchorOf(e.currentTarget));
        }}
      >
        {label}
      </button>
      {anchor && (
        <Popover anchor={anchor} onClose={dismiss}>
          {items ? <MenuList items={typeof items === "function" ? items() : items} onClose={close} /> : <div onMouseDown={(e) => (e.target as Element).closest("input,select,textarea") || e.preventDefault()}>{children?.(close)}</div>}
        </Popover>
      )}
    </>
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

/** One row of `ToolGroup`s. Those that do not fit are shown in a row of their
 * own under the "⋮" button. */
export function Toolbar({ label, children }: { label: string; children: ReactNode }) {
  const groups = Children.toArray(children).filter(isValidElement) as ReactElement<{ rank: number }>[];
  const bar = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLDivElement>(null);
  /** Each group's width as last drawn, here or under "⋮". */
  const widths = useRef<number[]>([]);
  const [room, setRoom] = useState(Infinity);
  const [hidden, setHidden] = useState("");
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const closedAt = useRef(0);

  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const read = () => {
      const css = getComputedStyle(el);
      setRoom(el.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight));
    };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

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
    if (!next && anchor) setAnchor(null);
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
        <button
          type="button"
          className={`tb-btn tb-more${anchor ? " active" : ""}`}
          title="Thêm"
          aria-label="Thêm"
          aria-expanded={!!anchor}
          onMouseDown={keepFocus}
          onClick={(e) => {
            if (Date.now() - closedAt.current < 250) return;
            setAnchor(anchor ? null : anchorOf(e.currentTarget));
          }}
        >
          <EllipsisVertical size={17} />
        </button>
      )}
      {anchor && out.size > 0 && (
        <Popover
          anchor={anchor}
          className="tb-overflow"
          onClose={() => {
            closedAt.current = Date.now();
            setAnchor(null);
          }}
        >
          <div ref={row} className="tb-overflow-row" role="toolbar" aria-label={`${label}: thêm`} onMouseDown={(e) => (e.target as Element).closest("input,select,textarea") || e.preventDefault()}>
            {draw(true)}
          </div>
        </Popover>
      )}
    </div>
  );
}

export function Btn({ icon, title, onClick, active, disabled, className }: { icon: ReactNode; title: string; onClick: () => void; active?: boolean; disabled?: boolean; className?: string }) {
  return (
    <button type="button" className={`tb-btn ${className ?? ""}${active ? " on" : ""}`} title={title} aria-label={title} aria-pressed={active} disabled={disabled} onMouseDown={keepFocus} onClick={onClick}>
      {icon}
    </button>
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

export function ColorGrid({ value, onPick, noneLabel = "Không màu" }: { value?: string | null; onPick: (color: string | null) => void; noneLabel?: string }) {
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
        Màu khác
        <input type="color" defaultValue={value ?? "#1a73e8"} onChange={(e) => onPick(e.target.value)} />
      </label>
    </div>
  );
}

export function Dialog({ title, onClose, children, footer, width = 440 }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; width?: number }) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    document.addEventListener("keydown", key, true);
    return () => document.removeEventListener("keydown", key, true);
  }, [onClose]);
  return createPortal(
    <div className="dialog-back" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" style={{ width }} role="dialog" aria-label={title}>
        <div className="dialog-head">
          <h2>{title}</h2>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Đóng">
            <X size={18} />
          </button>
        </div>
        <div className="dialog-body">{children}</div>
        {footer && <div className="dialog-foot">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

export function Panel({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  return (
    <aside className="panel">
      <div className="panel-head">
        <h2>{title}</h2>
        <button type="button" className="icon-btn" onClick={onClose} aria-label="Đóng">
          <X size={18} />
        </button>
      </div>
      <div className="panel-body">{children}</div>
    </aside>
  );
}

/** A text prompt as a dialog. */
export function Prompt({ title, label, initial, onSubmit, onClose, action = "Lưu" }: { title: string; label: string; initial: string; onSubmit: (value: string) => void; onClose: () => void; action?: string }) {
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
          <button type="button" className="btn" onClick={onClose}>
            Huỷ
          </button>
          <button type="button" className="btn primary" onClick={submit}>
            {action}
          </button>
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
