import { Button } from "@/components/ui/button";
import { useState } from "react";
import type { CommentValue } from "../extras";
import { t } from "../i18n";
import { credentials } from "../sync";
import { cellName } from "../types";
import { ThreadCard } from "./comment-thread";
import type { EditorCtx } from "./editor";
import { Panel } from "./kit";

/** Every comment thread of the workbook, in sheet then cell order. */
export function SheetCommentsPanel({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid } = ctx;
  const [showResolved, setShowResolved] = useState(false);
  const me = session.me?.name ?? credentials().user;

  const threads = session
    .sheets()
    .filter((s) => !s.hidden)
    .flatMap((s) =>
      session
        .extrasOf(s.id, "comment")
        .filter((e) => e.value?.anchor)
        .map((e) => ({ id: e.id, sheet: s, value: e.value as CommentValue }))
        .sort((a, b) => a.value.anchor.r - b.value.anchor.r || a.value.anchor.c - b.value.anchor.c),
    );
  const open = threads.filter((x) => !x.value.resolved);
  const done = threads.filter((x) => x.value.resolved);

  const card = ({ id, sheet, value }: (typeof threads)[number]) => {
    const { r, c } = value.anchor;
    const save = (next: CommentValue | null) => session.apply([{ t: "extra", sheet: sheet.id, kind: "comment", id, value: next }]);
    return (
      <ThreadCard
        key={`${sheet.id}:${id}`}
        quote={`${sheet.name} · ${cellName(r, c)}`}
        messages={value.items}
        resolved={!!value.resolved}
        active={grid.sheet === sheet.id && grid.sel.ar === r && grid.sel.ac === c}
        canComment={session.canComment}
        canDelete={session.canWrite}
        onFocus={() => {
          grid.setSheet(sheet.id);
          grid.selectCell(r, c);
        }}
        onReply={(text) => save({ ...value, items: [...value.items, { author: me, text, ts: Date.now() }] })}
        onResolve={(resolved) => save({ ...value, resolved })}
        onDelete={() => save(null)}
      />
    );
  };

  return (
    <Panel title={t("Nhận xét")} onClose={onClose}>
      {session.canComment && (
        <Button variant="outline" className="btn" onClick={ctx.ui.comment}>
          {t("Thêm nhận xét cho ô đang chọn")}
        </Button>
      )}
      {open.length === 0 && <p className="muted">{t("Chưa có nhận xét nào đang mở. Chọn một ô rồi bấm Ctrl+Alt+M để nhận xét.")}</p>}
      {open.map(card)}
      {done.length > 0 && (
        <button type="button" className="linklike" onClick={() => setShowResolved(!showResolved)}>
          {showResolved ? t("Ẩn") : t("Hiện")} {done.length} {t("nhận xét đã giải quyết")}
        </button>
      )}
      {showResolved && done.map(card)}
    </Panel>
  );
}
