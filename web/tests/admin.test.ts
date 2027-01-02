import { describe, expect, test } from "bun:test";
import { isSafeBannerUrl } from "../src/features/admin/announcement-bar";
import {
  adminSettingsStatus,
  adminSmtpTestResult,
  adminUsersPage,
  announcementBanner,
  auditLogPage,
  cleanupSweepReport,
  createdAdminUser,
  instanceOverview,
  issuedPasswordReset,
  revokedTokens,
} from "../src/features/admin/api";
import { pluralCount } from "../src/features/admin/overview-tab";
import { csvCell } from "../src/features/admin/users-tab";
import { ApiError, problem } from "../src/shared/http";
import { setLocale } from "../src/shared/i18n";
import { accountProfile } from "../src/shared/profile";

describe("admin decoders and formatting", () => {
  test("accountProfile decodes is_admin with false fallback", () => {
    const basic = accountProfile({
      id: "u1",
      name: "Alice",
      login: "alice",
      avatar_url: null,
    });
    expect(basic.is_admin).toBe(false);

    const admin = accountProfile({
      id: "u2",
      name: "Root",
      login: "root",
      avatar_url: "/api/avatars/users/u2/a.png",
      locale: "en",
      is_admin: true,
    });
    expect(admin.is_admin).toBe(true);
    expect(admin.locale).toBe("en");
  });

  test("instanceOverview decodes activity, health, storage, and runtime", () => {
    const parsed = instanceOverview({
      users: { total: 12, active: 9, deactivated: 1, admins: 1, bots: 2 },
      workspace: {
        spaces: 4,
        projects: 7,
        archived_projects: 1,
        tasks: 88,
        completed_tasks: 34,
      },
      activity: {
        dau: 4,
        wau: 8,
        mau: 9,
        daily: [{ date: "2026-12-13", signups: 2, tasks_created: 11 }],
      },
      health: {
        database_bytes: 24_576_000,
        uptime_seconds: 86_400,
        push_devices: 5,
        telegram_channels: 3,
        email_channels: 2,
        smtp_configured: true,
        channels_with_errors: 0,
        pending_deliveries: 1,
        failed_deliveries: 0,
        last_channel_error: null,
        telegram_last_sync_at: "2026-12-13T10:00:00Z",
        active_api_tokens: 4,
        active_oauth_grants: 2,
      },
      storage: {
        total_files: 42,
        total_bytes: 18_874_368,
        task_attachment_files: 30,
        task_attachment_bytes: 15_728_640,
        comment_attachment_files: 8,
        comment_attachment_bytes: 3_145_728,
        avatar_files: 4,
        pending_uploads: 1,
        pending_upload_bytes: 4096,
        pending_cleanup: 2,
        stale_cleanup: 0,
        top_users: [
          {
            user_id: "u1",
            name: "Alice",
            login: "alice",
            avatar_url: null,
            is_active: true,
            is_bot: false,
            file_count: 19,
            total_bytes: 10_485_760,
            effective_quota_bytes: 524_288_000,
          },
        ],
      },
      runtime: {
        effective_registration_mode: "invite",
        env_registration_mode: "open",
        registration_mode_overridden: true,
        upload_limit_mib: 50,
        env_upload_limit_mib: 25,
        upload_limit_overridden: true,
        default_user_quota_bytes: 524_288_000,
        banner: {
          message: "Scheduled update",
          tone: "warning",
          link_url: "https://example.org",
          link_label: "Status",
          version: 2,
        },
        telegram_configured: true,
        smtp_configured: true,
        web_push_ready: true,
        version: "0.1.0",
      },
    });
    expect(parsed.storage.total_files).toBe(42);
    expect(parsed.storage.pending_upload_bytes).toBe(4096);
    expect(parsed.activity.dau).toBe(4);
    expect(parsed.health.database_bytes).toBe(24_576_000);
    expect(parsed.health.smtp_configured).toBe(true);
    expect(parsed.health.email_channels).toBe(2);
    expect(parsed.runtime.smtp_configured).toBe(true);
    expect(parsed.runtime.banner?.version).toBe(2);
    expect(adminSmtpTestResult({ ok: true, error: null }).ok).toBe(true);
  });

  test("users, settings, audit, cleanup, and banner decoders validate payloads", () => {
    const userRow = {
      id: "u1",
      name: "Alice",
      login: "alice",
      email: "alice@example.org",
      avatar_url: null,
      is_active: true,
      is_admin: true,
      is_bot: false,
      created_at: "2026-12-01T10:00:00Z",
      last_seen_at: "2026-12-10T10:00:00Z",
      active_sessions: 2,
      api_tokens_count: 3,
      oauth_grants_count: 1,
      file_count: 5,
      storage_bytes: 2048,
      storage_quota_bytes: 10_485_760,
      storage_quota_unlimited: false,
      effective_quota_bytes: 10_485_760,
      spaces_count: 3,
    };
    const page = adminUsersPage({
      users: [userRow],
      counts: { all: 1, active: 1, deactivated: 0, admins: 1, bots: 0 },
      truncated: false,
    });
    expect(page.users[0]?.api_tokens_count).toBe(3);

    const created = createdAdminUser({
      user: userRow,
      reset: { token: "tok123", expires_at: "2026-12-14T10:00:00Z" },
    });
    expect(created.reset.token).toBe("tok123");

    expect(
      issuedPasswordReset({
        token: "abc123",
        expires_at: "2026-12-14T10:00:00Z",
      }).token,
    ).toBe("abc123");

    expect(
      revokedTokens({ revoked_api_tokens: 2, revoked_oauth_grants: 1 })
        .revoked_api_tokens,
    ).toBe(2);

    expect(cleanupSweepReport({ processed: 4, remaining: 0 }).processed).toBe(
      4,
    );

    const settings = adminSettingsStatus({
      effective_registration_mode: "closed",
      env_registration_mode: "open",
      registration_mode_overridden: true,
      upload_limit_mib: 32,
      env_upload_limit_mib: 25,
      upload_limit_overridden: true,
      default_user_quota_bytes: null,
      banner: null,
    });
    expect(settings.upload_limit_mib).toBe(32);

    const banner = announcementBanner({
      message: "Beta live",
      tone: "info",
      link_url: null,
      link_label: null,
      version: 1,
    });
    expect(banner.tone).toBe("info");

    const audit = auditLogPage({
      entries: [
        {
          id: "a1",
          action: "user.created",
          actor_id: "u1",
          actor_name: "Alice",
          actor_login: "alice",
          actor_avatar_url: null,
          target_user_id: "u2",
          target_name: "Bob",
          target_login: "bob",
          details: { login: "bob", is_admin: false },
          created_at: "2026-12-13T10:00:00Z",
        },
      ],
    });
    expect(audit.entries[0]?.action).toBe("user.created");
  });

  test("pluralCount handles Russian and English plural rules", () => {
    expect(
      pluralCount(1, ["файл", "файла", "файлов"], ["file", "files"], "ru"),
    ).toBe("1 файл");
    expect(
      pluralCount(2, ["файл", "файла", "файлов"], ["file", "files"], "ru"),
    ).toBe("2 файла");
    expect(
      pluralCount(5, ["файл", "файла", "файлов"], ["file", "files"], "ru"),
    ).toBe("5 файлов");
    expect(
      pluralCount(11, ["файл", "файла", "файлов"], ["file", "files"], "ru"),
    ).toBe("11 файлов");
    expect(
      pluralCount(21, ["файл", "файла", "файлов"], ["file", "files"], "ru"),
    ).toBe("21 файл");
    expect(
      pluralCount(1, ["файл", "файла", "файлов"], ["file", "files"], "en"),
    ).toBe("1 file");
    expect(
      pluralCount(4, ["файл", "файла", "файлов"], ["file", "files"], "en"),
    ).toBe("4 files");
  });

  test("problem() localizes admin, quota, and password-reset error codes", () => {
    setLocale("ru");
    expect(
      problem(new ApiError(409, "last_admin_required", "raw english")),
    ).toContain("активный администратор");
    expect(
      problem(new ApiError(422, "invalid_reset_token", "raw english")),
    ).toContain("недействительна");
    expect(
      problem(new ApiError(413, "storage_quota_exceeded", "raw english")),
    ).toContain("квота");
    setLocale("en");
    expect(problem(new ApiError(422, "bot_cannot_be_admin", "raw"))).toContain(
      "AI agents",
    );
    expect(
      problem(new ApiError(413, "storage_quota_exceeded", "raw")),
    ).toContain("quota");
    setLocale("ru");
  });

  test("csvCell neutralizes spreadsheet formula injection and escapes quotes", () => {
    expect(csvCell(null)).toBe("");
    expect(csvCell(42)).toBe("42");
    expect(csvCell("=CMD|' /C calc'!A0")).toBe("'=CMD|' /C calc'!A0");
    expect(csvCell("+SUM(A1:A2)")).toBe("'+SUM(A1:A2)");
    expect(csvCell("-1+1")).toBe("'-1+1");
    expect(csvCell("@alice")).toBe("'@alice");
    expect(csvCell('\t"quoted",cell')).toBe(`"'\t""quoted"",cell"`);
    expect(csvCell("line1\nline2")).toBe('"line1\nline2"');
  });

  test("isSafeBannerUrl permits only http(s) URLs", () => {
    expect(isSafeBannerUrl("https://unidone.app/changelog")).toBe(true);
    expect(isSafeBannerUrl("HTTP://example.org")).toBe(true);
    expect(isSafeBannerUrl("  https://example.org  ")).toBe(true);
    expect(isSafeBannerUrl("javascript:alert(1)")).toBe(false);
    expect(isSafeBannerUrl("data:text/html,hi")).toBe(false);
    expect(isSafeBannerUrl("/relative/path")).toBe(false);
    expect(isSafeBannerUrl("")).toBe(false);
    expect(isSafeBannerUrl(null)).toBe(false);
  });
});
