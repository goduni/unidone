import type { TaskDetail } from "../../src/features/tasks/model";

export function taskApi() {
  const space = "/api/spaces/s",
    project = space + "/projects/p",
    endpoint = project + "/tasks/1";
  const item: TaskDetail = {
    id: "1",
    title: "Первое название",
    reference: "DS-1",
    number: 1,
    board_id: "b",
    column_id: "c",
    position: 0,
    priority: "none",
    label_ids: [],
    comment_count: 0,
    description: null,
    parent_id: null,
    assignee_id: null,
    due_at: null,
    is_complete: false,
    parent: null,
    children: [],
  };
  const board = {
    id: "b",
    name: "Проект",
    columns: [
      { id: "a", name: "План", is_complete: false, position: 0 },
      { id: "c", name: "Работа", is_complete: false, position: 1 },
    ],
  };
  return async (r: Request) => {
    const parsed = new URL(r.url);
    const path = parsed.pathname;
    if (r.method === "PATCH" && path === endpoint) {
      const change: unknown = await r.json();
      if (
        !change ||
        typeof change !== "object" ||
        !("title" in change) ||
        typeof change.title !== "string"
      )
        return new Response(null, { status: 400 });
      item.title = change.title;
      return Response.json(item);
    }
    if (r.method === "GET") {
      if (path === project + "/boards/b/tasks")
        return Response.json([
          { ...item, child_count: 0, cover_id: null, cover_name: null },
        ]);
      if (path === endpoint) return Response.json(item);
      if (path === space + "/task-references") return Response.json([]);
      if (path === space + "/task-search")
        return Response.json([
          {
            id: item.id,
            reference: item.reference,
            title: item.title,
            project_id: "p",
            project_name: "Проект",
          },
        ]);
      if (path === project + "/boards") return Response.json([board]);
      if (path === project + "/boards/" + board.id) return Response.json(board);
      if (path === project + "/labels") return Response.json([]);
      if (path === project + "/members")
        return Response.json([
          {
            user_id: "u",
            name: "Александра",
            login: "alex",
            avatar_url: "/test-avatar.gif",
            is_active: true,
          },
        ]);
      if (path === endpoint + "/attachments") return Response.json([]);
      if (path === endpoint + "/comments")
        return Response.json({
          comments: [],
          next_cursor: null,
          permissions: { create: { allowed: true } },
        });
    }
    return Response.json(
      { message: "Unexpected " + r.method + " " + path },
      { status: 400 },
    );
  };
}
