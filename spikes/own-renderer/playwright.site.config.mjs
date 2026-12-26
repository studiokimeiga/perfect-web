// pleris.dev in three engines, apart from the main suite, whose hosts serve
// Pleris apps: the built site (`node site/build.mjs`), served with the headers
// Cloudflare will send (`site/serve.mjs`), so the policy its scripts meet
// here is the one they will meet there. `just e14-site` builds and runs it.
import { fileURLToPath } from "node:url";
import { defineConfig, devices } from "@playwright/test";
import { ENGINES } from "./host-metadata.mjs";

const PORT = Number(process.env.SITE_PORT ?? 7791);
// **Traced the same on every machine**, so that a trace is never why a test
// passes on one and fails on another, and with no snapshots of the DOM:
// Playwright takes those by running script of its own in every frame, and the
// page a lesson draws may run none, so Chromium and WebKit reported it as
// refused, in CI alone (2026-12-25). The tests hold that a browser refuses
// nothing here, and go on holding it. A failure keeps its pictures, its steps
// and its console; its requests, which Playwright records with the snapshots,
// it does not.
const trace = { mode: "retain-on-failure", snapshots: false, screenshots: true, sources: true };
const device = { chromium: "Desktop Chrome", firefox: "Desktop Firefox", webkit: "Desktop Safari" };

export default defineConfig({
  testDir: "./e2e-site",
  forbidOnly: true,
  fullyParallel: true,
  reporter: [["list"]],
  use: { baseURL: `http://127.0.0.1:${PORT}`, trace },
  projects: ENGINES.map((name) => ({ name, use: { ...devices[device[name]] } })),
  webServer: {
    command: `node ${JSON.stringify(fileURLToPath(new URL("../../site/serve.mjs", import.meta.url)))} ${PORT}`,
    port: PORT,
    reuseExistingServer: false,
  },
});
