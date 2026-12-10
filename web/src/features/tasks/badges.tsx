import { useLocale } from "../../shared/i18n";
import {
  priorityLabel,
  type ProjectLabel,
  type TaskPriority,
} from "../../shared/labels";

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
