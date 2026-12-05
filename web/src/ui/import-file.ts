// Picking an .xlsx, .docx, .csv or .tsv file and making a document from it.

import { t } from "../i18n";
import { api } from "../sync";
import { rememberReport, type Report } from "../text/report";

export function importFile(onDone: (id: string) => void, onError: (text: string) => void) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".xlsx,.docx,.csv,.tsv,text/csv,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet,application/vnd.openxmlformats-officedocument.wordprocessingml.document";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      const made = await api<{ id: string; report?: Report }>("/docs/import", { method: "POST", headers: { "content-type": "application/octet-stream" }, body: file }, { name: file.name });
      rememberReport(made.id, made.report);
      onDone(made.id);
    } catch (e) {
      onError(t("Không nhập được tệp: {}", (e as Error).message));
    }
  };
  input.click();
}
