import { bool, count, list, object, str, timestamp } from "./decode";
import { api, write } from "./http";
import type { Locale } from "./i18n";

export const MAX_TEMPLATE_COLUMNS = 20;

export type ColumnSpec = {
  name: string;
  is_complete: boolean;
};

export type BuiltinColumnTemplate = {
  id: string;
  name: string;
  summary: string;
  columns: readonly ColumnSpec[];
};

const columnSpec = object({
  name: str,
  is_complete: bool,
});

export const columnTemplate = object({
  id: str,
  name: str,
  columns: list(columnSpec),
  can_delete: bool,
  created_at: timestamp,
});

export const boardLayout = object({
  board_id: str,
  board_name: str,
  project_id: str,
  project_name: str,
  columns: list(columnSpec),
});

export const spaceColumnTemplates = object({
  templates: list(columnTemplate),
  boards: list(boardLayout),
});

export const columnBatchOutcome = object({
  added: count,
  skipped: count,
});

export type ColumnTemplate = ReturnType<typeof columnTemplate>;
export type BoardLayout = ReturnType<typeof boardLayout>;
export type SpaceColumnTemplates = ReturnType<typeof spaceColumnTemplates>;
export type ColumnBatchOutcome = ReturnType<typeof columnBatchOutcome>;

export const EMPTY_SPACE_TEMPLATES: SpaceColumnTemplates = {
  templates: [],
  boards: [],
};

const RU_TEMPLATES: readonly BuiltinColumnTemplate[] = [
  {
    id: "basic",
    name: "Базовый",
    summary: "Универсальный минимум из трёх этапов",
    columns: [
      { name: "Сделать", is_complete: false },
      { name: "В работе", is_complete: false },
      { name: "Готово", is_complete: true },
    ],
  },
  {
    id: "dev",
    name: "Разработка",
    summary: "Фичи, ревью кода и тестирование",
    columns: [
      { name: "Бэклог", is_complete: false },
      { name: "В работе", is_complete: false },
      { name: "Ревью", is_complete: false },
      { name: "Тест", is_complete: false },
      { name: "Готово", is_complete: true },
    ],
  },
  {
    id: "content",
    name: "Контент",
    summary: "Посты, видео, статьи и календарь выхода",
    columns: [
      { name: "Идеи", is_complete: false },
      { name: "Черновик", is_complete: false },
      { name: "Оформление", is_complete: false },
      { name: "Запланировано", is_complete: false },
      { name: "Вышло", is_complete: true },
    ],
  },
  {
    id: "personal",
    name: "Личные дела",
    summary: "Фокус на сегодня, неделю и ожидания",
    columns: [
      { name: "Входящие", is_complete: false },
      { name: "Сегодня", is_complete: false },
      { name: "На неделе", is_complete: false },
      { name: "Жду ответа", is_complete: false },
      { name: "Готово", is_complete: true },
    ],
  },
  {
    id: "ai-agent",
    name: "С ИИ-агентом",
    summary: "Очередь задач для агента и ваша проверка",
    columns: [
      { name: "Идеи", is_complete: false },
      { name: "Агенту", is_complete: false },
      { name: "В работе", is_complete: false },
      { name: "На проверку", is_complete: false },
      { name: "Готово", is_complete: true },
    ],
  },
  {
    id: "deals",
    name: "Клиенты и сделки",
    summary: "Воронка от заявки до закрытой сделки",
    columns: [
      { name: "Заявка", is_complete: false },
      { name: "Обсуждение", is_complete: false },
      { name: "Предложение", is_complete: false },
      { name: "Сделка", is_complete: true },
      { name: "Отказ", is_complete: true },
    ],
  },
];

const EN_TEMPLATES: readonly BuiltinColumnTemplate[] = [
  {
    id: "basic",
    name: "Basic",
    summary: "Clean three-stage workflow",
    columns: [
      { name: "To do", is_complete: false },
      { name: "In progress", is_complete: false },
      { name: "Done", is_complete: true },
    ],
  },
  {
    id: "dev",
    name: "Development",
    summary: "Backlog, code review, and QA",
    columns: [
      { name: "Backlog", is_complete: false },
      { name: "In progress", is_complete: false },
      { name: "Review", is_complete: false },
      { name: "Testing", is_complete: false },
      { name: "Done", is_complete: true },
    ],
  },
  {
    id: "content",
    name: "Content",
    summary: "Posts, videos, drafts, and publishing",
    columns: [
      { name: "Ideas", is_complete: false },
      { name: "Draft", is_complete: false },
      { name: "Production", is_complete: false },
      { name: "Scheduled", is_complete: false },
      { name: "Published", is_complete: true },
    ],
  },
  {
    id: "personal",
    name: "Personal",
    summary: "Daily focus, weekly queue, and follow-ups",
    columns: [
      { name: "Inbox", is_complete: false },
      { name: "Today", is_complete: false },
      { name: "This week", is_complete: false },
      { name: "Waiting", is_complete: false },
      { name: "Done", is_complete: true },
    ],
  },
  {
    id: "ai-agent",
    name: "AI workflow",
    summary: "Queue tasks for your AI agent and review output",
    columns: [
      { name: "Ideas", is_complete: false },
      { name: "For agent", is_complete: false },
      { name: "In progress", is_complete: false },
      { name: "For review", is_complete: false },
      { name: "Done", is_complete: true },
    ],
  },
  {
    id: "deals",
    name: "Deals",
    summary: "Simple pipeline from lead to closed deal",
    columns: [
      { name: "Lead", is_complete: false },
      { name: "Discovery", is_complete: false },
      { name: "Proposal", is_complete: false },
      { name: "Won", is_complete: true },
      { name: "Lost", is_complete: true },
    ],
  },
];

export function builtinColumnTemplates(
  locale: Locale,
): readonly BuiltinColumnTemplate[] {
  return locale === "en" ? EN_TEMPLATES : RU_TEMPLATES;
}

export type PlannedColumn = {
  spec: ColumnSpec;
  duplicate: boolean;
};

export function planColumnAdditions(
  drafts: readonly ColumnSpec[],
  existingNames: readonly string[],
): { rows: PlannedColumn[]; addable: ColumnSpec[] } {
  const seen = new Set(
    existingNames.map((name) => name.trim().toLowerCase()).filter(Boolean),
  );
  const rows: PlannedColumn[] = [];
  const addable: ColumnSpec[] = [];
  for (const draft of drafts) {
    const trimmed = draft.name.trim();
    const key = trimmed.toLowerCase();
    const duplicate = Boolean(trimmed) && seen.has(key);
    rows.push({
      spec: { name: draft.name, is_complete: draft.is_complete },
      duplicate,
    });
    if (trimmed && !duplicate) {
      seen.add(key);
      addable.push({ name: trimmed, is_complete: draft.is_complete });
    }
  }
  return { rows, addable };
}

export function spaceIdFromPath(path: string): string {
  const parts = path.split("/");
  const index = parts.indexOf("spaces");
  return index >= 0 ? (parts[index + 1] ?? "") : "";
}

export function fetchSpaceColumnTemplates(
  spaceId: string,
  signal?: AbortSignal,
): Promise<SpaceColumnTemplates> {
  if (!spaceId) return Promise.resolve(EMPTY_SPACE_TEMPLATES);
  return api(
    "/api/spaces/" + spaceId + "/column-templates",
    signal ? { signal } : {},
  )
    .then(spaceColumnTemplates)
    .catch(() => EMPTY_SPACE_TEMPLATES);
}

export async function createSpaceColumnTemplate(
  spaceId: string,
  name: string,
  columns: readonly ColumnSpec[],
): Promise<ColumnTemplate> {
  return columnTemplate(
    await write("/api/spaces/" + spaceId + "/column-templates", "POST", {
      name,
      columns,
    }),
  );
}

export async function deleteSpaceColumnTemplate(
  spaceId: string,
  templateId: string,
): Promise<void> {
  await write(
    "/api/spaces/" + spaceId + "/column-templates/" + templateId,
    "DELETE",
  );
}

export async function applyBoardColumns(
  boardPath: string,
  columns: readonly ColumnSpec[],
): Promise<ColumnBatchOutcome> {
  return columnBatchOutcome(
    await write("/api" + boardPath + "/columns/batch", "POST", { columns }),
  );
}
