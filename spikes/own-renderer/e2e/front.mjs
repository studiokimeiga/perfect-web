// A server of a test's own before the host it is run against: what the browser
// asks for, answered as the test says, and passed on where it says nothing. It
// listens at any free port, and is no host of the map's.

import http from "node:http";

/** The host at `baseURL` behind a server that answers what a test says.
 * Chromium and WebKit ask for a file to keep past `page.route`. */
export async function frontOf(baseURL) {
  const answers = new Map();
  const asked = [];
  const server = http.createServer(async (request, response) => {
    const { pathname } = new URL(request.url, baseURL);
    const isPage = request.headers["sec-fetch-mode"] === "navigate";
    const one = { pathname, isPage, isCut: false };
    asked.push(one);
    response.on("close", () => (one.isCut = !response.writableFinished));
    const answer = answers.get(pathname);
    if (answer && (await answer(request, response, isPage))) return;
    const { hostname, port } = new URL(baseURL);
    const { method, url, headers } = request;
    const passed = http.request({ hostname, port, method, path: url, headers }, (its) => {
      response.writeHead(its.statusCode, its.headers);
      its.pipe(response);
    });
    passed.on("error", () => response.destroy());
    response.on("close", () => passed.destroy());
    request.pipe(passed);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  return {
    at: `http://127.0.0.1:${server.address().port}`,
    /** `answer` is given as `route.fulfill` takes one, or a function of
     * whether the browser asks for a page, which may take its time, and
     * leaves the host to answer where it gives nothing. What it has a `rest`
     * of ends once that is done. */
    on(path, answer) {
      const of = typeof answer === "function" ? answer : () => answer;
      answers.set(path, async (request, response, isPage) => {
        const { status = 200, headers = {}, body = "", rest } = (await of(isPage)) ?? {};
        if (!headers["content-type"]) return false;
        response.writeHead(status, headers);
        response.write(body);
        await rest?.();
        response.end();
        return true;
      });
    },
    asked: (path) => asked.filter(({ pathname }) => pathname === path),
    close() {
      server.closeAllConnections();
      server.close();
    },
  };
}
