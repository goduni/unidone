import { useState } from "react";
import { type Space } from "../features/spaces";
import { TaskLink } from "../features/tasks";
import { api } from "../shared/http";
import { useTr } from "../shared/i18n";
import { bool, object, str, list } from "../shared/decode";
import { SearchField } from "../shared/controls";
import { Picker } from "../shared/picker";
import { Result, useRead } from "../shared/read";
import { Feedback, Icon } from "../shared/ui";
import { TaskSearchDialog } from "./task-search-dialog";

const hits = list(
  object({
    id: str,
    reference: str,
    title: str,
    project_name: str,
    project_id: str,
    is_blocked: bool,
  }),
);
function useTaskSearch(
  path: string,
  projectId: string | undefined,
  query: string,
  offset = 0,
  limit = 51,
) {
  const params = new URLSearchParams({
    q: query.trim(),
    limit: String(limit),
    offset: String(offset),
  });
  if (projectId) params.set("project", projectId);
  const endpoint = "/api" + path + "/task-search?" + params;
  const data = useRead(path ? endpoint : "", async (signal) => {
    if (!path) return [];
    const page = hits(await api(endpoint, { signal }));
    return page.map((task) => {
      const project = path + "/projects/" + task.project_id;
      return {
        project,
        href: project + "/tasks/" + task.id,
        projectName: projectId ? "" : task.project_name,
        task,
      };
    });
  });
  return {
    data,
    matches: data.state.status === "ready" ? data.state.value : [],
  };
}

function spaceOption(space: Space) {
  return {
    value: space.id,
    label: space.name,
    leading: space.avatar_url ? (
      <img className="space-option-photo" src={space.avatar_url} alt="" />
    ) : (
      <Icon name="space" size={15} />
    ),
  };
}
export function ReminderTaskPicker({
  spaces,
  select,
}: {
  spaces: Space[];
  select: (target: { space_id: string; task_key: string } | null) => void;
}) {
  const { tr } = useTr();
  const [chosen, setSpace] = useState(spaces[0]?.id);
  const path = chosen ? "/spaces/" + chosen : "";
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<{
    value: string;
    label: string;
    detail: string;
    group: string;
  }>();
  const { data, matches } = useTaskSearch(path, undefined, query);
  const choices = matches.map(({ task, projectName }) => ({
    value: task.reference,
    label: task.title,
    detail: task.reference,
    group: projectName,
  }));
  const options =
    selected && !choices.some((c) => c.value === selected.value)
      ? [selected, ...choices]
      : choices;
  if (!chosen)
    return (
      <Feedback kind="empty">
        {tr("Доступных пространств пока нет.", "No spaces available yet.")}
      </Feedback>
    );
  return (
    <>
      {spaces.length > 1 && (
        <Picker
          label={tr("Пространство", "Space")}
          value={chosen}
          options={spaces.map(spaceOption)}
          onChange={(id) => {
            setSpace(id);
            setQuery("");
            setSelected(undefined);
            select(null);
          }}
        />
      )}
      <Picker
        key={chosen}
        label={tr("Задача", "Task")}
        searchable
        required
        value={selected?.value ?? ""}
        onSearch={setQuery}
        loading={data.state.status === "loading"}
        options={[
          { value: "", label: tr("Выберите задачу", "Select a task") },
          ...options,
        ]}
        onChange={(key) => {
          const choice = options.find((c) => c.value === key);
          setSelected(choice);
          select(choice ? { space_id: chosen, task_key: choice.value } : null);
        }}
      />
      {data.state.status === "error" && (
        <Result data={data}>{() => null}</Result>
      )}
    </>
  );
}

export function WorkspaceSearch({
  space,
  spaces,
  projectPath,
  close,
}: {
  space: Space | undefined;
  spaces: ReturnType<typeof useRead<Space[]>>;
  projectPath: string;
  close: () => void;
}) {
  const { tr } = useTr();
  const [query, setQuery] = useState("");
  const [chosenSpace, setSpace] = useState("");
  const available = spaces.state.status === "ready" ? spaces.state.value : [];
  const selectedSpace =
    available.find((s) => s.id === chosenSpace) ?? space ?? available[0];
  const path =
    projectPath || (selectedSpace ? "/spaces/" + selectedSpace.id : "");
  const [scope = "", projectId] = path.split("/projects/");
  const { data, matches } = useTaskSearch(scope, projectId, query);
  let status;
  if (!path) {
    status = (
      <Result data={spaces}>
        {() => (
          <Feedback kind="empty">
            {tr("Доступных пространств пока нет.", "No spaces available yet.")}
          </Feedback>
        )}
      </Result>
    );
  } else if (data.state.status !== "ready") {
    status = <Result data={data}>{() => null}</Result>;
  }
  return (
    <TaskSearchDialog
      query={query}
      onQuery={setQuery}
      matches={matches}
      close={close}
      allHref={path + "/search?" + new URLSearchParams({ q: query.trim() })}
      status={status}
      scopePicker={
        !projectPath &&
        available.length > 1 && (
          <Picker
            label={tr("Пространство", "Space")}
            value={selectedSpace?.id}
            options={available.map(spaceOption)}
            onChange={setSpace}
          />
        )
      }
    />
  );
}

export function SpaceSearchPage({
  path,
  initialQuery,
}: {
  path: string;
  initialQuery: string;
}) {
  const { tr } = useTr();
  const [query, setQuery] = useState(initialQuery);
  const [offset, setOffset] = useState(0);
  const pageSize = 99;
  const { data, matches } = useTaskSearch(
    path,
    undefined,
    query,
    offset,
    pageSize + 1,
  );
  return (
    <div className="directory-page">
      <h1>{tr("Поиск задач", "Search tasks")}</h1>
      <SearchField
        label={tr("Название, ключ или описание", "Title, key, or description")}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setOffset(0);
        }}
      />
      <Result data={data}>
        {() =>
          matches.length ? (
            <ul className="links">
              {matches.slice(0, pageSize).map(({ task, project, href }) => (
                <li key={href}>
                  <TaskLink project={project} item={task} />
                </li>
              ))}
            </ul>
          ) : (
            <Feedback kind="empty">
              {tr(
                "Задач по этим условиям нет.",
                "No tasks match these criteria.",
              )}
            </Feedback>
          )
        }
      </Result>
      {(offset > 0 || matches.length > pageSize) && (
        <nav
          className="actions"
          aria-label={tr("Страницы поиска", "Search pages")}
        >
          <button
            disabled={!offset}
            onClick={() => setOffset(offset - pageSize)}
          >
            {tr("Назад", "Previous")}
          </button>
          <button
            disabled={matches.length <= pageSize}
            onClick={() => setOffset(offset + pageSize)}
          >
            {tr("Далее", "Next")}
          </button>
        </nav>
      )}
    </div>
  );
}
