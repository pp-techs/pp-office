// A merged area is one box: the lines between the cells under it are not drawn.

import { expect, test } from "@playwright/test";

test("borders of the cells under a merge do not cross it", async ({ page }) => {
  const make = async (border: boolean) => {
    const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
    const ops: object[] = [{ t: "input", sheet: 1, cells: [[1, 1, ""], [1, 2, "b"]] }];
    ops.push({ t: "merge", sheet: 1, rect: { r1: 1, c1: 1, r2: 3, c2: 1 }, mode: "all" });
    if (border) ops.push({ t: "border", sheet: 1, rect: { r1: 1, c1: 1, r2: 3, c2: 2 }, kind: "All" });
    expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
    await page.goto(`/d/${id}`);
    const grid = page.locator(".grid-host canvas");
    await expect(grid).toBeVisible();
    await page.waitForTimeout(500);
    const box = (await grid.boundingBox())!;
    // Inside the merged first column, clear of its outline: rows 1-3 are 25px each under the 24px header.
    return page.screenshot({ clip: { x: box.x + 56, y: box.y + 24 + 8, width: 60, height: 58 } });
  };
  const lines = await make(true);
  if (process.env.SHOT) (await import("node:fs")).writeFileSync(process.env.SHOT, lines);
  const plain = await make(false);
  expect(lines.equals(plain)).toBe(true);
});
