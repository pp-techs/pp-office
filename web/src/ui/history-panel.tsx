import { Bookmark } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../sync";
import { Panel } from "./kit";
import type { EditorCtx } from "./editor";

interface Entry {
  rev: number;
  author: string;
  ts: number;
  tx: { t: string }[] | null;
}

interface Group {
  from: number;
  to: number;
  author: string;
  ts: number;
  kinds: Set<string>;
  label?: string;
}

const WHAT: Record<string, string> = {
  input: "nhập dữ liệu",
  cells: "ghi ô",
  clear: "xoá nội dung",
  restore: "hoàn tác",
  formulas: "hoàn tác",
  style: "định dạng",
  border: "đường viền",
  insertRows: "chèn hàng",
  deleteRows: "xoá hàng",
  insertCols: "chèn cột",
  deleteCols: "xoá cột",
  rowHeight: "đổi chiều cao hàng",
  colWidth: "đổi chiều rộng cột",
  hideRows: "ẩn/hiện hàng",
  hideCols: "ẩn/hiện cột",
  freeze: "cố định",
  merge: "gộp ô",
  unmerge: "huỷ gộp",
  addSheet: "thêm trang tính",
  deleteSheet: "xoá trang tính",
  renameSheet: "đổi tên trang tính",
  moveSheet: "di chuyển trang tính",
  dupSheet: "nhân bản trang tính",
  sheetColor: "đổi màu trang tính",
  hideSheet: "ẩn/hiện trang tính",
  gridlines: "đường lưới",
  nameSet: "dải ô được đặt tên",
  cfAdd: "định dạng có điều kiện",
  cfUpdate: "định dạng có điều kiện",
  cfDelete: "định dạng có điều kiện",
  link: "liên kết",
  autofill: "điền tự động",
  paste: "dán",
  sort: "sắp xếp",
  extra: "biểu đồ, bộ lọc hoặc nhận xét",
  workbookName: "đổi tên bảng tính",
};

/** Edits by one author with little time between them read as one entry. */
function group(entries: Entry[], versions: { rev: number; label: string }[]): Group[] {
  const named = new Map(versions.map((v) => [v.rev, v.label]));
  const out: Group[] = [];
  for (const e of entries) {
    const last = out[out.length - 1];
    const kinds = (e.tx ?? []).map((op) => op.t);
    // Entries come newest first; a named version always starts a group.
    if (last && last.author === e.author && last.ts - e.ts < 10 * 60 * 1000 && !named.has(e.rev) && out.length > 0 && last.from - 1 === e.rev) {
      last.from = e.rev;
      last.ts = Math.max(last.ts, e.ts);
      kinds.forEach((k) => last.kinds.add(k));
    } else {
      out.push({ from: e.rev, to: e.rev, author: e.author, ts: e.ts, kinds: new Set(kinds), label: named.get(e.rev) });
    }
  }
  return out;
}

export function HistoryPanel({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, ui } = ctx;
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

  const rev = session.wb.rev();
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session.id, rev]);

  const groups = entries ? group(entries, versions) : [];
  return (
    <Panel title="Lịch sử phiên bản" onClose={onClose}>
      <button type="button" className="btn" disabled={!session.canWrite} onClick={() => ui.dialog({ kind: "nameVersion" })}>
        <Bookmark size={15} /> Đặt tên phiên bản hiện tại
      </button>
      {error && <p className="muted">{error}</p>}
      {!entries && !error && <p className="muted">Đang tải…</p>}
      {entries && groups.length === 0 && <p className="muted">Chưa có thay đổi nào.</p>}
      <div className="history">
        {groups.map((g) => (
          <button key={g.to} type="button" className="history-item" onClick={() => ui.viewRevision(g.to)} title="Xem bảng tính ở thời điểm này">
            <span className="history-time">
              {new Date(g.ts).toLocaleString("vi-VN", { dateStyle: "medium", timeStyle: "short" })}
              {g.label && <em>{g.label}</em>}
            </span>
            <span className="history-who">
              {g.author} · {g.to - g.from + 1} thay đổi
            </span>
            <span className="history-what">
              {[...new Set([...g.kinds].map((k) => WHAT[k] ?? k))].slice(0, 4).join(", ")}
            </span>
          </button>
        ))}
      </div>
      {entries && more && (
        <button type="button" className="linklike" onClick={() => void load(entries[entries.length - 1]?.rev)}>
          Tải thêm
        </button>
      )}
      <p className="muted small">Bấm vào một mốc để xem bảng tính lúc đó; từ đó có thể tạo bản sao.</p>
    </Panel>
  );
}
