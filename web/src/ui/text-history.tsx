import { Button } from "@/components/ui/button";
import { locale, t } from "../i18n";
import { Bookmark } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../sync";
import type { TextSession } from "../text-sync";
import { Panel } from "./kit";

interface Entry {
  rev: number;
  author: string;
  ts: number;
}

interface Group {
  from: number;
  to: number;
  author: string;
  ts: number;
  label?: string;
}

/** Edits by one author with little time between them read as one entry. */
function group(entries: Entry[], versions: { rev: number; label: string }[]): Group[] {
  const named = new Map(versions.map((v) => [v.rev, v.label]));
  const out: Group[] = [];
  for (const e of entries) {
    const last = out[out.length - 1];
    if (last && last.author === e.author && last.ts - e.ts < 10 * 60 * 1000 && !named.has(e.rev) && last.from - 1 === e.rev) {
      last.from = e.rev;
    } else {
      out.push({ from: e.rev, to: e.rev, author: e.author, ts: e.ts, label: named.get(e.rev) });
    }
  }
  return out;
}

export function TextHistory({ session, onView, onName, onClose }: { session: TextSession; onView: (rev: number) => void; onName: () => void; onClose: () => void }) {
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [versions, setVersions] = useState<{ rev: number; ts: number; label: string }[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(true);

  const load = async (before?: number) => {
    try {
      const res = await api<{ entries: Entry[]; versions: { rev: number; ts: number; label: string }[] }>(`/docs/${session.id}/history`, undefined, { limit: "300", ...(before ? { before: String(before) } : {}) });
      setEntries((old) => (before && old ? [...old, ...res.entries] : res.entries));
      setVersions(res.versions);
      setMore(res.entries.length === 300);
    } catch (e) {
      setError(String((e as Error).message));
    }
  };

  useEffect(() => {
    void load();
    // Loaded once per opening; "Tải thêm" pages further back.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session.id]);

  const groups = entries ? group(entries, versions) : [];
  return (
    <Panel title={t("Lịch sử phiên bản")} onClose={onClose}>
      <Button variant="outline" className="btn" disabled={!session.canWrite} onClick={onName}>
        <Bookmark size={15} />{" "}{t("Đặt tên phiên bản hiện tại")}
      </Button>
      {error && <p className="muted">{error}</p>}
      {!entries && !error && <p className="muted">{t("Đang tải…")}</p>}
      {entries && groups.length === 0 && <p className="muted">{t("Chưa có thay đổi nào.")}</p>}
      <div className="history">
        {groups.map((g) => (
          <button key={g.to} type="button" className="history-item" onClick={() => onView(g.to)} title={t("Xem tài liệu ở thời điểm này")}>
            <span className="history-time">
              {new Date(g.ts).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" })}
              {g.label && <em>{g.label}</em>}
            </span>
            <span className="history-who">
              {g.author} · {g.to - g.from + 1}{" "}{t("thay đổi")}
            </span>
          </button>
        ))}
      </div>
      {entries && more && (
        <button type="button" className="linklike" onClick={() => void load(entries[entries.length - 1]?.rev)}>
          {t("Tải thêm")}
        </button>
      )}
      <p className="muted small">{t("Bấm vào một mốc để xem tài liệu lúc đó; từ đó có thể tạo bản sao.")}</p>
    </Panel>
  );
}
