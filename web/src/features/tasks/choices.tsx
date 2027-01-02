import { personChoice, type Choice } from "../../shared/picker";
import { getLocale, tr, type Locale } from "../../shared/i18n";
import { PRIORITIES, priorityLabel } from "../../shared/labels";
import { Icon, StatusMark } from "../../shared/ui";
import { assigneeLabel, type ProjectData, type TaskSummary } from "./model";

export function unassignedChoice(locale: Locale = getLocale()): Choice {
  return {
    value: "",
    label: tr("Без исполнителя", "Unassigned", undefined, locale),
    leading: <Icon name="person" size={16} />,
  };
}

export const unassigned: Choice = {
  value: "",
  get label() {
    return tr("Без исполнителя", "Unassigned");
  },
  leading: <Icon name="person" size={16} />,
};

export function priorityChoices(): Choice[] {
  return PRIORITIES.map((item) => ({
    value: item.value,
    label: priorityLabel(item.value),
    leading: (
      <span
        className="priority-dot"
        data-priority={item.value}
        aria-hidden="true"
      />
    ),
  }));
}
export function assigneeChoices(
  people: ProjectData["people"],
  assigneeId: string | null,
  locale: Locale = getLocale(),
): Choice[] {
  const known = assigneeId
    ? people.some((p) => p.user_id === assigneeId)
    : true;
  return [
    unassignedChoice(locale),
    ...(assigneeId && !known
      ? [
          {
            value: assigneeId,
            label: assigneeLabel(assigneeId, undefined, locale),
          },
        ]
      : []),
    ...people
      .filter((p) => p.is_active || p.user_id === assigneeId)
      .map((p) => personChoice(p, p.user_id)),
  ];
}
export function filterPeople(
  people: ProjectData["people"],
  tasks: TaskSummary[],
  locale: Locale = getLocale(),
): Choice[] {
  const known = new Set(people.map((p) => p.user_id));
  const former = new Set(
    tasks.flatMap((t) =>
      t.assignee_id && !known.has(t.assignee_id) ? [t.assignee_id] : [],
    ),
  );
  return [
    {
      value: "",
      label: tr("Все исполнители", "All assignees", undefined, locale),
    },
    { ...unassignedChoice(locale), value: "none" },
    ...people.map((p) => personChoice(p, p.user_id)),
    ...[...former].map((id) => ({
      value: id,
      label: assigneeLabel(id, undefined, locale),
    })),
  ];
}
export function columnChoices(
  columns: ProjectData["boards"][number]["columns"],
): Choice[] {
  return columns
    .toSorted((a, b) => a.position - b.position)
    .map((c, i) => ({
      value: c.id,
      label: c.name,
      leading: <StatusMark index={i} done={c.is_complete} />,
    }));
}
export function boardColumnChoices(
  boards: ProjectData["boards"],
  currentBoardId: string,
  locale: Locale = getLocale(),
): Choice[] {
  return boards
    .toSorted(
      (a, b) =>
        Number(b.id === currentBoardId) - Number(a.id === currentBoardId),
    )
    .flatMap((board) =>
      columnChoices(board.columns).map((choice) => ({
        ...choice,
        group:
          board.id === currentBoardId
            ? tr(
                "{name} · текущая",
                "{name} · current",
                { name: board.name },
                locale,
              )
            : board.name,
        groupId: board.id,
      })),
    );
}
export function taskChoice(t: TaskSummary): Choice {
  return { value: t.id, label: t.title, detail: t.reference };
}
