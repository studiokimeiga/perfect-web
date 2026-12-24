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
  await page.reload();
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
    for (const [id, how, form] of all) {
      const el = document.createElement("input");
      el.id = id;
      for (const [k, v] of Object.entries(how)) el.setAttribute(k, v);
      const into = form ? document.body.appendChild(document.createElement("form")) : document.body;
      for (const [k, v] of Object.entries(form ?? {})) into.setAttribute(k, v);
      into.append(el);
      el.value = `text of ${id}`;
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
    document.body.append(el);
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
  await page.reload();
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
 * server for, in the array this answers with. `slow`: how late it comes. */
async function handledBy(page, selector, body, slow = 0) {
  const handler = await page.evaluate((selector) => {
    const owner = Number(document.querySelector(selector).dataset.pw);
    return window.__pw.parts.parts.find((p) => p.owner === owner && p.event === "input").value;
  }, selector);
  await page.route(`**/handler/${handler}.mjs*`, async (route) => {
    await new Promise((resolve) => setTimeout(resolve, slow));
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

test("the reader types on before the page's code has come", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HAL");
  await handledBy(page, "#promo-code", null, 700);
  await recover(page);
  // There and in focus from the first, so the next key adds to it.
  await page.keyboard.type("F");
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

test("what the reader types on is theirs, whatever the field's handler does", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HAL");
  const sent = await handledBy(
    page,
    "#promo-code",
    'await context.command("store.page.apply_promo", [context.event.value]);',
    700,
  );
  await recover(page);
  await page.keyboard.type("F");
  // Their own key runs it, as any does, and nothing ran it before.
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toContain("HALF");
  await expect(page.locator("#promo-code")).toHaveValue("HALF");
});

test("a press made at once sends what the page shows", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "HALF");
  const sent = await handledBy(page, "#promo-code", null, 700);
  await recover(page);
  await page.locator("#apply-promo").click();
  await expect.poll(() => sent.length).toBe(1);
  expect(sent[0]).toContain("HALF");
});

test("two fields that set one signal are both followed", async ({ page }) => {
  await cart(page);
  await type(page, "#promo-code", "one");
  await type(page, "#tip-amount", "2");
  const adds = 'context.set("notice", context.get("notice") + "[" + context.event.value + "]");';
  await handledBy(page, "#promo-code", adds, 200);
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
    history.replaceState({ typed: { reader, fields: [{ names: 7 }], scroll: 0 } }, "");
  });
  await page.reload();
  await ready(page);
  await type(page, "#promo-code", "HALF");
  await expect.poll(() => page.evaluate(() => window.__pw.signals.code)).toBe("HALF");
  expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain("typed");
});
