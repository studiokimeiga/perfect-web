// **An OpenID provider of a test's own** (ADR-0450), as a deployment's would
// be: at its own origin, publishing its description and its keys, showing a
// page of its own to sign in on, and exchanging a code once for a token it
// signs with RS256, the one algorithm Google signs with. Its key is made for
// the run, and named by it: a host keeps the keys it has read.
// Readers sign in at another origin than its issuer's, as Amazon Cognito's do:
// `localhost`, which no browser takes for the same site as the host's
// `127.0.0.1`.
import { createHash, generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { createServer } from "node:http";
import { OPENID_CLIENT } from "../host-metadata.mjs";

const HEAD = { alg: "RS256", typ: "JWT", kid: randomUUID() };
const { privateKey, publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
const KEY = { ...publicKey.export({ format: "jwk" }), use: "sig", alg: "RS256", kid: HEAD.kid };
const written = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");

/** Whom it knows: what its page's button says, and its subject for them. */
export const ADA = { sub: "ada-at-the-provider", name: "Ada Lovelace" };

/** What an answer says, and how. */
function answer(response, status, type, body, more = {}) {
  response.writeHead(status, { "content-type": type, ...more });
  response.end(body);
}

const json = (response, status, value) =>
  answer(response, status, "application/json", JSON.stringify(value), { "cache-control": "max-age=3600" });

/** Its page: who signs in, or no one. */
function page(asked) {
  const back = (more) => {
    const to = new URL(asked.get("redirect_uri"));
    to.search = new URLSearchParams({ state: asked.get("state"), ...more });
    return to.href.replaceAll("&", "&amp;");
  };
  const code = `${randomUUID()}/+`;
  const html = `<!doctype html><html lang="en"><title>The provider</title><h1>The provider</h1>
    <a href="${back({ code, scope: "openid profile" })}">Continue as ${ADA.name}</a>
    <a href="${back({ error: "access_denied" })}">Cancel</a>`;
  return { code, html };
}

/** The provider at `issuer`: where readers sign in, what it was asked, and its
 * end. */
export async function openIdProvider(issuer) {
  const readersAt = `http://localhost:${new URL(issuer).port}`;
  const issued = new Map();
  const asked = [];
  const token = (nonce) => {
    const now = Math.floor(Date.now() / 1000);
    const claims = { iss: issuer, aud: OPENID_CLIENT.id, azp: OPENID_CLIENT.id, iat: now, exp: now + 3600, nonce, ...ADA };
    const signed = `${written(HEAD)}.${written(claims)}`;
    return `${signed}.${sign("RSA-SHA256", Buffer.from(signed), privateKey).toString("base64url")}`;
  };
  const isClient = (form) =>
    form.get("client_id") === OPENID_CLIENT.id && form.get("client_secret") === OPENID_CLIENT.secret;
  const exchange = (form) => {
    const request = issued.get(form.get("code"));
    issued.delete(form.get("code"));
    const proof = createHash("sha256").update(form.get("code_verifier") ?? "").digest("base64url");
    if (!isClient(form)) return [401, { error: "invalid_client" }];
    if (proof !== request?.get("code_challenge")) return [400, { error: "invalid_grant" }];
    return [200, { token_type: "Bearer", access_token: "unused", id_token: token(request.get("nonce")) }];
  };
  const routes = {
    "/.well-known/openid-configuration": (response) =>
      json(response, 200, {
        issuer,
        authorization_endpoint: `${readersAt}/authorize`,
        token_endpoint: `${issuer}/token`,
        jwks_uri: `${issuer}/keys`,
        token_endpoint_auth_methods_supported: ["client_secret_post"],
      }),
    "/keys": (response) => json(response, 200, { keys: [KEY] }),
    "/authorize": (response, query) => {
      asked.push(query);
      const { code, html } = page(query);
      issued.set(code, query);
      answer(response, 200, "text/html", html);
    },
    "/token": (response, _, body) => json(response, ...exchange(new URLSearchParams(body))),
  };
  const server = createServer(async (request, response) => {
    const { pathname, searchParams } = new URL(request.url, issuer);
    const body = (await request.toArray()).join("");
    const route = routes[pathname];
    if (route) route(response, searchParams, body);
    else answer(response, 404, "text/plain", "");
  });
  await new Promise((listening, failed) => {
    server.once("error", failed).listen(Number(new URL(issuer).port), "127.0.0.1", listening);
  });
  const end = () => {
    server.closeAllConnections();
    return new Promise((ended) => server.close(ended));
  };
  return { readersAt, asked, end };
}
