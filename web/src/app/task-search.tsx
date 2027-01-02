import { useMemo, useState } from "react";
import {
  boards,
  projectEntryPath,
  projects,
  type Board,
  type Project,
  type Space,
} from "../features/spaces";
import { TaskLink, type TaskViewMode } from "../features/tasks";
import { api } from "../shared/http";
import { tr as translate, useTr } from "../shared/i18n";
import { object, str, list } from "../shared/decode";
import { SearchField } from "../shared/controls";
import { Picker } from "../shared/picker";
import { Result, useRead } from "../shared/read";
import { toggleTheme, useTheme } from "../shared/theme";
import { Feedback, Icon } from "../shared/ui";
import type { PaletteCommand } from "./command-palette";
import { TaskSearchDialog } from "./task-search-dialog";

const MAX_BOARD_PROJECTS = 16;
const EMPTY_PROJECT_PREVIEW = 6;
const EMPTY_BOARD_PREVIEW = 4;

export type PaletteBoardContext = {
  projectPath: string;
  boardId: string | undefined;
  view: TaskViewMode;
  canCreateTask: boolean;
  openCreateTask: () => void;
  openShortcutsHelp?: (() => void) | undefined;
};

type SpaceProjectEntry = {
  space: Space;
  project: Project;
};

type ProjectBoardsEntry = {
  space: Space;
  project: Project;
  boards: Board[];
};

const hits = list(
  object({
    id: str,
    reference: str,
    title: str,
    project_name: str,
    project_id: str,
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
  isAdmin,
  boardContext,
  close,
}: {
  space: Space | undefined;
  spaces: ReturnType<typeof useRead<Space[]>>;
  projectPath: string;
  isAdmin: boolean;
  boardContext: PaletteBoardContext | null;
  close: () => void;
}) {
  const { locale, tr } = useTr();
  const theme = useTheme();
  const [query, setQuery] = useState("");
  const [chosenSpace, setSpace] = useState("");
  const available = useMemo(
    () => (spaces.state.status === "ready" ? spaces.state.value : []),
    [spaces.state],
  );
  const selectedSpace =
    available.find((s) => s.id === chosenSpace) ?? space ?? available[0];
  const path =
    projectPath || (selectedSpace ? "/spaces/" + selectedSpace.id : "");
  const [scope = "", projectId] = path.split("/projects/");
  const { data, matches } = useTaskSearch(scope, projectId, query);

  const orderedSpaces = useMemo(() => {
    if (!selectedSpace) return available;
    return [
      selectedSpace,
      ...available.filter((item) => item.id !== selectedSpace.id),
    ];
  }, [available, selectedSpace]);

  const spaceKey = orderedSpaces.map((item) => item.id).join(",");
  const allProjects = useRead(
    spaceKey ? "palette-projects:" + spaceKey : "",
    async (signal): Promise<SpaceProjectEntry[]> => {
      if (!orderedSpaces.length) return [];
      const settled = await Promise.allSettled(
        orderedSpaces.map(async (entrySpace) => ({
          space: entrySpace,
          items: await projects("/spaces/" + entrySpace.id, signal),
        })),
      );
      const entries: SpaceProjectEntry[] = [];
      for (const item of settled) {
        if (item.status !== "fulfilled") continue;
        for (const project of item.value.items) {
          entries.push({ space: item.value.space, project });
        }
      }
      return entries;
    },
  );

  const projectEntries = useMemo(() => {
    const entries =
      allProjects.state.status === "ready" ? allProjects.state.value : [];
    if (!projectId) return entries;
    return [...entries].sort((a, b) => {
      const aActive = a.project.id === projectId ? 0 : 1;
      const bActive = b.project.id === projectId ? 0 : 1;
      return aActive - bActive;
    });
  }, [allProjects.state, projectId]);

  const boardTargets = useMemo(
    () => projectEntries.slice(0, MAX_BOARD_PROJECTS),
    [projectEntries],
  );
  const boardTargetKey = boardTargets
    .map((entry) => entry.space.id + "/" + entry.project.id)
    .join(",");

  const allBoards = useRead(
    boardTargetKey ? "palette-boards:" + boardTargetKey : "",
    async (signal): Promise<ProjectBoardsEntry[]> => {
      if (!boardTargets.length) return [];
      const settled = await Promise.allSettled(
        boardTargets.map(async (entry) => ({
          space: entry.space,
          project: entry.project,
          boards: await boards(
            "/spaces/" + entry.space.id + "/projects/" + entry.project.id,
            signal,
          ),
        })),
      );
      const loaded: ProjectBoardsEntry[] = [];
      for (const item of settled) {
        if (item.status === "fulfilled") loaded.push(item.value);
      }
      return loaded;
    },
  );

  const commands = useMemo((): PaletteCommand[] => {
    const t = (ru: string, en: string) => translate(ru, en, undefined, locale);
    const items: PaletteCommand[] = [];
    const multiSpace = available.length > 1;
    const isDark = theme === "dark";

    if (boardContext?.canCreateTask) {
      items.push({
        id: "action:create-task",
        group: "actions",
        label: t("Создать задачу", "Create task"),
        detail: t("В текущем проекте", "In current project"),
        shortcut: "c",
        icon: "plus",
        keywords: "создать задачу новая задача добавить create new task add",
        onSelect: boardContext.openCreateTask,
        showWhenEmpty: true,
      });
    }

    if (boardContext?.boardId) {
      const currentBoardPath =
        boardContext.projectPath + "/boards/" + boardContext.boardId;
      const viewEntries: readonly {
        mode: TaskViewMode;
        label: string;
        icon: "board" | "list" | "calendar";
        keywords: string;
      }[] = [
        {
          mode: "board",
          label: t("Вид: Доска", "View: Board"),
          icon: "board",
          keywords: "вид доска канбан переключить view board kanban switch",
        },
        {
          mode: "list",
          label: t("Вид: Список", "View: List"),
          icon: "list",
          keywords: "вид список переключить view list switch",
        },
        {
          mode: "calendar",
          label: t("Вид: Календарь", "View: Calendar"),
          icon: "calendar",
          keywords: "вид календарь переключить view calendar switch",
        },
      ];
      for (const entry of viewEntries) {
        const isCurrent = boardContext.view === entry.mode;
        items.push({
          id: "action:view:" + entry.mode,
          group: "actions",
          label: entry.label,
          icon: entry.icon,
          href: currentBoardPath + "?view=" + entry.mode,
          keywords: entry.keywords,
          current: isCurrent,
          showWhenEmpty: !isCurrent,
        });
      }
    }

    items.push({
      id: "action:theme",
      group: "actions",
      label: isDark
        ? t("Светлая тема", "Light theme")
        : t("Тёмная тема", "Dark theme"),
      detail: t("Переключить оформление", "Toggle appearance"),
      icon: isDark ? "sun" : "moon",
      keywords:
        "тема тёмная темная светлая оформление переключить theme dark light mode appearance",
      onSelect: () => {
        toggleTheme();
      },
      showWhenEmpty: true,
    });

    if (boardContext?.openShortcutsHelp) {
      items.push({
        id: "action:shortcuts",
        group: "actions",
        label: t("Горячие клавиши", "Keyboard shortcuts"),
        shortcut: "?",
        icon: "code",
        keywords:
          "горячие клавиши шорткаты шпаргалка справка помощь keyboard shortcuts hotkeys help",
        onSelect: boardContext.openShortcutsHelp,
        showWhenEmpty: false,
      });
    }

    items.push(
      {
        id: "nav:inbox",
        group: "navigation",
        label: t("Входящие", "Inbox"),
        detail: "/inbox",
        icon: "inbox",
        href: "/inbox",
        keywords: "входящие уведомления inbox notifications",
        showWhenEmpty: true,
      },
      {
        id: "nav:connections",
        group: "navigation",
        label: t("Профиль и подключения", "Profile & connections"),
        detail: "/account/connections",
        icon: "person",
        href: "/account/connections",
        keywords:
          "профиль подключения аккаунт токены mcp profile connections account settings",
        showWhenEmpty: true,
      },
      {
        id: "nav:home",
        group: "navigation",
        label: t("Обзор", "Overview"),
        detail: "/home",
        icon: "home",
        href: "/home",
        keywords: "обзор главная home overview",
        showWhenEmpty: false,
      },
      {
        id: "nav:reminders",
        group: "navigation",
        label: t("Напоминания", "Reminders"),
        icon: "clock",
        href: "/home?section=reminders",
        keywords: "напоминания reminders",
        showWhenEmpty: false,
      },
    );

    if (isAdmin) {
      items.push({
        id: "nav:admin",
        group: "navigation",
        label: t("Администрирование", "Admin"),
        detail: "/admin",
        icon: "shield",
        href: "/admin",
        keywords:
          "админка администрирование пользователи аудит admin users access audit",
        showWhenEmpty: true,
      });
    }

    projectEntries.forEach(({ space: entrySpace, project }, index) => {
      const detailParts = [project.key];
      if (multiSpace) detailParts.push(entrySpace.name);
      if (project.archived_at) detailParts.push(t("Архив", "Archived"));
      items.push({
        id: "nav:project:" + entrySpace.id + ":" + project.id,
        group: "navigation",
        label: project.name,
        detail: detailParts.join(" · "),
        icon: "folder",
        image: project.avatar_url,
        href: projectEntryPath("/spaces/" + entrySpace.id, project.id),
        keywords: `${project.name} ${project.key} ${entrySpace.name} проект project`,
        showWhenEmpty: index < EMPTY_PROJECT_PREVIEW,
      });
    });

    const boardEntries =
      allBoards.state.status === "ready" ? allBoards.state.value : [];
    let shownBoards = 0;
    for (const {
      space: entrySpace,
      project,
      boards: projectBoards,
    } of boardEntries) {
      const isCurrentProject = project.id === projectId;
      for (const board of projectBoards) {
        const isCurrentBoard =
          isCurrentProject && boardContext?.boardId === board.id;
        const viewParam =
          isCurrentProject && boardContext?.view ? boardContext.view : "list";
        const showWhenEmpty =
          isCurrentProject &&
          !isCurrentBoard &&
          shownBoards < EMPTY_BOARD_PREVIEW;
        if (showWhenEmpty) shownBoards += 1;
        items.push({
          id: "nav:board:" + entrySpace.id + ":" + project.id + ":" + board.id,
          group: "navigation",
          label: board.name,
          detail: `${project.name} · ${t("Доска", "Board")}`,
          icon: "board",
          href: `/spaces/${entrySpace.id}/projects/${project.id}/boards/${board.id}?view=${viewParam}`,
          keywords: `${board.name} ${project.name} ${project.key} ${entrySpace.name} доска board`,
          current: isCurrentBoard,
          showWhenEmpty,
        });
      }
    }

    return items;
  }, [
    allBoards.state,
    available.length,
    boardContext,
    isAdmin,
    locale,
    projectEntries,
    projectId,
    theme,
  ]);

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
      commands={commands}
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
