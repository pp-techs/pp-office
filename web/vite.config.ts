import { defineConfig } from "vite-plus";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";

// In development the page is served by Vite and talks to the Rust server.
const server = process.env.PP_OFFICE_SERVER ?? "http://127.0.0.1:8787";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": new URL("./src", import.meta.url).pathname } },
  build: { target: "es2022", outDir: "dist", sourcemap: false },
  server: {
    port: 5183,
    proxy: {
      "/api": { target: server, ws: true },
      "/mcp": { target: server },
    },
  },
});
