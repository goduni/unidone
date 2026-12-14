import { waitFor } from "./wait-for";
import { createRoot } from "react-dom/client";
import { App } from "../../src/app/App";
import { boardTask } from "../../src/features/tasks/model";
import { list } from "../../src/shared/decode";

const project = "/spaces/s/projects/p";
const path = project + "/boards/b";
const board = {
  id: "b",
  name: "Редакция",
  columns: [
    { id: "initial", name: "Черновик", position: 0, is_complete: false },
  ],
};
const extraBoards: {
  id: string;
  name: string;
  columns: {
    id: string;
    name: string;
    position: number;
    is_complete: boolean;
  }[];
}[] = Array.from({ length: 10 }, (_, index) => ({
  id: "extra-" + (index + 1),
  name: "Доска " + (index + 1),
  columns: [],
}));
const savedTemplates: {
  id: string;
  name: string;
  columns: { name: string; is_complete: boolean }[];
  can_delete: boolean;
  created_at: string;
}[] = [];
const allBoards = [board, ...extraBoards];
const original = window.fetch.bind(window);
const browser: Window = window;
let count = 0;
let taskCount = 1;
browser.fetch = (url, init) => {
  if (url === "/api" + path + "/tasks" && taskCount > 1)
    return original(url, init).then(async (response) => {
      const [first] = list(boardTask)(await response.json());
      return Response.json(
        Array.from({ length: taskCount }, (_, i) => ({
          ...first,
          id: String(i + 1),
          number: i + 1,
          reference: "DS-" + (i + 1),
        })),
      );
    });
  if (url === "/api" + path && init?.method === "PATCH")
    return Promise.resolve(
      Response.json(
        { message: "Не удалось переименовать доску" },
        { status: 503 },
      ),
    );
  if (url === "/api" + path + "/columns" && init?.method === "POST") {
    count++;
    if (count === 1)
      return Promise.resolve(
        Response.json({ message: "Попробуйте ещё раз" }, { status: 503 }),
      );
    const body = JSON.parse(String(init.body)) as {
      name: string;
      is_complete?: boolean;
    };
    board.columns.push({
      id: "added" + count,
      name: body.name,
      position: board.columns.length,
      is_complete: Boolean(body.is_complete),
    });
    return Promise.resolve(
      Response.json({ id: "added" + count }, { status: 201 }),
    );
  }
  if (
    String(url).startsWith("/api" + path + "/columns/") &&
    init?.method === "PATCH"
  ) {
    const colId = String(url).slice(("/api" + path + "/columns/").length);
    const patch = JSON.parse(String(init.body)) as {
      name?: string;
      is_complete?: boolean;
    };
    const col = board.columns.find((c) => c.id === colId);
    if (col) {
      if (patch.name !== undefined) col.name = patch.name;
      if (patch.is_complete !== undefined) col.is_complete = patch.is_complete;
    }
    return Promise.resolve(new Response(null, { status: 204 }));
  }
  if (url === "/api/spaces/s/column-templates" && init?.method === "POST") {
    const payload = JSON.parse(String(init.body)) as {
      name: string;
      columns: { name: string; is_complete?: boolean }[];
    };
    const created = {
      id: "tpl-" + (savedTemplates.length + 1),
      name: payload.name,
      columns: payload.columns.map((c) => ({
        name: c.name,
        is_complete: Boolean(c.is_complete),
      })),
      can_delete: true,
      created_at: "2026-12-15T00:00:00Z",
    };
    savedTemplates.push(created);
    return Promise.resolve(Response.json(created, { status: 201 }));
  }
  if (
    String(url).startsWith("/api/spaces/s/column-templates/") &&
    init?.method === "DELETE"
  ) {
    const id = String(url).slice("/api/spaces/s/column-templates/".length);
    const idx = savedTemplates.findIndex((t) => t.id === id);
    if (idx >= 0) savedTemplates.splice(idx, 1);
    return Promise.resolve(new Response(null, { status: 204 }));
  }
  if (url === "/api/spaces/s/column-templates") {
    return Promise.resolve(
      Response.json({
        templates: savedTemplates,
        boards: allBoards
          .filter((b) => b.columns.length > 0)
          .map((b) => ({
            board_id: b.id,
            board_name: b.name,
            project_id: "p",
            project_name: "Дизайн-система",
            columns: b.columns.map((c) => ({
              name: c.name,
              is_complete: c.is_complete,
            })),
          })),
      }),
    );
  }
  if (url === "/api" + project + "/boards" && init?.method === "POST") {
    const payload = JSON.parse(String(init.body)) as {
      name: string;
      columns?: { name: string; is_complete?: boolean }[];
    };
    const boardId = "b" + (allBoards.length + 1);
    const created = {
      id: boardId,
      name: payload.name,
      columns: (payload.columns ?? []).map((col, index) => ({
        id: boardId + "-col-" + (index + 1),
        name: col.name,
        position: index,
        is_complete: Boolean(col.is_complete),
      })),
    };
    allBoards.push(created);
    return Promise.resolve(Response.json(created, { status: 201 }));
  }
  if (url === "/api" + project + "/boards")
    return Promise.resolve(Response.json(allBoards));
  for (const entry of allBoards) {
    if (
      url === "/api" + project + "/boards/" + entry.id + "/columns/batch" &&
      init?.method === "POST"
    ) {
      const payload = JSON.parse(String(init.body)) as {
        columns: { name: string; is_complete?: boolean }[];
      };
      const existing = new Set(
        entry.columns.map((c) => c.name.trim().toLowerCase()),
      );
      let added = 0;
      let skipped = 0;
      for (const spec of payload.columns) {
        const key = spec.name.trim().toLowerCase();
        if (!key || existing.has(key)) {
          skipped++;
          continue;
        }
        existing.add(key);
        entry.columns.push({
          id: entry.id + "-col-" + (entry.columns.length + 1),
          name: spec.name.trim(),
          position: entry.columns.length,
          is_complete: Boolean(spec.is_complete),
        });
        added++;
      }
      return Promise.resolve(Response.json({ added, skipped }));
    }
    if (
      entry.id !== board.id &&
      url === "/api" + project + "/boards/" + entry.id + "/columns" &&
      init?.method === "POST"
    ) {
      const body = JSON.parse(String(init.body)) as {
        name: string;
        is_complete?: boolean;
      };
      const id = entry.id + "-col-" + (entry.columns.length + 1);
      entry.columns.push({
        id,
        name: body.name,
        position: entry.columns.length,
        is_complete: Boolean(body.is_complete),
      });
      return Promise.resolve(Response.json({ id }, { status: 201 }));
    }
    if (url === "/api" + project + "/boards/" + entry.id)
      return Promise.resolve(Response.json(entry));
    if (
      entry.id !== board.id &&
      url === "/api" + project + "/boards/" + entry.id + "/tasks"
    )
      return Promise.resolve(Response.json([]));
  }
  return original(url, init);
};
async function check() {
  history.replaceState(null, "", project);
  createRoot(document.body.appendChild(document.createElement("main"))).render(
    <App />,
  );
  const link = await waitFor(
    () =>
      document.querySelector<HTMLAnchorElement>(
        ".project-management .resource-link",
      ),
    "board missing from project",
  );
  board.name = "Корректура";
  board.columns = [
    { id: "c", name: "На проверке", position: 0, is_complete: false },
  ];
  link.click();
  await waitFor(
    () =>
      document
        .querySelector(".column-label")
        ?.textContent?.includes("На проверке"),
    "board did not load the new column",
  );
  const switcher = document.querySelector<HTMLInputElement>(
    '[role="combobox"][aria-label="Доска проекта"]',
  )!;
  switcher.click();
  await waitFor(
    () => document.querySelector('[role="listbox"] [role="option"]'),
    "board picker did not open",
  );
  if (document.querySelector("dialog[open]"))
    throw Error("switching boards opened a modal");
  switcher.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  document
    .querySelector<HTMLButtonElement>('button[aria-label="Действия с доской"]')!
    .click();
  const popup = await waitFor(
    () => document.querySelector(".board-settings-popover:popover-open"),
    "board actions missing",
  );
  [...popup.querySelectorAll("button")]
    .find((button) => button.textContent.trim() === "Переименовать доску")!
    .click();
  const boardName = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        '.board-switcher [aria-label="Название доски"]',
      ),
    "inline board rename missing",
  );
  if (boardName.value !== board.name || document.activeElement !== boardName)
    throw Error("Stale board name or missing focus");
  document.execCommand("insertText", false, "Новое имя");
  boardName.form!.requestSubmit();
  await waitFor(
    () => boardName.form?.querySelector("[role=alert]"),
    "rename error disappeared",
  );
  if (boardName.value !== "Новое имя")
    throw Error("rename error lost the name");
  boardName
    .form!.querySelector<HTMLButtonElement>("[type=submit]")!
    .dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
  const more = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        '[aria-label="Действия с доской"]',
      ),
    "cancel did not restore board actions",
  );
  more.click();
  const actions = await waitFor(
    () => document.querySelector(".board-settings-popover:popover-open"),
    "missing actions after rename",
  );
  [...actions.querySelectorAll("button")]
    .find((button) => button.textContent.trim() === "Колонки и статусы")!
    .click();
  await waitFor(
    () => document.querySelector("dialog[open]"),
    "column settings missing",
  );
  const summaries = () => [
    ...document.querySelectorAll<HTMLElement>("dialog summary"),
  ];
  const columns = summaries()
    .filter((s) => s.textContent.includes("настройки статуса"))
    .map((s) => s.textContent);
  if (columns.join() !== "На проверке · настройки статуса")
    throw Error(
      "Settings show " + columns.join() + " while the board shows На проверке",
    );
  document
    .querySelector("dialog")!
    .dispatchEvent(new Event("cancel", { cancelable: true }));
  for (let position = 1; position <= 12; position++) {
    board.columns.push({
      id: "stage-" + position,
      name: "Этап " + position,
      position,
      is_complete: false,
    });
  }
  for (const [view, title] of [
    ["list", "Приёмка"],
    ["board", "Готово"],
  ] as const) {
    document
      .querySelector<HTMLAnchorElement>(
        '.view-tabs a[href$="view=' + view + '"]',
      )!
      .click();
    const trigger = await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(
          (view === "board" ? ".kanban" : ".task-list") +
            ' > :last-child button[aria-label="Добавить статус"]',
        ),
      "Missing create placeholder after the last column in " + view,
    );
    const placeholder = trigger.parentElement!;
    const surface = placeholder.parentElement!;
    const initialSize = placeholder.getBoundingClientRect();
    function checkSize() {
      const column = surface.querySelector(".task-group")!;
      const heading = column.querySelector("h2")!.getBoundingClientRect();
      const draft = placeholder.getBoundingClientRect();
      if (
        Math.abs(draft.width - column.getBoundingClientRect().width) > 1 ||
        Math.abs(draft.top - heading.top) > 1 ||
        draft.height > heading.height + 2 ||
        Math.abs(draft.height - initialSize.height) > 1 ||
        Math.abs(draft.width - initialSize.width) > 1
      )
        throw Error("Expected a single-row draft aligned with column headings");
    }
    if (view === "board") {
      if (Math.abs(innerHeight - surface.getBoundingClientRect().bottom) > 8)
        throw Error("The horizontal scrollbar is away from the viewport edge");
      checkSize();
      const rem = parseFloat(
        getComputedStyle(document.documentElement).fontSize,
      );
      if (
        surface.clientWidth > 18 * rem &&
        Math.abs(initialSize.width - 17 * rem) > 1
      )
        throw Error("Crowded board squeezed the columns");
      surface.focus();
      if (document.activeElement !== surface || surface.tabIndex !== 0)
        throw Error("Board is unreachable by keyboard");
      if (surface.scrollWidth <= surface.clientWidth)
        throw Error("Crowded board has no horizontal overflow");
      surface.scrollLeft = surface.scrollWidth;
      if (
        surface.scrollLeft === 0 ||
        placeholder.getBoundingClientRect().right >
          surface.getBoundingClientRect().right + 1
      )
        throw Error("Could not scroll to the new column");
      if (document.documentElement.scrollWidth > innerWidth + 1)
        throw Error("Horizontal overflow escaped the board");
    }
    trigger.click();
    const cancel = await waitFor(
      () =>
        placeholder.querySelector<HTMLButtonElement>(
          '[aria-label="Отменить создание статуса"]',
        ),
      "cancel action must appear inside the placeholder",
    );
    cancel.focus();
    cancel.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
    const reopened = await waitFor(
      () =>
        placeholder.querySelector<HTMLButtonElement>(
          'button[aria-label="Добавить статус"]',
        ),
      "cancel did not restore the placeholder",
    );
    if (document.activeElement !== reopened) throw Error("cancel lost focus");
    reopened.click();
    const form = await waitFor(
      () => placeholder.querySelector<HTMLFormElement>("form"),
      "the field must open where the column will be",
    );
    const field = form.querySelector<HTMLInputElement>("input")!;
    if (view === "board") checkSize();
    if (
      document.activeElement !== field ||
      !form.querySelector<HTMLButtonElement>('[type="submit"]')?.disabled
    )
      throw Error("empty inline form is not ready for typing");
    document.execCommand("insertText", false, title);
    await waitFor(
      () => !form.querySelector<HTMLButtonElement>('[type="submit"]')?.disabled,
      "name was ignored",
    );
    if (view === "board") {
      const completeToggle = form.querySelector<HTMLButtonElement>(
        ".col-complete-toggle",
      );
      if (!completeToggle) throw Error("missing complete toggle on draft");
      completeToggle.click();
      await waitFor(
        () => completeToggle.getAttribute("aria-pressed") === "true",
        "complete toggle did not activate",
      );
    }
    if (view === "board") taskCount = 32;
    form.requestSubmit();
    if (view === "list") {
      await waitFor(() => form.querySelector("[role=alert]"), "missing error");
      if (field.value !== title) throw Error("a failed create lost the name");
      form.requestSubmit();
    }
    await waitFor(
      () =>
        !placeholder.querySelector("form") &&
        [...document.querySelectorAll(".column-label")].some(
          (c) =>
            c.textContent === title ||
            c.querySelector("textarea")?.value === title,
        ),
      "new column missing",
    );
    if (view === "board") {
      const created = board.columns.find((c) => c.name === title);
      if (!created?.is_complete)
        throw Error("created column was not marked complete");
    }
    const colSettingsBtn = await waitFor(
      () =>
        document.querySelector<HTMLButtonElement>(
          `button[aria-label="Настройки статуса ${title}"]`,
        ),
      "direct column settings button missing in " + view,
    );
    colSettingsBtn.click();
    const colDialog = await waitFor(
      () => document.querySelector<HTMLDialogElement>("dialog[open]"),
      "direct column settings dialog did not open in " + view,
    );
    const completeBox = colDialog.querySelector<HTMLInputElement>(
      'input[type="checkbox"]',
    );
    if (!completeBox) throw Error("completion checkbox missing in dialog");
    if (view === "board") {
      if (!completeBox.checked)
        throw Error("complete checkbox should be checked for complete column");
    } else {
      if (completeBox.checked)
        throw Error("complete checkbox should start unchecked");
      completeBox.click();
      await waitFor(
        () =>
          completeBox.checked &&
          board.columns.find((c) => c.name === title)?.is_complete === true,
        "checkbox did not toggle column completion in list view",
      );
    }
    colDialog.dispatchEvent(new Event("cancel", { cancelable: true }));
    await waitFor(
      () => !document.querySelector("dialog[open]"),
      "direct column settings dialog did not close",
    );
    if (view === "board") {
      const cards = await waitFor(() => {
        const rows = document.querySelectorAll(".kanban .task-row");
        return rows.length === taskCount ? rows : undefined;
      }, "missing tasks in the long column");
      const boardArea = cards[0]!.closest<HTMLElement>(".kanban")!;
      const viewport = boardArea.getBoundingClientRect();
      boardArea.scrollTop = boardArea.scrollHeight;
      const lastCard = cards[taskCount - 1]!.getBoundingClientRect();
      if (
        boardArea.scrollTop === 0 ||
        lastCard.bottom > viewport.top + boardArea.clientHeight + 1 ||
        lastCard.bottom <= viewport.top ||
        Math.abs(viewport.bottom - innerHeight) > 8 ||
        document.documentElement.scrollHeight > innerHeight + 1
      )
        throw Error(
          "Long column must scroll to its last card inside the board",
        );
    }
  }
  if (count !== 3) throw Error("duplicate create");

  // Scroll a long board list and create a new board directly from the board switcher menu
  const boardPicker = document.querySelector<HTMLInputElement>(
    '[role="combobox"][aria-label="Доска проекта"]',
  )!;
  boardPicker.click();
  const addBoard = await waitFor(
    () => document.querySelector<HTMLButtonElement>(".picker-action"),
    "missing create-board button in board switcher",
  );
  if (!addBoard.textContent?.includes("Новая доска"))
    throw Error("unexpected board switcher action: " + addBoard.textContent);
  const optionsList = document.querySelector<HTMLElement>(".picker-options")!;
  if (optionsList.scrollHeight <= optionsList.clientHeight)
    throw Error("expected scrollable board picker options");
  optionsList.scrollTop = 80;
  optionsList.dispatchEvent(new Event("scroll"));
  await new Promise((resolve) => requestAnimationFrame(resolve));
  if (optionsList.scrollTop === 0)
    throw Error("scrolling board picker reset scrollTop to 0");

  // Keyboard Tab to action clears option highlight; cancelling dialog restores focus to combobox
  boardPicker.focus();
  boardPicker.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Tab",
      bubbles: true,
      cancelable: true,
    }),
  );
  await waitFor(
    () =>
      document.activeElement === addBoard &&
      !boardPicker.getAttribute("aria-activedescendant") &&
      !document.querySelector(".picker-option[data-active]"),
    "tabbing to board picker action kept option active",
  );
  addBoard.click();
  const firstDialog = await waitFor(
    () => document.querySelector<HTMLDialogElement>("dialog[open]"),
    "create-board dialog did not open",
  );
  firstDialog.dispatchEvent(new Event("cancel", { cancelable: true }));
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") &&
      document.activeElement === boardPicker,
    "cancelling create-board dialog lost focus from board switcher",
  );

  // Reopen, create a new board, and verify navigation preserves view=board
  boardPicker.click();
  const addBoardAgain = await waitFor(
    () => document.querySelector<HTMLButtonElement>(".picker-action"),
    "missing create-board button on reopen",
  );
  addBoardAgain.click();
  const boardDialogInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'dialog[open] input[name="name"]',
      ),
    "create-board dialog did not reopen",
  );
  if (document.activeElement !== boardDialogInput)
    throw Error("create-board dialog did not focus name input");
  const expectedBoardId = "b" + (allBoards.length + 1);
  document.execCommand("insertText", false, "Релиз");
  boardDialogInput.form!.requestSubmit();
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") &&
      location.pathname === project + "/boards/" + expectedBoardId &&
      location.search === "?view=board" &&
      document.querySelector<HTMLInputElement>(
        '[role="combobox"][aria-label="Доска проекта"]',
      )?.value === "Релиз",
    "did not navigate to newly created board",
  );
  // Empty newly created board shows visual template cards; pick "Контент" and apply atomically
  const contentCard = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          ".board-setup-card .template-card",
        ),
      ].find(
        (btn) => btn.querySelector("strong")?.textContent?.trim() === "Контент",
      ),
    "empty board missing Content template card",
  );
  contentCard.click();
  const presetBtn = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          ".board-setup-card .board-setup-actions button",
        ),
      ].find((btn) => btn.textContent?.includes("Создать колонки (5)")),
    "empty board missing apply template button",
  );
  presetBtn.click();
  await waitFor(() => {
    const labels = [...document.querySelectorAll(".column-label")].map((el) =>
      el.textContent?.trim(),
    );
    return (
      labels.includes("Идеи") &&
      labels.includes("Черновик") &&
      labels.includes("Оформление") &&
      labels.includes("Запланировано") &&
      labels.includes("Вышло")
    );
  }, "content template statuses were not created on empty board");
  const newBoard = allBoards.find((b) => b.id === expectedBoardId);
  if (
    !newBoard?.columns.some((c) => c.name === "Вышло" && c.is_complete) ||
    newBoard.columns.length !== 5
  )
    throw Error("content preset columns mismatch");

  // Save current board's columns as a space template from BoardSettings menu
  const actionsBtn = await waitFor(
    () =>
      document.querySelector<HTMLButtonElement>(
        'button[aria-label="Действия с доской"]',
      ),
    "board actions button missing on new board",
  );
  actionsBtn.click();
  const saveTplBtn = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          ".board-settings-popover button",
        ),
      ].find((btn) => btn.textContent?.includes("Сохранить как шаблон")),
    "save template action missing",
  );
  saveTplBtn.click();
  const saveDialogInput = await waitFor(
    () =>
      document.querySelector<HTMLInputElement>(
        'dialog[open] input[name="name"]',
      ),
    "save template dialog did not open",
  );
  saveDialogInput.form!.requestSubmit();
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") && savedTemplates.length === 1,
    "space column template was not saved",
  );

  // Open "Добавить из шаблона" on populated board, verify duplicate highlight & add missing columns
  actionsBtn.click();
  const applyTplBtn = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          ".board-settings-popover button",
        ),
      ].find((btn) => btn.textContent?.includes("Добавить из шаблона")),
    "add from template action missing",
  );
  applyTplBtn.click();
  const savedTab = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          "dialog[open] .template-source-tab",
        ),
      ].find((btn) => btn.textContent?.includes("Свои")),
    "Saved templates tab missing in Add from template dialog",
  );
  savedTab.click();
  const savedCard = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          "dialog[open] .template-card",
        ),
      ].find(
        (btn) => btn.querySelector("strong")?.textContent?.trim() === "Релиз",
      ),
    "saved space template card missing in Add from template dialog",
  );
  savedCard.click();
  await waitFor(
    () =>
      document.querySelectorAll("dialog[open] li[data-duplicate]").length ===
        5 &&
      Boolean(
        [
          ...document.querySelectorAll<HTMLButtonElement>(
            "dialog[open] .board-setup-actions button",
          ),
        ].find(
          (btn) =>
            btn.disabled && btn.textContent?.includes("Все колонки уже есть"),
        ),
      ),
    "duplicate columns were not highlighted and disabled",
  );
  // Switch back to Built-in Templates tab, pick Basic preset (3 new columns) and apply cleanly
  const builtinTab = [
    ...document.querySelectorAll<HTMLButtonElement>(
      "dialog[open] .template-source-tab",
    ),
  ].find((btn) => btn.textContent?.includes("Шаблоны"))!;
  builtinTab.click();
  const basicCard = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          "dialog[open] .template-card",
        ),
      ].find(
        (btn) => btn.querySelector("strong")?.textContent?.trim() === "Базовый",
      ),
    "Basic template card missing",
  );
  basicCard.click();
  const addThreeBtn = await waitFor(
    () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          "dialog[open] .board-setup-actions button",
        ),
      ].find(
        (btn) =>
          !btn.disabled && btn.textContent?.includes("Добавить колонки (3)"),
      ),
    "add 3 columns button missing",
  );
  addThreeBtn.click();
  await waitFor(
    () =>
      !document.querySelector("dialog[open]") && newBoard.columns.length === 8,
    "basic preset columns were not appended to populated board",
  );
  return "ok";
}
void check().then(
  (body) => original("/result", { method: "POST", body }),
  (error) => original("/result", { method: "POST", body: String(error) }),
);
