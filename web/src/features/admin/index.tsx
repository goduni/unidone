import { useState, type ReactNode } from "react";
import { useTr } from "../../shared/i18n";
import { Result, useRead } from "../../shared/read";
import { Feedback, Icon, IconButton } from "../../shared/ui";
import { fetchOverview } from "./api";
import { AccessTab } from "./access-tab";
import { OverviewTab, registrationModeLabel } from "./overview-tab";
import { UsersTab } from "./users-tab";

export type AdminTab = "overview" | "users" | "access";

export function AdminSection({
  accountId,
  isAdmin,
  tab,
  invitesSlot,
}: {
  accountId: string;
  isAdmin: boolean;
  tab: AdminTab;
  invitesSlot: ReactNode;
}) {
  const { tr } = useTr();
  const [refreshTick, setRefreshTick] = useState(0);
  const overview = useRead(
    isAdmin ? `admin:overview:${accountId}` : "",
    (signal) => (isAdmin ? fetchOverview(signal) : Promise.resolve(null)),
    isAdmin,
  );

  function refreshAll() {
    overview.reload();
    setRefreshTick((tick) => tick + 1);
  }

  if (!isAdmin) {
    return (
      <div className="admin-shell">
        <Feedback kind="error">
          {tr(
            "Доступ к этому разделу есть только у администратора сервера.",
            "Only a server administrator can access this section.",
          )}{" "}
          <a href="/home">{tr("В личный обзор", "Back to overview")}</a>
        </Feedback>
      </div>
    );
  }

  const runtime =
    overview.state.status === "ready" ? overview.state.value?.runtime : null;

  return (
    <div className="admin-shell">
      <header className="admin-header">
        <div className="admin-header-copy">
          <h1>{tr("Администрирование", "Server admin")}</h1>
          <p>
            {tr(
              "Управление пользователями, квотой S3 и политикой доступа этого сервера.",
              "Manage users, S3 storage, and registration policy for this server.",
            )}
          </p>
        </div>
        <div className="admin-header-actions">
          {runtime && (
            <span
              className="admin-pill"
              data-tone={
                runtime.effective_registration_mode === "open"
                  ? "good"
                  : runtime.effective_registration_mode === "invite"
                    ? "accent"
                    : "muted"
              }
            >
              <Icon name="shield" size={12} />
              {tr("Регистрация: {mode}", "Registration: {mode}", {
                mode: registrationModeLabel(
                  runtime.effective_registration_mode,
                  tr,
                ),
              })}
            </span>
          )}
          <IconButton
            icon="refresh"
            label={tr("Обновить данные", "Refresh")}
            onClick={refreshAll}
          />
        </div>
      </header>

      <nav
        className="admin-tabs"
        aria-label={tr("Разделы администрирования", "Admin sections")}
      >
        <a href="/admin" aria-current={tab === "overview" ? "page" : undefined}>
          <Icon name="home" size={14} />
          {tr("Обзор", "Overview")}
        </a>
        <a
          href="/admin/users"
          aria-current={tab === "users" ? "page" : undefined}
        >
          <Icon name="people" size={14} />
          {tr("Пользователи", "Users")}
        </a>
        <a
          href="/admin/access"
          aria-current={tab === "access" ? "page" : undefined}
        >
          <Icon name="key" size={14} />
          {tr("Доступ и приглашения", "Access & invites")}
        </a>
      </nav>

      {tab === "users" ? (
        <UsersTab
          accountId={accountId}
          refreshTick={refreshTick}
          onStatsChanged={overview.reload}
        />
      ) : (
        <Result data={overview}>
          {(loaded) =>
            loaded ? (
              tab === "overview" ? (
                <OverviewTab overview={loaded} />
              ) : (
                <AccessTab
                  accountId={accountId}
                  runtime={loaded.runtime}
                  invitesSlot={invitesSlot}
                  onPolicyChanged={overview.reload}
                />
              )
            ) : null
          }
        </Result>
      )}
    </div>
  );
}
