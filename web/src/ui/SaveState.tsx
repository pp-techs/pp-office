// The cloud beside a document's name, as in Google Docs: an icon alone, with
// the words on hover and for screen readers.

import { Cloud, CloudCheck, CloudOff, CloudUpload } from "lucide-react";

export function SaveState({ status, pending }: { status: "saved" | "saving" | "connecting" | "offline"; pending: number }) {
  const Icon = { saved: CloudCheck, saving: CloudUpload, connecting: Cloud, offline: CloudOff }[status];
  const words = {
    saved: "Đã lưu",
    saving: "Đang lưu…",
    connecting: "Đang kết nối…",
    offline: `Mất kết nối${pending > 0 ? ` · ${pending} thay đổi chờ gửi` : ""}`,
  }[status];
  const title = status === "offline" ? `${words}. Thay đổi được giữ lại và gửi khi có kết nối` : words;
  return (
    <span className={`save-state icon ${status}`} role="status" title={title}>
      <Icon size={17} aria-hidden />
      <span className="sr-only">{words}</span>
    </span>
  );
}
