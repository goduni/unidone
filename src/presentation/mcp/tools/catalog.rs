use super::Tracker;
use crate::application::oauth::McpAccess;
use rmcp::{ServerHandler, handler::server::router::tool::ToolRouter, tool_handler};
use std::sync::LazyLock;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "rmcp::tool_handler generates async trait methods without await"
)]
#[tool_handler(router=catalog(self.access_level))]
impl ServerHandler for Tracker {}

fn catalog(access: McpAccess) -> &'static ToolRouter<Tracker> {
    static TASKS: LazyLock<ToolRouter<Tracker>> = LazyLock::new(Tracker::tool_router);
    static BOT_MANAGEMENT: LazyLock<ToolRouter<Tracker>> = LazyLock::new(base_management_catalog);
    static MANAGEMENT: LazyLock<ToolRouter<Tracker>> = LazyLock::new(human_management_catalog);
    static ADMIN: LazyLock<ToolRouter<Tracker>> = LazyLock::new(admin_catalog);
    match access {
        McpAccess::Tasks => &TASKS,
        McpAccess::BotManagement => &BOT_MANAGEMENT,
        McpAccess::Management => &MANAGEMENT,
        McpAccess::Admin => &ADMIN,
    }
}

fn human_management_catalog() -> ToolRouter<Tracker> {
    let mut tools = base_management_catalog();
    tools.merge(Tracker::bots_router());
    tools
}

fn admin_catalog() -> ToolRouter<Tracker> {
    let mut tools = human_management_catalog();
    tools.merge(Tracker::admin_router());
    tools
}

fn base_management_catalog() -> ToolRouter<Tracker> {
    let mut tools = Tracker::tool_router();
    for name in [
        "list_spaces",
        "list_projects",
        "list_project_members",
        "get_task",
    ] {
        tools.remove_route(name);
    }
    tools.merge(Tracker::members_router());
    tools.merge(Tracker::spaces_router());
    tools.merge(Tracker::projects_router());
    tools.merge(Tracker::boards_router());
    tools.merge(Tracker::labels_router());
    tools.merge(Tracker::tasks_router());
    tools.merge(Tracker::files_router());
    tools.merge(Tracker::comments_router());
    tools.merge(Tracker::notifications_router());
    tools
}
