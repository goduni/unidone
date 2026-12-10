import { createRoot } from "react-dom/client";
import { TaskDetails } from "../../src/features/tasks";

const original = window.fetch.bind(window);
function comment(id: string, minute: number, parent: string | null = null) {
  return {
    id,
    reply_to_id: parent,
    created_at: new Date(minute * 60000).toISOString(),
    author: { user_id: "u", name: "Анна", login: "anna" },
    body:
      id === "second"
        ? "@alex и @alex."
        : "Для @Alex... почта name@alex, @unknown",
    mention_ids:
      id === "second"
        ? ["u", "former-member"]
        : id === "first" || id === "third"
          ? ["u"]
          : [],
    edited_at: null,
    attachments: [],
    reactions: [],
    permissions: {
      update: { allowed: id === "first" },
      delete: { allowed: id === "root" },
    },
  };
}
let historyPages = 0;
let failParent = true;
let parentDeleted = false;
const browser: Window = window;
browser.fetch = (url, init) => {
  const parsed = new URL(String(url), location.href);
  if (parsed.pathname.endsWith("/comments/root")) {
    if (init?.method === "DELETE") {
      parentDeleted = true;
      return Promise.resolve(new Response(null, { status: 204 }));
    }
    if (failParent)
      return Promise.resolve(
        Response.json({ message: "Temporary error" }, { status: 503 }),
      );
    return Promise.resolve(Response.json(comment("root", 1)));
  }
  if (parsed.pathname.endsWith("/comments/first"))
    return Promise.resolve(
      Response.json(comment("first", 2, parentDeleted ? null : "root")),
    );
  if (!parsed.pathname.endsWith("/comments")) return original(url, init);
  const cursor = parsed.searchParams.get("cursor");
  if (cursor) historyPages++;
  const batch =
    cursor === "older"
      ? [
          comment("first", 2, parentDeleted ? null : "root"),
          ...(parentDeleted ? [] : [comment("root", 1)]),
          comment("oldest", 0),
        ]
      : [
          comment("third", 5, "first"),
          comment("second", 4, parentDeleted ? null : "root"),
          comment("other", 3),
        ];
  return Promise.resolve(
    Response.json({
      comments: batch,
      next_cursor: cursor ? null : "older",
      permissions: { create: { allowed: true } },
    }),
  );
};
async function check() {
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <TaskDetails
      project="/spaces/s/projects/p"
      id="1"
      writable
      removed={() => {}}
    />,
  );
  for (let i = 0; i < 80 && !document.querySelector("#comment-third"); i++)
    await new Promise((r) => setTimeout(r, 20));
  const retry = () =>
    [
      ...document.querySelectorAll<HTMLButtonElement>(
        ".comment-threads button",
      ),
    ].find((b) => b.textContent === "Повторить загрузку");
  for (let i = 0; i < 80 && !retry(); i++)
    await new Promise((r) => setTimeout(r, 20));
  const composer = document.querySelector<HTMLTextAreaElement>(
    'textarea[aria-label="Текст комментария"]',
  );
  if (!retry() || !document.querySelector("#comment-other") || !composer)
    throw Error("One missing parent blocked the discussion");
  composer.focus();
  document.execCommand("insertText", false, "Draft during retry");
  failParent = false;
  retry()!.click();
  for (let i = 0; i < 80 && !document.querySelector("#comment-root"); i++)
    await new Promise((r) => setTimeout(r, 20));
  if (composer.value !== "Draft during retry")
    throw Error("Ancestor retry reset the composer");
  function sequence() {
    return [...document.querySelectorAll("article.comment")]
      .map((el) => el.id.slice(8))
      .join(",");
  }
  if (sequence() !== "root,first,third,second,other")
    throw Error("Thread order: " + sequence());
  for (const id of ["first", "third"]) {
    const row = document.getElementById("comment-" + id)!;
    const mentions = row.querySelectorAll<HTMLAnchorElement>(".person-mention");
    const link = mentions[0];
    if (
      mentions.length !== 1 ||
      link?.pathname !== "/spaces/s/projects/p/members/u" ||
      link.lastChild?.textContent !== "@Alex" ||
      !link.querySelector(".avatar") ||
      !link.nextSibling?.textContent?.startsWith(
        "... почта name@alex, @unknown",
      )
    )
      throw Error(
        "Saved mention did not preserve its identity or surrounding text",
      );
  }
  if (document.querySelector("#comment-other .person-mention"))
    throw Error("An unconfirmed login linked to a profile");
  if (
    document.querySelectorAll("#comment-second .person-mention").length !== 1 ||
    !document
      .querySelector("#comment-second .prose")
      ?.textContent?.endsWith(" и @alex.")
  )
    throw Error("A former member's dotted login linked to another person");
  for (const [child, parent] of [
    ["third", "first"],
    ["first", "root"],
    ["second", "root"],
  ]) {
    const li = document.querySelector("#comment-" + parent)?.closest("li");
    if (!li?.contains(document.querySelector("#comment-" + child)))
      throw Error("Missing nesting for " + child);
  }
  if (historyPages) throw Error("Initial render fetched older pages");
  const older = [...document.querySelectorAll("button")].find((b) =>
    b.textContent?.includes("ранние"),
  );
  if (!older) throw Error("Missing older comments control");
  older.click();
  for (let i = 0; i < 80 && !document.querySelector("#comment-oldest"); i++)
    await new Promise((r) => setTimeout(r, 20));
  if (sequence() !== "oldest,root,first,third,second,other")
    throw Error("Older page: " + sequence());
  const editor = () =>
    document.querySelector<HTMLTextAreaElement>("#comment-first textarea")!;
  editor().focus();
  editor().select();
  document.execCommand("insertText", false, "Unsaved revision");
  const replyButton = [
    ...document.querySelectorAll<HTMLButtonElement>("#comment-first button"),
  ].find((b) => b.textContent === "Ответить")!;
  replyButton.click();
  for (
    let i = 0;
    i < 80 &&
    !document.querySelector(
      '#comment-first textarea[aria-label="Текст ответа"]',
    );
    i++
  )
    await new Promise((r) => setTimeout(r, 20));
  const reply = document.querySelector<HTMLTextAreaElement>(
    '#comment-first textarea[aria-label="Текст ответа"]',
  )!;
  reply.focus();
  document.execCommand("insertText", false, "Unsaved reply");
  const fileInput = document.querySelector<HTMLInputElement>(
    "#comment-first .own-comment input[type=file]",
  )!;
  const transfer = new DataTransfer();
  transfer.items.add(new File(["hello"], "draft.txt"));
  fileInput.files = transfer.files;
  fileInput.dispatchEvent(new Event("change", { bubbles: true }));
  document
    .querySelector<HTMLButtonElement>(
      '#comment-root [aria-label^="Удалить комментарий"]',
    )!
    .click();
  for (let i = 0; i < 80 && document.querySelector("#comment-root"); i++)
    await new Promise((r) => setTimeout(r, 20));
  if (
    document.querySelector("#comment-root") ||
    editor().value !== "Unsaved revision" ||
    !document
      .querySelector("#comment-first .queued-files")
      ?.textContent?.includes("draft.txt") ||
    document.querySelector<HTMLTextAreaElement>(
      '#comment-first textarea[aria-label="Текст ответа"]',
    )?.value !== "Unsaved reply"
  )
    throw Error("Drafts lost on reparent");
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error: unknown) =>
    original("/result", { method: "POST", body: String(error) }),
);
