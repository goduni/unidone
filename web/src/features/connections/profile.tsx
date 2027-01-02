import { useState, type FormEvent } from "react";
import { ActionForm } from "../../shared/forms";
import { api, ApiError, problem } from "../../shared/http";
import { useTr, type Locale } from "../../shared/i18n";
import { accountProfile, saveAccountLocale } from "../../shared/profile";
import { InlineField } from "../../shared/inline-field";
import { useRead, Result } from "../../shared/read";
import { Button, Feedback, Icon } from "../../shared/ui";
import {
  listSessions,
  revokeOtherSessions,
  revokeSession,
} from "./account-api";

import { AvatarFile } from "../../shared/avatar-file";
export type ProfileProps = {
  account: string;
  name: string;
  login: string;
  email?: string | null;
  avatarUrl: string | null;
  changed: () => void;
};

export function Profile({
  account,
  name,
  login,
  email = null,
  avatarUrl,
  changed,
}: ProfileProps) {
  const { locale, tr } = useTr();
  const [savingLocale, setSavingLocale] = useState(false);
  const [localeError, setLocaleError] = useState("");
  const currentEmail = email ?? "";
  const [previousEmail, setPreviousEmail] = useState(currentEmail);
  const [emailDraft, setEmailDraft] = useState(currentEmail);
  const [savingEmail, setSavingEmail] = useState(false);
  const [emailError, setEmailError] = useState("");
  const [emailNotice, setEmailNotice] = useState("");

  if (previousEmail !== currentEmail) {
    setPreviousEmail(currentEmail);
    setEmailDraft(currentEmail);
  }

  async function upload(image: Blob) {
    accountProfile(
      await api("/api/auth/avatar", {
        method: "PUT",
        headers: {
          "Content-Type": "image/png",
          "X-Unidone-Account": account,
        },
        body: image,
      }),
    );
    changed();
  }

  async function changeLocale(next: Locale) {
    if (next === locale) return;
    setSavingLocale(true);
    setLocaleError("");
    try {
      await saveAccountLocale(account, next);
      changed();
    } catch (cause) {
      setLocaleError(problem(cause));
    } finally {
      setSavingLocale(false);
    }
  }

  async function commitEmail(next: string | null) {
    setSavingEmail(true);
    setEmailError("");
    setEmailNotice("");
    try {
      const updated = accountProfile(
        await api("/api/auth/profile", {
          method: "PATCH",
          headers: {
            "Content-Type": "application/json",
            "X-Unidone-Account": account,
          },
          body: JSON.stringify({ email: next }),
        }),
      );
      const saved = updated.email ?? "";
      setPreviousEmail(saved);
      setEmailDraft(saved);
      setEmailNotice(
        saved
          ? tr("Email сохранён.", "Email saved.")
          : tr("Email удалён.", "Email removed."),
      );
      changed();
    } catch (cause) {
      setEmailError(problem(cause));
    } finally {
      setSavingEmail(false);
    }
  }

  function submitEmail(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = emailDraft.trim();
    if (trimmed === currentEmail) return;
    void commitEmail(trimmed ? trimmed : null);
  }

  const emailDirty = emailDraft.trim() !== currentEmail;

  return (
    <section className="profile-identity" aria-labelledby="identity-heading">
      <h2 id="identity-heading">
        <Icon name="person" />
        {tr("Личные данные", "Personal details")}
      </h2>
      <div className="profile-person">
        <AvatarFile
          label={tr("Изменить фото", "Change photo")}
          name={name}
          src={avatarUrl}
          save={upload}
        />
        <div>
          <InlineField
            label={tr("Отображаемое имя", "Display name")}
            required
            value={name}
            save={async (value) => {
              accountProfile(
                await api("/api/auth/profile", {
                  method: "PATCH",
                  headers: {
                    "Content-Type": "application/json",
                    "X-Unidone-Account": account,
                  },
                  body: JSON.stringify({ name: value.trim() }),
                }),
              );
              changed();
            }}
          />
          <span className="profile-login">@{login}</span>
        </div>
      </div>
      <label className="profile-locale">
        <span>{tr("Язык интерфейса", "Interface language")}</span>
        <select
          value={locale}
          disabled={savingLocale}
          aria-busy={savingLocale || undefined}
          onChange={(e) => {
            const next = e.target.value;
            if (next === "ru" || next === "en") void changeLocale(next);
          }}
        >
          <option value="ru">Русский</option>
          <option value="en">English</option>
        </select>
      </label>
      {localeError && <Feedback kind="error">{localeError}</Feedback>}
      <form className="profile-email" noValidate onSubmit={submitEmail}>
        <label>
          <span>{tr("Электронная почта", "Email")}</span>
          <div className="profile-email-row">
            <input
              type="email"
              name="email"
              inputMode="email"
              autoComplete="email"
              placeholder="name@example.com"
              value={emailDraft}
              disabled={savingEmail}
              onChange={(e) => {
                setEmailDraft(e.target.value);
                setEmailError("");
                setEmailNotice("");
              }}
            />
            <Button
              type="submit"
              variant="secondary"
              disabled={savingEmail || !emailDirty}
              aria-busy={savingEmail || undefined}
            >
              {tr("Сохранить", "Save")}
            </Button>
            {currentEmail && (
              <Button
                variant="quiet"
                disabled={savingEmail}
                onClick={() => void commitEmail(null)}
              >
                {tr("Очистить", "Clear")}
              </Button>
            )}
          </div>
        </label>
        <small>
          {tr(
            "Используется для сброса пароля и почтовых уведомлений.",
            "Used for password reset and email notifications.",
          )}
        </small>
        {emailError && <Feedback kind="error">{emailError}</Feedback>}
        {emailNotice && <output>{emailNotice}</output>}
      </form>
    </section>
  );
}

export function Password({ account }: { account: string }) {
  const { tr } = useTr();
  const [saved, setSaved] = useState(false);
  return (
    <section className="profile-password" aria-labelledby="password-heading">
      <h2 id="password-heading">
        <Icon name="key" />
        {tr("Смена пароля", "Change password")}
      </h2>
      <ActionForm
        label={tr("Сохранить пароль", "Save password")}
        variant="secondary"
        submit={async (form) => {
          setSaved(false);
          if (form.get("next") !== form.get("confirm"))
            throw Error(
              tr("Новые пароли не совпадают.", "New passwords do not match."),
            );
          try {
            await api("/api/auth/password", {
              method: "PUT",
              headers: {
                "Content-Type": "application/json",
                "X-Unidone-Account": account,
              },
              body: JSON.stringify({
                current_password: form.get("current"),
                new_password: form.get("next"),
              }),
            });
          } catch (error) {
            if (
              error instanceof ApiError &&
              error.code === "invalid_credentials"
            )
              throw Error(
                tr("Проверьте текущий пароль.", "Check your current password."),
              );
            throw error;
          }
        }}
        done={() => setSaved(true)}
      >
        <label>
          {tr("Текущий пароль", "Current password")}
          <input
            required
            name="current"
            type="password"
            autoComplete="current-password"
          />
        </label>
        <label>
          {tr("Новый пароль", "New password")}
          <input
            required
            minLength={8}
            name="next"
            type="password"
            autoComplete="new-password"
          />
        </label>
        <label>
          {tr("Повторите новый пароль", "Confirm new password")}
          <input
            required
            minLength={8}
            name="confirm"
            type="password"
            autoComplete="new-password"
          />
        </label>
        <small>
          {tr(
            "Минимум 8 символов. После смены пароля на других устройствах потребуется войти снова.",
            "At least 8 characters. After changing your password, you will need to sign in again on other devices.",
          )}
        </small>
      </ActionForm>
      {saved && <output>{tr("Пароль изменён.", "Password updated.")}</output>}
    </section>
  );
}

function detectBrowser(agent: string): string | null {
  if (/Edg\//.test(agent)) return "Edge";
  if (/OPR\//.test(agent)) return "Opera";
  if (/Firefox\//.test(agent)) return "Firefox";
  if (/Chromium\//.test(agent)) return "Chromium";
  if (/Chrome\//.test(agent)) return "Chrome";
  if (/Safari\//.test(agent)) return "Safari";
  if (/curl\//i.test(agent)) return "curl";
  return null;
}

function detectOs(agent: string): string | null {
  if (/iPhone|iPad|iPod/.test(agent)) return "iOS";
  if (/Android/.test(agent)) return "Android";
  if (/Mac OS X|Macintosh/.test(agent)) return "macOS";
  if (/Windows/.test(agent)) return "Windows";
  if (/Linux/.test(agent)) return "Linux";
  return null;
}

function describeSessionAgent(agent: string | null, fallback: string): string {
  const trimmed = agent?.trim();
  if (!trimmed) return fallback;
  const browser = detectBrowser(trimmed);
  const os = detectOs(trimmed);
  if (browser && os) return `${browser} · ${os}`;
  if (browser) return browser;
  if (os) return os;
  return trimmed.length > 60 ? `${trimmed.slice(0, 59)}…` : trimmed;
}

export function ActiveSessions({ account }: { account: string }) {
  const { intl, tr } = useTr();
  const data = useRead(
    account,
    (signal) => listSessions(account, signal),
    true,
  );
  const [notice, setNotice] = useState("");
  const items = data.state.status === "ready" ? data.state.value : [];
  const otherCount = items.filter((session) => !session.is_current).length;

  function formatDate(iso: string) {
    return new Date(iso).toLocaleString(intl, {
      dateStyle: "medium",
      timeStyle: "short",
    });
  }

  return (
    <section className="profile-sessions" aria-labelledby="sessions-heading">
      <div className="profile-section-head">
        <h2 id="sessions-heading">
          <Icon name="shield" />
          {tr("Активные сессии", "Active sessions")}
        </h2>
        {otherCount > 0 && (
          <ActionForm
            label={tr(
              "Выйти на всех других устройствах",
              "Sign out on all other devices",
            )}
            variant="danger"
            submit={() => revokeOtherSessions(account)}
            committed={() => {
              setNotice(
                tr(
                  "Все остальные сессии завершены.",
                  "All other sessions have been signed out.",
                ),
              );
              data.reload();
            }}
          />
        )}
      </div>
      {notice && <output className="profile-sessions-notice">{notice}</output>}
      <Result data={data}>
        {(sessions) =>
          sessions.length ? (
            <ul>
              {sessions.map((session) => (
                <li key={session.id} className="profile-entry">
                  <div>
                    <b title={session.user_agent ?? undefined}>
                      {describeSessionAgent(
                        session.user_agent,
                        tr("Браузерная сессия", "Browser session"),
                      )}
                      {session.is_current && (
                        <span className="session-current-badge">
                          {tr("Текущая", "Current")}
                        </span>
                      )}
                    </b>
                    <small>
                      {tr("Активность", "Last active")}:{" "}
                      <time dateTime={session.last_seen_at}>
                        {formatDate(session.last_seen_at)}
                      </time>
                    </small>
                    <small>
                      {tr("Создана", "Started")}{" "}
                      <time dateTime={session.created_at}>
                        {formatDate(session.created_at)}
                      </time>
                      {" · "}
                      {tr("до", "expires")}{" "}
                      <time dateTime={session.expires_at}>
                        {formatDate(session.expires_at)}
                      </time>
                    </small>
                  </div>
                  {!session.is_current && (
                    <ActionForm
                      label={tr("Завершить", "Sign out")}
                      variant="danger"
                      submit={() => revokeSession(account, session.id)}
                      committed={() => {
                        setNotice("");
                        data.reload();
                      }}
                    />
                  )}
                </li>
              ))}
            </ul>
          ) : (
            <Feedback kind="empty">
              {tr("Активных сессий нет.", "No active sessions.")}
            </Feedback>
          )
        }
      </Result>
    </section>
  );
}
