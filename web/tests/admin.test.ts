import { describe, expect, test } from "bun:test";
import {
  adminUsersPage,
  instanceOverview,
  issuedPasswordReset,
  registrationPolicyStatus,
} from "../src/features/admin/api";
import { pluralCount } from "../src/features/admin/overview-tab";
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

  test("instanceOverview decodes storage file counts, bytes, and top consumers", () => {
    const parsed = instanceOverview({
      users: { total: 12, active: 9, deactivated: 1, admins: 1, bots: 2 },
      workspace: {
        spaces: 4,
        projects: 7,
        archived_projects: 1,
        tasks: 88,
        completed_tasks: 34,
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
          },
        ],
      },
      runtime: {
        effective_registration_mode: "invite",
        env_registration_mode: "open",
        registration_mode_overridden: true,
        upload_limit_mib: 50,
        telegram_configured: true,
        web_push_ready: true,
        version: "0.1.0",
      },
    });
    expect(parsed.storage.total_files).toBe(42);
    expect(parsed.storage.total_bytes).toBe(18_874_368);
    expect(parsed.storage.pending_upload_bytes).toBe(4096);
    expect(parsed.storage.top_users[0]?.file_count).toBe(19);
    expect(parsed.runtime.registration_mode_overridden).toBe(true);
  });

  test("adminUsersPage, password reset, and registration policy decoders validate payloads", () => {
    const page = adminUsersPage({
      users: [
        {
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
          file_count: 5,
          storage_bytes: 2048,
          spaces_count: 3,
        },
      ],
      counts: { all: 1, active: 1, deactivated: 0, admins: 1, bots: 0 },
      truncated: false,
    });
    expect(page.users[0]?.file_count).toBe(5);
    expect(page.truncated).toBe(false);

    const reset = issuedPasswordReset({
      token: "abc123",
      expires_at: "2026-12-14T10:00:00Z",
    });
    expect(reset.token).toBe("abc123");

    const policy = registrationPolicyStatus({
      effective_registration_mode: "closed",
      env_registration_mode: "open",
      registration_mode_overridden: true,
    });
    expect(policy.effective_registration_mode).toBe("closed");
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

  test("problem() localizes admin and password-reset error codes", () => {
    setLocale("ru");
    expect(
      problem(new ApiError(409, "last_admin_required", "raw english")),
    ).toContain("активный администратор");
    expect(
      problem(new ApiError(404, "invalid_reset_token", "raw english")),
    ).toContain("недействительна");
    setLocale("en");
    expect(problem(new ApiError(422, "bot_cannot_be_admin", "raw"))).toContain(
      "AI agents",
    );
    setLocale("ru");
  });
});
