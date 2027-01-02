import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";
import { setLocale } from "../../src/shared/i18n";
import { waitFor } from "./wait-for";

const pngBytes = Uint8Array.from(
  atob(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  ),
  (c) => c.charCodeAt(0),
);

function selectFiles(input: HTMLInputElement, ...files: File[]) {
  const transfer = new DataTransfer();
  for (const file of files) transfer.items.add(file);
  input.files = transfer.files;
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

function dispatchPaste(target: EventTarget, files: File[], plainText?: string) {
  const transfer = new DataTransfer();
  for (const file of files) transfer.items.add(file);
  if (plainText !== undefined) transfer.setData("text/plain", plainText);
  const event = new ClipboardEvent("paste", {
    clipboardData: transfer,
    bubbles: true,
    cancelable: true,
  });
  target.dispatchEvent(event);
  return event;
}

type StoredFile = {
  id: string;
  file_name: string;
  content_type: string;
  size_bytes: number;
};

async function check() {
  const uploaded: StoredFile[] = [];
  const ticketByName = new Map<string, string>();
  const uploadRequests = new Map<string, number>();
  const putRequests = new Map<string, number>();
  const completeRequests = new Map<string, number>();
  const tickets = new Map<string, StoredFile>();
  let nextTicket = 1;
  let failCompleteOnce = true;
  let failPutOnce = true;
  let cancelAborted = false;

  const original = window.fetch.bind(window);
  const browser: Window = window;
  browser.fetch = async (url, init) => {
    const href = String(url);
    if (href.endsWith("/attachments/uploads") && init?.method === "POST") {
      const payload = JSON.parse(String(init.body ?? "{}")) as {
        purpose: string;
        file_name: string;
        content_type: string;
        size_bytes: number;
      };
      if (payload.purpose !== "task")
        throw Error("Unexpected upload purpose: " + payload.purpose);
      const count = (uploadRequests.get(payload.file_name) ?? 0) + 1;
      uploadRequests.set(payload.file_name, count);
      if (payload.file_name === "cancel-me.txt") {
        return new Promise<Response>((_, reject) => {
          init.signal?.addEventListener("abort", () => {
            cancelAborted = true;
            reject(new DOMException("Aborted", "AbortError"));
          });
        });
      }
      const id = "t" + nextTicket++;
      ticketByName.set(payload.file_name, id);
      tickets.set(id, {
        id,
        file_name: payload.file_name,
        content_type: payload.content_type,
        size_bytes: payload.size_bytes,
      });
      return Response.json({
        id,
        url: location.origin + "/storage/" + id,
        headers: {},
      });
    }
    const putMatch = /\/storage\/([^/]+)$/.exec(href);
    if (putMatch && init?.method === "PUT") {
      const id = putMatch[1]!;
      const meta = tickets.get(id);
      if (!meta) return new Response(null, { status: 404 });
      putRequests.set(
        meta.file_name,
        (putRequests.get(meta.file_name) ?? 0) + 1,
      );
      if (meta.file_name === "fail-put.txt" && failPutOnce) {
        failPutOnce = false;
        return new Response(null, { status: 500 });
      }
      return new Response(null, { status: 204 });
    }
    const completeMatch = /\/attachments\/uploads\/([^/]+)\/complete$/.exec(
      href,
    );
    if (completeMatch && init?.method === "POST") {
      const id = completeMatch[1]!;
      const meta = tickets.get(id);
      if (!meta) return Response.json({ message: "Missing" }, { status: 404 });
      completeRequests.set(
        meta.file_name,
        (completeRequests.get(meta.file_name) ?? 0) + 1,
      );
      if (meta.file_name === "fail-complete.txt" && failCompleteOnce) {
        failCompleteOnce = false;
        return Response.json(
          { message: "Временная ошибка подтверждения" },
          { status: 503 },
        );
      }
      if (!uploaded.some((item) => item.id === meta.id)) uploaded.push(meta);
      return Response.json(meta);
    }
    if (
      href.endsWith("/attachments") &&
      (!init?.method || init.method === "GET")
    ) {
      return Response.json(uploaded);
    }
    return original(url, init);
  };

  const container = document.body.appendChild(document.createElement("main"));
  const root = createRoot(container);
  root.render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable
      removed={() => {}}
    />,
  );

  // 1. Multiple file selection uploads automatically in 1 step.
  const input = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(".attach-file input[type=file]"),
    "Missing task file input",
  );
  if (!input.multiple) throw Error("Expected multiple on task file input");
  selectFiles(
    input,
    new File(["alpha"], "multi-a.txt", { type: "text/plain" }),
    new File([pngBytes], "multi-b.png", { type: "image/png" }),
  );
  await waitFor(
    () =>
      uploaded.some((f) => f.file_name === "multi-a.txt") &&
      uploaded.some((f) => f.file_name === "multi-b.png"),
    "Multi-file selection did not auto-upload both files",
  );
  await waitFor(
    () =>
      document.querySelector('.task-file-list a[download="multi-a.txt"]') &&
      document.querySelector('.task-file-list a[download="multi-b.png"]'),
    "Uploaded multi-selected files did not appear in task file list",
  );
  if (document.querySelector(".task-upload-queue"))
    throw Error("Completed uploads stayed in the upload queue");

  // 2. Drag-and-drop multiple files onto .task-files with data-drop-target highlight.
  const section = await waitFor(
    () => document.querySelector<HTMLElement>(".task-files"),
    "Missing task-files section",
  );
  const pickButton = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        ".attach-file [data-pick-file]",
      ),
    "Missing attach button",
  );
  const dropTransfer = new DataTransfer();
  dropTransfer.items.add(
    new File(["d1"], "drop-1.txt", { type: "text/plain" }),
  );
  dropTransfer.items.add(
    new File(["d2"], "drop-2.txt", { type: "text/plain" }),
  );
  function drag(target: Element, type: string) {
    target.dispatchEvent(
      new DragEvent(type, {
        dataTransfer: dropTransfer,
        bubbles: true,
        cancelable: true,
      }),
    );
  }
  drag(section, "dragenter");
  await waitFor(
    () => section.hasAttribute("data-drop-target"),
    "Missing data-drop-target on dragenter",
  );
  drag(pickButton, "dragenter");
  drag(section, "dragleave");
  if (!section.hasAttribute("data-drop-target"))
    throw Error("Nested dragleave cleared task-files drop highlight");
  drag(section, "drop");
  await waitFor(
    () => !section.hasAttribute("data-drop-target"),
    "Drop target highlight did not clear after drop",
  );
  await waitFor(
    () =>
      uploaded.some((f) => f.file_name === "drop-1.txt") &&
      uploaded.some((f) => f.file_name === "drop-2.txt"),
    "Dropped files did not auto-upload",
  );

  // 3. Partial batch failures: one succeeds, one fails /complete (preserves upload_id), one fails PUT.
  selectFiles(
    input,
    new File(["ok"], "batch-ok.txt", { type: "text/plain" }),
    new File(["c"], "fail-complete.txt", { type: "text/plain" }),
    new File(["p"], "fail-put.txt", { type: "text/plain" }),
  );
  await waitFor(
    () => uploaded.some((f) => f.file_name === "batch-ok.txt"),
    "Batch healthy file did not complete",
  );
  const retryComplete = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Повторить загрузку fail-complete.txt"]',
      ),
    "Missing retry button for /complete failure",
  );
  const retryPut = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Повторить загрузку fail-put.txt"]',
      ),
    "Missing retry button for PUT failure",
  );
  const completeErrorItem = retryComplete.closest(".task-upload-item");
  if (!completeErrorItem?.textContent?.includes("уже передан в хранилище")) {
    throw Error("Missing preserved upload_id hint on /complete failure");
  }
  const initialTicketId = ticketByName.get("fail-complete.txt");
  if (!initialTicketId) throw Error("Expected ticket for fail-complete.txt");

  retryComplete.click();
  await waitFor(
    () => uploaded.some((f) => f.file_name === "fail-complete.txt"),
    "Retry of /complete failure did not finish",
  );
  if (
    uploadRequests.get("fail-complete.txt") !== 1 ||
    putRequests.get("fail-complete.txt") !== 1 ||
    completeRequests.get("fail-complete.txt") !== 2
  ) {
    throw Error(
      "Retry of /complete failure did not reuse upload_id: " +
        JSON.stringify({
          uploads: uploadRequests.get("fail-complete.txt"),
          puts: putRequests.get("fail-complete.txt"),
          completes: completeRequests.get("fail-complete.txt"),
        }),
    );
  }

  retryPut.click();
  await waitFor(
    () => uploaded.some((f) => f.file_name === "fail-put.txt"),
    "Retry of PUT failure did not finish",
  );
  if (
    uploadRequests.get("fail-put.txt") !== 2 ||
    putRequests.get("fail-put.txt") !== 2
  ) {
    throw Error("Retry of PUT failure did not re-upload cleanly");
  }

  // Cancel an in-flight upload.
  selectFiles(
    input,
    new File(["slow"], "cancel-me.txt", { type: "text/plain" }),
  );
  const cancelBtn = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Отменить загрузку cancel-me.txt"]',
      ),
    "Missing cancel button for in-flight upload",
  );
  cancelBtn.click();
  await waitFor(() => cancelAborted, "Canceled upload did not abort fetch");
  await waitFor(
    () => !document.querySelector(".task-upload-queue"),
    "Canceled upload stayed in upload queue",
  );

  // 4. Ctrl+V paste on task card uploads an unnamed screenshot to task files only.
  const issue = await waitFor(
    () => document.querySelector<HTMLElement>(".issue"),
    "Missing task issue root",
  );
  dispatchPaste(issue, [new File([pngBytes], "", { type: "image/png" })]);
  await waitFor(
    () => uploaded.some((f) => f.file_name === "screenshot.png"),
    "Task card Ctrl+V did not upload unnamed screenshot",
  );
  if (document.querySelector(".comment-composer .queued-files"))
    throw Error("Task card paste leaked into comment composer");

  // 5. Ctrl+V inside description editor: file-only uploads once to task files; text+file is not hijacked.
  (
    await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(".description-placeholder"),
      "Missing description placeholder button",
    )
  ).click();
  const descField = await waitFor(
    () =>
      document.querySelector<HTMLTextAreaElement>(
        ".description-editor textarea",
      ),
    "Missing description textarea",
  );
  descField.focus();
  dispatchPaste(descField, [
    new File([pngBytes], "desc-shot.png", { type: "image/png" }),
  ]);
  await waitFor(
    () => uploaded.some((f) => f.file_name === "desc-shot.png"),
    "Description editor Ctrl+V did not upload screenshot",
  );
  if (uploadRequests.get("desc-shot.png") !== 1)
    throw Error("Description paste duplicated task upload");
  if (document.querySelector(".comment-composer .queued-files"))
    throw Error("Description paste leaked into comment composer");

  const textAndFileEvent = dispatchPaste(
    descField,
    [new File([pngBytes], "ignored-with-text.png", { type: "image/png" })],
    "plain text",
  );
  if (textAndFileEvent.defaultPrevented)
    throw Error("Description paste hijacked clipboard with text/plain");
  await new Promise((resolve) => setTimeout(resolve, 60));
  if (uploadRequests.has("ignored-with-text.png"))
    throw Error("Clipboard with text/plain in description uploaded a file");

  // 6. Ctrl+V inside comment composer attaches ONLY to comment, never to task files.
  const commentField = await waitFor(
    () =>
      document.querySelector<HTMLTextAreaElement>(".comment-composer textarea"),
    "Missing comment textarea",
  );
  commentField.focus();
  dispatchPaste(commentField, [
    new File([pngBytes], "comment-only.png", { type: "image/png" }),
  ]);
  await waitFor(
    () =>
      document.querySelector(
        '.comment-composer .queued-files button[aria-label="Предпросмотр comment-only.png"]',
      ),
    "Comment paste did not queue file in comment composer",
  );
  dispatchPaste(
    commentField,
    [new File([pngBytes], "comment-with-text.png", { type: "image/png" })],
    "caption",
  );
  await waitFor(
    () =>
      document.querySelector(
        '.comment-composer .queued-files button[aria-label="Предпросмотр comment-with-text.png"]',
      ),
    "Comment paste with text did not queue file in comment composer",
  );
  await new Promise((resolve) => setTimeout(resolve, 60));
  if (
    uploadRequests.has("comment-only.png") ||
    uploadRequests.has("comment-with-text.png")
  ) {
    throw Error("Comment paste duplicated into task attachments");
  }

  // 7. EN localization check.
  setLocale("en", false);
  await waitFor(
    () => pickButton.textContent?.includes("Attach files"),
    "English attach button label did not update",
  );

  // 8. Read-only mode: no drop highlight and paste is ignored.
  root.render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable={false}
      removed={() => {}}
    />,
  );
  await waitFor(
    () => !document.querySelector(".attach-file [data-pick-file]"),
    "Read-only task still showed attach button",
  );
  const roSection = await waitFor(
    () => document.querySelector<HTMLElement>(".task-files"),
    "Missing read-only task-files section",
  );
  drag(roSection, "dragenter");
  if (roSection.hasAttribute("data-drop-target"))
    throw Error("Read-only task files highlighted drop target");
  dispatchPaste(roSection, [
    new File([pngBytes], "readonly.png", { type: "image/png" }),
  ]);
  await new Promise((resolve) => setTimeout(resolve, 60));
  if (uploadRequests.has("readonly.png"))
    throw Error("Read-only task accepted pasted upload");

  return "ok";
}

void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
