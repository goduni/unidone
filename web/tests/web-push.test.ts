import { expect, test } from "bun:test";
import { runInNewContext } from "node:vm";

type WorkerEvent = {
  waitUntil: (work: Promise<unknown>) => void;
  notification?: { close: () => void };
};
const script = await Bun.file(
  new URL("../public/sw.js", import.meta.url),
).text();

test("a background push displays a private notice and opens the inbox on click", async () => {
  const handlers = new Map<string, (event: WorkerEvent) => void>();
  const shown: {
    title: string;
    body: string;
    tag: string;
    renotify?: boolean;
  }[] = [];
  const opened: string[] = [];
  const navigated: string[] = [];
  let hasInbox = false;
  let focused = false;
  let closed = false;
  let skippedWaiting = false;
  let claimed = false;
  const origin = "https://tracker.example";
  const self = {
    location: { origin },
    skipWaiting: async () => {
      skippedWaiting = true;
    },
    registration: {
      showNotification: async (
        title: string,
        options: { body: string; tag: string; renotify?: boolean },
      ) => {
        shown.push({ title, ...options });
      },
    },
    clients: {
      claim: async () => {
        claimed = true;
      },
      matchAll: async () =>
        hasInbox
          ? [
              {
                url: origin + "/inbox",
                navigate: async (url: string) => {
                  navigated.push(url);
                  return {
                    focus: async () => {
                      focused = true;
                    },
                  };
                },
              },
            ]
          : [],
      openWindow: async (url: string) => {
        opened.push(url);
      },
    },
    addEventListener: (name: string, fn: (event: WorkerEvent) => void) =>
      handlers.set(name, fn),
  };
  runInNewContext(script, { self, URL });
  async function dispatch(name: string) {
    let work: Promise<unknown> | undefined;
    const listener = handlers.get(name);
    if (!listener) throw Error("Missing service worker event handler");
    listener({
      notification: {
        close: () => {
          closed = true;
        },
      },
      waitUntil: (pending) => {
        work = pending;
      },
    });
    expect(work).toBeDefined();
    await work;
  }
  await dispatch("install");
  expect(skippedWaiting).toBe(true);
  await dispatch("activate");
  expect(claimed).toBe(true);
  await dispatch("push");
  expect(shown).toHaveLength(1);
  expect(shown[0]?.body).toContain("входящих");
  expect(shown[0]?.renotify).toBe(true);
  await dispatch("notificationclick");
  expect(closed).toBe(true);
  expect(opened).toEqual([origin + "/inbox"]);
  hasInbox = true;
  await dispatch("notificationclick");
  expect(navigated).toEqual([origin + "/inbox"]);
  expect(focused).toBe(true);
  expect(opened).toHaveLength(1);
});
