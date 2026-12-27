// Track `durable-tables`: once the run's hosts are stopped, the schemas the
// guestbook's spec ran on dropped (`schemas.mjs`).
import { ENGINES } from "../host-metadata.mjs";
import { rmSync } from "node:fs";
import { FEED_ROLES, STORE_ROLES, desk, dropped, schemaOf } from "./schemas.mjs";

export default async function teardown() {
  const app = process.env.PW_E2E_TABLES_APP;
  const roles = app === "feed" ? FEED_ROLES : app === "store" ? Object.keys(STORE_ROLES) : [undefined];
  for (const engine of ENGINES) for (const role of roles) dropped(schemaOf(engine, role));
  if (app === "store") {
    dropped(schemaOf("shared", "base"));
    rmSync(desk(), { recursive: true, force: true });
  }
}
