import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";

async function waitFor(condition: () => boolean) {
  for (let i = 0; i < 100; i++) {
    if (condition()) return;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  const el = document.querySelector<HTMLTextAreaElement>(
    ".mention-input textarea",
  );
  throw Error(
    "Unexpected mention state: " +
      JSON.stringify({
        value: el?.value,
        caret: el?.selectionStart,
        menu: document.querySelector(".mention-menu")?.textContent,
      }),
  );
}

async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  root.render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable
      removed={() => {}}
    />,
  );
  const select = 'textarea[aria-label="Текст комментария"]';
  await waitFor(() => Boolean(document.querySelector(select)));
  const field = document.querySelector<HTMLTextAreaElement>(select)!;
  field.focus();
  document.execCommand("insertText", false, "До  после");
  field.setSelectionRange(3, 3);
  document.execCommand("insertText", false, "@Але");
  await waitFor(() => Boolean(document.querySelector('[role="option"]')));
  field.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    }),
  );
  await waitFor(
    () =>
      field.value === "До @alex после" &&
      field.selectionStart === 9 &&
      !document.querySelector('[role="listbox"]'),
  );
  document.execCommand("insertText", false, "@никого");
  await waitFor(
    () =>
      document.querySelector(".mention-menu output")?.textContent ===
      "Участники не найдены",
  );
  field.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
  field.dispatchEvent(
    new KeyboardEvent("keyup", { key: "Escape", bubbles: true }),
  );
  await waitFor(() => !document.querySelector(".mention-menu"));
  if (document.activeElement !== field) throw Error("Lost the comment caret");
  return "ok";
}
void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (err: unknown) => fetch("/result", { method: "POST", body: String(err) }),
);
