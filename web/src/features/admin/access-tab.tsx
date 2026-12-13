import { useState, type FormEvent, type ReactNode } from "react";
import { fileSize } from "../../shared/file-size";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Button, Feedback, Icon } from "../../shared/ui";
import {
  updateAdminSettings,
  type AdminSettingsPatch,
  type BannerTone,
  type InstanceOverview,
  type RegistrationMode,
} from "./api";
import { BYTES_PER_MIB, MAX_QUOTA_MIB, formatQuotaMib } from "./format";
import { registrationModeLabel } from "./overview-tab";

export function AccessTab({
  accountId,
  runtime,
  invitesSlot,
  onPolicyChanged,
  onBannerChanged,
}: {
  accountId: string;
  runtime: InstanceOverview["runtime"];
  invitesSlot: ReactNode;
  onPolicyChanged: () => void;
  onBannerChanged: () => void;
}) {
  const { tr } = useTr();
  const [busySection, setBusySection] = useState<
    null | "mode" | "limits" | "banner"
  >(null);
  const [error, setError] = useState("");
  const [savedNotice, setSavedNotice] = useState("");

  const initialUploadMib = String(runtime.upload_limit_mib);
  const initialQuotaMib = formatQuotaMib(runtime.default_user_quota_bytes);
  const limitsKey = JSON.stringify([
    runtime.upload_limit_mib,
    runtime.default_user_quota_bytes,
  ]);
  const bannerKey = JSON.stringify([
    runtime.banner?.version ?? 0,
    runtime.banner?.message ?? "",
    runtime.banner?.tone ?? "info",
    runtime.banner?.link_url ?? "",
    runtime.banner?.link_label ?? "",
  ]);
  const [syncedLimitsKey, setSyncedLimitsKey] = useState(limitsKey);
  const [syncedBannerKey, setSyncedBannerKey] = useState(bannerKey);
  const [uploadMib, setUploadMib] = useState(initialUploadMib);
  const [quotaMib, setQuotaMib] = useState(initialQuotaMib);
  const [bannerMsg, setBannerMsg] = useState(runtime.banner?.message ?? "");
  const [bannerTone, setBannerTone] = useState<BannerTone>(
    runtime.banner?.tone ?? "info",
  );
  const [bannerUrl, setBannerUrl] = useState(runtime.banner?.link_url ?? "");
  const [bannerLabel, setBannerLabel] = useState(
    runtime.banner?.link_label ?? "",
  );

  if (syncedLimitsKey !== limitsKey) {
    setSyncedLimitsKey(limitsKey);
    setUploadMib(initialUploadMib);
    setQuotaMib(initialQuotaMib);
  }
  if (syncedBannerKey !== bannerKey) {
    setSyncedBannerKey(bannerKey);
    setBannerMsg(runtime.banner?.message ?? "");
    setBannerTone(runtime.banner?.tone ?? "info");
    setBannerUrl(runtime.banner?.link_url ?? "");
    setBannerLabel(runtime.banner?.link_label ?? "");
  }

  const uploadChanged = uploadMib.trim() !== initialUploadMib;
  const quotaChanged = quotaMib.trim() !== initialQuotaMib;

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

  async function saveSettings(
    section: "mode" | "limits" | "banner",
    patch: AdminSettingsPatch,
    successMessage: string,
    onSuccess?: () => void,
  ) {
    if (busySection) return;
    setBusySection(section);
    setError("");
    setSavedNotice("");
    try {
      await updateAdminSettings(accountId, patch);
      onSuccess?.();
      setSavedNotice(successMessage);
      onPolicyChanged();
      if (section === "banner") onBannerChanged();
    } catch (cause) {
      setError(problem(cause));
    } finally {
      setBusySection(null);
    }
  }

  function submitLimits(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!uploadChanged && !quotaChanged) return;
    const patch: AdminSettingsPatch = {};
    if (uploadChanged) {
      const parsedMib = Number(uploadMib.trim());
      if (!Number.isInteger(parsedMib) || parsedMib < 1 || parsedMib > 512) {
        setError(
          tr(
            "Лимит файла должен быть целым числом от 1 до 512 МБ.",
            "File size limit must be a whole number from 1 to 512 MiB.",
          ),
        );
        return;
      }
      patch.upload_limit_mib = parsedMib;
    }
    if (quotaChanged) {
      const trimmedQuota = quotaMib.trim();
      let quotaBytes: number | null = null;
      if (trimmedQuota !== "") {
        const parsedQuota = Number(trimmedQuota);
        if (
          !Number.isFinite(parsedQuota) ||
          parsedQuota < 0 ||
          parsedQuota > MAX_QUOTA_MIB
        ) {
          setError(
            tr(
              "Квота S3 должна быть от 0 до 1 048 576 МБ (1 ТБ) или пустой для снятия лимита.",
              "S3 quota must be between 0 and 1,048,576 MiB (1 TiB), or blank for unlimited.",
            ),
          );
          return;
        }
        quotaBytes = Math.round(parsedQuota * BYTES_PER_MIB);
      }
      patch.default_user_quota_bytes = quotaBytes;
    }
    void saveSettings(
      "limits",
      patch,
      tr(
        "Лимиты S3 сохранены и уже применяются к новым загрузкам.",
        "S3 limits saved and applied immediately to new uploads.",
      ),
    );
  }

  function submitBanner(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const trimmed = bannerMsg.trim();
    if (!trimmed) {
      setError(
        tr(
          "Введите текст объявления или нажмите «Снять баннер».",
          "Enter a banner message or click Clear banner.",
        ),
      );
      return;
    }
    const url = bannerUrl.trim() || null;
    void saveSettings(
      "banner",
      {
        banner: {
          message: trimmed,
          tone: bannerTone,
          link_url: url,
          link_label: url ? bannerLabel.trim() || null : null,
        },
      },
      tr(
        "Системный баннер опубликован для всех пользователей.",
        "Server banner published to all users.",
      ),
    );
  }

  return (
    <div className="admin-access">
      {error && <Feedback kind="error">{error}</Feedback>}
      {savedNotice && (
        <output className="admin-notice">
          <Icon name="check" size={14} />
          <span>{savedNotice}</span>
        </output>
      )}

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
              disabled={busySection !== null}
              onClick={() =>
                void saveSettings(
                  "mode",
                  { registration_mode: null },
                  tr(
                    "Режим регистрации сброшен к значению из .env.",
                    "Registration mode reset to .env default.",
                  ),
                )
              }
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
                data-disabled={busySection === "mode" || undefined}
              >
                <input
                  type="radio"
                  className="sr"
                  name="registration-mode"
                  value={option.value}
                  checked={active}
                  disabled={busySection !== null}
                  onChange={() => {
                    if (!active || !runtime.registration_mode_overridden) {
                      void saveSettings(
                        "mode",
                        { registration_mode: option.value },
                        tr(
                          "Режим регистрации обновлён: {mode}.",
                          "Registration mode updated to {mode}.",
                          { mode: option.title },
                        ),
                      );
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
      </section>

      <section className="admin-panel">
        <div className="admin-panel-head">
          <div>
            <h2>{tr("Лимиты S3 и квоты", "S3 upload limits & quotas")}</h2>
            <p className="admin-panel-desc">
              {tr(
                "Ограничения действуют сразу для всех загрузок. Для отдельных пользователей квоту можно переопределить во вкладке «Пользователи».",
                "Limits apply immediately to new uploads. Per-user quotas can be overridden in the Users tab.",
              )}
            </p>
          </div>
          {runtime.upload_limit_overridden && (
            <Button
              variant="quiet"
              disabled={busySection !== null}
              onClick={() =>
                void saveSettings(
                  "limits",
                  { upload_limit_mib: null },
                  tr(
                    "Лимит размера файла сброшен к .env.",
                    "File upload limit reset to .env default.",
                  ),
                  () => setUploadMib(String(runtime.env_upload_limit_mib)),
                )
              }
            >
              {tr("Лимит из .env", "Reset file limit")}
            </Button>
          )}
        </div>

        <form className="admin-limits-form" onSubmit={submitLimits}>
          <div className="admin-form-grid">
            <label>
              <span>
                {tr("Макс. размер одного файла (МБ)", "Max single file (MiB)")}
              </span>
              <input
                type="number"
                min={1}
                max={Math.max(512, runtime.upload_limit_mib)}
                step={1}
                value={uploadMib}
                onChange={(e) => setUploadMib(e.target.value)}
                required
              />
              <small>
                {tr(
                  "По умолчанию из .env: {mib} МБ",
                  "Default in .env: {mib} MiB",
                  {
                    mib: runtime.env_upload_limit_mib,
                  },
                )}
              </small>
            </label>

            <label>
              <span>
                {tr(
                  "Квота S3 на пользователя по умолчанию (МБ)",
                  "Default per-user S3 quota (MiB)",
                )}
              </span>
              <input
                type="number"
                min={0}
                max={MAX_QUOTA_MIB}
                step="any"
                value={quotaMib}
                onChange={(e) => setQuotaMib(e.target.value)}
                placeholder={tr("Без лимита", "Unlimited")}
              />
              <small>
                {runtime.default_user_quota_bytes !== null
                  ? tr("Сейчас: {size}", "Current: {size}", {
                      size: fileSize(runtime.default_user_quota_bytes),
                    })
                  : tr(
                      "Оставьте пустым, чтобы не ограничивать объём.",
                      "Leave blank for unlimited storage.",
                    )}
              </small>
            </label>
          </div>

          <div className="admin-form-actions">
            <Button
              type="submit"
              variant="primary"
              disabled={
                busySection !== null || (!uploadChanged && !quotaChanged)
              }
              aria-busy={busySection === "limits" || undefined}
            >
              {tr("Сохранить лимиты", "Save limits")}
            </Button>
          </div>
        </form>
      </section>

      <section className="admin-panel">
        <div className="admin-panel-head">
          <div>
            <h2>{tr("Системный баннер", "Server announcement banner")}</h2>
            <p className="admin-panel-desc">
              {tr(
                "Показывается всем авторизованным пользователям в верхней части экрана. Каждый пользователь может скрыть его до следующего обновления текста.",
                "Shown at the top of the workspace to all signed-in users. Users can dismiss it until the next update.",
              )}
            </p>
          </div>
          {runtime.banner && (
            <Button
              variant="danger"
              disabled={busySection !== null}
              onClick={() =>
                void saveSettings(
                  "banner",
                  { banner: null },
                  tr("Системный баннер снят.", "Server banner cleared."),
                  () => {
                    setBannerMsg("");
                    setBannerTone("info");
                    setBannerUrl("");
                    setBannerLabel("");
                  },
                )
              }
            >
              {tr("Снять баннер", "Clear banner")}
            </Button>
          )}
        </div>

        {bannerMsg.trim() && (
          <div
            className="server-announcement admin-banner-preview"
            data-tone={bannerTone}
          >
            <div className="server-announcement-copy">
              <Icon
                name={bannerTone === "warning" ? "alert" : "bell"}
                size={15}
              />
              <span>{bannerMsg.trim()}</span>
              {bannerUrl.trim() && (
                <span className="server-announcement-link">
                  {bannerLabel.trim() || tr("Подробнее", "Learn more")}
                  <Icon name="arrow" size={13} />
                </span>
              )}
            </div>
          </div>
        )}

        <form className="admin-banner-form" onSubmit={submitBanner}>
          <label>
            <span>{tr("Текст объявления", "Announcement text")}</span>
            <input
              type="text"
              maxLength={280}
              value={bannerMsg}
              onChange={(e) => setBannerMsg(e.target.value)}
              placeholder={tr(
                "Например: Открытая бета Unidone — присылайте фидбек в чат",
                "e.g. Scheduled maintenance tonight at 23:00 UTC",
              )}
            />
          </label>

          <div className="admin-form-grid">
            <label>
              <span>{tr("Тон", "Tone")}</span>
              <select
                value={bannerTone}
                onChange={(e) =>
                  setBannerTone(
                    e.target.value === "warning" ? "warning" : "info",
                  )
                }
              >
                <option value="info">{tr("Информация", "Info")}</option>
                <option value="warning">
                  {tr("Предупреждение", "Warning")}
                </option>
              </select>
            </label>

            <label>
              <span>{tr("Ссылка (необязательно)", "Link URL (optional)")}</span>
              <input
                type="url"
                maxLength={500}
                value={bannerUrl}
                onChange={(e) => {
                  const next = e.target.value;
                  setBannerUrl(next);
                  if (!next.trim()) setBannerLabel("");
                }}
                placeholder="https://..."
              />
            </label>

            <label>
              <span>{tr("Текст ссылки", "Link label")}</span>
              <input
                type="text"
                maxLength={60}
                value={bannerLabel}
                onChange={(e) => setBannerLabel(e.target.value)}
                placeholder={tr("Подробнее", "Learn more")}
                disabled={!bannerUrl.trim()}
              />
            </label>
          </div>

          <div className="admin-form-actions">
            <Button
              type="submit"
              variant="primary"
              disabled={busySection !== null || !bannerMsg.trim()}
              aria-busy={busySection === "banner" || undefined}
            >
              {runtime.banner
                ? tr("Обновить баннер", "Update banner")
                : tr("Опубликовать баннер", "Publish banner")}
            </Button>
          </div>
        </form>
      </section>

      <section className="admin-invites-host">{invitesSlot}</section>
    </div>
  );
}
