import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";
export type Row = Record<string, unknown>;
export function row(v: unknown): Row {
  assert(v && typeof v === "object" && !Array.isArray(v), "expected an object");
  return v as Row;
}
export function rows(v: unknown): Row[] {
  assert(Array.isArray(v), "expected a list");
  return v.map(row);
}
export function string(v: unknown): string {
  assert(typeof v === "string" && v.length > 0, "missing text field");
  return v;
}
const loopback = ["localhost", "127.0.0.1", "[::1]"];
const backend = new URL(
  process.env.UNIDONE_TEST_URL ?? "http://127.0.0.1:3000",
);
assert(loopback.includes(backend.hostname), "use a disposable local API");
export const request = (path: string, init?: RequestInit) =>
  fetch(new URL(path, backend), { ...init, redirect: "manual" });
export const issuer = string(
  row(await (await request("/.well-known/oauth-authorization-server")).json())
    .issuer,
);
assert(
  loopback.includes(new URL(issuer).hostname),
  "expected a loopback issuer",
);
export const resource = issuer + "/mcp";
export async function checked(r: Response, status: number, label: string) {
  assert.equal(r.status, status, label);
  return row(await r.json());
}
export function jsonPost(body: object): RequestInit {
  return {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
}
export async function testAccount() {
  const login = "accept" + crypto.randomUUID().replaceAll("-", "").slice(0, 16),
    password = randomBytes(30).toString("hex");
  const account = await checked(
    await request(
      "/api/auth/register",
      jsonPost({ name: login, login, password }),
    ),
    201,
    "register test user",
  );
  const r = await request("/api/auth/login", jsonPost({ login, password }));
  assert.equal(r.status, 200);
  const cookie = string(r.headers.get("set-cookie")).split(";")[0]!;
  return { id: string(account.id), login, cookie };
}
type Method = "none" | "client_secret_post" | "client_secret_basic";
type Client = { method: Method; id: string; secret: string; callback: string };
export async function registered(method: Method): Promise<Client> {
  const callback = "http://127.0.0.1:33418/";
  const result = await checked(
    await request(
      "/oauth/register",
      jsonPost({
        client_name: "Unidone local acceptance",
        redirect_uris: [callback],
        token_endpoint_auth_method: method,
      }),
    ),
    201,
    "register " + method,
  );
  return {
    method,
    id: string(result.client_id),
    secret: method === "none" ? "" : string(result.client_secret),
    callback,
  };
}
export async function authorize(
  client: Client,
  user: Awaited<ReturnType<typeof testAccount>>,
  scope: string,
) {
  const verifier = randomBytes(48).toString("base64url"),
    state = crypto.randomUUID(),
    query = new URLSearchParams({
      client_id: client.id,
      redirect_uri: client.callback,
      response_type: "code",
      resource,
      code_challenge_method: "S256",
      code_challenge: createHash("sha256").update(verifier).digest("base64url"),
      scope,
      state,
    });
  const path = "/oauth/authorize?" + query;
  const opts = {
    method: "POST",
    headers: { origin: issuer, cookie: user.cookie },
  };
  const deny = await request(path, {
    ...opts,
    body: new URLSearchParams({ action: "deny" }),
  });
  assert.equal(deny.status, 303, "authorize denial");
  assert.equal(
    new URL(string(deny.headers.get("location"))).searchParams.get("error"),
    "access_denied",
  );
  const r = await request(path, {
    ...opts,
    body: new URLSearchParams({ action: "allow", account_id: user.id }),
  });
  assert.equal(r.status, 303, "authorize grant");
  const callback = new URL(string(r.headers.get("location")));
  assert.equal(callback.origin + callback.pathname, client.callback);
  assert.equal(callback.searchParams.get("state"), state);
  assert.equal(callback.searchParams.get("iss"), issuer);
  const response = await authenticated(client, "/oauth/token", {
    grant_type: "authorization_code",
    code: string(callback.searchParams.get("code")),
    code_verifier: verifier,
    redirect_uri: client.callback,
    resource,
  });
  return checked(response, 200, "exchange " + client.method);
}
export function authenticated(
  client: Client,
  path: string,
  fields: Record<string, string>,
) {
  const body = new URLSearchParams(fields),
    headers = new Headers();
  if (client.method === "client_secret_basic") {
    headers.set(
      "Authorization",
      "Basic " +
        Buffer.from(client.id + ":" + client.secret).toString("base64"),
    );
  } else {
    body.set("client_id", client.id);
    if (client.method === "client_secret_post")
      body.set("client_secret", client.secret);
  }
  return request(path, { method: "POST", headers, body });
}
export async function rpc(token: string, method: string, params: Row = {}) {
  return request("/mcp", {
    method: "POST",
    headers: {
      Host: new URL(issuer).host,
      Authorization: "Bearer " + token,
      Accept: "application/json, text/event-stream",
      "Content-Type": "application/json",
      "Mcp-Protocol-Version": "2025-11-25",
    },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  });
}
export async function result(token: string, method: string, params: Row = {}) {
  const body = await checked(await rpc(token, method, params), 200, method);
  assert(!body.error, method + " RPC failed");
  return row(body.result);
}
export async function tool(
  token: string,
  name: string,
  args: Row = {},
  expectedCode?: string,
) {
  const r = await result(token, "tools/call", { name, arguments: args });
  assert.equal(
    r.isError === true,
    expectedCode !== undefined,
    name + " " + String(args.operation ?? "") + " unexpected tool outcome",
  );
  if (
    !expectedCode &&
    ["manage_members", "delete_task", "delete_attachment"].includes(name)
  ) {
    assert.deepEqual(r.content, []);
    return row({});
  }
  assert(
    r.structuredContent,
    name +
      " " +
      String(args.operation ?? "") +
      " missing structured content (" +
      Object.keys(r).join(",") +
      ")",
  );
  const content = row(r.structuredContent);
  if (expectedCode) assert.equal(content.code, expectedCode, name);
  return content;
}
