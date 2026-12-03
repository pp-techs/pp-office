// The one list of editor commands: its shortcuts and who may run what.
import { expect, test } from "bun:test";
import { allowed, COMMANDS, keyLabel, pressed } from "../src/text/commands";

const press = (key: string, code: string, mods: { ctrl?: boolean; meta?: boolean; shift?: boolean; alt?: boolean } = {}) => ({ key, code, ctrlKey: !!mods.ctrl, metaKey: !!mods.meta, shiftKey: !!mods.shift, altKey: !!mods.alt });

test("no two commands share a shortcut", () => {
  const keys = Object.values(COMMANDS).flatMap((c) => c.keys ?? []);
  expect(keys).toEqual([...new Set(keys)]);
});

test("a shortcut is written as the computer's own", () => {
  expect(keyLabel("Mod-Alt-m", false)).toBe("Ctrl+Alt+M");
  expect(keyLabel("Mod-Alt-m", true)).toBe("⌘⌥M");
  expect(keyLabel("Alt-Shift-5", false)).toBe("Alt+Shift+5");
  expect(keyLabel("Mod-Enter", true)).toBe("⌘Enter");
});

test("a key press is matched also where Alt changes the character", () => {
  expect(pressed(press("µ", "KeyM", { meta: true, alt: true }), "comment")).toBe(true);
  expect(pressed(press("m", "KeyM", { ctrl: true }), "comment")).toBe(false);
  expect(pressed(press("f", "KeyF", { ctrl: true }), "find")).toBe(true);
  expect(pressed(press("F", "KeyF", { ctrl: true, shift: true }), "find")).toBe(false);
  expect(pressed(press("?", "Slash", { ctrl: true, shift: true }), "shortcuts")).toBe(false);
  expect(pressed(press("/", "Slash", { ctrl: true }), "shortcuts")).toBe(true);
});

test("each access level runs its own commands and those below", () => {
  const may = (access: "read" | "comment" | "write") => (["wordCount", "comment", "bold", "link"] as const).filter((id) => allowed(id, access));
  expect(may("read")).toEqual(["wordCount"]);
  expect(may("comment")).toEqual(["wordCount", "comment"]);
  expect(may("write")).toEqual(["wordCount", "comment", "bold", "link"]);
});
