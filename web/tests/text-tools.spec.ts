// Tools as in Google Docs: find and replace, outline, word count, special
// characters, the link bubble, the list of shortcuts.

import { expect, test, type Page } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("menuitem", { name: path[0], exact: true }).click();
  for (const step of path.slice(1, -1)) await p.getByRole("menuitem", { name: step, exact: true }).hover();
  await p.getByRole("menuitem", { name: path[path.length - 1] }).click();
};

const markdown = async (p: Page, id: string) => {
  await saved(p);
  return ((await (await p.request.get(`/api/docs/${id}/content`)).json()) as { markdown: string }).markdown;
};

test("find marks every match and steps through them", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "An Bình **an**toàn, bình an."), "An");
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+f");
  const bar = a.getByRole("search");
  await expect(bar.getByLabel("Tìm", { exact: true })).toBeFocused();
  await a.keyboard.type("an");
  // "toàn" has no "an": the à is another letter.
  await expect(body(a).locator(".find-match")).toHaveCount(3);
  await expect(bar).toContainText("1 / 3");
  await a.keyboard.press("Enter");
  await expect(bar).toContainText("2 / 3");
  await a.keyboard.press("Shift+Enter");
  await a.keyboard.press("Shift+Enter");
  await expect(bar).toContainText("3 / 3");
  await bar.getByLabel("Khớp chữ hoa/thường").check();
  await expect(body(a).locator(".find-match")).toHaveCount(2);
  await bar.getByLabel("Tìm", { exact: true }).press("Escape");
  await expect(bar).toHaveCount(0);
  await expect(body(a).locator(".find-match")).toHaveCount(0);
  await expect(body(a)).toBeFocused();
});

test("find and replace keeps formatting and reaches the server", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "bản **cũ**, bản cũ, bản cũ");
  const a = await open(browser, id, "An");
  // Search starts from the caret: put it at the start.
  await body(a).locator("p").click({ position: { x: 1, y: 5 } });
  await a.keyboard.press("ControlOrMeta+Shift+h");
  const bar = a.getByRole("search");
  await bar.getByLabel("Tìm", { exact: true }).fill("cũ");
  await bar.getByLabel("Thay bằng").fill("mới");
  await bar.getByRole("button", { name: "Thay thế", exact: true }).click();
  await expect(body(a).locator("strong")).toHaveText("mới");
  await expect(bar).toContainText("1 / 2");
  // Apart from the first replacement in the undo history.
  await a.waitForTimeout(600);
  await bar.getByRole("button", { name: "Thay thế tất cả" }).click();
  await expect(body(a).locator("p")).toHaveText("bản mới, bản mới, bản mới");
  await expect(bar).toContainText("0 kết quả");
  expect(await markdown(a, id)).toBe("bản **mới**, bản mới, bản mới");
  // Undo takes the whole replace-all back in one step.
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+z");
  await expect(body(a).locator("p")).toHaveText("bản mới, bản cũ, bản cũ");
});

test("find goes across formatting", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "**đậm**thường"), "An");
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+f");
  await a.keyboard.type("mth");
  await expect(a.getByRole("search")).toContainText("1 / 1");
  await expect(body(a).locator(".find-match")).toHaveCount(2);
});

test("the outline lists headings and goes to one", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "# Mở đầu\n\nchữ\n\n## Chi tiết\n\nchữ\n\n# Kết luận\n\ncuối"), "An");
  await menu(a, "Xem", "Hiện dàn ý");
  const outline = a.getByRole("complementary", { name: "Dàn ý tài liệu" });
  await expect(outline.locator(".outline-item")).toHaveText(["Mở đầu", "Chi tiết", "Kết luận"]);
  await outline.getByRole("button", { name: "Chi tiết" }).click();
  await a.keyboard.type("X");
  await expect(body(a).locator("h2")).toHaveText("XChi tiết");
  await expect(outline.getByRole("button", { name: "XChi tiết" })).toHaveClass(/on/);
  // Stays open for this person after a reload.
  await a.reload();
  await expect(a.getByRole("complementary", { name: "Dàn ý tài liệu" })).toBeVisible();
});

test("word count for the document and for the selection", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "Một hai ba.\n\nBốn năm"), "An");
  await body(a).getByText("Bốn năm").dblclick();
  await a.keyboard.press("ControlOrMeta+Shift+c");
  const dialog = a.getByRole("dialog", { name: "Số từ" });
  await expect(dialog.getByRole("row", { name: /^Từ/ })).toContainText("1 trên 5");
  await dialog.getByRole("button", { name: "OK" }).click();
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+End");
  await menu(a, "Công cụ", "Số từ");
  await expect(dialog.getByRole("row", { name: /^Từ/ })).toContainText("5");
  await expect(dialog.getByRole("row", { name: /^Ký tự không kể/ })).toContainText("15");
});

test("special characters are inserted at the caret", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Nhiệt độ 30");
  await menu(a, "Chèn", "Ký tự đặc biệt…");
  const dialog = a.getByRole("dialog", { name: "Ký tự đặc biệt" });
  await dialog.getByLabel("Tìm ký tự").fill("do");
  await dialog.getByRole("button", { name: "° độ" }).click();
  await dialog.getByRole("button", { name: "Đóng", exact: true }).click();
  await a.keyboard.type("C");
  await expect(body(a).locator("p")).toHaveText("Nhiệt độ 30°C");
  expect(await markdown(a, id)).toBe("Nhiệt độ 30°C");
});

test("a link shows a bubble to open, change or remove it", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "xem [trang](https://example.com/) này"), "An");
  await body(a).getByText("trang").click();
  const bubble = a.getByRole("dialog", { name: "Liên kết" });
  await expect(bubble.getByRole("link")).toHaveAttribute("href", "https://example.com/");
  await expect(bubble.getByRole("link")).toHaveAttribute("target", "_blank");
  await bubble.getByRole("button", { name: "Sửa liên kết" }).click();
  const edit = a.getByRole("dialog", { name: "Liên kết" }).locator("input");
  await expect(edit).toHaveValue("https://example.com/");
  await edit.fill("example.org");
  await edit.press("Enter");
  await expect(body(a).locator("a")).toHaveAttribute("href", "https://example.org");
  await body(a).getByText("trang").click();
  await a.getByRole("dialog", { name: "Liên kết" }).getByRole("button", { name: "Gỡ liên kết" }).click();
  await expect(body(a).locator("a")).toHaveCount(0);
  await expect(body(a).locator("p")).toHaveText("xem trang này");
  // Away from a link, no bubble.
  await body(a).getByText("này").click();
  await expect(a.getByRole("dialog", { name: "Liên kết" })).toHaveCount(0);
});

test("the list of shortcuts", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.press("ControlOrMeta+/");
  await expect(a.getByRole("dialog", { name: "Phím tắt" })).toContainText("Ngắt trang");
  await a.keyboard.press("Escape");
  await menu(a, "Trợ giúp", "Phím tắt");
  await expect(a.getByRole("dialog", { name: "Phím tắt" })).toBeVisible();
});

test("find by regular expression, and replace with its groups", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "mã AB-12, mã CD-345, không mã");
  const a = await open(browser, id, "An");
  await body(a).locator("p").click({ position: { x: 1, y: 5 } });
  await a.keyboard.press("ControlOrMeta+Shift+h");
  const bar = a.getByRole("search");
  await bar.getByLabel("Biểu thức chính quy").check();
  await bar.getByLabel("Tìm", { exact: true }).fill("([A-Z]+)-(\\d+)");
  await expect(body(a).locator(".find-match")).toHaveCount(2);
  // A half-typed pattern finds nothing and breaks nothing.
  await bar.getByLabel("Tìm", { exact: true }).fill("(");
  await expect(bar).toContainText("0 kết quả");
  await bar.getByLabel("Tìm", { exact: true }).fill("([A-Z]+)-(\\d+)");
  await bar.getByLabel("Thay bằng").fill("$2/$1");
  await bar.getByRole("button", { name: "Thay thế tất cả" }).click();
  await expect(body(a).locator("p")).toHaveText("mã 12/AB, mã 345/CD, không mã");
});

test("a button beside the page opens the outline", async ({ page, request }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  await page.goto(`/d/${id}`);
  const open = page.locator(".outline-open");
  await open.click();
  await expect(page.getByRole("complementary", { name: "Dàn ý tài liệu" })).toBeVisible();
  await expect(open).toHaveCount(0);
});

test("a writer can switch to viewing and back", async ({ page, request }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  await page.goto(`/d/${id}`);
  const doc = page.getByRole("textbox", { name: "Nội dung tài liệu" });
  await doc.click();
  await page.keyboard.type("abc");
  await page.getByRole("button", { name: "Chế độ" }).click();
  await page.getByRole("menuitem", { name: /Đọc mà không sửa nhầm/ }).click();
  await expect(doc).toHaveAttribute("contenteditable", "false");
  await expect(page.getByRole("button", { name: "Chế độ" })).toContainText("Xem");
  await page.getByRole("button", { name: "Chế độ" }).click();
  await page.getByRole("menuitem", { name: /Sửa trực tiếp/ }).click();
  await expect(doc).toHaveAttribute("contenteditable", "true");
});
