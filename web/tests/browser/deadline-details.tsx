import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;
const before = "2025-10-09T12:00:00Z";
const after = "2026-12-10T12:00:00Z";
const transitions = [
  [null, before],
  [before, after],
  [after, null],
] as const;
browser.fetch = (url, init) =>
  new URL(String(url), location.href).pathname === "/api/notifications"
    ? Promise.resolve(
        Response.json({
          notifications: transitions.map(([previous, next], i) => ({
            id: String(i),
            kind: "deadline_changed",
            created_at: before,
            read_at: null,
            summary: "Срок задачи",
            space_id: null,
            project_id: null,
            details: {
              title: "Материалы",
              previous_due_at: previous,
              due_at: next,
            },
          })),
          read_through: 3,
          unread_count: 3,
          next_before: null,
        }),
      )
    : original(url, init);

async function verify(selector: string) {
  await waitFor(
    () => document.querySelectorAll(selector).length === 3,
    "Missing deadline events",
  );
  const dates = new Intl.DateTimeFormat("ru-RU", {
    dateStyle: "medium",
    timeStyle: "short",
  });
  const rows = document.querySelectorAll(selector);
  for (const [index, pair] of transitions.entries()) {
    const text = rows[index]?.textContent ?? "";
    const change = pair
      .map((d) => (d ? dates.format(new Date(d)) : "Без срока"))
      .join(" → ");
    if (text.split(change).length !== 2)
      throw Error("Expected one date transition: " + text);
  }
}
async function check() {
  history.replaceState(null, "", "/home");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await verify(".home-feed li");
  document.querySelector<HTMLAnchorElement>('aside a[href="/inbox"]')!.click();
  await verify(".notice-summary");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
