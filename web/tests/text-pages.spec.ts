// Print layout and table formatting, as in Google Docs: the page shows as
// sheets of paper, text flows onto the next one, Ctrl+Enter starts a new one;
// tables take lines, cell colours, alignment and column widths.

import { expect, test, type Locator, type Page } from "@playwright/test";
import { body, docJson, newDoc, open, saved } from "./docs";

const MM = 96 / 25.4;
/** A4 with Google's 2.54cm margins, in CSS pixels. */
const A4 = { height: 297 * MM, margin: 25.4 * MM };
/** The band between sheets (SHEET_GAP in pages.ts) and the page's border. */
const BAND = 12;
const BORDER = 1;

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("menuitem", { name: path[0], exact: true }).click();
  for (const step of path.slice(1, -1)) await p.getByRole("menuitem", { name: step, exact: true }).hover();
  await p.getByRole("menuitem", { name: path[path.length - 1] }).click();
};

/** How far below the top of the first sheet an element starts, unzoomed. */
const fromTop = async (p: Page, el: Locator, zoom = 1) => {
  const page = (await p.locator(".doc-page").boundingBox())!;
  const box = (await el.boundingBox())!;
  return (box.y - page.y) / zoom;
};

/** Where the text of page n (from 1) starts. */
const pageStart = (n: number) => (n - 1) * (A4.height + BAND) + BORDER + A4.margin;

test("the document shows as sheets of paper and text flows onto the next one", async ({ browser, page }) => {
  const lines = Array.from({ length: 70 }, (_, i) => `Dòng ${i + 1}`).join("\n\n");
  const a = await open(browser, await newDoc(page, "x", lines), "An");
  const gap = body(a).locator(".page-gap");
  await expect(gap).toHaveCount(1);
  const paras = body(a).locator("p");
  // The first line of page 2 sits right below its top margin.
  const first = await paras.evaluateAll((ps) => {
    const gapEl = document.querySelector(".page-gap")!;
    return ps.findIndex((p) => gapEl.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING);
  });
  expect(first).toBeGreaterThan(30);
  expect(await fromTop(a, paras.nth(first))).toBeCloseTo(pageStart(2), 0);
  // Nothing on page 1 goes into its bottom margin.
  const last = (await paras.nth(first - 1).boundingBox())!;
  const sheet = (await a.locator(".doc-page").boundingBox())!;
  expect(last.y + last.height - sheet.y).toBeLessThanOrEqual(BORDER + A4.height - A4.margin + 0.5);
  // The last sheet is a whole page tall.
  expect(sheet.height).toBeCloseTo(2 * A4.height + BAND + 2 * BORDER, 0);

  // Lines added at the top push text across the edge.
  const afterGap = () => paras.evaluateAll((ps) => ps.find((p) => document.querySelector(".page-gap")!.compareDocumentPosition(p) & Node.DOCUMENT_POSITION_FOLLOWING)?.textContent);
  expect(await afterGap()).toBe(`Dòng ${first + 1}`);
  await paras.first().click();
  await a.keyboard.press("Home");
  for (let i = 0; i < 3; i++) await a.keyboard.press("Enter");
  await expect.poll(afterGap).toBe(`Dòng ${first - 2}`);

  // Zoomed, the sheets keep their shape.
  await a.getByRole("button", { name: "Thu phóng" }).click();
  await a.getByRole("menuitem", { name: "150%" }).click();
  await expect.poll(async () => Math.round(await fromTop(a, paras.nth(first), 1.5))).toBe(Math.round(pageStart(2)));
});

test("Ctrl+Enter starts a new page; the print layout can be turned off", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("Trang một");
  await a.keyboard.press("ControlOrMeta+Enter");
  await a.keyboard.type("Trang hai");
  const two = body(a).locator("p", { hasText: "Trang hai" });
  await expect.poll(() => fromTop(a, two).then(Math.round)).toBe(Math.round(pageStart(2)));
  // No dashed line in print layout: the gap shows the break.
  await expect(body(a).locator(".page-break")).toHaveCSS("border-top-style", "none");
  // Without print layout the page is one sheet and the break a dashed line.
  await menu(a, "Xem", "Bố cục in");
  await expect(body(a).locator(".page-gap")).toHaveCount(0);
  await expect(body(a).locator(".page-break")).toHaveCSS("border-top-style", "dashed");
  expect(await fromTop(a, two)).toBeLessThan(200);
  // Kept for this person.
  await a.reload();
  await expect(body(a).locator("p", { hasText: "Trang hai" })).toBeVisible();
  await expect(body(a).locator(".page-gap")).toHaveCount(0);
  await menu(a, "Xem", "Bố cục in");
  await expect(body(a).locator(".page-gap")).toHaveCount(1);
});

test("the sheets follow the page setup", async ({ browser, page }) => {
  const lines = Array.from({ length: 40 }, (_, i) => `Dòng ${i + 1}`).join("\n\n");
  const a = await open(browser, await newDoc(page, "x", lines), "An");
  await expect(body(a).locator(".page-gap")).toHaveCount(0);
  await menu(a, "Tệp", "Thiết lập trang");
  const dialog = a.getByRole("dialog", { name: "Thiết lập trang" });
  await dialog.getByLabel("Ngang").check();
  await dialog.getByRole("button", { name: "OK" }).click();
  // Landscape A4 holds fewer lines: the text goes onto a second sheet.
  await expect(body(a).locator(".page-gap")).toHaveCount(1);
  const sheet = (await a.locator(".doc-page").boundingBox())!;
  expect(sheet.height).toBeCloseTo(2 * 210 * MM + BAND + 2 * BORDER, 0);
});

const TABLE = "| Tên | Tuổi | Ghi chú |\n|---|---|---|\n| An | 30 | x |\n| Bình | 25 | y |";

test("tables have 1pt black lines by default, as in Google Docs", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", TABLE), "An");
  const cell = body(a).locator("td").first();
  await expect(cell).toHaveCSS("border-top-color", "rgb(0, 0, 0)");
  // 1pt, as many device pixels as the screen draws it with.
  await expect(cell).toHaveCSS("border-top-width", /^1(\.33333)?px$/);
});

test("table properties: lines, cell fill, alignment and column width reach the export", async ({ browser, page }) => {
  const id = await newDoc(page, "x", TABLE);
  const a = await open(browser, id, "An");
  await body(a).getByText("Bình").click();
  await a.getByRole("button", { name: "Thuộc tính bảng" }).click();
  const dialog = a.getByRole("dialog", { name: "Thuộc tính bảng" });
  await dialog.getByLabel("Độ dày").selectOption("2");
  await dialog.getByLabel("Màu viền").fill("#cc0000");
  await dialog.getByLabel("Màu nền ô").fill("#fff2cc");
  await dialog.getByLabel("Căn dọc").selectOption("middle");
  await dialog.getByLabel("Độ rộng cột (cm)").fill("5");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toHaveCount(0);
  const cell = body(a).locator("td", { hasText: "Bình" });
  await expect(cell).toHaveCSS("border-top-color", "rgb(204, 0, 0)");
  await expect(cell).toHaveCSS("border-top-width", /^2(\.66667)?px$/);
  await expect(cell).toHaveCSS("background-color", "rgb(255, 242, 204)");
  await expect(cell).toHaveCSS("vertical-align", "middle");
  expect((await cell.boundingBox())!.width).toBeCloseTo(5 * 10 * MM, -1);
  // Typing goes on in the cell.
  await a.keyboard.type("!");
  await expect(cell).toHaveText("Bình!");
  // The other cells keep no fill.
  await expect(body(a).locator("td", { hasText: "An" })).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await saved(a);
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain("--tb-color:#cc0000;--tb-width:2pt;");
  expect(html).toMatch(/<td style="width:189px;background:#fff2cc;vertical-align:middle;">/);
  // And come back on reload.
  await a.reload();
  await expect(body(a).locator("td", { hasText: "Bình!" })).toHaveCSS("background-color", "rgb(255, 242, 204)");
  await body(a).getByText("Bình!").click();
  await a.getByRole("button", { name: "Thuộc tính bảng" }).click();
  await expect(dialog.getByLabel("Độ dày")).toHaveValue("2");
  await expect(dialog.getByLabel("Độ rộng cột (cm)")).toHaveValue("5");
  // No lines at all.
  await dialog.getByLabel("Độ dày").selectOption("0");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(body(a).locator("table")).toHaveClass(/borderless/);
});

test("dragging a column border keeps every column's width", async ({ browser, page }) => {
  const id = await newDoc(page, "x", TABLE);
  const a = await open(browser, id, "An");
  const first = body(a).locator("td", { hasText: "An" });
  const before = (await first.boundingBox())!;
  const second = (await body(a).locator("td", { hasText: "30" }).boundingBox())!;
  const x = before.x + before.width - 1;
  const y = before.y + before.height / 2;
  await a.mouse.move(x - 20, y);
  await a.mouse.move(x, y);
  await expect(body(a).locator(".column-resize-handle").first()).toBeAttached();
  await a.mouse.down();
  await a.mouse.move(x + 30, y, { steps: 5 });
  await a.mouse.move(x + 60, y, { steps: 5 });
  await a.mouse.up();
  await expect.poll(async () => Math.round((await first.boundingBox())!.width - before.width)).toBe(60);
  // The other columns stay as they were.
  expect((await body(a).locator("td", { hasText: "30" }).boundingBox())!.width).toBeCloseTo(second.width, 0);
  const json = JSON.stringify(await docJson(a));
  const widths = [...json.matchAll(/"colwidth":(\[[^\]]*\]|null)/g)].map((m) => m[1]);
  expect(widths.length).toBe(9);
  expect(widths.every((w) => w !== "null")).toBe(true);
  await saved(a);
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain(`width:${Math.round(before.width) + 60}px;`);
});

test("right-click in a table opens the table menu", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page, "x", TABLE), "An");
  await body(a).getByText("Bình").click({ button: "right" });
  await a.getByRole("menuitem", { name: "Thêm hàng phía dưới" }).click();
  await expect(body(a).locator("tr")).toHaveCount(4);
  // The new row is below the clicked one.
  await expect(body(a).locator("tr").nth(3)).toHaveText("");
  await body(a).getByText("Tuổi").click({ button: "right" });
  await a.getByRole("menuitem", { name: "Màu nền ô" }).hover();
  await a.getByRole("button", { name: "#d9ead3" }).click();
  await expect(body(a).locator("td", { hasText: "Tuổi" }).or(body(a).locator("th", { hasText: "Tuổi" }))).toHaveCSS("background-color", "rgb(217, 234, 211)");
  // The table's properties from the same menu.
  await body(a).getByText("Bình").click({ button: "right" });
  await a.getByRole("menuitem", { name: "Thuộc tính bảng…" }).click();
  await expect(a.getByRole("dialog", { name: "Thuộc tính bảng" })).toBeVisible();
});

test("page setup: a paper size typed in and a page colour reach the export", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Thư mời");
  const a = await open(browser, id, "An");
  await menu(a, "Tệp", "Thiết lập trang");
  const dialog = a.getByRole("dialog", { name: "Thiết lập trang" });
  await dialog.getByLabel("Khổ giấy").selectOption({ label: "Tuỳ chỉnh" });
  await dialog.getByLabel("Rộng").fill("15");
  await dialog.getByLabel("Cao").fill("20");
  await dialog.getByLabel("Màu trang").fill("#fff2cc");
  await dialog.getByRole("button", { name: "OK" }).click();
  const sheet = a.locator(".doc-page");
  await expect(sheet).toHaveCSS("background-color", "rgb(255, 242, 204)");
  expect((await sheet.boundingBox())!.width).toBeCloseTo(150 * MM + 2 * BORDER, 0);
  expect((await sheet.boundingBox())!.height).toBeCloseTo(200 * MM + 2 * BORDER, 0);
  await saved(a);
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain("size:150mm 200mm");
  expect(html).toContain("html{background:#fff2cc;");
  // Too small a paper is refused.
  await menu(a, "Tệp", "Thiết lập trang");
  await expect(dialog.getByLabel("Khổ giấy")).toHaveValue("-1");
  await expect(dialog.getByLabel("Rộng")).toHaveValue("15");
  await dialog.getByLabel("Rộng").fill("3");
  await expect(dialog.getByRole("button", { name: "OK" })).toBeDisabled();
  // White again.
  await dialog.getByRole("button", { name: "Trắng" }).click();
  await dialog.getByLabel("Khổ giấy").selectOption({ label: "A4 (21 × 29,7 cm)" });
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(sheet).toHaveCSS("background-color", "rgb(255, 255, 255)");
  await saved(a);
  expect(await (await a.request.get(`/api/docs/${id}/export.html`)).text()).not.toContain("html{background");
});

test("the ruler drags the page margins and the paragraph's indent", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Đoạn một\n\nĐoạn hai");
  const a = await open(browser, id, "An");
  const drag = async (name: string, dx: number) => {
    const box = (await a.getByRole("slider", { name, exact: true }).boundingBox())!;
    const x = box.x + box.width / 2;
    // Below the indent marker, which sits on the margin's top half.
    const y = box.y + box.height * 0.75;
    await a.mouse.move(x, y);
    await a.mouse.down();
    await a.mouse.move(x + dx / 2, y, { steps: 3 });
    await expect(a.locator(".ruler-guide")).toBeVisible();
    await a.mouse.move(x + dx, y, { steps: 3 });
    await a.mouse.up();
  };
  const left = a.getByRole("slider", { name: "Lề trái", exact: true });
  await expect(left).toHaveAttribute("aria-valuetext", "2,5 cm");
  // One centimetre to the right: whole millimetres.
  await drag("Lề trái", 10 * MM);
  await expect(left).toHaveAttribute("aria-valuetext", "3,5 cm");
  await expect(a.locator(".doc-page")).toHaveCSS("padding-left", "132.283px"); // 35mm
  // The ruler stays lined up with the sheet's text.
  const text = (await body(a).boundingBox())!;
  const handle = (await left.boundingBox())!;
  expect(handle.x + handle.width / 2).toBeCloseTo(text.x, 0);
  // The indent of the paragraph at the caret, two centimetres in.
  await body(a).getByText("Đoạn hai").click();
  await drag("Thụt lề trái", 20 * MM);
  await expect(body(a).locator("p").nth(1)).toHaveCSS("margin-left", "75.6px"); // 56.7pt: points kept to a tenth
  await expect(body(a).locator("p").first()).toHaveCSS("margin-left", "0px");
  // Typing goes on in the paragraph.
  await a.keyboard.type("!");
  await expect(body(a).locator("p").nth(1)).toHaveText(/!/);
  // From the keyboard: a quarter centimetre a press.
  await a.getByRole("slider", { name: "Lề phải", exact: true }).focus();
  await a.keyboard.press("ArrowLeft");
  await expect(a.getByRole("slider", { name: "Lề phải", exact: true })).toHaveAttribute("aria-valuetext", "2,8 cm");
  await saved(a);
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain("margin:25.4mm 27.9mm 25.4mm 35mm");
  // The ruler can be hidden.
  await menu(a, "Xem", "Hiện thước kẻ");
  await expect(left).toHaveCount(0);
});

test("indent options: first line, hanging and right indents reach the export", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Điều 1. Hợp đồng này có hiệu lực kể từ ngày ký và được lập thành hai bản có giá trị như nhau.\n\nĐoạn sau");
  const a = await open(browser, id, "An");
  const p = body(a).locator("p").first();
  await p.click();
  await menu(a, "Định dạng", "Căn chỉnh và thụt lề", "Tuỳ chọn thụt lề…");
  const dialog = a.getByRole("dialog", { name: "Tuỳ chọn thụt lề" });
  await dialog.getByLabel("Thụt lề trái (cm)").fill("1");
  await dialog.getByLabel("Thụt lề phải (cm)").fill("2");
  await dialog.getByLabel("Thụt lề đặc biệt").selectOption("Treo");
  await dialog.getByLabel("Khoảng thụt (cm)").fill("0,5");
  await dialog.getByRole("button", { name: "Áp dụng" }).click();
  await expect(dialog).toHaveCount(0);
  // Hanging: the first line at 1cm, the lines after it half a centimetre further in.
  await expect(p).toHaveCSS("margin-left", "56.6667px"); // 42.5pt
  await expect(p).toHaveCSS("text-indent", "-18.9333px"); // -14.2pt
  await expect(p).toHaveCSS("margin-right", "75.6px"); // 56.7pt
  await expect(body(a).locator("p").nth(1)).toHaveCSS("text-indent", "0px");
  // Typing goes on in the paragraph.
  await a.keyboard.type("!");
  await expect(p).toContainText("!");
  await saved(a);
  const html = await (await a.request.get(`/api/docs/${id}/export.html`)).text();
  expect(html).toContain('style="margin-left:42.5pt;text-indent:-14.2pt;margin-right:56.7pt;"');
  // The dialog shows them back as set.
  await menu(a, "Định dạng", "Căn chỉnh và thụt lề", "Tuỳ chọn thụt lề…");
  await expect(dialog.getByLabel("Thụt lề trái (cm)")).toHaveValue("1");
  await expect(dialog.getByLabel("Thụt lề đặc biệt")).toHaveValue("hanging");
  await expect(dialog.getByLabel("Khoảng thụt (cm)")).toHaveValue("0,5");
  // A first-line indent instead, none on the right.
  await dialog.getByLabel("Thụt lề đặc biệt").selectOption("Dòng đầu tiên");
  await dialog.getByLabel("Khoảng thụt (cm)").fill("1,27");
  await dialog.getByLabel("Thụt lề phải (cm)").fill("0");
  await dialog.getByRole("button", { name: "Áp dụng" }).click();
  await expect(p).toHaveCSS("margin-left", "37.7333px"); // 1cm: 28.3pt
  await expect(p).toHaveCSS("text-indent", "48px"); // 36pt
  await expect(p).toHaveCSS("margin-right", "0px");
});

test("the ruler drags the first-line and right indents", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Một đoạn văn khá dài để thấy dòng đầu thụt vào và lề phải lùi lại khi kéo trên thước kẻ.\n\nĐoạn sau");
  const a = await open(browser, id, "An");
  const p = body(a).locator("p").first();
  await p.click();
  const drag = async (name: string, dx: number) => {
    const box = (await a.getByRole("slider", { name, exact: true }).boundingBox())!;
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    await a.mouse.move(x, y);
    await a.mouse.down();
    await a.mouse.move(x + dx / 2, y, { steps: 3 });
    await a.mouse.move(x + dx, y, { steps: 3 });
    await a.mouse.up();
  };
  const first = a.getByRole("slider", { name: "Thụt dòng đầu", exact: true });
  await expect(first).toHaveAttribute("aria-valuetext", "0 cm");
  await drag("Thụt dòng đầu", 10 * MM);
  await expect(first).toHaveAttribute("aria-valuetext", "1 cm");
  await expect(p).toHaveCSS("text-indent", "37.7333px"); // 28.3pt
  await expect(p).toHaveCSS("margin-left", "0px");
  // Moving the left indent takes the first line along.
  await drag("Thụt lề trái", 5 * MM);
  await expect(p).toHaveCSS("margin-left", "18.9333px"); // 14.2pt
  await expect(p).toHaveCSS("text-indent", "37.7333px");
  await expect(first).toHaveAttribute("aria-valuetext", "1,5 cm");
  await drag("Thụt lề phải", -20 * MM);
  await expect(p).toHaveCSS("margin-right", "75.6px"); // 56.7pt
  await expect(a.getByRole("slider", { name: "Thụt lề phải", exact: true })).toHaveAttribute("aria-valuetext", "2 cm");
  await expect(body(a).locator("p").nth(1)).toHaveCSS("margin-right", "0px");
});

test("the vertical ruler drags the top and bottom margins of the page in view", async ({ browser, page }) => {
  const lines = Array.from({ length: 70 }, (_, i) => `Dòng ${i + 1}`).join("\n\n");
  const id = await newDoc(page, "x", lines);
  const a = await open(browser, id, "An");
  const top = a.getByRole("slider", { name: "Lề trên", exact: true });
  const bottom = a.getByRole("slider", { name: "Lề dưới", exact: true });
  await expect(top).toHaveAttribute("aria-valuetext", "2,5 cm");
  // Lined up with the first line of text.
  const center = async () => {
    const b = (await top.boundingBox())!;
    return b.y + b.height / 2;
  };
  expect(await center()).toBeCloseTo((await body(a).locator("p").first().boundingBox())!.y, 0);
  // One centimetre down.
  const b = (await top.boundingBox())!;
  await a.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await a.mouse.down();
  await a.mouse.move(b.x + b.width / 2, b.y + b.height / 2 + 5 * MM, { steps: 3 });
  await expect(a.locator(".ruler-guide.horizontal")).toBeVisible();
  await a.mouse.move(b.x + b.width / 2, b.y + b.height / 2 + 10 * MM, { steps: 3 });
  await a.mouse.up();
  await expect(top).toHaveAttribute("aria-valuetext", "3,5 cm");
  await expect(a.locator(".doc-page")).toHaveCSS("padding-top", "132.283px");
  // From the keyboard: the bottom margin grows upwards.
  await bottom.focus();
  await a.keyboard.press("ArrowUp");
  await expect(bottom).toHaveAttribute("aria-valuetext", "2,8 cm");
  await saved(a);
  expect(await (await a.request.get(`/api/docs/${id}/export.html`)).text()).toContain("margin:35mm 25.4mm 27.9mm 25.4mm");
  // Scrolled to the second sheet, the ruler shows that one.
  const second = body(a).locator(".page-gap").first();
  await second.evaluate((el) => {
    const scroller = el.closest(".doc-scroll")!;
    scroller.scrollTop += el.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
  });
  const textTop = await body(a).locator(".page-gap").first().evaluate((el) => el.getBoundingClientRect().bottom);
  await expect.poll(async () => Math.abs((await center()) - textTop)).toBeLessThan(2);
  // Not in the pageless view.
  await menu(a, "Xem", "Bố cục in");
  await expect(top).toHaveCount(0);
});

test("the vertical ruler finds the sheets after one that grew for a tall block", async ({ browser, page }) => {
  // One paragraph taller than a page: it is not split, so its sheet grows.
  const tall = Array.from({ length: 90 }, (_, i) => `Dòng ${i + 1}`).join("\\\n");
  const after = Array.from({ length: 60 }, (_, i) => `Đoạn ${i + 1}`).join("\n\n");
  const a = await open(browser, await newDoc(page, "x", `${tall}\n\n${after}`), "An");
  const gaps = body(a).locator(".page-gap");
  await expect(gaps).toHaveCount(2);
  const handle = a.getByRole("slider", { name: "Lề trên", exact: true });
  // Scrolled to the second sheet, its top margin ends where its text starts.
  await gaps.first().evaluate((el) => {
    const scroller = el.closest(".doc-scroll")!;
    scroller.scrollTop += el.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
  });
  const textTop = await gaps.first().evaluate((el) => el.getBoundingClientRect().bottom);
  await expect
    .poll(async () => {
      const b = (await handle.boundingBox())!;
      return Math.abs(b.y + b.height / 2 - textTop);
    })
    .toBeLessThan(2);
});
