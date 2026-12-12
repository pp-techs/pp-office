// The top of both editors: logo, name, menus, and on the right who is here,
// history, comments and sharing. What both editors have is here, so it looks and
// works the same in each.

import { Button } from "@/components/ui/button";
import { Bell, FileSpreadsheet, FileText, History, Lock, MessageSquareText } from "lucide-react";
import { useRef, useState, type ReactNode } from "react";
import { caps } from "../caps";
import { askForInbox, askToGoHome, askToShare, useCanGoHome, useCanShare, useInbox, useReportName, useReportSaveState } from "../embed";
import { t } from "../i18n";
import type { Peer } from "../types";
import { initials, keepFocus } from "./kit";
import { SaveState } from "./save-state";

export type SharedPanel = "history" | "comments";

interface Shown {
  id: string;
  status: "online" | "connecting" | "offline";
  pending: number;
  frozen: boolean;
  granted: boolean;
  canWrite: boolean;
  canComment: boolean;
  peers: Map<string, Peer>;
}

export function TitleBar({
  kind,
  session,
  name,
  renamable,
  onRename,
  onRenameDone,
  menu,
  onHome,
  onPeer,
  panel,
  onPanel,
}: {
  kind: "sheet" | "text";
  session: Shown;
  name: string;
  renamable: boolean;
  onRename: (name: string) => void;
  onRenameDone: () => void;
  menu: ReactNode;
  /** To PP Office's own list, when no host takes the logo. */
  onHome: () => void;
  /** Goes to where that person is. */
  onPeer: (id: string) => void;
  panel: string | null;
  onPanel: (panel: SharedPanel | null) => void;
}) {
  const sheet = kind === "sheet";
  const canShare = useCanShare();
  const hostHome = useCanGoHome();
  const unread = useInbox();
  const peers = [...session.peers.values()];
  useReportName(session.id, session.frozen ? null : name);
  const status = session.frozen ? null : session.status === "online" ? (session.pending > 0 ? "saving" : "saved") : session.status;
  useReportSaveState(session.id, status, session.frozen ? 0 : session.pending);
  const home = hostHome ? t("Về thư mục chứa tệp") : sheet ? t("Danh sách bảng tính") : t("Danh sách tài liệu");
  const toggle = (which: SharedPanel) => onPanel(panel === which ? null : which);

  return (
    <header className="titlebar">
      <button type="button" className={`logo ${sheet ? "sheet-logo" : "doc-logo"}`} onClick={hostHome ? askToGoHome : onHome} disabled={!hostHome && !caps.admin} title={home} aria-label={home}>
        {sheet ? <FileSpreadsheet size={22} /> : <FileText size={22} />}
      </button>
      <div className="title-col">
        <div className="title-row">
          <TitleInput name={name} label={sheet ? t("Tên bảng tính") : t("Tên tài liệu")} disabled={!renamable} onRename={onRename} onDone={onRenameDone} />
          {status && <SaveState status={status} pending={session.pending} />}
          {!session.granted && !session.frozen && (
            <span className="save-state">
              <Lock size={13} /> {session.canComment ? t("Chỉ nhận xét") : t("Chỉ xem")}
            </span>
          )}
        </div>
        {menu}
      </div>
      <div className="title-side">
        <div className="peers" aria-label={t("Người đang xem")}>
          {peers.slice(0, 6).map((peer) => (
            <button key={peer.id} type="button" className="avatar" style={{ background: peer.color }} title={t("{} — bấm để tới chỗ họ đang chọn", peer.name)} onMouseDown={keepFocus} onClick={() => onPeer(peer.id)}>
              {initials(peer.name)}
            </button>
          ))}
          {peers.length > 6 && <span className="avatar more">+{peers.length - 6}</span>}
        </div>
        {!session.frozen && (
          <>
            <Button variant="ghost" size="icon-lg" title={t("Lịch sử")} aria-label={t("Lịch sử")} aria-pressed={panel === "history"} onMouseDown={keepFocus} onClick={() => toggle("history")}>
              <History />
            </Button>
            <Button variant="ghost" size="icon-lg" title={t("Nhận xét")} aria-label={t("Nhận xét")} aria-pressed={panel === "comments"} onMouseDown={keepFocus} onClick={() => toggle("comments")}>
              <MessageSquareText />
            </Button>
          </>
        )}
        {unread !== null && (
          <Button variant="ghost" size="icon-lg" className="inbox" title={t("Thông báo")} aria-label={t("Thông báo")} onMouseDown={keepFocus} onClick={(e) => askForInbox(e.currentTarget.getBoundingClientRect())}>
            <Bell />
            {unread > 0 && <span className="inbox-count">{unread > 99 ? "99+" : unread}</span>}
          </Button>
        )}
        {canShare && (
          <Button onMouseDown={keepFocus} onClick={askToShare}>
            {t("Chia sẻ")}
          </Button>
        )}
      </div>
    </header>
  );
}

function TitleInput({ name, disabled, onRename, onDone, label }: { name: string; disabled: boolean; onRename: (name: string) => void; onDone: () => void; label: string }) {
  const [value, setValue] = useState<string | null>(null);
  const cancelled = useRef(false);
  const commit = () => {
    const v = (value ?? "").trim();
    setValue(null);
    if (!cancelled.current && v && v !== name) onRename(v);
    cancelled.current = false;
  };
  return (
    // As wide as its text, so what follows sits right after the name.
    <span className="title-box" data-value={value ?? name}>
      <input
        className="title-input"
        aria-label={label}
        value={value ?? name}
        disabled={disabled}
        size={1}
        onFocus={() => setValue(name)}
        onChange={(e) => setValue(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.currentTarget.blur();
            onDone();
          } else if (e.key === "Escape") {
            cancelled.current = true;
            e.currentTarget.blur();
            onDone();
          }
        }}
      />
    </span>
  );
}
