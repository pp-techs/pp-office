// Comment threads of a text document. Each thread is a Y.Map in the
// document's `comments` map, so threads travel, merge and stay in history with
// the text. Replies are a Y.Array: two people replying at once both land.
//
// Shape (read by the server too): comments[id] = { quote, author, ts,
// resolved, messages: [{ id, author, ts, text }] }.

import * as Y from "yjs";

export interface Message {
  id: string;
  author: string;
  ts: number;
  text: string;
}

export interface Thread {
  id: string;
  quote: string;
  author: string;
  ts: number;
  resolved: boolean;
  messages: Message[];
}

export const commentsOf = (doc: Y.Doc) => doc.getMap<Y.Map<unknown>>("comments");

export function newCommentId(): string {
  return "c" + Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4);
}

export function readThreads(doc: Y.Doc): Thread[] {
  const out: Thread[] = [];
  commentsOf(doc).forEach((t, id) => {
    if (!(t instanceof Y.Map)) return;
    const messages = t.get("messages");
    out.push({
      id,
      quote: String(t.get("quote") ?? ""),
      author: String(t.get("author") ?? ""),
      ts: Number(t.get("ts") ?? 0),
      resolved: t.get("resolved") === true,
      messages: messages instanceof Y.Array ? (messages.toArray() as Message[]) : [],
    });
  });
  return out;
}

/** Ids of threads that are not resolved, kept current. */
export function watchOpenThreads(doc: Y.Doc, onChange: (ids: string[]) => void): () => void {
  const map = commentsOf(doc);
  const emit = () => onChange(readThreads(doc).filter((t) => !t.resolved).map((t) => t.id));
  map.observeDeep(emit);
  emit();
  return () => map.unobserveDeep(emit);
}

export function addThread(doc: Y.Doc, id: string, quote: string, author: string, text: string) {
  doc.transact(() => {
    const t = new Y.Map<unknown>();
    commentsOf(doc).set(id, t);
    t.set("quote", quote.slice(0, 500));
    t.set("author", author);
    t.set("ts", Date.now());
    t.set("resolved", false);
    const messages = new Y.Array<Message>();
    t.set("messages", messages);
    messages.push([{ id: newCommentId(), author, ts: Date.now(), text }]);
  });
}

export function reply(doc: Y.Doc, id: string, author: string, text: string) {
  const messages = commentsOf(doc).get(id)?.get("messages");
  if (messages instanceof Y.Array) messages.push([{ id: newCommentId(), author, ts: Date.now(), text }]);
}

export function setResolved(doc: Y.Doc, id: string, resolved: boolean) {
  commentsOf(doc).get(id)?.set("resolved", resolved);
}

export function removeThread(doc: Y.Doc, id: string) {
  commentsOf(doc).delete(id);
}
