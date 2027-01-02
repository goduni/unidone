import { useState } from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Picker } from "../../shared/picker";
import { Feedback, IconButton, StatusMark } from "../../shared/ui";
import { taskChoice } from "./choices";
import {
  addTaskDependency,
  removeTaskDependency,
  type Task,
  type TaskDependency,
  type TaskDetail,
} from "./model";

function DependencyList({
  project,
  items,
  writable,
  busy,
  removeLabel,
  onRemove,
  emptyLabel,
}: {
  project: string;
  items: readonly TaskDependency[];
  writable: boolean;
  busy: boolean;
  removeLabel: (ref: string) => string;
  onRemove: (depId: string) => void;
  emptyLabel: string;
}) {
  if (!items.length) {
    return <p className="dependencies-empty">{emptyLabel}</p>;
  }
  return (
    <ul className="dependency-list">
      {items.map((dep) => (
        <li
          key={dep.id}
          className="dependency-item"
          data-complete={dep.is_complete || undefined}
        >
          <StatusMark done={dep.is_complete} index={0} />
          <a
            className="task-reference dependency-link"
            href={project + "/tasks/" + dep.id}
          >
            <span className="task-key">{dep.reference}</span>
            <span className="dependency-title">{dep.title}</span>
          </a>
          {writable && (
            <IconButton
              icon="close"
              size={14}
              disabled={busy}
              className="dependency-remove"
              label={removeLabel(dep.reference)}
              onClick={() => onRemove(dep.id)}
            />
          )}
        </li>
      ))}
    </ul>
  );
}

export function TaskDependenciesSection({
  project,
  item,
  tasks,
  writable,
  reload,
}: {
  project: string;
  item: TaskDetail;
  tasks: readonly Task[];
  writable: boolean;
  reload: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const total = item.blocked_by.length + item.blocks.length;
  if (!writable && total === 0) return null;

  const blockedByIds = new Set(item.blocked_by.map((dep) => dep.id));
  const blocksIds = new Set(item.blocks.map((dep) => dep.id));

  const blockerOptions = tasks
    .filter(
      (candidate) =>
        candidate.id !== item.id && !blockedByIds.has(candidate.id),
    )
    .map(taskChoice);

  const blocksOptions = tasks
    .filter(
      (candidate) => candidate.id !== item.id && !blocksIds.has(candidate.id),
    )
    .map(taskChoice);

  async function runAction(action: () => Promise<unknown>) {
    if (busy) return;
    setError(null);
    setBusy(true);
    try {
      await action();
      reload();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      className="dependencies-section"
      aria-label={tr("Зависимости задачи", "Task dependencies")}
    >
      <h2>
        {tr("Зависимости", "Dependencies")} <small>{total}</small>
      </h2>
      {error && <Feedback kind="error">{error}</Feedback>}
      <div className="dependency-groups">
        <div className="dependency-group">
          <div className="dependency-group-head">
            <h3>
              {tr("Заблокирована задачами", "Blocked by")}{" "}
              <small>{item.blocked_by.length}</small>
            </h3>
            {writable && blockerOptions.length > 0 && (
              <div className="dependency-picker">
                <Picker
                  label={tr("Добавить блокер", "Add blocker")}
                  hideLabel
                  searchable
                  disabled={busy}
                  value=""
                  options={[
                    {
                      value: "",
                      label: tr("Добавить блокер…", "Add blocker…"),
                    },
                    ...blockerOptions,
                  ]}
                  onChange={(blockerId) => {
                    if (blockerId) {
                      void runAction(() =>
                        addTaskDependency(project, item.id, blockerId),
                      );
                    }
                  }}
                />
              </div>
            )}
          </div>
          <DependencyList
            project={project}
            items={item.blocked_by}
            writable={writable}
            busy={busy}
            removeLabel={(ref) =>
              tr("Убрать блокер {ref}", "Remove blocker {ref}", { ref })
            }
            emptyLabel={tr("Нет блокирующих задач", "No blocking tasks")}
            onRemove={(blockerId) =>
              void runAction(() =>
                removeTaskDependency(project, item.id, blockerId),
              )
            }
          />
        </div>
        <div className="dependency-group">
          <div className="dependency-group-head">
            <h3>
              {tr("Блокирует", "Blocks")} <small>{item.blocks.length}</small>
            </h3>
            {writable && blocksOptions.length > 0 && (
              <div className="dependency-picker">
                <Picker
                  label={tr("Добавить блокируемую задачу", "Add blocked task")}
                  hideLabel
                  searchable
                  disabled={busy}
                  value=""
                  options={[
                    {
                      value: "",
                      label: tr("Добавить задачу…", "Add blocked task…"),
                    },
                    ...blocksOptions,
                  ]}
                  onChange={(blockedId) => {
                    if (blockedId) {
                      void runAction(() =>
                        addTaskDependency(project, blockedId, item.id),
                      );
                    }
                  }}
                />
              </div>
            )}
          </div>
          <DependencyList
            project={project}
            items={item.blocks}
            writable={writable}
            busy={busy}
            removeLabel={(ref) =>
              tr("Убрать блокировку с {ref}", "Remove blocked task {ref}", {
                ref,
              })
            }
            emptyLabel={tr("Не блокирует другие задачи", "Blocks no tasks")}
            onRemove={(blockedId) =>
              void runAction(() =>
                removeTaskDependency(project, blockedId, item.id),
              )
            }
          />
        </div>
      </div>
    </section>
  );
}
