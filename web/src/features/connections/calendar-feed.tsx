import { useEffect, useRef, useState } from "react";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import { Button, Dialog, Feedback, Icon } from "../../shared/ui";
import {
  getCalendarFeed,
  issueCalendarFeed,
  resolveCalendarFeedUrl,
  revokeCalendarFeed,
  updateCalendarFeed,
  type CalendarFeedScope,
  type CalendarFeedStatus,
  type IssuedCalendarFeed,
} from "./account-api";

function CalendarFeedOptions({
  scope,
  includeReminders,
  disabled,
  onScopeChange,
  onRemindersChange,
}: {
  scope: CalendarFeedScope;
  includeReminders: boolean;
  disabled: boolean;
  onScopeChange: (next: CalendarFeedScope) => void;
  onRemindersChange: (next: boolean) => void;
}) {
  const { tr } = useTr();
  return (
    <div className="calendar-feed-controls">
      <div className="calendar-feed-scope-row">
        <span>{tr("Задачи в календаре", "Tasks in calendar")}</span>
        <fieldset
          className="scope-toggle"
          disabled={disabled}
          aria-label={tr("Какие сроки выгружать", "Which deadlines to include")}
        >
          <button
            type="button"
            aria-pressed={scope === "mine"}
            onClick={() => onScopeChange("mine")}
          >
            {tr("Мои", "Mine")}
          </button>
          <button
            type="button"
            aria-pressed={scope === "all"}
            onClick={() => onScopeChange("all")}
          >
            {tr("Все проекты", "All projects")}
          </button>
        </fieldset>
      </div>
      <label className="calendar-feed-check">
        <input
          type="checkbox"
          checked={includeReminders}
          disabled={disabled}
          onChange={(event) => onRemindersChange(event.target.checked)}
        />
        <span>
          {tr("Включать личные напоминания", "Include personal reminders")}
        </span>
      </label>
    </div>
  );
}

function IssuedFeedSecret({
  issued,
  onHide,
}: {
  issued: IssuedCalendarFeed;
  onHide: () => void;
}) {
  const { tr } = useTr();
  const [copyMessage, setCopyMessage] = useState("");
  const feedUrl = resolveCalendarFeedUrl(
    issued,
    typeof location === "undefined" ? "" : location.origin,
  );

  async function copyUrl() {
    try {
      await navigator.clipboard.writeText(feedUrl);
      setCopyMessage(tr("Ссылка скопирована", "Link copied"));
    } catch {
      setCopyMessage(
        tr(
          "Выделите ссылку и скопируйте вручную.",
          "Select the link and copy it manually.",
        ),
      );
    }
  }

  return (
    <div className="secret calendar-feed-secret">
      <label>
        {tr(
          "Секретная ссылка подписки (.ics)",
          "Secret subscription link (.ics)",
        )}
        <input
          readOnly
          autoComplete="off"
          spellCheck={false}
          value={feedUrl}
          onFocus={(event) => event.currentTarget.select()}
        />
      </label>
      <small>
        {tr(
          "Скопируйте ссылку сейчас и добавьте её в Apple Calendar, Google Calendar или Thunderbird. После закрытия или обновления страницы секрет больше не показывается.",
          "Copy this link now and subscribe in Apple Calendar, Google Calendar, or Thunderbird. For security, the secret URL is shown only once.",
        )}
      </small>
      <div className="profile-key-actions">
        <Button variant="primary" onClick={() => void copyUrl()}>
          <Icon name="copy" size={14} />
          {tr("Скопировать ссылку", "Copy link")}
        </Button>
        <Button variant="quiet" onClick={onHide}>
          {tr("Скрыть", "Hide")}
        </Button>
        <output>{copyMessage}</output>
      </div>
    </div>
  );
}

export function CalendarFeed({ account }: { account: string }) {
  const { intl, tr } = useTr();
  const sectionRef = useRef<HTMLElement>(null);
  const data = useRead(
    account + ":calendar-feed",
    (signal) => getCalendarFeed(account, signal),
    true,
  );
  const [draftScope, setDraftScope] = useState<CalendarFeedScope>("mine");
  const [draftReminders, setDraftReminders] = useState(true);
  const [shown, setShown] = useState<IssuedCalendarFeed | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmingRotate, setConfirmingRotate] = useState(false);
  const [notice, setNotice] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    const clearSecret = () => setShown(null);
    window.addEventListener("pagehide", clearSecret);
    return () => window.removeEventListener("pagehide", clearSecret);
  }, []);

  useEffect(() => {
    if (
      typeof location !== "undefined" &&
      new URLSearchParams(location.search).get("section") === "calendar"
    ) {
      sectionRef.current?.scrollIntoView({
        behavior: "smooth",
        block: "start",
      });
    }
  }, []);

  async function createOrRotate(
    scope: CalendarFeedScope,
    includeReminders: boolean,
    isRotation: boolean,
  ) {
    setBusy(true);
    setNotice(null);
    try {
      const issued = await issueCalendarFeed(account, {
        scope,
        include_reminders: includeReminders,
      });
      setShown(issued);
      setConfirmingRotate(false);
      setNotice({
        kind: "ok",
        text: isRotation
          ? tr(
              "Новая ссылка создана. Предыдущая ссылка сразу перестала работать.",
              "New link created. The previous link stopped working immediately.",
            )
          : tr("Ссылка календаря создана.", "Calendar link created."),
      });
      data.reload();
    } catch (cause) {
      setNotice({ kind: "error", text: problem(cause) });
    } finally {
      setBusy(false);
    }
  }

  async function savePatch(
    current: CalendarFeedStatus,
    patch: { scope?: CalendarFeedScope; include_reminders?: boolean },
  ) {
    if (
      (patch.scope === undefined || patch.scope === current.scope) &&
      (patch.include_reminders === undefined ||
        patch.include_reminders === current.include_reminders)
    ) {
      return;
    }
    setBusy(true);
    setNotice(null);
    try {
      await updateCalendarFeed(account, patch);
      setNotice({
        kind: "ok",
        text: tr(
          "Настройки фида обновлены. Текущая ссылка осталась прежней.",
          "Feed settings updated. Your existing link stays active.",
        ),
      });
      data.reload();
    } catch (cause) {
      setNotice({ kind: "error", text: problem(cause) });
    } finally {
      setBusy(false);
    }
  }

  async function disableFeed() {
    setBusy(true);
    setNotice(null);
    try {
      await revokeCalendarFeed(account);
      setShown(null);
      setNotice({
        kind: "ok",
        text: tr(
          "Подписка отключена. Прежняя ссылка больше не отвечает.",
          "Subscription disabled. The previous link is no longer active.",
        ),
      });
      data.reload();
    } catch (cause) {
      setNotice({ kind: "error", text: problem(cause) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      id="calendar-feed"
      ref={sectionRef}
      aria-labelledby="calendar-feed-heading"
    >
      <div className="profile-section-head">
        <h2 id="calendar-feed-heading">
          <Icon name="calendar" />
          {tr("Календарь (.ics)", "Calendar (.ics)")}
        </h2>
      </div>
      <p className="profile-section-note">
        {tr(
          "Отзываемая ссылка только для чтения: подпишитесь на сроки открытых задач и личные напоминания в Apple Calendar, Google Calendar или Thunderbird.",
          "Revocable read-only feed: subscribe to open task deadlines and personal reminders in Apple Calendar, Google Calendar, or Thunderbird.",
        )}
      </p>
      {shown && (
        <IssuedFeedSecret issued={shown} onHide={() => setShown(null)} />
      )}
      {notice &&
        (notice.kind === "error" ? (
          <Feedback kind="error">{notice.text}</Feedback>
        ) : (
          <output className="channel-alert" data-kind="ok">
            <Icon name="check" size={13} />
            <span>{notice.text}</span>
          </output>
        ))}
      <Result data={data}>
        {(feed) =>
          feed ? (
            <div className="calendar-feed-panel">
              <div className="calendar-feed-meta">
                <b>{tr("Подписка активна", "Subscription active")}</b>
                <small>
                  {tr("Создана", "Created")}{" "}
                  <time dateTime={feed.created_at}>
                    {new Date(feed.created_at).toLocaleString(intl, {
                      dateStyle: "medium",
                      timeStyle: "short",
                    })}
                  </time>
                </small>
              </div>
              <CalendarFeedOptions
                scope={feed.scope}
                includeReminders={feed.include_reminders}
                disabled={busy}
                onScopeChange={(next) => void savePatch(feed, { scope: next })}
                onRemindersChange={(next) =>
                  void savePatch(feed, { include_reminders: next })
                }
              />
              <div className="profile-key-actions calendar-feed-actions">
                <Button
                  variant="secondary"
                  disabled={busy}
                  onClick={() => setConfirmingRotate(true)}
                >
                  <Icon name="refresh" size={14} />
                  {tr("Перевыпустить ссылку", "Rotate link")}
                </Button>
                <Button
                  variant="danger"
                  disabled={busy}
                  onClick={() => void disableFeed()}
                >
                  {tr("Отключить", "Disable")}
                </Button>
              </div>
              {confirmingRotate && (
                <Dialog
                  title={tr(
                    "Перевыпустить ссылку (.ics)?",
                    "Rotate (.ics) link?",
                  )}
                  close={() => {
                    if (!busy) setConfirmingRotate(false);
                  }}
                >
                  <p>
                    {tr(
                      "Старая ссылка немедленно перестанет работать. Потребуется обновить адрес подписки в ваших календарных приложениях.",
                      "The previous link will stop working immediately. You will need to update the subscription URL in your calendar apps.",
                    )}
                  </p>
                  <div className="profile-key-actions">
                    <Button
                      variant="primary"
                      disabled={busy}
                      aria-busy={busy || undefined}
                      onClick={() =>
                        void createOrRotate(
                          feed.scope,
                          feed.include_reminders,
                          true,
                        )
                      }
                    >
                      {tr("Перевыпустить", "Rotate")}
                    </Button>
                    <Button
                      variant="quiet"
                      disabled={busy}
                      onClick={() => setConfirmingRotate(false)}
                    >
                      {tr("Отмена", "Cancel")}
                    </Button>
                  </div>
                </Dialog>
              )}
            </div>
          ) : (
            <div className="calendar-feed-panel">
              <CalendarFeedOptions
                scope={draftScope}
                includeReminders={draftReminders}
                disabled={busy}
                onScopeChange={setDraftScope}
                onRemindersChange={setDraftReminders}
              />
              <div className="profile-key-actions calendar-feed-actions">
                <Button
                  variant="primary"
                  disabled={busy}
                  aria-busy={busy || undefined}
                  onClick={() =>
                    void createOrRotate(draftScope, draftReminders, false)
                  }
                >
                  <Icon name="link" size={14} />
                  {tr("Создать ссылку (.ics)", "Generate (.ics) link")}
                </Button>
              </div>
            </div>
          )
        }
      </Result>
    </section>
  );
}
