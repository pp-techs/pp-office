import { expect, test, type Browser, type Page } from "@playwright/test";

async function newDoc(page: Page, name = "Tài liệu thử"): Promise<string> {
  const res = await page.request.post("/api/docs", { data: { name, kind: "text" } });
  expect(res.ok()).toBeTruthy();
  return (await res.json()).id;
}

async function open(browser: Browser, id: string, user: string): Promise<Page> {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(`/d/${id}?user=${encodeURIComponent(user)}`);
  await expect(page.locator(".doc-body")).toBeVisible();
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  return page;
}

const body = (p: Page) => p.locator(".doc-body");
const saved = (p: Page) => expect(p.locator(".save-state")).toContainText("Đã lưu");

test("two people edit one document and see each other", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  const b = await open(browser, id, "Bình");

  await body(a).click();
  await a.keyboard.type("# Kế hoạch quý\nMục tiêu **quan trọng** nhất.\n- Việc một\nViệc hai");
  await expect(body(b).locator("h1")).toHaveText("Kế hoạch quý");
  await expect(body(b).locator("strong")).toHaveText("quan trọng");
  await expect(body(b).locator("ul li")).toHaveCount(2);

  await body(b).locator("h1").click();
  await b.keyboard.press("End");
  await b.keyboard.type(" 2027");
  // The other person's caret label sits inside the heading, so match a prefix.
  await expect(body(a).locator("h1")).toContainText("Kế hoạch quý 2027");
  await expect(a.locator(".collaboration-carets__label")).toHaveText("Bình");
  await expect(a.locator(".peers .avatar")).toHaveCount(1);

  // What both see is what the server keeps.
  await saved(a);
  await saved(b);
  await a.reload();
  await expect(body(a).locator("h1")).toContainText("Kế hoạch quý 2027");
  await expect(body(a).locator("ul li")).toHaveCount(2);
});

test("toolbar formatting and undo", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Dòng đầu tiên");
  // Undo groups what happens within half a second into one step.
  await a.waitForTimeout(700);
  await a.keyboard.press("ControlOrMeta+a");
  await a.getByRole("button", { name: "In đậm (Ctrl+B)" }).click();
  await a.getByRole("button", { name: "Căn giữa" }).click();
  await expect(body(a).locator("p strong")).toHaveText("Dòng đầu tiên");
  await expect(body(a).locator("p")).toHaveCSS("text-align", "center");
  await a.getByRole("button", { name: "Hoàn tác (Ctrl+Z)" }).click();
  await expect(body(a).locator("strong")).toHaveCount(0);
  await expect(body(a).locator("p")).toHaveText("Dòng đầu tiên");
  await expect(body(a).locator("p")).not.toHaveCSS("text-align", "center");
  await a.keyboard.press("End");
  await a.getByRole("button", { name: "Chèn bảng" }).click();
  await expect(body(a).locator("table tr")).toHaveCount(3);
  await saved(a);
  await a.reload();
  await expect(body(a).locator("table tr")).toHaveCount(3);
});

test("comments are shared, answered and resolved", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  const b = await open(browser, id, "Bình");
  await body(a).click();
  await a.keyboard.type("Doanh thu tăng mạnh");
  await body(a).getByText("Doanh thu tăng mạnh").dblclick();
  await a.getByRole("button", { name: "Nhận xét (Ctrl+Alt+M)" }).click();
  await a.getByRole("dialog").locator("textarea").fill("Cần số liệu cụ thể");
  await a.getByRole("dialog").getByRole("button", { name: "Nhận xét" }).click();
  await expect(body(a).locator(".comment-mark")).toHaveCount(1);
  await expect(a.locator(".thread")).toContainText("Cần số liệu cụ thể");

  await b.getByRole("button", { name: "Nhận xét", exact: true }).click();
  await expect(b.locator(".thread")).toContainText("An");
  await b.locator(".thread input").fill("Đã bổ sung");
  await b.locator(".thread input").press("Enter");
  await expect(a.locator(".thread")).toContainText("Đã bổ sung");
  await a.getByRole("button", { name: "Đánh dấu đã giải quyết" }).click();
  await expect(b.locator(".thread")).toHaveCount(0);
  await expect(b.getByText("Hiện 1 nhận xét đã giải quyết")).toBeVisible();
});

// A 1×1 PNG.
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

test("images are stored with the document", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  const b = await open(browser, id, "Bình");
  await body(a).click();
  await a.locator('input[type="file"]').setInputFiles({ name: "cham.png", mimeType: "image/png", buffer: PNG });
  const img = body(b).locator("img");
  await expect(img).toHaveCount(1);
  await expect(img).toHaveAttribute("src", new RegExp(`/api/docs/${id}/assets/[0-9a-f]+`));
  expect(await img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth)).toBe(1);
  const bad = await page.request.post(`/api/docs/${id}/assets`, { data: "<svg/>" });
  expect(bad.status()).toBe(400);
});

test("history shows an earlier revision read-only", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Phiên bản một");
  await saved(a);
  await a.getByRole("button", { name: "Lịch sử" }).click();
  await a.locator(".history-item").first().click();
  await expect(a.locator(".banner")).toContainText("Bạn đang xem phiên bản");
  await expect(body(a)).toHaveAttribute("contenteditable", "false");
  await a.getByRole("button", { name: "Quay lại bản hiện tại" }).click();
  await expect(body(a)).toHaveAttribute("contenteditable", "true");
});

test("home creates a text document and renames it", async ({ page }) => {
  await page.goto("/?user=An");
  await page.getByRole("button", { name: "Tài liệu mới" }).click();
  await expect(page).toHaveURL(/\/d\/[a-z0-9]+/);
  await expect(page.locator(".doc-body")).toBeVisible();
  const title = page.getByLabel("Tên tài liệu");
  await title.fill("Biên bản họp");
  await title.press("Enter");
  await expect(page).toHaveTitle("Biên bản họp – PP Office");
  await page.goto("/?user=An");
  await expect(page.locator(".home-list")).toContainText("Biên bản họp");
});
