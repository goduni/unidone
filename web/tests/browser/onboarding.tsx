import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;
let watch = false,
  requests = 0;
browser.fetch = (url, init) => {
  if (watch && new URL(String(url), location.href).pathname === "/api/spaces") {
    requests++;
    if (requests === 1)
      return Promise.resolve(
        Response.json({ message: "Повторите запрос." }, { status: 503 }),
      );
  }
  return original(url, init);
};

async function check() {
  history.replaceState(null, "", "/welcome?step=task&space=s&project=p");
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <App />,
  );
  await waitFor(
    () =>
      document
        .querySelector(".guide-choose")
        ?.textContent?.includes("Проект доступен для чтения."),
    "observer guidance missing",
  );
  if (
    document.querySelector(
      ".guide-choose button[aria-haspopup=dialog],.guide-choose form",
    )
  )
    throw Error("Observer offered a write");
  document
    .querySelector<HTMLAnchorElement>('.guide-bar a[href*="step=mcp"]')!
    .click();
  const modal = await waitFor(
    () =>
      document.querySelector<HTMLDialogElement>(
        'dialog[data-layout="mcp"][open]',
      ),
    "connection dialog missing",
  );
  const address = await waitFor(
    () => modal.querySelector<HTMLInputElement>(".mcp-field input"),
    "missing MCP address",
  );
  if (
    address.value !== location.origin + "/mcp" ||
    !modal.querySelector(".mcp-manual")
  )
    throw Error("Generic MCP setup missing or incorrect");
  const selectClient = (label: string) => {
    const choice = Array.from(
      modal.querySelectorAll<HTMLButtonElement>(".mcp-menu button"),
    ).find((item) => item.textContent === label);
    if (!choice) throw Error("Missing client " + label);
    choice.click();
  };
  selectClient("Codex CLI");
  await waitFor(
    () => modal.querySelector("pre")?.textContent?.includes(address.value),
    "CLI example did not use this installation",
  );
  selectClient("ChatGPT");
  await waitFor(
    () => modal.querySelector('a[href="https://chatgpt.com/plugins"]'),
    "missing ChatGPT setup",
  );
  if (new URLSearchParams(location.search).get("project") !== "p")
    throw Error("Changing client lost setup context");
  modal.querySelector<HTMLButtonElement>('[aria-label="Закрыть"]')!.click();
  watch = true;
  document
    .querySelector<HTMLAnchorElement>('a.guide-follow[href*="step=api"]')!
    .click();
  const run = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(".guide-console [type=submit]"),
    "missing API run control",
  );
  if (requests !== 0 || document.querySelector(".guide-console textarea"))
    throw Error("Opening the example ran a request");
  run.click();
  await waitFor(
    () => document.querySelector(".guide-console [role=alert]"),
    "failed request hidden",
  );
  run.click();
  const output = await waitFor(
    () =>
      document.querySelector<HTMLTextAreaElement>(".guide-console textarea")
        ?.value,
    "missing API response",
  );
  if (!output.includes("Студия") || Number(requests) !== 2)
    throw Error("retry did not show the session response");
  document
    .querySelector<HTMLAnchorElement>('a.guide-follow[href="/home"]')!
    .click();
  await waitFor(
    () => document.querySelector(".home-grid"),
    "guide did not exit",
  );
  const connect = document.querySelector<HTMLButtonElement>(
    ".overview-actions .connect-assistant",
  )!;
  connect.focus();
  connect.click();
  const localDialog = await waitFor(
    () =>
      document.querySelector<HTMLDialogElement>(
        'dialog[data-layout="mcp"][open]',
      ),
    "Home connection action missing",
  );
  if (location.pathname !== "/home")
    throw Error("Connection left the overview");
  localDialog
    .querySelector<HTMLButtonElement>('[aria-label="Закрыть"]')!
    .click();
  await waitFor(
    () => document.activeElement === connect,
    "Connection trigger did not regain focus",
  );
  const launchTour = (target = "/home?tour=1") => {
    history.pushState(null, "", target);
    window.dispatchEvent(new PopStateEvent("popstate"));
  };
  const guideAnchor = document.querySelector<HTMLElement>(
    '[data-tour-anchor="guide"]',
  )!;
  launchTour();
  const tour = await waitFor(
    () => document.querySelector<HTMLElement>("#workspace-tour"),
    "missing tour",
  );
  const next = () =>
    tour.querySelector<HTMLButtonElement>('[data-variant="primary"]')!.click();
  for (const anchor of ["spaces", "search", "inbox", "guide"]) {
    await waitFor(
      () =>
        document.querySelector(
          `[data-tour-anchor="${anchor}"][data-tour-current]`,
        ),
      "missing highlighted " + anchor,
    );
    if (location.pathname !== "/home" || !tour.contains(document.activeElement))
      throw Error("Tour left the current screen or lost focus");
    if (anchor !== "guide") next();
  }
  if (
    !tour.querySelector('button[aria-haspopup="dialog"]') ||
    !tour.querySelector('a[href="/welcome?step=api"]')
  )
    throw Error("Integration links missing");
  next();
  await waitFor(
    () =>
      !document.querySelector("#workspace-tour") &&
      document.activeElement === guideAnchor,
    "tour did not finish",
  );
  launchTour("/home?section=reminders&tour=1");
  await waitFor(
    () =>
      location.search === "?section=reminders" &&
      document.querySelector("#workspace-tour"),
    "one-time launch lost the current section",
  );
  document
    .querySelector<HTMLButtonElement>('[data-tour-anchor="search"]')!
    .click();
  await waitFor(
    () =>
      document.querySelector('dialog[open][data-layout="search"]') &&
      !document.querySelector("#workspace-tour"),
    "tour blocked the actual search control",
  );
  document
    .querySelector<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )!
    .click();
  launchTour();
  await waitFor(
    () =>
      document.querySelector<HTMLAnchorElement>(
        '#workspace-tour a[href="/welcome"]',
      ),
    "task setup link missing",
  ).then((link) => link.click());
  await waitFor(
    () =>
      document.querySelector(".welcome h1")?.textContent ===
      "Где вы будете работать?",
    "guided task setup did not open",
  );
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
