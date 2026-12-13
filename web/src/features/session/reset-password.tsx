import { useState, type FormEvent } from "react";
import { object, str } from "../../shared/decode";
import { api, problem } from "../../shared/http";
import { LocaleSwitch, useTr } from "../../shared/i18n";
import { useRead } from "../../shared/read";
import { Theme } from "../../shared/theme";
import { Brand, Button, Feedback } from "../../shared/ui";

const resetPreview = object({
  name: str,
  login: str,
  expires_at: str,
});

export function ResetPassword({
  token,
  onDone,
  onBackToLanding,
}: {
  token: string;
  onDone: () => void;
  onBackToLanding?: (() => void) | undefined;
}) {
  const { tr } = useTr();
  const preview = useRead(
    token ? "password-reset:" + token : "",
    async (signal) => {
      if (!token) return null;
      return resetPreview(
        await api("/api/auth/password-reset/preview", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ token }),
          signal,
        }),
      );
    },
    Boolean(token),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [completed, setCompleted] = useState(false);
  const loading = Boolean(token) && preview.state.status === "loading";
  const loadedPreview =
    preview.state.status === "ready" ? preview.state.value : null;
  const loadError = !token
    ? tr(
        "Ссылка сброса пароля неполная. Попросите администратора выпустить новую.",
        "This password reset link is incomplete. Ask an administrator for a new one.",
      )
    : preview.state.status === "error"
      ? problem(preview.state.error)
      : "";

  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (busy) return;
    const fields = new FormData(e.currentTarget);
    const nextPassword = String(fields.get("password") ?? "");
    const confirmPassword = String(fields.get("confirm") ?? "");
    if (nextPassword.length < 8) {
      setError(
        tr(
          "Пароль должен содержать минимум 8 символов.",
          "Password must contain at least 8 characters.",
        ),
      );
      return;
    }
    if (nextPassword !== confirmPassword) {
      setError(tr("Пароли не совпадают.", "Passwords do not match."));
      return;
    }
    setBusy(true);
    setError("");
    try {
      await api("/api/auth/password-reset/complete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ token, new_password: nextPassword }),
      });
      setCompleted(true);
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="entry">
      <div className="entry-brand">
        {onBackToLanding ? (
          <a
            href="/"
            className="entry-brand-link"
            onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
              e.preventDefault();
              onBackToLanding();
            }}
          >
            <Brand />
          </a>
        ) : (
          <Brand />
        )}
        <div className="entry-actions actions">
          <LocaleSwitch />
          <Theme />
        </div>
      </div>
      <div className="entry-form">
        <h1>{tr("Новый пароль", "Reset password")}</h1>
        {completed ? (
          <>
            <output className="admin-notice">
              {tr(
                "Пароль обновлён. Все прежние сессии закрыты — войдите с новым паролем.",
                "Password updated. All previous sessions were signed out; sign in with your new password.",
              )}
            </output>
            <Button variant="primary" onClick={onDone}>
              {tr("Перейти ко входу", "Go to sign in")}
            </Button>
          </>
        ) : loading ? (
          <output>
            {tr("Проверяем ссылку сброса…", "Verifying reset link…")}
          </output>
        ) : loadError || !loadedPreview ? (
          <>
            <Feedback kind="error">
              {loadError ||
                tr(
                  "Ссылка сброса недействительна или устарела.",
                  "This reset link is invalid or has expired.",
                )}
            </Feedback>
            <button type="button" className="text-button" onClick={onDone}>
              {tr("Ко входу", "Back to sign in")}
            </button>
          </>
        ) : (
          <>
            <p>
              {tr(
                "Задайте новый пароль для аккаунта {name} (@{login}).",
                "Choose a new password for {name} (@{login}).",
                { name: loadedPreview.name, login: loadedPreview.login },
              )}
            </p>
            <form onSubmit={(e) => void submit(e)}>
              <label>
                {tr("Новый пароль", "New password")}
                <input
                  name="password"
                  type="password"
                  autoComplete="new-password"
                  minLength={8}
                  required
                />
              </label>
              <label>
                {tr("Повторите пароль", "Confirm password")}
                <input
                  name="confirm"
                  type="password"
                  autoComplete="new-password"
                  minLength={8}
                  required
                />
              </label>
              {error && <Feedback kind="error">{error}</Feedback>}
              <Button
                type="submit"
                variant="primary"
                disabled={busy}
                aria-busy={busy}
              >
                {tr("Сохранить пароль", "Save password")}
              </Button>
            </form>
            <button
              type="button"
              className="text-button"
              disabled={busy}
              onClick={onDone}
            >
              {tr("Ко входу", "Back to sign in")}
            </button>
          </>
        )}
      </div>
      <div className="entry-art" aria-hidden="true" />
    </main>
  );
}
