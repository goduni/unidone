import { expect, test, spyOn } from "bun:test";
import { connections, issueToken } from "../src/features/connections";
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
