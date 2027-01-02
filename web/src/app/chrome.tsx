import type { ReactNode } from "react";
import {
  projectEntryPath,
  managesSpace,
  projects,
  type Project,
  type Space,
} from "../features/spaces";
import { Result, useRead } from "../shared/read";
import { Avatar, Brand, Icon, IconButton, type IconName } from "../shared/ui";
import { LocaleSwitch, useTr, type Locale } from "../shared/i18n";

import { isMacPlatform } from "../shared/hotkeys";
import { Theme } from "../shared/theme";
function NavLink({
  icon,
  href,
  active,
  label,
  tourAnchor,
  children,
}: {
  icon: IconName;
  href: string;
  active?: boolean;
  label: string;
  tourAnchor?: string;
  children?: ReactNode;
}) {
  return (
    <a
      href={href}
      title={label}
      data-tour-anchor={tourAnchor}
      aria-current={active ? "page" : undefined}
    >
      <Icon name={icon} />
      <span className="nav-label">
        {label}
        {children}
      </span>
    </a>
  );
}
export function Sidebar({
  compact,
  avatarUrl,
  name,
  path,
  data,
  unread,
  activeId,
  activeProjectId,
  spaceProjects,
  collapse,
  openSearch,
  createSpace,
  createProject,
  projectRevisions,
  reminders,
  isAdmin,
}: {
  compact: boolean;
  name: string;
  avatarUrl: string | null;
  path: string;
  data: ReturnType<typeof useRead<Space[]>>;
  unread: ReactNode;
  activeId: string | undefined;
  activeProjectId: string | undefined;
  spaceProjects: ReturnType<typeof useRead<Project[]>>;
  collapse: () => void;
  openSearch: () => void;
  createSpace: () => void;
  createProject: (space: Space) => void;
  projectRevisions: Record<string, number>;
  reminders: boolean;
  isAdmin: boolean;
}) {
  const { tr } = useTr();
  return (
    <aside className="sidebar">
      <div className="brand-row">
        <a href="/home">
          <Brand />
        </a>
        <IconButton
          icon="panel"
          label={
            compact
              ? tr("Открыть навигацию", "Expand navigation")
              : tr("Свернуть навигацию", "Collapse navigation")
          }
          aria-expanded={!compact}
          onClick={collapse}
        />
      </div>
      <SearchTrigger open={openSearch} />
      <nav aria-label={tr("Личное", "Personal")}>
        <h2>{tr("Личное", "Personal")}</h2>
        <NavLink
          icon="home"
          href="/home"
          active={path === "/home" && !reminders}
          label={tr("Обзор", "Overview")}
        />
        <NavLink
          icon="inbox"
          href="/inbox"
          label={tr("Входящие", "Inbox")}
          tourAnchor="inbox"
          active={path === "/inbox"}
        >
          {unread}
        </NavLink>
        <NavLink
          icon="clock"
          href="/home?section=reminders"
          active={reminders}
          label={tr("Напоминания", "Reminders")}
        />
        {isAdmin && (
          <NavLink
            icon="shield"
            href="/admin"
            active={path === "/admin" || path.startsWith("/admin/")}
            label={tr("Администрирование", "Admin")}
          />
        )}
      </nav>
      <nav className="space-nav" aria-label={tr("Пространства", "Spaces")}>
        <h2>
          <span>{tr("Пространства", "Spaces")}</span>
          <IconButton
            icon="plus"
            label={tr("Создать пространство", "Create space")}
            data-tour-anchor="spaces"
            aria-haspopup="dialog"
            onClick={createSpace}
          />
        </h2>
        {
          <Result
            data={data}
            compactLabel={compact ? tr("Пространства", "Spaces") : undefined}
          >
            {(items) =>
              items.map((space) => {
                const route = "/spaces/" + space.id;
                return (
                  <div key={space.id}>
                    <div className="space-nav-row">
                      <a
                        className="space-link"
                        href={route}
                        title={space.name}
                        aria-current={
                          activeId === space.id && !activeProjectId
                            ? path === route || path === route + "/"
                              ? "page"
                              : "location"
                            : undefined
                        }
                      >
                        <span aria-hidden="true" className="initial">
                          {space.avatar_url ? (
                            <img alt="" src={space.avatar_url} />
                          ) : (
                            space.name.slice(0, 1)
                          )}
                        </span>
                        <span className="nav-name">{space.name}</span>
                      </a>
                      {managesSpace(space) && (
                        <IconButton
                          icon="plus"
                          size={14}
                          label={tr(
                            "Создать проект в пространстве «{name}»",
                            'Create project in space "{name}"',
                            { name: space.name },
                          )}
                          aria-haspopup="dialog"
                          onClick={() => createProject(space)}
                        />
                      )}
                    </div>
                    {activeId === space.id ? (
                      <ProjectLinks
                        compact={compact}
                        data={spaceProjects}
                        space={space}
                        activeId={activeProjectId}
                        boardHref={
                          path.includes("/boards/")
                            ? path + location.search
                            : undefined
                        }
                      />
                    ) : (
                      <SpaceProjects
                        compact={compact}
                        space={space}
                        revision={projectRevisions[space.id] ?? 0}
                      />
                    )}
                  </div>
                );
              })
            }
          </Result>
        }
      </nav>
      <div className="side-bottom">
        <a
          className="account-link"
          href="/account/connections"
          data-tour-anchor="guide"
          aria-label={name + " · " + tr("Профиль", "Profile")}
          title={name + " · " + tr("Профиль", "Profile")}
          aria-current={path === "/account/connections" ? "page" : undefined}
        >
          <Avatar name={name} src={avatarUrl} />
          <b>{name}</b>
          <Icon name="settings" size={14} />
        </a>
      </div>
    </aside>
  );
}
function SpaceProjects({
  compact,
  space,
  revision,
}: {
  compact: boolean;
  space: Space;
  revision: number;
}) {
  const data = useRead(
    space.id,
    (signal) => projects("/spaces/" + space.id, signal),
    true,
    revision,
  );
  return <ProjectLinks space={space} data={data} compact={compact} />;
}
function ProjectLinks({
  compact,
  data,
  space,
  activeId,
  boardHref,
}: {
  compact: boolean;
  data: ReturnType<typeof useRead<Project[]>>;
  space: Space;
  activeId?: string | undefined;
  boardHref?: string | undefined;
}) {
  const { tr } = useTr();
  return (
    <Result
      data={data}
      compactLabel={
        compact
          ? tr("Проекты пространства «{name}»", 'Projects in space "{name}"', {
              name: space.name,
            })
          : undefined
      }
    >
      {(items) =>
        items.length > 0 && (
          <ul
            className="nav-projects"
            aria-label={tr(
              "Проекты пространства {name}",
              "Projects in space {name}",
              { name: space.name },
            )}
          >
            {items.map((project) => {
              const current = project.id === activeId;
              const href = projectEntryPath("/spaces/" + space.id, project.id);
              return (
                <li key={project.id}>
                  <a
                    href={current && boardHref ? boardHref : href}
                    aria-current={current ? "location" : undefined}
                    title={project.name + " · " + project.key}
                  >
                    {project.avatar_url ? (
                      <img
                        src={project.avatar_url}
                        alt=""
                        loading="lazy"
                        referrerPolicy="no-referrer"
                      />
                    ) : (
                      <Icon name="folder" size={15} />
                    )}
                    <span className="nav-name">{project.name}</span>
                    {project.archived_at && (
                      <small>{tr("Архив", "Archived")}</small>
                    )}
                  </a>
                </li>
              );
            })}
          </ul>
        )
      }
    </Result>
  );
}
function SearchTrigger({ open }: { open: () => void }) {
  const { tr } = useTr();
  const label = tr("Поиск и команды", "Search & commands");
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className="search-box"
      data-tour-anchor="search"
      onClick={open}
    >
      <Icon name="search" />
      <span>{tr("Поиск…", "Search…")}</span>
      <kbd>{isMacPlatform() ? "⌘ K" : "Ctrl K"}</kbd>
    </button>
  );
}
export function Topbar({
  space,
  spaceId,
  label,
  onLocaleChange,
}: {
  space: Space | undefined;
  spaceId: string | undefined;
  label: string;
  onLocaleChange?: (next: Locale) => void;
}) {
  const { tr } = useTr();
  return (
    <header className="topbar">
      <div className="crumbs">
        <Icon name={spaceId ? "space" : "home"} />
        <a href={spaceId ? "/spaces/" + spaceId : "/home"}>
          {space?.name ??
            (spaceId ? tr("Пространство", "Space") : tr("Личное", "Personal"))}
        </a>
        <span>/</span>
        <strong>{label}</strong>
      </div>
      <div className="top-actions">
        <LocaleSwitch onChange={onLocaleChange} />
        <Theme />
      </div>
    </header>
  );
}
