import { useState } from "react";
import { FormDialog } from "../../shared/form-dialog";
import { Icon, IconButton } from "../../shared/ui";
import { Disclosure } from "../../shared/controls";
import { list, oneOf, object, count, bool } from "../../shared/decode";
import { api } from "../../shared/http";
import { ActionForm, optional } from "../../shared/forms";
import { tr, useTr, type Locale } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";

const allCategories = [
  "comments",
  "status",
  "moves",
  "content",
  "files",
  "subtasks",
  "deadlines",
] as const;
type CategoryKey = (typeof allCategories)[number];
const categoryLabels: Record<Locale, Record<CategoryKey, string>> = {
  ru: {
    comments: "Комментарии",
    status: "Завершённость",
    moves: "Перемещения",
    content: "Содержание",
    files: "Вложения",
    subtasks: "Подзадачи",
    deadlines: "Сроки",
  },
  en: {
    comments: "Comments",
    status: "Completion",
    moves: "Moves",
    content: "Content",
    files: "Attachments",
    subtasks: "Subtasks",
    deadlines: "Deadlines",
  },
};
const category = oneOf(...allCategories);
export const preference = object({
  categories: list(category),
  warning_minutes: (v: unknown) => {
    if (v == null) return null;
    const minutes = count(v);
    if (minutes < 1 || minutes > 525600)
      throw new Error(
        tr(
          "Не удалось прочитать время предупреждения.",
          "Could not read warning time.",
        ),
      );
    return minutes;
  },
});
const team = object({ team_changes: bool });
function subscription(operation: string, scope: object, signal?: AbortSignal) {
  return api("/api/notification-subscriptions", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ operation, ...scope }),
    ...(signal ? { signal } : {}),
  });
}
type Preference = ReturnType<typeof preference>;
type Mode = "all" | "custom" | "none";
function modeFor(selected: readonly CategoryKey[]): Mode {
  if (!selected.length) return "none";
  return allCategories.every((key) => selected.includes(key))
    ? "all"
    : "custom";
}

function SubscriptionDialog({
  current,
  save,
  close,
}: {
  current: Preference;
  save: (next: Preference) => Promise<void>;
  close: () => void;
}) {
  const { locale, tr: t } = useTr();
  const [mode, setMode] = useState(modeFor(current.categories));
  const [selected, select] = useState(current.categories);
  return (
    <FormDialog
      title={t("Настройки подписки", "Subscription settings")}
      label={t("Сохранить", "Save")}
      close={close}
      canSubmit={mode !== "custom" || selected.length > 0}
      submit={async (form) => {
        const warning = optional(form, "warning");
        await save({
          categories:
            mode === "all"
              ? [...allCategories]
              : mode === "none"
                ? []
                : selected,
          warning_minutes: warning === null ? null : Number(warning),
        });
      }}
    >
      <fieldset className="subscription-modes">
        <legend>{t("Изменения задачи", "Task changes")}</legend>
        {(
          [
            ["all", t("Все категории", "All categories")],
            ["custom", t("Выбрать события", "Choose events")],
            [
              "none",
              t("Только личные уведомления", "Personal notifications only"),
            ],
          ] as const
        ).map(([value, label]) => (
          <label key={value} className="tick">
            <input
              type="radio"
              name="mode"
              value={value}
              checked={mode === value}
              onChange={() => setMode(value)}
            />
            {label}
          </label>
        ))}
      </fieldset>
      {mode === "custom" && (
        <fieldset className="subscription-events">
          <legend className="sr">
            {t("События подписки", "Subscription events")}
          </legend>
          {allCategories.map((key) => (
            <label key={key} className="tick">
              <input
                type="checkbox"
                checked={selected.includes(key)}
                onChange={(e) =>
                  select(
                    e.target.checked
                      ? [...selected, key]
                      : selected.filter((c) => c !== key),
                  )
                }
              />
              {categoryLabels[locale][key]}
            </label>
          ))}
        </fieldset>
      )}
      <label>
        {t("Предупредить до срока, минут", "Warn before deadline, minutes")}
        <input
          name="warning"
          type="number"
          min="1"
          max="525600"
          step="1"
          defaultValue={current.warning_minutes ?? ""}
          placeholder={t("По умолчанию", "Default")}
        />
      </label>
    </FormDialog>
  );
}

export function SubscriptionControls({
  initial,
  save,
}: {
  initial: Preference;
  save: (next: Preference) => Promise<Preference>;
}) {
  const { tr: t } = useTr();
  const [current, setCurrent] = useState(initial);
  const [configuring, configure] = useState(false);
  const [busy, setBusy] = useState(false);
  const mode = modeFor(current.categories);
  async function update(next: Preference) {
    setCurrent(await save(next));
  }
  return (
    <>
      <div className="notification-heading">
        <h2>
          <Icon name="bell" />
          {t("Подписка", "Subscription")}
        </h2>
        <IconButton
          label={t("Настройки подписки", "Subscription settings")}
          icon="settings"
          disabled={busy}
          aria-haspopup="dialog"
          onClick={() => configure(true)}
        />
      </div>
      <p className="subscription-state" aria-live="polite">
        {mode === "all"
          ? t("Все категории событий", "All event categories")
          : mode === "custom"
            ? t(
                "Выбранные события · {selected} из {total}",
                "Selected events · {selected} of {total}",
                {
                  selected: current.categories.length,
                  total: allCategories.length,
                },
              )
            : current.warning_minutes !== null
              ? t(
                  "Уведомления о сроке и удалении",
                  "Deadline and deletion alerts",
                )
              : t("Без подписки", "Not subscribed")}
        {current.warning_minutes !== null && (
          <small>
            {t("За {minutes} мин. до срока", "{minutes} min before deadline", {
              minutes: current.warning_minutes,
            })}
          </small>
        )}
      </p>
      <ActionForm
        className="subscription-toggle"
        variant="secondary"
        onBusy={setBusy}
        label={
          mode === "all"
            ? t("Отписаться от задачи", "Unsubscribe from task")
            : mode === "custom"
              ? t("Подписаться на все категории", "Subscribe to all categories")
              : t("Подписаться на задачу", "Subscribe to task")
        }
        submit={() =>
          update({
            warning_minutes: mode === "all" ? null : current.warning_minutes,
            categories: mode === "all" ? [] : [...allCategories],
          })
        }
      />
      {configuring && (
        <SubscriptionDialog
          current={current}
          save={update}
          close={() => configure(false)}
        />
      )}
    </>
  );
}
export function TaskPreferences({
  spaceId,
  taskKey,
}: {
  spaceId: string;
  taskKey: string;
}) {
  const { tr: t } = useTr();
  const scope = { space_id: spaceId, task_key: taskKey };
  const key = spaceId + "/" + taskKey;
  const data = useRead(key, (s) =>
    subscription("get_task", scope, s).then(preference),
  );
  return (
    <section
      className="task-subscription"
      aria-label={t("Подписка на задачу", "Task subscription")}
    >
      <Result data={data}>
        {(current) => (
          <SubscriptionControls
            key={key}
            initial={current}
            save={(next) =>
              subscription("set_task", { ...scope, ...next }).then(preference)
            }
          />
        )}
      </Result>
    </section>
  );
}
export function TeamPreferences({
  spaceId,
  projectKey,
}: {
  spaceId: string;
  projectKey?: string;
}) {
  const { tr: t } = useTr();
  const scope = {
    space_id: spaceId,
    ...(projectKey ? { project_key: projectKey } : {}),
  };
  const data = useRead(spaceId + "/" + (projectKey ?? ""), (s) =>
    subscription("get_team", scope, s).then(team),
  );
  return (
    <Disclosure
      label={t("Мои уведомления о команде", "My team notifications")}
      icon="bell"
    >
      <Result data={data}>
        {(p) => (
          <ActionForm
            label={t(
              "Сохранить уведомления о команде",
              "Save team notifications",
            )}
            submit={(form) =>
              subscription("set_team", {
                ...scope,
                enabled: form.has("enabled"),
              }).then(team)
            }
            committed={data.reload}
          >
            <label>
              <input
                type="checkbox"
                name="enabled"
                defaultChecked={p.team_changes}
              />
              {projectKey
                ? t("Изменения участников проекта", "Project member changes")
                : t(
                    "Изменения участников пространства",
                    "Space member changes",
                  )}
            </label>
          </ActionForm>
        )}
      </Result>
    </Disclosure>
  );
}
