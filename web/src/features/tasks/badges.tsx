import { useLocale, useTr } from "../../shared/i18n";
import {
  priorityLabel,
  type ProjectLabel,
  type TaskPriority,
} from "../../shared/labels";
import { Icon } from "../../shared/ui";

export function BlockedBadge() {
  const { tr } = useTr();
  return (
    <span
      className="blocked-badge"
      title={tr(
        "Есть незавершённые блокирующие задачи",
        "Blocked by open dependencies",
      )}
    >
      <Icon name="blocked" size={11} />
      {tr("Заблокирована", "Blocked")}
    </span>
  );
}

export function PriorityBadge({ priority }: { priority: TaskPriority }) {
  const locale = useLocale();
  if (priority === "none") return null;
  return (
    <span className="priority-badge" data-priority={priority}>
      {priorityLabel(priority, locale)}
    </span>
  );
}

export function LabelChips({
  labelIds,
  labelsById,
}: {
  labelIds: readonly string[];
  labelsById: ReadonlyMap<string, ProjectLabel>;
}) {
  const items = labelIds
    .map((id) => labelsById.get(id))
    .filter((item): item is ProjectLabel => Boolean(item));
  if (!items.length) return null;
  return (
    <>
      {items.map((label) => (
        <span key={label.id} className="label-chip" data-color={label.color}>
          {label.name}
        </span>
      ))}
    </>
  );
}
