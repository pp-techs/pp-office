// What is frozen stays as it is, however far the rest has scrolled.

import { expect, test } from "@playwright/test";

for (const axis of ["cols", "rows"] as const) {
  test(`scrolled cells do not show through frozen ${axis}`, async ({ page }) => {
    const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
    const send = async (op: object) => expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [op] } })).ok()).toBe(true);
    // Frozen cells are empty but for one long text; the others have text and borders.
    const cells: [number, number, string][] = [];
    for (let r = 1; r <= 60; r++) for (let c = 1; c <= 30; c++) if (axis === "cols" ? c > 2 : r > 2) cells.push([r, c, `r${r}c${c}`]);
    cells.push([1, 1, "a long line that would run on over the cells beside it and further still"]);
    await send({ t: "input", sheet: 1, cells });
    await send({ t: "border", sheet: 1, rect: { r1: 3, c1: 3, r2: 60, c2: 30 }, kind: "All" });
    await send({ t: "freeze", sheet: 1, [axis]: 2 });
    await page.goto(`/d/${id}`);
    const grid = page.locator(".grid-host canvas");
    await expect(grid).toBeVisible();
    const box = (await grid.boundingBox())!;
    // Past the headers: two columns of 90px, or two rows of 25px.
    const frozen = axis === "cols" ? { x: box.x + 50, y: box.y + 60, width: 170, height: 250 } : { x: box.x + 150, y: box.y + 28, width: 400, height: 44 };
    const shot = async () => {
      await page.waitForTimeout(300);
      return page.screenshot({ clip: frozen });
    };
    const before = await shot();
    await page.mouse.move(box.x + 400, box.y + 200);
    await page.mouse.wheel(axis === "cols" ? 135 : 0, axis === "rows" ? 37 : 0);
    expect((await shot()).equals(before)).toBe(true);
  });
}

test("pictures keep to their side of the freeze lines", async ({ page }) => {
  const src = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const image = (c: number) => ({ t: "extra", sheet: 1, kind: "image", id: `i${c}`, value: { anchor: { r: 4, c }, dx: 0, dy: 0, w: 80, h: 60, src } });
  const ops = [{ t: "freeze", sheet: 1, cols: 1 }, { t: "input", sheet: 1, cells: [[100, 40, "far"]] }, image(1), image(3)];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}`);
  const [kept, scrolled] = [page.locator(".object").first(), page.locator(".object").nth(1)];
  await expect(scrolled).toBeVisible();
  const before = (await kept.boundingBox())!;
  const box = (await page.locator(".grid-host canvas").boundingBox())!;
  await page.mouse.move(box.x + 400, box.y + 300);
  await page.mouse.wheel(150, 0);
  await expect.poll(async () => (await scrolled.boundingBox())!.x).toBeLessThan(before.x + before.width + 40);
  // The one in the frozen column has not moved.
  expect((await kept.boundingBox())!.x).toBeCloseTo(before.x, 0);
  // The other one is cut off at the line: the frozen column shows only what is its own.
  const edge = before.x + 85;
  const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest(".object")?.querySelector("img") != null, [edge, before.y + before.height / 2]);
  const at = (await scrolled.boundingBox())!;
  expect(at.x).toBeLessThan(edge);
  expect(hit).toBe(false);
});
