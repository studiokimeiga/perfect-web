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
    const rows = body.match(/<!--pw:s(\d+)@([\w-]+)-->.*?<!--pw:e\1@\2-->/gs).filter((one) => one.includes('class="gift"'));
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

/** The page told by its host to be read again, as it hears it. */
const told = (page) =>
  page.evaluate(() => window.__pwTestApply({ frame: "recovery", protocol: 1, recovery: { recovery: "reload" } }));

/** The demo, hearing its host. */
async function listening(page, ...items) {
  if (items.length > 0) await add(page, ...items);
  await page.goto("/demo/again");
  await ready(page);
  await page.evaluate(() => (window.__t = "this document"));
}

const about = (page, n) => page.locator("#finds .about").nth(n);

test("what a query answers for what its reader typed is as they left it", async ({ page }) => {
  await listening(page);
  // Not in a header as it is.
  await page.locator("#word").fill("héllo");
  await expect(page.locator("#said")).toHaveText("You said héllo.");
  await expect(page.locator("#finds > li").nth(1)).toContainText("héllo, twice");
  await about(page, 0).fill("mine");
  await about(page, 1).click();
  await page.keyboard.type("hal");
  let asked = 0;
  await page.route("**/pw-read?**", (route) => {
    asked += 1;
    return route.fallback();
  });
  await told(page);
  await tookIt(page);
  await page.keyboard.type("f");
  await expect(about(page, 1)).toHaveValue("half");
  await expect(about(page, 0)).toHaveValue("mine");
  await expect(page.locator("#said")).toHaveText("You said héllo.");
  expect(asked, "its document had answered it").toBe(0);
  await page.locator("#word").fill("goodbye");
  await expect(page.locator("#said")).toHaveText("You said goodbye.");
  await expect(page.locator("#finds > li")).toHaveText(["goodbye, once", "goodbye, twice"]);
});

test("what its reader types as the page is read is asked for", async ({ page }) => {
  await listening(page);
  let release;
  const held = new Promise((resolve) => (release = resolve));
  const asked = await answered(page, async (route) => {
    const response = await route.fetch();
    await held;
    await route.fulfill({ response });
  });
  await told(page);
  await expect.poll(() => asked.times).toBe(1);
  await page.locator("#word").fill("later");
  // Answered to the document it was, so nothing is under way as it goes on.
  await expect(page.locator("#said")).toHaveText("You said later.");
  release();
  await tookIt(page);
  await expect(page.locator("#said")).toHaveText("You said later.");
});

test("a query answered at other keys than its page's is asked for", async ({ page }) => {
  await listening(page);
  await page.locator("#word").fill("hello");
  await expect(page.locator("#said")).toHaveText("You said hello.");
  // By a proxy that sends on the headers it knows.
  await answered(page, async (route) => {
    const { "pw-keys": _, ...headers } = route.request().headers();
    await route.continue({ headers });
  });
  await told(page);
  await tookIt(page);
  await expect(page.locator("#said")).toHaveText("You said hello.");
  await expect(page.locator("#finds > li").nth(1)).toContainText("hello, twice");
});

test("a query that got no answer is asked again, until its reader goes on", async ({ page }) => {
  await listening(page);
  const asked = [];
  let isThere = false;
  await page.route("**/pw-read?**", (route) => {
    const { word } = JSON.parse(new URL(route.request().url()).searchParams.get("key"));
    asked.push(word);
    if (isThere) return route.fallback();
    // As one proxy says so, and as another.
    return asked.length === 1
      ? route.fulfill({ status: 502, contentType: "text/html", body: "<h1>Bad gateway</h1>" })
      : route.fulfill({ status: 503, contentType: "application/json", body: '{"message":"no healthy upstream"}' });
  });
  await page.locator("#word").fill("first");
  await expect.poll(() => asked.filter((word) => word === "first").length, { timeout: 15_000 }).toBeGreaterThan(4);
  await expect(page.locator("#said"), "it is waited for").toHaveAttribute("aria-busy", "true");
  await page.locator("#word").fill("second");
  await expect.poll(() => asked.filter((word) => word === "second").length).toBeGreaterThan(0);
  const before = asked.filter((word) => word === "first").length;
  isThere = true;
  await expect(page.locator("#said")).toHaveText("You said second.");
  await expect(page.locator("#said")).not.toHaveAttribute("aria-busy");
  await page.waitForTimeout(2500);
  expect(asked.filter((word) => word === "first")).toHaveLength(before);
});

test("a query that got no answer is the document's to answer", async ({ page }) => {
  await listening(page);
  let asked = 0;
  await page.route("**/pw-read?**", (route) => {
    asked += 1;
    return route.fulfill({ status: 502, contentType: "text/html", body: "<h1>Bad gateway</h1>" });
  });
  await page.locator("#word").fill("hello");
  await expect.poll(() => asked).toBe(2);
  // Between two times it is asked for.
  await page.waitForTimeout(200);
  await told(page);
  await tookIt(page);
  await expect(page.locator("#said")).toHaveText("You said hello.");
  await expect(page.locator("#said")).not.toHaveAttribute("aria-busy");
  await page.waitForTimeout(1500);
  expect(asked).toBe(2);
});

test("a query asked again for what the document answers is answered", async ({ page }) => {
  const back = await demo(page);
  // Asked for by the document the page was, which no one answers now.
  let asked = 0;
  await page.route("**/pw-read?**", (route) => {
    if (new URL(route.request().url()).searchParams.get("binding") === "said") asked += 1;
  });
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

/** As its host would answer: the reader's next read of their cart fails. */
const failNext = (page) => page.context().request.post("/bench/fail?next=read");

test("a page its host could not read is asked for again", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#draft").fill("half");
  const asked = await answered(page, async (route, times) => {
    if (times === 1) await failNext(page);
    await route.fallback();
  });
  await told(page);
  await tookIt(page);
  expect(asked.times).toBe(2);
  await expect(page.locator("#draft")).toHaveValue("half");
});

test("a host that is long away, and then cannot read the page once, keeps it", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#draft").fill("half");
  // Each wait at its shortest: at their longest they are all a test may take.
  await page.evaluate(() => (Math.random = () => 0));
  const asked = await answered(page, async (route, times) => {
    if (times <= 4) return route.fulfill({ status: 502, contentType: "text/html", body: "<h1>Bad gateway</h1>" });
    if (times === 5) await failNext(page);
    return route.fallback();
  });
  await told(page);
  await expect.poll(() => asked.times, { timeout: 30_000 }).toBe(6);
  await tookIt(page);
  await expect(page.locator("#draft")).toHaveValue("half");
});

test("a page its host cannot read is loaded, and says so", async ({ page }) => {
  await listening(page, 0);
  const asked = await answered(page, async (route) => {
    await failNext(page);
    await route.fallback();
  });
  const loaded = page.waitForEvent("load");
  await told(page);
  await loaded;
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
  expect(asked.times).toBe(5);
});

test("a page its host cannot read for another reader is not left up", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#draft").fill("private");
  const asked = [];
  page.on("response", (r) => {
    if (r.url().endsWith("/demo/again")) asked.push(r.status());
  });
  // Another, whose cart cannot be read either.
  await page.context().clearCookies();
  await add(page, 1);
  await failNext(page);
  const loaded = page.waitForEvent("load");
  await told(page);
  await loaded;
  await ready(page);
  expect(asked, "asked for once, and then loaded").toEqual([503, 200]);
  await expect(page.locator("#draft")).toHaveValue("");
});

test("a document cut short is asked for again", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#draft").fill("half");
  const asked = await answered(page, async (route, times) => {
    const response = await route.fetch();
    const body = await response.text();
    // In what it says of itself; and in what it shows, that said whole.
    const cut = [body.indexOf('id="pw-parts"') + 40, body.lastIndexOf("</body>")][times - 1];
    await route.fulfill({ response, body: body.slice(0, cut) });
  });
  await told(page);
  await tookIt(page);
  expect(asked.times).toBe(3);
  await expect(page.locator("#draft")).toHaveValue("half");
});

test("a document that is never whole is loaded", async ({ page }) => {
  await listening(page, 0);
  const asked = await answered(page, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace("</html>", "") });
  });
  const loaded = page.waitForEvent("load");
  await told(page);
  await loaded;
  expect(await page.evaluate(() => window.__t)).toBeUndefined();
  expect(asked.times).toBe(5);
});

test("a document with a proxy's own words after it is whole", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#draft").fill("half");
  const asked = await answered(page, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: `${await response.text()}<!-- kept by a cache -->\n` });
  });
  await told(page);
  await tookIt(page);
  expect(asked.times).toBe(1);
  await expect(page.locator("#draft")).toHaveValue("half");
});

test("what a page asked of its reader is as its document has it", async ({ page }) => {
  await listening(page, 0);
  await answered(page, async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace(/(id="pw-parts">)\{/, '$1{"holds":{"SignedIn~holds":true},');
    await route.fulfill({ response, body });
  });
  await told(page);
  await tookIt(page);
  expect(await page.evaluate(() => window.__pw.parts.holds)).toEqual({ "SignedIn~holds": true });
});

test("a document that cannot be read is loaded", async ({ page }) => {
  await listening(page, 0);
  await answered(page, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/(id="pw-parts">)\{/, "$1") });
  });
  const loaded = page.waitForEvent("load");
  await told(page);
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

test("a page told to be read shows what it did until it is", async ({ page }) => {
  const back = await demo(page, 0, 1);
  const send = await unsent(page);
  await row(page, 0).locator(".gone").click();
  await expect(page.locator("#lines > li")).toHaveCount(1);
  await page.evaluate(() => {
    window.__changed = 0;
    const count = (records) => (window.__changed += records.length);
    new MutationObserver(count).observe(document.querySelector("#lines"), { childList: true });
  });
  back();
  await page.waitForFunction(() => window.__pw.log.some((said) => said.startsWith("recovery")));
  await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 100)));
  // The row its press took away was not put back, to be taken away again.
  expect(await page.evaluate(() => window.__changed)).toBe(0);
  send();
  await tookIt(page);
  await expect(page.locator("#lines > li")).toHaveCount(1);
});

test("a press made and answered as the page is read has it read again", async ({ page }) => {
  await listening(page, 0);
  let release;
  const held = new Promise((resolve) => (release = resolve));
  const asked = await answered(page, async (route, times) => {
    if (times > 1) return route.fallback();
    const response = await route.fetch();
    await held;
    await route.fulfill({ response });
  });
  await told(page);
  await expect.poll(() => asked.times).toBe(1);
  await row(page, 0).locator(".more").click();
  await page.waitForFunction(() => window.__pw.pressing() === 0);
  await page.getByLabel("Why so many").fill("for the party");
  release();
  await tookIt(page);
  expect(asked.times).toBe(2);
  await expect(page.locator("#count")).toHaveText("2");
  await expect(page.getByLabel("Why so many")).toHaveValue("for the party");
});

test("a text's box is the size its reader gave it", async ({ page }) => {
  await listening(page, 0);
  await page.locator("#message").fill("half a message");
  await page.locator("#sent-to").fill("Ada");
  // As the browser writes it when its corner is dragged.
  await page.locator("#message").evaluate((el) => (el.style.width = "300px"));
  await told(page);
  await tookIt(page);
  await expect(page.locator("#message")).toHaveValue("half a message");
  await expect(page.locator("#message")).toHaveAttribute("style", /300px/);
  await expect(page.locator("#sent-to")).toHaveValue("Ada");
});

test("a row that moves takes the focus on its box with it", async ({ page }) => {
  // As in a browser that cannot move a node where it stands.
  await page.addInitScript(() => delete Element.prototype.moveBefore);
  await listening(page, 0, 1);
  await answered(page, async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    const rows = body.match(/<!--pw:s(\d+)@([\w-]+)-->.*?<!--pw:e\1@\2-->/gs).filter((one) => one.includes('class="gift"'));
    await route.fulfill({ response, body: body.replace(rows.join(""), rows.toReversed().join("")) });
  });
  const name = await row(page, 1).locator(".name").textContent();
  await row(page, 1).locator(".gift").focus();
  await told(page);
  await tookIt(page);
  await expect(row(page, 0).locator(".name")).toHaveText(name);
  await expect(row(page, 0).locator(".gift")).toBeFocused();
});

test("a view a signal decides is as the signal has it", async ({ page }) => {
  await page.goto("/page/demo.thread.ThreadPage~ui");
  await ready(page);
  await page.evaluate(() => (window.__t = "this document"));
  await page.getByRole("button", { name: "Add a heading" }).click();
  await page.waitForFunction(() => window.__pw.pressing() === 0);
  const shown = await page.locator("#outline").innerText();
  await told(page);
  await tookIt(page);
  expect(await page.locator("#outline").innerText()).toBe(shown);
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

// The trial's: what the page took and what its host wrote, and whether what
// is missing comes later.
test.afterEach(async ({ page }, info) => {
  if (info.status === info.expectedStatus) return;
  const look = () => page.evaluate(() => ({ t: Math.round(performance.now()), said: document.getElementById("said")?.textContent, log: window.__pw?.log?.slice(-25), at: window.__pw?.takenAt, cursor: window.__pw?.cursor, transport: window.__pw?.transport, reconnects: window.__pw?.reconnects }));
  const first = await look();
  const doc = first.at ?? 0;
  const server = await page.request.get(`/bench/records?doc=${doc}`).then((r) => r.json()).catch(String);
  await page.waitForTimeout(8000);
  console.log(`pw-trial ${info.title} ${JSON.stringify({ first, trail: server?.trail?.slice(-30), later: await look() })}`);
});
