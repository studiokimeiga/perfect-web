// pleris.dev in three engines, apart from the main suite, whose hosts serve
// Pleris apps: the built site (`node site/build.mjs`), served with the headers
// Cloudflare will send (`site/serve.mjs`), so the policy its scripts meet
// here is the one they will meet there. `just e14-site` builds and runs it.
import { fileURLToPath } from "node:url";
import { defineConfig, devices } from "@playwright/test";
import { ENGINES } from "./host-metadata.mjs";

const PORT = Number(process.env.SITE_PORT ?? 7791);
const device = { chromium: "Desktop Chrome", firefox: "Desktop Firefox", webkit: "Desktop Safari" };

export default defineConfig({
  testDir: "./e2e-site",
  forbidOnly: true,
  fullyParallel: true,
  reporter: [["list"]],
  use: { baseURL: `http://127.0.0.1:${PORT}`, trace: process.env.CI ? "retain-on-failure" : "off" },
  projects: ENGINES.map((name) => ({ name, use: { ...devices[device[name]] } })),
  webServer: {
    command: `node ${JSON.stringify(fileURLToPath(new URL("../../site/serve.mjs", import.meta.url)))} ${PORT}`,
    port: PORT,
    reuseExistingServer: false,
  },
});
