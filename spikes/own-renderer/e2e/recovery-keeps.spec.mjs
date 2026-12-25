// ADR-0443 — a page read again to recover is as its reader left it.
//
// A page the runtime reads again by itself was emptied of half-typed text
// and put back at its top: the reader asked for neither. What they typed and
// chose goes back with every signal, or none of it does: text without what
// says who it is for could be sent to someone else. Each control below is a
// way that could go wrong: shown to another reader, over the server's newer
// value, in part, kept where a page says not to, or a handler run by it.

import { test, expect } from "@playwright/test";

const ready = (page) =>
  page.waitForFunction(() => document.documentElement.dataset.pwReady === "1");

// Firefox puts text back itself, by a field's place, where it may keep the
// page. A reader's own page is `private, no-store`, and it does not; but a
// document a test answers in the host's place loses that, and it does.
test.beforeEach(async ({ page, browserName }) => {
  if (browserName !== "firefox") return;
  await page.addInitScript(() => {
    document.addEventListener("readystatechange", () => {
      // Before the runtime starts.
      if (document.readyState !== "interactive") return;
      for (const el of document.querySelectorAll("input, textarea")) {
        if (el.value !== el.defaultValue) el.value = el.defaultValue;
      }
    });
  });
});

/** Read again as the reader's own reload is. Playwright's `reload` is a new
 * visit in Firefox, with no state in its entry. */
async function readAgain(page) {
  const loaded = page.waitForEvent("load");
  await page.evaluate(() => {
    location.reload();
  });
  await loaded;
}

/** The cart, whose fields are each bound to a signal. */
async function cart(page) {
  await page.goto("/cart");
  await ready(page);
}

/** A change the document cannot apply. */
const refusedPatch = (page) =>
  page.evaluate(() =>
    window.__pwTestApply({
      frame: "patch_set",
      protocol: 1,
      basis: { resources: [{ entry: "a-new-entry", version: 1 }] },
      patches: [
        {
          target: { template: window.__pw.parts.schema, instances: [], part: 9999 },
          operation: { op: "replace_text", text: "nowhere" },
        },
      ],
    }),
  );

/** `cause` makes the page read itself again; the next document, ready. */
async function recover(page, cause = refusedPatch, meanwhile = async () => {}) {
  await page.evaluate(() => {
    window.__t = "this document";
    // Each of a test's is made at once (ADR-0444).
    history.replaceState({ ...history.state, again: undefined }, "");
    // What this document writes down, for `written`.
    const write = history.replaceState;
    history.replaceState = function (state, ...rest) {
      sessionStorage.setItem("written", JSON.stringify(state));
      return write.call(this, state, ...rest);
    };
  });
  const loaded = page.waitForEvent("load");
  await cause(page);
  await meanwhile();
  await loaded;
  await ready(page);
  expect(await page.evaluate(() => window.__t), "a new document").toBeUndefined();
}

/** What the document before this one wrote in its history entry. */
const written = (page) => page.evaluate(() => sessionStorage.getItem("written"));

async function type(page, selector, text) {
  await page.locator(selector).click();
  await page.keyboard.type(text);
  await expect(page.locator(selector)).toHaveValue(text);
}

const signal = (page, name) => page.evaluate((name) => window.__pw.signals[name], name);

/** Everything the page asks its host for, but the page itself. */
function asked(page) {
  const all = [];
  page.on("request", (r) => {
    if (/\/(command|handler)\//.test(r.url())) all.push(new URL(r.url()).pathname);
  });
  return all;
}

/** The demo's fields, each bound to a signal, one of them in a block that a
 * signal shows. */
async function demo(page) {
  await page.goto("/page/demo.bind.BindPage~ui");
  await ready(page);
}

test("half-typed text is there after the page reads itself again, and its signal with it", async ({
  page,
}) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  // The field and the signal it is bound to agree, as after typing: a press
  // reads the signal.
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
});

test("what says who a text is for goes back with it", async ({ page }) => {
  await demo(page);
  // A signal a button sets, what it decides, and a block it shows.
  await page.locator("#grace").click();
  await page.locator("#edit").click();
  await type(page, "#note", "for Grace alone");
  await recover(page);
  await expect(page.locator("#hello")).toHaveText("Hello, Grace");
  await expect(page.locator("#name")).toHaveValue("Grace");
  await expect(page.locator("#note")).toHaveValue("for Grace alone");
  await expect(page.locator("#note-echo")).toHaveText("for Grace alone");
  await expect(page.locator("#note")).toBeFocused();
  await page.keyboard.type("!");
  await expect(page.locator("#note-echo")).toHaveText("for Grace alone!");
});

test("what is chosen goes back with what is typed", async ({ page }) => {
  const chosen =
    '<select name="to"><option>everyone</option><option>alice</option></select>' +
    '<select name="cc" multiple><option>bob</option><option>carol</option><option>dan</option></select>' +
    '<input type="checkbox" name="internal"><input type="checkbox" name="sign" checked>' +
    '<input type="radio" name="how" value="now" checked><input type="radio" id="later" name="how" value="later">' +
    '<textarea name="reply"></textarea>';
  await endingWith(page, chosen, chosen);
  await page.locator('[name="to"]').selectOption("alice");
  await page.locator('[name="cc"]').selectOption(["bob", "dan"]);
  await page.locator('[name="internal"]').check();
  await page.locator('[name="sign"]').uncheck();
  await page.locator("#later").check();
  await type(page, '[name="reply"]', "between us");
  await recover(page);
  await expect(page.locator('[name="reply"]')).toHaveValue("between us");
  await expect(page.locator('[name="to"]')).toHaveValue("alice");
  await expect(page.locator('[name="cc"]')).toHaveValues(["bob", "dan"]);
  await expect(page.locator('[name="internal"]')).toBeChecked();
  await expect(page.locator('[name="sign"]')).not.toBeChecked();
  await expect(page.locator("#later")).toBeChecked();
});

test("a signal that starts again as its block is shown is as it was", async ({ page }) => {
  // The note ends with the block that shows it (ADR-0144).
  await manifestChanged(page, "page/demo.bind.BindPage~ui", (parts) => {
    parts.live.find((l) => l.kind === "conditional").owns = ["note"];
  });
  await demo(page);
  await page.locator("#edit").click();
  await type(page, "#note", "HALF");
  await recover(page);
  await expect(page.locator("#note")).toHaveValue("HALF");
  await expect.poll(() => signal(page, "note")).toBe("HALF");
});

test("nothing is run, sent or gone to by it", async ({ page }) => {
  // Every handler sends, whatever it hears, the field's focus gone among it.
  await manifestChanged(page, "cart", (parts) => {
    const at = parts.parts.find((p) => p.kind === "event" && p.event === "input");
    for (const event of ["blur", "change"]) parts.parts.push({ ...at, id: event === "blur" ? 901 : 902, event });
  });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await type(page, "#tip-amount", "4.5");
  await page.locator("#apply-promo").focus();
  await page.locator("#tip-amount").focus();
  const all = asked(page);
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect(page.locator("#tip-amount")).toHaveValue("4.5");
  await expect(page.locator("#tip-amount")).toBeFocused();
  expect(all).toEqual([]);
});

test("the reader goes on typing where they were", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HAF");
  await page.keyboard.press("ArrowLeft");
  await recover(page);
  await expect(page.locator("#promo-code")).toBeFocused();
  await page.keyboard.type("L");
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

test("the page is where it was", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 400 });
  await page.goto("/StorePage.html");
  await ready(page);
  await page.evaluate(() => scrollTo(0, 150));
  await recover(page);
  expect(await page.evaluate(() => scrollY)).toBe(150);
});

test("it is kept for that one reading, and leaves nothing behind", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  expect(await written(page), "it came by the entry").toContain("HALF");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("HALF");
  // The reader's own reload is theirs: nothing is kept across it.
  await readAgain(page);
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
});

test("another reader is shown none of it", async ({ page, context }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  // Signed out, or in as someone else, in another tab: the next document is
  // another session's.
  await context.clearCookies();
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("HALF");
});

/** The cart's document, its parts manifest as `change` leaves it, or that of
 * the page at `path`. */
async function manifestChanged(page, path, change) {
  await page.route(`**/${path}`, async (route) => {
    const response = await route.fetch();
    const text = await response.text();
    const body = text.replace(
      /(<script type="application\/json" id="pw-parts">)(.*?)(<\/script>)/s,
      (_, open, json, close) => {
        const parts = JSON.parse(json);
        change(parts, text);
        return open + JSON.stringify(parts).replaceAll("<", "\\u003c") + close;
      },
    );
    await route.fulfill({ response, body });
  });
}

for (const [what, change] of [
  ["is of another template, as after a deployment", (parts) => (parts.schema = "0000000000000000")],
  ["starts at a newer value of the server's", (parts) => (parts.signals.code = "NEWER")],
  ["names no reader", (parts) => delete parts.reader],
]) {
  test(`a next page that ${what} is as it is rendered, and where it was`, async ({ page }) => {
    await page.setViewportSize({ width: 900, height: 300 });
    let next = false;
    await manifestChanged(page, "cart", (parts) => next && change(parts));
    await cart(page);
    await type(page, "#promo-code", "HALF");
    await type(page, "#tip-amount", "4.5");
    await page.evaluate(() => scrollTo(0, 40));
    next = true;
    await recover(page);
    await expect(page.locator("#promo-code")).toHaveValue("");
    await expect(page.locator("#tip-amount")).toHaveValue("");
    expect(await signal(page, "tip_typed")).toBe("");
    expect(await page.evaluate(() => scrollY)).toBe(40);
  });
}

test("what the reader does first in the new page is not undone", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 300 });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.evaluate(() => scrollTo(0, 120));
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () => {
      document.getElementById("promo-code").value = "typed already";
      document.getElementById("tip-amount").focus({ preventScroll: true });
      scrollTo(0, 40);
    });
  });
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("typed already");
  await expect(page.locator("#tip-amount")).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(40);
});

test("focus stays where the reader has put it", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.addInitScript(() => {
    document.addEventListener("DOMContentLoaded", () =>
      document.getElementById("tip-amount").focus(),
    );
  });
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect(page.locator("#tip-amount")).toBeFocused();
});

test("it is kept where the server asks for the page to be read again", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page, (page) =>
    page.evaluate(() =>
      window.__pwTestApply({ frame: "recovery", recovery: { recovery: "reload" } }),
    ),
  );
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

test("a signal that is a view's own is the one that follows", async ({ page }) => {
  // The field as a use of a view holds it: its `code` is that use's.
  const field = '<input data-pw="4" id="promo-code" type="text" value="">';
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    expect(body).toContain(field);
    const used = field.replace("id=", `data-pw-signals='{"code":"tip_typed"}' id=`);
    await route.fulfill({ response, body: body.replace(field, used) });
  });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.tip_typed)).toBe("HALF");
  expect(await page.evaluate(() => window.__pw.signals.code)).toBe("");
});

/** A field put in the page by the test, in a form, and typed in. */
async function field(page, id, how = {}, form = {}) {
  await page.evaluate(
    ([id, how, form]) => {
      const made = (tag, how) => {
        const el = document.createElement(tag);
        for (const [k, v] of Object.entries(how)) el.setAttribute(k, v);
        return el;
      };
      const el = made("input", { id, ...how });
      const around = made("form", form);
      document.body.append(around);
      around.append(el);
      el.value = `text of ${id}`;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    [id, how, form],
  );
}

test("a page with a field it says not to keep typed in writes nothing down", async ({ page }) => {
  await cart(page);
  // The control: an ordinary field is written down.
  await type(page, "#promo-code", "HALF");
  await recover(page);
  expect(await written(page)).toContain("HALF");
  for (const [id, how, form] of [
    ["a-current-one", { autocomplete: "current-password" }],
    ["a-new-one", { autocomplete: "new-password" }],
    ["a-code", { autocomplete: "one-time-code" }],
    ["a-card", { autocomplete: "section-a billing cc-number" }],
    ["not-kept", { autocomplete: "OFF" }],
    ["in-an-off-form", {}, { autocomplete: "off" }],
  ]) {
    await cart(page);
    await type(page, "#promo-code", "HALF");
    await field(page, id, how, form);
    // Gone since, and a signal may have it still.
    await page.evaluate((id) => document.getElementById(id).remove(), id);
    await recover(page);
    expect(await written(page), id).toContain("scroll");
    expect(await written(page), id).not.toMatch(/text of|HALF/);
  }
});

// Which pages can show one, the server says of the whole template
// (`tests/reader_mark.rs`). This is one that something else put here.
test("a page that shows a password field writes nothing down, whatever is typed in it", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.evaluate(() => {
    document.body.appendChild(document.createElement("input")).type = "password";
  });
  await recover(page);
  expect(await written(page)).toContain("scroll");
  expect(await written(page)).not.toContain("HALF");
});

test("a page that cannot be written down is read again all the same", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page, async (page) => {
    await page.evaluate(() => {
      const write = history.replaceState;
      history.replaceState = function (state, ...rest) {
        if (state?.kept) throw new DOMException("too large", "DataCloneError");
        return write.call(this, state, ...rest);
      };
    });
    await refusedPatch(page);
  });
  await expect(page.locator("#promo-code")).toHaveValue("");
});

test("what is typed where no field is, or a file, is not kept, nor anything with it", async ({ page }) => {
  for (const does of [
    async () => {
      await page.evaluate(() => {
        const edited = document.body.appendChild(document.createElement("div"));
        edited.contentEditable = "true";
        edited.id = "edited";
      });
      await page.locator("#edited").click();
      await page.keyboard.type("a letter");
    },
    async () => {
      await page.evaluate(() => {
        const el = document.body.appendChild(document.createElement("input"));
        el.type = "file";
        el.id = "a-file";
      });
      // What a file field holds is a name on the reader's device.
      const file = { name: "a-private-name.txt", mimeType: "text/plain", buffer: Buffer.from("x") };
      await page.locator("#a-file").setInputFiles(file);
    },
  ]) {
    await cart(page);
    await type(page, "#promo-code", "HALF");
    await does();
    await recover(page);
    expect(await written(page)).toContain("scroll");
    expect(await written(page)).not.toMatch(/letter|private|HALF/);
    await expect(page.locator("#promo-code")).toHaveValue("");
  }
});

test("a document that names no reader writes nothing down", async ({ page }) => {
  await manifestChanged(page, "cart", (parts) => delete parts.reader);
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  expect(await written(page)).toContain("scroll");
  expect(await written(page)).not.toContain("HALF");
});

/** The cart with `before` at the end of it, and `after` in the documents that
 * follow. */
async function endingWith(page, before, after) {
  let end = before;
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    expect(body).toContain("</main>");
    await route.fulfill({ response, body: body.replace("</main>", `${end}</main>`) });
  });
  await cart(page);
  end = after;
}

const row = (token, field) => `<!--pw:s900@${token}--><p>${field}</p><!--pw:e900@${token}-->`;
const ALICE = "AAAAAAAAAAAAAAAA";
const BOB = "BBBBBBBBBBBBBBBB";
const REPLY = '<textarea name="reply"></textarea>';
const LEFT = { reply: "about your diagnosis", tip: "4.5", documents: 1 };
// Where it is not, nothing else is either, and the page is as rendered: read
// once more, and no more than that.
const RENDERED = { reply: "", tip: "", documents: 2 };
for (const [what, before, after, shown = RENDERED] of [
  ["is there where its row is, wherever that is now", row(ALICE, REPLY), row(BOB, "no field") + row(ALICE, REPLY), LEFT],
  ["is not another row's, whose field has its name", row(ALICE, REPLY), row(BOB, REPLY)],
  [
    "is not another row's, whose field has its id",
    row(ALICE, '<textarea id="reply-0" name="reply"></textarea>'),
    row(BOB, '<textarea id="reply-0" name="reply"></textarea>'),
  ],
  [
    "is not a field's with another id, whatever its name",
    '<textarea id="reply-1" name="reply"></textarea>',
    '<textarea id="reply-2" name="reply"></textarea>',
  ],
  ["is not one of two's that nothing tells apart", REPLY, REPLY + REPLY],
  ["is not a field's of another type", '<input name="reply">', '<input name="reply" type="search">'],
  ["is not a field's the page can change, where its own is not one", REPLY, '<textarea data-pw="4" name="reply"></textarea>'],
  ["is not over a newer value of the server's", REPLY, '<textarea name="reply">newer</textarea>', { ...RENDERED, reply: "newer" }],
]) {
  test(`what was typed for one ${what}`, async ({ page }) => {
    await endingWith(page, before, after);
    await type(page, '[name="reply"]', LEFT.reply);
    await type(page, "#tip-amount", LEFT.tip);
    let read = 0;
    page.on("load", () => read++);
    await refusedPatch(page);
    await expect.poll(() => read).toBe(shown.documents);
    await ready(page);
    await expect(page.locator('[name="reply"]').first()).toHaveValue(shown.reply);
    await expect(page.locator("#tip-amount")).toHaveValue(shown.tip);
    await expect.poll(() => signal(page, "tip_typed")).toBe(shown.tip);
    await page.waitForTimeout(300);
    expect(read).toBe(shown.documents);
  });
}

test("two fields that nothing tells apart are not written down", async ({ page }) => {
  await endingWith(page, REPLY + REPLY, REPLY);
  await page.locator('[name="reply"]').first().fill("about your diagnosis");
  await recover(page);
  expect(await written(page)).not.toContain("diagnosis");
});

for (const focused of ["promo-code", "tip-amount"]) {
  test(`a page's own autofocus (#${focused}) is not the reader's`, async ({ page }) => {
    await page.route("**/cart", async (route) => {
      const response = await route.fetch();
      const body = await response.text();
      const id = `id="${focused}"`;
      expect(body).toContain(id);
      await route.fulfill({ response, body: body.replace(id, `${id} autofocus`) });
    });
    await cart(page);
    await type(page, "#promo-code", "HAF");
    await page.keyboard.press("ArrowLeft");
    await recover(page);
    await expect(page.locator("#promo-code")).toHaveValue("HAF");
    await expect(page.locator("#promo-code")).toBeFocused();
    await page.keyboard.type("L");
    await expect(page.locator("#promo-code")).toHaveValue("HALF");
  });
}

test("a field with autofocus in a block that is shown again does not take the reader's place", async ({ page }) => {
  await page.route("**/page/demo.bind.BindPage~ui", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    expect(body).toMatch(/id=\\?"note\\?"/);
    await route.fulfill({ response, body: body.replace(/id=(\\?)"note\\?"/g, '$& autofocus=$1"$1"') });
  });
  await demo(page);
  await page.locator("#edit").click();
  await expect(page.locator("#note")).toBeFocused();
  // WebKit focuses it once more as it next draws this page.
  await page.waitForTimeout(200);
  await page.locator("#name").fill("Grace");
  await recover(page);
  await expect(page.locator("#note")).toBeVisible();
  await expect(page.locator("#name")).toBeFocused();
  await page.waitForTimeout(100);
  await page.keyboard.type("!");
  await expect(page.locator("#name")).toHaveValue("Grace!");
});

test("the page is where it was, not where its address's fragment is", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 200 });
  await page.goto("/cart#tip-amount");
  await ready(page);
  const its = await page.evaluate(() => scrollY);
  expect(its, "the browser goes to it").toBeGreaterThan(40);
  // Firefox may go to it once more, a moment after the page has loaded.
  await expect(async () => {
    await page.evaluate(() => scrollTo(0, 30));
    await page.waitForTimeout(100);
    expect(await page.evaluate(() => scrollY)).toBe(30);
  }).toPass();
  await recover(page);
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(30);
});

/** What a recovery wrote of `HALF`, for an entry a test fills itself. */
async function anEntry(page) {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  return written(page);
}
const enter = (page, state) => page.evaluate((state) => history.replaceState(JSON.parse(state), ""), state);

test("text a browser put back itself is followed as well", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.addInitScript(() => {
    document.addEventListener("readystatechange", () => {
      if (document.readyState === "interactive") document.getElementById("promo-code").value = "HALF";
    });
  });
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
});

test("what a reload that was stopped left is not shown on coming back", async ({ page }) => {
  const state = await anEntry(page);
  // The control: read again, it is what is used.
  await enter(page, state);
  await readAgain(page);
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  // A browser may show again what the field held as the page was left.
  await page.locator("#promo-code").fill("");
  await enter(page, state);
  await page.goto("/StorePage.html");
  await page.goBack();
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("HALF");
});

test("what was written for one address is not shown at another's, nor on coming back in place", async ({ page }) => {
  const state = await anEntry(page);
  await enter(page, state.replace("/cart", "/stores/47"));
  await page.locator("#promo-code").fill("");
  await readAgain(page);
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  // In place, in a document that a reload loaded.
  const place = { ...JSON.parse(state), pw: true };
  await enter(page, JSON.stringify(place));
  await page.locator('a[href="/stores/47"], a[href="/"]').first().click();
  await expect.poll(() => new URL(page.url()).pathname).not.toBe("/cart");
  await ready(page);
  await page.goBack();
  await expect.poll(() => new URL(page.url()).pathname).toBe("/cart");
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("HALF");
});

test("a page that could not start leaves it for the next", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.route("**/pw-handlers*", (route) => route.abort());
  const failed = page.waitForEvent("pageerror");
  const loaded = page.waitForEvent("load");
  await refusedPatch(page);
  await loaded;
  await failed;
  await page.unroute("**/pw-handlers*");
  await readAgain(page);
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

/** Shut until a test opens it: what waits for it comes no sooner, however
 * slow the machine is. */
function gate() {
  let open;
  const opened = new Promise((resolve) => (open = resolve));
  return { open, until: () => opened };
}

/** The code of `selector`'s own handler of `event`, replaced. */
async function handledBy(page, selector, body, event = "press") {
  const handler = await page.evaluate(
    ([selector, event]) => {
      const owner = Number(document.querySelector(selector).dataset.pw);
      return window.__pw.parts.parts.find((p) => p.owner === owner && (p.event || "press") === event).value;
    },
    [selector, event],
  );
  await page.route(`**/handler/${handler}.mjs*`, (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: `export async function run(context) { ${body} }`,
    }),
  );
}

test("what was sent is not shown again as unsent", async ({ page }) => {
  await cart(page);
  await handledBy(page, "#apply-promo", 'await context.command("store.page.apply_promo", ["HALF"]); context.set("code", "");');
  await type(page, "#promo-code", "HALF");
  const { until, open } = gate();
  let sent = 0;
  await page.route("**/command/**", async (route) => {
    sent++;
    await until();
    await route.fulfill({ json: { committed: true, result: { $case: "ok", $value: null } } });
  });
  await page.locator("#apply-promo").click();
  await expect.poll(() => sent).toBe(1);
  await recover(page, refusedPatch, async () => open());
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await signal(page, "code")).toBe("");
});

/** The next document held until `during` ends, on a page that answers no test
 * while it is being read again. */
async function whileReadAgain(page, during) {
  const { until, open } = gate();
  const reading = page.waitForRequest("**/cart");
  await page.route("**/cart", async (route) => {
    await until();
    await route.fallback();
  });
  await recover(page, refusedPatch, async () => {
    await reading;
    await during();
    // Its handlers', and the entry written again.
    await page.waitForTimeout(500);
    open();
  });
}

for (const field of ["#promo-code", '[name="reply"]']) {
  test(`what is typed while the next document is on its way is kept too (${field})`, async ({ page, browserName }) => {
    await endingWith(page, REPLY, REPLY);
    await type(page, field, "HA");
    await whileReadAgain(page, () => page.keyboard.type("LF"));
    // Firefox gives the next document the entry as the reload began.
    await expect(page.locator(field)).toHaveValue(browserName === "firefox" ? "HA" : "HALF");
  });
}

test("what is sent while the next document is on its way is not shown again as unsent", async ({ page, browserName }) => {
  await cart(page);
  await handledBy(page, "#apply-promo", 'context.set("code", "");');
  // Its code is here: WebKit loads none for a page that is being read again.
  await type(page, "#promo-code", "x");
  await page.locator("#apply-promo").click();
  await expect(page.locator("#promo-code")).toHaveValue("");
  await type(page, "#tip-amount", "4.5");
  await type(page, "#promo-code", "HALF");
  await page.evaluate(() => {
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") document.getElementById("apply-promo").click();
    });
  });
  await whileReadAgain(page, () => page.keyboard.press("Escape"));
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await signal(page, "code")).toBe("");
  // The rest is as it was after the press, where the browser says so.
  await expect(page.locator("#tip-amount")).toHaveValue(browserName === "firefox" ? "" : "4.5");
});

test("a page that cannot be made the same takes no press until it is read once more", async ({ page }) => {
  await endingWith(page, REPLY, "");
  await type(page, "#promo-code", "HALF");
  await type(page, '[name="reply"]', "for one");
  const sent = [];
  page.on("request", (r) => r.url().includes("/command/") && sent.push(r.url()));
  // The page after it, which is as rendered, waits for the press.
  let read = 0;
  await page.route("**/cart", async (route) => {
    if (++read === 2) await new Promise((resolve) => setTimeout(resolve, 1000));
    await route.fallback();
  });
  await page.addInitScript(() => {
    const press = () => {
      const ready = document.documentElement?.dataset.pwReady === "1";
      if (!ready) return void setTimeout(press, 5);
      window.__pressed = document.getElementById("promo-code").value;
      if (window.__pressed) document.getElementById("apply-promo").click();
    };
    press();
  });
  await refusedPatch(page);
  await expect.poll(() => read).toBe(2);
  await expect.poll(() => page.evaluate(() => window.__pressed).catch(() => null), { timeout: 10_000 }).toBe("");
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(sent).toEqual([]);
});

test("a choice there is no more leaves the page as rendered", async ({ page }) => {
  const to = (who) => `<select name="to"><option>everyone</option>${who}</select>`;
  await endingWith(page, to("<option>alice</option>"), to("<option>bob</option>"));
  await page.locator('[name="to"]').selectOption("alice");
  await type(page, "#tip-amount", "4.5");
  let read = 0;
  page.on("load", () => read++);
  await refusedPatch(page);
  await expect.poll(() => read).toBe(2);
  await ready(page);
  await expect(page.locator('[name="to"]')).toHaveValue("everyone");
  await expect(page.locator("#tip-amount")).toHaveValue("");
});

/** Makes the promo code's handler of typing one of another event. */
const handledOn = (event) => (parts) => {
  const code = parts.live.find((l) => l.signal === "code" && l.attribute === "value");
  const field = parts.parts.find((p) => p.id === code.part).owner;
  parts.parts.find((p) => p.owner === field && p.event === "input").event = event;
};

test("a page with a field whose handler has yet to hear its text is as rendered", async ({ page }) => {
  await manifestChanged(page, "cart", handledOn("change"));
  await cart(page);
  await type(page, "#tip-amount", "4.5");
  await type(page, "#promo-code", "HALF");
  await recover(page);
  expect(await written(page)).not.toMatch(/HALF|4\.5/);
  await expect(page.locator("#promo-code")).toHaveValue("");
  await expect(page.locator("#tip-amount")).toHaveValue("");
  // The control: once it is left, its handler has heard it.
  await type(page, "#promo-code", "HALF");
  await page.locator("#tip-amount").focus();
  await expect.poll(() => signal(page, "code")).toBe("HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => signal(page, "code")).toBe("HALF");
});

test("a field being typed in runs what leaving it runs as it is left, not before", async ({ page }) => {
  await manifestChanged(page, "cart", handledOn("blur"));
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  expect(await signal(page, "code")).toBe("");
  await page.locator("#tip-amount").focus();
  await expect.poll(() => signal(page, "code")).toBe("HALF");
});

test("the reader's place put back runs nothing of the field it leaves", async ({ page }) => {
  await manifestChanged(page, "cart", handledOn("blur"));
  // The page's own `autofocus` has the focus as each document comes.
  await page.addInitScript(() => {
    document.addEventListener("readystatechange", () => {
      const el = document.readyState === "interactive" && document.querySelector("#promo-code");
      if (el) el.autofocus = true;
      if (el) el.focus();
    });
  });
  await cart(page);
  await handledBy(page, "#promo-code", 'context.set("notice", `${context.get("notice")}left `);', "blur");
  await expect(page.locator("#promo-code")).toBeFocused();
  await type(page, "#tip-amount", "4.5");
  await expect.poll(() => signal(page, "notice")).toBe("left ");
  await recover(page);
  await expect(page.locator("#tip-amount")).toBeFocused();
  await page.waitForTimeout(300);
  expect(await signal(page, "notice")).toBe("left ");
  // The control: the reader's own leaving it does.
  await page.locator("#promo-code").focus();
  await page.locator("#tip-amount").focus();
  await expect.poll(() => signal(page, "notice")).toBe("left left ");
});

/** `signal` as one the device keeps. */
const onDevice = (signal) => (parts) => {
  parts.device = [{ signal, name: "draft", version: 1, schemas: [{ t: "string" }] }];
};
const draft = (page) => page.evaluate(() => localStorage.getItem("draft"));

test("a draft the device keeps is the device's, and stays there", async ({ page }) => {
  await manifestChanged(page, "cart", onDevice("code"));
  await cart(page);
  await type(page, "#tip-amount", "4.5");
  await type(page, "#promo-code", "HAL");
  await expect.poll(() => draft(page)).toBe('"HAL"');
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HAL");
  await expect(page.locator("#tip-amount")).toHaveValue("4.5");
  expect(await draft(page)).toBe('"HAL"');
  await page.keyboard.type("F");
  await expect.poll(() => draft(page)).toBe('"HALF"');
});

/** The cart, whose `notice` the device keeps as "older", and had no room for
 * as "newer". */
async function noRoom(page) {
  await manifestChanged(page, "cart", onDevice("notice"));
  await cart(page);
  await handledBy(page, "#tip-other", 'context.set("notice", context.get("notice") ? "newer" : "older");');
  await page.locator("#tip-other").click();
  await expect.poll(() => draft(page)).toBe('"older"');
  // It keeps what it held, and the page alone has what came after.
  await page.evaluate(() => {
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (key === "draft") throw new DOMException("full", "QuotaExceededError");
      return set.call(this, key, value);
    };
  });
  await page.locator("#tip-other").click();
  await expect.poll(() => signal(page, "notice")).toBe("newer");
  expect(await draft(page)).toBe('"older"');
}

test("what the device had no room for goes with the page", async ({ page }) => {
  await noRoom(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => signal(page, "notice")).toBe("newer");
  // There is room again.
  await expect.poll(() => draft(page)).toBe('"newer"');
});

test("what another tab has kept since then is the device's again", async ({ page, context }) => {
  await noRoom(page);
  const other = await context.newPage();
  await other.goto("/cart");
  await other.evaluate(() => localStorage.setItem("draft", '"another tab\'s"'));
  await expect.poll(() => signal(page, "notice")).toBe("another tab's");
  await page.addInitScript(() => localStorage.setItem("draft", '"NEWER"'));
  await recover(page);
  await expect.poll(() => signal(page, "notice")).toBe("NEWER");
  expect(await draft(page)).toBe('"NEWER"');
});

// Where a field has the newer value, the rest is as rendered with it.
for (const [held, code, tip] of [["code", "NEWER", ""], ["notice", "HALF", "4.5"]]) {
  test(`what another tab has since kept on the device is shown (${held})`, async ({ page }) => {
    await manifestChanged(page, "cart", onDevice(held));
    await cart(page);
    await handledBy(page, "#tip-other", 'context.set("notice", "older");');
    await page.locator("#tip-other").click();
    await type(page, "#tip-amount", "4.5");
    await type(page, "#promo-code", "HALF");
    await expect.poll(() => draft(page)).toBe(held === "code" ? '"HALF"' : '"older"');
    await page.addInitScript(() => localStorage.setItem("draft", '"NEWER"'));
    await recover(page);
    await expect.poll(() => signal(page, held)).toBe("NEWER");
    // The field says what its signal does.
    await expect(page.locator("#promo-code")).toHaveValue(code);
    await expect(page.locator("#tip-amount")).toHaveValue(tip);
    expect(await signal(page, "code")).toBe(code);
    expect(await draft(page)).toBe('"NEWER"');
  });
}

for (const [what, bad] of [
  ["another build wrote", (page) => ({ reader: page.reader, schema: page.schema, signals: 7 })],
  ["says two things of one signal", (page) => ({ ...page, signals: [["code", "", "a"], ["code", "", "b"]] })],
  ["is no page", () => 7],
]) {
  test(`an entry that ${what} does not stop the page`, async ({ page }) => {
    const { kept, ...rest } = JSON.parse(await anEntry(page));
    await enter(page, JSON.stringify({ ...rest, kept: { ...kept, page: bad(kept.page) } }));
    await page.locator("#promo-code").fill("");
    await readAgain(page);
    await expect.poll(() => page.evaluate(() => JSON.stringify(history.state)).catch(() => "kept")).not.toContain("kept");
    await ready(page);
    await expect(async () => {
      await ready(page);
      await page.locator("#promo-code").fill("");
      await type(page, "#promo-code", "HALF");
      expect(await signal(page, "code")).toBe("HALF");
    }).toPass({ timeout: 10_000 });
  });
}
