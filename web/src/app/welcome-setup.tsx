import { useState } from "react";
import {
  boards,
  addColumn,
  type Space,
  type Project,
  type Board,
} from "../features/spaces";
import { CreateTask } from "../features/tasks";
import { Button, Icon } from "../shared/ui";
import { Picker, type Choice } from "../shared/picker";
import { ActionForm } from "../shared/forms";
import { useRead, Result } from "../shared/read";
import { object, str } from "../shared/decode";
import { api } from "../shared/http";
import { useTr } from "../shared/i18n";
export function Choose({
  label,
  options,
  selected,
  next,
  create,
  createLabel,
}: {
  label: string;
  options: Choice[];
  selected: string;
  next: (id: string) => void;
  create?: (() => void) | undefined;
  createLabel: string;
}) {
  const { tr } = useTr();
  const [choice, setChoice] = useState(selected);
  const value = options.some((o) => o.value === choice)
    ? choice
    : options[0]?.value;
  return (
    <div className="guide-choose">
      {value && (
        <Picker
          label={label}
          searchable={options.length > 5}
          value={value}
          options={options}
          onChange={setChoice}
        />
      )}
      <div className="guide-actions">
        {value && (
          <Button variant="primary" onClick={() => next(value)}>
            {tr("Продолжить", "Continue")}
            <Icon name="arrow" />
          </Button>
        )}
        {create && (
          <Button
            variant={value ? "quiet" : "primary"}
            onClick={create}
            aria-haspopup="dialog"
          >
            <Icon name="plus" />
            {createLabel}
          </Button>
        )}
      </div>
    </div>
  );
}

function BoardSetup({
  items,
  space,
  project,
  path,
  reload,
  created,
}: {
  items: Board[];
  space: Space;
  project: Project;
  path: string;
  reload: () => void;
  created: (id: string) => void;
}) {
  const { tr } = useTr();
  const [selected, select] = useState("");
  const [creating, create] = useState(false);
  const board = items.find((b) => b.id === selected) ?? items[0];
  if (!board)
    return (
      <p>
        {tr(
          "В этом проекте пока нет досок.",
          "This project has no boards yet.",
        )}{" "}
        <a href={path}>{tr("Открыть проект", "Open project")}</a>
      </p>
    );
  const boardPath = path + "/boards/" + board.id;
  const writable =
    !project.archived_at &&
    project.role !== "observer" &&
    space.role !== "observer";
  return (
    <div className="guide-choose">
      <Picker
        label={tr("Доска проекта «{name}»", 'Board of project "{name}"', {
          name: project.name,
        })}
        value={board.id}
        options={items.map((b) => ({ value: b.id, label: b.name }))}
        onChange={select}
      />
      {!writable ? (
        <p>
          {tr("Проект доступен для чтения.", "This project is read-only.")}{" "}
          <a href={boardPath + "?view=board"}>
            {tr("Посмотреть задачи", "View tasks")}
          </a>
        </p>
      ) : board.columns.length ? (
        <>
          <Button
            variant="primary"
            onClick={() => create(true)}
            aria-haspopup="dialog"
          >
            <Icon name="plus" />
            {tr("Создать задачу", "Create task")}
          </Button>
          {creating && (
            <CreateTask
              project={path}
              board={board.id}
              column={undefined}
              close={() => create(false)}
              reload={reload}
              created={created}
            />
          )}
        </>
      ) : project.role === "administrator" ? (
        <>
          <p>
            {tr(
              "У новой доски пока нет колонок. Добавьте первую, чтобы в ней появились задачи.",
              "A new board has no columns yet. Add the first one so you can create tasks in it.",
            )}
          </p>
          <ActionForm
            label={tr("Добавить колонку «К работе»", 'Add "To do" column')}
            submit={() => addColumn(boardPath, tr("К работе", "To do"))}
            committed={reload}
          />
        </>
      ) : (
        <p>
          {tr(
            "Попросите администратора добавить первую колонку или выберите другую доску.",
            "Ask an administrator to add the first column, or choose another board.",
          )}
        </p>
      )}
    </div>
  );
}

export function FirstTask({
  space,
  project,
  taskId,
  created,
}: {
  space: Space;
  project: Project;
  taskId: string;
  created: (id: string) => void;
}) {
  const path = "/spaces/" + space.id + "/projects/" + project.id;
  const data = useRead(taskId ? "" : path, (s) =>
    taskId ? Promise.resolve([]) : boards(path, s),
  );
  if (taskId)
    return (
      <CreatedTask
        key={taskId}
        path={path + "/tasks/" + encodeURIComponent(taskId)}
        project={path}
      />
    );
  return (
    <Result data={data}>
      {(items) => (
        <BoardSetup
          items={items}
          space={space}
          project={project}
          path={path}
          reload={data.reload}
          created={created}
        />
      )}
    </Result>
  );
}
function CreatedTask({ path, project }: { path: string; project: string }) {
  const { tr } = useTr();
  const data = useRead(path, async (signal) =>
    object({ title: str, reference: str, board_id: str })(
      await api("/api" + path, { signal }),
    ),
  );
  return (
    <Result data={data}>
      {(item) => (
        <div className="guide-success">
          <Icon name="check" />
          <p>
            <output>{tr("Задача создана", "Task created")}</output>
            <a href={path}>
              {item.reference} · {item.title}
            </a>
          </p>
          <a
            className="button"
            href={project + "/boards/" + item.board_id + "?view=board"}
          >
            {tr("Открыть доску", "Open board")} <Icon name="arrow" />
          </a>
        </div>
      )}
    </Result>
  );
}
