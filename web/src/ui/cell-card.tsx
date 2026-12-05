// What shows beside a cell that has a link or a comment thread.

import { Button } from "@/components/ui/button";
import { locale, t } from "../i18n";
import { Check, ExternalLink, Pencil, Trash2, Unlink } from "lucide-react";
import { useState } from "react";
import { reportMentions } from "../embed";
import type { CommentValue } from "../extras";
import { credentials, newId } from "../sync";
import { cellName } from "../types";
import { goTo } from "./formula-bar";
import { Popover } from "./kit";
import { MentionField } from "./mention-field";
import type { EditorCtx } from "./editor";

export function CellCard({
  ctx,
  row,
  col,
  pinned,
  onPin,
  onClose,
  onHover,
  onEditLink,
}: {
  ctx: EditorCtx;
  row: number;
  col: number;
  pinned: boolean;
  onPin: () => void;
  onClose: () => void;
  onHover: (over: boolean) => void;
  onEditLink: () => void;
}) {
  const { session, grid } = ctx;
  const [draft, setDraft] = useState("");
  const cell = session.cell(grid.sheet, row, col);
  const thread = session.extrasOf(grid.sheet, "comment").find((e) => e.value?.anchor?.r === row && e.value?.anchor?.c === col && !e.value.resolved);
  const value = thread?.value as CommentValue | undefined;
  const box = grid.cellClientBox(row, col);
  const me = session.me?.name ?? credentials().user;
  const ro = !session.canWrite;
  const mute = !session.canComment;
  if (!cell.link && !value && !pinned) return null;

  const send = () => {
    const text = draft.trim();
    if (!text) return;
    const item = { author: me, text, ts: Date.now() };
    const next: CommentValue = value ? { ...value, items: [...value.items, item] } : { anchor: { r: row, c: col }, items: [item] };
    if (session.apply([{ t: "extra", sheet: grid.sheet, kind: "comment", id: thread?.id ?? newId(), value: next }])) {
      reportMentions(text);
      setDraft("");
    }
  };

  return (
    <Popover anchor={{ x: box.x + box.w + 6, y: box.y, w: box.w + 12 }} side="right" onClose={onClose} modal={pinned} className="card">
      <div onMouseEnter={() => onHover(true)} onMouseLeave={() => onHover(false)} onMouseDown={() => !pinned && onPin()}>
        {cell.link && (
          <div className="card-link">
            {cell.link.type === "External" ? (
              <a href={safeHref(cell.link.target)} target="_blank" rel="noopener noreferrer">
                <ExternalLink size={14} /> <span>{cell.link.target}</span>
              </a>
            ) : (
              <button
                type="button"
                className="linklike"
                onClick={() => {
                  if (cell.link?.type === "Internal") goTo(ctx, cell.link.location);
                  onClose();
                }}
              >
                <ExternalLink size={14} /> <span>{cell.link.location}</span>
              </button>
            )}
            {!ro && (
              <>
                <Button variant="ghost" size="icon" className="icon-btn" title={t("Sửa liên kết")} aria-label={t("Sửa liên kết")} onClick={onEditLink}>
                  <Pencil size={14} />
                </Button>
                <Button variant="ghost" size="icon" className="icon-btn" title={t("Gỡ liên kết")} aria-label={t("Gỡ liên kết")} onClick={() => session.apply([{ t: "link", sheet: grid.sheet, row, col, link: null }])}>
                  <Unlink size={14} />
                </Button>
              </>
            )}
          </div>
        )}
        {(value || pinned) && (
          <div className="card-thread">
            <div className="card-head">
              <strong>{t("Nhận xét ·")}{" "}{cellName(row, col)}</strong>
              {value && !mute && (
                <span>
                  <Button variant="ghost" size="icon" className="icon-btn" title={t("Đánh dấu đã giải quyết")} aria-label={t("Đánh dấu đã giải quyết")} onClick={() => (session.apply([{ t: "extra", sheet: grid.sheet, kind: "comment", id: thread!.id, value: { ...value, resolved: true } }]), onClose())}>
                    <Check size={15} />
                  </Button>
                  {!ro && <Button variant="ghost" size="icon" className="icon-btn" title={t("Xoá chuỗi nhận xét")} aria-label={t("Xoá chuỗi nhận xét")} onClick={() => (session.apply([{ t: "extra", sheet: grid.sheet, kind: "comment", id: thread!.id, value: null }]), onClose())}>
                    <Trash2 size={14} />
                  </Button>}
                </span>
              )}
            </div>
            {value?.items.map((item, i) => (
              <div key={i} className="comment">
                <div className="comment-meta">
                  <b>{item.author}</b>
                  {/* Comments from a file carry no time. */}
                  {item.ts > 0 && <time>{new Date(item.ts).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" })}</time>}
                </div>
                <p>{item.text}</p>
              </div>
            ))}
            {!mute && (pinned || value) && (
              <div className="comment-new">
                <MentionField
                  multiline
                  autoFocus={pinned}
                  rows={2}
                  placeholder={value ? t("Trả lời…") : t("Viết nhận xét…")}
                  value={draft}
                  onFocus={() => !pinned && onPin()}
                  onValue={setDraft}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) send();
                    e.stopPropagation();
                  }}
                />
                <Button className="btn primary" disabled={draft.trim() === ""} onClick={send}>
                  {value ? t("Trả lời") : t("Nhận xét")}
                </Button>
              </div>
            )}
          </div>
        )}
      </div>
    </Popover>
  );
}

/** Only web and mail addresses are followed; anything else could run script. */
export function safeHref(target: string): string {
  const t = target.trim();
  if (/^(https?:|mailto:)/i.test(t)) return t;
  if (/^[a-z][a-z0-9+.-]*:/i.test(t)) return "about:blank";
  return `https://${t}`;
}
