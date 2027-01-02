import { useState } from "react";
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
const now = Date.now();
const currentId = crypto.randomUUID();
const firefoxId = crypto.randomUUID();
const mobileId = crypto.randomUUID();

let currentEmail: string | null = null;
let sessions = [
  {
    id: currentId,
    created_at: new Date(now - 3_600_000).toISOString(),
    last_seen_at: new Date(now - 60_000).toISOString(),
    expires_at: new Date(now + 29 * 86_400_000).toISOString(),
    user_agent:
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Chrome/130.0.0.0 Safari/537.36",
    is_current: true,
  },
  {
    id: firefoxId,
    created_at: new Date(now - 7_200_000).toISOString(),
    last_seen_at: new Date(now - 600_000).toISOString(),
    expires_at: new Date(now + 28 * 86_400_000).toISOString(),
    user_agent:
      "Mozilla/5.0 (X11; Linux x86_64; rv:131.0) Gecko/20100101 Firefox/131.0",
    is_current: false,
  },
  {
    id: mobileId,
    created_at: new Date(now - 10_800_000).toISOString(),
    last_seen_at: new Date(now - 1_200_000).toISOString(),
    expires_at: new Date(now + 27 * 86_400_000).toISOString(),
    user_agent:
      "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/604.1",
    is_current: false,
  },
];

const patchCalls: { email: string | null }[] = [];
const browser: Window = window;

browser.fetch = async (url, init) => {
  const path = String(url);
  const method = init?.method ?? "GET";
  if (
    path.endsWith("/connections") ||
    path.endsWith("/tokens") ||
    path.endsWith("/channels")
  )
    return Response.json([]);
  if (path.endsWith("/invites") || path.endsWith("/bots"))
    return new Response(null, { status: 403 });
  if (path.endsWith("/api/push/config"))
    return Response.json({ enabled: false, public_key: null });

  if (path === "/api/auth/profile" && method === "PATCH") {
    const body = JSON.parse(String(init?.body ?? "{}")) as {
      email?: string | null;
    };
    const nextEmail = body.email ?? null;
    patchCalls.push({ email: nextEmail });
    if (nextEmail === "taken@example.org") {
      return Response.json(
        {
          code: "email_taken",
          message: "This email address is already in use.",
          field: "email",
        },
        { status: 409 },
      );
    }
    if (nextEmail && !nextEmail.includes("@")) {
      return Response.json(
        {
          code: "invalid_email",
          message: "Enter a valid email address.",
          field: "email",
        },
        { status: 422 },
      );
    }
    currentEmail = nextEmail;
    return Response.json({
      id: "00000000-0000-4000-8000-000000000001",
      name: "Анна",
      login: "anna",
      avatar_url: null,
      email: currentEmail,
      locale: "ru",
      is_admin: false,
    });
  }

  if (path === "/api/auth/sessions" && method === "GET") {
    return Response.json(sessions);
  }
  if (path === "/api/auth/sessions" && method === "DELETE") {
    sessions = sessions.filter((s) => s.is_current);
    return new Response(null, { status: 204 });
  }
  if (path.startsWith("/api/auth/sessions/") && method === "DELETE") {
    const targetId = decodeURIComponent(
      path.slice("/api/auth/sessions/".length),
    );
    sessions = sessions.filter((s) => s.id !== targetId);
    return new Response(null, { status: 204 });
  }
  return original(url, init);
};

function Harness() {
  const [email, setEmail] = useState<string | null>(currentEmail);
  return (
    <Connections
      openAssistant={() => {}}
      account="00000000-0000-4000-8000-000000000001"
      name="Анна"
      login="anna"
      email={email}
      avatarUrl={null}
      changed={() => setEmail(currentEmail)}
    />
  );
}

function button(text: string) {
  return [...document.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === text,
  );
}

function setEmailInput(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;
  setter?.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function check() {
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <Harness />,
  );

  await until(
    () => Boolean(document.querySelector('input[name="email"]')),
    "Missing email input",
  );
  await until(
    () =>
      document.querySelectorAll(".profile-sessions .profile-entry").length ===
      3,
    "Missing 3 active sessions",
  );

  const emailInput = document.querySelector<HTMLInputElement>(
    'input[name="email"]',
  )!;
  const saveButton = () =>
    document.querySelector<HTMLButtonElement>(
      '.profile-email button[type="submit"]',
    )!;

  if (!saveButton().disabled) throw Error("Save should start disabled");

  // 1. Taken email shows localized conflict error
  setEmailInput(emailInput, "taken@example.org");
  await until(() => !saveButton().disabled, "Save should enable on edit");
  saveButton().click();
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-email .feedback-error")
          ?.textContent?.includes("уже используется"),
      ),
    "Missing email_taken error",
  );

  // 2. Invalid email shows localized validation error
  setEmailInput(emailInput, "not-an-email");
  saveButton().click();
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-email .feedback-error")
          ?.textContent?.includes("корректный адрес"),
      ),
    "Missing invalid_email error",
  );

  // 3. Valid email saves and exposes Clear button
  setEmailInput(emailInput, "anna@example.org");
  saveButton().click();
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-email output")
          ?.textContent?.includes("Email сохранён."),
      ),
    "Missing saved email confirmation",
  );
  await until(() => Boolean(button("Очистить")), "Missing Clear email button");

  // 4. Clearing email sends null and updates state
  button("Очистить")!.click();
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-email output")
          ?.textContent?.includes("Email удалён."),
      ),
    "Missing removed email confirmation",
  );
  if (emailInput.value !== "") throw Error("Email input did not clear");

  // 5. Verify parsed device labels and current badge
  const sessionText =
    document.querySelector(".profile-sessions")?.textContent ?? "";
  for (const expected of [
    "Chrome · macOS",
    "Текущая",
    "Firefox · Linux",
    "Safari · iOS",
  ]) {
    if (!sessionText.includes(expected))
      throw Error("Missing session label: " + expected);
  }

  // 6. Revoke a single other session
  const revokeButtons = [
    ...document.querySelectorAll<HTMLButtonElement>(
      ".profile-sessions .profile-entry button",
    ),
  ];
  if (revokeButtons.length !== 2)
    throw Error("Expected 2 individual revoke buttons");
  revokeButtons[0]!.click();
  await until(
    () =>
      document.querySelectorAll(".profile-sessions .profile-entry").length ===
      2,
    "Single session revocation did not refresh list",
  );

  // 7. Sign out on all other devices
  const signOutAll = button("Выйти на всех других устройствах");
  if (!signOutAll) throw Error("Missing sign out all other devices button");
  signOutAll.click();
  await until(
    () =>
      document.querySelectorAll(".profile-sessions .profile-entry").length ===
      1,
    "Bulk session revocation did not leave only current session",
  );
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-sessions-notice")
          ?.textContent?.includes("Все остальные сессии завершены."),
      ),
    "Missing bulk sign out notice",
  );
  if (button("Выйти на всех других устройствах"))
    throw Error("Bulk sign out button should hide when no other sessions");

  if (patchCalls.length !== 4 || patchCalls[3]?.email !== null)
    throw Error("Unexpected PATCH /api/auth/profile call sequence");

  return "ok";
}

void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
