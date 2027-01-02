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
const issued: { id: string; name: string; created_at: string }[] = [];
const browser: Window = window;
browser.fetch = async (url, init) => {
  if (String(url).endsWith("/connections")) return Response.json([]);
  if (String(url).endsWith("/sessions")) return Response.json([]);
  if (String(url).endsWith("/invites") || String(url).endsWith("/bots"))
    return new Response(null, { status: 403 });
  if (!String(url).endsWith("/tokens")) return original(url, init);
  if (init?.method !== "POST") return Response.json(issued);
  const { name } = JSON.parse(String(init.body));
  const key = {
    id: crypto.randomUUID(),
    name,
    created_at: new Date().toISOString(),
  };
  issued.push(key);
  return Response.json({ ...key, token: "one-time" });
};
function button(text: string) {
  return [...document.querySelectorAll("button")].find(
    (b) => b.textContent === text,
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
  await until(() => Boolean(button("Новый ключ")), "Missing new key action");
  if (
    !document
      .querySelector<HTMLInputElement>('[autocomplete="current-password"]')
      ?.checkVisibility()
  )
    throw Error("Hidden password form");
  button("Новый ключ")!.click();
  await until(
    () => Boolean(document.querySelector("dialog[open]")),
    "Missing confirmation",
  );
  if (issued.length || !button("Выпустить ключ")?.disabled)
    throw Error("Issued without a name");
  button("Отмена")!.click();
  await until(() => !document.querySelector("dialog[open]"), "Cannot cancel");
  if (issued.length) throw Error("Issued on cancellation");
  button("Новый ключ")!.click();
  await until(
    () => Boolean(document.querySelector("dialog input")),
    "Missing name input",
  );
  const input = document.querySelector<HTMLInputElement>("dialog input")!;
  input.focus();
  document.execCommand("insertText", false, "Сборка сайта");
  await until(
    () => button("Выпустить ключ")?.disabled === false,
    "Cannot confirm",
  );
  button("Выпустить ключ")!.click();
  await until(
    () =>
      document.querySelector<HTMLInputElement>("input[readonly]")?.value ===
      "one-time",
    "Missing secret",
  );
  await until(
    () =>
      Boolean(
        document
          .querySelector(".profile-entry")
          ?.textContent?.includes("Сборка сайта"),
      ),
    "Missing named key in the refreshed list",
  );
  if (issued.length !== 1 || issued[0]?.name !== "Сборка сайта")
    throw Error("Missing named issue");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
