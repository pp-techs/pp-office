// File > Print lays the sheet out as a table on paper.

import { expect, test } from "@playwright/test";

test("printing puts the sheet's cells on paper, merged and styled, without the app", async ({ page }) => {
  // The browser's own dialog is replaced by a note of what was on the page.
  await page.addInitScript(() => {
    window.print = () => {
      const w = window as unknown as { printed?: string };
      w.printed = document.querySelector(".print-root")?.innerHTML ?? "";
    };
  });
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const ops = [
    { t: "input", sheet: 1, cells: [[1, 1, "Tiêu đề <b>"], [2, 1, "=1+1"], [3, 1, "ẩn"], [4, 2, "cuối"]] },
    { t: "merge", sheet: 1, rect: { r1: 1, c1: 1, r2: 1, c2: 2 }, mode: "all" },
    { t: "style", sheet: 1, rect: { r1: 2, c1: 1, r2: 2, c2: 1 }, path: "font.b", value: "true" },
    { t: "hideRows", sheet: 1, from: 3, to: 3, hidden: true },
  ];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByRole("button", { name: "In", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { printed?: string }).printed ?? "")).toContain("<table");

  await page.emulateMedia({ media: "print" });
  const root = page.locator(".print-root");
  await expect(root).toBeVisible();
  await expect(page.locator(".grid-host")).toBeHidden();
  await expect(root.locator("tr")).toHaveCount(3);
  await expect(root.locator("td").first()).toHaveText("Tiêu đề <b>");
  await expect(root.locator("td").first()).toHaveAttribute("colspan", "2");
  await expect(root.locator("tr").nth(1).locator("td").first()).toHaveText("2");
  await expect(root.locator("tr").nth(1).locator("td").first()).toHaveCSS("font-weight", "700");
  await expect(root).not.toContainText("ẩn");
  await expect(root).toContainText("cuối");
});

test("charts and images are printed where they float over the cells", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => {
      (window as unknown as { printed?: boolean }).printed = true;
    };
  });
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
  const ops = [
    { t: "input", sheet: 1, cells: [[1, 1, "a"], [1, 2, "1"], [2, 1, "b"], [2, 2, "2"]] },
    { t: "extra", sheet: 1, kind: "chart", id: "c1", value: { anchor: { r: 4, c: 1 }, dx: 0, dy: 0, w: 300, h: 200, type: "column", rect: { r1: 1, c1: 1, r2: 2, c2: 2 }, title: "Doanh số", headerRow: false, labelCol: true } },
    // Column C starts after two columns of 100, row 3 after two rows of 21.
    { t: "extra", sheet: 1, kind: "image", id: "i1", value: { anchor: { r: 3, c: 3 }, dx: 5, dy: 2, w: 40, h: 30, src: dot } },
  ];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.getByRole("img", { name: "Doanh số" })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByRole("button", { name: "In", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { printed?: boolean }).printed ?? false)).toBe(true);

  await page.emulateMedia({ media: "print" });
  const pictures = page.locator(".print-root img");
  await expect(pictures).toHaveCount(2);
  const chart = page.locator('.print-root img[alt="Doanh số"]');
  await expect(chart).toHaveAttribute("src", /^data:image\/png/);
  expect(await chart.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThanOrEqual(300);
  const image = page.locator(`.print-root img[src="${dot}"]`);
  await expect(image).toHaveCSS("left", "205px");
  await expect(image).toHaveCSS("top", "44px");
  // The paper reaches down to the last thing on it.
  expect((await page.locator(".print-root > div").boundingBox())!.height).toBeGreaterThanOrEqual(263);
});

test("frozen rows head every page", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => {
      (window as unknown as { printed?: boolean }).printed = true;
    };
  });
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const ops = [
    { t: "input", sheet: 1, cells: [[1, 1, "Tên"], [2, 1, "An"], [3, 1, "Bình"]] },
    { t: "freeze", sheet: 1, rows: 1, cols: 0 },
  ];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByRole("button", { name: "In", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { printed?: boolean }).printed ?? false)).toBe(true);
  // A table's head is what the browser repeats on each page.
  await expect(page.locator(".print-root thead tr")).toHaveText(["Tên"]);
  await expect(page.locator(".print-root tbody tr")).toHaveText(["An", "Bình"]);
});

test("the page can be turned, fitted to its width and printed without gridlines", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => {
      (window as unknown as { printed?: boolean }).printed = true;
    };
  });
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  // Twenty columns of 100 are far wider than a sheet of A4.
  const ops = [{ t: "input", sheet: 1, cells: [[1, 1, "đầu"], [1, 20, "cuối"]] }];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+p");
  await page.getByLabel("Hướng giấy").selectOption({ label: "Ngang" });
  await page.getByLabel("Vừa bề ngang trang").check();
  await page.getByLabel("Hiện đường lưới").uncheck();
  await page.getByRole("button", { name: "In", exact: true }).click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { printed?: boolean }).printed ?? false)).toBe(true);

  await page.emulateMedia({ media: "print" });
  expect(await page.locator(".print-root style").textContent()).toContain("size:A4 landscape");
  await expect(page.locator(".print-root table")).not.toHaveClass(/lined/);
  // A4 on its side, inside 10 mm margins, is 1047 px wide.
  const width = (await page.locator(".print-root table").boundingBox())!.width;
  expect(width).toBeGreaterThan(1030);
  expect(width).toBeLessThanOrEqual(1048);
});

test("a sheet wider than the paper is shrunk to it unless asked not to", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => {};
  });
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const cells = Array.from({ length: 25 }, (_, c) => [1, c + 1, `cột ${c + 1}`]);
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+p");
  // As Google Sheets starts: the whole width on the page.
  await expect(page.getByRole("checkbox", { name: "Vừa bề ngang trang" })).toBeChecked();
  await page.getByRole("button", { name: "In", exact: true }).click();
  const zoom = await page.waitForFunction(() => (document.querySelector(".print-root > div") as HTMLElement | null)?.style.zoom || "");
  expect(Number(await zoom.jsonValue())).toBeLessThan(1);
});
