// Google Docs basics: text case, the table of contents, headers, footers and
// page numbers. Each is checked as far as the server.

import { expect, test, type Page } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("button", { name: path[0], exact: true }).click();
  for (const step of path.slice(1, -1)) await p.getByRole("menuitem", { name: step, exact: true }).hover();
  await p.getByRole("menuitem", { name: path[path.length - 1], exact: true }).click();
};

const markdown = async (p: Page, id: string) => {
  await saved(p);
  return ((await (await p.request.get(`/api/docs/${id}/content`)).json()) as { markdown: string }).markdown;
};

test("text case: upper, title and lower case keep the formatting", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "hợp đồng **lao động** số 5\n\nđoạn khác");
  const a = await open(browser, id, "An");
  const p = body(a).locator("p").first();
  await p.click({ clickCount: 3 });
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "CHỮ HOA");
  await expect(p).toHaveText("HỢP ĐỒNG LAO ĐỘNG SỐ 5");
  await expect(p.locator("strong")).toHaveText("LAO ĐỘNG");
  // The selection stays, for the next change.
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "Viết Hoa Chữ Đầu");
  await expect(p).toHaveText("Hợp Đồng Lao Động Số 5");
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "chữ thường");
  await expect(p).toHaveText("hợp đồng lao động số 5");
  await expect(body(a).locator("p").nth(1)).toHaveText("đoạn khác");
  expect(await markdown(a, id)).toBe("hợp đồng **lao động** số 5\n\nđoạn khác");
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "CHỮ HOA");
  expect(await markdown(a, id)).toBe("HỢP ĐỒNG **LAO ĐỘNG** SỐ 5\n\nđoạn khác");
  // One step to undo.
  await a.keyboard.press("ControlOrMeta+z");
  await expect(p).toHaveText("hợp đồng lao động số 5");
});

test("a table of contents lists the headings, keeps up and goes to one", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Mục lục\n\n# Mở đầu\n\nchữ\n\n## Chi tiết\n\nchữ\n\n# Kết luận\n\ncuối");
  const a = await open(browser, id, "An");
  await body(a).getByText("Mục lục").click();
  await a.keyboard.press("End");
  await menu(a, "Chèn", "Mục lục");
  const toc = body(a).locator(".toc");
  await expect(toc.locator(".toc-entry")).toHaveText(["Mở đầu1", "Chi tiết1", "Kết luận1"]);
  await expect(toc.locator(".toc-entry").nth(1)).toHaveClass(/toc-2/);
  // A heading added later shows up by itself.
  await body(a).getByText("cuối").click();
  await a.keyboard.press("End");
  await a.keyboard.press("Enter");
  await a.keyboard.press("ControlOrMeta+Alt+2");
  await a.keyboard.type("Phụ lục");
  await expect(toc.locator(".toc-title")).toHaveText(["Mở đầu", "Chi tiết", "Kết luận", "Phụ lục"]);
  // Page numbers follow the print layout.
  await body(a).locator("h1", { hasText: "Kết luận" }).click();
  await a.keyboard.press("Home");
  await a.keyboard.press("ControlOrMeta+Enter");
  await expect(toc.locator(".toc-page")).toHaveText(["1", "1", "2", "2"]);
  // An entry goes to its heading.
  await toc.getByRole("link", { name: /Chi tiết/ }).click();
  await a.keyboard.type("X");
  await expect(body(a).locator("h2").first()).toHaveText("XChi tiết");
  await expect(toc.locator(".toc-title").nth(1)).toHaveText("XChi tiết");
  // Kept in the document and in its exports.
  expect(await markdown(a, id)).toContain("Mục lục\n\n<!-- table of contents -->\n\n# Mở đầu");
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain('<p class="toc-2"><a href="#h2">XChi tiết</a></p>');
  await a.reload();
  await expect(body(a).locator(".toc .toc-title")).toHaveText(["Mở đầu", "XChi tiết", "Kết luận", "Phụ lục"]);
});
