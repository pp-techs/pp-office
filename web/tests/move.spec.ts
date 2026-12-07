// Rows and columns are moved by their headers.

import { expect, test, type Page } from "@playwright/test";

async function sheet(page: Page) {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const cells = [[1, 1, "a"], [1, 2, "b"], [1, 3, "c"], [2, 1, "x"], [3, 1, "y"]];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  const box = (await page.locator(".grid-host canvas").boundingBox())!;
  return { id, box };
}

const values = (page: Page, id: string, ref: string) => async () => (await (await page.request.get(`/api/docs/${id}/range?ref=${ref}`)).json()).values;

// A fresh sheet: a 46px row header, 90px columns, a 24px column header and 25px rows.
const col = (box: { x: number; y: number }, c: number, part = 0.5) => [box.x + 46 + 100 * (c - 1 + part), box.y + 12] as const;
const row = (box: { x: number; y: number }, r: number, part = 0.5) => [box.x + 20, box.y + 24 + 21 * (r - 1 + part)] as const;

async function drag(page: Page, from: readonly [number, number], to: readonly [number, number]) {
  await page.mouse.click(...from);
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, { steps: 5 });
  await page.mouse.up();
}

test("dragging a selected column header moves the column", async ({ page }) => {
  const { id, box } = await sheet(page);
  await drag(page, col(box, 1), col(box, 3, 0.8));
  await expect.poll(values(page, id, "A1:C1")).toEqual([["b", "c", "a"]]);
  // The moved column stays selected.
  await expect(page.getByLabel("Ô hoặc dải ô")).toHaveValue(/^C/);
});

test("dragging a selected row header moves the row", async ({ page }) => {
  const { id, box } = await sheet(page);
  await drag(page, row(box, 3), row(box, 1, 0.2));
  await expect.poll(values(page, id, "A1:A3")).toEqual([["y"], ["a"], ["x"]]);
});

test("the header menu moves a column one place, and undo takes it back", async ({ page }) => {
  const { id, box } = await sheet(page);
  await page.mouse.click(...col(box, 2), { button: "right" });
  await page.getByRole("menuitem", { name: "Di chuyển cột sang trái" }).click();
  await expect.poll(values(page, id, "A1:C1")).toEqual([["b", "a", "c"]]);
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(values(page, id, "A1:C1")).toEqual([["a", "b", "c"]]);
});
