// ADR-0443 — a page read again where it stands.
//
// A page its host had forgotten (started again, or the page was idle), or
// that a change could not be applied to, was loaded again whole: half-typed
// text, an open dialog and the reader's place went with it. Now it takes what
// its document shows, and stays the page it is. Each test holds one thing a
// reader may be in the middle of, or one way that could go wrong.

import { test, expect } from "@playwright/test";

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");

/** A page that hears nothing from its host until `back()`, which then has
 * the host's own answer for a document it does not know. */
async function apart(page) {
  let back;
  const until = new Promise((resolve) => (back = resolve));
  let first;
  await page.route("**/stream?**", async (route) => {
    const url = new URL(route.request().url());
    const doc = url.searchParams.get("doc");
    first ??= doc;
    if (doc !== first) return route.fallback();
    await until;
    url.searchParams.set("doc", "999999999");
    await route.continue({ url: String(url) }).catch(() => {});
  });
  return back;
}

/** The reader's cart, `items` pressed in the store's menu, one after another. */
async function add(page, ...items) {
  const store = await page.context().newPage();
  await store.goto("/StorePage.html");
  await ready(store);
  let count = Number(await store.locator("#cart-count").textContent());
  for (const item of items) {
    await store.locator("#menu button").nth(item).click();
    await expect(store.locator("#cart-count")).toHaveText(String(++count));
  }
  await store.close();
}

/** Something done in another tab of the same reader's. */
async function elsewhere(page, act) {
  const other = await page.context().newPage();
  await other.goto("/demo/again");
  await ready(other);
  await act(other);
  await other.close();
}

/** The demo, its cart holding `items`, cut off from its host. */
async function demo(page, ...items) {
  if (items.length > 0) await add(page, ...items);
  const back = await apart(page);
  await page.goto("/demo/again");
  await ready(page);
  await page.evaluate(() => (window.__t = "this document"));
  return back;
}

/** That the page has gone on as a later document, itself. */
async function tookIt(page) {
  await page.waitForFunction(() => window.__pw.takenAt > 0);
  expect(await page.evaluate(() => window.__t), "the same page").toBe("this document");
}

/** A change the page cannot apply. */
const refused = (page) =>
  page.evaluate(() =>
    window.__pwTestApply({
      frame: "patch_set",
      protocol: 1,
      basis: { resources: [{ entry: "a-new-entry", version: 1 }] },
      patches: [
        { target: { template: window.__pw.parts.schema, instances: [], part: 9999 }, operation: { op: "replace_text", text: "x" } },
      ],
    }),
  );

const row = (page, n) => page.locator("#lines > li").nth(n);

test("what changed is shown, and what its reader was doing goes on", async ({ page }) => {
  const back = await demo(page, 0, 1);
  await page.locator("#loose").fill("loose");
  // Ticked by the host, as there is something in the cart.
  await page.locator("#agreed").uncheck();
  await page.locator("#to").selectOption("friends");
  await page.locator(".tally").click();
  await row(page, 0).locator(".note").fill("for Ada");
  await row(page, 1).locator(".gift").check();
  await page.locator("#more summary").click();
  await page.locator("#sent-to").fill("Ada");
  await page.locator("#draft").click();
  await page.keyboard.type("half a wo");
  await page.keyboard.press("ArrowLeft");
  await elsewhere(page, async (other) => {
    await row(other, 1).locator(".more").click();
    await expect(other.locator("#count")).toHaveText("3");
  });
  await expect(page.locator("#count"), "control: it has not heard").toHaveText("2");
  back();
  await expect(page.locator("#count")).toHaveText("3");
  await tookIt(page);
  await expect(row(page, 1).locator(".more")).toHaveText("2");
  await expect(page.locator("#within")).toHaveText("3 to send");
  await expect(page.locator("#count")).toHaveAttribute("title", "3 in it");
  await expect(row(page, 1)).toHaveAttribute("title", /^2 of /);
  // The reader's own, each of them.
  await expect(page.locator("#echo")).toHaveAttribute("title", "half a wo");
  await expect(page.locator("#draft")).toBeFocused();
  await page.keyboard.type("r");
  await expect(page.locator("#draft")).toHaveValue("half a wro");
  await expect(page.locator("#echo")).toHaveText("half a wro");
  await expect(page.locator("#loose")).toHaveValue("loose");
  await expect(page.locator("#agreed")).not.toBeChecked();
  await expect(page.locator("#to")).toHaveValue("friends");
  await expect(page.locator(".tally")).toHaveText("1");
  await expect(row(page, 0).locator(".note")).toHaveValue("for Ada");
  await expect(row(page, 1).locator(".gift")).toBeChecked();
  expect(await page.locator("#more").evaluate((el) => el.open)).toBe(true);
  await expect(page.locator("#sent-to")).toHaveValue("Ada");
});

test("a dialog stays open, with its reader in it", async ({ page }) => {
  const back = await demo(page);
  await page.locator("#ask").click();
  await page.locator("#answer").click();
  await page.keyboard.type("ye");
  await add(page, 0);
  back();
  await expect(page.locator("#count")).toHaveText("1");
  await tookIt(page);
  expect(await page.locator("#question").evaluate((el) => el.matches(":modal"))).toBe(true);
  await expect(page.locator("#answer")).toBeFocused();
  await page.keyboard.type("s");
  await expect(page.locator("#answer")).toHaveValue("yes");
  await page.keyboard.press("Escape");
  await expect(page.locator("#question")).toHaveCount(0);
});

test("a row is the one it was by its key: gone, put in, and where it was", async ({ page }) => {
  const back = await demo(page, 0, 1);
  const names = () => page.locator("#lines .name").allTextContents();
  const [, second] = await names();
  await row(page, 0).locator(".note").fill("the first's");
  await row(page, 1).locator(".note").fill("the second's");
  await row(page, 1).locator(".note").focus();
  await elsewhere(page, async (other) => {
    await row(other, 0).locator(".gone").click();
    await expect(row(other, 1)).toHaveCount(0);
  });
  await add(page, 2);
  back();
  await tookIt(page);
  const now = await names();
  expect(now).toHaveLength(2);
  const at = now.indexOf(second);
  // The one that stayed is as it was, and nothing of the one that went is
  // shown under the one that came.
  await expect(row(page, at).locator(".note")).toHaveValue("the second's");
  await expect(row(page, at).locator(".note")).toBeFocused();
  await expect(row(page, 1 - at).locator(".note")).toHaveValue("");
});

test("a row before the others is put before them", async ({ page }) => {
  const back = await demo(page, 0, 1, 2);
  await row(page, 1).locator(".note").fill("the second's");
  const names = await page.locator("#lines .name").allTextContents();
  // The document's rows the other way round, and another title.
  await page.route("**/demo/again", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    const rows = body.match(/<!--pw:s(\d+)@([\w-]+)-->.*?<!--pw:e\1@\2-->/gs);
    expect(rows).toHaveLength(3);
    const [head, after] = [body.slice(0, body.indexOf(rows[0])), body.slice(body.indexOf(rows[2]) + rows[2].length)];
    const before = head.replace("<title>Your cart, again<", "<title>Your cart, turned<");
    await route.fulfill({ response, body: before + rows.toReversed().join("") + after });
  });
  back();
  await tookIt(page);
  expect(await page.locator("#lines .name").allTextContents()).toEqual(names.toReversed());
  await expect(page).toHaveTitle("Your cart, turned");
  await expect(row(page, 1).locator(".note")).toHaveValue("the second's");
});

test("text typed in one arm of a block is not shown in the other's", async ({ page }) => {
  const back = await demo(page, 0);
  await row(page, 0).locator(".why").fill("only one, as");
  await row(page, 0).locator(".note").fill("the row's own");
  await page.locator("#sent-to").fill("Ada");
  await elsewhere(page, async (other) => {
    await row(other, 0).locator(".more").click();
    await expect(other.locator("#count")).toHaveText("2");
  });
  back();
  await expect(page.locator("#count")).toHaveText("2");
  await tookIt(page);
  await expect(page.getByLabel("Why so many")).toHaveValue("");
  // Around it, all as it was.
  await expect(row(page, 0).locator(".note")).toHaveValue("the row's own");
  await expect(page.locator("#sent-to")).toHaveValue("Ada");
});

test("a list with its last row gone is empty, and its block another", async ({ page }) => {
  const back = await demo(page, 0);
  await page.locator("#sent-to").fill("Ada");
  await elsewhere(page, async (other) => {
    await other.locator("#clear").click();
    await expect(other.locator("#count")).toHaveText("0");
  });
  back();
  await expect(page.locator("#count")).toHaveText("0");
  await tookIt(page);
  await expect(page.locator("#lines > li")).toHaveCount(0);
  await expect(page.locator("#wish")).toHaveValue("");
  await expect(page.locator("#agreed"), "as the host has it now").not.toBeChecked();
});

test("a query keyed by what its reader typed answers that", async ({ page }) => {
  const back = await demo(page);
  // Typed as it hears nothing: asked for, and not answered.
  await page.locator("#word").fill("hello");
  await expect(page.locator("#said")).toHaveText("You said nothing.");
  await add(page, 0);
  back();
  await expect(page.locator("#count")).toHaveText("1");
  await tookIt(page);
  await expect(page.locator("#said")).toHaveText("You said hello.");
  await page.locator("#word").fill("goodbye");
  await expect(page.locator("#said")).toHaveText("You said goodbye.");
  await expect(page.locator("#said")).not.toHaveAttribute("aria-busy");
});

test("a query asked again for what the document answers is answered", async ({ page }) => {
  const back = await demo(page);
  // Asked for by the document the page was, which no one answers now.
  let asked = 0;
  await page.route("**/pw-read?**", () => void (asked += 1));
  await page.locator("#word").fill("hello");
  await expect.poll(() => asked).toBe(1);
  await page.locator("#word").fill("nothing");
  await expect.poll(() => asked).toBe(2);
  await expect(page.locator("#said")).toHaveAttribute("aria-busy", "true");
  back();
  await tookIt(page);
  await expect(page.locator("#said")).not.toHaveAttribute("aria-busy");
  await expect(page.locator("#said")).toHaveText("You said nothing.");
});

/** Each command kept from the host until the returned is called: what is
 * shown meanwhile is the page's own. */
async function unsent(page) {
  let send;
  const until = new Promise((resolve) => (send = resolve));
  await page.route("**/command/**", async (route) => {
    await until;
    await route.continue();
  });
  return send;
}

test("a press is shown at once, from what the document holds", async ({ page }) => {
  const back = await demo(page, 0, 1);
  const second = await row(page, 1).locator(".name").textContent();
  // Taken away here, and put back in another tab.
  await row(page, 1).locator(".gone").click();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await add(page, 1, 1);
  back();
  await tookIt(page);
  await expect(page.locator("#count")).toHaveText("3");
  await expect(row(page, 1).locator(".name")).toHaveText(second);
  const send = await unsent(page);
  await row(page, 0).locator(".more").click();
  await expect(page.locator("#count")).toHaveText("4");
  const removed = page.waitForResponse((r) => r.url().includes("remove_from_cart"));
  await row(page, 1).locator(".gone").click();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await expect(page.locator("#count")).toHaveText("2");
  send();
  await (await removed).finished();
  await expect(page.locator("#count")).toHaveText("2");
});

test("it goes on hearing its host, and is pressed as before", async ({ page }) => {
  const back = await demo(page, 0);
  // As a host that counted further, before it started again, had told it.
  await page.evaluate(() => {
    const resources = Object.values(window.__pw.parts.entries).map(({ entry }) => ({ entry, version: 1e9 }));
    window.__pwTestApply({ frame: "patch_set", protocol: 1, basis: { resources }, patches: [] });
  });
  const sent = [];
  page.on("request", (r) => {
    if (r.url().includes("/command/")) sent.push(r.headers()["pw-document"]);
  });
  await add(page, 1);
  back();
  await expect(page.locator("#count")).toHaveText("2");
  await tookIt(page);
  // A row put in, one that was there, and a change made elsewhere.
  await row(page, 1).locator(".more").click();
  await expect(page.locator("#count")).toHaveText("3");
  await row(page, 0).locator(".more").click();
  await expect(page.locator("#count")).toHaveText("4");
  expect(sent).toEqual(Array(2).fill(String(await page.evaluate(() => window.__pw.takenAt))));
  await elsewhere(page, async (other) => {
    await other.locator("#clear").click();
    await expect(other.locator("#count")).toHaveText("0");
  });
  await expect(page.locator("#count")).toHaveText("0");
  expect(await page.evaluate(() => window.__pw.ignored ?? 0), "each change taken").toBe(0);
  expect(await page.evaluate(() => window.__t)).toBe("this document");
});

test("a change that cannot be applied is taken the same way", async ({ page }) => {
  const heard = [];
  page.on("request", (r) => {
    if (r.url().includes("/stream?")) heard.push(new URL(r.url()).searchParams.get("doc"));
  });
  await add(page, 0);
  await page.goto("/demo/again");
  await ready(page);
  await page.evaluate(() => (window.__t = "this document"));
  await page.locator("#draft").fill("half");
  // What it shows is not what its host thinks.
  await page.evaluate(() => (document.querySelector("#count").firstChild.nextSibling.data = "wrong"));
  await refused(page);
  await expect(page.locator("#count")).toHaveText("1");
  await tookIt(page);
  await expect(page.locator("#draft")).toHaveValue("half");
  // It hears as the document it is from then on, not once the first one's
  // subscription ends.
  const taken = await page.evaluate(() => window.__pw.takenAt);
  await expect.poll(() => heard.at(-1), { timeout: 1000 }).toBe(String(taken));
  // And again, when it comes to that.
  await page.evaluate(() => (document.querySelector("#count").firstChild.nextSibling.data = "wrong"));
  await refused(page);
  await expect(page.locator("#count")).toHaveText("1", { timeout: 15_000 });
  await page.waitForFunction((before) => window.__pw.takenAt > before, taken);
  // Its first subscription is over: the change is heard once.
  await page.evaluate(() => (window.__pw.log.length = 0));
  await row(page, 0).locator(".more").click();
  await expect(page.locator("#count")).toHaveText("2");
  expect(await page.evaluate(() => window.__pw.ignored ?? 0)).toBe(0);
});

test("a page for another reader is loaded whole, with nothing of this one's", async ({ page }) => {
  const back = await demo(page, 0);
  await page.locator("#draft").fill("private");
  await page.context().clearCookies();
  const loaded = page.waitForEvent("load");
  back();
  await loaded;
  await ready(page);
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
  await expect(page.locator("#count")).toHaveText("0");
  await expect(page.locator("#draft")).toHaveValue("");
});

/** The next documents the page asks for are what `answer` makes of them. */
async function answered(page, answer) {
  const asked = { times: 0 };
  await page.route("**/demo/again", async (route) => {
    if (route.request().isNavigationRequest()) return route.fallback();
    asked.times += 1;
    return answer(route, asked.times);
  });
  return asked;
}

test("a page whose code is another's is loaded whole", async ({ page }) => {
  const back = await demo(page, 0);
  await answered(page, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/"mark":"\w/, '"mark":"-') });
  });
  const loaded = page.waitForEvent("load");
  back();
  await loaded;
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
});

test("a page that cannot be shown is loaded, and says why", async ({ page }) => {
  const back = await demo(page, 0);
  await answered(page, (route) => route.fulfill({ status: 500, contentType: "text/plain", body: "it cannot be shown" }));
  const loaded = page.waitForEvent("load");
  back();
  await loaded;
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
});

test("a page sent on to another address is loaded there", async ({ page }) => {
  const back = await demo(page, 0);
  // As a page that asks its reader to sign in first is.
  await page.evaluate(() => Object.defineProperty(Response.prototype, "redirected", { get: () => true }));
  const loaded = page.waitForEvent("load");
  back();
  await loaded;
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
});

test("a page whose host is not there stays, and asks until it is", async ({ page }) => {
  const back = await demo(page, 0);
  await page.locator("#draft").fill("half");
  const asked = await answered(page, (route, times) => {
    if (times === 1) return route.abort();
    if (times === 2) return route.fulfill({ status: 502, contentType: "text/html", body: "<h1>Bad gateway</h1>" });
    return route.fallback();
  });
  await add(page, 1);
  back();
  await expect(page.locator("#count")).toHaveText("2", { timeout: 15_000 });
  await tookIt(page);
  expect(asked.times).toBe(3);
  await expect(page.locator("#draft")).toHaveValue("half");
});

for (const [how, body] of [
  ["as a proxy does", "<h1>Bad gateway</h1>"],
  ["in the host's own form", '{"cursor":0,"frames":[]}\n'],
]) {
  test(`a subscription refused ${how} is asked again after a pause`, async ({ page }) => {
    await add(page, 0);
    let refused = 0;
    let isBack = false;
    await page.route("**/stream?**", async (route) => {
      if (isBack) return route.fallback();
      refused += 1;
      await route.fulfill({ status: 502, contentType: "text/html", body });
    });
    await page.goto("/demo/again");
    await ready(page);
    await page.waitForTimeout(1500);
    // At once, and 250 ms, 500 ms and a second after the one before.
    expect(refused).toBeGreaterThanOrEqual(2);
    expect(refused).toBeLessThanOrEqual(4);
    isBack = true;
    await add(page, 1);
    await expect(page.locator("#count")).toHaveText("2", { timeout: 15_000 });
  });
}

test("a press made as the page is read is answered first, and the page read again", async ({ page }) => {
  const back = await demo(page, 0);
  let release;
  const held = new Promise((resolve) => (release = resolve));
  const asked = await answered(page, async (route, times) => {
    if (times > 1) return route.fallback();
    // Read before the press, and come after it began.
    const response = await route.fetch();
    await held;
    await route.fulfill({ response });
  });
  let answer;
  const pressed = new Promise((resolve) => (answer = resolve));
  await page.route("**/command/**", async (route) => {
    const response = await route.fetch();
    await pressed;
    await route.fulfill({ response });
  });
  back();
  await expect.poll(() => asked.times).toBe(1);
  await row(page, 0).locator(".more").click();
  await expect(page.locator("#count"), "speculated").toHaveText("2");
  const read = page.waitForResponse((r) => r.url().endsWith("/demo/again"));
  release();
  await (await read).finished();
  await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 200)));
  expect(await page.evaluate(() => window.__pw.takenAt), "not while a press is under way").toBeUndefined();
  answer();
  await expect(page.locator("#count")).toHaveText("2");
  await tookIt(page);
  expect(asked.times).toBe(2);
});

test("what a press was told stays beside it", async ({ page }) => {
  const back = await demo(page, 0);
  await page.route("**/command/**", (route) => route.abort());
  await page.locator("#clear").click();
  const said = page.locator("#clear + .pw-refusal");
  await expect(said).toHaveText(/could not be sent/, { timeout: 15_000 });
  await page.locator("#sent-to").fill("kept");
  await add(page, 1);
  back();
  await expect(page.locator("#count")).toHaveText("2");
  await tookIt(page);
  await expect(said).toHaveText(/could not be sent/);
  await expect(page.locator("#clear")).toHaveAttribute("aria-describedby", await said.getAttribute("id"));
  await expect(page.locator("#sent-to")).toHaveValue("kept");
});
