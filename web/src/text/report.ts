// What a .docx import or export left out, in words for the person.

export type Report = Record<string, number>;

export const WORDS: Record<string, string> = {
  "comments on text that is gone": "nhận xét của đoạn đã bị xoá",
  "comments over no text of their own (kept without it)": "vị trí của một số nhận xét chồng nhau",
  "images in a format .docx does not take (WebP)": "ảnh WebP",
  "images from other sites (kept as links)": "ảnh từ trang khác (giữ dạng liên kết)",
  footnotes: "chú thích cuối trang",
  endnotes: "chú thích cuối tài liệu",
  "total page counts (kept as text)": "tổng số trang (giữ dạng chữ)",
  "first-page headers and footers (left out)": "đầu trang, chân trang riêng của trang đầu",
  "even-page headers and footers (left out)": "đầu trang, chân trang riêng của trang chẵn",
  "column breaks": "ngắt cột",
  equations: "công thức",
  "text boxes": "hộp văn bản",
  "drawings and shapes": "hình vẽ",
  "tracked deletions (left out)": "phần xoá đang theo dõi thay đổi",
  "tracked insertions (kept as ordinary text)": "dấu theo dõi thay đổi của phần chèn (giữ thành chữ thường)",
  "tables inside tables (kept as text)": "bảng lồng trong bảng (giữ dạng chữ)",
  "images in a format the editor does not show (EMF, WMF, TIFF)": "ảnh định dạng EMF/WMF/TIFF",
  "images over the 40 MB total": "ảnh vượt quá 40 MB",
  "images that could not be read": "ảnh không đọc được",
  "images that could not be stored": "ảnh không lưu được",
};

/** One sentence naming what was left out, or null when nothing was. */
export function describeReport(report: Report | null | undefined, verb: "nhập" | "xuất"): string | null {
  const keys = Object.keys(report ?? {});
  if (keys.length === 0) return null;
  const names = [...new Set(keys.map((k) => WORDS[k] ?? k.replace(/^unsupported content \((.*)\)$/, "nội dung chưa hỗ trợ ($1)")))];
  return verb === "nhập" ? `Đã nhập. Không chuyển được: ${names.join(", ")}.` : `Đã xuất .docx. Không chuyển được: ${names.join(", ")}.`;
}

const KEY = "pp-import-report:";

/** Keeps an import's report until the new document opens. */
export function rememberReport(id: string, report: Report | undefined) {
  if (!report || Object.keys(report).length === 0) return;
  try {
    sessionStorage.setItem(KEY + id, JSON.stringify(report));
  } catch {
    /* storage unavailable: the note is a nicety */
  }
}

export function takeReport(id: string): Report | null {
  try {
    const text = sessionStorage.getItem(KEY + id);
    if (!text) return null;
    sessionStorage.removeItem(KEY + id);
    return JSON.parse(text) as Report;
  } catch {
    return null;
  }
}
