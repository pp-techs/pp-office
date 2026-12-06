// Editing or only viewing, for whoever may write: Google's mode button.

import { Eye, Pencil } from "lucide-react";
import { t } from "../i18n";
import { Drop } from "./kit";

export function ModeMenu({ session }: { session: { granted: boolean; viewing: boolean; frozen: boolean; setViewing: (on: boolean) => void } }) {
  if (!session.granted || session.frozen) return null;
  const view = session.viewing;
  return (
    <Drop
      title={t("Chế độ")}
      label={view ? <Eye /> : <Pencil />}
      items={[
        { label: t("Chỉnh sửa"), hint: t("Sửa trực tiếp"), icon: <Pencil />, checked: !view, onClick: () => session.setViewing(false) },
        { label: t("Xem"), hint: t("Đọc mà không sửa nhầm"), icon: <Eye />, checked: view, onClick: () => session.setViewing(true) },
      ]}
    />
  );
}
