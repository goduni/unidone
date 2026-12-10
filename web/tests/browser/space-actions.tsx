import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { navigate } from "../../src/app/navigation";
import { waitFor } from "./wait-for";

const owner = { id: "s", name: "Студия", avatar_url: null, role: "owner" };
const member = { id: "t", name: "Клиенты", avatar_url: null, role: "member" };
const project = {
  id: "q",
  name: "Каталог",
  key: "WEB",
  role: "administrator",
  description: null,
  archived_at: null,
  avatar_url: null,
};
const sent = Promise.withResolvers<void>();
const release = Promise.withResolvers<void>();
const original = window.fetch.bind(window);
const writes: string[] = [];
let created = false;
let deleted = false;
let promoted = false;
const browser: Window = window;
browser.fetch = async (url, init) => {
  if (url === "/api/spaces")
    return Response.json(deleted ? [member] : [member, owner]);
  if (url === "/api/spaces/s/projects" && init?.method === "POST") {
    writes.push("create");
    const form = JSON.parse(String(init.body));
    if (form.name !== project.name || form.key !== project.key)
      throw Error("incorrect project fields");
    created = true;
    sent.resolve();
    await release.promise;
    return Response.json(project, { status: 201 });
  }
  if (init?.method === "DELETE") {
    writes.push(String(url));
    if (url === "/api/spaces/s")
      return Response.json({ code: "space_has_projects" }, { status: 409 });
    if (url === "/api/spaces/s?delete_contents=true") {
      deleted = true;
      return new Response(null, { status: 204 });
    }
    throw Error("deleted a different resource");
  }
  if (url === "/api/spaces/s") return Response.json(owner);
  if (url === "/api/spaces/t")
    return Response.json(
      promoted ? { ...member, role: "administrator", name: "Бюро" } : member,
    );
  if (url === "/api/spaces/s/projects")
    return Response.json(created ? [project] : []);
  if (url === "/api/spaces/t/projects") return Response.json([]);
  return original(url, init);
};

const button = (selector: string) =>
  document.querySelector<HTMLButtonElement>(selector);
const currentPath = () => location.pathname;
const dialog = () => document.querySelector<HTMLDialogElement>("dialog[open]");
async function check() {
  history.replaceState(null, "", "/spaces/t");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await waitFor(
    () => document.querySelector('.space-directory h1[aria-label="Клиенты"]'),
    "member space missing",
  );
  if (
    button('main button[aria-haspopup="dialog"]') ||
    button('aside button[aria-label*="проект в пространстве «Клиенты»"]')
  )
    throw Error("member has administrative actions");
  const plus = await waitFor(
    () =>
      button(
        'aside button[aria-label="Создать проект в пространстве «Студия»"]',
      ),
    "missing sidebar plus",
  );
  plus.focus();
  plus.click();
  const form = await waitFor(dialog, "missing project dialog");
  if (currentPath() !== "/spaces/t" || !form.textContent.includes(owner.name))
    throw Error("sidebar creation changed context");
  const nameField = form.querySelector<HTMLInputElement>('[name="name"]')!;
  const keyField = form.querySelector<HTMLInputElement>('[name="key"]')!;
  nameField.focus();
  document.execCommand("insertText", false, "Ката");
  await waitFor(() => keyField.value === "KAT", "missing suggested key");
  keyField.select();
  document.execCommand("insertText", false, " " + project.key + " ");
  nameField.focus();
  document.execCommand("insertText", false, "лог");
  if (!form.querySelector("form")!.checkValidity())
    throw Error("padded project key rejected");
  const submit = await waitFor(
    () => button('dialog button[type="submit"]:enabled'),
    "cannot create",
  );
  submit.click();
  await sent.promise;
  navigate("/inbox");
  await waitFor(() => !dialog(), "creation survived leaving its route");
  release.resolve();
  await waitFor(
    () =>
      document.querySelector('aside a[href="/spaces/s/projects/q?open=first"]'),
    "late commit did not update the target space",
  );
  if (currentPath() !== "/inbox") throw Error("late commit navigated away");

  navigate("/spaces/s");
  const trash = await waitFor(
    () => button('main header button[aria-label="Удалить пространство"]'),
    "missing trash",
  );
  trash.focus();
  trash.click();
  const first = await waitFor(dialog, "missing delete confirmation");
  if (!first.textContent.includes(owner.name) || writes.length !== 1)
    throw Error("unsafe first click");
  first.dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () => !dialog() && document.activeElement === trash,
    "cancel lost focus",
  );
  trash.click();
  (
    await waitFor(
      () => button('dialog button[type="submit"]'),
      "missing confirmation",
    )
  ).click();
  const consent = await waitFor(
    () => dialog()?.querySelector<HTMLInputElement>('input[type="checkbox"]'),
    "missing consent",
  );
  const remove = button('dialog button[type="submit"]')!;
  if (!remove.disabled || consent.checked)
    throw Error("cascade pre-authorised");
  consent.click();
  await waitFor(() => !remove.disabled, "consent ignored");
  remove.click();
  await waitFor(
    () =>
      location.pathname === "/home" &&
      !document.querySelector('aside a[href="/spaces/s"]'),
    "delete did not refresh navigation",
  );
  if (
    writes.join() !== "create,/api/spaces/s,/api/spaces/s?delete_contents=true"
  )
    throw Error("unexpected writes");
  promoted = true;
  navigate("/spaces/t");
  (
    await waitFor(
      () => button('main button[aria-label="Создать проект"]'),
      "missing administrator action",
    )
  ).click();
  const updated = await waitFor(
    dialog,
    "sidebar's older role blocked the administrator",
  );
  if (!updated.textContent.includes("Бюро"))
    throw Error("older space name replaced the current destination");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
