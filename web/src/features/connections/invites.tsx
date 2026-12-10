import { useEffect, useState } from "react";
import { Disclosure } from "../../shared/controls";
import { ActionForm } from "../../shared/forms";
import { ApiError } from "../../shared/http";
import { tr, useTr, type Locale } from "../../shared/i18n";
import {
  acceptInvite,
  inviteRoleLabel,
  previewInvite,
  type AcceptedInvite,
  type InvitePreview,
} from "../../shared/invites";
import { Result, useRead } from "../../shared/read";
import { Button, Dialog, Feedback, Icon } from "../../shared/ui";
import {
  accountRequest,
  createInvite,
  listInvites,
  listManageableProjects,
  listManageableSpaces,
  type InviteProjectOption,
  type InviteSpaceOption,
  type IssuedServerInvite,
  type ServerInvite,
} from "./account-api";

export type FixedInviteSpace = {
  id: string;
  name: string;
  role: "owner" | "administrator";
  projects: InviteProjectOption[];
  initialRole?: "observer" | "member" | "administrator" | "owner";
  initialProjects?: string[];
};

const spaceRoleChoices = {
  owner: ["observer", "member", "administrator", "owner"],
  administrator: ["observer", "member"],
} as const;

const projectRoleChoices = ["observer", "member", "administrator"] as const;

function inviteStatus(item: ServerInvite, locale: Locale) {
  if (item.revoked_at) return tr("Отозвано", "Revoked", undefined, locale);
  if (item.expires_at && Date.parse(item.expires_at) <= Date.now())
    return tr("Истекло", "Expired", undefined, locale);
  if (item.max_uses !== null && item.uses_count >= item.max_uses)
    return tr("Исчерпано", "Exhausted", undefined, locale);
  return tr("Активно", "Active", undefined, locale);
}

function inviteScopeSummary(item: ServerInvite) {
  if (!item.space_id || !item.space_name) return null;
  const base = `${item.space_name} · ${inviteRoleLabel(item.space_role ?? "member")}`;
  if (!item.projects.length) return base;
  return base + " · " + item.projects.map((p) => p.project_key).join(", ");
}

export function InviteDialog({
  account,
  close,
  reload,
  fixedSpace,
}: {
  account: string;
  close: () => void;
  reload: () => void;
  fixedSpace?: FixedInviteSpace;
}) {
  const { tr: t } = useTr();
  const [busy, setBusy] = useState(false);
  const [label, setLabel] = useState(() =>
    fixedSpace
      ? t("Приглашение в {name}", "Invite to {name}", {
          name: fixedSpace.name,
        })
      : "",
  );
  const [maxUses, setMaxUses] = useState("1");
  const [hours, setHours] = useState("168");
  const [spaces, setSpaces] = useState<InviteSpaceOption[]>([]);
  const [spaceId, setSpaceId] = useState(fixedSpace?.id ?? "");
  const [spaceRole, setSpaceRole] = useState<string>(
    fixedSpace?.initialRole ?? "member",
  );
  const [projects, setProjects] = useState<InviteProjectOption[]>(
    fixedSpace?.projects ?? [],
  );
  const [selectedProjects, setSelectedProjects] = useState<string[]>(
    fixedSpace?.initialProjects ?? [],
  );
  const [projectRole, setProjectRole] = useState<string>(
    fixedSpace?.initialRole === "observer" ? "observer" : "member",
  );
  const [shown, show] = useState<IssuedServerInvite | null>(null);
  const [copyMessage, copied] = useState("");

  useEffect(() => {
    if (fixedSpace) return;
    const controller = new AbortController();
    listManageableSpaces(controller.signal)
      .then(setSpaces)
      .catch(() => {});
    return () => controller.abort();
  }, [fixedSpace]);

  useEffect(() => {
    if (fixedSpace || !spaceId) return;
    const controller = new AbortController();
    listManageableProjects(spaceId, controller.signal)
      .then((loaded) => {
        setProjects(loaded);
        setSelectedProjects([]);
      })
      .catch(() => {
        setProjects([]);
      });
    return () => controller.abort();
  }, [fixedSpace, spaceId]);

  const activeSpace = fixedSpace
    ? { id: fixedSpace.id, name: fixedSpace.name, role: fixedSpace.role }
    : spaces.find((s) => s.id === spaceId);
  const allowedRoles: readonly string[] =
    activeSpace?.role === "owner"
      ? spaceRoleChoices.owner
      : spaceRoleChoices.administrator;
  const effectiveSpaceRole = allowedRoles.includes(spaceRole)
    ? spaceRole
    : "member";

  if (shown) {
    const link = `${location.origin}/?invite=${encodeURIComponent(shown.code)}`;
    const scopeLine = inviteScopeSummary(shown);
    return (
      <Dialog title={shown.label} close={close}>
        <div className="secret">
          {scopeLine && (
            <div className="invite-preview-banner">
              <strong>{t("Привязка к пространству", "Bound to space")}</strong>
              <small>{scopeLine}</small>
            </div>
          )}
          <label>
            {t("Ссылка-приглашение", "Invite link")}
            <input
              data-initial-focus
              readOnly
              autoComplete="off"
              spellCheck={false}
              value={link}
            />
          </label>
          <small>
            {t("Код", "Code")} · <code>{shown.code}</code>
          </small>
          <small>
            {t(
              "Скопируйте ссылку сейчас. Код показывается один раз.",
              "Copy the link now. The code is shown only once.",
            )}
          </small>
          <div className="profile-key-actions">
            <Button
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(link);
                  copied(t("Ссылка скопирована", "Link copied"));
                } catch {
                  copied(
                    t("Скопируйте ссылку вручную.", "Copy the link manually."),
                  );
                }
              }}
            >
              {t("Скопировать ссылку", "Copy link")}
            </Button>
            <Button variant="quiet" onClick={close}>
              {t("Скрыть", "Hide")}
            </Button>
            <output>{copyMessage}</output>
          </div>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog
      title={
        fixedSpace
          ? t("Пригласить в «{name}»", "Invite to “{name}”", {
              name: fixedSpace.name,
            })
          : t("Новое приглашение на сервер", "New server invite")
      }
      close={() => {
        if (!busy) close();
      }}
    >
      <ActionForm
        className="key-confirm"
        label={t("Создать приглашение", "Create invite")}
        onBusy={setBusy}
        canSubmit={label.trim().length > 0 && [...label.trim()].length <= 80}
        submit={() =>
          createInvite(account, {
            label: label.trim(),
            max_uses: maxUses.trim() ? Number(maxUses) : null,
            expires_in_hours: hours.trim() ? Number(hours) : null,
            ...(spaceId
              ? {
                  space_id: spaceId,
                  space_role: effectiveSpaceRole,
                  projects: selectedProjects.map((projectId) => ({
                    project_id: projectId,
                    role: projectRole,
                  })),
                }
              : {}),
          })
        }
        committed={reload}
        done={show}
      >
        <label>
          {t("Название", "Label")}
          <input
            data-initial-focus
            required
            value={label}
            placeholder={t("Например, дизайнер Маша", "e.g., Designer Alex")}
            onChange={(e) => setLabel(e.target.value)}
          />
        </label>
        {!fixedSpace && spaces.length > 0 && (
          <label>
            {t("Сразу добавить в пространство", "Add to space on sign-up")}
            <select
              value={spaceId}
              onChange={(e) => {
                const next = e.target.value;
                setSpaceId(next);
                setSpaceRole("member");
                if (!next) {
                  setProjects([]);
                  setSelectedProjects([]);
                }
              }}
            >
              <option value="">
                {t("Только регистрация на сервере", "Server registration only")}
              </option>
              {spaces.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {spaceId && (
          <>
            <label>
              {t("Роль в пространстве", "Space role")}
              <select
                value={effectiveSpaceRole}
                onChange={(e) => {
                  const next = e.target.value;
                  setSpaceRole(next);
                  if (next === "observer") setProjectRole("observer");
                }}
              >
                {allowedRoles.map((r) => (
                  <option key={r} value={r}>
                    {inviteRoleLabel(r)}
                  </option>
                ))}
              </select>
            </label>
            {projects.length > 0 && (
              <fieldset className="starter-projects-picker">
                <legend>{t("Стартовые проекты", "Starter projects")}</legend>
                <div className="starter-projects-list">
                  {projects.map((p) => (
                    <label key={p.id} className="tick">
                      <input
                        type="checkbox"
                        checked={selectedProjects.includes(p.id)}
                        onChange={(e) =>
                          setSelectedProjects((prev) =>
                            e.target.checked
                              ? [...prev, p.id]
                              : prev.filter((id) => id !== p.id),
                          )
                        }
                      />
                      <span className="task-key">{p.key}</span>
                      <span>{p.name}</span>
                    </label>
                  ))}
                </div>
                {selectedProjects.length > 0 && (
                  <label>
                    {t(
                      "Роль в выбранных проектах",
                      "Role in selected projects",
                    )}
                    <select
                      value={projectRole}
                      onChange={(e) => setProjectRole(e.target.value)}
                    >
                      {projectRoleChoices.map((r) => (
                        <option key={r} value={r}>
                          {inviteRoleLabel(r)}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
              </fieldset>
            )}
          </>
        )}
        <label>
          {t(
            "Лимит использований (пусто — без лимита)",
            "Usage limit (blank for unlimited)",
          )}
          <input
            type="number"
            min={1}
            value={maxUses}
            onChange={(e) => setMaxUses(e.target.value)}
          />
        </label>
        <label>
          {t(
            "Срок действия в часах (пусто — бессрочно)",
            "Expires in hours (blank for never)",
          )}
          <input
            type="number"
            min={1}
            max={8760}
            value={hours}
            onChange={(e) => setHours(e.target.value)}
          />
        </label>
        <Button variant="quiet" onClick={close}>
          {t("Отмена", "Cancel")}
        </Button>
      </ActionForm>
    </Dialog>
  );
}

function InviteListItems({
  account,
  items,
  reload,
}: {
  account: string;
  items: ServerInvite[];
  reload: () => void;
}) {
  const { locale, intl, tr: t } = useTr();
  if (!items.length)
    return (
      <Feedback kind="empty">
        {t("Приглашений пока нет.", "No invites yet.")}
      </Feedback>
    );
  return (
    <ul>
      {items.map((item) => {
        const state = inviteStatus(item, locale);
        const scope = inviteScopeSummary(item);
        const usage =
          item.max_uses === null
            ? t("{used} из ∞", "{used} of ∞", { used: item.uses_count })
            : t("{used} из {max}", "{used} of {max}", {
                used: item.uses_count,
                max: item.max_uses,
              });
        return (
          <li key={item.id} className="profile-entry">
            <div>
              <b>{item.label}</b>
              <small>
                {state} · {t("использовано {usage}", "used {usage}", { usage })}
              </small>
              {scope && <small>{scope}</small>}
              {item.expires_at && (
                <small>
                  {t("Действует до", "Expires")}{" "}
                  <time dateTime={item.expires_at}>
                    {new Date(item.expires_at).toLocaleString(intl, {
                      dateStyle: "medium",
                      timeStyle: "short",
                    })}
                  </time>
                </small>
              )}
            </div>
            {!item.revoked_at && (
              <ActionForm
                label={t("Отозвать", "Revoke")}
                variant="danger"
                submit={() =>
                  accountRequest(account, "invites/" + item.id, "DELETE")
                }
                committed={reload}
              />
            )}
          </li>
        );
      })}
    </ul>
  );
}

export function Invites({ account }: { account: string }) {
  const { tr: t } = useTr();
  const data = useRead(
    account + ":invites",
    (signal) => listInvites(account, signal),
    true,
  );
  const [creating, setCreating] = useState(false);

  if (data.state.status === "ready" && data.state.value === null) return null;

  return (
    <section>
      <div className="profile-section-head">
        <h2>
          <Icon name="person" />
          {t("Приглашения на сервер", "Server invites")}
        </h2>
        <Button variant="primary" onClick={() => setCreating(true)}>
          <Icon name="plus" />
          {t("Создать", "Create")}
        </Button>
      </div>
      {creating && (
        <InviteDialog
          account={account}
          reload={data.reload}
          close={() => setCreating(false)}
        />
      )}
      <Result data={data}>
        {(items) =>
          !items ? null : (
            <InviteListItems
              account={account}
              items={items}
              reload={data.reload}
            />
          )
        }
      </Result>
    </section>
  );
}

export function SpaceInvites({
  account,
  space,
  refreshKey = 0,
}: {
  account: string;
  space: FixedInviteSpace;
  refreshKey?: number;
}) {
  const { tr: t } = useTr();
  const [open, setOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const data = useRead(
    open ? `${account}:space-invites:${space.id}:${refreshKey}` : "",
    (signal) =>
      open ? listInvites(account, signal, space.id) : Promise.resolve(null),
    true,
  );
  return (
    <Disclosure
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
      icon="link"
      label={t("Ссылки-приглашения в пространство", "Space invite links")}
    >
      <div className="space-invites-panel">
        <Button variant="secondary" onClick={() => setCreating(true)}>
          <Icon name="plus" size={14} />
          {t("Создать ссылку-приглашение", "Create invite link")}
        </Button>
        {creating && (
          <InviteDialog
            account={account}
            fixedSpace={space}
            reload={data.reload}
            close={() => setCreating(false)}
          />
        )}
        {open && (
          <Result data={data}>
            {(items) =>
              !items ? null : (
                <InviteListItems
                  account={account}
                  items={items}
                  reload={data.reload}
                />
              )
            }
          </Result>
        )}
      </div>
    </Disclosure>
  );
}

export function AcceptInviteDialog({
  code,
  close,
  accepted,
}: {
  code: string;
  close: () => void;
  accepted: (result: AcceptedInvite) => void;
}) {
  const { tr: t } = useTr();
  const [busy, setBusy] = useState(false);
  const data = useRead<
    | { ok: true; preview: InvitePreview }
    | { ok: false; kind: "invalid" | "failed" }
  >(
    "invite-preview:" + code,
    async (signal) => {
      try {
        return { ok: true, preview: await previewInvite(code, signal) };
      } catch (err: unknown) {
        if (err instanceof ApiError && err.code === "invalid_invite") {
          return { ok: false, kind: "invalid" };
        }
        return { ok: false, kind: "failed" };
      }
    },
    true,
  );

  return (
    <Dialog
      title={t("Приглашение в пространство", "Space invite")}
      close={() => {
        if (!busy) close();
      }}
    >
      <Result data={data}>
        {(outcome) =>
          !outcome.ok ? (
            <div className="accept-invite-body">
              <Feedback kind="error">
                {outcome.kind === "invalid"
                  ? t(
                      "Ссылка-приглашение недействительна, истекла или исчерпана.",
                      "This invite link is invalid, expired, or has reached its usage limit.",
                    )
                  : t(
                      "Не удалось загрузить приглашение.",
                      "Failed to load invite.",
                    )}
              </Feedback>
              <Button variant="quiet" onClick={close}>
                {t("Закрыть", "Close")}
              </Button>
            </div>
          ) : !outcome.preview.space ? (
            <div className="accept-invite-body">
              <Feedback kind="empty">
                {t(
                  "Это приглашение предназначено только для регистрации нового аккаунта.",
                  "This invite is only for registering a new account.",
                )}
              </Feedback>
              <Button variant="quiet" onClick={close}>
                {t("Закрыть", "Close")}
              </Button>
            </div>
          ) : (
            <ActionForm
              className="accept-invite-body"
              label={t("Принять приглашение", "Accept invite")}
              onBusy={setBusy}
              submit={() => acceptInvite(code)}
              done={accepted}
            >
              <div className="invite-preview-banner">
                <strong>{outcome.preview.space.name}</strong>
                <small>
                  {t("Роль в пространстве:", "Space role:")}{" "}
                  {inviteRoleLabel(outcome.preview.space.role)}
                </small>
                {outcome.preview.space.projects.length > 0 && (
                  <small>
                    {t("Стартовые проекты:", "Starter projects:")}{" "}
                    {outcome.preview.space.projects
                      .map((p) => `${p.project_key} (${p.project_name})`)
                      .join(", ")}
                  </small>
                )}
              </div>
              <Button variant="quiet" onClick={close}>
                {t("Отмена", "Cancel")}
              </Button>
            </ActionForm>
          )
        }
      </Result>
    </Dialog>
  );
}
