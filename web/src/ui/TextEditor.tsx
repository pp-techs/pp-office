import { EditorContent, useEditor, useEditorState, type Editor as Tiptap } from "@tiptap/react";
import { Cloud, CloudOff, FileText, History, LoaderCircle, Lock, MessageSquare } from "lucide-react";
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { api, apiUrl, credentials } from "../sync";
import { addThread, newCommentId, watchOpenThreads } from "../text/comments";
import { extensions } from "../text/extensions";
import { DEFAULT_PAGE, px, watchPage, writePage, type PageSetup } from "../text/page";
import { describeReport, takeReport, type Report } from "../text/report";
import { TextSession, uploadImage } from "../textSync";
import { initials, TitleInput } from "./Editor";
import { CommentsPanel } from "./TextComments";
import { TextHistory } from "./TextHistory";
import { importFile } from "./importFile";
import { CellSelection } from "@tiptap/pm/tables";
import { TextSelection } from "@tiptap/pm/state";
import { Dialog, keepFocus, MenuList, Popover, Prompt, type Anchor } from "./kit";
import { IndentDialog, PageSetupDialog, SpacingDialog, TableDialog } from "./TextDialogs";
import { DocMenuBar, tableItems, type DocActions } from "./TextMenus";
import { Ruler, VerticalRuler } from "./TextRuler";
import { PageFrames, type FramesControl } from "./PageFrames";
import { TextToolbar } from "./TextToolbar";
import { FindBar, LinkBubble, OutlinePanel, ShortcutsDialog, SpecialCharsDialog, WordCountDialog } from "./TextTools";

interface Meta {
  id: string;
  name: string;
  kind: string;
}

/** Marks the text of open comment threads; resolved and deleted ones show as plain text. */
function OpenComments({ session }: { session: TextSession }) {
  const [ids, setIds] = useState<string[]>([]);
  useEffect(() => watchOpenThreads(session.doc, setIds), [session]);
  if (!ids.length) return null;
  const sel = (extra: string) => ids.map((id) => `.doc-body .comment-mark${extra}[data-comment="${CSS.escape(id)}"]`).join(",");
  return (
    <style>{`${sel("")}{background:var(--comment);border-bottom-color:#e7c24a}${sel(".active")}{background:var(--comment-active)}`}</style>
  );
}

export function TextEditor({ id, onHome, onOpen }: { id: string; onHome: () => void; onOpen: (id: string) => void }) {
  const [session, setSession] = useState<TextSession | null>(null);
  const [meta, setMeta] = useState<Meta | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rev, setRev] = useState<number | null>(null);

  useEffect(() => {
    let dead = false;
    let opened: TextSession | null = null;
    setSession(null);
    setError(null);
    Promise.all([rev == null ? TextSession.open(id) : TextSession.at(id, rev), api<Meta>(`/docs/${id}`)])
      .then(([s, m]) => {
        if (dead) s.close();
        else {
          opened = s;
          setMeta(m);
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
          {rev == null ? "Về danh sách tài liệu" : "Quay lại bản hiện tại"}
        </button>
      </div>
    );
  }
  if (!session || !meta) {
    return (
      <div className="center-screen">
        <LoaderCircle className="spin" size={28} />
        <p>Đang mở tài liệu…</p>
      </div>
    );
  }
  return <Writer key={`${id}:${rev ?? "live"}`} session={session} initialName={meta.name} onHome={onHome} onOpen={onOpen} revision={rev} viewRevision={setRev} />;
}

export type TextDialog = { kind: "link"; href: string } | { kind: "comment"; quote: string } | { kind: "nameVersion" } | { kind: "pageSetup" } | { kind: "spacing" } | { kind: "wordCount" } | { kind: "special" } | { kind: "shortcuts" } | { kind: "table" } | { kind: "indent" };

/** A choice this person made about how they see documents, kept in the browser. */
function useLocalFlag(key: string, fallback: boolean): [boolean, () => void] {
  const [on, setOn] = useState(() => {
    try {
      const v = localStorage.getItem(key);
      return v == null ? fallback : v === "1";
    } catch {
      return fallback;
    }
  });
  const toggle = useCallback(() => {
    setOn((v) => {
      try {
        localStorage.setItem(key, v ? "0" : "1");
      } catch {
        /* not kept */
      }
      return !v;
    });
  }, [key]);
  return [on, toggle];
}

/** Whether the window is a phone's width, where the page fills it instead. */
function useNarrow() {
  const query = "(max-width: 720px)";
  const [narrow, setNarrow] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const m = window.matchMedia(query);
    const on = () => setNarrow(m.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, []);
  return narrow;
}

/** The page as the person last zoomed it; their own, not the document's. */
function savedZoom(): number {
  try {
    const z = Number(localStorage.getItem("pp-doc-zoom"));
    return z >= 25 && z <= 400 ? z : 100;
  } catch {
    return 100;
  }
}

function Writer({
  session,
  initialName,
  onHome,
  onOpen,
  revision,
  viewRevision,
}: {
  session: TextSession;
  initialName: string;
  onHome: () => void;
  onOpen: (id: string) => void;
  revision: number | null;
  viewRevision: (rev: number | null) => void;
}) {
  const [, bump] = useReducer((x: number) => x + 1, 0);
  const [name, setName] = useState(initialName);
  const [panel, setPanel] = useState<null | "comments" | "history">(null);
  const [dialog, setDialog] = useState<TextDialog | null>(null);
  const [toast, setToast] = useState<{ text: string; n: number } | null>(null);
  const [activeComment, setActiveComment] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const notice = useCallback((text: string) => setToast({ text, n: Date.now() }), []);
  // What a .docx import or export left out; stays until closed.
  const [note, setNote] = useState<string | null>(() => describeReport(takeReport(session.id), "nhập"));
  const [zoom, setZoomState] = useState(savedZoom);
  const setZoom = useCallback((z: number) => {
    setZoomState(z);
    try {
      localStorage.setItem("pp-doc-zoom", String(z));
    } catch {
      /* not kept */
    }
  }, []);
  const [page, setPage] = useState<PageSetup>(DEFAULT_PAGE);
  const [find, setFind] = useState<{ replace: boolean; n: number } | null>(null);
  const [outline, toggleOutline] = useLocalFlag("pp-doc-outline", false);
  // Print layout: the page shown as sheets of paper.
  const [pagedChoice, togglePaged] = useLocalFlag("pp-doc-paged", true);
  const narrow = useNarrow();
  const paged = pagedChoice && !narrow;
  const [rulerChoice, toggleRuler] = useLocalFlag("pp-doc-ruler", true);
  const ruler = rulerChoice && !narrow;
  const sheet = useRef<HTMLDivElement>(null);
  const [cellMenu, setCellMenu] = useState<Anchor | null>(null);
  const frames = useRef<FramesControl | null>(null);
  // The header or footer being edited: the toolbar works on it.
  const [partEditor, setPartEditor] = useState<Tiptap | null>(null);
  useEffect(() => watchPage(session.doc, setPage), [session]);

  const downloadDocx = useCallback(async () => {
    try {
      const res = await fetch(apiUrl(`/docs/${session.id}/export.docx`));
      if (!res.ok) throw new Error(`${res.status}`);
      const blob = await res.blob();
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${name.trim() || "Tài liệu"}.docx`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 10_000);
      let report: Report | null = null;
      try {
        report = JSON.parse(res.headers.get("x-report") ?? "null");
      } catch {
        /* no report */
      }
      setNote(describeReport(report, "xuất"));
    } catch (e) {
      notice(`Không xuất được .docx: ${(e as Error).message}`);
    }
  }, [session.id, name, notice]);
  const user = { name: session.me?.name ?? credentials().user, color: session.me?.color ?? "#0f7b55" };
  const editable = session.canWrite && !session.frozen;

  useEffect(() => {
    const offs = [session.on("status", bump), session.on("peers", bump), session.on("error", notice), session.on("renamed", setName)];
    return () => offs.forEach((f) => f());
  }, [session, notice]);

  useEffect(() => {
    document.title = `${name} – PP Office`;
  }, [name]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 4500);
    return () => clearTimeout(t);
  }, [toast]);

  const insertImages = useCallback(
    async (editor: Tiptap, files: File[], at?: number) => {
      for (const file of files) {
        try {
          const src = await uploadImage(session.id, file);
          const chain = editor.chain().focus();
          (at != null ? chain.insertContentAt(at, { type: "image", attrs: { src, alt: file.name } }) : chain.setImage({ src, alt: file.name })).run();
        } catch (e) {
          notice(String((e as Error).message));
        }
      }
    },
    [session.id, notice],
  );

  const editorRef = useRef<Tiptap | null>(null);
  const editor = useEditor(
    {
      extensions: extensions(session, user),
      editable,
      editorProps: {
        attributes: { class: "doc-body", spellcheck: "true", lang: "vi", "aria-label": "Nội dung tài liệu" },
        handlePaste: (_view, event) => {
          const files = [...(event.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
          if (!files.length || !editorRef.current) return false;
          void insertImages(editorRef.current, files);
          return true;
        },
        handleDrop: (view, event) => {
          const files = [...(event.dataTransfer?.files ?? [])].filter((f) => f.type.startsWith("image/"));
          if (!files.length || !editorRef.current) return false;
          const pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
          void insertImages(editorRef.current, files, pos);
          return true;
        },
        handleKeyDown: (_view, event) => {
          const mod = event.ctrlKey || event.metaKey;
          if (mod && event.key.toLowerCase() === "k") {
            event.preventDefault();
            openLink();
            return true;
          }
          if (mod && event.altKey && event.key.toLowerCase() === "m") {
            event.preventDefault();
            openComment();
            return true;
          }
          return false;
        },
      },
    },
    [session],
  );
  editorRef.current = editor;

  useEffect(() => {
    if (!editor) return;
    editor.commands.setPageMetrics(
      paged ? { height: px(page.height - page.top - page.bottom), top: px(page.top), right: px(page.right), bottom: px(page.bottom), left: px(page.left), zoom: zoom / 100 } : null,
    );
  }, [editor, paged, page, zoom]);

  // Right-click in a table: Google Docs' table menu instead of the browser's.
  const tableMenu = (e: React.MouseEvent) => {
    const ed = editorRef.current;
    if (!ed || !ed.isEditable || !(e.target as Element).closest?.(".doc-body td, .doc-body th")) return;
    e.preventDefault();
    const sel = ed.state.selection;
    const at = ed.view.posAtCoords({ left: e.clientX, top: e.clientY });
    if (at && !(sel instanceof CellSelection) && (at.pos < sel.from || at.pos > sel.to)) {
      ed.view.dispatch(ed.state.tr.setSelection(TextSelection.near(ed.state.doc.resolve(at.pos))));
    }
    ed.view.focus();
    setCellMenu({ x: e.clientX, y: e.clientY });
  };

  // A closed dialog hands the caret back to the page, where it was.
  const hadDialog = useRef(false);
  useEffect(() => {
    if (dialog) hadDialog.current = true;
    else if (hadDialog.current) {
      hadDialog.current = false;
      // Now, not a frame later: keys typed right away belong to the page.
      if (editor?.isEditable) editor.view.focus();
    }
  }, [dialog, editor]);

  const state = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      words: e?.storage.characterCount?.words() ?? 0,
      comment: (e?.getAttributes("comment").id as string | undefined) ?? null,
    }),
  });

  useEffect(() => {
    if (state?.comment) setActiveComment(state.comment);
  }, [state?.comment]);

  // The server names this person and gives a colour once connected.
  const me = session.me;
  useEffect(() => {
    if (me && editor && !session.frozen) editor.commands.updateUser({ name: me.name, color: me.color });
  }, [me, editor, session.frozen]);

  function openLink() {
    const e = editorRef.current;
    if (!e || !e.isEditable) return;
    setDialog({ kind: "link", href: (e.getAttributes("link").href as string | undefined) ?? "" });
  }

  function openComment() {
    const e = editorRef.current;
    if (!e || !session.canComment || session.frozen) return;
    // A page that cannot be typed into does not follow the browser's selection.
    const picked = window.getSelection();
    if (!e.isEditable && picked?.rangeCount && !picked.isCollapsed) {
      const range = picked.getRangeAt(0);
      if (e.view.dom.contains(range.commonAncestorContainer))
        e.commands.setTextSelection({ from: e.view.posAtDOM(range.startContainer, range.startOffset), to: e.view.posAtDOM(range.endContainer, range.endOffset) });
    }
    const { from, to, empty } = e.state.selection;
    if (empty) {
      notice("Chọn một đoạn văn bản để nhận xét.");
      return;
    }
    setDialog({ kind: "comment", quote: e.state.doc.textBetween(from, to, " ") });
  }

  // The editor's own shortcut does not reach a page that cannot be typed into.
  useEffect(() => {
    if (editable || !session.canComment || session.frozen) return;
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.altKey && event.code === "KeyM") {
        event.preventDefault();
        openComment();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const rename = async (n: string) => {
    try {
      const m = await api<Meta>(`/docs/${session.id}`, { method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: n }) });
      setName(m.name);
    } catch (e) {
      notice(String((e as Error).message));
    }
  };

  const newDoc = async () => {
    try {
      const made = await api<{ id: string }>("/docs", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: "Tài liệu chưa đặt tên", kind: "text" }) });
      window.open(`/d/${made.id}${location.search}`, "_blank");
    } catch (e) {
      notice(String((e as Error).message));
    }
  };

  const actions: DocActions | null = editor
    ? {
        editor,
        newDoc: () => void newDoc(),
        home: onHome,
        importFile: () => importFile(onOpen, notice),
        download: (kind) => (kind === "docx" ? void downloadDocx() : (location.href = apiUrl(`/docs/${session.id}/export.${kind}`))),
        pageSetup: () => setDialog({ kind: "pageSetup" }),
        history: () => setPanel("history"),
        comments: () => setPanel("comments"),
        link: openLink,
        image: () => fileInput.current?.click(),
        comment: openComment,
        zoom,
        setZoom,
        find: (replace) => setFind({ replace, n: Date.now() }),
        outline,
        toggleOutline,
        wordCount: () => setDialog({ kind: "wordCount" }),
        specialChars: () => setDialog({ kind: "special" }),
        shortcuts: () => setDialog({ kind: "shortcuts" }),
        tableProps: () => setDialog({ kind: "table" }),
        paged: pagedChoice,
        togglePaged,
        ruler: rulerChoice,
        toggleRuler,
        indentOptions: () => setDialog({ kind: "indent" }),
        headerFooter: (part) => frames.current?.edit(part),
        pageNumber: (part) => frames.current?.pageNumber(part),
      }
    : null;

  // Google Docs' keys for the tools, wherever the keyboard is on the page.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || dialog) return;
      const k = e.key.toLowerCase();
      const run = (f: () => void) => {
        e.preventDefault();
        e.stopPropagation();
        f();
      };
      if (k === "f" && !e.shiftKey && !e.altKey) run(() => setFind((f) => ({ replace: f?.replace ?? false, n: Date.now() })));
      else if (k === "h" && e.shiftKey && editable) run(() => setFind({ replace: true, n: Date.now() }));
      else if (k === "c" && e.shiftKey) run(() => setDialog({ kind: "wordCount" }));
      else if (k === "/" || e.code === "Slash") run(() => setDialog({ kind: "shortcuts" }));
    };
    document.addEventListener("keydown", key, true);
    return () => document.removeEventListener("keydown", key, true);
  }, [dialog, editable]);

  const peers = [...session.peers.values()];
  const status = session.frozen ? null : session.status === "online" ? (session.pending > 0 ? "saving" : "saved") : session.status;

  return (
    <div className="app doc-app">
      <header className="titlebar">
        <button type="button" className="logo doc-logo" onClick={onHome} title="Danh sách tài liệu" aria-label="Danh sách tài liệu">
          <FileText size={22} />
        </button>
        <div className="title-col">
          <div className="title-row">
            <TitleInput name={name} label="Tên tài liệu" disabled={!editable} onRename={(n) => void rename(n)} onDone={() => editor?.commands.focus()} />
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
          {actions && editable && <DocMenuBar actions={actions} onSpacing={() => setDialog({ kind: "spacing" })} />}
        </div>
        <div className="title-side">
          <div className="peers" aria-label="Người đang xem">
            {peers.slice(0, 6).map((peer) => (
              <span key={peer.id} className="avatar" style={{ background: peer.color }} title={peer.name}>
                {initials(peer.name)}
              </span>
            ))}
            {peers.length > 6 && <span className="avatar more">+{peers.length - 6}</span>}
          </div>
          {!session.frozen && (
            <>
              <button type="button" className={`btn${panel === "comments" ? " on" : ""}`} onMouseDown={keepFocus} onClick={() => setPanel(panel === "comments" ? null : "comments")}>
                <MessageSquare size={15} /> Nhận xét
              </button>
              <button type="button" className={`btn${panel === "history" ? " on" : ""}`} onMouseDown={keepFocus} onClick={() => setPanel(panel === "history" ? null : "history")}>
                <History size={15} /> Lịch sử
              </button>
            </>
          )}
        </div>
      </header>
      {note && (
        <div className="banner" role="status">
          {note}
          <button type="button" className="btn" onClick={() => setNote(null)}>
            Đóng
          </button>
        </div>
      )}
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
      {editor && editable && (
        <TextToolbar editor={partEditor ?? editor} onLink={openLink} onImage={() => fileInput.current?.click()} onComment={openComment} onSpacing={() => setDialog({ kind: "spacing" })} onTableProps={() => setDialog({ kind: "table" })} zoom={zoom} setZoom={setZoom} />
      )}
      <div className="main">
        {outline && editor && <OutlinePanel editor={editor} onClose={toggleOutline} />}
        {find && editor && <FindBar key="find" editor={editor} replace={find.replace} focusKey={find.n} onClose={() => setFind(null)} />}
        <div className="doc-col">
          {ruler && editor && editable && <Ruler editor={editor} page={page} sheet={sheet} onPage={(next) => writePage(session.doc, next)} />}
          <div className="doc-row">
          {ruler && paged && editor && editable && <VerticalRuler page={page} sheet={sheet} zoom={zoom} onPage={(next) => writePage(session.doc, next)} />}
          <div className="doc-scroll" onMouseDown={(e) => e.target === e.currentTarget && editor?.commands.focus("end")} onContextMenu={tableMenu}>
            <div
              ref={sheet}
              className={`doc-page${paged ? " paged" : ""}`}
              style={{
                // The paper inside the border: text width plus the margins.
                width: px(page.width - page.left - page.right),
                padding: `${px(page.top)}px ${px(page.right)}px ${px(page.bottom)}px ${px(page.left)}px`,
                zoom: zoom / 100,
                background: page.color ?? undefined,
              }}
            >
              <EditorContent editor={editor} />
              {editor && <PageFrames editor={editor} session={session} user={user} page={page} zoom={zoom} paged={paged} editable={editable} sheet={sheet} control={frames} onEditing={setPartEditor} />}
              <OpenComments session={session} />
            </div>
            <style>
              {`@page{size:${page.width}mm ${page.height}mm;margin:${page.top}mm ${page.right}mm ${page.bottom}mm ${page.left}mm}` +
                (page.color ? `@media print{html,body,.doc-scroll,.doc-page{background:${page.color}!important;print-color-adjust:exact;-webkit-print-color-adjust:exact}}` : "")}
            </style>
          </div>
          </div>
        </div>
        {panel === "comments" && editor && (
          <CommentsPanel session={session} editor={editor} me={user.name} active={activeComment} onActive={setActiveComment} onClose={() => setPanel(null)} onAdd={openComment} />
        )}
        {panel === "history" && <TextHistory session={session} onView={viewRevision} onName={() => setDialog({ kind: "nameVersion" })} onClose={() => setPanel(null)} />}
      </div>
      <footer className="doc-foot">
        <span>{state?.words ?? 0} từ</span>
      </footer>
      <input
        ref={fileInput}
        type="file"
        accept="image/png,image/jpeg,image/gif,image/webp"
        hidden
        multiple
        onChange={(e) => {
          const files = [...(e.target.files ?? [])];
          e.target.value = "";
          if (editor) void insertImages(editor, files);
        }}
      />
      {dialog?.kind === "link" && editor && (
        <LinkPrompt
          href={dialog.href}
          onClose={() => setDialog(null)}
          onSubmit={(href) => {
            const chain = editor.chain().focus().extendMarkRange("link");
            if (!href) chain.unsetLink().run();
            else if (editor.state.selection.empty && !editor.isActive("link")) chain.insertContent({ type: "text", text: href, marks: [{ type: "link", attrs: { href } }] }).run();
            else chain.setLink({ href }).run();
          }}
        />
      )}
      {dialog?.kind === "comment" && editor && (
        <CommentPrompt
          quote={dialog.quote}
          onClose={() => setDialog(null)}
          onSubmit={(text) => {
            const id = newCommentId();
            addThread(session.doc, id, dialog.quote, user.name, text);
            editor.chain().focus().setComment(id).run();
            setActiveComment(id);
            setPanel("comments");
          }}
        />
      )}
      {dialog?.kind === "nameVersion" && (
        <Prompt
          title="Đặt tên phiên bản"
          label="Tên phiên bản"
          initial=""
          onClose={() => setDialog(null)}
          onSubmit={async (label) => {
            try {
              await api(`/docs/${session.id}/versions`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ label }) });
              notice("Đã đặt tên phiên bản.");
              bump();
            } catch (e) {
              notice(String((e as Error).message));
            }
          }}
        />
      )}
      {dialog?.kind === "pageSetup" && <PageSetupDialog setup={page} onClose={() => setDialog(null)} onSave={(next) => writePage(session.doc, next)} />}
      {dialog?.kind === "spacing" && editor && <SpacingDialog editor={editor} onClose={() => setDialog(null)} />}
      {dialog?.kind === "wordCount" && editor && <WordCountDialog editor={editor} onClose={() => setDialog(null)} />}
      {dialog?.kind === "special" && editor && <SpecialCharsDialog editor={editor} onClose={() => setDialog(null)} />}
      {dialog?.kind === "shortcuts" && <ShortcutsDialog onClose={() => setDialog(null)} />}
      {dialog?.kind === "table" && editor && <TableDialog editor={editor} onClose={() => setDialog(null)} />}
      {dialog?.kind === "indent" && editor && <IndentDialog editor={editor} onClose={() => setDialog(null)} />}
      {cellMenu && editor && (
        <Popover anchor={cellMenu} onClose={() => setCellMenu(null)}>
          <MenuList items={tableItems(editor, () => setDialog({ kind: "table" }))} onClose={() => setCellMenu(null)} />
        </Popover>
      )}
      {editor && !dialog && <LinkBubble editor={editor} onEdit={openLink} />}
      {toast && (
        <div className="toast" role="status" key={toast.n}>
          {toast.text}
        </div>
      )}
    </div>
  );
}

function LinkPrompt({ href, onSubmit, onClose }: { href: string; onSubmit: (href: string) => void; onClose: () => void }) {
  const [value, setValue] = useState(href);
  const submit = () => {
    let v = value.trim();
    if (v && !/^[a-z][a-z0-9+.-]*:/i.test(v) && !v.startsWith("/") && !v.startsWith("#")) v = `https://${v}`;
    onClose();
    onSubmit(v);
  };
  return (
    <Dialog
      title="Liên kết"
      onClose={onClose}
      width={420}
      footer={
        <>
          {href && (
            <button type="button" className="btn left" onClick={() => (onClose(), onSubmit(""))}>
              Bỏ liên kết
            </button>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Huỷ
          </button>
          <button type="button" className="btn primary" onClick={submit}>
            Áp dụng
          </button>
        </>
      }
    >
      <label className="field">
        <span>Địa chỉ</span>
        <input autoFocus value={value} placeholder="https://…" onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), submit())} />
      </label>
    </Dialog>
  );
}

function CommentPrompt({ quote, onSubmit, onClose }: { quote: string; onSubmit: (text: string) => void; onClose: () => void }) {
  const [value, setValue] = useState("");
  const submit = () => {
    if (!value.trim()) return;
    onClose();
    onSubmit(value.trim());
  };
  return (
    <Dialog
      title="Thêm nhận xét"
      onClose={onClose}
      width={420}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Huỷ
          </button>
          <button type="button" className="btn primary" onClick={submit} disabled={!value.trim()}>
            Nhận xét
          </button>
        </>
      }
    >
      <blockquote className="comment-quote">{quote.length > 200 ? quote.slice(0, 200) + "…" : quote}</blockquote>
      <label className="field">
        <span>Nhận xét</span>
        <textarea autoFocus rows={4} value={value} onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && (e.preventDefault(), submit())} />
      </label>
    </Dialog>
  );
}
