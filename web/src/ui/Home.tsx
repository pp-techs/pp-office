import { FileSpreadsheet, LoaderCircle, Plus, Search, Trash2, Upload } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../sync";
import { importXlsx } from "./menus";

interface DocMeta {
  id: string;
  name: string;
  rev: number;
  created_at: number;
  updated_at: number;
}

export function Home({ onOpen }: { onOpen: (id: string) => void }) {
  const [docs, setDocs] = useState<DocMeta[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);

  const load = () =>
    api<{ docs: DocMeta[] }>("/docs")
      .then((r) => setDocs(r.docs))
      .catch((e) => setError(String(e.message ?? e)));

  useEffect(() => {
    document.title = "PP Office";
    void load();
  }, []);

  const create = async () => {
    setBusy(true);
    try {
      const made = await api<DocMeta>("/docs", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: "Bảng tính chưa đặt tên" }) });
      onOpen(made.id);
    } catch (e) {
      setError(String((e as Error).message));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (doc: DocMeta) => {
    if (!window.confirm(`Xoá bảng tính “${doc.name}”?`)) return;
    try {
      await api(`/docs/${doc.id}`, { method: "DELETE" });
      void load();
    } catch (e) {
      setError(String((e as Error).message));
    }
  };

  const shown = (docs ?? []).filter((d) => d.name.toLowerCase().includes(query.toLowerCase())).sort((a, b) => b.updated_at - a.updated_at);

  return (
    <div className="home">
      <header className="home-head">
        <div className="home-brand">
          <FileSpreadsheet size={26} /> <strong>PP Office</strong> <span>Bảng tính</span>
        </div>
        <label className="home-search">
          <Search size={16} />
          <input placeholder="Tìm bảng tính" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Tìm bảng tính" />
        </label>
      </header>
      <main className="home-main">
        <div className="home-actions">
          <button type="button" className="btn primary" onClick={create} disabled={busy}>
            <Plus size={16} /> Bảng tính mới
          </button>
          <button type="button" className="btn" onClick={() => importXlsx(onOpen, setError)}>
            <Upload size={16} /> Nhập tệp .xlsx
          </button>
        </div>
        {error && (
          <p className="home-error" role="alert">
            {error}
          </p>
        )}
        {!docs && !error && (
          <p className="muted">
            <LoaderCircle size={16} className="spin" /> Đang tải…
          </p>
        )}
        {docs && shown.length === 0 && <p className="muted">{docs.length === 0 ? "Chưa có bảng tính nào. Tạo một bảng mới hoặc nhập tệp .xlsx để bắt đầu." : "Không có bảng tính nào khớp."}</p>}
        {shown.length > 0 && (
          <table className="home-list">
            <thead>
              <tr>
                <th>Tên</th>
                <th>Sửa lần cuối</th>
                <th>Số thay đổi</th>
                <th aria-label="Thao tác" />
              </tr>
            </thead>
            <tbody>
              {shown.map((d) => (
                <tr key={d.id} onClick={() => onOpen(d.id)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && onOpen(d.id)}>
                  <td>
                    <FileSpreadsheet size={18} /> {d.name}
                  </td>
                  <td>{new Date(d.updated_at).toLocaleString("vi-VN", { dateStyle: "medium", timeStyle: "short" })}</td>
                  <td>{d.rev}</td>
                  <td>
                    <button
                      type="button"
                      className="icon-btn"
                      title="Xoá"
                      aria-label={`Xoá ${d.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        void remove(d);
                      }}
                    >
                      <Trash2 size={15} />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </main>
    </div>
  );
}
