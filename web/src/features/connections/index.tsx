export { PushToggle } from "./browser-push";
import { logout } from "../../shared/browser-push";
import { BrowserPush } from "./browser-push";
import { ConnectAssistantButton } from "../../shared/controls";
import { Button, Feedback, Icon } from "../../shared/ui";
import { useState } from "react";
import { ActionForm } from "../../shared/forms";
import { useTr } from "../../shared/i18n";
import { useRead, Result } from "../../shared/read";
import {
  Password,
  Profile,
  ActiveSessions,
  type ProfileProps,
} from "./profile";
import { connections, listTokens, accountRequest } from "./account-api";
import { Invites } from "./invites";
import { NotificationChannels } from "./channels";
import { CalendarFeed } from "./calendar-feed";
import { ServiceAccounts } from "./bots";
import { TokenDialog } from "./token-dialog";
export {
  connections,
  issueToken,
  listSessions,
  revokeOtherSessions,
  revokeSession,
  getCalendarFeed,
  issueCalendarFeed,
  updateCalendarFeed,
  revokeCalendarFeed,
  resolveCalendarFeedUrl,
} from "./account-api";
export {
  AcceptInviteDialog,
  Invites,
  InviteDialog,
  SpaceInvites,
  type FixedInviteSpace,
} from "./invites";
export { NotificationChannels } from "./channels";
function Tokens({ account }: { account: string }) {
  const { intl, tr } = useTr();
  const data = useRead(account, (signal) => listTokens(account, signal), true);
  const [creating, create] = useState(false);

  return (
    <section>
      <div className="profile-section-head">
        <h2>
          <Icon name="key" />
          {tr("API-ключи", "API tokens")}
        </h2>
        <Button variant="primary" onClick={() => create(true)}>
          <Icon name="plus" />
          {tr("Новый ключ", "New token")}
        </Button>
      </div>
      {creating && (
        <TokenDialog
          account={account}
          reload={data.reload}
          close={() => create(false)}
        />
      )}
      <Result data={data}>
        {(items) =>
          items.length ? (
            <ul>
              {items.map((item) => (
                <li key={item.id} className="profile-entry">
                  <div>
                    <b>{item.name}</b>
                    <small>
                      <code>{item.id}</code>
                    </small>
                    <small>
                      {tr("Создан", "Created")}{" "}
                      <time dateTime={item.created_at}>
                        {new Date(item.created_at).toLocaleString(intl, {
                          dateStyle: "medium",
                          timeStyle: "short",
                        })}
                      </time>
                    </small>
                  </div>
                  <ActionForm
                    label={tr("Отозвать ключ", "Revoke token")}
                    variant="danger"
                    submit={() =>
                      accountRequest(account, "tokens/" + item.id, "DELETE")
                    }
                    committed={data.reload}
                  />
                </li>
              ))}
            </ul>
          ) : (
            <p>{tr("Активных ключей пока нет.", "No active tokens yet.")}</p>
          )
        }
      </Result>
    </section>
  );
}
export function Connections({
  openAssistant,
  ...props
}: ProfileProps & { openAssistant: () => void }) {
  const { tr } = useTr();
  const { account } = props;
  const data = useRead(account, (s) => connections(account, s), true);
  const [botsVersion, bumpBots] = useState(0);
  const oauthConnections =
    data.state.status === "ready" ? data.state.value : [];
  const hasBotConnections = oauthConnections.some((c) => c.account_is_bot);
  return (
    <div className="account-settings">
      <h1>{tr("Профиль", "Profile")}</h1>
      <div className="profile-columns">
        <div className="profile-column">
          <Profile {...props} />
          <Password account={account} />
          <ActiveSessions account={account} />
          <BrowserPush account={account} />
          <NotificationChannels account={account} />
          <ActionForm
            label={tr("Выйти из аккаунта", "Sign out")}
            variant="quiet"
            submit={() => logout(account)}
            done={() => location.replace("/home")}
          />
        </div>
        <div className="profile-column">
          <CalendarFeed account={account} />
          <ServiceAccounts
            account={account}
            refreshKey={botsVersion}
            reloadConnections={data.reload}
          />
          <Invites account={account} />
          <Tokens account={account} />
          <section>
            <div className="profile-section-head">
              <h2>
                <Icon name="space" />
                {tr("OAuth-приложения", "OAuth apps")}
              </h2>
              <ConnectAssistantButton open={openAssistant} />
            </div>
            <Result data={data}>
              {(items) =>
                items.length ? (
                  <ul>
                    {items.map((c) => (
                      <li key={c.id} className="profile-entry">
                        <div>
                          <b>
                            {c.client_name}
                            {c.account_is_bot && (
                              <span className="oauth-account-tag">
                                {c.account_name}
                                <span className="bot-badge">AI</span>
                              </span>
                            )}
                            {!c.account_is_bot && hasBotConnections && (
                              <span className="oauth-account-tag">
                                {tr("Личный аккаунт", "Personal account")}
                              </span>
                            )}
                          </b>
                          <small>{c.client_id}</small>
                          <small>
                            {tr("Доступ", "Scope")} · {c.scope}
                            {c.account_is_bot ? ` · @${c.account_login}` : ""}
                          </small>
                          <small>
                            {tr("ID подключения", "Connection ID")} ·{" "}
                            <code>{c.id}</code>
                          </small>
                        </div>
                        <ActionForm
                          variant="danger"
                          label={tr("Отключить", "Disconnect")}
                          submit={() =>
                            accountRequest(
                              account,
                              "connections/" + c.id,
                              "DELETE",
                            )
                          }
                          committed={() => {
                            data.reload();
                            if (c.account_is_bot) {
                              bumpBots((version) => version + 1);
                            }
                          }}
                        />
                      </li>
                    ))}
                  </ul>
                ) : (
                  <Feedback kind="empty">
                    {tr(
                      "Подключённых приложений пока нет.",
                      "No connected apps yet.",
                    )}
                  </Feedback>
                )
              }
            </Result>
          </section>
        </div>
      </div>
    </div>
  );
}
