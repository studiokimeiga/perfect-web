// ADR-0443 — a page read again to recover keeps what its reader typed.
//
// A page the runtime reads again by itself was emptied of half-typed text
// and put back at its top: the reader asked for neither. Typed text is
// `pw-resume`'s `UnsavedInput`, "preserved separately when its own schema
// still matches". Each control below is a way that could go wrong: text
// shown to another reader, over the server's newer value, kept where a page
// says not to, or a handler run again by it.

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

test("a value the server changed since is the server's", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    const field = '<input data-pw="4" id="promo-code" type="text" value="">';
    expect(body).toContain(field);
    await route.fulfill({
      response,
      body: body.replace(field, field.replace('value=""', 'value="NEWER"')),
    });
  });
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("NEWER");
});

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

/** The cart's document, its parts manifest as `change` leaves it. */
async function manifestChanged(page, change) {
  await page.route("**/cart", async (route) => {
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

test("it is kept where a press finds its handler refused, as after a deployment", async ({
  page,
}) => {
  // The first document names a handler this build does not have.
  let stale = true;
  let pressed;
  await manifestChanged(page, (parts, text) => {
    if (!stale) return;
    const press = parts.parts.find(
      (p) => p.kind === "event" && ["", "press"].includes(p.event ?? "") && text.includes(`data-pw="${p.owner}"`),
    );
    parts.resume.handlers[press.value].handler = "0000000000000000";
    pressed = `[data-pw="${press.owner}"]`;
  });
  await cart(page);
  stale = false;
  await type(page, "#promo-code", "HALF");
  await recover(page, (page) => page.evaluate((el) => document.querySelector(el).click(), pressed));
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

for (const event of ["change", "blur"]) {
  test(`a signal set as its field is left (${event}) follows the text too`, async ({ page }) => {
    await manifestChanged(page, (parts) => {
      const code = parts.live.find((l) => l.signal === "code" && l.attribute === "value");
      const { owner } = parts.parts.find((p) => p.id === code.part);
      parts.parts.find((p) => p.owner === owner && p.event === "input").event = event;
    });
    await cart(page);
    await type(page, "#promo-code", "HALF");
    await page.locator("#tip-amount").focus();
    await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
    await recover(page);
    await expect(page.locator("#promo-code")).toHaveValue("HALF");
    await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  });
}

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

/** Fields put in the page by the test, each typed in. */
async function fields(page, all) {
  await page.evaluate((all) => {
    const made = (tag, how) => {
      const el = document.createElement(tag);
      for (const [k, v] of Object.entries(how)) el.setAttribute(k, v);
      return el;
    };
    for (const [id, how, form] of all) {
      const el = made("input", { id, ...how });
      const around = made("form", form ?? {});
      document.body.append(around);
      around.append(el);
      el.value = `text of ${id}`;
      // As typing says so, of any control.
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
  }, all);
}

const textWritten = async (page) => (await written(page)).match(/text of [\w-]+/g) ?? [];

test("a field a page says not to keep is never written down", async ({ page }) => {
  await cart(page);
  await fields(page, [
    ["plain", {}],
    ["a-current-one", { autocomplete: "current-password" }],
    ["a-new-one", { autocomplete: "new-password" }],
    ["a-code", { autocomplete: "one-time-code" }],
    ["a-card", { autocomplete: "section-a billing cc-number" }],
    ["not-kept", { autocomplete: "OFF" }],
    ["in-an-off-form", {}, { autocomplete: "off" }],
    ["hidden-one", { type: "hidden" }],
    ["checked", { type: "checkbox" }],
  ]);
  // What a file field holds is a name on the reader's device.
  await page.evaluate(() => {
    const el = document.createElement("input");
    el.type = "file";
    el.id = "a-file";
    // Firefox calls any control in a block that is edited one to write in.
    const edited = document.createElement("div");
    edited.contentEditable = "true";
    edited.append(el);
    document.body.append(edited);
  });
  await page
    .locator("#a-file")
    .setInputFiles({ name: "a-private-name.txt", mimeType: "text/plain", buffer: Buffer.from("x") });
  await recover(page);
  expect(await written(page)).not.toContain("a-private-name");
  // The control is the first: an ordinary field beside them is.
  expect(await textWritten(page)).toEqual(["text of plain"]);
});

// Which pages can show one, the server says of the whole template
// (`tests/reader_mark.rs`). This is one that something else put in the page.
test("a page with a password field in it keeps nothing typed", async ({ page }) => {
  await cart(page);
  await fields(page, [["plain", {}], ["a-secret", { type: "password" }]]);
  await recover(page);
  // Its entry was written, with no text in it.
  expect(await written(page)).toContain("scroll");
  expect(await textWritten(page)).toEqual([]);
});

test("a document that names no reader keeps no text, and shows none", async ({ page }) => {
  let unnamed = true;
  await manifestChanged(page, (parts) => {
    if (unnamed) delete parts.reader;
  });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await recover(page);
  expect(await written(page)).toContain("scroll");
  expect(await written(page)).not.toContain("HALF");
  // Nor shows what another document of its address wrote for no one. (Emptied
  // first: Firefox puts back by itself what a test's own response held.)
  await page.locator("#promo-code").fill("");
  await page.evaluate(() => {
    const names = [{ css: 'input[id="promo-code"]' }];
    const field = { names, type: "text", from: "", text: "no one's", caret: null };
    history.replaceState({ typed: { scroll: 0, fields: [field] } }, "");
  });
  await readAgain(page);
  await ready(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
});

test("a field of another type is another field", async ({ page }) => {
  const field = '<input data-pw="4" id="promo-code" type="text" value="">';
  let next = field;
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    expect(body).toContain(field);
    await route.fulfill({ response, body: body.replace(field, next) });
  });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  next = field.replace('type="text"', 'type="search"');
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
});

test("a field is found by its name where another build's template has no such address", async ({
  page,
}) => {
  // The promo code's field with no `id`, and in the next document at another
  // place in another template.
  const field = '<input data-pw="4" id="promo-code" type="text" value="">';
  let next = '<input data-pw="4" name="promo" type="text" value="">';
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    expect(body).toContain(field);
    await route.fulfill({ response, body: body.replace(field, next) });
  });
  await cart(page);
  await type(page, '[name="promo"]', "HALF");
  next = '<input name="promo" type="text" value="">';
  await recover(page);
  await expect(page.locator('[name="promo"]')).toHaveValue("HALF");
});

/** The code of `selector`'s own handler of typing, replaced; what it asks the
 * server for, in the array this answers with. It comes after `until`. */
async function handledBy(page, selector, body, until = () => {}, event = "input") {
  const handler = await page.evaluate(
    ([selector, event]) => {
      const owner = Number(document.querySelector(selector).dataset.pw);
      return window.__pw.parts.parts.find((p) => p.owner === owner && (p.event || "press") === event).value;
    },
    [selector, event],
  );
  await page.route(`**/handler/${handler}.mjs*`, async (route) => {
    await until();
    if (body === null) return route.continue();
    return route.fulfill({
      contentType: "text/javascript",
      body: `export async function run(context) { ${body} }`,
    });
  });
  const sent = [];
  page.on("request", (r) => {
    if (r.url().includes("/command/")) sent.push(r.postData());
  });
  return sent;
}

for (const [does, more] of [
  ["sends a command", 'await context.command("store.page.apply_promo", [context.event.value]);'],
  ["goes to another page", 'await context.navigate("/", []);'],
]) {
  test(`a handler that ${does} is not run by it, and its field is left`, async ({ page }) => {
    await cart(page);
    await type(page, "#promo-code", "HALF");
    await type(page, "#tip-amount", "4.5");
    // One that catches what it is told, and then says it is done.
    const sent = await handledBy(
      page,
      "#promo-code",
      `try { ${more} } catch {} context.set("notice", "saved");`,
    );
    await recover(page);
    await expect(page.locator("#promo-code")).toHaveValue("");
    // The field beside it, whose handler only sets its signal, is the
    // control, and comes after it.
    await expect.poll(() => page.evaluate(() => window.__pw.signals.tip_typed)).toBe("4.5");
    await expect(page.locator("#tip-amount")).toHaveValue("4.5");
    expect(await page.evaluate(() => window.__pw.signals.notice)).toBe("");
    expect(page.url()).toContain("/cart");
    expect(sent).toEqual([]);
  });
}

const after = (ms) => () => new Promise((resolve) => setTimeout(resolve, ms));

/** Shut until a test opens it: what waits for it comes no sooner, however
 * slow the machine is. */
function gate() {
  let open;
  const opened = new Promise((resolve) => (open = resolve));
  return { open, until: () => opened };
}

/** Every value `selector`'s field has held in the documents after this one. */
async function heldBy(page, selector) {
  await page.addInitScript((selector) => {
    const held = (window.__held = new Set());
    const look = () => {
      const el = document.querySelector(selector);
      if (el) held.add(el.value);
      requestAnimationFrame(look);
    };
    look();
  }, selector);
  return () => page.evaluate(() => [...window.__held]);
}

test("a field and its signal are shown together, once its code is here", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HAL");
  const code = gate();
  await handledBy(page, "#promo-code", null, code.until);
  await page.addInitScript(() => {
    let apart = 0;
    window.__most = 0;
    const look = () => {
      const shown = document.getElementById("promo-code")?.value;
      const { code = shown } = window.__pw?.signals ?? {};
      // A signal is told a frame's work after it is set, and no later.
      apart = (apart + 1) * Number(shown !== code);
      window.__most = Math.max(window.__most, apart);
      requestAnimationFrame(look);
    };
    look();
  });
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  // Not in the empty field, where it would be taken for a new text.
  await page.keyboard.type("x");
  code.open();
  await expect(page.locator("#promo-code")).toHaveValue("HAL");
  await expect(page.locator("#promo-code")).toBeFocused();
  await page.keyboard.type("F");
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  expect(await page.evaluate(() => window.__most)).toBeLessThan(5);
});

test("what the reader types first in the new page is theirs", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  const code = gate();
  await handledBy(page, "#promo-code", null, code.until);
  await recover(page);
  await type(page, "#promo-code", "NEW");
  code.open();
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("NEW");
  await expect(page.locator("#promo-code")).toHaveValue("NEW");
});

test("a press sends what the page showed as it was made", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  const code = gate();
  const sent = await handledBy(page, "#promo-code", null, code.until);
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  await page.locator("#apply-promo").click();
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).not.toContain("HALF");
  code.open();
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await page.locator("#apply-promo").click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).toContain("HALF");
});

test("a press waits for no field's code", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await type(page, "#tip-amount", "4.5");
  const { until } = gate();
  const sent = await handledBy(page, "#promo-code", null, until);
  await handledBy(page, "#tip-amount", null, until);
  await recover(page);
  await page.locator("#apply-promo").click();
  await expect.poll(() => sent.length).toBe(1);
});

test("text its handler would send is never shown", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await type(page, "#tip-amount", "4.5");
  const held = await heldBy(page, "#promo-code");
  await handledBy(
    page,
    "#promo-code",
    'await context.command("store.page.apply_promo", [context.event.value]);',
    after(300),
  );
  await recover(page);
  // The control comes after it, so it has been seen to.
  await expect(page.locator("#tip-amount")).toHaveValue("4.5");
  expect(await held()).toEqual([""]);
});

test("a value a button put in a field was not typed", async ({ page }) => {
  await cart(page);
  await handledBy(page, "#tip-other", 'context.set("code", "FROM A BUTTON");', undefined, "press");
  await type(page, "#tip-amount", "4.5");
  await page.locator("#tip-other").click();
  await expect(page.locator("#promo-code")).toHaveValue("FROM A BUTTON");
  await recover(page);
  await expect(page.locator("#tip-amount")).toHaveValue("4.5");
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => window.__pw.signals.code)).toBe("");
  // Nor is what was typed there before it, which the reader last saw gone.
  await type(page, "#promo-code", "HALF");
  await page.locator("#tip-other").click();
  await expect(page.locator("#promo-code")).toHaveValue("FROM A BUTTON");
  await page.evaluate(() => sessionStorage.removeItem("pw-recovered:/cart"));
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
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
for (const [what, before, after, there] of [
  [
    "is there where its row is, wherever that is now",
    row(ALICE, '<textarea name="reply"></textarea>'),
    row(BOB, "no field") + row(ALICE, '<textarea name="reply"></textarea>'),
    "about your diagnosis",
  ],
  [
    "is not another row's, whose field has its name",
    row(ALICE, '<textarea name="reply"></textarea>'),
    row(BOB, '<textarea name="reply"></textarea>'),
    "",
  ],
  [
    "is not another row's, whose field has its id",
    row(ALICE, '<textarea id="reply-0" name="reply"></textarea>'),
    row(BOB, '<textarea id="reply-0" name="reply"></textarea>'),
    "",
  ],
  [
    "is not a field's with another id, whatever its name",
    '<textarea id="reply-1" name="reply"></textarea>',
    '<textarea id="reply-2" name="reply"></textarea>',
    "",
  ],
  [
    "is not one of two's that nothing tells apart",
    '<textarea name="reply"></textarea>',
    '<textarea name="reply"></textarea><textarea name="reply"></textarea>',
    "",
  ],
  ["is not one's that no longer takes any", '<textarea name="reply"></textarea>', '<textarea name="reply" readonly></textarea>', ""],
]) {
  test(`what was typed for one ${what}`, async ({ page }) => {
    await endingWith(page, before, after);
    await type(page, '[name="reply"]', "about your diagnosis");
    await type(page, "#tip-amount", "4.5");
    await recover(page);
    await expect(page.locator("#tip-amount")).toHaveValue("4.5");
    await expect(page.locator('[name="reply"]').first()).toHaveValue(there);
  });
}

test("a field gone before its turn sets nothing", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await type(page, "#tip-amount", "4.5");
  const code = gate();
  await handledBy(page, "#tip-amount", null, code.until);
  await recover(page);
  await page.evaluate(() => {
    const el = document.getElementById("tip-amount");
    el.replaceWith(el.cloneNode());
  });
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  code.open();
  await page.waitForTimeout(500);
  await expect(page.locator("#tip-amount")).toHaveValue("");
  expect(await page.evaluate(() => window.__pw.signals.tip_typed)).toBe("");
});

test("a field gone while its handler runs sets nothing", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  await handledBy(
    page,
    "#promo-code",
    `await new Promise((go) => (window.__go = go));
     context.set("code", context.event.value);
     window.__ran = true;`,
  );
  await recover(page);
  await page.waitForFunction(() => window.__go);
  await page.evaluate(() => {
    const el = document.getElementById("promo-code");
    el.replaceWith(el.cloneNode());
    window.__go();
  });
  await page.waitForFunction(() => window.__ran);
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("");
  await expect(page.locator("#promo-code")).toHaveValue("");
});

test("what a field's own handler made of the text is what was typed", async ({ page }) => {
  await manifestChanged(page, handledOn("change"));
  await cart(page);
  await handledBy(
    page,
    "#promo-code",
    'context.set("code", context.event.value.toUpperCase());',
    undefined,
    "change",
  );
  await type(page, "#promo-code", "half");
  await page.locator("#tip-amount").focus();
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
});

test("a field's handlers run in the order of its events", async ({ page }) => {
  // A second handler, for the field being left, before the one for its typing.
  await manifestChanged(page, (parts) => {
    const at = (signal) => {
      const live = parts.live.find((l) => l.signal === signal && l.attribute === "value");
      const { owner } = parts.parts.find((p) => p.id === live.part);
      return parts.parts.find((p) => p.owner === owner && p.event === "input");
    };
    parts.parts.unshift({ ...at("tip_typed"), id: 901, owner: at("code").owner, event: "blur" });
  });
  await cart(page);
  await handledBy(page, "#tip-amount", 'context.set("notice", "left with " + context.get("code"));');
  await type(page, "#promo-code", "HALF");
  await page.locator("#apply-promo").focus();
  await expect.poll(() => page.evaluate(() => window.__pw.signals.notice)).toBe("left with HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.notice)).toBe("left with HALF");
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

test("a handler whose code did not come is asked for again by the next key", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  let refused = 0;
  await page.route("**/handler/*.mjs*", (route) => (refused++ === 0 ? route.abort() : route.continue()));
  await recover(page);
  await expect.poll(() => refused).toBeGreaterThan(0);
  await expect(page.locator("#promo-code")).toHaveValue("");
  await type(page, "#promo-code", "Z");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("Z");
});

test("the page is where it was, not where its address's fragment is", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 200 });
  await page.goto("/cart#tip-amount");
  await ready(page);
  const its = await page.evaluate(() => scrollY);
  expect(its, "the browser goes to it").toBeGreaterThan(40);
  await page.evaluate(() => scrollTo(0, 30));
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

test("two fields that set one signal are both followed", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "one");
  await type(page, "#tip-amount", "2");
  const adds = 'context.set("notice", context.get("notice") + "[" + context.event.value + "]");';
  await handledBy(page, "#promo-code", adds, after(200));
  await handledBy(page, "#tip-amount", adds);
  await recover(page);
  await expect.poll(() => page.evaluate(() => window.__pw.signals.notice)).toBe("[one][2]");
});

test("what is typed while the next document is on its way is kept too", async ({
  page,
  browserName,
}) => {
  // Firefox gives the next document the entry as the reload began.
  test.skip(browserName === "firefox", "the entry's state is taken as a reload begins");
  await cart(page);
  await type(page, "#promo-code", "HA");
  await page.route("**/cart", async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 1200));
    await route.continue();
  });
  await recover(page, refusedPatch, () => page.keyboard.type("LF"));
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

/** Makes the promo code's handler of typing one of another event, and where
 * asked, one of an element around the field. */
const handledOn = (event, owner) => (parts) => {
  const code = parts.live.find((l) => l.signal === "code" && l.attribute === "value");
  const field = parts.parts.find((p) => p.id === code.part).owner;
  const part = parts.parts.find((p) => p.owner === field && p.event === "input");
  part.event = event;
  if (owner !== undefined) part.owner = owner;
};

test("a field being typed in whose handler runs as it is left is left as rendered", async ({
  page,
}) => {
  await manifestChanged(page, handledOn("change"));
  await cart(page);
  await type(page, "#tip-amount", "4.5");
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  await expect(page.locator("#tip-amount")).toHaveValue("4.5");
});

test("a field being typed in runs what leaving it runs as it is left, not before", async ({
  page,
}) => {
  await manifestChanged(page, handledOn("blur"));
  await cart(page);
  await type(page, "#tip-amount", "4.5");
  await type(page, "#promo-code", "HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.tip_typed)).toBe("4.5");
  expect(await page.evaluate(() => window.__pw.signals.code)).toBe("");
  await page.locator("#tip-amount").focus();
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
});

test("a field whose typing is handled around it is left as rendered", async ({ page }) => {
  const field = '<input data-pw="4" id="promo-code" type="text" value="">';
  const change = handledOn("input", 900);
  await page.route("**/cart", async (route) => {
    const response = await route.fetch();
    const body = (await response.text())
      .replace(field, `<span data-pw="900">${field}</span>`)
      .replace(/(id="pw-parts">)(.*?)(<\/script>)/s, (_, open, json, close) => {
        const parts = JSON.parse(json);
        change(parts);
        return open + JSON.stringify(parts).replaceAll("<", "\\u003c") + close;
      });
    await route.fulfill({ response, body });
  });
  await cart(page);
  await type(page, "#promo-code", "HALF");
  // The control: it is what sets the signal.
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => window.__pw.signals.code)).toBe("");
});

test("a value the device keeps is not written by it", async ({ page }) => {
  await manifestChanged(page, (parts) => {
    parts.device = [{ signal: "notice", name: "notice", version: 1, schemas: ["String"] }];
  });
  await cart(page);
  await type(page, "#promo-code", "one");
  await handledBy(page, "#promo-code", 'context.set("notice", context.event.value + "!");');
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("");
  expect(await page.evaluate(() => window.__pw.signals.notice)).toBe("");
  expect(await page.evaluate(() => localStorage.getItem("notice"))).toBeNull();
});

test("what a handler makes of the text is shown, as when it was typed", async ({ page }) => {
  await manifestChanged(page, handledOn("change"));
  await cart(page);
  await type(page, "#promo-code", " half ");
  await page.locator("#tip-amount").focus();
  const handler = await page.evaluate(() => {
    const field = Number(document.getElementById("promo-code").dataset.pw);
    return window.__pw.parts.parts.find((p) => p.owner === field && p.event === "change").value;
  });
  await page.route(`**/handler/${handler}.mjs*`, (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: 'export async function run(context) { context.set("code", context.event.value.trim()); }',
    }),
  );
  await recover(page);
  await expect(page.locator("#promo-code")).toHaveValue("half");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("half");
});

test("an entry this build cannot read does not stop the page", async ({ page }) => {
  await cart(page);
  await page.evaluate(() => {
    const { reader } = window.__pw.parts;
    history.replaceState({ typed: { reader, fields: 7, scroll: 0 } }, "");
  });
  await readAgain(page);
  await ready(page);
  await type(page, "#promo-code", "HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("typed");
});
