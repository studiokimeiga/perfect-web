// Track `durable-tables`: the guestbook and owned-row fixture on PostgreSQL, in three
// engines, apart from the main suite (`playwright.config.mjs`), whose hosts
// keep their tables in memory (ADR-0257). Two parts:
//   - the main suite's own guestbook spec (`e2e/guestbook.spec.mjs`), as
//     written, against hosts whose tables are a PostgreSQL schema of each
//     engine's own: one host per engine at the spec's own ports
//     (GUESTBOOK_PORTS, from PORT), started and stopped by Playwright;
//   - `e2e-tables/guestbook-durable.spec.mjs`, which starts a host of its own
//     per engine, stops it (SIGKILL, then SIGTERM) and starts it again while a
//     reader's page is open, and reloads it: Playwright's `webServer` cannot
//     stop one host while a test runs.
// PW_E2E_TABLES_APP=owned selects the same owned-row spec used in memory,
// with its own build and ports; the default guestbook selection is unchanged.
// PW_E2E_TABLES_APP=feed runs the feed's five specs as the main suite does, on its
// roles' own ports, each host with a schema of its own (ADR-0456), or in memory where
// no database is named.
// PW_E2E_TABLES_APP=store runs the store's ten the same way (ADR-0457), and gives each
// host the socket its operator's commands are asked at.
// Needs the selected app's build, the development server
// (`cargo build -p pw-dev-server`) and PW_TABLES_DATABASE_URL, a throwaway
// database; `just e14-durable-tables` runs it.
import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, devices } from "@playwright/test";
import { ENGINES, GUESTBOOK_PORTS, OWNED_PORTS, PORT, REGISTRY, buildProblem, portsForRole } from "./host-metadata.mjs";
import { ownedCommand } from "./host-plan.mjs";
import { FEED_ROLES, STORE_ROLES, desk, deskSocket, schemaOf } from "./e2e-tables/schemas.mjs";

const ROOT = fileURLToPath(new URL(".", import.meta.url));
const DATABASE = process.env.PW_TABLES_DATABASE_URL ?? "";
const APP = process.env.PW_E2E_TABLES_APP ?? "guestbook";
if (!["guestbook", "owned", "feed", "store"].includes(APP)) throw new Error(`unknown tables app: ${APP}`);
const DIST = ["feed", "store"].includes(APP) ? `${APP}-tables` : APP;
const PORTS = APP === "owned" ? OWNED_PORTS : GUESTBOOK_PORTS;
if (!DATABASE && !["feed", "store"].includes(APP)) {
  throw new Error("PW_TABLES_DATABASE_URL is not set: tables on PostgreSQL need a throwaway database");
}
// The guestbook's build, held as the main suite holds it (ADR-0161,
// ADR-0166): built, with the runtime the repository has, from the sources it
// records. A stale build is refused here rather than served.
const problem = buildProblem(DIST, ROOT);
if (problem) throw new Error(problem);

// **This run's schemas**, one per engine: named once, in the process that
// starts the hosts, and handed to its workers and its teardown through the
// environment, so that every evaluation of this file names the same ones
// (`e2e-tables/schemas.mjs`).
process.env.PW_E2E_TABLES_RUN ??= `${Date.now()}`;

const target = resolve(ROOT, "../../", process.env.CARGO_TARGET_DIR ?? "target", "debug");
const FIRST_ROWS = resolve(ROOT, `../../examples/${DIST}/first-rows.json`);
if (APP === "store") mkdirSync(desk(), { recursive: true, mode: 0o700 });
// The store's hosts: each role's as the main suite has it, one an engine or one for all.
const storeHosts = (role) => Object.entries(portsForRole(role)).map(([engine, port]) => {
  const { identity, provider } = REGISTRY.roles[role];
  return {
    engine, port, schema: schemaOf(engine, role),
    env: {
      PW_TABLES_FIRST_ROWS: FIRST_ROWS,
      PW_OPERATOR_SOCKET: deskSocket(port),
      PW_IDENTITY: identity ? "dev-accounts" : undefined,
      PW_PAYMENTS: provider ? "dev" : undefined,
      PW_PAYMENTS_PORT: provider ? String(portsForRole(provider)[engine]) : undefined,
    },
  };
});
// Each host: whose ports and schema it has, and what is its role's alone.
const HOSTS = APP === "feed"
  ? FEED_ROLES.flatMap((role) => ENGINES.map((engine) => ({
    engine,
    port: portsForRole(role)[engine],
    schema: schemaOf(engine, role),
    env: {
      PW_TABLES_FIRST_ROWS: FIRST_ROWS,
      PW_IDENTITY: ["feed", "uploads"].includes(role) ? undefined : "dev-accounts",
      PW_BLOB_DIR: `dist-feed-tables/blobs-${portsForRole(role)[engine]}`,
    },
  })))
  : APP === "store" ? Object.keys(STORE_ROLES).flatMap(storeHosts)
  : ENGINES.map((engine) => ({ engine, port: PORTS[engine], schema: schemaOf(engine), env: {} }));
const webServer = HOSTS.map(({ port, schema, env }) => ({
  command: ownedCommand([resolve(target, "pw-dev-server"), `dist-${DIST}`]),
  env: {
    PORT: String(port),
    PW_TABLES_DATABASE_URL: DATABASE,
    PW_TABLES_SCHEMA: DATABASE ? schema : undefined,
    PW_TABLES_FIRST_ROWS: undefined,
    PW_IDENTITY: "dev-accounts",
    PW_FEED_DATABASE_URL: "",
    PW_STORE_DATABASE_URL: "",
    KIOKUN_DATA: undefined,
    KIOKUN_APP: undefined,
    PW_BLOB_DIR: undefined,
    PW_PAYMENTS: undefined,
    PW_PAYMENTS_PORT: undefined,
    ...env,
  },
  port,
  reuseExistingServer: false,
  timeout: 60_000,
}));

export default defineConfig({
  testDir: ".",
  testMatch: APP === "feed" ? [...FEED_ROLES.map((role) => `e2e/${role}.spec.mjs`), "e2e-tables/feed/*.spec.mjs"]
    : APP === "store" ? Object.values(STORE_ROLES).flat().map((spec) => `e2e/${spec}.spec.mjs`)
    : APP === "owned" ? ["e2e/owned-rows.spec.mjs"] : ["e2e/guestbook.spec.mjs", "e2e-tables/*.spec.mjs"],
  forbidOnly: true,
  fullyParallel: false,
  workers: ENGINES.length,
  reporter: [["list"]],
  // A test that stops a host and starts it again waits for the new process
  // to be ready, as a deployment's restart does.
  timeout: 90_000,
  // A test that fails on CI keeps its trace, as the main suite's does. Not a
  // retry: a test that fails once is a finding.
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    trace: process.env.CI ? "retain-on-failure" : "off",
  },
  projects: ENGINES.map((name) => ({
    name,
    use: { ...devices[{ chromium: "Desktop Chrome", firefox: "Desktop Firefox", webkit: "Desktop Safari" }[name]] },
  })),
  webServer,
  globalTeardown: fileURLToPath(new URL("./e2e-tables/teardown.mjs", import.meta.url)),
});
