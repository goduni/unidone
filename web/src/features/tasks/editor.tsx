import { useState } from "react";
import { Picker, personChoice } from "../../shared/picker";
import { useTr } from "../../shared/i18n";
import {
  PRIORITIES,
  priorityLabel,
  type TaskPriority,
} from "../../shared/labels";
import { unassignedChoice, columnChoices, taskChoice } from "./choices";
import { ActionForm, optional, TaskTextFields } from "../../shared/forms";
import { instant } from "../../shared/date";
import { write } from "../../shared/http";
import { object, str } from "../../shared/decode";
import type { ProjectData } from "./model";

type Props = {
  projectPath: string;
  boardId: string;
  context: ProjectData;
  columnId?: string | undefined;
  initialTitle?: string | undefined;
  done: () => void;
  created?: ((id: string) => void) | undefined;
};
export function TaskEditor({
  projectPath,
  boardId,
  context,
  columnId,
  initialTitle,
  done,
  created,
}: Props) {
  const { locale, tr } = useTr();
  const [selectedLabels, setSelectedLabels] = useState<string[]>([]);
  const columns = context.boards
    .toSorted((a, b) => Number(b.id === boardId) - Number(a.id === boardId))
    .flatMap((b) =>
      columnChoices(b.columns).map((choice) => ({
        ...choice,
        group:
          b.id === boardId
            ? tr("{name} · текущая", "{name} · current", { name: b.name })
            : b.name,
        groupId: b.id,
        boardId: b.id,
      })),
    );
  const toggleLabel = (id: string) =>
    setSelectedLabels((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  return (
    <ActionForm<{ id: string }>
      className="task-editor"
      label={tr("Создать задачу", "Create task")}
      committed={done}
      done={(item) => created?.(item.id)}
      submit={async (f) => {
        const title = String(f.get("title")),
          description = String(f.get("description") ?? ""),
          assignee_id = optional(f, "assignee"),
          column_id = String(f.get("column")),
          priority = (String(f.get("priority") ?? "none") ||
            "none") as TaskPriority,
          due = String(f.get("due"));
        const column = columns.find((c) => c.value === column_id);
        if (!column)
          throw Error(
            tr("Выберите статус (колонку).", "Select a status (column)."),
          );
        return object({ id: str })(
          await write("/api" + projectPath + "/tasks", "POST", {
            title,
            description: description || null,
            assignee_id,
            column_id,
            board_id: column.boardId,
            priority,
            label_ids: selectedLabels,
            due_at: instant(due),
            parent_id: optional(f, "parent"),
          }),
        );
      }}
    >
      <TaskTextFields title={initialTitle ?? ""} description="" />
      <Picker
        label={tr("Доска и статус", "Board & status")}
        name="column"
        required
        searchable
        defaultValue={columnId}
        options={columns}
      />
      <Picker
        label={tr("Приоритет", "Priority")}
        name="priority"
        defaultValue="none"
        options={PRIORITIES.map((item) => ({
          value: item.value,
          label: priorityLabel(item.value),
        }))}
      />
      {context.labels.length > 0 && (
        <fieldset className="label-picker">
          <legend>{tr("Метки", "Labels")}</legend>
          <div className="label-picker-list">
            {context.labels.map((item) => {
              const active = selectedLabels.includes(item.id);
              return (
                <label
                  key={item.id}
                  className="label-chip"
                  data-color={item.color}
                  data-selected={active || undefined}
                >
                  <input
                    type="checkbox"
                    checked={active}
                    onChange={() => toggleLabel(item.id)}
                  />
                  <span>{item.name}</span>
                </label>
              );
            })}
          </div>
        </fieldset>
      )}
      <Picker
        label={tr("Исполнитель", "Assignee")}
        name="assignee"
        searchable
        options={[
          unassignedChoice(locale),
          ...context.people
            .filter((m) => m.is_active)
            .map((m) => personChoice(m, m.user_id)),
        ]}
      />
      <label>
        {tr("Срок", "Due date")}
        <input name="due" type="datetime-local" />
      </label>
      <Picker
        label={tr("Родительская задача", "Parent task")}
        name="parent"
        searchable
        options={[
          { value: "", label: tr("Без родителя", "No parent") },
          ...context.tasks.map(taskChoice),
        ]}
      />
    </ActionForm>
  );
}
