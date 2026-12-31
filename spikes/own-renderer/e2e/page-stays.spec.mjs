// ADR-0445 — a page that was to be left, and was not, is a page still.
//
// Where a link's answer is a file to keep, or nothing, the browser stays
// where it was, and says so to no one: `beforeunload` has fired, and nothing
// after it (measured in three engines, 2026-12-24). The page had taken itself
// for one that is leaving from then on. It took no press, followed no link in
// place, and was never read again to recover.

import { test as base, expect } from "@playwright/test";
import { frontOf } from "./front.mjs";

/** The host behind a server of the test's own, which answers `/export` and
 * what else a test says. */
const test = base.extend({
  front: async ({ baseURL }, use) => {
    const front = await frontOf(baseURL);
    await use(front);
    front.close();
  },
});

const ready = (page) =>
  page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");

async function store(page, front, query = "") {
  await page.goto(`${front.at}/stores/47${query}`);
  await ready(page);
  await counting(page);
}

/** From here, how often the page is about to be left: `left`. */
const counting = (page) =>
  page.evaluate(() => {
    window.__left = 0;
    addEventListener("beforeunload", () => window.__left++);
  });
const left = (page) => page.evaluate(() => window.__left);

/** In the page: a link to `/export`, or where `attributes` say. */
function link(attributes = {}) {
  const a = document.querySelector("main").appendChild(document.createElement("a"));
  a.href = "/export";
  a.id = "export";
  a.textContent = "Export";
  for (const [name, v] of Object.entries(attributes)) a.setAttribute(name, v);
}

/** The link followed as a reader does. */
async function follow(page, attributes) {
  await page.evaluate(link, attributes);
  await page.locator("#export").click({ noWaitAfter: true });
}

/** The same, for one the browser loads: the page is about to be left once. */
async function followOut(page, attributes = { "data-pw-reload": "" }) {
  const before = await left(page);
  await follow(page, attributes);
  await expect.poll(() => left(page)).toBe(before + 1);
}

/** Pressed by the page itself: Chromium has a test wait for a load. */
const pressIn = (page, selector, after) =>
  page.evaluate(([selector, after]) => void setTimeout(() => document.querySelector(selector).click(), after), [selector, after]);

/** Of a type no engine shows. Playwright's WebKit on Linux shows a type that it
 * can, a table or a page, whatever `content-disposition` says of it: it is the
 * program around that engine that saves a file (run 52173384526). */
const FILE = {
  headers: { "content-type": "application/zip", "content-disposition": 'attachment; filename="orders.zip"' },
  body: "PK",
};
/** One the browser keeps by its type alone. */
const ARCHIVE = { headers: { "content-type": "application/zip" }, body: "PK" };
const PAGE_TO_KEEP = {
  headers: { "content-type": "text/html; charset=utf-8", "content-disposition": 'attachment; filename="orders.zip"' },
  body: "<!doctype html><title>A report</title>",
};
/** Any word but `inline` says to keep it (RFC 6266). WebKit shows this one. */
const KEPT_BY_ANOTHER_WORD = {
  headers: { "content-type": "text/html", "content-disposition": 'form-data; name="report"; filename="orders.csv"' },
  body: "<!doctype html><title>A report</title>",
};
const NOTHING = { status: 204, headers: { "content-type": "text/html" } };
const OTHERS = { headers: { "content-type": "text/html" }, body: "<!doctype html><title>Another build's</title>" };

/** Nothing is answered until `open`. */
function gate() {
  let open;
  const opened = new Promise((resolve) => (open = resolve));
  return { open, until: () => opened };
}

/** The page takes a press, and follows a link in place. */
async function goesOn(page) {
  await ready(page);
  await expect(page.locator("html")).not.toHaveAttribute("data-pw-navigating");
  await page.getByRole("button", { name: "Add Espresso" }).click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
  await page.evaluate(() => (window.__kept = true));
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
  await expect(page.locator("#cart-lines li")).toHaveCount(1);
  expect(await page.evaluate(() => window.__kept === true), "in place").toBe(true);
}

for (const [what, answer] of [
  ["a file", FILE],
  ["a page to keep", PAGE_TO_KEEP],
]) {
  test(`a link to ${what} gives it to the browser, and the page is as it was`, async ({ page, front, browserName }) => {
    front.on("/export", answer);
    await store(page, front);
    if (answer === PAGE_TO_KEEP && browserName === "webkit" && process.platform === "linux") {
      await follow(page);
      await expect(page, "the browser's to show, and not read into this page").toHaveTitle("A report");
      expect(await left(page)).toBeUndefined();
      return;
    }
    const kept = page.waitForEvent("download");
    await follow(page);
    expect((await kept).suggestedFilename(), "the name its host gives it").toBe("orders.zip");
    await goesOn(page);
  });
}

test("a link after a file is followed in place", async ({ page, front }) => {
  front.on("/export", FILE);
  await store(page, front);
  await page.evaluate(() => (window.__kept = true));
  const kept = page.waitForEvent("download");
  await follow(page);
  await kept;
  await ready(page);
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
  expect(await page.evaluate(() => window.__kept)).toBe(true);
});

test("a page to keep by a word of its own is the browser's to keep or to show", async ({ page, front, browserName }) => {
  front.on("/export", KEPT_BY_ANOTHER_WORD);
  await store(page, front);
  if (browserName === "webkit") {
    await follow(page);
    await expect(page).toHaveTitle("A report");
    return;
  }
  const kept = page.waitForEvent("download");
  await follow(page);
  await kept;
  await goesOn(page);
});

test("a link to nothing leaves the page as it was", async ({ page, front }) => {
  front.on("/export", NOTHING);
  await store(page, front);
  await follow(page);
  await expect.poll(() => front.asked("/export").length).toBe(1);
  await goesOn(page);
  expect(front.asked("/export").length, "asked once").toBe(1);
});

test("a link to what the browser alone knows to be a file leaves a page that goes on", async ({ page, front }) => {
  front.on("/export", ARCHIVE);
  await store(page, front);
  const kept = page.waitForEvent("download");
  await followOut(page, {});
  await kept;
  await goesOn(page);
});

test("a link to a text shows it", async ({ page, front }) => {
  front.on("/export", { headers: { "content-type": "text/plain" }, body: "terms" });
  await store(page, front);
  await follow(page);
  await expect(page).toHaveURL(/\/export$/);
  await expect(page.locator("body")).toHaveText("terms");
});

for (const [what, answer] of [
  ["a file", FILE],
  ["nothing", NOTHING],
]) {
  test(`a page goes on after a link of the browser's own that answers ${what}`, async ({ page, front }) => {
    front.on("/export", answer);
    await store(page, front);
    await followOut(page);
    await goesOn(page);
  });
}

for (const [may, headers] of [
  ["may not", {}],
  ["may", { "access-control-allow-origin": "*" }],
]) test(`a link sent on to another origin's file, which this page ${may} read, leaves a page that goes on`, async ({ page, front }) => {
  front.on("/theirs", { ...FILE, headers: { ...FILE.headers, ...headers } });
  const theirs = front.at.replace("127.0.0.1", "localhost");
  front.on("/export", { status: 302, headers: { "content-type": "text/html", location: `${theirs}/theirs` } });
  await store(page, front);
  const kept = page.waitForEvent("download");
  await followOut(page, {});
  await kept;
  await goesOn(page);
});

test("a page goes on where the browser gave up its next one for a file", async ({ page, front }) => {
  const { until, open } = gate();
  front.on("/export", FILE);
  await store(page, front);
  front.on("/cart", until);
  await page.locator("#header-cart").click();
  await expect(page.locator("html")).toHaveAttribute("data-pw-navigating", "1");
  await followOut(page);
  // Answered later, it would be shown in this one's place.
  await expect.poll(() => front.asked("/cart")[0].isCut, "given up").toBe(true);
  open();
  await goesOn(page);
});

test("a file that is there but once is still there for the browser", async ({ page, front }) => {
  let sent = 0;
  front.on("/export", () => ({ status: 302, headers: { "content-type": "text/html", location: `/once/${++sent}` } }));
  for (const which of ["/once/1", "/once/2"]) {
    let asked = 0;
    front.on(which, () => (asked++ ? { ...OTHERS, status: 410 } : FILE));
  }
  await store(page, front);
  const kept = page.waitForEvent("download");
  await follow(page);
  expect((await kept).suggestedFilename()).toBe("orders.zip");
  await goesOn(page);
});

test("a file a link names is not read into the page", async ({ page, front }) => {
  // One with no end, till the page has given it up.
  const { until, open } = gate();
  front.on("/export", { ...FILE, rest: until });
  await store(page, front);
  await page.evaluate(() => {
    window.__read = 0;
    const text = Response.prototype.text;
    Response.prototype.text = function () {
      if (this.url.endsWith("/export")) window.__read++;
      return text.call(this);
    };
  });
  const kept = page.waitForEvent("download");
  await follow(page);
  await expect.poll(() => front.asked("/export")[0]?.isCut, "given up at its headers").toBe(true);
  open();
  await kept;
  expect(await page.evaluate(() => window.__read)).toBe(0);
});

/** How often `command` is sent to the host. */
async function sentTo(page, command, answer = (route) => route.fallback()) {
  const sent = { times: 0 };
  await page.route(`**/command/${command}`, (route) => {
    sent.times++;
    return answer(route, sent);
  });
  return sent;
}

test("a page that another build's is to replace takes no press", async ({ page, front }) => {
  const { until, open } = gate();
  front.on("/export", async (isPage) => {
    if (isPage) await until();
    return OTHERS;
  });
  const sent = await sentTo(page, "**");
  await store(page, front);
  await page.getByRole("button", { name: "Add Espresso" }).evaluate((add) => {
    addEventListener("beforeunload", () => setTimeout(() => add.click(), 200));
  });
  await page.evaluate(link);
  await pressIn(page, "#export", 0);
  await page.waitForTimeout(1000);
  expect(sent.times).toBe(0);
  open();
  await expect(page).toHaveTitle("Another build's");
});

const committed = (route) => route.fulfill({ json: { committed: true, result: { $case: "ok", $value: null } } });

/** The cart, whose order's page is slow, and how often an order was sent.
 * `__press` presses for it, over and over, once the press before is answered:
 * one made sooner is an order of its own. */
async function orderedOverAndOver(page, front, order, command = committed) {
  await page.goto(`${front.at}/cart`);
  await ready(page);
  await counting(page);
  // Refused, as there is nothing in it: its code is here from now, and WebKit
  // loads none for a page that another is to replace.
  await page.getByRole("button", { name: "Place order" }).click();
  await expect(page.locator("#cart-notice")).toHaveText(/empty/);
  const { until, open } = gate();
  let asked = 0;
  front.on("/order", async (isPage) => {
    if (isPage) await until();
    return order(isPage, ++asked);
  });
  const sent = await sentTo(page, "store.page.place_order", command);
  await page.getByRole("button", { name: "Place order" }).evaluate((place) => {
    const again = () => window.__pw.pressing() === 0 && place.click();
    window.__press = () => {
      again();
      setInterval(again, 100);
    };
  });
  return { sent, open };
}

/** What answers another origin's page, which this one may not read. */
const theirs = (front) => ({
  status: 302,
  headers: { "content-type": "text/html", location: `${front.at.replace("127.0.0.1", "localhost")}/theirs` },
});

for (const [what, order] of [
  ["is another build's", () => OTHERS],
  ["this page may not read", (front) => theirs(front)],
]) {
  test(`an order is sent once, where the page it goes to ${what}`, async ({ page, front }) => {
    front.on("/theirs", OTHERS);
    const { sent, open } = await orderedOverAndOver(page, front, () => order(front));
    await page.evaluate(() => setTimeout(window.__press));
    await page.waitForTimeout(1500);
    expect(sent.times).toBe(1);
    open();
    await expect(page).toHaveTitle("Another build's");
    expect(sent.times).toBe(1);
  });
}

// An iPhone's browser sends no `beforeunload`.
test("an order's page is asked for once, where the browser does not say that it leaves", async ({ page, front }) => {
  await page.addInitScript(() => addEventListener("beforeunload", (e) => e.stopImmediatePropagation(), { capture: true }));
  const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
  await page.evaluate(() => setTimeout(window.__press));
  const asked = () => front.asked("/order").filter(({ isPage }) => isPage).length;
  await expect.poll(asked).toBe(1);
  await page.waitForTimeout(2500);
  expect(asked()).toBe(1);
  expect(sent.times).toBe(1);
  open();
  await expect(page).toHaveTitle("Another build's");
});

for (const [what, attributes] of [
  ["a fragment", { href: "#cart-notice" }],
  ["a file of its page's own naming", { download: "" }],
]) {
  test(`an order is sent once, whoever follows ${what} as its page comes`, async ({ page, front }) => {
    front.on("/export", FILE);
    const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
    await page.evaluate(link, attributes);
    await page.evaluate(() => {
      addEventListener("beforeunload", () => setTimeout(() => document.getElementById("export").click(), 300), { once: true });
      setTimeout(window.__press);
    });
    await page.waitForTimeout(1800);
    expect(sent.times).toBe(1);
    open();
    await expect(page).toHaveTitle("Another build's");
  });
}

test("an order is sent once, where its page takes the place of one that was slow", async ({ page, front }) => {
  const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
  const slow = gate();
  front.on("/export", async () => {
    await slow.until();
    return OTHERS;
  });
  await page.evaluate(link, { "data-pw-reload": "" });
  await page.evaluate(() => addEventListener("beforeunload", () => setTimeout(window.__press, 300), { once: true }));
  await pressIn(page, "#export", 0);
  await page.waitForTimeout(1800);
  expect(sent.times).toBe(1);
  slow.open();
  open();
  await expect(page).toHaveTitle("Another build's");
  expect(new URL(page.url()).pathname, "the later choice").toBe("/order");
});

test("a link followed while another page is on its way is the one that is shown", async ({ page, front }) => {
  const { until, open } = gate();
  front.on("/export", async () => {
    await until();
    return OTHERS;
  });
  await store(page, front);
  await page.evaluate(link, { "data-pw-reload": "" });
  await page.evaluate(() => {
    addEventListener("beforeunload", () => setTimeout(() => document.getElementById("header-cart").click(), 300), { once: true });
  });
  await pressIn(page, "#export", 0);
  await expect(page).toHaveURL(/\/cart$/);
  open();
  await page.waitForTimeout(500);
  await ready(page);
  await expect(page).toHaveURL(/\/cart$/);
});

/** `act` done in the page, `after` it is about to be left: `history.back`, or
 * the element to press. Set up before, as Chromium has a test wait for a
 * load. */
const asItIsLeft = (page, act, after = 300) =>
  page.evaluate(
    ([act, after]) => {
      const does = act === "back" ? () => history.back() : () => document.querySelector(act).click();
      addEventListener("beforeunload", () => setTimeout(does, after), { once: true });
    },
    [act, after],
  );

/** From here the page's own time goes by sixty times as fast, its timers
 * aside: a minute in a second. */
const sped = (page) =>
  page.evaluate(() => {
    const now = performance.now.bind(performance);
    performance.now = () => now() * 60;
  });

/** Over a minute goes by in the page's own time, its timers aside, in the second
 * after it is first about to be left, and never two, however slow this machine
 * is: where a page is `sped`, two seconds in which nothing moves are those two
 * minutes. In the page, as Chromium has a test wait for a load. */
const minutePassesOnceLeft = (page) =>
  page.evaluate(() => {
    const now = performance.now.bind(performance);
    let by = 0;
    performance.now = () => now() + by;
    const passes = (ms) => () => (by += ms);
    addEventListener("beforeunload", () => {
      setTimeout(passes(45_000), 300);
      setTimeout(passes(20_000), 1000);
    }, { once: true });
  });

/** `/export` once the browser may have it, and how often it asked. */
function slowly(front, answer) {
  const { until, open } = gate();
  front.on("/export", async (isPage) => {
    if (isPage) await until();
    return answer;
  });
  return { open, asked: () => front.asked("/export").filter(({ isPage }) => isPage).length };
}

test("a link followed while a text is on its way is the one that is shown", async ({ page, front }) => {
  const { open } = slowly(front, { headers: { "content-type": "text/plain" }, body: "The terms." });
  await store(page, front);
  await page.evaluate(link);
  await asItIsLeft(page, "#header-cart");
  await pressIn(page, "#export", 0);
  await expect(page).toHaveURL(/\/cart$/);
  open();
  await page.waitForTimeout(500);
  await ready(page);
  await expect(page).toHaveURL(/\/cart$/);
});

test("a page gone back to while another is on its way is the one that is shown", async ({ page, front }) => {
  const { open } = slowly(front, OTHERS);
  await store(page, front);
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
  await page.evaluate(link);
  await asItIsLeft(page, "back");
  await pressIn(page, "#export", 0);
  await expect(page).toHaveURL(/\/stores\/47$/);
  open();
  await page.waitForTimeout(500);
  await ready(page);
  await expect(page).toHaveURL(/\/stores\/47$/);
});

test("a place in the page gone back to while another is on its way gives this one back", async ({ page, front, browserName }) => {
  test.skip(browserName !== "chromium", "the others go on loading that one, or do not say");
  slowly(front, OTHERS);
  const sent = await sentTo(page, "**");
  await store(page, front);
  await page.evaluate(() => (location.hash = "main"));
  await page.evaluate(link);
  const add = page.getByRole("button", { name: "Add Espresso" });
  await add.evaluate((add) => (add.id = "add"));
  // Its code is here from now: WebKit loads none for a page it may leave.
  await add.click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
  await asItIsLeft(page, "back");
  await asItIsLeft(page, "#add", 900);
  await pressIn(page, "#export", 0);
  await expect.poll(() => sent.times).toBe(2);
});

test("a place in the page gone back to by the browser's own button holds the page where that may not be so", async ({ page, front, browserName }) => {
  test.skip(browserName === "webkit", "it does not say that a load was stopped");
  slowly(front, OTHERS);
  const sent = await sentTo(page, "**");
  await store(page, front);
  await page.evaluate(() => (location.hash = "main"));
  await page.evaluate(link);
  const add = page.getByRole("button", { name: "Add Espresso" });
  await add.click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
  const leaves = page.evaluate(() => new Promise((leaves) => addEventListener("beforeunload", leaves, { once: true })));
  await pressIn(page, "#export", 0);
  await leaves;
  await page.waitForTimeout(300);
  // Each ends the load, as it says here. Firefox tells the page no more of it than
  // where a script goes back, and the load goes on.
  await expect(page.goBack({ waitUntil: "commit" })).rejects.toThrow(/ERR_ABORTED|CANCELLED_OLD_LOAD/);
  await add.click({ noWaitAfter: true });
  await page.waitForTimeout(500);
  expect(sent.times).toBe(browserName === "chromium" ? 2 : 1);
  await page.locator("#header-cart").click({ noWaitAfter: true });
  await expect(page).toHaveURL(/\/cart$/);
});

test("an order is sent once, whoever goes back to a place in the page as its page comes", async ({ page, front, browserName }) => {
  test.skip(browserName === "chromium", "it ends the load, and says so");
  const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
  await page.evaluate(() => (location.hash = "main"));
  await asItIsLeft(page, "back");
  await page.evaluate(() => setTimeout(window.__press));
  await page.waitForTimeout(1500);
  expect(sent.times).toBe(1);
  open();
  await page.waitForTimeout(500);
  expect(sent.times).toBe(1);
});

test("a page its reader came back to goes nowhere of itself", async ({ page, front }) => {
  const { asked } = slowly(front, OTHERS);
  await store(page, front);
  await page.evaluate(link);
  await page.evaluate(() => {
    const back = () => {
      dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
      location.hash = "main";
    };
    addEventListener("beforeunload", () => setTimeout(back, 300), { once: true });
  });
  await pressIn(page, "#export", 0);
  await page.waitForTimeout(1000);
  expect(asked()).toBe(1);
});

// WebKit does not say that a load was stopped, and reads nothing for a page
// while it loads another for it.
test("a page whose reader stopped its load stays at the link they follow next", async ({ page, front }) => {
  const { asked } = slowly(front, OTHERS);
  await store(page, front);
  await sped(page);
  await page.evaluate(() => {
    window.__kept = true;
    addEventListener("beforeunload", () => setTimeout(() => window.stop(), 300), { once: true });
  });
  await page.evaluate(link);
  await asItIsLeft(page, "#header-cart", 2500);
  await pressIn(page, "#export", 0);
  await expect(page).toHaveURL(/\/cart$/);
  await page.waitForTimeout(500);
  expect(asked()).toBe(1);
  expect(await page.evaluate(() => [location.pathname, window.__kept])).toEqual(["/cart", true]);
});

test("a link followed after one that took over a minute is the one that is shown", async ({ page, front, browserName }) => {
  test.skip(browserName !== "webkit", "the others go on loading that one, and show it");
  const { asked } = slowly(front, OTHERS);
  await store(page, front);
  await sped(page);
  await page.evaluate(link);
  await asItIsLeft(page, "#header-cart", 2500);
  await pressIn(page, "#export", 0);
  await expect(page).toHaveURL(/\/cart$/);
  await page.waitForTimeout(500);
  expect(asked()).toBe(1);
  await expect(page).toHaveURL(/\/cart$/);
});

for (const [what, answer] of [
  ["to a file", () => FILE],
  ["to nothing", () => NOTHING],
  ["that another origin answers", theirs],
]) {
  test(`an order is sent once, and its page shown, whoever follows a link ${what} before it is answered`, async ({ page, front }) => {
    front.on("/export", () => answer(front));
    const slow = gate();
    front.on("/theirs", async () => {
      await slow.until();
      return FILE;
    });
    const { until, open: commit } = gate();
    const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS, async (route) => {
      await until();
      return committed(route);
    });
    await page.evaluate(link);
    await minutePassesOnceLeft(page);
    // The page waits for the order, and then asks what the link is.
    await page.evaluate(() => {
      window.__press();
      setTimeout(() => document.getElementById("export").click(), 200);
    });
    await expect.poll(() => sent.times).toBe(1);
    await page.waitForTimeout(500);
    commit();
    await page.waitForTimeout(1200);
    expect(sent.times, "no second order").toBe(1);
    slow.open();
    open();
    await expect(page).toHaveTitle("Another build's");
    expect(sent.times).toBe(1);
  });
}

test("an order's page that is slow is waited for, and asked for once", async ({ page, front }) => {
  const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
  await sped(page);
  await page.evaluate(() => setTimeout(window.__press));
  // Three minutes of its own: it is sure to come, as this page read it.
  await page.waitForTimeout(3200);
  const whole = () => front.asked("/order").filter(({ isPage }) => isPage).length;
  expect(whole(), "its own load is not ended").toBe(1);
  open();
  await expect(page).toHaveTitle("Another build's");
  expect(whole()).toBe(1);
  expect(sent.times).toBe(1);
});

test("a press that a page's leaving cut off is given up in time", async ({ page, front }) => {
  // WebKit settles no request it keeps alive past a page it began to leave.
  front.on("/export", FILE);
  await store(page, front, "?deadline=1000");
  let held = true;
  const sent = await sentTo(page, "store.page.add_to_cart", (route) => (held ? null : route.fallback()));
  await page.getByRole("button", { name: "Add Espresso" }).click();
  await expect.poll(() => sent.times).toBe(1);
  await followOut(page);
  await expect.poll(() => page.evaluate(() => window.__pw.pressing()), { timeout: 20_000 }).toBe(0);
  held = false;
  await page.getByRole("button", { name: "Add Espresso" }).click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
});

for (const transport of ["stream", "poll"]) {
  test(`what a page is told while it is on its way out, it shows where it stays (${transport})`, async ({ page, context, front }) => {
    const { until, open } = gate();
    front.on("/export", FILE);
    // Held for long: one that is soon asked again would tell it again.
    const held = page.waitForRequest(/\/stream\?.*hold=long/);
    await store(page, front, `?transport=${transport}`);
    await held;
    await page.evaluate(() => (window.__kept = true));
    front.on("/cart", until);
    await page.locator("#header-cart").click();
    await expect(page.locator("html")).toHaveAttribute("data-pw-navigating", "1");
    // The same reader's other tab.
    const other = await context.newPage();
    await store(other, front);
    for (const what of ["Add Espresso", "Add Espresso"]) {
      const added = other.waitForResponse("**/command/store.page.add_to_cart");
      await other.getByRole("button", { name: what }).click();
      await added;
    }
    await expect(other.locator("#header-cart-count")).toHaveText("2");
    await page.waitForTimeout(500);
    await expect(page.locator("#header-cart-count"), "the control: not yet").toHaveText("0");
    await followOut(page);
    await expect(page.locator("#header-cart-count")).toHaveText("2");
    // Told, and not read again for what it had missed.
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => window.__kept), "in place").toBe(true);
    open();
  });
}

/** A change the page cannot apply, for which it is read again. */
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

/** Each document that comes after this one, by its address, on the test's own
 * clock. */
async function documentsAfter(page, front, path = "/stores/47") {
  await page.clock.install({ time: new Date("2026-12-24T12:00:00Z") });
  await page.goto(front.at + path);
  await ready(page);
  await counting(page);
  await page.clock.pauseAt(new Date("2026-12-24T12:01:00Z"));
  // Each as it begins: one that is still being sent has taken the place of the
  // page before it already.
  const seen = [];
  await page.exposeBinding("__began", (_, path) => void seen.push(path));
  await page.addInitScript(() => window === top && window.__began(location.pathname));
  return seen;
}

/** The test's own clock on by `ms`, a second at a time: what a page waits for
 * between two of its timers takes time that this clock does not count. */
async function later(page, ms) {
  for (let gone = 0; gone < ms; gone += 1000) await page.clock.runFor(1000);
  await page.waitForTimeout(300);
}

test("a page that stayed is read again to recover, in place and at once", async ({ page, front }) => {
  front.on("/export", NOTHING);
  await store(page, front);
  await followOut(page);
  await page.evaluate(() => (window.__kept = true));
  await refused(page);
  await expect.poll(() => page.evaluate(() => window.__pw.takenAt ?? 0)).toBeGreaterThan(0);
  expect(await page.evaluate(() => history.state?.again), "nothing is written that would stop a load").toBeUndefined();
  expect(await page.evaluate(() => window.__kept)).toBe(true);
  await goesOn(page);
});

test("one that can only be loaded again is, once the load it may be left for has had a minute", async ({ page, front }) => {
  front.on("/export", NOTHING);
  const seen = await documentsAfter(page, front);
  await followOut(page);
  // From here its document is another reader's.
  let answered = 0;
  await page.route("**/stores/47", async (route) => {
    if (route.request().isNavigationRequest()) return route.fallback();
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/"mark":"[^"]*"/, '"mark":"another"') });
    answered++;
  });
  await refused(page);
  // Answered, and not only asked for: before that it has nothing to go by, and
  // would be seen to wait whether it does or not. The clock goes on meanwhile:
  // WebKit drops what a page asks for while a link's answer is on its way, and
  // the page asks again within the second.
  await expect
    .poll(async () => {
      await page.clock.runFor(500);
      return answered;
    })
    .toBe(1);
  await later(page, 50_000);
  expect(seen).toEqual([]);
  await later(page, 15_000);
  await expect.poll(() => seen).toEqual(["/stores/47"]);
});

test("a page whose reader stopped its order's is loaded again to recover", async ({ page, front, browserName }) => {
  test.skip(browserName === "webkit", "it does not say that a load was stopped");
  await orderedOverAndOver(page, front, () => OTHERS);
  await sped(page);
  await page.evaluate(() => {
    window.__kept = true;
    addEventListener("beforeunload", () => setTimeout(() => window.stop(), 300), { once: true });
  });
  await pressIn(page, "#place-order", 0);
  // Not ready as it was before the press.
  await expect.poll(() => left(page)).toBe(1);
  await ready(page);
  // More than a minute later: its document is another reader's.
  await page.waitForTimeout(1200);
  await page.route("**/cart", async (route) => {
    if (route.request().isNavigationRequest()) return route.fallback();
    const response = await route.fetch();
    await route.fulfill({ response, body: (await response.text()).replace(/"mark":"[^"]*"/, '"mark":"another"') });
  });
  await refused(page);
  await page.waitForFunction(() => window.__kept === undefined, null, { timeout: 3000 });
});

/** A page of the cart whose order is made, and whose order's page is not
 * here, and then is `order`: on the test's own clock. */
async function ordered(page, front, command = committed, before = () => {}, order = OTHERS) {
  const { until, open } = gate();
  let asked = 0;
  front.on("/order", async () => {
    asked++;
    await until();
    return order;
  });
  const seen = await documentsAfter(page, front, "/cart");
  const place = page.getByRole("button", { name: "Place order" });
  await place.click();
  await expect(page.locator("#cart-notice")).toHaveText(/empty/);
  const sent = await sentTo(page, "store.page.place_order", command);
  await before();
  await place.click({ noWaitAfter: true });
  await expect.poll(() => sent.times).toBe(1);
  return { seen, sent, place, open, asked: () => asked };
}

for (const [what, away] of [
  ["a link to a file", follow],
  ["a link of the browser's own", followOut],
]) {
  test(`a page that owes an order's goes there where ${what} came between`, async ({ page, front }) => {
    front.on("/export", FILE);
    const { seen, sent, place, open, asked } = await ordered(page, front);
    await expect.poll(asked).toBe(1);
    const kept = page.waitForEvent("download");
    await away(page);
    await kept;
    await place.click();
    await later(page, 50_000);
    expect(asked(), "not while the browser may be loading a page").toBe(1);
    expect(sent.times, "no second order").toBe(1);
    open();
    await later(page, 15_000);
    await expect(page).toHaveTitle("Another build's");
    expect(asked()).toBe(2);
    expect(seen).toEqual(["/order"]);
    expect(sent.times).toBe(1);
  });
}

test("a link followed just before a page goes to its order's is the one that is shown", async ({ page, front }) => {
  front.on("/export", FILE);
  const { until, open } = gate();
  front.on("/", until);
  const { asked } = await ordered(page, front);
  await expect.poll(asked).toBe(1);
  // It looks each second from the first file, and has a minute from the next.
  const kept = page.waitForEvent("download");
  await followOut(page);
  await kept;
  await page.clock.runFor(500);
  const again = page.waitForEvent("download");
  await page.locator("#export").click({ noWaitAfter: true });
  await again;
  expect(await left(page)).toBe(2);
  await later(page, 60_000);
  expect(asked(), "not yet").toBe(1);
  await page.locator('header a[href="/"]').click({ noWaitAfter: true });
  await expect.poll(() => front.asked("/").length).toBe(1);
  await later(page, 3000);
  expect(asked(), "not while the link's is read").toBe(1);
  open();
  await expect(page).toHaveURL(`${front.at}/`);
});

test("a page that owes an order's goes there though a link's answer was nothing", async ({ page, front }) => {
  front.on("/export", NOTHING);
  const { seen, open, asked } = await ordered(page, front);
  await expect.poll(asked).toBe(1);
  await follow(page);
  open();
  await expect(page).toHaveTitle("Another build's");
  expect(seen).toEqual(["/order"]);
});

test("an order answered once its reader had the browser ask for a file is gone to", async ({ page, front, browserName }) => {
  test.skip(browserName === "webkit", "it tells the page nothing of a command in flight as it begins to load a page");
  front.on("/export", FILE);
  const { until, open: answer } = gate();
  const { seen, sent, open } = await ordered(page, front, async (route) => {
    await until();
    return committed(route);
  });
  const kept = page.waitForEvent("download");
  await followOut(page);
  await kept;
  // It is there before the page's clock goes on: on a slow machine the command's
  // deadline passed first, and it was sent again, as it should be.
  const answered = page.waitForResponse((r) => r.url().includes("store.page.place_order"));
  answer();
  await (await answered).finished();
  open();
  await later(page, 50_000);
  expect(seen, "not while the browser may be loading a page").toEqual([]);
  await later(page, 13_000);
  await expect(page).toHaveTitle("Another build's");
  expect(seen).toEqual(["/order"]);
  expect(sent.times).toBe(1);
});

for (const [what, answer, files] of [
  ["a file", FILE, 1],
  ["nothing", NOTHING, 0],
]) {
  test(`a press that goes to ${what} has gone there, and leaves a page that goes on`, async ({ page, front }) => {
    let kept = 0;
    page.on("download", () => kept++);
    const { seen, sent, place, open } = await ordered(page, front, committed, () => {}, answer);
    open();
    await ready(page);
    await expect.poll(() => kept).toBe(files);
    await later(page, 130_000);
    expect(kept, "once").toBe(files);
    expect(seen).toEqual([]);
    await place.click({ noWaitAfter: true });
    await expect.poll(() => sent.times).toBe(2);
  });
}

/** From here the cart is a page with no layout, which asks for no page itself. */
async function withNoLayout(page) {
  const inParts = /(<script[^>]*id="pw-parts"[^>]*>)([^<]*)/;
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace(inParts, (_, opens, parts) => opens + JSON.stringify({ ...JSON.parse(parts), layout: null }));
    await route.fulfill({ response, body });
  });
}

test("a page with no layout, whose press went to nothing, goes on once that had its time", async ({ page, front }) => {
  await withNoLayout(page);
  const { seen, sent, place, open, asked } = await ordered(page, front, committed, () => {}, NOTHING);
  open();
  await expect.poll(asked).toBe(1);
  await later(page, 110_000);
  await place.click({ noWaitAfter: true });
  await page.waitForTimeout(300);
  expect(sent.times, "held for its page").toBe(1);
  await later(page, 13_000);
  expect(asked(), "once").toBe(1);
  expect(seen).toEqual([]);
  await place.click({ noWaitAfter: true });
  await expect.poll(() => sent.times).toBe(2);
  await expect.poll(asked, "and that goes there too").toBe(2);
});

test("a page with no layout goes to its order's, whose reader had the browser ask for a file", async ({ page, front }) => {
  await withNoLayout(page);
  front.on("/export", FILE);
  let kept;
  const { seen, open, asked } = await ordered(page, front, committed, async () => {
    // Pressed by the page, as a test waits for a load, and by none of its
    // timers, which are the test's.
    await page.evaluate(link);
    await page.evaluate(() => {
      const soon = new MessageChannel();
      soon.port1.onmessage = () => document.getElementById("export").click();
      addEventListener("beforeunload", () => soon.port2.postMessage(0), { once: true });
    });
    kept = page.waitForEvent("download");
  });
  await kept;
  const before = asked();
  open();
  await later(page, 50_000);
  expect(asked()).toBe(before);
  await later(page, 15_000);
  await expect(page).toHaveTitle("Another build's");
  expect(seen).toEqual(["/order"]);
});

test("a page its reader came back to from an order's does not go there again", async ({ page, front }) => {
  const { seen, sent, place, asked } = await ordered(page, front);
  await expect.poll(asked).toBe(1);
  // As its next one is on its way: Playwright's browsers keep no page.
  await page.evaluate(() => {
    dispatchEvent(new Event("beforeunload"));
    dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
  });
  await later(page, 63_000);
  expect(asked()).toBe(1);
  expect(seen).toEqual([]);
  await place.click();
  await expect.poll(() => sent.times, "and it takes a press").toBe(2);
});

test("a page its reader came back to goes nowhere once an earlier press is answered", async ({ page, front }) => {
  await withNoLayout(page);
  const { until, open: answer } = gate();
  const { sent, place, asked } = await ordered(page, front, async (route, { times }) => {
    if (times > 1) return committed(route);
    // The host's own answer: there is nothing in the cart.
    await until();
    return route.fallback();
  });
  await place.click({ noWaitAfter: true });
  await expect.poll(() => sent.times).toBe(2);
  await page.waitForTimeout(300);
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true })));
  answer();
  await later(page, 3000);
  expect(asked()).toBe(0);
  await expect(page).toHaveURL(/\/cart$/);
});

test("a place gone back to while the browser may be loading a page is loaded", async ({ page, front }) => {
  front.on("/export", FILE);
  await store(page, front, "#main");
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
  const kept = page.waitForEvent("download");
  await followOut(page);
  await kept;
  await page.evaluate(() => history.back());
  await expect(page).toHaveURL(/\/stores\/47#main$/);
  await ready(page);
  await expect(page.getByRole("button", { name: "Add Espresso" })).toBeVisible();
});

test("a link followed while an order's page is on its way is the one that is shown", async ({ page, front }) => {
  const { sent, open } = await orderedOverAndOver(page, front, () => OTHERS);
  await page.evaluate(() => {
    addEventListener("beforeunload", () => setTimeout(() => document.querySelector('header a[href="/"]').click(), 300), { once: true });
  });
  await pressIn(page, "#place-order", 0);
  await expect(page).toHaveURL(`${front.at}/`);
  open();
  await page.waitForTimeout(500);
  await ready(page);
  await expect(page).toHaveURL(`${front.at}/`);
  expect(sent.times).toBe(1);
});

test("a page whose reader presses on goes where that press takes it", async ({ page, front }) => {
  front.on("/export", FILE);
  await store(page, front);
  const kept = page.waitForEvent("download");
  await followOut(page);
  await kept;
  await page.getByRole("button", { name: "Add Espresso" }).click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
  await page.locator("#header-cart").click();
  await ready(page);
  // A call to make, or a file: the browser says that it leaves, and no more.
  const again = page.waitForEvent("download");
  await followOut(page);
  await again;
  await page.getByRole("button", { name: "Place order" }).click();
  await expect(page).toHaveURL(/\/order/);
  await ready(page);
});

test("a page whose next one did not start is read again, once the browser has kept a file", async ({ page, front }) => {
  front.on("/export", FILE);
  const seen = await documentsAfter(page, front);
  const { until, open } = gate();
  await page.route(/pw-runtime\.mjs\?document=1/, async (route) => {
    await until();
    await route.abort();
  });
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  const kept = page.waitForEvent("download");
  await followOut(page);
  await kept;
  open();
  await later(page, 50_000);
  expect(seen).toEqual([]);
  await later(page, 13_000);
  await expect.poll(() => seen).toEqual(["/cart"]);
});

/** The store's page, whose layout's link to the cart also has a press, `Add
 * Espresso`'s own, which keeps the browser from following it: as
 * `on:press|prevent` on it is served. No layout here has one. */
async function storeWithPressedLink(page, front) {
  await page.route("**/stores/47", async (route) => {
    const response = await route.fetch();
    const html = await response.text();
    const add = /<button[^>]*aria-label="Add Espresso"[^>]*>/.exec(html)[0];
    const [owner] = /(?<= data-pw=")\d+/.exec(add);
    const [captures] = / data-pw-captures=("[^"]*"|'[^']*')/.exec(add);
    const body = html
      .replace('<a id="header-cart"', () => `<a id="header-cart" data-pw="9000"${captures}`)
      .replace(/(<script[^>]*id="pw-parts"[^>]*>)(.*?)(<\/script>)/s, (_, open, json, close) => {
        const parts = JSON.parse(json);
        const its = parts.parts.find((p) => p.kind === "event" && String(p.owner) === owner);
        parts.parts.push({ ...its, id: 9001, owner: 9000, modifiers: ["prevent"] });
        return open + JSON.stringify(parts).replaceAll("<", "\\u003c") + close;
      });
    await route.fulfill({ response, body });
  });
  await store(page, front);
  await expect(page.locator("#header-cart")).toHaveAttribute("data-pw", "9000");
}

test("a layout's link that has a press takes it, and is not followed", async ({ page, front }) => {
  await storeWithPressedLink(page, front);
  await page.locator("#header-cart").click();
  await expect(page.locator("#header-cart-count")).toHaveText("1");
  await page.locator("#header-cart").click();
  await expect(page.locator("#header-cart-count")).toHaveText("2");
  await expect(page).toHaveURL(/\/stores\/47$/);
  expect(await left(page)).toBe(0);
});

test("a layout's link that has a press is followed where the next page did not start, and was not loaded", async ({ page, front }) => {
  await storeWithPressedLink(page, front);
  await page.route(/\/pw-runtime\.mjs\?(.*&)?document=1\b/, (route) => route.abort());
  // Read in place, and nothing as the browser loads it again.
  front.on("/", (isPage) => (isPage ? NOTHING : null));
  await page.locator('header a[href="/"]').click();
  await expect.poll(() => front.asked("/").filter(({ isPage }) => isPage).length).toBe(1);
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(`${front.at}/`);
  expect(await left(page), "the page is the one it was").toBe(1);
  await page.locator("#header-cart").click({ noWaitAfter: true });
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Your cart");
});

test("a layout's link that has a press is not followed while the next page starts, and is by one that gives it none", async ({ page, front }) => {
  await storeWithPressedLink(page, front);
  const { until, open } = gate();
  await page.route(/\/pw-runtime\.mjs\?(.*&)?document=1\b/, async (route) => {
    await until();
    await route.continue();
  });
  await page.locator('header a[href="/"]').click();
  await expect(page).toHaveURL(`${front.at}/`);
  await page.locator("#header-cart").click({ noWaitAfter: true });
  await page.waitForTimeout(300);
  expect(front.asked("/cart")).toEqual([]);
  open();
  await ready(page);
  await expect(page).toHaveURL(`${front.at}/`);
  expect(await left(page)).toBe(0);
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
});

test("a layout's link that has a press is followed where the next page did not start", async ({ page, front }) => {
  await storeWithPressedLink(page, front);
  await page.evaluate(() => {
    const mark = performance.mark.bind(performance);
    performance.mark = (name, ...rest) => {
      if (name === "pw:activate:start") throw new Error("a runtime that does not start");
      return mark(name, ...rest);
    };
  });
  await page.locator('header a[href="/"]').click();
  await expect(page.locator("html")).toHaveAttribute("data-pw-ready", "failed");
  await page.locator("#header-cart").click();
  await expect(page).toHaveURL(/\/cart$/);
  await ready(page);
});
