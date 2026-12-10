import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { TaskDetails } from "../../src/features/tasks";
import { TaskNotifications } from "../../src/features/inbox";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;
const categories = [
  "comments",
  "status",
  "moves",
  "content",
  "files",
  "subtasks",
  "deadlines",
];
let selected = ["comments"];
let warning: number | null = 45;
const originalNote =
  "Первая строка\n" + "Подробности ".repeat(80) + "\nПоследняя строка";
let note = originalNote;
let reminder = true;
let personalTime = "";
let creates = 0;
let cancels = 0;
const deletes: string[] = [];
browser.fetch = async (url, init) => {
  if (url === "/api/notification-subscriptions") {
    const input = JSON.parse(String(init?.body));
    if (input.space_id !== "s" || input.task_key !== "DS-1")
      throw Error("wrong subscription target");
    if (input.operation === "set_task") {
      selected = input.categories;
      warning = input.warning_minutes;
    }
    return Response.json({ categories: selected, warning_minutes: warning });
  }
  if (String(url).startsWith("/api/task-reminders")) {
    if (init?.method === "POST") {
      const input = JSON.parse(String(init.body));
      if (input.operation === "cancel" && input.reminder_id === "r") {
        cancels++;
        reminder = false;
      } else if (
        input.operation === "create" &&
        input.space_id === "s" &&
        input.task_key === "DS-1" &&
        input.note === "важно"
      ) {
        creates++;
        reminder = true;
        note = input.note;
      } else if (
        input.operation === "create" &&
        input.title === "Позвонить" &&
        !("space_id" in input) &&
        !("task_key" in input)
      ) {
        personalTime = input.remind_at;
        return Response.json({ reminder_id: "personal" });
      } else throw Error("unexpected reminder command");
      return Response.json({ reminder_id: "r" });
    }
    return Response.json({
      reminders: [
        ...(personalTime && !String(url).includes("?")
          ? [
              {
                id: "personal",
                title: "Позвонить",
                remind_at: personalTime,
                note: null,
                space_id: null,
                task_id: null,
                task_key: null,
              },
            ]
          : []),
        ...(reminder
          ? [
              {
                id: "r",
                space_id: "s",
                task_id: "1",
                task_key: "DS-1",
                title: "Черновик",
                remind_at: "2099-10-01T12:00:00Z",
                note,
              },
            ]
          : []),
      ],
    });
  }
  if (init?.method === "DELETE") {
    deletes.push(String(url));
    return String(url).endsWith("?delete_contents=true")
      ? new Response(null, { status: 204 })
      : Response.json({ code: "task_has_contents" }, { status: 409 });
  }
  return original(url, init);
};
const button = (name: string, root: ParentNode = document) =>
  [...root.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent.trim()) === name,
  );
const modal = () => document.querySelector<HTMLDialogElement>("dialog[open]");
async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  let destination = "";
  const render = (writable: boolean) =>
    root.render(
      <TaskDetails
        project="/spaces/s/projects/p"
        id="1"
        writable={writable}
        removed={(b) => {
          destination = b;
        }}
        extras={(item) => (
          <TaskNotifications spaceId="s" taskKey={item.reference} />
        )}
      />,
    );
  render(false);
  (
    await waitFor(
      () => button("Подписаться на все категории"),
      "partial subscription missing",
    )
  ).click();
  await waitFor(
    () => button("Отписаться от задачи"),
    "full subscription missing",
  );
  if (
    button("Удалить задачу") ||
    warning !== 45 ||
    categories.some((c) => !selected.includes(c))
  )
    throw Error("unsafe observer or lost preference");
  button("Отписаться от задачи")!.click();
  await waitFor(
    () => !selected.length && warning === null,
    "unsubscribe retained a custom subscription",
  );
  (
    await waitFor(
      () => button("Подписаться на задачу"),
      "cannot subscribe again",
    )
  ).click();
  await waitFor(
    () =>
      selected.length === 7 &&
      button("Отписаться от задачи") &&
      !button("Настройки подписки")?.disabled,
    "full selection not restored",
  );
  button("Настройки подписки")!.click();
  const settings = await waitFor(modal, "settings missing");
  if (settings.querySelector('[type="checkbox"]'))
    throw Error("categories visible before requesting them");
  settings.querySelector<HTMLInputElement>('[value="custom"]')!.click();
  (
    await waitFor(
      () => settings.querySelector<HTMLInputElement>('input[type="checkbox"]'),
      "custom list missing",
    )
  ).click();
  button("Сохранить", settings)!.click();
  await waitFor(
    () => !modal() && !selected.includes("comments") && selected.length === 6,
    "custom selection not saved",
  );
  const dots = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(".reminder-actions > button"),
    "actions missing",
  );
  dots.click();
  const popup = await waitFor(
    () => document.querySelector<HTMLElement>(":popover-open"),
    "popover missing",
  );
  if (cancels || modal())
    throw Error("overflow action cancelled or opened a modal");
  button("Отмена", popup)!.click();
  await waitFor(
    () => !popup.matches(":popover-open"),
    "cancel did not dismiss",
  );
  dots.click();
  await waitFor(() => popup.matches(":popover-open"), "cannot reopen");
  button("Удалить", popup)!.click();
  await waitFor(
    () =>
      cancels === 1 &&
      !document.querySelector<HTMLButtonElement>(".reminder-actions > button"),
    "reminder not removed",
  );
  button("Добавить напоминание")!.click();
  const create = await waitFor(modal, "create missing");
  create.querySelector<HTMLInputElement>('[name="when"]')!.value =
    "2099-10-01T12:00";
  create.querySelector<HTMLTextAreaElement>("textarea")!.value = "важно";
  button("Запланировать", create)!.click();
  await waitFor(
    () =>
      creates === 1 &&
      !modal() &&
      document.querySelector<HTMLButtonElement>(".reminder-actions > button"),
    "creation did not refresh task",
  );
  render(true);
  (await waitFor(() => button("Удалить задачу"), "trash missing")).click();
  const confirm = await waitFor(modal, "no confirmation");
  if (deletes.length) throw Error("deleted on first click");
  button("Удалить задачу", confirm)!.click();
  const consent = await waitFor(
    () => modal()?.querySelector<HTMLInputElement>('input[type="checkbox"]'),
    "cascade lacks consent",
  );
  if (!button("Удалить с содержимым", modal()!)?.disabled)
    throw Error("cascade preapproved");
  consent.click();
  button("Удалить с содержимым", modal()!)!.click();
  await waitFor(() => destination === "b", "wrong destination");
  if (
    deletes.join() !==
    "/api/spaces/s/projects/p/tasks/1,/api/spaces/s/projects/p/tasks/1?delete_contents=true"
  )
    throw Error("unexpected deletion");
  note = originalNote;
  history.replaceState(null, "", "/home?section=reminders");
  root.render(<App />);
  await waitFor(
    () =>
      document.querySelector<HTMLTextAreaElement>(
        ".reminder-note-field textarea",
      )?.value === originalNote,
    "full text missing on reminders route",
  );
  button("Добавить напоминание")!.click();
  const general = await waitFor(modal, "global creation did not open");
  if (!button("Запланировать", general)?.disabled)
    throw Error("empty personal reminder allowed");
  if (
    general.querySelector('[role="combobox"]') ||
    !general.querySelector('[name="title"]')
  )
    throw Error("task picker opened before linking or missing personal title");
  button("Привязать задачу", general)!.click();
  await waitFor(
    () => general.querySelector('[role="combobox"][aria-label="Задача"]'),
    "task selection unavailable",
  );
  button("Отменить привязку", general)!.click();
  await waitFor(
    () => !general.querySelector('[role="combobox"]'),
    "cannot return to personal reminder",
  );
  const title = general.querySelector<HTMLInputElement>('[name="title"]')!;
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set?.call(title, "Позвонить");
  title.dispatchEvent(new Event("input", { bubbles: true }));
  const today = new Date();
  const next = new Date(today.getFullYear(), today.getMonth() + 1, 12, 12);
  general.querySelector<HTMLInputElement>('[name="when"]')!.value = new Date(
    next.getTime() - next.getTimezoneOffset() * 60000,
  )
    .toISOString()
    .slice(0, 16);
  (
    await waitFor(
      () =>
        button("Запланировать", general)?.disabled
          ? undefined
          : button("Запланировать", general),
      "title rejected",
    )
  ).click();
  await waitFor(
    () =>
      !modal() &&
      document
        .querySelector(".reminder-list")
        ?.textContent.includes("Позвонить"),
    "personal reminder missing",
  );
  button("Следующий месяц")!.click();
  (
    await waitFor(
      () => button("Напоминания на " + next.toLocaleDateString("ru-RU")),
      "calendar day missing",
    )
  ).click();
  await waitFor(
    () =>
      document
        .querySelector(".day-reminders")
        ?.textContent.includes("Позвонить"),
    "agenda missing",
  );
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (e: unknown) => original("/result", { method: "POST", body: String(e) }),
);
