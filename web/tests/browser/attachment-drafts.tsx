import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";

async function element<T extends Element>(selector: string) {
  for (let i = 0; i < 80; i++) {
    const match = document.querySelector<T>(selector);
    if (match) return match;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  throw Error("Missing " + selector);
}

function select(input: HTMLInputElement, ...files: File[]) {
  const transfer = new DataTransfer();
  for (const file of files) transfer.items.add(file);
  input.files = transfer.files;
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

async function check() {
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable
      removed={() => {}}
    />,
  );
  const summary = await element<HTMLButtonElement>(
    ".attach-file button[data-pick-file]",
  );
  summary.click();
  const direct = await element<HTMLInputElement>(
    ".attach-file input[type=file]",
  );
  const content = "<strong>Локальный черновик</strong>";
  const text = new File([content], "заметки.txt", { type: "text/plain" });
  const image = new File(
    [
      Uint8Array.from(
        atob("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw=="),
        (c) => c.charCodeAt(0),
      ),
    ],
    "фото.gif",
    { type: "image/gif" },
  );
  select(direct, text);
  (
    await element<HTMLButtonElement>(
      '.attach-file button[aria-label="Предпросмотр заметки.txt"]',
    )
  ).click();
  const excerpt = await element("dialog[open] pre");
  if (excerpt.textContent !== content || excerpt.children.length)
    throw Error("Text preview did not display literal file contents");
  (
    await element<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )
  ).click();
  select(direct, image);
  const picture = await element<HTMLImageElement>(
    ".attach-file .draft-symbol img",
  );
  await picture.decode();
  (
    await element<HTMLButtonElement>(
      '.attach-file button[aria-label="Убрать фото.gif"]',
    )
  ).click();
  const comment = await element<HTMLInputElement>(
    ".comment-composer input[type=file]",
  );
  if (
    direct.files?.length ||
    document.querySelector(".attach-file .draft-attachment")
  )
    throw Error("Removed task attachment remained selected");
  select(comment, image);
  const composer = comment.closest(".comment-composer")!;
  const transfer = new DataTransfer();
  transfer.items.add(text);
  function drag(target: Element, type: string) {
    target.dispatchEvent(
      new DragEvent(type, {
        dataTransfer: transfer,
        bubbles: true,
        cancelable: true,
      }),
    );
  }
  drag(composer, "dragenter");
  await element(".comment-composer[data-drop-target]");
  drag(comment, "dragenter");
  drag(composer, "dragleave");
  if (!composer.hasAttribute("data-drop-target"))
    throw Error("Moving between controls cleared the file drop target");
  drag(comment, "drop");
  await element(
    ".comment-composer:not([data-drop-target]) .queued-files li:nth-child(2)",
  );
  (
    await element<HTMLButtonElement>(
      '.queued-files button[aria-label="Предпросмотр фото.gif"]',
    )
  ).click();
  const full = await element<HTMLImageElement>(
    "dialog[open] .attachment-original",
  );
  await full.decode();
  (
    await element<HTMLButtonElement>(
      'dialog[open] button[aria-label="Закрыть"]',
    )
  ).click();
  (
    await element<HTMLButtonElement>(
      '.queued-files button[aria-label="Убрать фото.gif"]',
    )
  ).click();
  (
    await element<HTMLButtonElement>(
      '.queued-files button[aria-label="Предпросмотр заметки.txt"]',
    )
  ).click();
  if (
    (await element("dialog[open] pre")).textContent !== content ||
    document.querySelectorAll(".queued-files li").length !== 1
  )
    throw Error("Removing the first file changed the remaining attachment");
  if (
    performance
      .getEntriesByType("resource")
      .some((entry) => entry.name.includes("/attachments/uploads"))
  )
    throw Error("Preview started an upload");
  Object.defineProperty(URL, "parse", { value: undefined, configurable: true });
  const original = window.fetch.bind(window);
  const browser: Window = window;
  let stored = "",
    published = false;
  const file = {
    id: "uploaded",
    file_name: text.name,
    content_type: text.type,
    size_bytes: text.size,
  };
  browser.fetch = async (url, init) => {
    if (String(url).endsWith("/attachments/uploads"))
      return Response.json({
        id: "ticket",
        url: location.origin + "/test-storage",
        headers: {},
      });
    if (
      String(url).endsWith("/test-storage") &&
      init?.method === "PUT" &&
      init.body instanceof Blob
    ) {
      stored = await init.body.text();
      return new Response(null, { status: 204 });
    }
    if (String(url).endsWith("/ticket/complete") && init?.method === "POST") {
      published = stored === content;
      return Response.json(file);
    }
    if (String(url).endsWith("/attachments") && published)
      return Response.json([file]);
    return original(url, init);
  };
  select(direct, text);
  (
    await element<HTMLButtonElement>(".attach-file button[type=submit]")
  ).click();
  await element(".attachment-item a[download]");
  if (!published)
    throw Error("File was not stored and confirmed without URL.parse");
  return "ok";
}
void check().then(
  (body) => fetch("/result", { method: "POST", body }),
  (error: unknown) => fetch("/result", { method: "POST", body: String(error) }),
);
