// The cloud beside a document's name, as in Google Docs: an icon alone, with
// the words on hover and for screen readers.

import { t } from "../i18n";
import { Cloud, CloudCheck, CloudOff, CloudUpload } from "lucide-react";

export function SaveState({ status, pending }: { status: "saved" | "saving" | "connecting" | "offline"; pending: number }) {
  const Icon = { saved: CloudCheck, saving: CloudUpload, connecting: Cloud, offline: CloudOff }[status];
  const words = {
    saved: t("Đã lưu"),
    saving: t("Đang lưu…"),
    connecting: t("Đang kết nối…"),
    offline: t("Mất kết nối{}", pending > 0 ? t(" · {} thay đổi chờ gửi", pending) : ""),
  }[status];
  const title = status === "offline" ? t("{}. Thay đổi được giữ lại và gửi khi có kết nối", words) : words;
  return (
    <span className={`save-state icon ${status}`} role="status" title={title}>
      <Icon size={17} aria-hidden />
      <span className="sr-only">{words}</span>
    </span>
  );
}
