// Track `durable-tables`: the PostgreSQL schemas a run of
// `playwright.tables.config.mjs` keeps the guestbook's tables in, one per
// engine, named by the run (`PW_E2E_TABLES_RUN`, which the config sets once,
// in the process that starts the hosts) and by `PORT`, so that two runs on
// one database never share one; and each dropped where `psql` can drop it.
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PORT } from "../host-metadata.mjs";

/** The feed's hosts on PostgreSQL (ADR-0456): one of each role per engine, as in
 * the main suite, each with a schema of its own. */
export const FEED_ROLES = ["feed", "identity", "notifications", "messages", "uploads"];

/** The store's (ADR-0457): its specs by the role whose hosts they are served by. */
export const STORE_ROLES = {
  "base": ["store", "order-total"],
  "mutable:stores": ["stores"],
  "mutable:cart": ["cart"],
  "mutable:availability": ["availability"],
  "store-accounts": ["store-accounts"],
  "store-search": ["store-search"],
  "payments": ["payments"],
  "scheduled-orders": ["scheduled-orders"],
  "reviews": ["reviews"],
};

/** Where this run's hosts take what the store's people ask: a folder of its own user's,
 * as a host requires, and the socket in it of the host at `port`. */
export const desk = () => join(tmpdir(), `pw-desk-${PORT}-${process.env.PW_E2E_TABLES_RUN}`);
export const deskSocket = (port) => join(desk(), String(port));

/** The schema `engine`'s hosts of this run keep the tables in; `role`'s, where
 * the run has hosts of several. */
export const schemaOf = (engine, role) =>
  `pw_e2e_tables_${PORT}_${role ? `${role.replaceAll(/[^a-z]/g, "_")}_` : ""}${engine}_${process.env.PW_E2E_TABLES_RUN}`;

/** `schema` dropped, where `psql` can; one left behind holds a run's entries
 * and nothing else. */
export function dropped(schema) {
  if (!process.env.PW_TABLES_DATABASE_URL) return;
  try {
    execFileSync("psql", [process.env.PW_TABLES_DATABASE_URL ?? "", "-qAtc", `DROP SCHEMA IF EXISTS ${schema} CASCADE`], {
      stdio: "ignore",
    });
  } catch {
    console.warn(`guestbook on PostgreSQL: the schema ${schema} was not dropped (psql)`);
  }
}
