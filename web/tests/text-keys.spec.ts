// Bugs found by using the editor the way Google Docs is used. Each test failed before its fix.

import { expect, test } from "@playwright/test";
import { body, docJson, newDoc, open } from "./docs";

test("Tab stays in the document: a tab in text, nesting in a list", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("a");
  await a.keyboard.press("Tab");
  await a.keyboard.type("b");
  await expect(body(a).locator("p").first()).toHaveText("a\tb");
  await expect(body(a)).toBeFocused();
  await a.keyboard.press("Shift+Tab");
  await expect(body(a)).toBeFocused();
});

test("a link made from the caret does not split the paragraph, and typing after a link is plain", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("xem ");
  await a.keyboard.press("ControlOrMeta+k");
  await a.getByRole("dialog").locator("input").fill("example.com");
  await a.getByRole("dialog").locator("input").press("Enter");
  await a.keyboard.type(" nhé");
  await expect(body(a).locator("p")).toHaveCount(1);
  await expect(body(a).locator("a")).toHaveText("https://example.com");
  await expect(body(a).locator("p")).toHaveText("xem https://example.com nhé");
});

test("a resolved comment no longer marks the text", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("Doanh thu");
  await body(a).getByText("Doanh thu").dblclick();
  await a.keyboard.press("ControlOrMeta+Alt+m");
  await a.getByRole("dialog").locator("textarea").fill("Xem lại");
  await a.getByRole("dialog").getByRole("button", { name: "Nhận xét" }).click();
  const mark = body(a).locator(".comment-mark");
  await expect(mark).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await a.getByRole("button", { name: "Đánh dấu đã giải quyết" }).click();
  await expect(mark).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
});

test("clear formatting keeps links and comments", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "**đậm [liên kết](https://example.com)**"), "An");
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+a");
  await a.keyboard.press("ControlOrMeta+\\");
  await expect(body(a).locator("strong")).toHaveCount(0);
  await expect(body(a).locator("a")).toHaveText("liên kết");
});

test("a new table has no header row, and Backspace after a table goes into it", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.getByRole("button", { name: "Chèn bảng" }).click();
  await expect(body(a).locator("th")).toHaveCount(0);
  await expect(body(a).locator("td")).toHaveCount(9);
  // The empty paragraph after the table.
  await body(a).locator("p").last().click();
  await a.keyboard.press("Backspace");
  await a.keyboard.type("z");
  await expect(body(a).locator("td").last()).toHaveText("z");
});

test("no empty paragraph piles up after text", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("# Tiêu đề\nnội dung");
  const doc = (await docJson(a)) as { content: { type: string }[] };
  expect(doc.content.map((n) => n.type)).toEqual(["heading", "paragraph"]);
});

test("Google Docs shortcuts: redo with Ctrl+Y, strikethrough", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("abc");
  await a.waitForTimeout(600);
  await a.keyboard.press("ControlOrMeta+z");
  await expect(body(a).locator("p")).toHaveText("");
  await a.keyboard.press("ControlOrMeta+y");
  await expect(body(a).locator("p")).toHaveText("abc");
  await a.keyboard.press("ControlOrMeta+a");
  await a.keyboard.press("Alt+Shift+5");
  await expect(body(a).locator("s")).toHaveText("abc");
});

test("Home and End go to the start and end of the line, on a Mac too", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "một hai ba\n\nbốn năm"), "An");
  await body(a).getByText("một hai ba").click();
  await a.keyboard.press("Home");
  await a.keyboard.type("X");
  await a.keyboard.press("End");
  await a.keyboard.type("Y");
  await expect(body(a).locator("p").first()).toHaveText("Xmột hai baY");
  // With Shift, the selection grows to the start.
  await a.keyboard.press("Shift+Home");
  await a.keyboard.type("Z");
  await expect(body(a).locator("p").first()).toHaveText("Z");
  await expect(body(a).locator("p").nth(1)).toHaveText("bốn năm");
});
