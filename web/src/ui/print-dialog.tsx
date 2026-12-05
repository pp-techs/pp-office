// What Google Sheets asks before printing: which way the paper lies and what
// goes on it. The browser's own dialog follows.

import { useState } from "react";
import { Button } from "@/components/ui/button";
import { t } from "../i18n";
import type { EditorCtx } from "./editor";
import { Dialog } from "./kit";
import { printSheet } from "./print";

export function PrintDialog({ ctx, onClose }: { ctx: EditorCtx; onClose: () => void }) {
  const { session, grid, ui } = ctx;
  const [landscape, setLandscape] = useState(false);
  const [fitWidth, setFitWidth] = useState(false);
  const [gridlines, setGridlines] = useState(() => session.layout(grid.sheet)?.gridlines ?? true);

  const print = () => {
    onClose();
    if (!printSheet(session, grid.sheet, { landscape, fitWidth, gridlines })) ui.notice(t("Trang tính quá lớn để in. Hãy tải xuống rồi in từ ứng dụng khác."));
  };
  const check = (label: string, value: boolean, set: (v: boolean) => void) => (
    <label className="check">
      <input type="checkbox" checked={value} onChange={(e) => set(e.target.checked)} />
      {label}
    </label>
  );

  return (
    <Dialog
      title={t("In trang tính")}
      onClose={onClose}
      footer={
        <>
          <Button variant="outline" className="btn" onClick={onClose}>
            {t("Huỷ")}
          </Button>
          <Button className="btn primary" onClick={print}>
            {t("In")}
          </Button>
        </>
      }
    >
      <label className="field">
        <span>{t("Hướng giấy")}</span>
        <select value={landscape ? "landscape" : "portrait"} onChange={(e) => setLandscape(e.target.value === "landscape")}>
          <option value="portrait">{t("Dọc")}</option>
          <option value="landscape">{t("Ngang")}</option>
        </select>
      </label>
      {check(t("Vừa bề ngang trang"), fitWidth, setFitWidth)}
      {check(t("Hiện đường lưới"), gridlines, setGridlines)}
    </Dialog>
  );
}
