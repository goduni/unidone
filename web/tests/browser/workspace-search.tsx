import { waitFor } from "./wait-for";
import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { navigate } from "../../src/app/navigation";

function key(
  target: EventTarget,
  name: string,
  modifiers: KeyboardEventInit = {},
) {
  target.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: name,
      bubbles: true,
      cancelable: true,
      ...modifiers,
    }),
  );
}
function input(field: HTMLInputElement, text: string) {
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )!.set!.call(field, text);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}
const options = () => document.querySelectorAll('dialog [role="option"]');
const taskOptions = () =>
  document.querySelectorAll('dialog [role="option"][data-kind="task"]');
const commandOptions = () =>
  document.querySelectorAll('dialog [role="option"]:not([data-kind="task"])');
const more = () =>
  document.querySelector<HTMLAnchorElement>("dialog .all-search-results");
async function open() {
  key(window, "k", { metaKey: true });
  return waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'dialog[open] input[type="search"]',
      ),
    "Search shortcut failed",
  );
}

async function check() {
  const space = "/spaces/s",
    project = space + "/projects/p";
  history.replaceState(null, "", project + "/boards/first?view=list");
  createRoot(document.body.appendChild(document.createElement("div"))).render(
    <App />,
  );
  await waitFor(
    () => document.querySelector(".task-list, .board-empty"),
    "Missing board",
  );
  let field = await open();
  await waitFor(
    () => taskOptions().length === 50 && commandOptions().length > 0 && more(),
    "Expected first fifty tasks, quick commands, and overflow link",
  );
  if (
    [...commandOptions()].some((el) =>
      el.textContent?.includes("Администрирование"),
    )
  )
    throw Error("Admin link shown to non-admin user");
  input(field, "верстка");
  await waitFor(
    () => options().length === 50 && !more(),
    "Exactly fifty matches should fit",
  );
  input(field, "нет совпадений");
  await waitFor(
    () => !options().length && !more(),
    "Stale results for empty query",
  );
  key(field, "Enter");
  if (
    !document.querySelector("dialog[open]") ||
    !location.pathname.includes("/boards/")
  )
    throw Error("Enter left search with no match");
  input(field, "DS-1");
  await waitFor(() => options().length === 11, "Expected reference matches");
  key(field, "ArrowDown");
  await waitFor(
    () => options()[1]?.getAttribute("aria-selected") === "true",
    "Second match was not highlighted",
  );
  key(field, "Enter");
  await waitFor(
    () =>
      location.pathname === project + "/tasks/10" &&
      !document.querySelector("dialog[open]"),
    "Arrow selection opened wrong task",
  );
  navigate(space);
  await waitFor(
    () => document.querySelector(".space-directory"),
    "Missing space directory",
  );
  field = await open();
  await waitFor(
    () => taskOptions().length === 50 && commandOptions().length > 0 && more(),
    "Missing space results",
  );
  input(field, "книга");
  await waitFor(
    () => options().length === 1 && !more(),
    "Did not search the other project",
  );
  key(field, "Enter");
  await waitFor(
    () => location.pathname === space + "/projects/q/tasks/1",
    "Enter did not open the default match",
  );
  navigate(space);
  await waitFor(
    () => document.querySelector(".space-directory"),
    "Missing space directory",
  );
  field = await open();
  input(field, "верстка");
  const overflow = await waitFor(more, "Missing explicit overflow link");
  overflow.click();
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") &&
      document.querySelectorAll("main .task-reference").length === 51,
    "Full search lost matches",
  );
  if (new URL(location.href).searchParams.get("q") !== "верстка")
    throw Error("Lost query");
  return "ok";
}
void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
