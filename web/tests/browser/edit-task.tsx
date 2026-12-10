import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";
const project = "/spaces/s/projects/p";

async function until<T>(read: () => T | null | false): Promise<T> {
  for (let attempt = 0; attempt < 100; attempt++) {
    const value = read();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw Error(
    document.querySelector('[role="alert"]')?.textContent ??
      "Timed out waiting for the task editor",
  );
}
async function check() {
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  root.render(
    <TaskDetails project={project} id="1" writable removed={() => {}} />,
  );
  const title = await until(() =>
    document.querySelector<HTMLTextAreaElement>(
      'textarea[aria-label="Название задачи"]',
    ),
  );
  title.focus();
  title.value = "Новое название";
  title.blur();
  await until(
    () =>
      document.querySelector("h1")?.getAttribute("aria-label") ===
      "Новое название",
  );
  if (document.querySelector("dialog[open]"))
    throw Error("Unexpected modal editor");
  return title.value;
}
void check().then(
  (text) => fetch("/result", { method: "POST", body: text }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
