import { createRoot } from "react-dom/client";
import { NotificationChannels } from "../../src/features/connections";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;

type StoredChannel = {
  id: string;
  kind: "webhook";
  space_id: string | null;
  project_id: string | null;
  label: string;
  enabled: boolean;
  events: string[];
  metadata: {
    provider: "webhook";
    url: string;
    secret_hint: string;
    timeout_secs: number;
  };
  last_error: string | null;
  last_delivered_at: string | null;
  created_at: string;
};

let channels: StoredChannel[] = [];
let listCalls = 0;
let rotatedCalls = 0;
let testedCalls = 0;

browser.fetch = async (input, init) => {
  const url = String(input);
  const method = init?.method ?? "GET";
  if (url === "/api/channels/providers") {
    return Response.json([
      {
        kind: "telegram",
        configured: false,
        setup_mode: "link",
        details: { provider: "telegram", bot_username: null, bot_name: null },
      },
      {
        kind: "webhook",
        configured: true,
        setup_mode: "direct",
        details: { provider: "webhook", allow_http: false },
      },
    ]);
  }
  if (url === "/api/channels" && method === "GET") {
    listCalls++;
    return Response.json(channels);
  }
  if (url === "/api/channels" && method === "POST") {
    const body = JSON.parse(String(init?.body)) as {
      kind: string;
      label: string;
      url: string;
      events: string[];
    };
    const created: StoredChannel = {
      id: "11111111-1111-4111-8111-111111111111",
      kind: "webhook",
      space_id: null,
      project_id: null,
      label: body.label,
      enabled: true,
      events: body.events,
      metadata: {
        provider: "webhook",
        url: body.url,
        secret_hint: "whsec_…1234",
        timeout_secs: 10,
      },
      last_error: null,
      last_delivered_at: null,
      created_at: "2027-01-02T00:00:00Z",
    };
    channels = [created];
    return Response.json(
      { ...created, signing_secret: "whsec_aaaa1234" },
      { status: 201 },
    );
  }
  if (
    url === "/api/channels/11111111-1111-4111-8111-111111111111/test" &&
    method === "POST"
  ) {
    testedCalls++;
    return Response.json({ ok: true, error: null });
  }
  if (
    url === "/api/channels/11111111-1111-4111-8111-111111111111" &&
    method === "PATCH"
  ) {
    const body = JSON.parse(String(init?.body)) as {
      label?: string;
      url?: string;
      rotate_secret?: boolean;
    };
    const existing = channels[0]!;
    const rotated = Boolean(body.rotate_secret);
    if (rotated) rotatedCalls++;
    const updated: StoredChannel = {
      ...existing,
      label: body.label ?? existing.label,
      metadata: {
        ...existing.metadata,
        url: body.url ?? existing.metadata.url,
        secret_hint: rotated ? "whsec_…9999" : existing.metadata.secret_hint,
      },
    };
    channels = [updated];
    return Response.json({
      ...updated,
      signing_secret: rotated ? "whsec_rotated_secret_9999" : null,
    });
  }
  if (
    url === "/api/channels/11111111-1111-4111-8111-111111111111" &&
    method === "DELETE"
  ) {
    channels = [];
    return new Response(null, { status: 204 });
  }
  return original(input, init);
};

function setInput(el: HTMLInputElement, value: string) {
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set?.call(el, value);
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

const button = (name: string, root: ParentNode = document) =>
  [...root.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent.trim()) === name,
  );
const modal = () => document.querySelector<HTMLDialogElement>("dialog[open]");

async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  root.render(<NotificationChannels account="owner" />);

  (await waitFor(() => button("Подключить"), "connect button missing")).click();
  const picker = await waitFor(modal, "provider dialog missing");
  const telegramBtn = [...picker.querySelectorAll("button")].find((b) =>
    b.textContent.includes("Telegram"),
  );
  if (!telegramBtn?.disabled)
    throw Error("unconfigured Telegram provider must be disabled");
  const webhookBtn = [...picker.querySelectorAll("button")].find((b) =>
    b.textContent.includes("Вебхук"),
  );
  if (!webhookBtn || webhookBtn.disabled)
    throw Error("configured Webhook provider must be selectable");
  webhookBtn.click();

  const urlInput = await waitFor(
    () => picker.querySelector<HTMLInputElement>('input[type="url"]'),
    "webhook URL input missing",
  );
  const nameInput =
    picker.querySelector<HTMLInputElement>('input[type="text"]')!;
  setInput(nameInput, "CI Deploy");
  setInput(urlInput, "https://hooks.example.com/unidone");
  button("Задачи", picker)!.click();
  const listsBeforeCreate = listCalls;
  button("Создать вебхук", picker)!.click();

  await waitFor(
    () => picker.textContent.includes("whsec_aaaa1234"),
    "initial one-time signing secret missing",
  );
  if (listCalls !== listsBeforeCreate) {
    throw Error(
      "must not reload channel list before user closes secret dialog",
    );
  }
  button("Готово", picker)!.click();
  await waitFor(() => !modal(), "create dialog did not close");

  await waitFor(
    () =>
      listCalls > listsBeforeCreate &&
      document.body.textContent.includes("CI Deploy") &&
      document.body.textContent.includes("whsec_…1234") &&
      !document.body.textContent.includes("whsec_aaaa1234"),
    "channel card missing masked secret or leaked raw secret",
  );

  button("Тест")!.click();
  await waitFor(
    () =>
      testedCalls === 1 &&
      document.body.textContent.includes("Тестовое сообщение отправлено"),
    "test delivery feedback missing",
  );

  button("Настройки канала CI Deploy")!.click();
  const settings = await waitFor(modal, "settings dialog missing");
  const listsBeforeRotate = listCalls;
  button("Обновить секрет", settings)!.click();
  (
    await waitFor(
      () => button("Ротировать", settings),
      "rotate confirm missing",
    )
  ).click();
  await waitFor(
    () =>
      rotatedCalls === 1 &&
      settings.textContent.includes("whsec_rotated_secret_9999"),
    "rotated secret missing",
  );
  if (listCalls !== listsBeforeRotate) {
    throw Error("must not reload channel list while rotated secret is open");
  }
  button("Готово", settings)!.click();
  await waitFor(
    () =>
      !modal() &&
      listCalls > listsBeforeRotate &&
      document.body.textContent.includes("whsec_…9999"),
    "card did not reload with rotated secret hint after closing settings",
  );

  button("Настройки канала CI Deploy")!.click();
  const editDialog = await waitFor(modal, "edit settings dialog missing");
  const editUrl =
    editDialog.querySelector<HTMLInputElement>('input[type="url"]')!;
  setInput(editUrl, "https://hooks.example.com/v2");
  button("Сохранить", editDialog)!.click();
  await waitFor(
    () =>
      !modal() && document.body.textContent.includes("hooks.example.com/v2"),
    "updated URL missing on card",
  );

  button("Настройки канала CI Deploy")!.click();
  const delDialog = await waitFor(modal, "delete settings dialog missing");
  button("Удалить", delDialog)!.click();
  (
    await waitFor(
      () => button("Точно удалить", delDialog),
      "delete confirm missing",
    )
  ).click();
  await waitFor(
    () => !modal() && !document.body.textContent.includes("CI Deploy"),
    "deleted webhook still visible",
  );

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
