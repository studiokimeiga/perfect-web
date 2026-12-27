// Track `durable-tables`: once the run's hosts are stopped, the schemas the
// guestbook's spec ran on dropped (`schemas.mjs`).
import { ENGINES } from "../host-metadata.mjs";
import { rmSync } from "node:fs";
import { FEED_ROLES, STORE_ROLES, desk, dropped, schemaOf } from "./schemas.mjs";

const ROLES = { feed: FEED_ROLES, store: Object.keys(STORE_ROLES) };

function storesOwn() {
  dropped(schemaOf("shared", "base"));
  rmSync(desk(), { recursive: true, force: true });
}

const schemasOf = (app) =>
  ENGINES.flatMap((engine) => (ROLES[app] ?? [undefined]).map((role) => schemaOf(engine, role)));

export default async function teardown() {
  const app = process.env.PW_E2E_TABLES_APP;
  schemasOf(app).forEach(dropped);
  if (app === "store") storesOwn();
}
