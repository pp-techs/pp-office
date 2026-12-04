import { FileSpreadsheet, FileText, LayoutGrid, LoaderCircle, Plus, Search, Trash2, Upload } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../sync";
import { importFile } from "./import-file";

interface DocMeta {
  id: string;
  kind: "sheet" | "text";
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

  const create = async (kind: DocMeta["kind"]) => {
    setBusy(true);
    try {
      const name = kind === "text" ? "Tài liệu chưa đặt tên" : "Bảng tính chưa đặt tên";
      const made = await api<DocMeta>("/docs", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name, kind }) });
      onOpen(made.id);
    } catch (e) {
      setError(String((e as Error).message));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (doc: DocMeta) => {
    if (!window.confirm(`Xoá ${doc.kind === "text" ? "tài liệu" : "bảng tính"} “${doc.name}”?`)) return;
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
          <LayoutGrid size={26} /> <strong>PP Office</strong> <span>Tài liệu và bảng tính</span>
        </div>
        <label className="home-search">
          <Search size={16} />
          <input placeholder="Tìm theo tên" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Tìm theo tên" />
        </label>
      </header>
      <main className="home-main">
        <div className="home-actions">
          <button type="button" className="btn primary" onClick={() => void create("text")} disabled={busy}>
            <Plus size={16} /> Tài liệu mới
          </button>
          <button type="button" className="btn primary" onClick={() => void create("sheet")} disabled={busy}>
            <Plus size={16} /> Bảng tính mới
          </button>
          <button type="button" className="btn" onClick={() => importFile(onOpen, setError)}>
            <Upload size={16} /> Nhập tệp .xlsx hoặc .docx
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
        {docs && shown.length === 0 && <p className="muted">{docs.length === 0 ? "Chưa có gì ở đây. Tạo tài liệu hoặc bảng tính mới, hoặc nhập tệp .xlsx hay .docx để bắt đầu." : "Không có mục nào khớp."}</p>}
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
                    {d.kind === "text" ? <FileText size={18} className="kind-text" /> : <FileSpreadsheet size={18} />} {d.name}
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
