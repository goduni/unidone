import { useEffect, useState } from "react";
import { Disclosure } from "../../shared/controls";
import { ActionForm, Field, optional } from "../../shared/forms";
import { object, str } from "../../shared/decode";
import { ApiError, write } from "../../shared/http";
import { getLocale, useTr } from "../../shared/i18n";
import {
  inviteRoleLabel,
  previewInvite,
  type InvitePreview,
} from "../../shared/invites";
import { Feedback } from "../../shared/ui";

export type RegistrationPolicy = {
  mode: "open" | "invite" | "closed";
  bootstrap: boolean;
  smtp_configured: boolean;
};

export function Register({
  done,
  onBusy,
  policy,
  initialInvite,
}: {
  done: (login: string) => void;
  onBusy: (pending: boolean) => void;
  policy: RegistrationPolicy;
  initialInvite: string;
}) {
  const { tr, locale } = useTr();
  const needsInvite = policy.mode === "invite" && !policy.bootstrap;
  const [inviteCode, setInviteCode] = useState(initialInvite);
  const [preview, setPreview] = useState<InvitePreview | null>(null);
  const [previewInvalid, setPreviewInvalid] = useState(false);

  useEffect(() => {
    const trimmed = inviteCode.trim();
    if (!trimmed) return;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      previewInvite(trimmed, controller.signal)
        .then((info) => {
          setPreview(info);
          setPreviewInvalid(false);
        })
        .catch((err: unknown) => {
          if (controller.signal.aborted) return;
          setPreview(null);
          setPreviewInvalid(
            err instanceof ApiError && err.code === "invalid_invite",
          );
        });
    }, 200);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [inviteCode]);

  const activePreview = inviteCode.trim() ? preview : null;
  const activePreviewInvalid = Boolean(inviteCode.trim()) && previewInvalid;
  const showInviteInput = needsInvite || Boolean(initialInvite);

  return (
    <ActionForm
      label={tr("Создать аккаунт", "Create account")}
      onBusy={onBusy}
      submit={async (f) => {
        const submittedCode =
          optional(f, "invite_code") ?? (inviteCode.trim() || null);
        try {
          return object({ login: str })(
            await write("/api/auth/register", "POST", {
              name: f.get("name"),
              login: f.get("login"),
              password: f.get("password"),
              email: optional(f, "email"),
              locale: getLocale(),
              ...(submittedCode ? { invite_code: submittedCode } : {}),
            }),
          );
        } catch (e) {
          if (e instanceof ApiError) {
            if (e.code === "account_conflict")
              throw Error(
                tr(
                  "Этот логин или email уже занят.",
                  "This login or email is already taken.",
                ),
              );
            if (e.code === "invalid_invite")
              throw Error(
                tr(
                  "Код приглашения недействителен, истёк или исчерпан.",
                  "This invite code is invalid, expired, or has been used up.",
                ),
              );
            if (e.code === "registration_closed")
              throw Error(
                tr(
                  "Регистрация на этом сервере закрыта.",
                  "Registration on this server is closed.",
                ),
              );
          }
          throw e;
        }
      }}
      done={(a) => done(a.login)}
    >
      {policy.bootstrap && (
        <p>
          {tr(
            "Первый аккаунт автоматически станет администратором сервера.",
            "The first account automatically becomes a server administrator.",
          )}
        </p>
      )}
      {activePreview?.space && (
        <div className="invite-preview-banner">
          <strong>
            {tr(
              "Приглашение в пространство «{name}»",
              'Invite to space "{name}"',
              { name: activePreview.space.name },
            )}
          </strong>
          <small>
            {tr("Роль: {role}", "Role: {role}", {
              role: inviteRoleLabel(activePreview.space.role, locale),
            })}
            {activePreview.space.projects.length > 0 &&
              tr(" · Проекты: {projects}", " · Projects: {projects}", {
                projects: activePreview.space.projects
                  .map((p) => p.project_key)
                  .join(", "),
              })}
          </small>
        </div>
      )}
      {activePreviewInvalid && (
        <Feedback kind="error">
          {tr(
            "Код приглашения недействителен, истёк или исчерпан.",
            "This invite code is invalid, expired, or has been used up.",
          )}
        </Feedback>
      )}
      {showInviteInput && (
        <label>
          {tr("Код приглашения", "Invite code")}
          <input
            name="invite_code"
            value={inviteCode}
            onChange={(e) => setInviteCode(e.target.value)}
            autoComplete="off"
            spellCheck={false}
            placeholder="inv_..."
            required={needsInvite}
          />
        </label>
      )}
      <Field name="name" label={tr("Имя", "Name")} required />
      <Field name="login" label={tr("Логин", "Login")} required />
      <label>
        {tr("Пароль", "Password")}
        <input
          name="password"
          type="password"
          autoComplete="new-password"
          required
        />
      </label>
      <Disclosure
        label={tr(
          "Дополнительные данные профиля",
          "Additional profile details",
        )}
        icon="person"
      >
        <Field name="email" label="Email" type="email" />
      </Disclosure>
      <p className="muted">
        {policy.smtp_configured
          ? tr(
              "Укажите email, чтобы при необходимости сбросить пароль самостоятельно. Замечания и баги принимаем в ",
              "Add an email to enable self-service password recovery. Report feedback and bugs in ",
            )
          : tr(
              "Открытая бета: сохраните пароль — восстановление по почте пока не доступно. Замечания и баги принимаем в ",
              "Open beta: save your password — email recovery is not available yet. Report feedback and bugs in ",
            )}
        <a
          href="https://github.com/goduni/unidone/issues"
          target="_blank"
          rel="noreferrer"
        >
          GitHub Issues
        </a>
        .
      </p>
    </ActionForm>
  );
}
