// A page that frames the editor: token and theme go in, a new name comes out.
import { expect, test, type Page } from "@playwright/test";

test("the host gives a token and a theme, and hears of a rename", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { name: "Tên cũ", kind: "text" } })).json();
  await page.goto("/");
  await page.evaluate(
    ([id, origin]) => {
      const frame = document.createElement("iframe");
      frame.style.cssText = "position:fixed;inset:0;width:100%;height:100%";
      (window as unknown as { heard: unknown[] }).heard = [];
      window.addEventListener("message", (ev) => {
        if (ev.data?.type === "pp-office:ready") {
          frame.contentWindow!.postMessage({ type: "pp-office:theme", theme: { toolbarBg: "#ff0000" } }, origin);
          frame.contentWindow!.postMessage({ type: "pp-office:token", token: "t" }, origin);
        } else (window as unknown as { heard: unknown[] }).heard.push(ev.data);
      });
      frame.src = `/d/${id}?embed=${encodeURIComponent(origin)}`;
      document.body.replaceChildren(frame);
    },
    [id, new URL(baseURL!).origin],
  );
  const editor = page.frameLocator("iframe");
  await expect(editor.locator(".toolbar").first()).toHaveCSS("background-color", "rgb(255, 0, 0)");
  const title = editor.getByLabel("Tên tài liệu");
  await title.fill("Tên mới");
  await title.press("Enter");
  const heard = () => page.evaluate(() => (window as unknown as { heard: { type: string }[] }).heard);
  await expect.poll(async () => (await heard()).filter((m) => m.type === "pp-office:renamed")).toEqual([{ type: "pp-office:renamed", id, name: "Tên mới" }]);
  // It also says whether everything is on the server.
  await expect.poll(async () => (await heard()).filter((m) => m.type === "pp-office:save-state").at(-1)).toEqual({ type: "pp-office:save-state", id, state: "saved", pending: 0 });
});

test("the address chooses the language and the theme", async ({ page, request }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  await page.goto(`/d/${id}?lang=en&theme=dark`);
  await expect(page.getByLabel("Document name")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(22, 25, 26)");
  await expect(page.locator(".doc-page").first()).toHaveCSS("background-color", "rgb(255, 255, 255)");
});

/** Frames a document as a host that shares it and knows who can be mentioned. */
async function framed(page: Page, baseURL: string, id: string, offer: { home?: boolean; inbox?: number } = {}) {
  await page.goto("/");
  await page.evaluate(
    ([id, origin, offer]) => {
      const frame = document.createElement("iframe");
      frame.style.cssText = "position:fixed;inset:0;width:100%;height:100%";
      (window as unknown as { heard: unknown[] }).heard = [];
      window.addEventListener("message", (ev) => {
        if (ev.data?.type !== "pp-office:ready") return void (window as unknown as { heard: unknown[] }).heard.push(ev.data);
        frame.contentWindow!.postMessage({ type: "pp-office:host", share: true, ...JSON.parse(offer), people: [{ id: "u1", name: "Nguyễn An" }, { id: "u2", name: "Trần Bình" }] }, origin);
        frame.contentWindow!.postMessage({ type: "pp-office:token", token: "t" }, origin);
      });
      frame.src = `/d/${id}?embed=${encodeURIComponent(origin)}`;
      document.body.replaceChildren(frame);
    },
    [id, new URL(baseURL).origin, JSON.stringify(offer)],
  );
  return page.frameLocator("iframe");
}

const heard = (page: Page) => () => page.evaluate(() => (window as unknown as { heard: unknown[] }).heard);

test("sharing is the host's: the editor only asks for it", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const editor = await framed(page, baseURL!, id);
  const share = editor.getByRole("button", { name: "Chia sẻ" });
  // The primary button keeps its colour among the quiet ones of the title bar.
  await expect(share).toHaveCSS("background-color", "rgb(15, 123, 85)");
  await expect(share).toHaveCSS("color", "rgb(255, 255, 255)");
  await share.click();
  await expect.poll(heard(page)).toContainEqual({ type: "pp-office:share", id });
});

test("@ in a cell's comment offers the host's people and tells it who was named", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const editor = await framed(page, baseURL!, id);
  await expect(editor.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+Alt+m");
  const box = editor.getByPlaceholder("Viết nhận xét…");
  await box.pressSequentially("Xem giúp @bin");
  await expect(editor.getByRole("option")).toHaveText(["Trần Bình"]);
  await box.press("Enter");
  await expect(box).toHaveValue("Xem giúp @Trần Bình ");
  await box.press("ControlOrMeta+Enter");
  await expect.poll(heard(page)).toContainEqual({ type: "pp-office:mention", id, people: ["u2"], text: "Xem giúp @Trần Bình" });
});

test("a name typed after @ in a document's comment is reported too", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  const editor = await framed(page, baseURL!, id);
  const body = editor.getByRole("textbox", { name: "Nội dung tài liệu" });
  await body.click();
  await page.keyboard.type("Điều khoản");
  await page.keyboard.press("Shift+Home");
  await page.keyboard.press("ControlOrMeta+Alt+m");
  const box = editor.getByRole("textbox", { name: "Nhận xét", exact: true });
  await box.pressSequentially("@ngu");
  await editor.getByRole("option", { name: "Nguyễn An" }).click();
  await expect(box).toHaveValue("@Nguyễn An ");
  await box.press("ControlOrMeta+Enter");
  await expect.poll(heard(page)).toContainEqual({ type: "pp-office:mention", id, people: ["u1"], text: "@Nguyễn An" });
});

test("the people offered after @ are not clipped by the comment box", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  const editor = await framed(page, baseURL!, id);
  await editor.getByRole("textbox", { name: "Nội dung tài liệu" }).click();
  await page.keyboard.type("Điều khoản");
  await page.keyboard.press("Shift+Home");
  await page.keyboard.press("ControlOrMeta+Alt+m");
  await editor.getByRole("textbox", { name: "Nhận xét", exact: true }).pressSequentially("@");
  const last = editor.getByRole("option", { name: "Trần Bình" });
  await expect(last).toBeVisible();
  // What is under the middle of the last row is the row, not a clipping parent.
  const hit = await last.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === el;
  });
  expect(hit).toBe(true);
  // And the box does not scroll (or clip) for it.
  await expect(editor.locator(".dialog-body")).toHaveCSS("overflow-y", "visible");
});

test("the page setup says cm and lines its choices up", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  const editor = await framed(page, baseURL!, id);
  await editor.getByRole("menuitem", { name: "Tệp" }).click();
  await editor.getByRole("menuitem", { name: /Thiết lập trang/ }).click();
  const dialog = editor.getByRole("dialog");
  await expect(dialog.locator(".unit-input", { hasText: "cm" })).toHaveCount(4);
  // The radio and its label sit on one line.
  const [radio, label] = await Promise.all([dialog.getByRole("radio", { name: "Dọc" }).boundingBox(), dialog.getByText("Dọc", { exact: true }).boundingBox()]);
  expect(Math.abs(radio!.y + radio!.height / 2 - (label!.y + label!.height / 2))).toBeLessThan(4);
});

for (const [kind, colour] of [["sheet", "rgb(15, 123, 85)"], ["text", "rgb(47, 111, 214)"]]) {
  test(`the logo of a ${kind} keeps its colour and takes the person back to the host`, async ({ page, request, baseURL }) => {
    const { id } = await (await request.post("/api/docs", { data: { kind } })).json();
    const editor = await framed(page, baseURL!, id, { home: true });
    const logo = editor.getByRole("button", { name: "Về thư mục chứa tệp" });
    await expect(logo).toHaveCSS("background-color", colour);
    await expect(logo).toHaveCSS("opacity", "1");
    await logo.click();
    await expect.poll(heard(page)).toContainEqual({ type: "pp-office:home", id });
  });
}

test("a workbook's comments are listed beside it, and answered there", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const editor = await framed(page, baseURL!, id);
  await expect(editor.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+Alt+m");
  const box = editor.getByPlaceholder("Viết nhận xét…");
  await box.fill("Kiểm tra số này");
  await box.press("ControlOrMeta+Enter");
  await expect(editor.locator(".card .comment")).toHaveCount(1);
  // A click outside closes the card.
  await page.mouse.click(700, 20);
  await expect(editor.locator(".card")).toHaveCount(0);
  await editor.locator(".titlebar").getByRole("button", { name: "Nhận xét", exact: true }).click();
  const thread = editor.locator(".panel .thread");
  await expect(thread).toContainText("A1");
  await expect(thread).toContainText("Kiểm tra số này");
  const answer = thread.getByRole("textbox", { name: "Trả lời" });
  await answer.fill("Đã xem");
  await answer.press("Enter");
  await expect(thread.locator(".thread-msg")).toHaveCount(2);
  await thread.getByRole("button", { name: "Đánh dấu đã giải quyết" }).click();
  await expect(thread).toHaveCount(0);
  await editor.getByRole("button", { name: /Hiện 1 nhận xét đã giải quyết/ }).click();
  await expect(thread).toHaveCount(1);
});

test("a host with an inbox gets a bell that says where to open it", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  const bell = page.frameLocator("iframe").getByRole("button", { name: "Thông báo" });
  await framed(page, baseURL!, id);
  await expect(page.frameLocator("iframe").getByRole("button", { name: "Chia sẻ" })).toBeVisible();
  await expect(bell).toHaveCount(0);

  await framed(page, baseURL!, id, { inbox: 3 });
  await expect(bell).toContainText("3");
  await bell.click();
  const size = { width: expect.any(Number), height: expect.any(Number) };
  await expect.poll(heard(page)).toContainEqual({ type: "pp-office:inbox", id, rect: { top: expect.any(Number), left: expect.any(Number), ...size } });
});
