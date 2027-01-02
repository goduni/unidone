import { expect, test, spyOn } from "bun:test";
import {
  connections,
  issueToken,
  listSessions,
  revokeOtherSessions,
  revokeSession,
} from "../src/features/connections";
import { accountProfile } from "../src/shared/profile";
test("issue rejects an empty secret", async () => {
  const mock = spyOn(globalThis, "fetch").mockResolvedValueOnce(
    Response.json({ id: crypto.randomUUID(), name: "Сборка", token: "" }),
  );
  try {
    await expect(issueToken("account", "Сборка")).rejects.toThrow("секрет");
  } finally {
    mock.mockRestore();
  }
});
test("connection list validates the revocation ID and scope", async () => {
  const item = {
    id: crypto.randomUUID(),
    client_id: "a",
    client_name: "Agent",
    scope: "mcp",
    account_id: crypto.randomUUID(),
    account_name: "Анна",
    account_login: "anna",
    account_is_bot: false,
  };
  const mock = spyOn(globalThis, "fetch");
  try {
    mock.mockResolvedValueOnce(Response.json([item]));
    expect(await connections("account", new AbortController().signal)).toEqual([
      item,
    ]);
    for (const invalid of [
      { ...item, id: "a/b" },
      { ...item, account_id: "not-a-uuid" },
      { ...item, scope: null },
    ]) {
      mock.mockResolvedValueOnce(Response.json([invalid]));
      await expect(
        connections("account", new AbortController().signal),
      ).rejects.toThrow("прочитать");
    }
  } finally {
    mock.mockRestore();
  }
});

test("accountProfile decodes optional email and active sessions API validates payloads", async () => {
  const base = {
    id: crypto.randomUUID(),
    name: "Анна",
    login: "anna",
    avatar_url: null,
    locale: "ru",
    is_admin: false,
  };
  expect(accountProfile(base).email).toBeNull();
  expect(accountProfile({ ...base, email: "anna@example.org" }).email).toBe(
    "anna@example.org",
  );
  expect(accountProfile({ ...base, email: null }).email).toBeNull();

  const session = {
    id: crypto.randomUUID(),
    created_at: new Date().toISOString(),
    last_seen_at: new Date().toISOString(),
    expires_at: new Date(Date.now() + 86_400_000).toISOString(),
    user_agent: "Mozilla/5.0 Chrome/130",
    is_current: true,
  };
  const mock = spyOn(globalThis, "fetch");
  try {
    mock.mockResolvedValueOnce(Response.json([session]));
    expect(await listSessions("account", new AbortController().signal)).toEqual(
      [session],
    );
    mock.mockResolvedValueOnce(Response.json([{ ...session, id: "bad-id" }]));
    await expect(
      listSessions("account", new AbortController().signal),
    ).rejects.toThrow("прочитать");

    mock.mockResolvedValueOnce(new Response(null, { status: 204 }));
    await revokeOtherSessions("account");
    expect(mock).toHaveBeenLastCalledWith(
      "/api/auth/sessions",
      expect.objectContaining({ method: "DELETE" }),
    );

    mock.mockResolvedValueOnce(new Response(null, { status: 204 }));
    await revokeSession("account", session.id);
    expect(mock).toHaveBeenLastCalledWith(
      `/api/auth/sessions/${session.id}`,
      expect.objectContaining({ method: "DELETE" }),
    );
  } finally {
    mock.mockRestore();
  }
});
