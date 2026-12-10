import { test, expect, spyOn } from "bun:test";
import { projects, setColumn } from "../src/features/spaces";
const valid = {
  id: "p",
  name: "Проект",
  key: "ATL",
  role: "member" as const,
  description: null,
  avatar_url: null,
  archived_at: null,
};
for (const [label, value, ok] of [
  ["nullable", valid, true],
  ["type", { ...valid, description: 2 }, false],
  ["missing", { ...valid, avatar_url: undefined }, false],
  ["archive timestamp", { ...valid, archived_at: "?" }, false],
] as const) {
  test("projects reader " + label, async () => {
    const fetcher = spyOn(globalThis, "fetch").mockResolvedValueOnce(
      Response.json([value]),
    );
    try {
      const response = projects("/spaces/s", new AbortController().signal);
      if (ok) expect(await response).toEqual([valid]);
      else await expect(response).rejects.toThrow("прочитать");
    } finally {
      fetcher.mockRestore();
    }
  });
}

test("board positions must be nonnegative integers", async () => {
  const { boards } = await import("../src/features/spaces");
  for (const position of [-1, 0.5]) {
    const fetcher = spyOn(globalThis, "fetch").mockResolvedValueOnce(
      Response.json([
        {
          id: "b",
          name: "B",
          columns: [{ id: "c", name: "C", position, is_complete: false }],
        },
      ]),
    );
    try {
      await expect(
        boards("/spaces/s/projects/p", new AbortController().signal),
      ).rejects.toThrow("прочитать");
    } finally {
      fetcher.mockRestore();
    }
  }
});
test("owner is a valid space role and an invalid project role", async () => {
  const { membersAt } = await import("../src/features/spaces");
  const profile = {
    user_id: "u",
    login: "u",
    name: "U",
    is_active: true,
    avatar_url: null,
    role: "owner",
  };
  const fetcher = spyOn(globalThis, "fetch");
  try {
    for (const level of ["space", "project"] as const) {
      fetcher.mockResolvedValueOnce(Response.json([profile]));
      const data = membersAt("/scope", level, new AbortController().signal);
      if (level === "space") expect((await data)[0]?.role).toBe("owner");
      else await expect(data).rejects.toThrow("прочитать");
    }
  } finally {
    fetcher.mockRestore();
  }
});

test("concurrent column settings preserve the previously saved name and completion", async () => {
  const state = { id: "c", name: "Draft", position: 0, is_complete: false };
  const entered = Promise.withResolvers<void>(),
    release = Promise.withResolvers<void>();
  const methods: string[] = [];
  const fetcher = spyOn(globalThis, "fetch").mockImplementation(
    Object.assign(
      async (_url: RequestInfo | URL, init?: RequestInit) => {
        const method = init?.method ?? "GET";
        methods.push(method);
        if (method === "GET")
          return Response.json({ id: "b", name: "Board", columns: [state] });
        if (methods.filter((m) => m === "PATCH").length === 1) {
          entered.resolve();
          await release.promise;
        }
        Object.assign(state, JSON.parse(String(init?.body)));
        return new Response(null, { status: 204 });
      },
      { preconnect: fetch.preconnect },
    ),
  );
  try {
    const name = setColumn("/boards/b", "c", { name: "Review" });
    await entered.promise;
    const status = setColumn("/boards/b", "c", { is_complete: true });
    release.resolve();
    await Promise.all([name, status]);
    expect(methods).toEqual(["PATCH", "PATCH"]);
    expect(state).toMatchObject({ name: "Review", is_complete: true });
  } finally {
    release.resolve();
    fetcher.mockRestore();
  }
});
