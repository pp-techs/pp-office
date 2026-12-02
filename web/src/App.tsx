import { useCallback, useEffect, useState } from "react";
import { Editor } from "./ui/Editor";
import { Home } from "./ui/Home";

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

  return id ? <Editor id={id} onHome={home} onOpen={go} /> : <Home onOpen={go} />;
}
