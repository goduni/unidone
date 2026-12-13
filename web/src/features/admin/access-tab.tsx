import { useState, type ReactNode } from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Button, Feedback, Icon } from "../../shared/ui";
import {
  updateRegistrationPolicy,
  type InstanceOverview,
  type RegistrationMode,
} from "./api";
import { registrationModeLabel } from "./overview-tab";

export function AccessTab({
  accountId,
  runtime,
  invitesSlot,
  onPolicyChanged,
}: {
  accountId: string;
  runtime: InstanceOverview["runtime"];
  invitesSlot: ReactNode;
  onPolicyChanged: () => void;
}) {
  const { tr } = useTr();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [savedNotice, setSavedNotice] = useState("");

  const modes: readonly {
    value: RegistrationMode;
    title: string;
    description: string;
  }[] = [
    {
      value: "open",
      title: tr("Открытая", "Open"),
      description: tr(
        "Любой посетитель может создать аккаунт самостоятельно. Приглашения по-прежнему работают и добавляют в нужные пространства.",
        "Anyone can register an account. Space invites still work and add users to starter spaces and projects.",
      ),
    },
    {
      value: "invite",
      title: tr("По приглашениям", "Invite-only"),
      description: tr(
        "Для регистрации нужен действующий код приглашения. Оптимально для команды или закрытой беты.",
        "New accounts require an active invite code. Recommended for teams and private servers.",
      ),
    },
    {
      value: "closed",
      title: tr("Закрытая", "Closed"),
      description: tr(
        "Новые регистрации полностью остановлены. Уже созданные аккаунты продолжают работать как обычно.",
        "All new registrations are blocked immediately. Existing accounts keep working normally.",
      ),
    },
  ];

  async function applyMode(next: RegistrationMode | null) {
    if (busy) return;
    setBusy(true);
    setError("");
    setSavedNotice("");
    try {
      const updated = await updateRegistrationPolicy(accountId, next);
      setSavedNotice(
        next === null
          ? tr(
              "Режим регистрации сброшен к значению из .env ({mode}).",
              "Registration mode reset to .env default ({mode}).",
              {
                mode: registrationModeLabel(
                  updated.effective_registration_mode,
                  tr,
                ),
              },
            )
          : tr(
              "Режим регистрации обновлён: {mode}. Изменение действует сразу.",
              "Registration mode updated to {mode}. Takes effect immediately.",
              {
                mode: registrationModeLabel(
                  updated.effective_registration_mode,
                  tr,
                ),
              },
            ),
      );
      onPolicyChanged();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="admin-access">
      <section className="admin-panel">
        <div className="admin-panel-head">
          <div>
            <h2>{tr("Политика регистрации", "Registration policy")}</h2>
            <p className="admin-panel-desc">
              {tr(
                "Переключение применяется мгновенно для всех новых регистраций, без перезапуска сервера.",
                "Changes apply immediately to all new sign-ups with no server restart required.",
              )}
            </p>
          </div>
          {runtime.registration_mode_overridden && (
            <Button
              variant="quiet"
              disabled={busy}
              onClick={() => void applyMode(null)}
            >
              {tr("Сбросить к .env", "Reset to .env")}
            </Button>
          )}
        </div>

        <fieldset
          className="admin-policy-grid"
          aria-label={tr("Режим регистрации", "Registration mode")}
        >
          {modes.map((option) => {
            const active = runtime.effective_registration_mode === option.value;
            return (
              <label
                key={option.value}
                className="admin-policy-card"
                data-active={active || undefined}
                data-disabled={busy || undefined}
              >
                <input
                  type="radio"
                  className="sr"
                  name="registration-mode"
                  value={option.value}
                  checked={active}
                  disabled={busy}
                  onChange={() => {
                    if (!active || !runtime.registration_mode_overridden) {
                      void applyMode(option.value);
                    }
                  }}
                />
                <span className="admin-policy-head">
                  <strong>{option.title}</strong>
                  <span className="admin-policy-check" aria-hidden="true">
                    {active && <Icon name="check" size={13} />}
                  </span>
                </span>
                <span className="admin-policy-copy">{option.description}</span>
              </label>
            );
          })}
        </fieldset>

        <div className="admin-policy-footer">
          <span>
            {tr("Значение по умолчанию из .env:", "Default from .env:")}{" "}
            <b>{registrationModeLabel(runtime.env_registration_mode, tr)}</b>
          </span>
          {runtime.registration_mode_overridden && (
            <span className="admin-pill" data-tone="accent">
              {tr("Переопределено на сервере", "Overridden on server")}
            </span>
          )}
        </div>

        {error && <Feedback kind="error">{error}</Feedback>}
        {savedNotice && (
          <output className="admin-notice">
            <Icon name="check" size={14} />
            <span>{savedNotice}</span>
          </output>
        )}
      </section>

      <section className="admin-invites-host">{invitesSlot}</section>
    </div>
  );
}
