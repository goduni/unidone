import { waitFor } from "./wait-for";
import { createRoot } from "react-dom/client";
import { BoardSettings, ProjectSettings } from "../../src/features/spaces";
import { Dialog } from "../../src/shared/ui";
const fetchResult = window.fetch.bind(window);
const requests: string[] = [];
let delayed: Promise<Response> | undefined;
const browser: Window = window;
browser.fetch = async (url, init) => {
  requests.push(init?.method + " " + String(url));
  if (delayed) return delayed;
  return String(url).includes("?delete_contents=true")
    ? new Response(null, { status: 204 })
    : Response.json({ code: "project_has_contents" }, { status: 409 });
};
const find = (root: ParentNode, name: string) =>
  [...root.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") || b.textContent.trim()) === name,
  );
async function check() {
  let deleted = 0;
  let refreshes = 0;
  const root = createRoot(
    document.body.appendChild(document.createElement("main")),
  );
  root.render(
    <ProjectSettings
      path="/spaces/s/projects/p"
      project={{
        id: "p",
        key: "BK",
        name: "Книги",
        role: "administrator",
        description: null,
        avatar_url: null,
        archived_at: null,
      }}
      reload={() => {
        refreshes++;
      }}
      deleted={() => {
        deleted++;
      }}
    />,
  );
  const trigger = await waitFor(
    () => find(document, "Удалить проект"),
    "missing project delete",
  );
  trigger.click();
  const dialog = () =>
    document.querySelector<HTMLDialogElement>("dialog[open]");
  const first = await waitFor(
    dialog,
    "first click did not open a confirmation",
  );
  if (requests.length || !first.textContent.includes("Книги"))
    throw Error("unsafe first click");
  find(first, "Отмена")!.click();
  await waitFor(() => !dialog(), "cancel");
  trigger.click();
  const again = await waitFor(dialog, "reopen");
  find(again, "Удалить проект")!.click();
  const choice = await waitFor(
    () => dialog()?.querySelector<HTMLInputElement>('input[type="checkbox"]'),
    "cascade requires explicit consent",
  );
  const confirm = find(dialog()!, "Удалить с содержимым")!;
  if (
    !confirm.disabled ||
    requests.join() !== "DELETE /api/spaces/s/projects/p"
  )
    throw Error("cascade armed too early");
  choice.click();
  confirm.click();
  confirm.click();
  await waitFor(() => deleted === 1 && !dialog(), "delete once");
  if (
    requests.join() !==
    "DELETE /api/spaces/s/projects/p,DELETE /api/spaces/s/projects/p?delete_contents=true"
  )
    throw Error("duplicate delete");
  const response = Promise.withResolvers<Response>();
  delayed = response.promise;
  trigger.click();
  const slow = await waitFor(
    dialog,
    "missing confirmation for the second project",
  );
  find(slow, "Удалить проект")!.click();
  await waitFor(() => requests.length === 3, "request still not started");
  let outerCancelled = false;
  root.render(
    <Dialog
      title="Отображение"
      close={() => {
        outerCancelled = true;
      }}
    >
      <BoardSettings
        board={{ id: "b", name: "Иллюстрации", columns: [] }}
        path="/spaces/s/projects/q/boards/b"
        reload={() => {}}
        deleted={() => {}}
      />
    </Dialog>,
  );
  const boardActions = await waitFor(
    () => find(document, "Действия с доской"),
    "did not leave the project",
  );
  response.resolve(new Response(null, { status: 204 }));
  await waitFor(() => refreshes === 2, "did not invalidate after navigation");
  if (deleted !== 1)
    throw Error("late deletion navigated away from the current board");
  boardActions.click();
  const board = find(
    await waitFor(
      () => document.querySelector(".board-settings-popover[data-open]"),
      "missing board actions",
    ),
    "Удалить доску",
  )!;
  board.focus();
  board.click();
  const inner = await waitFor(
    () => document.querySelector<HTMLDialogElement>("dialog dialog[open]"),
    "missing board confirmation",
  );
  inner.dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(() => !inner.open, "board confirmation stayed open");
  if (
    outerCancelled ||
    !dialog()?.open ||
    document.activeElement !== boardActions
  )
    throw Error("cancelling the inner dialog lost the board settings");
  return "ok";
}
void check().then(
  (body) => fetchResult("/result", { method: "POST", body }),
  (error: unknown) =>
    fetchResult("/result", { method: "POST", body: String(error) }),
);
