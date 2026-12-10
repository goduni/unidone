import { useTr } from "../../shared/i18n";
import { Icon, shortDate } from "../../shared/ui";
import type { TaskSummary } from "./model";

function formatFullDate(due: string, intl: string) {
  return new Intl.DateTimeFormat(intl, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(due));
}

export function TaskDeadline({
  item,
  now,
  view,
}: {
  item: TaskSummary;
  now: number;
  view: "board" | "list" | "detail";
}) {
  const { tr, intl } = useTr();
  const due = item.due_at;
  if (!due)
    return view === "detail"
      ? tr("Без срока", "No due date")
      : view === "list"
        ? "—"
        : null;
  const overdue = !item.is_complete && Date.parse(due) < now;
  return (
    <time className={overdue ? "deadline overdue" : "deadline"} dateTime={due}>
      {(overdue || view === "board") && (
        <Icon name={overdue ? "alert" : "calendar"} size={12} />
      )}
      {overdue && (
        <span className="sr">{tr("Срок прошёл: ", "Overdue: ")}</span>
      )}
      {view === "detail" ? formatFullDate(due, intl) : shortDate(due)}
    </time>
  );
}
