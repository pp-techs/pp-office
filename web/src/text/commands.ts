// Every command of the editor that has a shortcut or a button, declared once:
// its name, its keys, who may run it and what it does. The menus, the toolbar,
// the keys and the list of shortcuts are all read from here.

import { t } from "../i18n";
import { Extension, type Editor } from "@tiptap/core";
import { stepSize } from "./format";
import { clearFormatting } from "./keys";

export type Access = "read" | "comment" | "write";

/** What commands need from the page around the editor. */
export interface CommandHost {
  link: () => void;
  comment: () => void;
  find: (replace: boolean) => void;
  wordCount: () => void;
  shortcuts: () => void;
}

export interface Command {
  label: string;
  /** ProseMirror key names; the first is the one shown. */
  keys?: string[];
  /** Who binds the keys: this list, an editor extension that has them anyway,
   * or the page (which also hears them outside the text). */
  bound?: "here" | "extension" | "page";
  needs: Access;
  run: (editor: Editor, host: CommandHost) => void;
  checked?: (editor: Editor) => boolean;
  disabled?: (editor: Editor) => boolean;
}

const chain = (e: Editor) => e.chain().focus();

const heading = (level: 0 | 1 | 2 | 3 | 4 | 5 | 6, label: string): Command => ({
  label,
  keys: [`Mod-Alt-${level}`],
  needs: "write",
  run: (e) => void (level === 0 ? chain(e).setParagraph() : chain(e).setHeading({ level })).run(),
  checked: (e) => (level === 0 ? ![1, 2, 3, 4, 5, 6].some((l) => e.isActive("heading", { level: l })) : e.isActive("heading", { level })),
});

const align = (side: "left" | "center" | "right" | "justify", label: string, key: string): Command => ({
  label,
  keys: [`Mod-Shift-${key}`],
  bound: "extension",
  needs: "write",
  run: (e) => void chain(e).setTextAlign(side).run(),
  checked: (e) => (["center", "right", "justify"].find((a) => e.isActive({ textAlign: a })) ?? "left") === side,
});

const toggle = (label: string, keys: string[] | undefined, name: string, run: Command["run"], bound?: Command["bound"]): Command => ({
  label,
  keys,
  bound,
  needs: "write",
  run,
  checked: (e) => e.isActive(name),
});

export const COMMANDS = {
  undo: { label: t("Hoàn tác"), keys: ["Mod-z"], bound: "extension", needs: "write", run: (e) => void chain(e).undo().run(), disabled: (e) => !e.can().undo() },
  redo: { label: t("Làm lại"), keys: ["Mod-y"], needs: "write", run: (e) => void chain(e).redo().run(), disabled: (e) => !e.can().redo() },
  selectAll: { label: t("Chọn tất cả"), keys: ["Mod-a"], bound: "extension", needs: "read", run: (e) => void chain(e).selectAll().run() },
  print: { label: t("In"), keys: ["Mod-p"], bound: "extension", needs: "read", run: () => window.print() },
  find: { label: t("Tìm"), keys: ["Mod-f"], bound: "page", needs: "read", run: (_e, h) => h.find(false) },
  replace: { label: t("Tìm và thay thế"), keys: ["Mod-Shift-h"], bound: "page", needs: "write", run: (_e, h) => h.find(true) },
  wordCount: { label: t("Số từ"), keys: ["Mod-Shift-c"], bound: "page", needs: "read", run: (_e, h) => h.wordCount() },
  shortcuts: { label: t("Phím tắt"), keys: ["Mod-/"], bound: "page", needs: "read", run: (_e, h) => h.shortcuts() },
  link: { label: t("Liên kết"), keys: ["Mod-k"], bound: "page", needs: "write", run: (_e, h) => h.link(), checked: (e) => e.isActive("link") },
  comment: { label: t("Nhận xét"), keys: ["Mod-Alt-m"], bound: "page", needs: "comment", run: (_e, h) => h.comment() },

  bold: toggle(t("In đậm"), ["Mod-b"], "bold", (e) => void chain(e).toggleBold().run(), "extension"),
  italic: toggle(t("In nghiêng"), ["Mod-i"], "italic", (e) => void chain(e).toggleItalic().run(), "extension"),
  underline: toggle(t("Gạch chân"), ["Mod-u"], "underline", (e) => void chain(e).toggleUnderline().run(), "extension"),
  strike: toggle(t("Gạch ngang"), ["Alt-Shift-5", "Mod-Shift-x"], "strike", (e) => void chain(e).toggleStrike().run()),
  superscript: toggle(t("Chỉ số trên"), ["Mod-."], "superscript", (e) => void chain(e).toggleSuperscript().run()),
  subscript: toggle(t("Chỉ số dưới"), ["Mod-,"], "subscript", (e) => void chain(e).toggleSubscript().run()),
  code: toggle(t("Mã trong dòng"), ["Mod-e"], "code", (e) => void chain(e).toggleCode().run(), "extension"),
  // Shifted keys arrive as the character on some layouts.
  sizeUp: { label: t("Tăng cỡ chữ"), keys: ["Mod-Shift-.", "Mod->"], needs: "write", run: (e) => void stepSize(e, 1) },
  sizeDown: { label: t("Giảm cỡ chữ"), keys: ["Mod-Shift-,", "Mod-<"], needs: "write", run: (e) => void stepSize(e, -1) },
  clearFormatting: { label: t("Xoá định dạng"), keys: ["Mod-\\"], needs: "write", run: (e) => void clearFormatting(e) },

  normalText: heading(0, t("Văn bản thường")),
  heading1: heading(1, t("Tiêu đề 1")),
  heading2: heading(2, t("Tiêu đề 2")),
  heading3: heading(3, t("Tiêu đề 3")),
  heading4: heading(4, t("Tiêu đề 4")),
  heading5: heading(5, t("Tiêu đề 5")),
  heading6: heading(6, t("Tiêu đề 6")),

  alignLeft: align("left", t("Căn trái"), "l"),
  alignCenter: align("center", t("Căn giữa"), "e"),
  alignRight: align("right", t("Căn phải"), "r"),
  alignJustify: align("justify", t("Căn đều"), "j"),
  indent: { label: t("Tăng thụt lề"), keys: ["Mod-]"], needs: "write", run: (e) => void chain(e).indent(1).run() },
  outdent: { label: t("Giảm thụt lề"), keys: ["Mod-["], needs: "write", run: (e) => void chain(e).indent(-1).run() },

  orderedList: toggle(t("Danh sách đánh số"), ["Mod-Shift-7"], "orderedList", (e) => void chain(e).toggleOrderedList().run()),
  bulletList: toggle(t("Danh sách dấu đầu dòng"), ["Mod-Shift-8"], "bulletList", (e) => void chain(e).toggleBulletList().run()),
  taskList: toggle(t("Danh sách việc cần làm"), ["Mod-Shift-9"], "taskList", (e) => void chain(e).toggleTaskList().run()),
  pageBreak: { label: t("Ngắt trang"), keys: ["Mod-Enter"], bound: "extension", needs: "write", run: (e) => void chain(e).setPageBreak().run() },
} satisfies Record<string, Command>;

export type CommandId = keyof typeof COMMANDS;

const get = (id: CommandId): Command => COMMANDS[id];

const LEVELS: Access[] = ["read", "comment", "write"];

export const allowed = (id: CommandId, access: Access) => LEVELS.indexOf(access) >= LEVELS.indexOf(get(id).needs);

const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

/** `Mod-Alt-m` as this computer writes it. */
export function keyLabel(key: string, mac = isMac): string {
  const parts = key.split("-");
  const last = parts.pop()!;
  const names: Record<string, string> = mac ? { Mod: "⌘", Alt: "⌥", Shift: "⇧" } : { Mod: "Ctrl+", Alt: "Alt+", Shift: "Shift+" };
  return parts.map((p) => names[p]).join("") + (last.length === 1 ? last.toUpperCase() : last);
}

/** The command's shortcut as shown, or nothing when it has none. */
export const hint = (id: CommandId) => {
  const key = get(id).keys?.[0];
  return key && keyLabel(key);
};

/** A button's tooltip: the name and the shortcut. */
export const tooltip = (id: CommandId) => (hint(id) ? `${get(id).label} (${hint(id)})` : get(id).label);

type Press = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">;

/** Whether a key press is the command's, for the keys the page listens to. */
export function pressed(event: Press, id: CommandId): boolean {
  return (get(id).keys ?? []).some((key) => {
    const parts = key.split("-");
    const last = parts.pop()!;
    if (parts.includes("Mod") !== (event.ctrlKey || event.metaKey) || parts.includes("Shift") !== event.shiftKey || parts.includes("Alt") !== event.altKey) return false;
    // With Alt a Mac types another character; the key's place still says which.
    const code = last === "/" ? "Slash" : /^[a-z]$/.test(last) ? `Key${last.toUpperCase()}` : last;
    return event.key.toLowerCase() === last.toLowerCase() || (event.altKey && event.code === code) || (last === "/" && event.code === code);
  });
}

/** Binds, in the editor, the keys no extension binds by itself. */
export const CommandKeys = Extension.create({
  name: "commandKeys",
  addKeyboardShortcuts() {
    const bindings: Record<string, () => boolean> = {};
    for (const command of Object.values(COMMANDS) as Command[]) {
      if (command.bound && command.bound !== "here") continue;
      for (const key of command.keys ?? []) {
        bindings[key] = () => {
          command.run(this.editor, undefined as never);
          return true;
        };
      }
    }
    return bindings;
  },
});
