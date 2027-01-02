import { Picker } from "../../shared/picker";
import {
  getLocale,
  intlLocale,
  tr as translate,
  useTr,
  type Locale,
} from "../../shared/i18n";
import { priorityRank } from "../../shared/labels";
import { Icon, IconButton } from "../../shared/ui";
import { assigneeLabel, type ProjectData, type TaskSummary } from "./model";

function sortColumns(
  locale: Locale,
): { value: keyof typeof sortValues; label: string }[] {
  return [
    {
      value: "complete",
      label: translate("Завершённость", "Completion", undefined, locale),
    },
    { value: "number", label: translate("Номер", "Number", undefined, locale) },
    {
      value: "title",
      label: translate("Название", "Title", undefined, locale),
    },
    {
      value: "priority",
      label: translate("Приоритет", "Priority", undefined, locale),
    },
    {
      value: "comments",
      label: translate("Обсуждение", "Discussion", undefined, locale),
    },
    {
      value: "assignee",
      label: translate("Исполнитель", "Assignee", undefined, locale),
    },
    {
      value: "due",
      label: translate("Дедлайн", "Due date", undefined, locale),
    },
  ];
}

type People = ReadonlyMap<string, ProjectData["people"][number]>;
function deadlineInstant(value: string | null) {
  if (value === null) return null;
  // Date.parse accounts for the UTC offset but only keeps whole milliseconds.
  const fraction = value.match(/\.(\d+)/)?.[1] ?? "";
  const submillisecond = fraction.slice(3, 9).padEnd(6, "0");
  return BigInt(Date.parse(value)) * 1_000_000n + BigInt(submillisecond);
}
const sortValues = {
  complete: (task: TaskSummary) => Number(task.is_complete),
  number: (task: TaskSummary) => task.number,
  title: (task: TaskSummary) => task.title,
  priority: (task: TaskSummary) => priorityRank(task.priority),
  comments: (task: TaskSummary) => task.comment_count,
  assignee: (task: TaskSummary, people: People, locale: Locale) =>
    task.assignee_id === null
      ? null
      : assigneeLabel(task.assignee_id, people.get(task.assignee_id), locale),
  due: (task: TaskSummary) => deadlineInstant(task.due_at),
};
export type ListSort = { field: keyof typeof sortValues; descending: boolean };

export function isSortField(value: string): value is ListSort["field"] {
  return Object.hasOwn(sortValues, value);
}

const collators = new Map<Locale, Intl.Collator>();
function collatorFor(locale: Locale) {
  let collator = collators.get(locale);
  if (!collator) {
    collator = new Intl.Collator(intlLocale(locale), {
      sensitivity: "base",
      numeric: true,
    });
    collators.set(locale, collator);
  }
  return collator;
}

export function sortList<T extends TaskSummary>(
  rows: T[],
  sort: ListSort,
  people: People,
  locale: Locale = getLocale(),
) {
  const read = sortValues[sort.field];
  const collator = collatorFor(locale);
  return rows
    .map((task) => ({ task, value: read(task, people, locale) }))
    .sort((a, b) => {
      const left = a.value,
        right = b.value;
      if (left === null || right === null)
        return (
          Number(left === null) - Number(right === null) ||
          a.task.number - b.task.number
        );
      const order =
        typeof left === "string" && typeof right === "string"
          ? collator.compare(left, right)
          : Number(left > right) - Number(left < right);
      return (
        (sort.descending ? -order : order) || a.task.number - b.task.number
      );
    })
    .map(({ task }) => task);
}

export type ListSelectionHeader = {
  allSelected: boolean;
  someSelected: boolean;
  toggleAll: () => void;
};

export function ListSortHeader({
  sort,
  change,
  selection,
}: {
  sort: ListSort;
  change: (next: ListSort) => void;
  selection?: ListSelectionHeader | undefined;
}) {
  const { locale, tr } = useTr();
  const columns = sortColumns(locale);
  const direction = sort.descending
    ? tr("по убыванию", "descending")
    : tr("по возрастанию", "ascending");
  const arrow = sort.descending ? "sortDown" : "sortUp";
  function select(field: ListSort["field"]) {
    change({ field, descending: field === sort.field && !sort.descending });
  }
  return (
    <>
      <fieldset
        className="list-head list-grid"
        aria-label={tr("Сортировка задач", "Sort tasks")}
      >
        {selection && (
          <label
            className="row-select-cell"
            title={
              selection.allSelected
                ? tr("Снять выделение со всех", "Deselect all")
                : tr("Выбрать все видимые задачи", "Select all visible tasks")
            }
          >
            <input
              type="checkbox"
              className="row-select-box"
              checked={selection.allSelected}
              ref={(el) => {
                if (el)
                  el.indeterminate =
                    selection.someSelected && !selection.allSelected;
              }}
              aria-label={tr("Выбрать все задачи", "Select all tasks")}
              onChange={selection.toggleAll}
            />
          </label>
        )}
        {columns.map(({ value, label }) => {
          const active = sort.field === value;
          const next =
            active && !sort.descending
              ? tr("по убыванию", "descending")
              : tr("по возрастанию", "ascending");
          return (
            <button
              key={value}
              type="button"
              aria-pressed={active}
              aria-label={active ? label + ", " + direction : label}
              title={tr(
                "{label} · сортировать {direction}",
                "{label} · sort {direction}",
                { label, direction: next },
              )}
              onClick={() => select(value)}
            >
              {value === "complete" ? (
                <Icon name={active ? arrow : "check"} size={14} />
              ) : (
                <>
                  {label}
                  <span className="sort-indicator">
                    <Icon name={active ? arrow : "sortUp"} size={12} />
                  </span>
                </>
              )}
            </button>
          );
        })}
      </fieldset>
      <div className="compact-list-sort">
        <Picker
          label={tr("Сортировка", "Sort by")}
          value={sort.field}
          options={columns}
          onChange={(value) => {
            const column = columns.find((c) => c.value === value);
            if (column) select(column.value);
          }}
        />
        <IconButton
          icon={arrow}
          label={tr(
            "Порядок {direction}. Изменить направление",
            "Order: {direction}. Reverse direction",
            { direction },
          )}
          onClick={() => select(sort.field)}
        />
      </div>
    </>
  );
}
