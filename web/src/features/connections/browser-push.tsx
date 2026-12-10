import { useState } from "react";
import {
  disablePush,
  enablePush,
  pushState,
  pushSupport,
  testPush,
} from "../../shared/browser-push";
import { ActionForm } from "../../shared/forms";
import { problem } from "../../shared/http";
import { useTr } from "../../shared/i18n";
import { useRead, Result } from "../../shared/read";
import { Button, Icon } from "../../shared/ui";

export function BrowserPush({ account }: { account: string }) {
  const { tr } = useTr();
  const unsupported = pushSupport();
  const data = useRead(account, (signal) =>
    unsupported ? Promise.resolve(null) : pushState(account, signal),
  );
  return (
    <section aria-labelledby="push-heading">
      <h2 id="push-heading">
        <Icon name="bell" />
        {tr("Уведомления на устройстве", "Device notifications")}
      </h2>
      {unsupported ? (
        <p>{unsupported}</p>
      ) : (
        <Result data={data}>
          {(state) => {
            if (!state || (!state.key && !state.enabled))
              return (
                <p>
                  {tr(
                    "Администратор сервера пока не настроил Web Push.",
                    "The server administrator has not configured Web Push yet.",
                  )}
                </p>
              );
            if (!state.enabled && Notification.permission === "denied")
              return (
                <p>
                  {tr(
                    "Уведомления заблокированы. Разрешите их в настройках сайта или установленного приложения.",
                    "Notifications are blocked. Allow them in your site or installed app settings.",
                  )}
                </p>
              );
            return (
              <PushToggle
                enabled={state.enabled}
                change={() =>
                  state.enabled
                    ? disablePush(account, state)
                    : enablePush(account, state)
                }
                test={
                  state.enabled ? () => testPush(account, state) : undefined
                }
                done={data.reload}
              />
            );
          }}
        </Result>
      )}
    </section>
  );
}

export function PushToggle({
  enabled,
  change,
  test,
  done,
}: {
  enabled: boolean;
  change: () => Promise<void>;
  test?: (() => Promise<{ ok: boolean; error: string | null }>) | undefined;
  done: () => void;
}) {
  const { tr } = useTr();
  const [testing, setTesting] = useState(false);
  const [notice, setNotice] = useState<{
    kind: "ok" | "error";
    text: string;
  } | null>(null);

  async function runTest() {
    if (!test || testing) return;
    setTesting(true);
    setNotice(null);
    try {
      const outcome = await test();
      setNotice(
        outcome.ok
          ? {
              kind: "ok",
              text: tr(
                "Тестовый пуш отправлен. Если баннер не появился, проверьте системные уведомления для браузера.",
                "Test push sent. If no banner appeared, check your browser's system notification settings.",
              ),
            }
          : {
              kind: "error",
              text:
                outcome.error ??
                tr(
                  "Не удалось отправить тестовое уведомление.",
                  "Failed to send test notification.",
                ),
            },
      );
      if (!outcome.ok) done();
    } catch (cause) {
      setNotice({ kind: "error", text: problem(cause) });
    } finally {
      setTesting(false);
    }
  }

  return (
    <div className="push-panel">
      <p>
        {enabled
          ? tr(
              "Включены на этом устройстве. Нажатие на уведомление откроет входящие.",
              "Enabled on this device. Clicking a notification opens your inbox.",
            )
          : tr(
              "Получайте уведомления из входящих, даже когда трекер закрыт.",
              "Receive inbox notifications even when the tracker is closed.",
            )}
      </p>
      <div className="push-actions">
        <ActionForm
          label={
            enabled
              ? tr("Отключить на этом устройстве", "Disable on this device")
              : tr("Включить на этом устройстве", "Enable on this device")
          }
          variant="secondary"
          submit={async () => {
            setNotice(null);
            await change();
          }}
          committed={done}
        />
        {enabled && test && (
          <Button
            variant="quiet"
            disabled={testing}
            aria-busy={testing}
            onClick={() => void runTest()}
          >
            {testing
              ? tr("Отправка…", "Sending…")
              : tr("Отправить тест", "Send test")}
          </Button>
        )}
      </div>
      {notice && (
        <output className="channel-alert" data-kind={notice.kind}>
          <Icon name={notice.kind === "ok" ? "check" : "alert"} size={13} />
          <span>{notice.text}</span>
        </output>
      )}
    </div>
  );
}
