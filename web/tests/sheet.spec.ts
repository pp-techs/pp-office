import { expect, test, type Page } from "@playwright/test";

test("a workbook still opens in the spreadsheet editor and saves a typed cell", async ({ page }) => {
  const res = await page.request.post("/api/docs", { data: { name: "Bảng thử" } });
  const { id, kind } = await res.json();
  expect(kind).toBe("sheet");
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.type("Xin chào");
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await expect
    .poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1`)).json()).values?.[0]?.[0])
    .toBe("Xin chào");
});

async function sheet(page: Page, user = "An", id?: string) {
  id ??= (await (await page.request.post("/api/docs", { data: { name: "Bảng thử" } })).json()).id as string;
  await page.goto(`/d/${id}?user=${user}`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  return id;
}

const values = (page: Page, id: string, ref: string) => async () => (await (await page.request.get(`/api/docs/${id}/range?ref=${ref}`)).json()).values;

async function enter(page: Page, ...cells: string[]) {
  for (const text of cells) {
    await page.keyboard.type(text);
    await page.keyboard.press("Enter");
  }
}

async function goTo(page: Page, ref: string) {
  await page.getByLabel("Ô hoặc dải ô").fill(ref);
  await page.getByLabel("Ô hoặc dải ô").press("Enter");
}

test("a formula recalculates when its input changes, and undo takes the change back", async ({ page }) => {
  const id = await sheet(page);
  await enter(page, "2", "3", "=SUM(A1:A2)");
  await expect.poll(values(page, id, "A3")).toEqual([[5]]);
  await goTo(page, "A1");
  await enter(page, "10");
  await expect.poll(values(page, id, "A3")).toEqual([[13]]);
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(values(page, id, "A3")).toEqual([[5]]);
});

test("two people see each other's cells, and they are still there after a reload", async ({ page, browser }) => {
  const id = await sheet(page);
  const other = await (await browser.newContext()).newPage();
  await sheet(other, "Binh", id);
  await enter(page, "từ An");
  await goTo(other, "B1");
  await enter(other, "từ Bình");
  await expect.poll(values(page, id, "A1:B1")).toEqual([["từ An", "từ Bình"]]);
  await goTo(page, "B1");
  await expect(page.getByLabel("Thanh công thức")).toHaveValue("từ Bình");
  await page.reload();
  await goTo(page, "B1");
  await expect(page.getByLabel("Thanh công thức")).toHaveValue("từ Bình");
});

test("Enter after a row typed with Tab goes back under where it started", async ({ page }) => {
  const id = await sheet(page);
  await goTo(page, "B2");
  for (const [text, key] of [["a", "Tab"], ["b", "Tab"], ["c", "Enter"], ["d", "Tab"], ["e", "Enter"]]) {
    await page.keyboard.type(text);
    await page.keyboard.press(key);
  }
  await expect.poll(values(page, id, "B2:D3")).toEqual([["a", "b", "c"], ["d", "e", null]]);
  // Moving some other way forgets the start.
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.type("f");
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Ô hoặc dải ô")).toHaveValue("D5");
});

test("a writer can switch a sheet to viewing", async ({ page, request }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "sheet" } })).json();
  await page.goto(`/d/${id}`);
  await page.getByRole("button", { name: "Chế độ" }).click();
  await page.getByRole("menuitem", { name: /Đọc mà không sửa nhầm/ }).click();
  await expect(page.getByRole("textbox", { name: /Công thức|công thức/ })).toHaveJSProperty("readOnly", true);
});
