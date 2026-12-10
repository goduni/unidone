import { createRoot } from "react-dom/client";
import { CreateTask } from "../../src/features/tasks/create";

const originalFetch = window.fetch.bind(window);
let destination: { board_id: string; column_id: string } | undefined;
const browser: Window = window;
browser.fetch = async (url, init) => {
  if (url === "/api/spaces/s/projects/p/tasks" && init?.method === "POST") {
    destination = JSON.parse(String(init.body));
    return Response.json({ id: "new" }, { status: 201 });
  }
  const response = await originalFetch(url, init);
  if (url !== "/api/spaces/s/projects/p/boards") return response;
  return Response.json([
    {
      id: "same-name",
      name: "Проект",
      columns: [
        { id: "later", name: "Ожидание", is_complete: false, position: 0 },
      ],
    },
    {
      id: "other",
      name: "Архитектура",
      columns: [
        { id: "review", name: "Проверка", is_complete: false, position: 0 },
      ],
    },
    ...(await response.json()),
  ]);
};

async function wait<T>(read: () => T | undefined | null | false): Promise<T> {
  for (let i = 0; i < 100; i++) {
    const value = read();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw Error("Unexpected picker state: " + document.body.innerText);
}
async function check() {
  Object.defineProperty(HTMLElement.prototype, "showPopover", {
    value: undefined,
    configurable: true,
  });
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <CreateTask
      project="/spaces/s/projects/p"
      board="b"
      column="c"
      close={() => {}}
      reload={() => {}}
    />,
  );
  const field = await wait(() =>
    document.querySelector<HTMLInputElement>(
      'input[role="combobox"][aria-label="Исполнитель"]',
    ),
  );
  const form = field.form!;
  const key = (name: string) =>
    field.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: name,
        bubbles: true,
        cancelable: true,
      }),
    );
  field.focus();
  field.click();
  const picture = await wait(() =>
    document.querySelector<HTMLImageElement>('[role="option"] .avatar img'),
  );
  if (picture.getAttribute("src") !== "/test-avatar.gif")
    throw Error("Missing member picture");
  key("ArrowDown");
  key("Escape");
  await wait(() => field.getAttribute("aria-expanded") === "false");
  if (new FormData(form).get("assignee") !== "")
    throw Error("Escape committed a selection");
  field.click();
  await wait(() => field.getAttribute("aria-expanded") === "true");
  document.execCommand("insertText", false, "@alex");
  await wait(() => document.querySelectorAll('[role="option"]').length === 1);
  key("Enter");
  await wait(() => new FormData(form).get("assignee") === "u");
  if (field.value !== "Александра · @alex" || !form.closest("dialog")?.open)
    throw Error("Selection lost the form");
  field.setSelectionRange(field.value.length, field.value.length);
  document.execCommand("insertText", false, "Без");
  await wait(
    () =>
      document.querySelector('[role="option"]')?.textContent ===
      "Без исполнителя",
  );
  key("Escape");
  await wait(() => field.getAttribute("aria-expanded") === "false");
  form.reset();
  await wait(() => field.value === "Без исполнителя");
  if (
    new FormData(form).get("assignee") !== "" ||
    new FormData(form).get("column") !== "c"
  )
    throw Error("Incorrect reset");
  const column = form.querySelector<HTMLInputElement>(
    '[aria-label="Доска и колонка"]',
  )!;
  column.focus();
  column.click();
  await wait(() => document.querySelector(".picker-group"));
  const headings = [...document.querySelectorAll(".picker-group")].map(
    (heading) => heading.textContent,
  );
  if (headings.join("|") !== "Проект · текущая|Проект|Архитектура")
    throw Error("The open board and its namesake need separate groups");
  for (const query of ["архит", "провер"]) {
    column.select();
    document.execCommand("insertText", false, query);
    await wait(
      () =>
        document.querySelectorAll('[role="option"]').length === 1 &&
        document.querySelector('[role="option"]')?.textContent === "Проверка",
    );
  }
  column.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    }),
  );
  await wait(() => new FormData(form).get("column") === "review");
  form.querySelector<HTMLInputElement>('[name="title"]')!.value =
    "Проверить схему";
  form.requestSubmit();
  await wait(
    () =>
      destination?.board_id === "other" && destination.column_id === "review",
  );
  return "ok";
}
void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
