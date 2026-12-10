import { useState, type ReactNode } from "react";
import { ResourceLink, SearchField } from "../../shared/controls";
import { write } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { InlineField } from "../../shared/inline-field";
import { Result, useRead } from "../../shared/read";
import { Feedback, IconButton } from "../../shared/ui";
import {
  getSpace,
  managesSpace,
  projectEntryPath,
  type Project,
  type Space,
} from "./data";
import { Members, type InviteNewDraft } from "./members";
import { DeleteSpace, EntityAvatar } from "./settings";

type Props = {
  path: string;
  actorId: string;
  spaceProjects: ReturnType<typeof useRead<Project[]>>;
  linkedProjectId: string | null;
  renderLinkedProject: (id: string) => ReactNode;
  createProject: (space: Space) => void;
  reloadSpaces: () => void;
  deleted: () => void;
  teamSettings: ReactNode;
  spaceExtras?: (space: Space, projects: Project[]) => ReactNode;
  onInviteNew?: (
    space: Space,
    projects: Project[],
    draft: InviteNewDraft,
  ) => void;
};

export function SpaceOverview({
  path,
  actorId,
  spaceProjects,
  linkedProjectId,
  renderLinkedProject,
  createProject,
  reloadSpaces,
  deleted,
  teamSettings,
  spaceExtras,
  onInviteNew,
}: Props) {
  const { tr } = useTr();
  const [query, search] = useState("");
  const data = useRead(path, (signal) => getSpace(path, signal), true);
  const refreshSpace = () => {
    data.reload();
    reloadSpaces();
    spaceProjects.reload();
  };
  return (
    <Result data={data}>
      {(space) => (
        <Result data={spaceProjects}>
          {(items) => {
            const linked = items.find((p) => p.id === linkedProjectId);
            if (linked) return renderLinkedProject(linked.id);
            const admin = managesSpace(space);
            const needle = query.trim().toLocaleLowerCase();
            const matches = items.filter((p) =>
              (p.name + " " + p.key).toLocaleLowerCase().includes(needle),
            );
            return (
              <div className="directory-page space-directory">
                <header className="directory-heading">
                  <EntityAvatar
                    space
                    url={space.avatar_url}
                    path={path}
                    reload={refreshSpace}
                    editable={admin}
                  />
                  <h1 aria-label={space.name}>
                    {admin ? (
                      <InlineField
                        label={tr("Название пространства", "Space name")}
                        required
                        value={space.name}
                        save={async (name) => {
                          await write("/api" + path, "PATCH", { name });
                          refreshSpace();
                        }}
                      />
                    ) : (
                      space.name
                    )}
                  </h1>
                  {space.role === "owner" && (
                    <DeleteSpace
                      path={path}
                      name={space.name}
                      reload={reloadSpaces}
                      deleted={deleted}
                    />
                  )}
                </header>
                <div className="project-layout">
                  <section>
                    <div className="section-title">
                      <h2>{tr("Проекты", "Projects")}</h2>
                      <small>{items.length}</small>
                      {admin && (
                        <IconButton
                          label={tr("Создать проект", "Create project")}
                          icon="plus"
                          aria-haspopup="dialog"
                          onClick={() => createProject(space)}
                        />
                      )}
                    </div>
                    {(items.length > 1 || query) && (
                      <SearchField
                        label={tr(
                          "Найти проект по ключу или названию",
                          "Find project by key or name",
                        )}
                        value={query}
                        onChange={(e) => search(e.target.value)}
                      />
                    )}
                    {matches.length ? (
                      <ul className="resource-list">
                        {matches.map((p) => (
                          <li key={p.id}>
                            <ResourceLink
                              icon="folder"
                              image={p.avatar_url}
                              href={projectEntryPath(path, p.id)}
                              meta={
                                <>
                                  <span className="task-key">{p.key}</span>
                                  {p.archived_at &&
                                    " · " + tr("Архив", "Archived")}
                                  {p.description && " · " + p.description}
                                </>
                              }
                            >
                              <strong>{p.name}</strong>
                            </ResourceLink>
                          </li>
                        ))}
                      </ul>
                    ) : (
                      <Feedback kind="empty">
                        {items.length
                          ? tr("Проекты не найдены.", "No projects found.")
                          : tr(
                              "В пространстве пока нет доступных проектов.",
                              "No accessible projects in this space yet.",
                            )}
                      </Feedback>
                    )}
                  </section>
                  <section>
                    <h2>{tr("Команда", "Team")}</h2>
                    <Members
                      path={path}
                      spacePath={path}
                      level="space"
                      role={space.role}
                      actorId={actorId}
                      starterProjects={items}
                      selfChanged={refreshSpace}
                      {...(admin && onInviteNew
                        ? {
                            onInviteNew: (draft) =>
                              onInviteNew(space, items, draft),
                          }
                        : {})}
                    />
                    {admin && teamSettings}
                    {admin && spaceExtras?.(space, items)}
                  </section>
                </div>
              </div>
            );
          }}
        </Result>
      )}
    </Result>
  );
}
