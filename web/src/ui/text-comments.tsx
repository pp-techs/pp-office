import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import type { Editor } from "@tiptap/react";
import { useEffect, useReducer, useState } from "react";
import { commentsOf, readThreads, removeThread, reply, setResolved, type Thread } from "../text/comments";
import type { TextSession } from "../text-sync";
import { ThreadCard } from "./comment-thread";
import { Panel } from "./kit";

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

  const card = (thread: Thread) => (
    <ThreadCard
      key={thread.id}
      quote={!pos.has(thread.id) ? <em>{t("Đoạn văn đã bị xoá")}</em> : thread.quote.length > 120 ? thread.quote.slice(0, 120) + "…" : thread.quote}
      messages={thread.messages}
      resolved={thread.resolved}
      active={thread.id === active}
      canComment={session.canComment}
      canDelete={session.canWrite}
      onFocus={() => goTo(thread)}
      onReply={(text) => reply(session.doc, thread.id, me, text)}
      onResolve={(resolved) => setResolved(session.doc, thread.id, resolved)}
      onDelete={() => (editor.commands.unsetComment(thread.id), removeThread(session.doc, thread.id))}
    />
  );

  return (
    <Panel title={t("Nhận xét")} onClose={onClose}>
      {session.canComment && (
        <Button variant="outline" className="btn" onClick={onAdd}>
          {t("Thêm nhận xét cho đoạn đang chọn")}
        </Button>
      )}
      {open.length === 0 && <p className="muted">{t("Chưa có nhận xét nào đang mở. Chọn văn bản rồi bấm Ctrl+Alt+M để nhận xét.")}</p>}
      {open.map(card)}
      {done.length > 0 && (
        <button type="button" className="linklike" onClick={() => setShowResolved(!showResolved)}>
          {showResolved ? t("Ẩn") : t("Hiện")} {done.length}{" "}{t("nhận xét đã giải quyết")}
        </button>
      )}
      {showResolved && done.map(card)}
    </Panel>
  );
}
