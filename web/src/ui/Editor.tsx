import { Cloud, CloudOff, FileSpreadsheet, History, LoaderCircle, Lock } from "lucide-react";
import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from "react";
import * as cmd from "../commands";
import type { Ctx } from "../commands";
import type { ValidationValue } from "../extras";
import { GridView } from "../grid/GridView";
import { api, apiUrl, credentials, newId, Session } from "../sync";
import { MAX_COL, MAX_ROW, rectName, type Op } from "../types";
import { CellCard } from "./CellCard";
import { CondFormatPanel } from "./CondFormat";
import { ChartDialog, LinkDialog, NamesDialog, ShortcutsDialog, SortDialog, ValidationDialog } from "./dialogs";
import { FilterMenu } from "./FilterMenu";
import { FindBox } from "./FindBox";
import { FormulaBar } from "./FormulaBar";
import { HistoryPanel } from "./HistoryPanel";
import { Dialog, MenuList, Popover, Prompt, keepFocus, type Anchor, type MenuItem } from "./kit";
import { menuBar, contextItems } from "./menus";
import { Objects, readImage } from "./Objects";
import { SheetTabs } from "./SheetTabs";
import { Toolbar } from "./Toolbar";

export type DialogState =
  | { kind: "link" }
  | { kind: "chart"; id?: string }
  | { kind: "numfmt" }
  | { kind: "validation" }
  | { kind: "names" }
  | { kind: "sort" }
  | { kind: "shortcuts" }
  | { kind: "rowHeight" }
  | { kind: "colWidth" }
  | { kind: "nameVersion" }
  | { kind: "confirm"; text: string; run: () => void };

export type PanelState = null | "cf" | "history";

export interface UiActions {
  dialog(d: DialogState): void;
  panel(p: PanelState): void;
  notice(text: string): void;
  confirm(text: string, run: () => void): void;
  zoom(z: number): void;
  wrap(on: boolean): void;
  comment(): void;
  formula(name: string): void;
  paintFormat(): void;
  painting: boolean;
  find(replace: boolean): void;
  insertImage(): void;
  copy(cut: boolean): void;
  paste(valuesOnly: boolean): void;
  home(): void;
  open(id: string): void;
  viewRevision(rev: number | null): void;
}

export interface EditorCtx extends Ctx {
  ui: UiActions;
}

export function Editor({ id, onHome, onOpen }: { id: string; onHome: () => void; onOpen: (id: string) => void }) {
  const [session, setSession] = useState<Session | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rev, setRev] = useState<number | null>(null);

  useEffect(() => {
    let dead = false;
    let opened: Session | null = null;
    setSession(null);
    setError(null);
    (rev == null ? Session.open(id) : Session.at(id, rev))
      .then((s) => {
        if (dead) s.close();
        else {
          opened = s;
          setSession(s);
        }
      })
      .catch((e) => !dead && setError(String(e?.message ?? e)));
    return () => {
      dead = true;
      opened?.close();
    };
  }, [id, rev]);

  if (error) {
    return (
      <div className="center-screen">
        <p>{error}</p>
        <button type="button" className="btn primary" onClick={rev == null ? onHome : () => setRev(null)}>
          {rev == null ? "Về danh sách bảng tính" : "Quay lại bản hiện tại"}
        </button>
      </div>
    );
  }
  if (!session) {
    return (
      <div className="center-screen">
        <LoaderCircle className="spin" size={28} />
        <p>Đang mở bảng tính…</p>
      </div>
    );
  }
  return <Workbench key={`${id}:${rev ?? "live"}`} session={session} onHome={onHome} onOpen={onOpen} revision={rev} viewRevision={setRev} />;
}

function Workbench({ session, onHome, onOpen, revision, viewRevision }: { session: Session; onHome: () => void; onOpen: (id: string) => void; revision: number | null; viewRevision: (rev: number | null) => void }) {
  const host = useRef<HTMLDivElement>(null);
  const [grid, setGrid] = useState<GridView | null>(null);
  const [, bump] = useReducer((x: number) => x + 1, 0);
  const [dialog, setDialog] = useState<DialogState | null>(null);
  const [panel, setPanel] = useState<PanelState>(null);
  const [toast, setToast] = useState<{ text: string; n: number } | null>(null);
  const [context, setContext] = useState<{ anchor: Anchor; kind: "cell" | "row" | "col" } | null>(null);
  const [filterMenu, setFilterMenu] = useState<{ id: string; col: number; anchor: Anchor } | null>(null);
  const [dropdown, setDropdown] = useState<{ row: number; col: number; anchor: Anchor; rule: ValidationValue } | null>(null);
  const [card, setCard] = useState<{ row: number; col: number; pinned: boolean } | null>(null);
  const [find, setFind] = useState<null | { replace: boolean }>(null);
  const [painting, setPainting] = useState(false);
  const [menu, setMenu] = useState<{ index: number; anchor: Anchor } | null>(null);
  const hoverTimer = useRef<number>(0);
  const overCard = useRef(false);
  const fileInput = useRef<HTMLInputElement>(null);

  const notice = useCallback((text: string) => setToast({ text, n: Date.now() }), []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 4500);
    return () => clearTimeout(t);
  }, [toast]);

  useEffect(() => {
    const g = new GridView(host.current!, session);
    setGrid(g);
    g.focus();
    return () => {
      g.destroy();
      setGrid(null);
    };
  }, [session]);

  const name = session.info().name;
  useEffect(() => {
    document.title = `${name} – PP Office`;
  }, [name]);

  const ctx = useMemo<EditorCtx | null>(() => {
    if (!grid) return null;
    const base: Ctx = { session, grid };
    const ui: UiActions = {
      dialog: setDialog,
      panel: setPanel,
      notice,
      confirm: (text, run) => setDialog({ kind: "confirm", text, run }),
      zoom: (z) => {
        grid.setZoom(z);
        bump();
      },
      wrap: (on) => {
        cmd.setStyle(base, "alignment.wrap_text", on ? "true" : "false");
        if (on) {
          const spans = grid.usedRanges().map((r) => [r.r1, Math.min(r.r2, r.r1 + 2000)] as [number, number]);
          grid.autoFit("row", spans);
        }
      },
      comment: () => setCard({ row: grid.sel.ar, col: grid.sel.ac, pinned: true }),
      formula: (fn) => {
        const { ar, ac } = grid.sel;
        // The numbers above the cell, or failing that to its left, are what the function takes.
        let arg = "";
        const up = session.viewport(grid.sheet, Math.max(1, ar - 500), ac, ar - 1, ac);
        const numbersUp = new Set((up?.cells ?? []).filter((c) => c[3] === "n").map((c) => c[0]));
        let r = ar - 1;
        while (r >= 1 && numbersUp.has(r)) r--;
        if (ar - 1 > r) arg = rectName({ r1: r + 1, c1: ac, r2: ar - 1, c2: ac });
        else {
          const left = session.viewport(grid.sheet, ar, Math.max(1, ac - 200), ar, ac - 1);
          const numbersLeft = new Set((left?.cells ?? []).filter((c) => c[3] === "n").map((c) => c[1]));
          let c = ac - 1;
          while (c >= 1 && numbersLeft.has(c)) c--;
          if (ac - 1 > c) arg = rectName({ r1: ar, c1: c + 1, r2: ar, c2: ac - 1 });
        }
        if (grid.editing) grid.cancelEdit();
        const text = `=${fn}(${arg})`;
        if (grid.beginEdit(text, "full", "cell")) {
          grid.focus();
          const caret = text.length - 1;
          grid.input.setSelectionRange(arg ? text.length : caret, arg ? text.length : caret);
          grid.editing!.caret = arg ? text.length : caret;
        }
      },
      painting: false,
      paintFormat: () => setPainting((p) => !p),
      find: (replace) => setFind({ replace }),
      insertImage: () => fileInput.current?.click(),
      copy: (cut) => {
        grid.focus();
        document.execCommand(cut ? "cut" : "copy");
      },
      paste: async (valuesOnly) => {
        grid.focus();
        try {
          let text = "";
          let html = "";
          for (const item of await navigator.clipboard.read()) {
            if (item.types.includes("text/plain")) text = await (await item.getType("text/plain")).text();
            if (item.types.includes("text/html")) html = await (await item.getType("text/html")).text();
          }
          grid.paste(text, html, valuesOnly);
        } catch {
          const own = grid.copiedText();
          if (own != null) grid.paste(own, "", valuesOnly);
          else notice("Trình duyệt không cho đọc bộ nhớ tạm ở đây — hãy dùng Ctrl+V.");
        }
      },
      home: onHome,
      open: onOpen,
      viewRevision,
    };
    return { ...base, ui };
  }, [grid, session, notice, onHome, onOpen, viewRevision]);
  if (ctx) ctx.ui.painting = painting;

  // The format painter: the next selection takes the active cell's formatting.
  useEffect(() => {
    if (!painting || !grid || !ctx) return;
    const src = session.cell(grid.sheet, grid.sel.ar, grid.sel.ac);
    const st = src.style ?? {};
    const apply = () => {
      setPainting(false);
      const values: [string, string][] = [
        ["font.b", st.b ? "true" : "false"],
        ["font.i", st.i ? "true" : "false"],
        ["font.u", st.u ? "true" : "false"],
        ["font.strike", st.st ? "true" : "false"],
        ["font.color", st.fc ?? "#000000"],
        ["font.size", String(st.sz ?? 12)],
        ["font.name", st.fn ?? "Inter"],
        ["fill.color", st.bg ?? ""],
        ["num_fmt", src.numFmt ?? "general"],
        ["alignment.horizontal", st.ha === "l" ? "left" : st.ha === "c" ? "center" : st.ha === "r" ? "right" : "general"],
        ["alignment.vertical", st.va === "t" ? "top" : st.va === "m" ? "center" : "bottom"],
        ["alignment.wrap_text", st.wr ? "true" : "false"],
      ];
      const ops: Op[] = [];
      for (const rect of grid.sel.ranges) for (const [path, value] of values) ops.push({ t: "style", sheet: grid.sheet, rect, path, value });
      session.apply(ops);
    };
    const el = grid.scroller;
    const up = () => setTimeout(apply, 0);
    el.addEventListener("mouseup", up, { once: true });
    el.style.cursor = "copy";
    return () => el.removeEventListener("mouseup", up);
  }, [painting, grid, session, ctx]);

  useEffect(() => {
    if (!grid || !ctx) return;
    const offs = [
      session.on("change", bump),
      session.on("status", bump),
      session.on("peers", bump),
      session.on("error", notice),
      grid.on("selection", bump),
      grid.on("edit", bump),
      grid.on("notice", notice),
      grid.on("context", (e) => setContext({ anchor: { x: e.x, y: e.y }, kind: e.kind })),
      grid.on("filter", (e) => setFilterMenu({ id: e.id, col: e.col, anchor: { x: e.x, y: e.y } })),
      grid.on("dropdown", (e) => setDropdown({ row: e.row, col: e.col, anchor: { x: e.x, y: e.y }, rule: e.rule })),
      grid.on("view", () => setCard((c) => (c && !c.pinned ? null : c))),
      grid.on("hover", (e) => {
        clearTimeout(hoverTimer.current);
        if (!e) {
          hoverTimer.current = window.setTimeout(() => {
            if (!overCard.current) setCard((c) => (c && !c.pinned ? null : c));
          }, 250);
          return;
        }
        const has = !!session.cell(grid.sheet, e.row, e.col).link || session.extrasOf(grid.sheet, "comment").some((x) => x.value?.anchor?.r === e.row && x.value?.anchor?.c === e.col && !x.value.resolved);
        hoverTimer.current = window.setTimeout(
          () => {
            if (overCard.current) return;
            setCard((c) => (c?.pinned ? c : has ? { row: e.row, col: e.col, pinned: false } : null));
          },
          has ? 350 : 250,
        );
      }),
      grid.on("command", (c) => {
        switch (c) {
          case "bold":
            return cmd.toggle(ctx, "b");
          case "italic":
            return cmd.toggle(ctx, "i");
          case "underline":
            return cmd.toggle(ctx, "u");
          case "strike":
            return cmd.toggle(ctx, "st");
          case "find":
            return setFind({ replace: false });
          case "replace":
            return setFind({ replace: true });
          case "link":
            return setDialog({ kind: "link" });
          case "comment":
            return ctx.ui.comment();
          case "pasteValues":
            return void ctx.ui.paste(true);
          case "shortcuts":
            return setDialog({ kind: "shortcuts" });
        }
      }),
    ];
    grid.pastedImage = (file) => void readImage(file).then((img) => img && addImage(ctx, img));
    // Anything that happened before these were attached is picked up now.
    bump();
    return () => offs.forEach((off) => off());
  }, [grid, session, ctx, notice]);

  const closeDialog = useCallback(() => {
    setDialog(null);
    grid?.focus();
  }, [grid]);

  const info = session.info();
  const peers = [...session.peers.values()];
  const status = session.frozen ? null : session.status === "online" ? (session.pending > 0 ? "saving" : "saved") : session.status;
  const bar = ctx ? menuBar(ctx) : [];
  const p = grid?.usedRanges()[grid.sel.ranges.length - 1];
  const stats = grid && p && (p.r1 !== p.r2 || p.c1 !== p.c2) ? session.stats(grid.sheet, p.r1, p.c1, p.r2, p.c2) : null;
  const fmt = (n: number) => new Intl.NumberFormat("vi-VN", { maximumFractionDigits: 4 }).format(n);

  return (
    <div className="app">
      <header className="titlebar">
        <button type="button" className="logo" onClick={onHome} title="Danh sách bảng tính" aria-label="Danh sách bảng tính">
          <FileSpreadsheet size={22} />
        </button>
        <div className="title-col">
          <div className="title-row">
            <TitleInput name={info.name} disabled={!session.canWrite} onRename={(n) => session.apply([{ t: "workbookName", name: n }])} onDone={() => grid?.focus()} />
            {status && (
              <span className={`save-state ${status}`} title={status === "offline" ? "Thay đổi được giữ lại và gửi khi có kết nối" : undefined}>
                {status === "saved" && (
                  <>
                    <Cloud size={14} /> Đã lưu
                  </>
                )}
                {status === "saving" && (
                  <>
                    <LoaderCircle size={14} className="spin" /> Đang lưu…
                  </>
                )}
                {status === "connecting" && (
                  <>
                    <LoaderCircle size={14} className="spin" /> Đang kết nối…
                  </>
                )}
                {status === "offline" && (
                  <>
                    <CloudOff size={14} /> Mất kết nối{session.pending > 0 ? ` · ${session.pending} thay đổi chờ gửi` : ""}
                  </>
                )}
              </span>
            )}
            {!session.canWrite && !session.frozen && (
              <span className="save-state">
                <Lock size={13} /> {session.canComment ? "Chỉ nhận xét" : "Chỉ xem"}
              </span>
            )}
          </div>
          <nav className="menubar" aria-label="Trình đơn">
            {bar.map((m, i) => (
              <button
                key={m.label}
                type="button"
                className={`menubar-item${menu?.index === i ? " open" : ""}`}
                onMouseDown={keepFocus}
                onClick={(e) => {
                  const b = e.currentTarget.getBoundingClientRect();
                  setMenu(menu?.index === i ? null : { index: i, anchor: { x: b.left, y: b.bottom + 1 } });
                }}
                onMouseEnter={(e) => {
                  if (!menu || menu.index === i) return;
                  const b = e.currentTarget.getBoundingClientRect();
                  setMenu({ index: i, anchor: { x: b.left, y: b.bottom + 1 } });
                }}
              >
                {m.label}
              </button>
            ))}
          </nav>
        </div>
        <div className="title-side">
          <div className="peers" aria-label="Người đang xem">
            {peers.slice(0, 6).map((peer) => (
              <button
                key={peer.id}
                type="button"
                className="avatar"
                style={{ background: peer.color }}
                title={`${peer.name} — bấm để tới ô họ đang chọn`}
                onMouseDown={keepFocus}
                onClick={() => {
                  const sel = session.presence.get(peer.id);
                  if (sel && grid) {
                    grid.setSheet(sel.sheet);
                    grid.selectCell(sel.ar, sel.ac);
                  }
                }}
              >
                {initials(peer.name)}
              </button>
            ))}
            {peers.length > 6 && <span className="avatar more">+{peers.length - 6}</span>}
          </div>
          {!session.frozen && (
            <button type="button" className="btn" onMouseDown={keepFocus} onClick={() => setPanel(panel === "history" ? null : "history")}>
              <History size={15} /> Lịch sử
            </button>
          )}
        </div>
      </header>
      {session.frozen && (
        <div className="banner">
          Bạn đang xem phiên bản {revision}. Bản này chỉ để xem.
          <button
            type="button"
            className="btn"
            onClick={async () => {
              try {
                const made = await api<{ id: string }>(`/docs/${session.id}/versions/${revision}/copy`, { method: "POST" });
                onOpen(made.id);
              } catch (e) {
                notice(String((e as Error).message));
              }
            }}
          >
            Tạo bản sao từ phiên bản này
          </button>
          <button type="button" className="btn primary" onClick={() => viewRevision(null)}>
            Quay lại bản hiện tại
          </button>
        </div>
      )}
      {ctx && <Toolbar ctx={ctx} />}
      {ctx && <FormulaBar ctx={ctx} />}
      <div className="main">
        <div className="grid-wrap">
          <div ref={host} className="grid" />
          {ctx && find && <FindBox ctx={ctx} replace={find.replace} onClose={() => (setFind(null), grid?.focus())} />}
        </div>
        {ctx && panel === "cf" && <CondFormatPanel ctx={ctx} onClose={() => setPanel(null)} />}
        {ctx && panel === "history" && <HistoryPanel ctx={ctx} onClose={() => setPanel(null)} />}
      </div>
      <footer className="footer">
        {ctx && <SheetTabs ctx={ctx} />}
        <div className="stats" aria-live="polite">
          {stats && stats.count > 0 && (
            <>
              {stats.numbers > 0 && (
                <>
                  <span>Tổng: {fmt(stats.sum!)}</span>
                  <span>Trung bình: {fmt(stats.avg!)}</span>
                  <span>Nhỏ nhất: {fmt(stats.min!)}</span>
                  <span>Lớn nhất: {fmt(stats.max!)}</span>
                </>
              )}
              <span>Số ô: {stats.count}</span>
            </>
          )}
        </div>
      </footer>

      {ctx && <Objects ctx={ctx} onEditChart={(id) => setDialog({ kind: "chart", id })} />}
      {ctx && menu && (
        <Popover anchor={menu.anchor} onClose={() => setMenu(null)}>
          <MenuList items={bar[menu.index].items} onClose={() => (setMenu(null), grid?.focus())} />
        </Popover>
      )}
      {ctx && context && (
        <Popover anchor={context.anchor} onClose={() => setContext(null)}>
          <MenuList items={contextItems(ctx, context.kind)} onClose={() => (setContext(null), grid?.focus())} />
        </Popover>
      )}
      {ctx && filterMenu && <FilterMenu ctx={ctx} id={filterMenu.id} col={filterMenu.col} anchor={filterMenu.anchor} onClose={() => (setFilterMenu(null), grid?.focus())} />}
      {ctx && dropdown && (
        <Popover anchor={dropdown.anchor} onClose={() => setDropdown(null)}>
          <MenuList
            onClose={() => (setDropdown(null), grid?.focus())}
            items={[
              ...(grid!.allowed(dropdown.rule) ?? []).slice(0, 500).map(
                (v): MenuItem => ({
                  label: v,
                  checked: session.cell(grid!.sheet, dropdown.row, dropdown.col).text === v,
                  onClick: () => session.apply([{ t: "input", sheet: grid!.sheet, cells: [[dropdown.row, dropdown.col, v]] }]),
                }),
              ),
              "sep",
              { label: "Xoá giá trị", onClick: () => session.apply([{ t: "input", sheet: grid!.sheet, cells: [[dropdown.row, dropdown.col, ""]] }]) },
            ]}
          />
        </Popover>
      )}
      {ctx && card && (
        <CellCard
          ctx={ctx}
          row={card.row}
          col={card.col}
          pinned={card.pinned}
          onPin={() => setCard({ ...card, pinned: true })}
          onClose={() => {
            overCard.current = false;
            setCard(null);
            grid?.focus();
          }}
          onHover={(over) => {
            overCard.current = over;
            if (!over && !card.pinned) setCard(null);
          }}
          onEditLink={() => {
            setCard(null);
            setDialog({ kind: "link" });
          }}
        />
      )}

      {ctx && dialog?.kind === "link" && <LinkDialog ctx={ctx} onClose={closeDialog} />}
      {ctx && dialog?.kind === "chart" && <ChartDialog ctx={ctx} id={dialog.id} onClose={closeDialog} />}
      {ctx && dialog?.kind === "validation" && <ValidationDialog ctx={ctx} onClose={closeDialog} />}
      {ctx && dialog?.kind === "names" && <NamesDialog ctx={ctx} onClose={closeDialog} />}
      {ctx && dialog?.kind === "sort" && <SortDialog ctx={ctx} onClose={closeDialog} />}
      {dialog?.kind === "shortcuts" && <ShortcutsDialog onClose={closeDialog} />}
      {ctx && dialog?.kind === "numfmt" && (
        <Prompt title="Định dạng số tuỳ chỉnh" label="Mã định dạng (ví dụ #,##0.00 hoặc dd/mm/yyyy)" initial={cmd.activeStyle(ctx).numFmt ?? "general"} action="Áp dụng" onClose={closeDialog} onSubmit={(v) => cmd.setStyle(ctx, "num_fmt", v)} />
      )}
      {ctx && grid && dialog?.kind === "rowHeight" && (
        <Prompt
          title="Chiều cao hàng"
          label="Chiều cao (px)"
          initial={String(Math.round(grid.rows.sizeOf(grid.sel.ar)) || 25)}
          action="Áp dụng"
          onClose={closeDialog}
          onSubmit={(v) => {
            const h = Number(v);
            if (h >= 2 && h <= 2000) session.apply(grid.sel.ranges.map((r) => ({ t: "rowHeight", sheet: grid.sheet, from: r.r1, to: Math.min(r.r2, MAX_ROW), height: h })));
          }}
        />
      )}
      {ctx && grid && dialog?.kind === "colWidth" && (
        <Prompt
          title="Chiều rộng cột"
          label="Chiều rộng (px)"
          initial={String(Math.round(grid.cols.sizeOf(grid.sel.ac)) || 90)}
          action="Áp dụng"
          onClose={closeDialog}
          onSubmit={(v) => {
            const w = Number(v);
            if (w >= 2 && w <= 2000) session.apply(grid.sel.ranges.map((r) => ({ t: "colWidth", sheet: grid.sheet, from: r.c1, to: Math.min(r.c2, MAX_COL), width: w })));
          }}
        />
      )}
      {dialog?.kind === "nameVersion" && (
        <Prompt
          title="Đặt tên phiên bản hiện tại"
          label="Tên phiên bản"
          initial={`Bản ngày ${new Date().toLocaleDateString("vi-VN")}`}
          onClose={closeDialog}
          onSubmit={async (label) => {
            try {
              await api(`/docs/${session.id}/versions`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ label }) });
              notice(`Đã lưu phiên bản “${label}”.`);
            } catch (e) {
              notice(String((e as Error).message));
            }
          }}
        />
      )}
      {dialog?.kind === "confirm" && (
        <Dialog
          title="Xác nhận"
          width={400}
          onClose={closeDialog}
          footer={
            <>
              <button type="button" className="btn" onClick={closeDialog}>
                Huỷ
              </button>
              <button
                type="button"
                className="btn danger"
                autoFocus
                onClick={() => {
                  const run = dialog.run;
                  closeDialog();
                  run();
                }}
              >
                Đồng ý
              </button>
            </>
          }
        >
          <p>{dialog.text}</p>
        </Dialog>
      )}
      <input
        ref={fileInput}
        type="file"
        accept="image/*"
        hidden
        onChange={async (e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (!file || !ctx) return;
          const img = await readImage(file);
          if (img) addImage(ctx, img);
          else notice("Không đọc được hình ảnh này.");
        }}
      />
      {toast && (
        <div className="toast" role="status" key={toast.n}>
          {toast.text}
        </div>
      )}
    </div>
  );
}

function addImage(ctx: EditorCtx, img: { src: string; w: number; h: number }) {
  const { session, grid } = ctx;
  const scale = Math.min(1, 480 / img.w);
  session.apply([
    {
      t: "extra",
      sheet: grid.sheet,
      kind: "image",
      id: newId(),
      value: { anchor: { r: grid.sel.ar, c: grid.sel.ac }, dx: 0, dy: 0, w: Math.round(img.w * scale), h: Math.round(img.h * scale), src: img.src },
    },
  ]);
}

export function TitleInput({ name, disabled, onRename, onDone, label = "Tên bảng tính" }: { name: string; disabled: boolean; onRename: (name: string) => void; onDone: () => void; label?: string }) {
  const [value, setValue] = useState<string | null>(null);
  const cancelled = useRef(false);
  const commit = () => {
    const v = (value ?? "").trim();
    setValue(null);
    if (!cancelled.current && v && v !== name) onRename(v);
    cancelled.current = false;
  };
  return (
    <input
      className="title-input"
      aria-label={label}
      value={value ?? name}
      disabled={disabled}
      size={Math.max(8, Math.min(50, (value ?? name).length + 1))}
      onFocus={() => setValue(name)}
      onChange={(e) => setValue(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.currentTarget.blur();
          onDone();
        } else if (e.key === "Escape") {
          cancelled.current = true;
          e.currentTarget.blur();
          onDone();
        }
      }}
    />
  );
}

export function initials(name: string | undefined): string {
  const parts = (name ?? "?").trim().split(/\s+/);
  return ((parts[0]?.[0] ?? "?") + (parts.length > 1 ? parts[parts.length - 1][0] : "")).toUpperCase();
}

export function exportUrl(session: Session, kind: "xlsx" | "csv", sheet?: number): string {
  void credentials;
  const sheetName = sheet != null ? session.sheet(sheet)?.name : undefined;
  return apiUrl(`/docs/${session.id}/export.${kind}`, sheetName ? { sheet: sheetName } : {});
}
