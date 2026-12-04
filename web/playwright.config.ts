// Browser tests. They start their own server on a fresh data directory, from
// the release build and the built web client:
//
//   cargo build --release -p pp-office-server && (cd web && bun run build && bun run test:e2e)
import { defineConfig } from "@playwright/test";
import { tmpdir } from "node:os";
import { join } from "node:path";

const port = Number(process.env.PP_E2E_PORT ?? 8797);
// Read again by every worker: the first value is kept in the environment.
process.env.PP_E2E_DATA ??= join(tmpdir(), `pp-office-e2e-${Date.now()}`);

export default defineConfig({
  testDir: "tests",
  timeout: 30_000,
  expect: { timeout: 8_000 },
  fullyParallel: false,
  workers: 2,
  reporter: [["list"]],
  // The tests read the Vietnamese interface.
  use: { locale: "vi-VN", colorScheme: "light", baseURL: `http://127.0.0.1:${port}`, trace: "retain-on-failure" },
  webServer: {
    command: "../target/release/pp-office-server",
    url: `http://127.0.0.1:${port}/api/health`,
    reuseExistingServer: false,
    env: { PP_OFFICE_ADDR: `127.0.0.1:${port}`, PP_OFFICE_DATA: process.env.PP_E2E_DATA, PP_OFFICE_WEB_DIR: "dist" },
  },
});
