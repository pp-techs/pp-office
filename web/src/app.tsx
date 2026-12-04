import { t } from "./i18n";
import { LoaderCircle } from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { api } from "./sync";
import { Home } from "./ui/home";

// Each editor loads only when a document of its kind is opened.
const Editor = lazy(() => import("./ui/editor").then((m) => ({ default: m.Editor })));
const TextEditor = lazy(() => import("./ui/text-editor").then((m) => ({ default: m.TextEditor })));

function docId(): string | null {
  return /^\/d\/([A-Za-z0-9_-]+)/.exec(location.pathname)?.[1] ?? null;
}

export function App() {
  const [id, setId] = useState<string | null>(docId);

  useEffect(() => {
    const pop = () => setId(docId());
    window.addEventListener("popstate", pop);
    return () => window.removeEventListener("popstate", pop);
  }, []);

  // The address keeps `?token=…` and `?user=…`: they say who is looking.
  const go = useCallback((next: string | null) => {
    history.pushState(null, "", (next ? `/d/${next}` : "/") + location.search);
    setId(next);
  }, []);
  const home = useCallback(() => go(null), [go]);

  return id ? <Document key={id} id={id} onHome={home} onOpen={go} /> : <Home onOpen={go} />;
}

/** Opens a document with the editor for its kind. */
function Document({ id, onHome, onOpen }: { id: string; onHome: () => void; onOpen: (id: string) => void }) {
  const [kind, setKind] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api<{ kind: string }>(`/docs/${id}`)
      .then((m) => setKind(m.kind))
      .catch((e) => setError(String(e?.message ?? e)));
  }, [id]);
  if (error) {
    return (
      <div className="center-screen">
        <p>{/not found/.test(error) ? t("Không tìm thấy tài liệu này.") : error}</p>
        <button type="button" className="btn primary" onClick={onHome}>
          {t("Về danh sách")}
        </button>
      </div>
    );
  }
  const loading = (
    <div className="center-screen">
      <LoaderCircle className="spin" size={28} />
    </div>
  );
  if (!kind) return loading;
  return <Suspense fallback={loading}>{kind === "text" ? <TextEditor id={id} onHome={onHome} onOpen={onOpen} /> : <Editor id={id} onHome={onHome} onOpen={onOpen} />}</Suspense>;
}
