// Google Docs basics: text case, the table of contents, headers, footers and
// page numbers. Each is checked as far as the server.

import { expect, test, type Page } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("menuitem", { name: path[0], exact: true }).click();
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

test("headers, footers and page numbers show on every sheet and are kept", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Trang đầu\n\n<!-- page break -->\n\nTrang sau");
  const a = await open(browser, id, "An");
  await body(a).getByText("Trang đầu").click();
  await a.keyboard.press("Home");
  await menu(a, "Chèn", "Đầu trang và chân trang", "Đầu trang");
  const header = a.getByRole("textbox", { name: "Đầu trang" });
  await expect(header).toBeFocused();
  await a.keyboard.type("Công ty PP");
  // Every sheet shows it.
  await expect(a.locator(".page-header")).toHaveText(["Công ty PP", "Công ty PP"]);
  // Escape goes back to the body, where the caret was.
  await a.keyboard.press("Escape");
  await a.keyboard.type("X");
  await expect(body(a).locator("p").first()).toHaveText("XTrang đầu");
  // Page numbers count the sheets.
  await menu(a, "Chèn", "Số trang", "Ở chân trang");
  await expect(a.locator(".page-footer")).toHaveText(["1", "2"]);
  await a.keyboard.press("Escape");
  // A double click on any sheet's header edits it.
  await a.locator(".page-header").nth(1).dblclick();
  await expect(header).toBeFocused();
  await a.keyboard.press("End");
  await a.keyboard.type(" – Hợp đồng");
  // The toolbar formats the part being edited.
  await a.keyboard.press("ControlOrMeta+a");
  await a.getByRole("button", { name: "In đậm" }).click();
  await expect(header.locator("strong")).toHaveText("Công ty PP – Hợp đồng");
  await expect(body(a).locator("strong")).toHaveCount(0);
  await a.keyboard.press("Escape");
  await expect(a.locator(".page-header")).toHaveText(["Công ty PP – Hợp đồng", "Công ty PP – Hợp đồng"]);
  // Not part of the text, and kept in the exports.
  await expect(a.locator(".page-header strong")).toHaveCount(2);
  expect(await markdown(a, id)).toBe("XTrang đầu\n\n<!-- page break -->\n\nTrang sau");
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain('@top-left{content:"Công ty PP – Hợp đồng"}');
  expect(html).toContain("@bottom-right{content:counter(page)}");
  // Pageless has no pages to head.
  await menu(a, "Xem", "Bố cục in");
  await expect(a.locator(".page-header")).toHaveCount(0);
  await menu(a, "Xem", "Bố cục in");
  await a.reload();
  await expect(a.locator(".page-footer")).toHaveText(["1", "2"]);
  // Through Word and back.
  const bytes = await (await a.request.get(`/api/docs/${id}/export.docx`)).body();
  const made = await (await a.request.post("/api/docs/import?name=Lai.docx", { data: bytes, headers: { "content-type": "application/octet-stream" } })).json();
  const c = await open(browser, made.id, "An");
  await expect(c.locator(".page-header")).toHaveText(["Công ty PP – Hợp đồng", "Công ty PP – Hợp đồng"]);
  await expect(c.locator(".page-footer")).toHaveText(["1", "2"]);
});
