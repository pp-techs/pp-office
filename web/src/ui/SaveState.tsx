// The cloud beside a document's name, as in Google Docs: an icon alone, with
// the words on hover and for screen readers.

import { Cloud, CloudOff, CloudUpload, createLucideIcon } from "lucide-react";

// Not in the lucide release in use.
const CloudCheck = createLucideIcon("cloud-check", [
  ["path", { d: "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z", key: "cloud" }],
  ["path", { d: "m9 14 2 2 4-4", key: "check" }],
]);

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
