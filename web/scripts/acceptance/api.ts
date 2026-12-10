import assert from "node:assert/strict";
import {
  checked,
  request,
  issuer,
  resource,
  registered,
  authenticated,
  authorize,
  rpc,
  result,
  tool,
  testAccount,
  rows,
  row,
  string,
} from "./protocol-client";
const basic = [
  "list_spaces",
  "list_projects",
  "get_project_context",
  "list_project_members",
  "search_tasks",
  "get_task",
  "create_task",
  "update_task",
].sort();
const management = [
  ...basic.filter(
    (n) => !["get_project_context", "list_project_members"].includes(n),
  ),
  "manage_space",
  "manage_project",
  "list_boards",
  "manage_board",
  "list_board_columns",
  "manage_board_column",
  "list_members",
  "manage_members",
  "delete_task",
  "list_task_comments",
  "manage_task_comment",
  "begin_attachment_upload",
  "complete_attachment_upload",
  "download_attachment",
  "delete_attachment",
  "list_notifications",
  "mark_notifications_read",
  "list_task_reminders",
  "manage_task_reminder",
  "manage_notification_subscription",
].sort();
async function catalog(token: string, names: string[]) {
  const hello = await result(token, "initialize", {
    protocolVersion: "2025-11-25",
    capabilities: {},
    clientInfo: { name: "unidone-acceptance", version: "1" },
  });
  assert(row(hello.capabilities).tools);
  const tools = rows((await result(token, "tools/list")).tools);
  assert.deepEqual(tools.map((x) => x.name).sort(), names);
  return Object.fromEntries(tools.map((t) => [string(t.name), t]));
}
const challenge = await request("/mcp");
assert.equal(challenge.status, 401);
assert(
  string(challenge.headers.get("www-authenticate")).includes(
    issuer + "/.well-known/oauth-protected-resource/mcp",
  ),
);
for (const path of [
  "/.well-known/oauth-protected-resource",
  "/.well-known/oauth-protected-resource/mcp",
]) {
  const meta = await checked(await request(path), 200, path);
  assert.equal(meta.resource, resource);
  assert.deepEqual(meta.authorization_servers, [issuer]);
  assert.deepEqual(meta.scopes_supported, ["mcp", "mcp.manage"]);
  assert.deepEqual(meta.bearer_methods_supported, ["header"]);
}
const meta = await checked(
  await request("/.well-known/oauth-authorization-server"),
  200,
  "authorization metadata",
);
for (const [key, path] of Object.entries({
  authorization_endpoint: "authorize",
  registration_endpoint: "register",
  revocation_endpoint: "revoke",
}))
  assert.equal(meta[key], issuer + "/oauth/" + path);
assert.deepEqual(meta.scopes_supported, [
  "mcp",
  "mcp.manage",
  "offline_access",
]);
assert.deepEqual(meta.code_challenge_methods_supported, ["S256"]);
for (const key of [
  "token_endpoint_auth_methods_supported",
  "revocation_endpoint_auth_methods_supported",
])
  assert.deepEqual(meta[key], [
    "none",
    "client_secret_basic",
    "client_secret_post",
  ]);
assert.equal(meta.issuer, issuer);
assert.equal(meta.token_endpoint, issuer + "/oauth/token");
assert.equal(meta.client_id_metadata_document_supported, true);
const user = await testAccount(),
  pub = await registered("none");
const simple = string((await authorize(pub, user, "mcp")).access_token);
const baseTools = await catalog(simple, basic);
const manager = await registered("client_secret_basic");
const grant = await authorize(manager, user, "mcp mcp.manage offline_access");
const rotated = await checked(
  await authenticated(manager, "/oauth/token", {
    grant_type: "refresh_token",
    refresh_token: string(grant.refresh_token),
    resource,
  }),
  200,
  "refresh",
);
assert(
  string(rotated.refresh_token) !== grant.refresh_token,
  "refresh rotated",
);
const admin = string(rotated.access_token),
  adminTools = await catalog(admin, management);
const personal = await checked(
  await request("/api/auth/tokens", {
    method: "POST",
    headers: { cookie: user.cookie, "Content-Type": "application/json" },
    body: JSON.stringify({ name: "MCP acceptance" }),
  }),
  201,
  "issue personal token",
);
assert.deepEqual(await catalog(string(personal.token), management), adminTools);
for (const name of ["list_spaces", "list_projects", "get_task"]) {
  assert.notDeepEqual(baseTools[name], adminTools[name], name + " schemas");
  assert.notDeepEqual(
    baseTools[name]?.outputSchema,
    adminTools[name]?.outputSchema,
    name + " outputs",
  );
}
const post = await registered("client_secret_post"),
  other = await authorize(post, user, "mcp");
assert.equal((await rpc(string(other.access_token), "tools/list")).status, 200);
assert.equal(
  (
    await authenticated(post, "/oauth/revoke", {
      token: string(other.access_token),
    })
  ).status,
  200,
);
assert.equal((await rpc(string(other.access_token), "tools/list")).status, 401);
const cimd = {
  id: "https://vscode.dev/oauth/client-metadata.json",
  callback: "http://127.0.0.1:33418/",
  secret: "",
  method: "none" as const,
};
const native = await authorize(cimd, user, "mcp");
assert.equal(
  (await rpc(string(native.access_token), "tools/list")).status,
  200,
);
assert.equal(
  (
    await authenticated(cimd, "/oauth/revoke", {
      token: string(native.access_token),
    })
  ).status,
  200,
);
console.log(
  "Discovery, PKCE, rotated refresh, three registered client methods and public HTTPS CIMD passed. Catalogs: 8 / 26 / 26.",
);
const space = {
    space_id: string(
      (
        await tool(admin, "manage_space", {
          operation: "create",
          name: "API acceptance",
        })
      ).space_id,
    ),
  },
  project = { ...space, project_key: "ACC" };
await tool(admin, "manage_project", {
  ...project,
  operation: "create",
  name: "Acceptance",
});
assert.equal(
  rows((await tool(simple, "list_spaces")).spaces)[0]?.space_id,
  space.space_id,
);
assert.equal(
  rows((await tool(simple, "list_projects", space)).projects)[0]?.project_key,
  "ACC",
);
const board = rows(
  (await tool(simple, "get_project_context", project)).boards,
)[0]!;
assert.equal(
  rows(
    (
      await tool(simple, "list_project_members", {
        ...project,
        query: user.login,
      })
    ).members,
  )[0]?.user_id,
  user.id,
);
const column = string(
  (
    await tool(admin, "manage_board_column", {
      ...project,
      board_id: board.board_id,
      operation: "create",
      name: "Queue",
    })
  ).column_id,
);
const parent = await tool(simple, "create_task", {
    ...project,
    title: "Parent",
    due_at: "2099-05-12T14:30:00Z",
    column_id: column,
  }),
  target = { ...space, task_key: string(parent.task_key) };
const edited = await tool(simple, "update_task", {
  ...target,
  changes: { description: "Description", assignee_id: user.id },
});
assert.equal(edited.description, "Description");
const card = await tool(simple, "get_task", target);
assert.equal(card.assignee_id, user.id);
assert(!("attachments" in card));
const full = await tool(admin, "get_task", target);
assert.deepEqual(full.attachments, []);
const nextColumn = (
  await tool(admin, "manage_board_column", {
    ...project,
    board_id: board.board_id,
    operation: "create",
    name: "Review",
  })
).column_id;
const moved = await tool(simple, "update_task", {
  ...target,
  changes: {
    column_id: nextColumn,
    assignee_id: null,
    description: null,
    due_at: null,
  },
});
assert.equal(moved.column_id, nextColumn);
assert.equal(moved.assignee_id, null);
assert.equal(moved.description, null);
assert.equal(moved.due_at, null);
const doneColumn = (
  await tool(admin, "manage_board_column", {
    ...project,
    board_id: board.board_id,
    operation: "create",
    name: "Done",
  })
).column_id;
await tool(admin, "manage_board_column", {
  ...project,
  board_id: board.board_id,
  column_id: doneColumn,
  operation: "update",
  changes: { is_complete: true },
});
const context = await tool(simple, "get_project_context", project);
assert.equal(context.role, "administrator");
assert.equal(row(row(context.permissions).create_task).allowed, true);
assert.deepEqual(
  rows(rows(context.boards)[0]?.columns).map((c) => [
    c.column_id,
    c.is_complete,
  ]),
  [
    [column, false],
    [nextColumn, false],
    [doneColumn, true],
  ],
);
const candidate = {
  ...project,
  title: "Page decoy",
  column_id: column,
  assignee_id: user.id,
  parent_task_key: parent.task_key,
};
for (const difference of [
  { title: "Different" },
  { column_id: nextColumn },
  { column_id: doneColumn },
  { assignee_id: null },
  { parent_task_key: null },
])
  await tool(simple, "create_task", { ...candidate, ...difference });
const candidates = new Set<string>();
for (let i = 0; i < 31; i++) {
  const child = await tool(simple, "create_task", {
    ...project,
    title: "Page " + i,
    parent_task_key: parent.task_key,
    column_id: column,
    assignee_id: user.id,
  });
  candidates.add(string(child.task_key));
}
const filters = {
  ...project,
  query: "Page",
  parent_task_key: parent.task_key,
  column_id: column,
  assignee_id: user.id,
  is_complete: false,
};
for (const token of [simple, admin]) {
  const first = await tool(token, "search_tasks", filters);
  assert.equal(rows(first.tasks).length, 30);
  assert.equal(typeof first.next_cursor, "number");
  const next = await tool(token, "search_tasks", {
    ...filters,
    cursor: first.next_cursor,
  });
  assert.equal(next.next_cursor, null);
  assert.equal(rows(next.tasks).length, 1);
  assert.deepEqual(
    new Set(
      [...rows(first.tasks), ...rows(next.tasks)].map((t) =>
        string(t.task_key),
      ),
    ),
    candidates,
  );
}
const completed = rows(
  (
    await tool(simple, "search_tasks", {
      ...project,
      query: "Page decoy",
      is_complete: true,
    })
  ).tasks,
);
assert.equal(completed.length, 1);
assert.equal(completed[0]?.column_id, doneColumn);
for (const scope of [space, project]) {
  const original = await tool(admin, "manage_notification_subscription", {
    ...scope,
    operation: "get_team",
  });
  await tool(admin, "manage_notification_subscription", {
    ...scope,
    operation: "set_team",
    enabled: !original.team_changes,
  });
  assert.equal(
    (
      await tool(admin, "manage_notification_subscription", {
        ...scope,
        operation: "get_team",
      })
    ).team_changes,
    !original.team_changes,
  );
}
const sub = await tool(admin, "manage_notification_subscription", {
  ...target,
  operation: "set_task",
  categories: ["deadlines", "comments"],
  warning_minutes: 15,
});
for (const settings of [
  sub,
  await tool(admin, "manage_notification_subscription", {
    ...target,
    operation: "get_task",
  }),
]) {
  assert.deepEqual(settings.categories, ["comments", "deadlines"]);
  assert.equal(settings.warning_minutes, 15);
}
const at = new Date(Date.now() + 3600000).toISOString(),
  later = new Date(Date.now() + 7200000).toISOString();
const reminder = await tool(admin, "manage_task_reminder", {
  ...target,
  operation: "create",
  remind_at: at,
});
await tool(admin, "manage_task_reminder", {
  operation: "reschedule",
  reminder_id: reminder.reminder_id,
  remind_at: later,
});
for (const scope of [{}, target]) {
  const [r] = rows((await tool(admin, "list_task_reminders", scope)).reminders);
  assert(r);
  assert.equal(r.id, reminder.reminder_id);
  assert.equal(Date.parse(string(r.remind_at)), Date.parse(later));
}
await tool(admin, "manage_task_reminder", {
  operation: "cancel",
  reminder_id: reminder.reminder_id,
});
const peer = await testAccount();
for (const membership of [
  { ...space, scope: "space" },
  { ...project, scope: "project" },
])
  await tool(admin, "manage_members", {
    ...membership,
    operation: "add",
    login: peer.login,
    role: "member",
  });
const peerToken = string(
  (
    await checked(
      await request("/api/auth/tokens", {
        method: "POST",
        headers: { cookie: peer.cookie, "Content-Type": "application/json" },
        body: JSON.stringify({ name: "MCP acceptance" }),
      }),
      201,
      "peer token",
    )
  ).token,
);
const foundByMember = await tool(peerToken, "search_tasks", {
  ...project,
  query: "Parent",
});
assert(rows(foundByMember.tasks).some((t) => t.task_key === target.task_key));
assert.equal((await tool(peerToken, "get_task", target)).title, "Parent");
const bytes = "test upload";
const upload = await tool(peerToken, "begin_attachment_upload", {
  ...target,
  file_name: "acceptance.bin",
  content_type: "application/octet-stream",
  size_bytes: bytes.length,
});
const headers = Object.fromEntries(
  Object.entries(row(upload.headers)).map(([k, v]) => [k, string(v)]),
);
assert.equal(
  (
    await fetch(string(upload.url), {
      method: "PUT",
      headers,
      body: bytes,
      redirect: "error",
    })
  ).status,
  200,
);
const file = { ...target, attachment_id: upload.id };
assert.equal(
  (await tool(peerToken, "complete_attachment_upload", file)).id,
  upload.id,
);
const url = string((await tool(peerToken, "download_attachment", file)).url);
assert.equal(await (await fetch(url, { redirect: "error" })).text(), bytes);
await tool(peerToken, "delete_attachment", file);
const leaf = await tool(peerToken, "create_task", {
  ...project,
  column_id: column,
  title: "Member task",
});
const own = { ...space, task_key: leaf.task_key };
assert.equal(
  (
    await tool(peerToken, "update_task", {
      ...own,
      changes: { title: "Updated by member" },
    })
  ).title,
  "Updated by member",
);
await tool(peerToken, "delete_task", own);
const comment = await tool(peerToken, "manage_task_comment", {
  ...target,
  operation: "create",
  body: "@" + user.login + " review",
});
const reply = await tool(admin, "manage_task_comment", {
  ...target,
  operation: "create",
  reply_to_id: comment.comment_id,
  body: "reply",
});
const page = await tool(admin, "list_task_comments", { ...target, limit: 1 }),
  older = await tool(admin, "list_task_comments", {
    ...target,
    limit: 1,
    cursor: page.next_cursor,
  });
const comments = [...rows(page.comments), ...rows(older.comments)];
assert.equal(comments.length, 2);
for (const c of comments) {
  const ownReply = c.id === reply.comment_id;
  assert.equal(row(c.author).user_id, ownReply ? user.id : peer.id);
  assert.equal(row(row(c.permissions).update).allowed, ownReply);
  assert.equal(row(row(c.permissions).delete).allowed, true);
}
assert(
  comments.some(
    (c) => c.id === reply.comment_id && c.reply_to_id === comment.comment_id,
  ),
);
assert(
  comments.some(
    (c) => Array.isArray(c.mention_ids) && c.mention_ids.includes(user.id),
  ),
);
for (let i = 0; i < 2; i++)
  await tool(peerToken, "manage_task_comment", {
    ...target,
    operation: "create",
    body: "@" + user.login + " " + i,
  });
const first = await tool(admin, "list_notifications", {
  unread_only: true,
  limit: 1,
});
assert.equal(typeof first.next_before, "number");
const second = await tool(admin, "list_notifications", {
  unread_only: true,
  limit: 1,
  before: first.next_before,
  read_through: first.read_through,
});
const selected = rows(second.notifications)[0]!,
  newer = rows(first.notifications)[0]!;
assert.notEqual(selected.id, newer.id);
assert(
  typeof selected.position === "number" &&
    typeof newer.position === "number" &&
    selected.position < newer.position,
);
assert.equal(second.read_through, first.read_through);
assert.equal(
  (await tool(admin, "mark_notifications_read", { ids: [selected.id] })).marked,
  1,
);
await tool(peerToken, "manage_task_comment", {
  ...target,
  operation: "create",
  body: "@" + user.login + " latest",
});
await tool(admin, "mark_notifications_read", { through: first.read_through });
assert.equal(
  (await tool(admin, "list_notifications", { unread_only: true })).unread_count,
  1,
);
const peerBasic = string((await authorize(pub, peer, "mcp")).access_token);
await tool(admin, "manage_members", {
  ...project,
  scope: "project",
  operation: "set_role",
  user_id: peer.id,
  role: "observer",
});
assert.equal(
  (await tool(peerBasic, "get_project_context", project)).role,
  "observer",
);
for (const scope of [
  { ...space, scope: "space" },
  { ...project, scope: "project" },
])
  assert.deepEqual(
    rows(
      (await tool(peerToken, "list_members", { ...scope, query: user.login }))
        .members,
    ).map((m) => m.user_id),
    [user.id],
  );
await tool(
  peerToken,
  "manage_members",
  {
    ...project,
    scope: "project",
    operation: "set_role",
    role: "administrator",
    user_id: peer.id,
  },
  "insufficient_project_role",
);
const readOnly = await tool(peerBasic, "get_project_context", project);
assert.equal(row(row(readOnly.permissions).update_task).allowed, false);
for (const token of [peerBasic, peerToken]) {
  assert.equal((await tool(token, "get_task", target)).title, "Parent");
  await tool(
    token,
    "update_task",
    { ...target, changes: { title: "Denied" } },
    "insufficient_project_role",
  );
}
await tool(admin, "manage_project", {
  ...project,
  operation: "update",
  changes: { archived: true },
});
assert.equal(
  (await tool(simple, "get_project_context", project)).archived,
  true,
);
for (const token of [simple, admin])
  await tool(
    token,
    "update_task",
    { ...target, changes: { title: "Denied" } },
    "project_archived",
  );
await tool(admin, "manage_project", {
  ...project,
  operation: "update",
  changes: { archived: false },
});
await tool(admin, "delete_task", target, "task_has_contents");
await tool(admin, "delete_task", { ...target, delete_contents: true });
await tool(admin, "get_task", target, "task_not_found");
await tool(admin, "create_task", {
  ...project,
  column_id: column,
  title: "Cascade",
});
await tool(
  admin,
  "manage_project",
  { ...project, operation: "delete" },
  "project_has_contents",
);
await tool(admin, "manage_project", {
  ...project,
  operation: "delete",
  delete_contents: true,
});
await tool(admin, "manage_project", {
  ...project,
  operation: "create",
  name: "Cascade",
});
await tool(
  admin,
  "manage_space",
  { ...space, operation: "delete" },
  "space_has_projects",
);
await tool(admin, "manage_space", {
  ...space,
  operation: "delete",
  delete_contents: true,
});
assert.equal(
  (
    await authenticated(manager, "/oauth/revoke", {
      token: string(rotated.refresh_token),
    })
  ).status,
  200,
);
assert.equal((await rpc(admin, "tools/list")).status, 401);
console.log(
  "Basic calls, 31 filtered results in both catalogs, personal operations, two comment pages, mentions, read boundary and three confirmed cascades passed.",
);
