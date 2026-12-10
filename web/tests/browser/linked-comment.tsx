import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";
import { waitFor } from "./wait-for";

const original = window.fetch.bind(window);
const browser: Window = window;
const task = "/spaces/s/projects/p/tasks/1";
let body = "Первый текст",
  edited = false,
  loads = 0;
function item(id: string) {
  return {
    id,
    body: id === "old" ? body : "Начало",
    reply_to_id: id === "old" ? "ancestor" : null,
    created_at: "2023-01-01T00:00:00Z",
    edited_at: null,
    author: { user_id: "u", name: "Анна", login: "anna" },
    mention_ids: [],
    attachments: [],
    reactions: [],
    permissions: {
      update: { allowed: id === "old" },
      delete: { allowed: false },
    },
  };
}
browser.fetch = async (url, init) => {
  const path = new URL(String(url), location.href).pathname;
  if (path.endsWith("/comments/old")) {
    if (init?.method === "PATCH") {
      body = JSON.parse(String(init.body)).body;
      edited = true;
    }
    return Response.json(item("old"));
  }
  if (path.endsWith("/comments/ancestor"))
    return Response.json(item("ancestor"));
  if (path.endsWith("/comments")) {
    loads++;
    return Response.json({
      comments: [item("recent")],
      next_cursor: "older",
      permissions: { create: { allowed: true } },
    });
  }
  return original(url, init);
};
async function check() {
  history.replaceState(null, "", task + "?comment=old");
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable
      removed={() => {}}
    />,
  );
  await waitFor(
    () => document.activeElement?.id === "comment-old",
    "Missing keyboard focus on the linked comment",
  );
  const editor = await waitFor(
    () =>
      document.querySelector<HTMLTextAreaElement>(
        '#comment-old textarea[aria-label="Текст своего комментария"]',
      ),
    "Old comment is not editable",
  );
  editor.focus();
  editor.select();
  document.execCommand("insertText", false, "Сохранённый текст");
  const submit = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        "#comment-old form button[type=submit]:not(:disabled)",
      ),
    "Missing submit",
  );
  submit.click();
  await waitFor(
    () =>
      edited &&
      loads >= 2 &&
      !document.querySelector(".discussion [aria-busy=true]") &&
      document.querySelector<HTMLTextAreaElement>("#comment-old textarea")
        ?.value === body,
    "Refresh lost the edited comment",
  );
  const branch = document
    .querySelector("#comment-old")
    ?.closest("li")
    ?.parentElement?.closest("li");
  if (!branch?.querySelector("#comment-ancestor"))
    throw Error("Missing ancestor after save");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
