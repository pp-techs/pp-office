import { Button } from "@/components/ui/button";
import { locale, t } from "../i18n";
import type { Editor } from "@tiptap/react";
import { Check, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useReducer, useState } from "react";
import { reportMentions } from "../embed";
import { commentsOf, readThreads, removeThread, reply, setResolved, type Thread } from "../text/comments";
import type { TextSession } from "../text-sync";
import { initials } from "./editor";
import { Panel } from "./kit";
import { MentionField } from "./mention-field";

/** Where each thread's text starts, so threads list in reading order. */
function positions(editor: Editor): Map<string, number> {
  const at = new Map<string, number>();
  editor.state.doc.descendants((node, pos) => {
    for (const m of node.marks) if (m.type.name === "comment" && !at.has(m.attrs.id)) at.set(m.attrs.id, pos);
  });
  return at;
}

export function CommentsPanel({
  session,
  editor,
  me,
  active,
  onActive,
  onClose,
  onAdd,
}: {
  session: TextSession;
  editor: Editor;
  me: string;
  active: string | null;
  onActive: (id: string | null) => void;
  onClose: () => void;
  onAdd: () => void;
}) {
  const [, bump] = useReducer((x: number) => x + 1, 0);
  const [showResolved, setShowResolved] = useState(false);

  useEffect(() => {
    const map = commentsOf(session.doc);
    map.observeDeep(bump);
    editor.on("update", bump);
    return () => {
      map.unobserveDeep(bump);
      editor.off("update", bump);
    };
  }, [session, editor]);

  // Marks the active thread's text on the page.
  useEffect(() => {
    const root = editor.view.dom;
    root.querySelectorAll(".comment-mark.active").forEach((el) => el.classList.remove("active"));
    if (active) root.querySelectorAll(`.comment-mark[data-comment="${CSS.escape(active)}"]`).forEach((el) => el.classList.add("active"));
  });

  const pos = positions(editor);
  const sorted = [...readThreads(session.doc)].sort((a, b) => (pos.get(a.id) ?? Infinity) - (pos.get(b.id) ?? Infinity) || a.ts - b.ts);
  const open = sorted.filter((t) => !t.resolved);
  const done = sorted.filter((t) => t.resolved);

  const goTo = (t: Thread) => {
    onActive(t.id);
    const p = pos.get(t.id);
    if (p != null) {
      editor.chain().setTextSelection(p + 1).scrollIntoView().run();
      editor.view.dom.querySelector(`.comment-mark[data-comment="${CSS.escape(t.id)}"]`)?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  };

  return (
    <Panel title={t("Nhận xét")} onClose={onClose}>
      {session.canComment && (
        <Button variant="outline" className="btn" onClick={onAdd}>
          {t("Thêm nhận xét cho đoạn đang chọn")}
        </Button>
      )}
      {open.length === 0 && <p className="muted">{t("Chưa có nhận xét nào đang mở. Chọn văn bản rồi bấm Ctrl+Alt+M để nhận xét.")}</p>}
      {open.map((t) => (
        <ThreadCard key={t.id} thread={t} session={session} me={me} active={t.id === active} orphan={!pos.has(t.id)} onFocus={() => goTo(t)} onDelete={() => (editor.commands.unsetComment(t.id), removeThread(session.doc, t.id))} />
      ))}
      {done.length > 0 && (
        <button type="button" className="linklike" onClick={() => setShowResolved(!showResolved)}>
          {showResolved ? "Ẩn" : t("Hiện")} {done.length}{" "}{t("nhận xét đã giải quyết")}
        </button>
      )}
      {showResolved &&
        done.map((t) => (
          <ThreadCard key={t.id} thread={t} session={session} me={me} active={t.id === active} orphan={!pos.has(t.id)} onFocus={() => goTo(t)} onDelete={() => (editor.commands.unsetComment(t.id), removeThread(session.doc, t.id))} />
        ))}
    </Panel>
  );
}

function ThreadCard({ thread, session, me, active, orphan, onFocus, onDelete }: { thread: Thread; session: TextSession; me: string; active: boolean; orphan: boolean; onFocus: () => void; onDelete: () => void }) {
  const [text, setText] = useState("");
  const when = (ts: number) => new Date(ts).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
  const send = () => {
    if (!text.trim()) return;
    reply(session.doc, thread.id, me, text.trim());
    reportMentions(text.trim());
    setText("");
  };
  return (
    <div className={`thread${active ? " active" : ""}${thread.resolved ? " resolved" : ""}`} onClick={onFocus}>
      <blockquote className="comment-quote">{orphan ? <em>{t("Đoạn văn đã bị xoá")}</em> : thread.quote.length > 120 ? thread.quote.slice(0, 120) + "…" : thread.quote}</blockquote>
      {thread.messages.map((m) => (
        <div key={m.id} className="thread-msg">
          <div className="thread-who">
            <span className="avatar small">{initials(m.author)}</span>
            <strong>{m.author}</strong>
            <span className="muted small">{when(m.ts)}</span>
          </div>
          <p>{m.text}</p>
        </div>
      ))}
      {session.canComment && (
        <div className="thread-actions" onClick={(e) => e.stopPropagation()}>
          {!thread.resolved && (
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
          <Button variant="ghost" size="icon" className="icon-btn" title={thread.resolved ? t("Mở lại") : t("Đánh dấu đã giải quyết")} aria-label={thread.resolved ? t("Mở lại") : t("Đánh dấu đã giải quyết")} onClick={() => setResolved(session.doc, thread.id, !thread.resolved)}>
            {thread.resolved ? <RotateCcw size={15} /> : <Check size={15} />}
          </Button>
          {session.canWrite && <Button variant="ghost" size="icon" className="icon-btn" title={t("Xoá nhận xét")} aria-label={t("Xoá nhận xét")} onClick={() => window.confirm(t("Xoá cả chuỗi nhận xét này?")) && onDelete()}>
            <Trash2 size={15} />
          </Button>}
        </div>
      )}
    </div>
  );
}
