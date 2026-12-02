// Picking an .xlsx or .docx file and making a document from it.

import { api } from "../sync";

export function importFile(onDone: (id: string) => void, onError: (text: string) => void) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".xlsx,.docx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet,application/vnd.openxmlformats-officedocument.wordprocessingml.document";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      const made = await api<{ id: string }>("/docs/import", { method: "POST", headers: { "content-type": "application/octet-stream" }, body: file }, { name: file.name });
      onDone(made.id);
    } catch (e) {
      onError(`Không nhập được tệp: ${(e as Error).message}`);
    }
  };
  input.click();
}
