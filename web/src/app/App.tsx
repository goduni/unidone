import { syncPush } from "../shared/browser-push";
import { applyBoardColumns } from "../shared/column-templates";
import { ResourceLink } from "../shared/controls";
import { useLocale, useTr, type Locale } from "../shared/i18n";
import { saveAccountLocale } from "../shared/profile";
import { Dialog, Feedback, Icon, type IconName } from "../shared/ui";
import {
  lazy,
  Suspense,
  useState,
  useEffect,
  useCallback,
  useMemo,
  useRef,
} from "react";
import { isCommandPaletteShortcut } from "../shared/hotkeys";
import {
  Home,
  Inbox,
  ReminderPanel,
  UnreadBadge,
  TaskNotifications,
  TeamPreferences,
} from "../features/inbox";
import {
  AdminSection,
  AnnouncementBar,
  type AdminTab,
} from "../features/admin";
import {
  AcceptInviteDialog,
  Connections,
  Invites,
  InviteDialog,
  NotificationChannels,
  SpaceInvites,
  type FixedInviteSpace,
} from "../features/connections";
import { Session } from "../features/session";
import {
  CreateSpaceDialog,
  CreateProjectDialog,
  ProjectSettings,
  ProjectIdentity,
  ProjectLabels,
  BoardSettings,
  ColumnSettingsDialog,
  NewBoard,
  NewBoardDialog,
  Members,
  ProjectMemberProfile,
  SpaceOverview,
  addColumn,
  spaces,
  projects,
  boards,
  projectContext,
  projectEntryPath,
  managesSpace,
  type Space,
  moveColumn,
  setColumn,
} from "../features/spaces";
import {
  BoardTasks,
  CreateTask,
  TaskDetails,
  ProjectSearch,
  boardReturnHref,
  type TaskViewMode,
} from "../features/tasks";
import { useRead, Result } from "../shared/read";
import { useLiveEvents } from "../shared/events";
import { useLocation, navigate } from "./navigation";
import { Sidebar, Topbar } from "./chrome";
import { WorkspaceTour } from "./workspace-tour";
import { clearWelcomeResume, readWelcomeResume } from "./welcome-resume";
import {
  ReminderTaskPicker,
  SpaceSearchPage,
  WorkspaceSearch,
  type PaletteBoardContext,
} from "./task-search";
import "./style.css";
import "./workspace.css";
const Welcome = lazy(() => import("./welcome"));
const loadLanding = () => import("./landing");
const Landing = lazy(loadLanding);
const ConnectionGuide = lazy(() => import("./mcp-guide"));
const compactNavigation =
  "(max-width: 760px), (pointer: coarse) and (max-height: 500px) and (max-width: 980px)";
if (typeof location !== "undefined" && location.pathname === "/") {
  void loadLanding();
}
export function App() {
  const locale = useLocale();
  useEffect(() => {
    document.title =
      locale === "en"
        ? "Unidone · Tasks without chat chaos"
        : "Unidone · Задачи без хаоса в чатах";
  }, [locale]);
  return (
    <Session
      landing={(openAuth) => (
        <Suspense fallback={null}>
          <Landing onAuth={openAuth} signedIn={false} />
        </Suspense>
      )}
    >
      {(user, changed) => (
        <Workspace
          key={user.id}
          login={user.login}
          changed={changed}
          name={user.name}
          email={user.email}
          avatarUrl={user.avatar_url}
          actorId={user.id}
          isAdmin={user.is_admin}
        />
      )}
    </Session>
  );
}
function Workspace({
  login,
  changed,
  name,
  email,
  avatarUrl,
  actorId,
  isAdmin,
}: {
  login: string;
  changed: () => void;
  name: string;
  email: string | null;
  avatarUrl: string | null;
  actorId: string;
  isAdmin: boolean;
}) {
  const { tr } = useTr();
  const handleLocaleChange = useCallback(
    (next: Locale) => {
      void saveAccountLocale(actorId, next)
        .then(changed)
        .catch(() => {
          /* saveAccountLocale already restores the previous locale on failure. */
        });
    },
    [actorId, changed],
  );
  const url = useLocation();
  useEffect(() => {
    void syncPush(actorId).catch(() => {
      /* The profile shows registration errors and lets the user retry. */
    });
  }, [actorId]);
  const [badgeRevision, refreshBadge] = useState(0);
  const [announcementRevision, bumpAnnouncement] = useState(0);
  const path = url.pathname;
  const data = useRead("spaces", spaces, true);
  useLiveEvents((event) => event.scope === "space", data.reload);
  const match =
    /^\/spaces\/([\w-]+)(?:\/projects\/([\w-]+)(?:\/(boards|tasks|search|members)(?:\/([\w-]+))?)?|\/(search))?\/?$/.exec(
      path,
    );
  const spaceId = match?.[1]?.toLowerCase(),
    projectId = match?.[2]?.toLowerCase(),
    section = match?.[3] ?? match?.[5],
    itemId = match?.[4]?.toLowerCase(),
    boardId = section === "boards" ? itemId : undefined;
  const spacePath = "/spaces/" + spaceId;
  const [collapsed, setCollapsed] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [mobile, setMobile] = useState(
    () => matchMedia(compactNavigation).matches,
  );
  useEffect(() => {
    const media = matchMedia(compactNavigation);
    const resize = () => {
      setMobile(media.matches);
      setMobileOpen(false);
    };
    media.addEventListener("change", resize);
    resize();
    return () => media.removeEventListener("change", resize);
  }, []);
  const compact = mobile ? !mobileOpen : collapsed;
  const [searchOpen, setSearchOpen] = useState(false);
  const [paletteProject, setPaletteProject] = useState<{
    projectPath: string;
    boardId: string | undefined;
    view: TaskViewMode;
    canCreateTask: boolean;
  } | null>(null);
  const paletteHandlersRef = useRef<{
    openCreateTask?: (() => void) | undefined;
    openShortcutsHelp?: (() => void) | undefined;
  }>({});
  const [tourOpen, setTourOpen] = useState(false);
  const [, setWelcomeResumeTick] = useState(0);
  const welcomeResume = path === "/welcome" ? null : readWelcomeResume(actorId);
  const dismissWelcomeResume = () => {
    clearWelcomeResume();
    setWelcomeResumeTick((v) => v + 1);
  };
  const [assistant, setAssistant] = useState<string | null>(null);
  const openAssistant = () => {
    setTourOpen(false);
    setAssistant("manual");
  };
  const closeTour = useCallback(() => setTourOpen(false), []);
  const [creatingSpace, setCreatingSpace] = useState(false);
  const [spaceInviteDialog, setSpaceInviteDialog] =
    useState<FixedInviteSpace | null>(null);
  const [inviteRefresh, setInviteRefresh] = useState(0);
  const [pendingInvite, setPendingInvite] = useState(() =>
    typeof location === "undefined"
      ? ""
      : (new URLSearchParams(location.search).get("invite")?.trim() ?? ""),
  );
  const [projectDialog, setProjectDialog] = useState<{
    space: Space;
    listing: Space[] | null;
  } | null>(null);
  const [projectRevisions, setProjectRevisions] = useState<
    Record<string, number>
  >({});
  const openSearch = () => {
    setMobileOpen(false);
    setSearchOpen(true);
  };
  useEffect(() => {
    const onNavigate = () => {
      const destination = new URL(location.href);
      const startTour = destination.searchParams.get("tour") === "1";
      const connect = destination.searchParams.get("connect") === "mcp";
      const inviteParam = destination.searchParams.get("invite")?.trim() ?? "";
      const legacy =
        destination.pathname === "/welcome" &&
        destination.searchParams.get("step") === "mcp";
      if (inviteParam) {
        setPendingInvite(inviteParam);
        destination.searchParams.delete("invite");
        history.replaceState(history.state, "", destination);
      }
      setAssistant(
        connect || legacy
          ? (destination.searchParams.get("client") ?? "manual")
          : null,
      );
      if (startTour || connect) {
        destination.searchParams.delete("tour");
        if (connect) {
          destination.searchParams.delete("connect");
          destination.searchParams.delete("client");
        }
        history.replaceState(history.state, "", destination);
      }
      setTourOpen(startTour && !connect && !legacy);
      setSearchOpen(false);
      setCreatingSpace(false);
      setProjectDialog(null);
    };
    const shortcut = (e: KeyboardEvent) => {
      if (!isCommandPaletteShortcut(e)) return;
      if (document.querySelector('dialog[open]:not([data-layout="search"])'))
        return;
      e.preventDefault();
      setTourOpen(false);
      setMobileOpen(false);
      setSearchOpen((v) => !v);
    };
    // Consume the one-time link before the router reads the new location.
    window.addEventListener("popstate", onNavigate, true);
    window.addEventListener("keydown", shortcut);
    const query = new URLSearchParams(location.search);
    if (
      query.get("tour") === "1" ||
      query.get("connect") === "mcp" ||
      Boolean(query.get("invite")?.trim()) ||
      (location.pathname === "/welcome" && query.get("step") === "mcp")
    )
      window.dispatchEvent(new PopStateEvent("popstate"));
    return () => {
      window.removeEventListener("popstate", onNavigate, true);
      window.removeEventListener("keydown", shortcut);
    };
  }, []);
  const reminders =
    path === "/home" && url.searchParams.get("section") === "reminders";
  const toggle = () => {
    if (mobile) setMobileOpen((v) => !v);
    else setCollapsed((v) => !v);
  };
  useEffect(() => {
    if (!mobileOpen) return;
    const close = () => setMobileOpen(false),
      escape = (e: KeyboardEvent) => {
        if (e.key === "Escape" && !document.querySelector("dialog[open]"))
          close();
      };
    document
      .querySelector<HTMLButtonElement>(".sidebar .brand-row button")
      ?.focus();
    window.addEventListener("popstate", close);
    window.addEventListener("keydown", escape);
    return () => {
      window.removeEventListener("popstate", close);
      window.removeEventListener("keydown", escape);
      document
        .querySelector<HTMLButtonElement>(".sidebar .brand-row button")
        ?.focus();
    };
  }, [mobileOpen]);
  const items = data.state.status === "ready" ? data.state.value : null;
  const space = items?.find((s) => s.id === spaceId);
  const spaceMissing =
    data.state.status === "ready" && !data.refreshing && !space;
  const refreshProjects = (id: string) =>
    setProjectRevisions((versions) => ({
      ...versions,
      [id]: (versions[id] ?? 0) + 1,
    }));
  const createProject = (space: Space) =>
    setProjectDialog({ space, listing: items });
  const creatingProject = projectDialog?.space;
  if (
    projectDialog &&
    items &&
    !data.refreshing &&
    items !== projectDialog.listing
  ) {
    const updated = items.find(
      (item) => item.id === projectDialog.space.id && managesSpace(item),
    );
    setProjectDialog(updated ? { space: updated, listing: items } : null);
  }
  const spaceProjects = useRead(
    spaceId ? spaceId + (projectId ? "/projects" : "") : "",
    (signal) => (spaceId ? projects(spacePath, signal) : Promise.resolve([])),
    true,
    spaceId ? projectRevisions[spaceId] : 0,
  );
  const projectPath = projectId ? spacePath + "/projects/" + projectId : "";
  const openCreateFromPalette = useCallback(() => {
    paletteHandlersRef.current.openCreateTask?.();
  }, []);
  const openShortcutsFromPalette = useCallback(() => {
    paletteHandlersRef.current.openShortcutsHelp?.();
  }, []);
  const registerPaletteHandlers = useCallback(
    (handlers: {
      openCreateTask?: (() => void) | undefined;
      openShortcutsHelp?: (() => void) | undefined;
    }) => {
      paletteHandlersRef.current = handlers;
    },
    [],
  );
  const paletteBoardContext = useMemo<PaletteBoardContext | null>(() => {
    if (!paletteProject || paletteProject.projectPath !== projectPath) {
      return null;
    }
    return {
      ...paletteProject,
      openCreateTask: openCreateFromPalette,
      openShortcutsHelp: paletteProject.boardId
        ? openShortcutsFromPalette
        : undefined,
    };
  }, [
    openCreateFromPalette,
    openShortcutsFromPalette,
    paletteProject,
    projectPath,
  ]);
  if (
    path === "/" ||
    path === "/login" ||
    path === "/register" ||
    path === "/spaces" ||
    path === "/spaces/"
  )
    return <Redirect path="/home" />;
  const adminTab: AdminTab | null =
    path === "/admin" || path === "/admin/"
      ? "overview"
      : path === "/admin/users" || path === "/admin/users/"
        ? "users"
        : path === "/admin/access" || path === "/admin/access/"
          ? "access"
          : path === "/admin/audit" || path === "/admin/audit/"
            ? "audit"
            : null;
  const label = boardId
    ? tr("Задачи", "Tasks")
    : section === "members"
      ? tr("Профиль участника", "Member profile")
      : section === "tasks"
        ? tr("Карточка задачи", "Task details")
        : section === "search"
          ? tr("Поиск задач", "Search tasks")
          : projectId
            ? tr("Проект", "Project")
            : spaceId
              ? tr("Обзор пространства", "Space overview")
              : adminTab
                ? tr("Администрирование", "Admin")
                : reminders
                  ? tr("Напоминания", "Reminders")
                  : path === "/home"
                    ? tr("Обзор", "Overview")
                    : path === "/inbox"
                      ? tr("Входящие", "Inbox")
                      : path === "/welcome"
                        ? tr("Первые шаги", "Getting started")
                        : path === "/account/connections"
                          ? tr("Профиль", "Profile")
                          : tr("Страница недоступна", "Page unavailable");
  return (
    <div
      className={
        "shell" +
        (compact ? " collapsed" : "") +
        (mobileOpen ? " mobile-open" : "")
      }
    >
      <Sidebar
        compact={compact}
        avatarUrl={avatarUrl}
        name={name}
        path={path}
        data={data}
        unread={<UnreadBadge version={path + ":" + badgeRevision} />}
        activeId={spaceId}
        activeProjectId={projectId}
        spaceProjects={spaceProjects}
        openSearch={openSearch}
        createSpace={() => setCreatingSpace(true)}
        createProject={createProject}
        projectRevisions={projectRevisions}
        reminders={reminders}
        isAdmin={isAdmin}
        collapse={toggle}
      />
      {mobileOpen && (
        <button
          className="nav-scrim"
          aria-label={tr("Закрыть навигацию", "Close navigation")}
          onClick={() => setMobileOpen(false)}
        />
      )}
      <div className="page" inert={mobileOpen}>
        <Topbar
          key={`topbar:${url.pathname}${url.search}`}
          space={space}
          spaceId={spaceId}
          label={label}
          onLocaleChange={handleLocaleChange}
        />
        <AnnouncementBar revision={announcementRevision} />
        {welcomeResume && path !== "/welcome" && (
          <aside
            className="guide-resume-bar"
            aria-label={tr("Продолжить знакомство", "Continue onboarding")}
          >
            <span className="guide-resume-copy">
              <Icon name="check" size={14} />
              <span>
                {welcomeResume.includes("step=api")
                  ? tr(
                      "Знакомство почти завершено. Вернитесь к последнему шагу про REST API.",
                      "Onboarding is almost complete. Return to the final REST API step.",
                    )
                  : tr(
                      "Первая задача создана. Вернитесь к знакомству, чтобы настроить MCP и REST API.",
                      "Your first task is created. Return to onboarding to set up MCP and REST API.",
                    )}
              </span>
            </span>
            <div className="guide-resume-actions">
              <a className="guide-resume-cta" href={welcomeResume}>
                {tr("Продолжить знакомство", "Continue onboarding")}{" "}
                <Icon name="arrow" size={14} />
              </a>
              <button
                type="button"
                className="guide-resume-dismiss"
                aria-label={tr(
                  "Скрыть панель знакомства",
                  "Dismiss onboarding bar",
                )}
                onClick={dismissWelcomeResume}
              >
                <Icon name="close" size={14} />
              </button>
            </div>
          </aside>
        )}
        <main key={projectId ?? spaceId ?? (adminTab ? "admin" : path)}>
          {adminTab ? (
            <AdminSection
              accountId={actorId}
              isAdmin={isAdmin}
              tab={adminTab}
              invitesSlot={<Invites account={actorId} />}
              onBannerChanged={() => bumpAnnouncement((v) => v + 1)}
            />
          ) : path === "/account/connections" ? (
            <Connections
              openAssistant={openAssistant}
              account={actorId}
              name={name}
              login={login}
              email={email}
              avatarUrl={avatarUrl}
              changed={changed}
            />
          ) : path === "/welcome" ? (
            <Suspense
              fallback={
                <output>
                  {tr("Открываем первые шаги…", "Opening getting started…")}
                </output>
              }
            >
              <Welcome
                accountId={actorId}
                openAssistant={openAssistant}
                url={url}
                spaces={data}
                refreshProjects={refreshProjects}
              />
            </Suspense>
          ) : reminders ? (
            <ReminderPanel
              chooseTask={(select) => (
                <Result data={data}>
                  {(available) => (
                    <ReminderTaskPicker spaces={available} select={select} />
                  )}
                </Result>
              )}
            />
          ) : path === "/home" ? (
            <Home
              openAssistant={openAssistant}
              spaces={data}
              openSearch={openSearch}
              createSpace={() => setCreatingSpace(true)}
              refreshed={() => refreshBadge((v) => v + 1)}
            />
          ) : path === "/inbox" ? (
            <Inbox
              refreshed={() => refreshBadge((v) => v + 1)}
              key={url.search}
              unread={url.searchParams.get("unread") === "1"}
            />
          ) : !spaceId || spaceMissing ? (
            <p role="alert">
              {tr("Страница недоступна.", "Page unavailable.")}{" "}
              <a href="/home">{tr("В личный обзор", "Back to overview")}</a>
            </p>
          ) : !projectId && section === "search" ? (
            <SpaceSearchPage
              key={url.search}
              path={spacePath}
              initialQuery={url.searchParams.get("q") ?? ""}
            />
          ) : !projectId ? (
            <SpaceOverview
              linkedProjectId={url.searchParams.get("project")}
              renderLinkedProject={(id) => {
                const params = new URLSearchParams({ open: "first" });
                const board = url.searchParams.get("board");
                if (board) params.set("board", board);
                return (
                  <Redirect
                    path={spacePath + "/projects/" + id + "?" + params}
                  />
                );
              }}
              teamSettings={<TeamPreferences spaceId={spaceId} />}
              onInviteNew={(targetSpace, targetProjects, draft) => {
                if (
                  targetSpace.role !== "owner" &&
                  targetSpace.role !== "administrator"
                )
                  return;
                setSpaceInviteDialog({
                  id: targetSpace.id,
                  name: targetSpace.name,
                  role: targetSpace.role,
                  projects: targetProjects.filter(
                    (p) => !p.archived_at && p.role === "administrator",
                  ),
                  initialRole: draft.role,
                  initialProjects: draft.projects,
                });
              }}
              spaceExtras={(targetSpace, targetProjects) =>
                targetSpace.role === "owner" ||
                targetSpace.role === "administrator" ? (
                  <>
                    <SpaceInvites
                      account={actorId}
                      refreshKey={inviteRefresh}
                      space={{
                        id: targetSpace.id,
                        name: targetSpace.name,
                        role: targetSpace.role,
                        projects: targetProjects.filter(
                          (p) => !p.archived_at && p.role === "administrator",
                        ),
                      }}
                    />
                    <NotificationChannels
                      account={actorId}
                      spaceId={targetSpace.id}
                    />
                  </>
                ) : null
              }
              path={spacePath}
              actorId={actorId}
              spaceProjects={spaceProjects}
              reloadSpaces={data.reload}
              deleted={() => navigate("/home")}
              createProject={createProject}
            />
          ) : (
            <ProjectPage
              projectsChanged={spaceProjects.reload}
              spaceId={spaceId}
              path={spacePath + "/projects/" + projectId}
              boardId={boardId}
              actorId={actorId}
              section={section}
              itemId={itemId}
              view={
                url.searchParams.get("view") === "board"
                  ? "board"
                  : url.searchParams.get("view") === "calendar"
                    ? "calendar"
                    : "list"
              }
              onPaletteContext={setPaletteProject}
              registerPaletteHandlers={registerPaletteHandlers}
            />
          )}
        </main>
      </div>
      {tourOpen && (
        <WorkspaceTour close={closeTour} openAssistant={openAssistant} />
      )}
      {assistant !== null && (
        <Dialog
          variant="mcp"
          title={tr("Подключение по MCP", "Connect via MCP")}
          close={() => setAssistant(null)}
        >
          <Suspense
            fallback={
              <output>
                {tr("Загружаем инструкции…", "Loading instructions…")}
              </output>
            }
          >
            <ConnectionGuide initial={assistant} />
          </Suspense>
        </Dialog>
      )}
      {searchOpen && (
        <WorkspaceSearch
          spaces={data}
          space={space}
          projectPath={projectPath}
          isAdmin={isAdmin}
          boardContext={paletteBoardContext}
          close={() => setSearchOpen(false)}
        />
      )}
      {creatingSpace && (
        <CreateSpaceDialog
          close={() => setCreatingSpace(false)}
          reload={data.reload}
          open={(id) => navigate("/spaces/" + id)}
        />
      )}
      {creatingProject && (
        <CreateProjectDialog
          space={creatingProject}
          close={() => setProjectDialog(null)}
          reload={() => refreshProjects(creatingProject.id)}
          open={(id) =>
            navigate(projectEntryPath("/spaces/" + creatingProject.id, id))
          }
        />
      )}
      {spaceInviteDialog && (
        <InviteDialog
          account={actorId}
          fixedSpace={spaceInviteDialog}
          reload={() => setInviteRefresh((v) => v + 1)}
          close={() => setSpaceInviteDialog(null)}
        />
      )}
      {pendingInvite && (
        <AcceptInviteDialog
          code={pendingInvite}
          close={() => setPendingInvite("")}
          accepted={(result) => {
            setPendingInvite("");
            data.reload();
            refreshProjects(result.space_id);
            navigate("/spaces/" + result.space_id);
          }}
        />
      )}
    </div>
  );
}
function Links({
  items,
  path,
  empty,
  icon,
  suffix = "",
}: {
  items: { id: string; name: string }[];
  path: string;
  empty: string;
  icon: IconName;
  suffix?: string;
}) {
  return items.length ? (
    <ul className="resource-list">
      {items.map((i) => (
        <li key={i.id}>
          <ResourceLink href={path + "/" + i.id + suffix} icon={icon}>
            {i.name}
          </ResourceLink>
        </li>
      ))}
    </ul>
  ) : (
    <Feedback kind="empty">{empty}</Feedback>
  );
}
function Redirect({ path }: { path: string }) {
  const { tr } = useTr();
  useEffect(() => {
    history.replaceState(null, "", path);
    window.dispatchEvent(new PopStateEvent("popstate"));
  }, [path]);
  return <output>{tr("Переход…", "Redirecting…")}</output>;
}
function ProjectPage({
  projectsChanged,
  spaceId,
  path,
  boardId,
  section,
  actorId,
  itemId,
  view,
  onPaletteContext,
  registerPaletteHandlers,
}: {
  projectsChanged: () => void;
  path: string;
  spaceId: string;
  boardId: string | undefined;
  section: string | undefined;
  actorId: string;
  itemId: string | undefined;
  view: TaskViewMode;
  onPaletteContext: (
    context: {
      projectPath: string;
      boardId: string | undefined;
      view: TaskViewMode;
      canCreateTask: boolean;
    } | null,
  ) => void;
  registerPaletteHandlers: (handlers: {
    openCreateTask?: (() => void) | undefined;
    openShortcutsHelp?: (() => void) | undefined;
  }) => void;
}) {
  const { tr } = useTr();
  const params = new URLSearchParams(location.search);
  const linkedBoard = params.get("board");
  const [creatingBoard, setCreatingBoard] = useState(false);
  const [paletteCreateOpen, setPaletteCreateOpen] = useState(false);
  const data = useRead(
    path,
    async (s) => {
      const [project, items] = await Promise.all([
        projectContext(path, s),
        boards(path, s),
      ]);
      return { project, items };
    },
    true,
  );
  const ready = data.state.status === "ready" ? data.state.value : null;
  const projectWritable = Boolean(
    ready && !ready.project.archived_at && ready.project.role !== "observer",
  );
  const activeBoard = boardId
    ? ready?.items.find((item) => item.id === boardId)
    : undefined;
  const fallbackBoard = ready?.items.find((item) => item.columns.length > 0);
  const canCreateTask = Boolean(
    projectWritable &&
    (boardId ? activeBoard && activeBoard.columns.length > 0 : fallbackBoard),
  );
  useEffect(() => {
    onPaletteContext({
      projectPath: path,
      boardId,
      view,
      canCreateTask,
    });
    return () => onPaletteContext(null);
  }, [boardId, canCreateTask, onPaletteContext, path, view]);
  useEffect(() => {
    if (boardId) return;
    registerPaletteHandlers({
      openCreateTask:
        canCreateTask && fallbackBoard
          ? () => setPaletteCreateOpen(true)
          : undefined,
    });
    return () => registerPaletteHandlers({});
  }, [boardId, canCreateTask, fallbackBoard, registerPaletteHandlers]);
  const canManageBoards =
    data.state.status === "ready" &&
    !data.state.value.project.archived_at &&
    data.state.value.project.role === "administrator";
  const dialogContext = `${path}|${boardId ?? ""}|${section ?? ""}|${String(canManageBoards)}`;
  const [previousDialogContext, setPreviousDialogContext] =
    useState(dialogContext);
  if (previousDialogContext !== dialogContext) {
    setPreviousDialogContext(dialogContext);
    if (creatingBoard) setCreatingBoard(false);
    if (paletteCreateOpen) setPaletteCreateOpen(false);
  }
  const refreshProject = () => {
    data.reload();
    projectsChanged();
  };
  return (
    <Result data={data}>
      {({ project, items }) => {
        const boardPath = path + "/boards/" + (boardId ?? "");
        const paletteCreateDialog =
          !boardId && paletteCreateOpen && canCreateTask && fallbackBoard ? (
            <CreateTask
              project={path}
              board={fallbackBoard.id}
              column={undefined}
              close={() => setPaletteCreateOpen(false)}
              reload={data.reload}
              created={(taskId) => navigate(path + "/tasks/" + taskId)}
            />
          ) : null;
        return section === "members" && itemId ? (
          <>
            <ProjectMemberProfile
              project={path}
              projectName={project.name}
              userId={itemId}
            />
            {paletteCreateDialog}
          </>
        ) : section === "search" ? (
          <>
            <ProjectSearch
              key={location.search}
              project={path}
              initialQuery={params.get("q") ?? ""}
            />
            {paletteCreateDialog}
          </>
        ) : section === "tasks" && itemId ? (
          <>
            <TaskDetails
              extras={(item) => (
                <TaskNotifications spaceId={spaceId} taskKey={item.reference} />
              )}
              key={itemId}
              project={path}
              id={itemId}
              writable={!project.archived_at && project.role !== "observer"}
              removed={(id) => navigate(boardReturnHref(path, id))}
            />
            {paletteCreateDialog}
          </>
        ) : !boardId && params.get("open") === "first" && items[0] ? (
          <Redirect
            path={
              path +
              "/boards/" +
              (items.find((b) => b.id === linkedBoard) ?? items[0]).id +
              "?view=list"
            }
          />
        ) : boardId ? (
          <>
            <BoardTasks
              key={boardId}
              boards={items}
              registerPaletteHandlers={registerPaletteHandlers}
              chooseBoard={(next) =>
                navigate(path + "/boards/" + next + "?view=" + view)
              }
              createBoard={
                canManageBoards ? () => setCreatingBoard(true) : undefined
              }
              projectName={project.name}
              projectAdmin={project.role === "administrator"}
              projectKey={project.key}
              projectAvatar={project.avatar_url}
              project={path}
              id={boardId}
              view={view}
              writable={!project.archived_at && project.role !== "observer"}
              columnActions={
                canManageBoards
                  ? {
                      create: async (name, isComplete) => {
                        const id = await addColumn(boardPath, name, isComplete);
                        data.reload();
                        return id;
                      },
                      applyBatch: async (columns) => {
                        await applyBoardColumns(boardPath, columns);
                        data.reload();
                      },
                      rename: async (column, name) => {
                        await setColumn(boardPath, column, {
                          name,
                        });
                        data.reload();
                      },
                      move: async (column, position) => {
                        await moveColumn(boardPath, column, position);
                        data.reload();
                      },
                    }
                  : undefined
              }
              renderColumnSettings={(columnId, board, reload, close) =>
                canManageBoards ? (
                  <ColumnSettingsDialog
                    key={columnId}
                    board={board}
                    columnId={columnId}
                    path={boardPath}
                    reload={() => {
                      reload();
                      data.reload();
                    }}
                    close={close}
                  />
                ) : null
              }
              renderBoardSettings={(board, reload, selector) => {
                const refreshBoard = () => {
                  reload();
                  data.reload();
                };
                return canManageBoards ? (
                  <BoardSettings
                    board={board}
                    path={boardPath}
                    reload={refreshBoard}
                    deleted={() => navigate(path)}
                  >
                    {selector}
                  </BoardSettings>
                ) : (
                  selector
                );
              }}
            />
            {canManageBoards && creatingBoard && (
              <NewBoardDialog
                path={path}
                close={() => setCreatingBoard(false)}
                reload={data.reload}
                created={(newBoardId) =>
                  navigate(path + "/boards/" + newBoardId + "?view=" + view)
                }
              />
            )}
          </>
        ) : (
          <div className="directory-page project-management" key={path}>
            <header className="project-heading">
              <ProjectIdentity
                project={project}
                path={path}
                reload={refreshProject}
              />
              <ProjectSettings
                path={path}
                project={project}
                reload={refreshProject}
                deleted={() => navigate("/spaces/" + spaceId)}
              />
            </header>
            <div className="project-layout">
              <section>
                <div className="section-title">
                  <h2>{tr("Доски", "Boards")}</h2>
                  <small>{items.length}</small>
                  {canManageBoards && (
                    <NewBoard path={path} reload={data.reload} />
                  )}
                </div>
                <Links
                  items={items}
                  path={path + "/boards"}
                  icon="board"
                  suffix="?view=list"
                  empty={tr("Пока нет досок.", "No boards yet.")}
                />
                <ProjectLabels
                  path={path}
                  writable={!project.archived_at && project.role !== "observer"}
                />
              </section>
              <section>
                <Members
                  path={path}
                  spacePath={path.split("/projects/")[0]!}
                  level="project"
                  actorId={actorId}
                  role={project.role}
                  archived={Boolean(project.archived_at)}
                  selfChanged={refreshProject}
                />
                {project.role === "administrator" && (
                  <>
                    <TeamPreferences
                      spaceId={spaceId}
                      projectKey={project.key}
                    />
                    <NotificationChannels
                      account={actorId}
                      spaceId={spaceId}
                      projectId={project.id}
                    />
                  </>
                )}
              </section>
            </div>
            {paletteCreateDialog}
          </div>
        );
      }}
    </Result>
  );
}
