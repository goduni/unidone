import { expect, test, spyOn } from "bun:test";
import { memberCandidatesAt } from "../src/features/spaces";
import { acceptInvite, previewInvite } from "../src/shared/invites";
import {
  createChannel,
  createChannelLink,
  createInvite,
  listChannelProviders,
  listChannels,
  testChannel,
  updateChannel,
} from "../src/features/connections/account-api";

test("memberCandidatesAt sends query and validates candidates", async () => {
  const candidate = {
    id: crypto.randomUUID(),
    name: "Мария",
    login: "masha",
    avatar_url: null,
    is_bot: false,
  };
  const fetcher = spyOn(globalThis, "fetch").mockResolvedValueOnce(
    Response.json([candidate]),
  );
  try {
    const result = await memberCandidatesAt(
      "/spaces/s1",
      "masha",
      new AbortController().signal,
    );
    expect(result).toEqual([candidate]);
    expect(String(fetcher.mock.calls[0]?.[0])).toBe(
      "/api/spaces/s1/member-candidates?q=masha",
    );
  } finally {
    fetcher.mockRestore();
  }
});

test("previewInvite and acceptInvite decode space-bound invites", async () => {
  const spaceId = crypto.randomUUID();
  const projectId = crypto.randomUUID();
  const fetcher = spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(
      Response.json({
        label: "Дизайнер",
        space: {
          id: spaceId,
          name: "Engineering",
          role: "member",
          projects: [
            {
              project_id: projectId,
              project_key: "WEB",
              project_name: "Web App",
              role: "member",
            },
          ],
        },
      }),
    )
    .mockResolvedValueOnce(
      Response.json({
        space_id: spaceId,
        space_name: "Engineering",
        role: "member",
        projects_added: 1,
        already_member: false,
      }),
    );
  try {
    const preview = await previewInvite("inv_secret");
    expect(preview.space?.name).toBe("Engineering");
    expect(preview.space?.projects[0]?.project_key).toBe("WEB");
    const accepted = await acceptInvite("inv_secret");
    expect(accepted.space_id).toBe(spaceId);
    expect(accepted.projects_added).toBe(1);
    expect(accepted.already_member).toBe(false);
  } finally {
    fetcher.mockRestore();
  }
});

test("createInvite sends optional space and starter projects", async () => {
  const inviteId = crypto.randomUUID();
  const spaceId = crypto.randomUUID();
  const projectId = crypto.randomUUID();
  const fetcher = spyOn(globalThis, "fetch").mockResolvedValueOnce(
    Response.json({
      id: inviteId,
      label: "Team",
      max_uses: 5,
      uses_count: 0,
      expires_at: null,
      revoked_at: null,
      created_at: "2026-12-07T00:00:00Z",
      space_id: spaceId,
      space_name: "Core",
      space_role: "member",
      projects: [
        {
          project_id: projectId,
          project_key: "CORE",
          project_name: "Core App",
          role: "member",
        },
      ],
      code: "inv_1234",
    }),
  );
  try {
    const issued = await createInvite("actor", {
      label: "Team",
      max_uses: 5,
      expires_in_hours: null,
      space_id: spaceId,
      space_role: "member",
      projects: [{ project_id: projectId, role: "member" }],
    });
    expect(issued.space_name).toBe("Core");
    expect(issued.projects).toHaveLength(1);
    expect(issued.code).toBe("inv_1234");
  } finally {
    fetcher.mockRestore();
  }
});

test("notification channels API decoders handle providers, links, webhooks, email, list, rotate, and test", async () => {
  const channelId = crypto.randomUUID();
  const webhookId = crypto.randomUUID();
  const emailChannelId = crypto.randomUUID();
  const linkId = crypto.randomUUID();
  const spaceId = crypto.randomUUID();
  const fetcher = spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(
      Response.json([
        {
          kind: "telegram",
          configured: true,
          setup_mode: "link",
          details: {
            provider: "telegram",
            bot_username: "unidone_bot",
            bot_name: "Unidone",
          },
        },
        {
          kind: "webhook",
          configured: true,
          setup_mode: "direct",
          details: {
            provider: "webhook",
            allow_http: false,
          },
        },
        {
          kind: "email",
          configured: true,
          setup_mode: "direct",
          details: {
            provider: "email",
            from_address: "Unidone <no-reply@example.org>",
          },
        },
      ]),
    )
    .mockResolvedValueOnce(
      Response.json({
        id: linkId,
        kind: "telegram",
        target_kind: "group",
        token: "tg_abc",
        deep_link: "https://t.me/unidone_bot?startgroup=tg_abc",
        command: "/link tg_abc",
        bot_username: "unidone_bot",
        expires_at: "2026-12-07T01:00:00Z",
      }),
    )
    .mockResolvedValueOnce(
      Response.json({
        id: webhookId,
        kind: "webhook",
        space_id: spaceId,
        project_id: null,
        label: "CI Hook",
        enabled: true,
        events: ["tasks"],
        metadata: {
          provider: "webhook",
          url: "https://hooks.example.com/unidone",
          secret_hint: "whsec_…abcd",
          timeout_secs: 10,
        },
        last_error: null,
        last_delivered_at: null,
        created_at: "2026-12-07T00:00:00Z",
        signing_secret: "whsec_aaaa1111",
      }),
    )
    .mockResolvedValueOnce(
      Response.json({
        id: emailChannelId,
        kind: "email",
        space_id: spaceId,
        project_id: null,
        label: "Team Alerts",
        enabled: true,
        events: ["tasks", "deadlines"],
        metadata: {
          provider: "email",
          email: "team@example.org",
        },
        last_error: null,
        last_delivered_at: null,
        created_at: "2026-12-07T00:05:00Z",
        signing_secret: null,
      }),
    )
    .mockResolvedValueOnce(
      Response.json([
        {
          id: channelId,
          kind: "telegram",
          space_id: spaceId,
          project_id: null,
          label: "Dev Chat · тема #12",
          enabled: true,
          events: ["tasks", "comments"],
          metadata: {
            provider: "telegram",
            chat_type: "supergroup",
            chat_title: "Dev Chat",
            chat_username: null,
            message_thread_id: 12,
          },
          last_error: null,
          last_delivered_at: null,
          created_at: "2026-12-07T00:00:00Z",
        },
        {
          id: webhookId,
          kind: "webhook",
          space_id: spaceId,
          project_id: null,
          label: "CI Hook",
          enabled: true,
          events: ["tasks"],
          metadata: {
            provider: "webhook",
            url: "https://hooks.example.com/unidone",
            secret_hint: "whsec_…abcd",
            timeout_secs: 10,
          },
          last_error: null,
          last_delivered_at: null,
          created_at: "2026-12-07T00:00:00Z",
        },
        {
          id: emailChannelId,
          kind: "email",
          space_id: spaceId,
          project_id: null,
          label: "Team Alerts",
          enabled: true,
          events: ["tasks", "deadlines"],
          metadata: {
            provider: "email",
            email: "team@example.org",
          },
          last_error: null,
          last_delivered_at: null,
          created_at: "2026-12-07T00:05:00Z",
        },
      ]),
    )
    .mockResolvedValueOnce(
      Response.json({
        id: webhookId,
        kind: "webhook",
        space_id: spaceId,
        project_id: null,
        label: "CI Hook",
        enabled: true,
        events: ["tasks"],
        metadata: {
          provider: "webhook",
          url: "https://hooks.example.com/v2",
          secret_hint: "whsec_…9999",
          timeout_secs: 10,
        },
        last_error: null,
        last_delivered_at: null,
        created_at: "2026-12-07T00:00:00Z",
        signing_secret: "whsec_rotated_9999",
      }),
    )
    .mockResolvedValueOnce(Response.json({ ok: true, error: null }));

  try {
    const providers = await listChannelProviders("actor");
    expect(providers[0]?.details).toEqual({
      provider: "telegram",
      bot_username: "unidone_bot",
      bot_name: "Unidone",
    });
    expect(providers[1]?.kind).toBe("webhook");
    expect(providers[1]?.setup_mode).toBe("direct");
    expect(providers[1]?.details).toEqual({
      provider: "webhook",
      allow_http: false,
    });
    expect(providers[2]?.kind).toBe("email");
    expect(providers[2]?.setup_mode).toBe("direct");
    expect(providers[2]?.details).toEqual({
      provider: "email",
      from_address: "Unidone <no-reply@example.org>",
    });

    const link = await createChannelLink("actor", {
      kind: "telegram",
      target_kind: "group",
      space_id: spaceId,
    });
    expect(link.deep_link).toContain("startgroup=tg_abc");

    const created = await createChannel("actor", {
      kind: "webhook",
      label: "CI Hook",
      url: "https://hooks.example.com/unidone",
      events: ["tasks"],
      space_id: spaceId,
    });
    expect(created.signing_secret).toBe("whsec_aaaa1111");

    const createdEmail = await createChannel("actor", {
      kind: "email",
      label: "Team Alerts",
      email: "team@example.org",
      events: ["tasks", "deadlines"],
      space_id: spaceId,
    });
    expect(createdEmail.kind).toBe("email");
    expect(createdEmail.metadata).toEqual({
      provider: "email",
      email: "team@example.org",
    });

    const channels = await listChannels("actor", undefined, { spaceId });
    expect(channels).toHaveLength(3);
    expect(channels[0]?.metadata).toEqual({
      provider: "telegram",
      chat_type: "supergroup",
      chat_title: "Dev Chat",
      chat_username: null,
      message_thread_id: 12,
    });
    expect(channels[1]?.metadata).toEqual({
      provider: "webhook",
      url: "https://hooks.example.com/unidone",
      secret_hint: "whsec_…abcd",
      timeout_secs: 10,
    });
    expect(channels[2]?.metadata).toEqual({
      provider: "email",
      email: "team@example.org",
    });

    const rotated = await updateChannel("actor", webhookId, {
      url: "https://hooks.example.com/v2",
      rotate_secret: true,
    });
    expect(rotated.signing_secret).toBe("whsec_rotated_9999");

    const delivery = await testChannel("actor", channelId);
    expect(delivery.ok).toBe(true);
  } finally {
    fetcher.mockRestore();
  }
});
