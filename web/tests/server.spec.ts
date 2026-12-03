import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

const server = "../target/release/pp-office-server";

test("a page from another origin is refused", async ({ request, baseURL }) => {
  const evil = { origin: "http://evil.example" };
  expect((await request.get("/api/docs", { headers: evil })).status()).toBe(403);
  expect((await request.post("/api/docs", { headers: evil, data: { name: "x" } })).status()).toBe(403);
  expect((await request.get("/api/docs", { headers: { origin: baseURL! } })).status()).toBe(200);
});

test("an open server does not listen beyond this machine", () => {
  const run = spawnSync(server, [], {
    env: { PP_OFFICE_ADDR: "0.0.0.0:0", PP_OFFICE_DATA: mkdtempSync(join(tmpdir(), "pp-open-")) },
    encoding: "utf8",
    timeout: 10_000,
  });
  expect(run.status).not.toBe(0);
  expect(run.stderr).toContain("refusing to listen");
});

test("a backup taken while the server runs opens with the documents", async ({ request }) => {
  const res = await request.post("/api/docs", { data: { name: "Bản cần giữ" } });
  const { id } = await res.json();
  const dir = mkdtempSync(join(tmpdir(), "pp-backup-"));
  const dest = join(dir, "pp-office.db");
  execFileSync(server, ["backup", dest], { env: { PP_OFFICE_DATA: process.env.PP_E2E_DATA! } });
  expect(existsSync(dest)).toBe(true);
  const names = execFileSync("sqlite3", [dest, `SELECT name FROM docs WHERE id = '${id}'`], { encoding: "utf8" });
  expect(names.trim()).toBe("Bản cần giữ");
  expect(spawnSync(server, ["backup", dest], { env: { PP_OFFICE_DATA: process.env.PP_E2E_DATA! } }).status).not.toBe(0);
});
