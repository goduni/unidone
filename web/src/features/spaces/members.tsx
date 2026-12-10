import { Picker, personChoice } from "../../shared/picker";
import { memberFields, projectMemberPath } from "../../shared/profile";
import { Disclosure, SearchField } from "../../shared/controls";
import {
  Avatar,
  Button,
  Dialog,
  Feedback,
  Icon,
  IconButton,
} from "../../shared/ui";
import { FormDialog } from "../../shared/form-dialog";
import { useEffect, useState } from "react";
import { spaceRole, projectRole, type Project } from "./data";
import { api, write, ApiError } from "../../shared/http";
import { tr as translate, useTr, type Locale } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import { ActionForm } from "../../shared/forms";
import { bool, list, nullable, object, str } from "../../shared/decode";

type Role = "observer" | "member" | "administrator" | "owner";

const roleLabels: Record<Role, Record<Locale, string>> = {
  observer: { ru: "Наблюдатель", en: "Observer" },
  member: { ru: "Участник", en: "Member" },
  administrator: { ru: "Администратор", en: "Administrator" },
  owner: { ru: "Владелец", en: "Owner" },
};
const projectRoleList = ["observer", "member", "administrator"] as const;

const roleAccessLabels: Record<
  ReturnType<typeof projectRole>,
  Record<Locale, string>
> = {
  observer: {
    ru: "Доступны просмотр задач и обсуждений.",
    en: "Can view tasks and discussions.",
  },
  member: {
    ru: "Участник сможет работать с задачами и комментариями в пределах прав пространства.",
    en: "Can work on tasks and comments within their space permissions.",
  },
  administrator: {
    ru: "Роль даёт право управлять проектом и его командой в пределах прав пространства.",
    en: "Can manage the project and its team within their space permissions.",
  },
};

const spaceMember = object({ ...memberFields, role: spaceRole }),
  projectMember = object({ ...memberFields, role: projectRole });

const memberCandidate = object({
  id: str,
  name: str,
  login: str,
  avatar_url: nullable(str),
  is_bot: bool,
});

export type MemberCandidate = ReturnType<typeof memberCandidate>;

export type InviteNewDraft = {
  role: Role;
  projects: string[];
};

export function membersAt(
  path: string,
  level: "space" | "project",
  signal: AbortSignal,
) {
  return api("/api" + path + "/members", { signal }).then(
    list(level === "space" ? spaceMember : projectMember),
  );
}

export function memberCandidatesAt(
  spacePath: string,
  query: string,
  signal: AbortSignal,
) {
  const params = new URLSearchParams();
  if (query.trim()) params.set("q", query.trim());
  const suffix = params.toString() ? "?" + params.toString() : "";
  return api("/api" + spacePath + "/member-candidates" + suffix, {
    signal,
  }).then(list(memberCandidate));
}

const focusSearch = (field: HTMLInputElement | null) => field?.focus();

export function ProjectMemberProfile({
  project,
  projectName,
  userId,
}: {
  project: string;
  projectName: string;
  userId: string;
}) {
  const { locale, tr } = useTr();
  const data = useRead(project, (signal) =>
    membersAt(project, "project", signal),
  );
  return (
    <Result data={data}>
      {(members) => {
        const person = members.find((member) => member.user_id === userId);
        if (!person)
          return (
            <Feedback kind="empty">
              {tr(
                "Участник недоступен в этом проекте.",
                "Member is not available in this project.",
              )}
            </Feedback>
          );
        return (
          <article className="person-profile">
            <header>
              <Avatar name={person.name} src={person.avatar_url} />
              <div>
                <h1>
                  {person.name}
                  {person.is_bot && <span className="bot-badge">AI</span>}
                </h1>
                <span>@{person.login}</span>
              </div>
            </header>
            <dl>
              <dt>{tr("Проект", "Project")}</dt>
              <dd>
                <a href={project}>{projectName}</a>
              </dd>
              <dt>{tr("Роль в проекте", "Project role")}</dt>
              <dd>{roleLabels[person.role][locale]}</dd>
              {!person.is_active && (
                <>
                  <dt>{tr("Аккаунт", "Account")}</dt>
                  <dd>{tr("Отключён", "Deactivated")}</dd>
                </>
              )}
            </dl>
          </article>
        );
      }}
    </Result>
  );
}

const options = (allowed: Role[], locale: Locale) =>
  allowed.map((role) => ({ value: role, label: roleLabels[role][locale] }));

type Props = {
  path: string;
  spacePath: string;
  level: "space" | "project";
  role: Role;
  archived?: boolean;
  actorId: string;
  selfChanged: () => void;
  starterProjects?: Project[];
  onInviteNew?: (draft: InviteNewDraft) => void;
};

export function Members(props: Props) {
  const { tr } = useTr();
  const [open, setOpen] = useState(true);
  if (props.level === "project") return <MemberList {...props} />;
  return (
    <Disclosure
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
      icon="people"
      label={tr("Участники пространства", "Space members")}
    >
      {open && <MemberList {...props} />}
    </Disclosure>
  );
}

function AddSpaceMembersDialog({
  spacePath,
  allowed,
  starterProjects,
  reload,
  close,
  onInviteNew,
}: {
  spacePath: string;
  allowed: Role[];
  starterProjects: Project[];
  reload: () => void;
  close: () => void;
  onInviteNew?: (draft: InviteNewDraft) => void;
}) {
  const { locale, tr } = useTr();
  const [search, setSearch] = useState("");
  const [candidates, setCandidates] = useState<MemberCandidate[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState("");
  const [selected, setSelected] = useState<MemberCandidate[]>([]);
  const [role, setRole] = useState<Role>(
    allowed.includes("member") ? "member" : (allowed[0] ?? "observer"),
  );
  const [selectedProjects, setSelectedProjects] = useState<string[]>([]);
  const [projectRoleValue, setProjectRoleValue] =
    useState<ReturnType<typeof projectRole>>("member");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const controller = new AbortController();
    const timer = setTimeout(
      () => {
        setLoading(true);
        setLoadError("");
        memberCandidatesAt(spacePath, search, controller.signal)
          .then((found) => {
            setCandidates(found);
            setLoading(false);
          })
          .catch((err: unknown) => {
            if (controller.signal.aborted) return;
            setLoading(false);
            setLoadError(
              err instanceof Error
                ? err.message
                : translate(
                    "Не удалось загрузить пользователей сервера.",
                    "Could not load server users.",
                  ),
            );
          });
      },
      search ? 150 : 0,
    );
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [spacePath, search]);

  const toggleCandidate = (candidate: MemberCandidate) => {
    setSelected((prev) =>
      prev.some((p) => p.id === candidate.id)
        ? prev.filter((p) => p.id !== candidate.id)
        : [...prev, candidate],
    );
  };

  const openInvite = onInviteNew
    ? () => {
        close();
        onInviteNew({ role, projects: selectedProjects });
      }
    : undefined;

  return (
    <Dialog
      title={tr("Добавить участников в пространство", "Add space members")}
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="space-add-members-form"
        label={
          selected.length > 1
            ? tr("Добавить ({count})", "Add ({count})", {
                count: selected.length,
              })
            : tr("Добавить участника", "Add member")
        }
        onBusy={setBusy}
        canSubmit={selected.length > 0}
        submit={async () => {
          await write("/api" + spacePath + "/members/batch", "POST", {
            logins: selected.map((c) => c.login),
            role,
            projects: selectedProjects.map((projectId) => ({
              project_id: projectId,
              role: projectRoleValue,
            })),
          });
        }}
        committed={() => {
          reload();
          close();
        }}
      >
        {selected.length > 0 && (
          <div
            className="selected-candidates"
            aria-label={tr("Выбранные пользователи", "Selected users")}
          >
            {selected.map((person) => (
              <span key={person.id} className="candidate-chip">
                <Avatar name={person.name} src={person.avatar_url} />
                <span>{person.name}</span>
                {person.is_bot && <span className="bot-badge">AI</span>}
                <button
                  type="button"
                  aria-label={tr("Убрать {name}", "Remove {name}", {
                    name: person.name,
                  })}
                  onClick={() => toggleCandidate(person)}
                >
                  <Icon name="close" size={12} />
                </button>
              </span>
            ))}
          </div>
        )}

        <SearchField
          label={tr("Поиск пользователя сервера", "Search server users")}
          placeholder={tr("Имя или @логин", "Name or @login")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />

        <fieldset
          className="candidate-list-box"
          aria-label={tr("Доступные пользователи", "Available users")}
        >
          {loading ? (
            <Feedback kind="loading">
              {tr("Ищем пользователей…", "Searching users…")}
            </Feedback>
          ) : loadError ? (
            <Feedback kind="error">{loadError}</Feedback>
          ) : candidates.length === 0 ? (
            <div className="candidate-empty">
              <p>
                {search.trim()
                  ? tr(
                      "Пользователи по запросу не найдены.",
                      "No matching users found.",
                    )
                  : tr(
                      "Все активные пользователи сервера уже в этом пространстве.",
                      "All active server users are already in this space.",
                    )}
              </p>
              {openInvite && (
                <Button variant="secondary" onClick={openInvite}>
                  <Icon name="link" size={14} />
                  {tr("Пригласить нового пользователя", "Invite new user")}
                </Button>
              )}
            </div>
          ) : (
            <ul className="candidate-list">
              {candidates.map((candidate) => {
                const checked = selected.some((p) => p.id === candidate.id);
                return (
                  <li key={candidate.id}>
                    <label
                      className="candidate-option"
                      data-checked={checked || undefined}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleCandidate(candidate)}
                      />
                      <Avatar
                        name={candidate.name}
                        src={candidate.avatar_url}
                      />
                      <span className="candidate-meta">
                        <b>
                          {candidate.name}
                          {candidate.is_bot && (
                            <span className="bot-badge">AI</span>
                          )}
                        </b>
                        <small>@{candidate.login}</small>
                      </span>
                    </label>
                  </li>
                );
              })}
            </ul>
          )}
        </fieldset>

        <label>
          {tr("Роль в пространстве", "Space role")}
          <select
            value={role}
            onChange={(e) => {
              const next = spaceRole(e.target.value);
              setRole(next);
              if (next === "observer") setProjectRoleValue("observer");
            }}
          >
            {allowed.map((r) => (
              <option key={r} value={r}>
                {roleLabels[r][locale]}
              </option>
            ))}
          </select>
        </label>

        {starterProjects.length > 0 && (
          <fieldset className="starter-projects-picker">
            <legend>
              {tr(
                "Стартовые проекты (необязательно)",
                "Starter projects (optional)",
              )}
            </legend>
            <div className="starter-projects-list">
              {starterProjects.map((project) => (
                <label key={project.id} className="tick">
                  <input
                    type="checkbox"
                    checked={selectedProjects.includes(project.id)}
                    onChange={(e) =>
                      setSelectedProjects((prev) =>
                        e.target.checked
                          ? [...prev, project.id]
                          : prev.filter((id) => id !== project.id),
                      )
                    }
                  />
                  <span className="task-key">{project.key}</span>
                  <span>{project.name}</span>
                </label>
              ))}
            </div>
            {selectedProjects.length > 0 && (
              <label>
                {tr("Роль в выбранных проектах", "Role in selected projects")}
                <select
                  value={projectRoleValue}
                  onChange={(e) =>
                    setProjectRoleValue(projectRole(e.target.value))
                  }
                >
                  {projectRoleList.map((r) => (
                    <option key={r} value={r}>
                      {roleLabels[r][locale]}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </fieldset>
        )}

        <div className="dialog-extra-actions">
          {openInvite && (
            <Button variant="quiet" disabled={busy} onClick={openInvite}>
              <Icon name="link" size={14} />
              {tr("Пригласить нового", "Invite new")}
            </Button>
          )}
          <Button variant="quiet" disabled={busy} onClick={close}>
            {tr("Отмена", "Cancel")}
          </Button>
        </div>
      </ActionForm>
    </Dialog>
  );
}

function MemberList({
  path,
  spacePath,
  level,
  role,
  archived,
  actorId,
  selfChanged,
  starterProjects = [],
  onInviteNew,
}: Props) {
  const { locale, tr } = useTr();
  const [query, setQuery] = useState("");
  const allowed: Role[] = archived
    ? []
    : level === "project" && role === "administrator"
      ? ["observer", "member", "administrator"]
      : level === "space" && role === "owner"
        ? ["observer", "member", "administrator", "owner"]
        : level === "space" && role === "administrator"
          ? ["observer", "member"]
          : [];
  const url = "/api" + path + "/members";
  const data = useRead(
    path + role + Boolean(archived),
    async (signal) => {
      const [members, spaceMembers] = await Promise.all([
        membersAt(path, level, signal),
        level === "project" && allowed.length
          ? membersAt(spacePath, "space", signal)
          : Promise.resolve([]),
      ]);
      return {
        members,
        candidates: spaceMembers.filter(
          (m) =>
            m.is_active &&
            !members.some((existing) => existing.user_id === m.user_id),
        ),
      };
    },
    true,
  );
  const mutate = async (suffix: string, method: string, body?: object) => {
    try {
      await write(url + suffix, method, body);
    } catch (err) {
      data.reload();
      if (
        err instanceof ApiError &&
        (err.status === 403 ||
          err.status === 404 ||
          err.code === "project_archived")
      )
        selfChanged();
      throw err;
    }
  };
  const [invite, setInvite] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const isProject = level === "project";
  const manageableStarterProjects = starterProjects.filter(
    (p) => !p.archived_at && p.role === "administrator",
  );
  return (
    <Result data={data}>
      {({ members, candidates }) => {
        const needle = query.trim().toLowerCase();
        const found = members.filter((m) =>
          [m.name, m.login].some((v) => v.toLowerCase().includes(needle)),
        );
        const refreshMember = (id: string) => {
          data.reload();
          if (actorId === id) selfChanged();
        };
        const addProjectMember = (f: FormData) =>
          mutate("", "POST", { login: f.get("login"), role: f.get("role") });
        return (
          <>
            {isProject ? (
              <div className="section-title">
                <h2>{tr("Участники", "Members")}</h2>
                <small>{members.length}</small>
                <IconButton
                  icon="search"
                  label={tr("Поиск участника", "Search members")}
                  aria-expanded={searchOpen}
                  onClick={() => {
                    setSearchOpen(!searchOpen);
                    setQuery("");
                  }}
                />
                {!!allowed.length && candidates.length > 0 && (
                  <IconButton
                    icon="plus"
                    label={tr(
                      "Добавить участника проекта",
                      "Add project member",
                    )}
                    onClick={() => setInvite(true)}
                  />
                )}
              </div>
            ) : (
              !!allowed.length && (
                <div className="space-members-toolbar">
                  <Button variant="primary" onClick={() => setInvite(true)}>
                    <Icon name="plus" size={14} />
                    {tr("Добавить участника", "Add member")}
                  </Button>
                  {onInviteNew && (
                    <Button
                      variant="secondary"
                      onClick={() =>
                        onInviteNew({ role: "member", projects: [] })
                      }
                    >
                      <Icon name="link" size={14} />
                      {tr("Пригласить нового", "Invite new")}
                    </Button>
                  )}
                </div>
              )
            )}
            {(!isProject || searchOpen) && (
              <SearchField
                label={tr("Поиск участника", "Search members")}
                ref={isProject ? focusSearch : undefined}
                placeholder={tr("Имя или логин", "Name or login")}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            )}
            {!!allowed.length &&
              invite &&
              (isProject ? (
                candidates.length > 0 && (
                  <FormDialog
                    title={tr(
                      "Добавить участника проекта",
                      "Add project member",
                    )}
                    label={tr("Добавить участника", "Add member")}
                    submit={addProjectMember}
                    committed={data.reload}
                    close={() => setInvite(false)}
                  >
                    <Picker
                      label={tr("Участник пространства", "Space member")}
                      name="login"
                      searchable
                      options={candidates.map((m) => personChoice(m, m.login))}
                    />
                    <Picker
                      name="role"
                      label={tr("Роль при добавлении", "Initial role")}
                      defaultValue="member"
                      options={options(allowed, locale)}
                    />
                  </FormDialog>
                )
              ) : (
                <AddSpaceMembersDialog
                  spacePath={path}
                  allowed={allowed}
                  starterProjects={manageableStarterProjects}
                  reload={data.reload}
                  close={() => setInvite(false)}
                  {...(onInviteNew ? { onInviteNew } : {})}
                />
              ))}
            {!found.length && (
              <Feedback kind="empty">
                {tr("Участники не найдены.", "No members found.")}
              </Feedback>
            )}
            <ul className="members">
              {found.map((m) => (
                <li key={m.user_id}>
                  <div className="member-identity">
                    <Avatar name={m.name} src={m.avatar_url} />
                    <div>
                      <b>
                        {isProject ? (
                          <a href={projectMemberPath(path, m.user_id)}>
                            {m.name}
                          </a>
                        ) : (
                          m.name
                        )}
                        {m.is_bot && <span className="bot-badge">AI</span>}
                      </b>
                      <small>
                        @{m.login}
                        {(!isProject || !allowed.length) &&
                          " · " + roleLabels[m.role][locale]}
                        {!m.is_active &&
                          " · " + tr("Аккаунт отключён", "Deactivated")}
                      </small>
                    </div>
                  </div>
                  {allowed.includes(m.role) &&
                    (isProject ? (
                      <ProjectMemberActions
                        key={m.role}
                        member={m}
                        allowed={allowed}
                        changeRole={(nextRole) =>
                          mutate("/" + m.user_id, "PATCH", { role: nextRole })
                        }
                        remove={() => mutate("/" + m.user_id, "DELETE")}
                        reload={() => refreshMember(m.user_id)}
                      />
                    ) : (
                      <Disclosure
                        label={tr(
                          "Управлять участником {login}",
                          "Manage member {login}",
                          { login: m.login },
                        )}
                        icon="settings"
                      >
                        <ActionForm
                          key={m.role}
                          label={tr("Сохранить роль", "Save role")}
                          submit={(f) =>
                            mutate("/" + m.user_id, "PATCH", {
                              role: f.get("role"),
                            })
                          }
                          committed={() => refreshMember(m.user_id)}
                        >
                          <Picker
                            name="role"
                            label={tr("Новая роль", "New role")}
                            defaultValue={m.role}
                            options={options(allowed, locale)}
                          />
                        </ActionForm>
                        <ActionForm
                          variant="danger"
                          label={tr("Удалить участника", "Remove member")}
                          submit={() => mutate("/" + m.user_id, "DELETE")}
                          committed={() => refreshMember(m.user_id)}
                        />
                      </Disclosure>
                    ))}
                </li>
              ))}
            </ul>
          </>
        );
      }}
    </Result>
  );
}

function ProjectMemberActions({
  member,
  allowed,
  changeRole,
  remove,
  reload,
}: {
  member: ReturnType<typeof spaceMember>;
  allowed: Role[];
  changeRole: (role: ReturnType<typeof projectRole>) => Promise<void>;
  remove: () => Promise<void>;
  reload: () => void;
}) {
  const { locale, tr } = useTr();
  const [action, setAction] = useState<
    ReturnType<typeof projectRole> | "remove" | null
  >(null);
  const close = () => setAction(null);
  return (
    <div className="member-actions">
      <Picker
        label={tr("Роль участника {login}", "Role for {login}", {
          login: member.login,
        })}
        hideLabel
        value={member.role}
        options={options(allowed, locale)}
        onChange={(next) => setAction(projectRole(next))}
      />
      <IconButton
        icon="trash"
        label={tr("Исключить участника {login}", "Remove member {login}", {
          login: member.login,
        })}
        onClick={() => setAction("remove")}
      />
      {action === "remove" ? (
        <FormDialog
          title={tr(
            "Исключить из проекта · @{login}",
            "Remove from project · @{login}",
            { login: member.login },
          )}
          label={tr("Исключить участника", "Remove member")}
          danger
          close={close}
          committed={reload}
          submit={remove}
        >
          <p>
            {tr(
              "{name} потеряет доступ к доскам и задачам проекта. История обсуждений сохранится.",
              "{name} will lose access to this project's boards and tasks. Discussion history will be preserved.",
              { name: member.name },
            )}
          </p>
        </FormDialog>
      ) : (
        action && (
          <FormDialog
            title={tr("Изменить роль · @{login}", "Change role · @{login}", {
              login: member.login,
            })}
            label={tr("Изменить роль", "Change role")}
            close={close}
            committed={reload}
            submit={() => changeRole(action)}
          >
            <p>
              {tr(
                "{name} получит роль «{next}» вместо «{prev}». {access}",
                "{name} will be changed from “{prev}” to “{next}”. {access}",
                {
                  name: member.name,
                  next: roleLabels[action][locale],
                  prev: roleLabels[member.role][locale],
                  access: roleAccessLabels[action][locale],
                },
              )}
            </p>
          </FormDialog>
        )
      )}
    </div>
  );
}
