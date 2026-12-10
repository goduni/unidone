import { afterEach, expect, test } from "bun:test";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { runInNewContext } from "node:vm";
import { fileSize } from "../src/shared/file-size";
import {
  getLocale,
  intlLocale,
  LOCALE_CACHE_KEY,
  LOCALE_CACHE_NAME,
  parseLocale,
  pick,
  plural,
  resetLocaleForTests,
  restoreLocaleState,
  setLocale,
  snapshotLocaleState,
  syncLocaleFromAccount,
  tr,
} from "../src/shared/i18n";
import { inviteRoleLabel } from "../src/shared/invites";
import { priorityLabel } from "../src/shared/labels";
import { shortDate } from "../src/shared/ui";

afterEach(() => {
  resetLocaleForTests("ru");
});

test("parseLocale normalizes supported Russian and English tags", () => {
  expect(parseLocale("ru")).toBe("ru");
  expect(parseLocale("ru-RU")).toBe("ru");
  expect(parseLocale("en")).toBe("en");
  expect(parseLocale("en_US")).toBe("en");
  expect(parseLocale("de-DE")).toBeNull();
  expect(parseLocale(null)).toBeNull();
});

test("setLocale and syncLocaleFromAccount respect manual override", () => {
  resetLocaleForTests("ru");
  syncLocaleFromAccount("en");
  expect(getLocale()).toBe("en");

  setLocale("ru");
  syncLocaleFromAccount("en");
  expect(getLocale()).toBe("ru");
});

test("tr, pick, plural, and formatters render both Russian and English", () => {
  expect(tr("Задач: {count}", "Tasks: {count}", { count: 4 }, "ru")).toBe(
    "Задач: 4",
  );
  expect(tr("Задач: {count}", "Tasks: {count}", { count: 4 }, "en")).toBe(
    "Tasks: 4",
  );
  expect(pick({ ru: "Обзор", en: "Overview" }, "en")).toBe("Overview");
  expect(intlLocale("ru")).toBe("ru-RU");
  expect(intlLocale("en")).toBe("en-US");

  expect(
    plural(1, ["задача", "задачи", "задач"], ["task", "tasks"], "ru"),
  ).toBe("задача");
  expect(
    plural(2, ["задача", "задачи", "задач"], ["task", "tasks"], "ru"),
  ).toBe("задачи");
  expect(
    plural(5, ["задача", "задачи", "задач"], ["task", "tasks"], "ru"),
  ).toBe("задач");
  expect(
    plural(1, ["задача", "задачи", "задач"], ["task", "tasks"], "en"),
  ).toBe("task");
  expect(
    plural(2, ["задача", "задачи", "задач"], ["task", "tasks"], "en"),
  ).toBe("tasks");

  setLocale("ru");
  expect(fileSize(2048)).toBe("2 КБ");
  setLocale("en");
  expect(fileSize(2048)).toBe("2 KB");
  expect(priorityLabel("high", "ru")).toBe("Высокий");
  expect(priorityLabel("high", "en")).toBe("High");
  expect(inviteRoleLabel("administrator", "ru")).toBe("Администратор");
  expect(inviteRoleLabel("administrator", "en")).toBe("Administrator");
  expect(shortDate("2026-12-07T12:00:00Z", "en")).toMatch(/Dec/u);
});

test("snapshotLocaleState and restoreLocaleState roll back failed switches", () => {
  resetLocaleForTests("ru");
  const snap = snapshotLocaleState();
  setLocale("en");
  expect(getLocale()).toBe("en");

  restoreLocaleState(snap);
  expect(getLocale()).toBe("ru");
  syncLocaleFromAccount("en");
  expect(getLocale()).toBe("en");
});

test("service worker prefers saved locale cache and falls back to browser languages", async () => {
  const script = await Bun.file(
    new URL("../public/sw.js", import.meta.url),
  ).text();
  async function runPush(opts: {
    language?: string;
    languages?: string[];
    cachedLocale?: string;
  }) {
    let body = "";
    const handlers = new Map<
      string,
      (e: { waitUntil: (p: Promise<unknown>) => void }) => void
    >();
    const self = {
      navigator: {
        language: opts.language,
        languages: opts.languages,
      },
      caches: opts.cachedLocale
        ? {
            open: async (name: string) => ({
              match: async (key: string) =>
                name === LOCALE_CACHE_NAME && key === LOCALE_CACHE_KEY
                  ? { text: async () => opts.cachedLocale ?? "" }
                  : undefined,
            }),
          }
        : undefined,
      location: { origin: "https://tracker.example" },
      registration: {
        showNotification: async (_title: string, note: { body: string }) => {
          body = note.body;
        },
      },
      addEventListener: (
        name: string,
        fn: (e: { waitUntil: (p: Promise<unknown>) => void }) => void,
      ) => handlers.set(name, fn),
    };
    runInNewContext(script, { self, URL });
    let pending: Promise<unknown> | undefined;
    handlers.get("push")?.({
      waitUntil: (work) => {
        pending = work;
      },
    });
    await pending;
    return body;
  }
  expect(await runPush({ language: "ru-RU" })).toContain("входящих");
  expect(await runPush({ language: "en-US" })).toContain("inbox");
  expect(await runPush({ languages: ["de-DE", "ru-RU"] })).toContain(
    "входящих",
  );
  expect(await runPush({ language: "ru-RU", cachedLocale: "en" })).toContain(
    "inbox",
  );
  expect(await runPush({ language: "en-US", cachedLocale: "ru" })).toContain(
    "входящих",
  );
});

test("no hardcoded ru-RU locale strings remain outside shared/i18n.tsx", () => {
  const srcRoot = join(import.meta.dir, "..", "src");
  const offenders: string[] = [];
  function walk(dir: string) {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry);
      if (statSync(full).isDirectory()) {
        walk(full);
      } else if (
        /\.(ts|tsx)$/u.test(entry) &&
        !full.endsWith("/shared/i18n.tsx")
      ) {
        const text = readFileSync(full, "utf8");
        if (/["']ru-RU["']/u.test(text)) offenders.push(full);
      }
    }
  }
  walk(srcRoot);
  expect(offenders).toEqual([]);
});
