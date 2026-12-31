// Track `durable-tables`: once the run's hosts are stopped, the schemas the
// guestbook's spec ran on dropped (`schemas.mjs`).
import { ENGINES } from "../host-metadata.mjs";
import { FEED_ROLES, dropped, schemaOf } from "./schemas.mjs";

export default async function teardown() {
  const roles = process.env.PW_E2E_TABLES_APP === "feed" ? FEED_ROLES : [undefined];
  for (const engine of ENGINES) for (const role of roles) dropped(schemaOf(engine, role));
}
