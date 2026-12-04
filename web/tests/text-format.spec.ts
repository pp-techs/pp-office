// Formatting as in Google Docs: fonts, sizes, spacing, page breaks, page setup.
// Each check goes as far as the server's export, so the Yjs layout is covered too.

import { expect, test, type Page } from "@playwright/test";
import { body, docJson, newDoc, open, saved } from "./docs";

const html = async (p: Page, id: string) => {
  await saved(p);
  return (await p.request.get(`/api/docs/${id}/export.html`)).text();
};

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("menuitem", { name: path[0], exact: true }).click();
  for (const step of path.slice(1, -1)) await p.getByRole("menuitem", { name: step, exact: true }).hover();
  await p.getByRole("menuitem", { name: path[path.length - 1] }).click();
};

test("new text looks like Google Docs: Arial 11pt, lines at 1.15, headings by shortcut", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("Tiêu đề");
  const p = body(a).locator("p").first();
  await expect(p).toHaveCSS("font-family", /^Arial/);
  await expect(p).toHaveCSS("font-size", "14.6667px");
  await expect(p).toHaveCSS("margin-bottom", "0px");
  // 1.15 lines of Arial's own line height, not 1.15 times the size.
  expect(parseFloat(await p.evaluate((el) => getComputedStyle(el).lineHeight))).toBeCloseTo(14.6667 * 1.15 * 1.15, 1);
  await a.keyboard.press("ControlOrMeta+Alt+2");
  await expect(body(a).locator("h2")).toHaveText("Tiêu đề");
  await expect(a.getByRole("button", { name: "Kiểu đoạn" })).toHaveText("Tiêu đề 2");
  await expect(a.getByRole("textbox", { name: "Cỡ chữ" })).toHaveValue("16");
  await a.keyboard.press("ControlOrMeta+Alt+0");
  await expect(body(a).locator("h2")).toHaveCount(0);
});

test("font and size from the toolbar and shortcuts reach the export", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Hợp đồng");
  await a.keyboard.press("ControlOrMeta+a");
  await a.getByRole("button", { name: "Phông chữ" }).click();
  await a.getByRole("menuitem", { name: "Times New Roman" }).click();
  const size = a.getByRole("textbox", { name: "Cỡ chữ" });
  await size.fill("13");
  await size.press("Enter");
  const span = body(a).locator("p span").first();
  await expect(span).toHaveCSS("font-family", /^"Times New Roman", /);
  await expect(span).toHaveCSS("font-size", "17.3333px");
  await expect(a.getByRole("button", { name: "Phông chữ" })).toHaveText("Times New Roman");
  // Typing in the size box leaves the keyboard on the page.
  await expect(body(a)).toBeFocused();
  await a.keyboard.press("ControlOrMeta+Shift+.");
  await expect(size).toHaveValue("14");
  await a.getByRole("button", { name: "Giảm cỡ chữ" }).click();
  await expect(size).toHaveValue("12");
  expect(await html(a, id)).toContain("font-family:Times New Roman;font-size:12pt;");
});

test("superscript and subscript", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("m");
  await a.keyboard.press("ControlOrMeta+.");
  await a.keyboard.type("2");
  await a.keyboard.press("ControlOrMeta+.");
  await a.keyboard.type(" H");
  await a.keyboard.press("ControlOrMeta+,");
  await a.keyboard.type("2");
  await a.keyboard.press("ControlOrMeta+,");
  await a.keyboard.type("O");
  await expect(body(a).locator("sup")).toHaveText("2");
  await expect(body(a).locator("sub")).toHaveText("2");
  await expect(body(a).locator("p")).toHaveText("m2 H2O");
  expect(await html(a, id)).toContain("m<sup>2</sup> H<sub>2</sub>O");
});

test("line spacing, space around paragraphs and indentation", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Điều 1");
  const p = body(a).locator("p").first();
  await a.getByRole("button", { name: "Giãn dòng và đoạn" }).click();
  await a.getByRole("menuitem", { name: "Gấp đôi" }).click();
  await expect(p).toHaveCSS("line-height", "33.7333px");
  await a.getByRole("button", { name: "Giãn dòng và đoạn" }).click();
  await a.getByRole("menuitem", { name: "Thêm khoảng trắng trước đoạn" }).click();
  await expect(p).toHaveCSS("margin-top", "13.3333px");
  await a.keyboard.press("ControlOrMeta+]");
  await expect(p).toHaveCSS("margin-left", "48px");
  await a.keyboard.press("ControlOrMeta+]");
  await a.keyboard.press("ControlOrMeta+[");
  await expect(p).toHaveCSS("margin-left", "48px");
  // Custom spacing, typed in.
  await menu(a, "Định dạng", "Giãn dòng và đoạn", "Khoảng cách tuỳ chỉnh…");
  const dialog = a.getByRole("dialog", { name: "Khoảng cách tuỳ chỉnh" });
  await dialog.getByLabel("Sau đoạn (pt)").fill("6");
  await dialog.getByLabel("Giãn dòng (lần)").fill("1,5");
  await dialog.getByRole("button", { name: "Áp dụng" }).click();
  await expect(p).toHaveCSS("margin-bottom", "8px");
  await expect(p).toHaveCSS("line-height", "25.3px");
  expect(await html(a, id)).toContain('style="line-height:1.725;margin-top:10pt;margin-bottom:6pt;margin-left:36pt;"');
  await expect(body(a)).toBeFocused();
});

test("a page break, from the shortcut and the Insert menu", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Trang một");
  await a.keyboard.press("ControlOrMeta+Enter");
  await a.keyboard.type("Trang hai");
  await expect(body(a).locator(".page-break")).toHaveCount(1);
  await expect(body(a).locator("p").last()).toHaveText("Trang hai");
  await menu(a, "Chèn", "Ngắt trang");
  await expect(body(a).locator(".page-break")).toHaveCount(2);
  expect(await html(a, id)).toContain('<p>Trang một</p>\n<div class="page-break"></div>\n<p>Trang hai</p>');
  const md = await (await a.request.get(`/api/docs/${id}/export.md`)).text();
  expect(md).toContain("<!-- page break -->");
});

test("a table can hide its borders", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.getByRole("button", { name: "Chèn bảng" }).click();
  const cell = body(a).locator("td").first();
  await expect(cell).toHaveCSS("border-top-style", "solid");
  await a.getByRole("button", { name: "Bảng", exact: true }).click();
  await a.getByRole("menuitem", { name: "Ẩn đường viền bảng" }).click();
  await expect(body(a).locator("table.borderless")).toHaveCount(1);
  await expect(cell).toHaveCSS("border-top-color", "rgba(0, 0, 0, 0)");
  expect(await html(a, id)).toContain('<table class="borderless">');
  await menu(a, "Định dạng", "Bảng", "Hiện đường viền bảng");
  await expect(body(a).locator("table.borderless")).toHaveCount(0);
});

test("an image is resized by its corner", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  const png = await a.evaluate(() => {
    const c = document.createElement("canvas");
    c.width = 200;
    c.height = 100;
    c.getContext("2d")!.fillRect(0, 0, 200, 100);
    return c.toDataURL("image/png").split(",")[1];
  });
  await a.locator('input[type="file"]').setInputFiles({ name: "khoi.png", mimeType: "image/png", buffer: Buffer.from(png, "base64") });
  const img = body(a).locator("img");
  await expect(img).toBeVisible();
  await img.click();
  const handle = body(a).locator('[data-resize-handle="bottom-right"]');
  await expect(handle).toBeVisible();
  const box = (await handle.boundingBox())!;
  await a.mouse.move(box.x + 5, box.y + 5);
  await a.mouse.down();
  await a.mouse.move(box.x - 95, box.y - 45, { steps: 5 });
  await a.mouse.up();
  await expect.poll(async () => {
    const doc = (await docJson(a)) as { content: { type: string; attrs: { width: number; height: number } }[] };
    const image = doc.content.find((n) => n.type === "image")!;
    return [Math.round(image.attrs.width), Math.round(image.attrs.height)];
  }).toEqual([100, 50]);
  expect(await html(a, id)).toMatch(/<img [^>]*width="100"/);
});

test("page setup: paper, orientation and margins shape the page and the print", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  const b = await open(browser, id, "Bình");
  const mm = (v: number) => Math.round((v * 96) / 25.4);
  // The paper, inside the sheet's border.
  const width = (p: Page) => p.locator(".doc-page").evaluate((el) => Math.round(el.clientWidth));
  const left = (p: Page) => p.locator(".doc-page").evaluate((el) => Math.round(parseFloat(getComputedStyle(el).paddingLeft)));
  // A4 portrait by default.
  expect(await width(a)).toBe(mm(210));
  await menu(a, "Tệp", "Thiết lập trang…");
  const dialog = a.getByRole("dialog", { name: "Thiết lập trang" });
  await dialog.getByLabel("Ngang").check();
  await dialog.getByLabel("Trái").fill("3");
  await dialog.getByRole("button", { name: "OK" }).click();
  // Everybody's page changes.
  for (const p of [a, b]) {
    await expect.poll(() => left(p)).toBe(mm(30));
    expect(await width(p)).toBe(mm(297));
  }
  expect(await html(a, id)).toContain("@page{size:297mm 210mm;margin:25.4mm 25.4mm 25.4mm 30mm}");
});

test("paint format copies the look of one piece of text to another", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "**đậm** thường"), "An");
  await body(a).locator("strong").click();
  await a.getByRole("button", { name: "Sao chép định dạng" }).click();
  await body(a).getByText("thường").dblclick();
  await expect(body(a).locator("strong")).toHaveCount(2);
  await expect(a.getByRole("button", { name: "Sao chép định dạng" })).toHaveAttribute("aria-pressed", "false");
});

test("the menu bar formats text", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", "chữ"), "An");
  await body(a).getByText("chữ").dblclick();
  await menu(a, "Định dạng", "Văn bản", "Chỉ số trên");
  await expect(body(a).locator("sup")).toHaveText("chữ");
  await menu(a, "Định dạng", "Kiểu đoạn", "Tiêu đề 3");
  await expect(body(a).locator("h3")).toHaveText("chữ");
  await menu(a, "Định dạng", "Căn chỉnh và thụt lề", "Căn phải");
  await expect(body(a).locator("h3")).toHaveCSS("text-align", "right");
});

test("formatting survives .docx export and import", async ({ browser, page }) => {
  const id = await newDoc(page, "Định dạng");
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Chữ to");
  await a.keyboard.press("ControlOrMeta+Enter");
  await a.keyboard.type("sau");
  await body(a).getByText("Chữ to").click({ clickCount: 3 });
  await a.getByRole("textbox", { name: "Cỡ chữ" }).fill("18");
  await a.getByRole("textbox", { name: "Cỡ chữ" }).press("Enter");
  await expect.poll(() => html(a, id)).toMatch(/font-size:18pt;">Chữ to<\/span><\/p>\n<div class="page-break"><\/div>\n<p>sau/);
  const bytes = await (await a.request.get(`/api/docs/${id}/export.docx`)).body();
  const made = await (await a.request.post("/api/docs/import?name=Lai.docx", { data: bytes, headers: { "content-type": "application/octet-stream" } })).json();
  const c = await open(browser, made.id, "An");
  await expect(body(c).locator("p span").first()).toHaveCSS("font-size", "24px");
  await expect(body(c).locator(".page-break")).toHaveCount(1);
});

test("paint format copies the first-line and right indents too", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Nguồn\n\nĐích");
  const a = await open(browser, id, "An");
  const source = body(a).locator("p").first();
  const target = body(a).locator("p").nth(1);
  await source.click();
  await a.evaluate(() => (document.querySelector(".ProseMirror") as unknown as { editor: { commands: { setIndents(v: object): boolean } } }).editor.commands.setIndents({ firstLine: 36, indentRight: 18 }));
  await a.getByRole("button", { name: "Sao chép định dạng" }).click();
  await target.dblclick();
  await expect(target).toHaveCSS("text-indent", "48px");
  await expect(target).toHaveCSS("margin-right", "24px");
});
