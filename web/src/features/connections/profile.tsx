import { useState } from "react";
import { ActionForm } from "../../shared/forms";
import { api, ApiError, problem } from "../../shared/http";
import { useTr, type Locale } from "../../shared/i18n";
import { accountProfile, saveAccountLocale } from "../../shared/profile";
import { InlineField } from "../../shared/inline-field";
import { Feedback, Icon } from "../../shared/ui";

import { AvatarFile } from "../../shared/avatar-file";
export type ProfileProps = {
  account: string;
  name: string;
  login: string;
  avatarUrl: string | null;
  changed: () => void;
};

export function Profile({
  account,
  name,
  login,
  avatarUrl,
  changed,
}: ProfileProps) {
  const { locale, tr } = useTr();
  const [savingLocale, setSavingLocale] = useState(false);
  const [localeError, setLocaleError] = useState("");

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
