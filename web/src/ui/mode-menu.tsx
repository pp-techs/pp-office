// Editing or only viewing, for whoever may write: Google's mode button.

import { Check, ChevronDown, Eye, Pencil } from "lucide-react";
import { t } from "../i18n";
import { Drop } from "./kit";

export function ModeMenu({ session }: { session: { granted: boolean; viewing: boolean; frozen: boolean; setViewing: (on: boolean) => void } }) {
  if (!session.granted || session.frozen) return null;
  const view = session.viewing;
  return (
    <Drop
      className="mode-btn"
      title={t("Chế độ")}
      label={
        <>
          {view ? <Eye size={16} /> : <Pencil size={16} />}
          <span>{view ? t("Xem") : t("Chỉnh sửa")}</span>
          <ChevronDown size={14} />
        </>
      }
      items={[
        { label: t("Chỉnh sửa"), hint: t("Sửa trực tiếp"), icon: <Pencil size={15} />, checked: !view, onClick: () => session.setViewing(false) },
        { label: t("Xem"), hint: t("Đọc mà không sửa nhầm"), icon: <Eye size={15} />, checked: view, onClick: () => session.setViewing(true) },
      ]}
    />
  );
}
