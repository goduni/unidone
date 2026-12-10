use super::{Tracker, extended_protection};
use crate::application::notifications::{
    InboxFilter, InboxPage, MarkRead, Marked, Preference, ReminderCommand, ReminderFilter,
    ReminderId, ReminderList, Subscription,
};
use crate::presentation::problem::Problem;
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};

#[tool_router(router=notifications_router,vis="pub(super)")]
#[expect(
    clippy::multiple_inherent_impl,
    reason = "rmcp discovers each group of tools on a separate router impl"
)]
impl Tracker {
    #[tool(meta=extended_protection(),description="Read your inbox across accessible projects. Filter unread_only, paginate with before=next_before and the original read_through to keep its boundary. Returns unread_count and read_through. Listing preserves unread state.",annotations(read_only_hint=true))]
    async fn list_notifications(
        &self,
        Parameters(filter): Parameters<InboxFilter>,
    ) -> Result<Json<InboxPage>, Problem> {
        Ok(Json(self.stores.inbox.list(self.actor, filter).await?))
    }
    #[tool(meta=extended_protection(),description="Mark your selected notification ids as read, or supply through from the inbox read_through boundary.",annotations(idempotent_hint=true))]
    async fn mark_notifications_read(
        &self,
        Parameters(selection): Parameters<MarkRead>,
    ) -> Result<Json<Marked>, Problem> {
        Ok(Json(self.stores.inbox.mark(self.actor, selection).await?))
    }
    #[tool(meta=extended_protection(),description="List your scheduled reminders, optionally for one task using space_id and task_key.",annotations(read_only_hint=true))]
    async fn list_task_reminders(
        &self,
        Parameters(filter): Parameters<ReminderFilter>,
    ) -> Result<Json<ReminderList>, Problem> {
        Ok(Json(ReminderList {
            reminders: self.stores.inbox.reminders(self.actor, filter).await?,
        }))
    }
    #[tool(meta=extended_protection(),description="Create, reschedule or cancel a private reminder. Create with a title and a future RFC 3339 remind_at including offset. Optionally link a task with both space_id and task_key; its current title is used when title is omitted. An optional note accompanies the reminder in your inbox.")]
    async fn manage_task_reminder(
        &self,
        Parameters(command): Parameters<ReminderCommand>,
    ) -> Result<Json<ReminderId>, Problem> {
        Ok(Json(ReminderId {
            reminder_id: self.stores.inbox.manage(self.actor, command).await?,
        }))
    }
    #[tool(meta=extended_protection(),description="Get or set your task or team subscriptions. set_task replaces categories and advance warning_minutes. Team changes are for administrators of the selected space or project.",annotations(idempotent_hint=true))]
    async fn manage_notification_subscription(
        &self,
        Parameters(command): Parameters<Subscription>,
    ) -> Result<Json<Preference>, Problem> {
        Ok(Json(
            self.stores.inbox.subscription(self.actor, command).await?,
        ))
    }
}
