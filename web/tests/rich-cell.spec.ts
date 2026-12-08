// A cell formatted in parts keeps its formatting while it is edited.

import { expect, test, type Page } from "@playwright/test";

const TEXT = "Số tiền: 1.000 đồng";

async function richSheet(page: Page): Promise<string> {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const ops = [
    { t: "input", sheet: 1, cells: [[1, 1, TEXT]] },
    { t: "extra", sheet: 1, kind: "rich", id: "r1", value: { rect: { r1: 1, c1: 1, r2: 1, c2: 1 }, text: TEXT, runs: [{ t: "Số tiền: " }, { t: "1.000", b: true }, { t: " đồng" }] } },
  ];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  return id;
}

async function editA1(page: Page) {
  const grid = page.locator(".grid-host canvas");
  const box = (await grid.boundingBox())!;
  await page.mouse.dblclick(box.x + 46 + 30, box.y + 24 + 10);
  await expect(page.locator(".grid-rich")).not.toHaveClass(/idle/);
}

/** The editor's text, as pieces with whether each is bold. */
const pieces = (page: Page) =>
  page.locator(".grid-rich").evaluate((el) =>
    Array.from(el.querySelectorAll("span")).map((s) => [s.textContent, getComputedStyle(s).fontWeight === "700"]),
  );

test("the editor shows the bold part, and typing in it stays bold", async ({ page }) => {
  const id = await richSheet(page);
  await editA1(page);
  expect(await pieces(page)).toEqual([["Số tiền: ", false], ["1.000", true], [" đồng", false]]);
  // Inside the bold number: "1.00|0 đồng".
  for (let k = 0; k < 6; k++) await page.keyboard.press("ArrowLeft");
  await page.keyboard.type("9");
  await expect(page.getByLabel("Thanh công thức")).toHaveValue("Số tiền: 1.0090 đồng");
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await expect.poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1`)).json()).values?.[0]?.[0]).toBe("Số tiền: 1.0090 đồng");

  await page.reload();
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await editA1(page);
  expect(await pieces(page)).toEqual([["Số tiền: ", false], ["1.0090", true], [" đồng", false]]);
  await page.keyboard.press("Escape");
  await expect(page.locator(".grid-rich")).toHaveClass(/idle/);
});

test("a line break and pasted text in the editor are plain text", async ({ page }) => {
  const id = await richSheet(page);
  await editA1(page);
  await page.keyboard.press("Alt+Enter");
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.setData("text/plain", "thêm");
    data.setData("text/html", "<b style='color:red'>thêm</b>");
    document.querySelector(".grid-rich")!.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  });
  await expect(page.getByLabel("Thanh công thức")).toHaveValue(`${TEXT}\nthêm`);
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1`)).json()).values?.[0]?.[0]).toBe(`${TEXT}\nthêm`);
  await editA1(page);
  expect(await pieces(page)).toEqual([["Số tiền: ", false], ["1.000", true], [` đồng\nthêm`, false]]);
  if (process.env.SHOT) await page.locator(".grid-rich").screenshot({ path: process.env.SHOT });
});

test("the editor puts a centred cell's lines where the cell draws them", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const ops = [
    { t: "input", sheet: 1, cells: [[1, 1, "Nội dung\nDetails"]] },
    { t: "style", sheet: 1, rect: { r1: 1, c1: 1, r2: 1, c2: 1 }, path: "alignment.vertical", value: "center" },
    { t: "rowHeight", sheet: 1, from: 1, to: 1, height: 80 },
    { t: "extra", sheet: 1, kind: "rich", id: "r1", value: { rect: { r1: 1, c1: 1, r2: 1, c2: 1 }, text: "Nội dung\nDetails", runs: [{ t: "Nội dung", b: true }, { t: "\nDetails" }] } },
  ];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  const grid = (await page.locator(".grid-host canvas").boundingBox())!;
  await page.mouse.dblclick(grid.x + 46 + 30, grid.y + 24 + 40);
  const editor = page.locator(".grid-rich");
  await expect(editor).not.toHaveClass(/idle/);
  const span = (await editor.locator("span").first().boundingBox())!;
  // Two lines of about 20px in an 80px row start about 20px down.
  expect(span.y - (grid.y + 24)).toBeGreaterThan(12);
  expect(span.y - (grid.y + 24)).toBeLessThan(28);
  if (process.env.SHOT2) await editor.screenshot({ path: process.env.SHOT2 });
});

/** The editor's text as pieces with the marks each has. */
const marks = (page: Page) =>
  page.locator(".grid-rich").evaluate((el) =>
    Array.from(el.querySelectorAll("span")).map((s) => {
      const st = getComputedStyle(s);
      const on = [st.fontWeight === "700" ? "b" : "", st.fontStyle === "italic" ? "i" : "", st.textDecorationLine.includes("underline") ? "u" : ""];
      return [s.textContent, on.filter(Boolean).join("")];
    }),
  );

test("a selected part of a plain cell is made bold, italic and underlined", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells: [[1, 1, "Nội dung chi tiết"]] }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("F2");
  await page.keyboard.press("Home");
  for (let k = 0; k < 8; k++) await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("ControlOrMeta+b");
  await expect(page.locator(".grid-rich")).not.toHaveClass(/idle/);
  expect(await marks(page)).toEqual([["Nội dung", "b"], [" chi tiết", ""]]);
  // The selection stays: italic on the same part.
  await page.keyboard.press("ControlOrMeta+i");
  expect(await marks(page)).toEqual([["Nội dung", "bi"], [" chi tiết", ""]]);
  // The toolbar does the same, here for " chi".
  await page.keyboard.press("ArrowRight");
  for (let k = 0; k < 4; k++) await page.keyboard.press("Shift+ArrowRight");
  await page.getByRole("button", { name: "Gạch chân (Ctrl+U)" }).click();
  expect(await marks(page)).toEqual([["Nội dung", "bi"], [" chi", "u"], [" tiết", ""]]);
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");

  await page.reload();
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await editA1(page);
  expect(await marks(page)).toEqual([["Nội dung", "bi"], [" chi", "u"], [" tiết", ""]]);
  // Bold again on all of the bold part takes it off; the cell itself never turned bold.
  await page.keyboard.press("Home");
  for (let k = 0; k < 8; k++) await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("ControlOrMeta+b");
  expect(await marks(page)).toEqual([["Nội dung", "i"], [" chi", "u"], [" tiết", ""]]);
  await page.keyboard.press("Escape");
  if (process.env.SHOT3) await page.locator(".grid-host").screenshot({ path: process.env.SHOT3, clip: { x: 40, y: 20, width: 220, height: 40 } });
});

test("with nothing selected, bold is for the whole cell", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells: [[1, 1, "abc"]] }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("F2");
  await page.keyboard.press("ControlOrMeta+b");
  await expect(page.locator(".grid-rich")).toHaveClass(/idle/);
  await expect(page.getByRole("button", { name: "Đậm (Ctrl+B)" })).toHaveAttribute("aria-pressed", "true");
});

test("the toolbar colours and sizes a selected part, and shows how it looks", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells: [[1, 1, "Tổng: 100"]] }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("F2");
  for (let k = 0; k < 3; k++) await page.keyboard.press("Shift+ArrowLeft");
  await page.keyboard.press("ControlOrMeta+b");
  const bold = page.getByRole("button", { name: "Đậm (Ctrl+B)" });
  await expect(bold).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Màu chữ" }).click();
  await page.getByRole("button", { name: "#ff0000" }).click();
  await page.getByRole("button", { name: "Tăng cỡ chữ" }).click();
  const look = () =>
    page.locator(".grid-rich").evaluate((el) =>
      Array.from(el.querySelectorAll("span")).map((s) => [s.textContent, getComputedStyle(s).color, getComputedStyle(s).fontWeight, s.style.fontSize !== ""]),
    );
  expect(await look()).toEqual([
    ["Tổng: ", "rgb(31, 31, 31)", "400", false],
    ["100", "rgb(255, 0, 0)", "700", true],
  ]);
  // On the plain part the toolbar shows the cell's own look.
  await page.keyboard.press("Home");
  await page.keyboard.press("Shift+ArrowRight");
  await expect(bold).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.reload();
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await editA1(page);
  expect(await look()).toEqual([
    ["Tổng: ", "rgb(31, 31, 31)", "400", false],
    ["100", "rgb(255, 0, 0)", "700", true],
  ]);
});
