import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { navigate } from "../../src/app/navigation";
import { waitFor } from "./wait-for";

const currentPath = () => location.pathname;

async function check() {
  history.replaceState(null, "", "/spaces/");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  const firstSpace = await waitFor(() => {
    const button = document.querySelector<HTMLButtonElement>(
      ".home-side button[aria-haspopup=dialog]",
    );
    return button && getComputedStyle(button).visibility === "visible"
      ? button
      : undefined;
  }, "missing first-space action");
  if (
    currentPath() !== "/home" ||
    document.querySelector('aside a[href="/spaces"]')
  )
    throw Error("retired directory still in navigation");
  const modal = () => document.querySelector<HTMLDialogElement>("dialog[open]");
  firstSpace.focus();
  firstSpace.click();
  const empty = await waitFor(modal, "missing creation dialog");
  if (
    !empty.querySelector<HTMLButtonElement>("button[type=submit]")?.disabled ||
    document.activeElement?.getAttribute("name") !== "name"
  )
    throw Error("empty dialog should focus the name and disable submission");
  empty.dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () => !modal() && document.activeElement === firstSpace,
    "cancellation lost focus",
  );
  document.querySelector<HTMLAnchorElement>('aside a[href="/inbox"]')!.click();
  const plus = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        '.space-nav button[aria-label="Создать пространство"]',
      ),
    "missing sidebar action",
  );
  plus.click();
  const form = await waitFor(modal, "missing sidebar dialog");
  if (currentPath() !== "/inbox")
    throw Error("opening the dialog changed route");
  const name = form.querySelector<HTMLInputElement>('[name="name"]')!;
  name.focus();
  document.execCommand("insertText", false, "  Редакция  ");
  const submit = form.querySelector<HTMLButtonElement>('[type="submit"]')!;
  await waitFor(() => !submit.disabled, "valid name disabled");
  submit.click();
  await waitFor(
    () =>
      form
        .querySelector('[role="alert"]')
        ?.textContent?.includes("Попробуйте ещё раз"),
    "missing creation error",
  );
  if (name.value !== "  Редакция  " || currentPath() !== "/inbox")
    throw Error("failed request lost the draft or changed route");
  submit.click();
  submit.click();
  await waitFor(
    () => document.querySelector('.space-directory h1[aria-label="Редакция"]'),
    "created space was not opened",
  );
  await waitFor(
    () => document.querySelector('aside a[href="/spaces/s"]'),
    "created space missing in navigation",
  );
  if (
    currentPath() !== "/spaces/s" ||
    modal() ||
    (await (await fetch("/api/spaces")).json()).length !== 1
  )
    throw Error("creation did not update navigation");
  history.back();
  await waitFor(
    () => location.pathname === "/inbox" && !modal(),
    "back lost originating screen",
  );
  await checkLateCreation(plus, false);
  await checkLateCreation(plus, true);
  return "ok";
}

async function checkLateCreation(
  plus: HTMLButtonElement,
  accessRevoked: boolean,
) {
  const original = window.fetch.bind(window);
  const browser: Window = window;
  const received = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let failRefresh = true;
  browser.fetch = async (url, init) => {
    if (url === "/api/spaces" && !init?.method && failRefresh) {
      failRefresh = false;
      return Response.json({ message: "Обновите список" }, { status: 503 });
    }
    const response = await original(url, init);
    if (accessRevoked && url === "/api/spaces" && !init?.method)
      return Response.json([
        { id: "s2", name: "Редакция", avatar_url: null, role: "owner" },
      ]);
    if (url === "/api/spaces" && init?.method === "POST") {
      received.resolve();
      await release.promise;
    }
    return response;
  };
  try {
    plus.click();
    const name = await waitFor(
      () =>
        document.querySelector<HTMLInputElement>('dialog input[name="name"]'),
      "missing second dialog",
    );
    name.focus();
    document.execCommand("insertText", false, "Редакция");
    const submit = await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(
          'dialog button[type="submit"]:enabled',
        ),
      "cannot submit",
    );
    submit.click();
    await received.promise;
    if (
      !document.querySelector<HTMLButtonElement>(
        'dialog button[aria-label="Закрыть"]',
      )?.disabled
    )
      throw Error("dialog can be dismissed during submission");
    navigate("/spaces/s");
    const newProject = await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(
          'main button[aria-label="Создать проект"]',
        ),
      "missing project action",
    );
    newProject.click();
    const draft = await waitFor(
      () =>
        document.querySelector<HTMLInputElement>(
          'dialog[open] input[name="name"]',
        ),
      "missing project dialog",
    );
    draft.focus();
    document.execCommand("insertText", false, "Черновик");
    release.resolve();
    const retry = await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(
          '.space-nav > [role="alert"] button',
        ),
      "missing retry for the failed sidebar refresh",
    );
    if (!draft.isConnected || draft.value !== "Черновик")
      throw Error("failed sidebar refresh erased the open project draft");
    retry.click();
    await waitFor(
      () =>
        document.querySelector(
          accessRevoked
            ? 'aside a[href="/spaces/s2"]'
            : 'aside a[href="/spaces/s1"]',
        ),
      "late creation did not refresh the sidebar",
    );
    if (accessRevoked) {
      if (
        !document.querySelector('main [role="alert"]') ||
        draft.isConnected ||
        document.querySelector(".space-directory")
      )
        throw Error("workspace data stayed visible after access was revoked");
      return;
    }
    if (
      currentPath() !== "/spaces/s" ||
      !draft.isConnected ||
      draft.value !== "Черновик"
    )
      throw Error("late creation disrupted the current page");
    draft
      .closest("dialog")!
      .dispatchEvent(new Event("cancel", { cancelable: true }));
    await waitFor(
      () => !draft.isConnected,
      "cancel did not close project creation",
    );
  } finally {
    release.resolve();
    browser.fetch = original;
  }
}
void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error) => fetch("/result", { method: "POST", body: String(error) }),
);
