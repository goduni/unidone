import { createRoot } from "react-dom/client";
import { Connections } from "../../src/features/connections";

async function until(test: () => boolean, label: string) {
  for (let i = 0; i < 80; i++) {
    if (test()) return;
    await new Promise((r) => setTimeout(r, 20));
  }
  throw Error(label);
}

const original = window.fetch.bind(window);
let activeFeed: {
  id: string;
  scope: "mine" | "all";
  include_reminders: boolean;
  created_at: string;
} | null = null;
let issueCount = 0;

const browser: Window = window;
browser.fetch = async (url, init) => {
  const path = new URL(String(url), location.origin).pathname;
  if (path === "/api/auth/connections" || path === "/api/auth/tokens")
    return Response.json([]);
  if (path === "/api/auth/invites" || path === "/api/auth/bots")
    return new Response(null, { status: 403 });
  if (path === "/api/channels/providers" || path === "/api/channels")
    return Response.json([]);
  if (path !== "/api/calendar/feed") return original(url, init);
  const method = init?.method ?? "GET";
  if (method === "GET") return Response.json({ feed: activeFeed });
  if (method === "POST") {
    const body = JSON.parse(String(init?.body ?? "{}"));
    issueCount += 1;
    activeFeed = {
      id: crypto.randomUUID(),
      scope: body.scope === "all" ? "all" : "mine",
      include_reminders: body.include_reminders !== false,
      created_at: new Date().toISOString(),
    };
    const token = `ics_token_${issueCount}`;
    return Response.json(
      {
        feed: activeFeed,
        token,
        path: `/api/calendar/${token}.ics`,
        url: `https://tasks.example.org/api/calendar/${token}.ics`,
      },
      { status: 201 },
    );
  }
  if (method === "PATCH") {
    if (!activeFeed) return new Response(null, { status: 404 });
    const body = JSON.parse(String(init?.body ?? "{}"));
    activeFeed = {
      ...activeFeed,
      ...(body.scope ? { scope: body.scope } : {}),
      ...(typeof body.include_reminders === "boolean"
        ? { include_reminders: body.include_reminders }
        : {}),
    };
    return Response.json({ feed: activeFeed });
  }
  if (method === "DELETE") {
    activeFeed = null;
    return new Response(null, { status: 204 });
  }
  return new Response(null, { status: 405 });
};

function buttonIn(root: ParentNode, text: string) {
  return [...root.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === text,
  );
}

async function check() {
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <Connections
      openAssistant={() => {}}
      account="u"
      name="Анна"
      login="anna"
      avatarUrl={null}
      changed={() => {}}
    />,
  );
  const section = () => document.querySelector<HTMLElement>("#calendar-feed");
  await until(
    () => Boolean(section() && buttonIn(section()!, "Создать ссылку (.ics)")),
    "Missing generate calendar feed button",
  );
  buttonIn(section()!, "Создать ссылку (.ics)")!.click();
  await until(
    () =>
      section()?.querySelector<HTMLInputElement>("input[readonly]")?.value ===
      "https://tasks.example.org/api/calendar/ics_token_1.ics",
    "Issued calendar URL not shown",
  );
  buttonIn(section()!, "Все проекты")!.click();
  await until(
    () =>
      activeFeed?.scope === "all" &&
      buttonIn(section()!, "Все проекты")?.getAttribute("aria-pressed") ===
        "true" &&
      !section()!.querySelector<HTMLInputElement>('input[type="checkbox"]')
        ?.disabled,
    "Scope PATCH did not update feed",
  );
  const checkbox = section()!.querySelector<HTMLInputElement>(
    'input[type="checkbox"]',
  )!;
  checkbox.click();
  await until(
    () =>
      activeFeed?.include_reminders === false &&
      !section()!.querySelector<HTMLInputElement>('input[type="checkbox"]')
        ?.checked &&
      !buttonIn(section()!, "Перевыпустить ссылку")?.disabled,
    "Reminder toggle PATCH did not update feed",
  );
  buttonIn(section()!, "Перевыпустить ссылку")!.click();
  await until(
    () => Boolean(document.querySelector("dialog[open]")),
    "Missing rotate confirmation dialog",
  );
  buttonIn(document.querySelector("dialog[open]")!, "Перевыпустить")!.click();
  await until(
    () =>
      section()?.querySelector<HTMLInputElement>("input[readonly]")?.value ===
      "https://tasks.example.org/api/calendar/ics_token_2.ics",
    "Rotated URL not displayed",
  );
  buttonIn(section()!, "Отключить")!.click();
  await until(
    () =>
      activeFeed === null &&
      Boolean(buttonIn(section()!, "Создать ссылку (.ics)")),
    "Disable did not revoke feed",
  );
  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
