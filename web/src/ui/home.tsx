import { Button } from "@/components/ui/button";
import { locale, t } from "../i18n";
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
      const name = kind === "text" ? t("Tài liệu chưa đặt tên") : t("Bảng tính chưa đặt tên");
      const made = await api<DocMeta>("/docs", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name, kind }) });
      onOpen(made.id);
    } catch (e) {
      setError(String((e as Error).message));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (doc: DocMeta) => {
    if (!window.confirm(t("Xoá {} “{}”?", doc.kind === "text" ? t("tài liệu") : t("bảng tính"), doc.name))) return;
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
          <LayoutGrid size={26} /> <strong>{t("PP Office")}</strong> <span>{t("Tài liệu và bảng tính")}</span>
        </div>
        <label className="home-search">
          <Search size={16} />
          <input placeholder={t("Tìm theo tên")} value={query} onChange={(e) => setQuery(e.target.value)} aria-label={t("Tìm theo tên")} />
        </label>
      </header>
      <main className="home-main">
        <div className="home-actions">
          <Button className="btn primary" onClick={() => void create("text")} disabled={busy}>
            <Plus size={16} />{" "}{t("Tài liệu mới")}
          </Button>
          <Button className="btn primary" onClick={() => void create("sheet")} disabled={busy}>
            <Plus size={16} />{" "}{t("Bảng tính mới")}
          </Button>
          <Button variant="outline" className="btn" onClick={() => importFile(onOpen, setError)}>
            <Upload size={16} />{" "}{t("Nhập tệp .xlsx, .docx hoặc .csv")}
          </Button>
        </div>
        {error && (
          <p className="home-error" role="alert">
            {error}
          </p>
        )}
        {!docs && !error && (
          <p className="muted">
            <LoaderCircle size={16} className="spin" />{" "}{t("Đang tải…")}
          </p>
        )}
        {docs && shown.length === 0 && <p className="muted">{docs.length === 0 ? t("Chưa có gì ở đây. Tạo tài liệu hoặc bảng tính mới, hoặc nhập tệp .xlsx, .docx hay .csv để bắt đầu.") : t("Không có mục nào khớp.")}</p>}
        {shown.length > 0 && (
          <table className="home-list">
            <thead>
              <tr>
                <th>{t("Tên")}</th>
                <th>{t("Sửa lần cuối")}</th>
                <th>{t("Số thay đổi")}</th>
                <th aria-label={t("Thao tác")} />
              </tr>
            </thead>
            <tbody>
              {shown.map((d) => (
                <tr key={d.id} onClick={() => onOpen(d.id)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && onOpen(d.id)}>
                  <td>
                    {d.kind === "text" ? <FileText size={18} className="kind-text" /> : <FileSpreadsheet size={18} />} {d.name}
                  </td>
                  <td>{new Date(d.updated_at).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" })}</td>
                  <td>{d.rev}</td>
                  <td>
                    <Button variant="ghost" size="icon"
                     
                      className="icon-btn"
                      title={t("Xoá")}
                      aria-label={t("Xoá {}", d.name)}
                      onClick={(e) => {
                        e.stopPropagation();
                        void remove(d);
                      }}
                    >
                      <Trash2 size={15} />
                    </Button>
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
