// One comment thread in the side panel, the same in both editors.

import { Button } from "@/components/ui/button";
import { Check, RotateCcw, Trash2 } from "lucide-react";
import { useState } from "react";
import { reportMentions } from "../embed";
import { locale, t } from "../i18n";
import { initials } from "./kit";
import { MentionField } from "./mention-field";

export function ThreadCard({
  quote,
  messages,
  resolved,
  active,
  canComment,
  canDelete,
  onFocus,
  onReply,
  onResolve,
  onDelete,
}: {
  /** What the thread is about: the text it marks, or the cell. */
  quote: React.ReactNode;
  messages: { author: string; ts: number; text: string }[];
  resolved: boolean;
  active: boolean;
  canComment: boolean;
  canDelete: boolean;
  onFocus: () => void;
  onReply: (text: string) => void;
  onResolve: (resolved: boolean) => void;
  onDelete: () => void;
}) {
  const [text, setText] = useState("");
  const when = (ts: number) => new Date(ts).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
  const send = () => {
    if (!text.trim()) return;
    onReply(text.trim());
    reportMentions(text.trim());
    setText("");
  };
  const resolve = resolved ? t("Mở lại") : t("Đánh dấu đã giải quyết");
  return (
    <div className={`thread${active ? " active" : ""}${resolved ? " resolved" : ""}`} onClick={onFocus}>
      <blockquote className="comment-quote">{quote}</blockquote>
      {messages.map((m, i) => (
        <div key={i} className="thread-msg">
          <div className="thread-who">
            <span className="avatar small">{initials(m.author)}</span>
            <strong>{m.author}</strong>
            {/* Comments from a file carry no time. */}
            {m.ts > 0 && <span className="muted small">{when(m.ts)}</span>}
          </div>
          <p>{m.text}</p>
        </div>
      ))}
      {canComment && (
        <div className="thread-actions" onClick={(e) => e.stopPropagation()}>
          {!resolved && (
            <MentionField
              value={text}
              placeholder={t("Trả lời…")}
              aria-label={t("Trả lời")}
              onValue={setText}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.nativeEvent.isComposing) send();
              }}
            />
          )}
          <Button variant="ghost" size="icon" className="icon-btn" title={resolve} aria-label={resolve} onClick={() => onResolve(!resolved)}>
            {resolved ? <RotateCcw size={15} /> : <Check size={15} />}
          </Button>
          {canDelete && (
            <Button variant="ghost" size="icon" className="icon-btn" title={t("Xoá nhận xét")} aria-label={t("Xoá nhận xét")} onClick={() => window.confirm(t("Xoá cả chuỗi nhận xét này?")) && onDelete()}>
              <Trash2 size={15} />
            </Button>
          )}
        </div>
      )}
    </div>
  );
}
