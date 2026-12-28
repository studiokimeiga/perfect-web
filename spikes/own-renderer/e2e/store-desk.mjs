// **What the store's people do, asked of whichever store is served**: the one whose data is
// the host's Rust, by its test controls, or the one over tables it declares (ADR-0457),
// by its operator's commands, as its people ask them (ADR-0454).
import { execFile } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { deskSocket } from "../e2e-tables/schemas.mjs";

export const ON_TABLES = process.env.PW_E2E_TABLES_APP === "store";
const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const ASKS = resolve(ROOT, process.env.CARGO_TARGET_DIR ?? "target", "debug", "pleris-operate");

/** `command` asked of the host that `request` reaches: whether it committed, and what it
 * said, which is the refusal where it did not. */
async function answered(request, command, args) {
  const { port } = new URL((await request.get("/bench/clock")).url());
  const env = { ...process.env, PW_OPERATOR_SOCKET: deskSocket(port) };
  try {
    await promisify(execFile)(ASKS, [`store.desk.${command}`, ...args.map((arg) => JSON.stringify(arg))], { env });
    return { committed: true, said: "" };
  } catch (error) {
    return { committed: false, said: error.stdout ?? "", why: error.stderr ?? "" };
  }
}

/** `command` asked of the host that `request` reaches. Whether it committed. */
async function asked(request, command, args) {
  const { committed, said, why } = await answered(request, command, args);
  if (!committed) console.warn(`${command}: ${said}${why}`);
  return committed;
}

const posted = async (request, path) => (await request.post(path)).ok();

/** The address of store 47's page: the host's own, or the page's. */
export const STORE_PAGE = ON_TABLES ? "/stores/47" : "/StorePage.html";

const storeOf = (item) => (["drip", "matcha", "scone"].includes(item) ? "48" : "47");

/** `item` renamed on its menu. */
export async function renamed(request, item, name) {
  if (!ON_TABLES) return posted(request, `/command/menu?op=rename&id=${item}&name=${encodeURIComponent(name)}`);
  return asked(request, "rename_dish", [storeOf(item), item, name]);
}

/** `item` listed at $4.00 on store 47's menu after `after`, or last. */
export async function listed(request, item, name, after) {
  if (!ON_TABLES) {
    return posted(request, `/command/menu?op=insert_after&id=${item}&name=${encodeURIComponent(name)}${after ? `&at=${after}` : ""}`);
  }
  return asked(request, "list_dish", ["47", item, name, 400, after ?? "cold-brew"]);
}

/** `item` taken off store 47's menu. */
export async function unlisted(request, item) {
  if (!ON_TABLES) return posted(request, `/command/menu?op=remove&id=${item}`);
  return asked(request, "unlist_dish", ["47", item]);
}

/** `item` sold out, or back. `tell` is whether the open pages are told, which only the
 * host's own control can leave out: an operator's command tells every page. */
export async function stock(request, item, available, tell = false) {
  if (!ON_TABLES) return posted(request, `/bench/stock?item=${item}&available=${available}${tell ? "&tell=true" : ""}`);
  return asked(request, "stock", [storeOf(item), item, available]);
}

/** `store` open from one minute of each day to another. */
export async function hours(request, store, opens, closes) {
  if (!ON_TABLES) return posted(request, `/bench/hours?store=${store}&opens=${opens}&closes=${closes}`);
  return asked(request, "keep_hours", [store, opens, closes]);
}

/** The latest of the orders that the desk says there are, or nothing. */
function latestSaid(said) {
  const orders = said.trim() ? JSON.parse(said).value?.value : null;
  return orders?.[0];
}

/** The latest order of the reader whose session `request` has, delivered. The desk names an
 * order, and says which there are where it is asked for one that there is not. */
export async function delivered(request) {
  if (!ON_TABLES) return posted(request, "/bench/order?status=delivered");
  const { reader } = await (await request.get("/bench/reader")).json();
  const { said, why } = await answered(request, "move_order", [reader, "none-such", { $case: "delivered" }]);
  const latest = latestSaid(said);
  if (!latest) {
    console.warn(`move_order: the reader has no order: ${said}${why}`);
    return false;
  }
  return asked(request, "move_order", [reader, latest, { $case: "delivered" }]);
}
