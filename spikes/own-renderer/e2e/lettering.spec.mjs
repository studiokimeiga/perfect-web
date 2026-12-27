// ADR-0466 — a page may load a font its own build ships.
//
// `examples/lettering` ships `blocks.woff`, whose every character is a block
// two ems wide, and names it in a stylesheet file and in a `<style>`. What
// tells whether it is used is the width of what is shown: four letters are 160
// pixels in it, and about 48 in what a browser falls back to.
// - Both are shown in it, under the policy the host sends, nothing refused.
// - The control: the same page under the policy a build with no font is sent
//   shows neither, so it is the policy that decides, and the width tells.
// - What the policy does not allow is still refused: a font of another
//   origin's, and one written out as `data:`.
import { expect, test } from "@playwright/test";
import { LETTERING_PORTS } from "../host-metadata.mjs";

test.use({
  baseURL: async ({}, use, testInfo) => {
    await use(`http://127.0.0.1:${LETTERING_PORTS[testInfo.project.name]}`);
  },
});

const POLICY = "content-security-policy";
const FONTS = "font-src 'self'; ";
/** Four letters of 20 pixels, each two ems wide. */
const IN_BLOCKS = 160;

/** The page, once each font it asks for is loaded or refused: the policy it
 * was sent with. */
async function open(page) {
  await page.addInitScript(() => {
    window.__refused = [];
    window.addEventListener(
      "securitypolicyviolation",
      (e) => window.__refused.push(`${e.effectiveDirective} ${e.blockedURI}`),
      true,
    );
  });
  const response = await page.goto("/");
  expect(response.status()).toBe(200);
  await page.evaluate(() => document.fonts.ready.then(() => null));
  return response.headers()[POLICY];
}

const refused = (page) => page.evaluate(() => window.__refused);
const width = (page, id) => page.locator(`#${id}`).evaluate((node) => node.getBoundingClientRect().width);

test("a page is shown in the font its build ships, named in a file or in a <style>", async ({ page }) => {
  const policy = await open(page);
  expect(policy).toContain(FONTS);
  for (const id of ["filed", "written"]) {
    await expect.poll(() => width(page, id), id).toBeCloseTo(IN_BLOCKS, 0);
  }
  expect(await width(page, "plain"), "and what names no font is not").toBeLessThan(IN_BLOCKS / 2);
  const faces = await page.evaluate(() => [...document.fonts].map((face) => `${face.family} ${face.status}`));
  expect(faces.map((face) => face.replaceAll('"', "")).sort()).toEqual(["Filed loaded", "Written loaded"]);
  expect(await refused(page)).toEqual([]);
});

test("the control: under a policy that names no font, the same page is shown in neither", async ({ page }) => {
  await page.route("/", async (route) => {
    const response = await route.fetch();
    const headers = { ...response.headers() };
    expect(headers[POLICY]).toContain(FONTS);
    headers[POLICY] = headers[POLICY].replace(FONTS, "");
    await route.fulfill({ response, headers });
  });
  expect(await open(page)).not.toContain("font-src");
  await expect.poll(async () => (await refused(page)).length).toBeGreaterThanOrEqual(2);
  for (const said of await refused(page)) expect(said).toMatch(/^font-src .*\/blocks\.woff$/);
  const plain = await width(page, "plain");
  for (const id of ["filed", "written"]) expect(await width(page, id), id).toBeCloseTo(plain, 0);
});

test("a font from another origin, or written out as data:, is refused still", async ({ page, baseURL }) => {
  await open(page);
  // The same host by its other name, which is another origin.
  const elsewhere = `${baseURL.replace("127.0.0.1", "localhost")}/blocks.woff`;
  const loaded = await page.evaluate(async (elsewhere) => {
    const bytes = new Uint8Array(await (await fetch("/blocks.woff")).arrayBuffer());
    const written = `data:font/woff;base64,${btoa(String.fromCharCode(...bytes))}`;
    const load = (from) =>
      new FontFace("Another", `url(${from})`).load().then(
        () => true,
        () => false,
      );
    return [await load("/blocks.woff"), await load(elsewhere), await load(written)];
  }, elsewhere);
  expect(loaded, "its own, another origin's, and one written out").toEqual([true, false, false]);
  await expect.poll(async () => (await refused(page)).length).toBe(2);
  for (const said of await refused(page)) expect(said).toMatch(/^font-src (http:\/\/localhost|data)/);
});
