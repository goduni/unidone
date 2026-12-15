use super::Agent;
use crate::client::{database_url, json_response, rpc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const ADMIN_TOOLS: &[&str] = &[
    "admin_get_status",
    "admin_list_users",
    "admin_manage_user",
    "admin_update_settings",
    "admin_cleanup_storage",
];

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database"]
async fn mcp_admin_tools_are_hidden_for_non_admins_and_work_for_admins() {
    let pool = PgPool::connect(&database_url()).await.expect("test DB");
    let admin = Agent::connect().await;
    let member = Agent::connect().await;
    set_admin(&pool, admin.client.id(), "true").await;
    set_admin(&pool, member.client.id(), "false").await;
    assert_non_admin_cannot_see_admin_tools(&member).await;
    assert_admin_discovery(&admin).await;
    assert_admin_reads(&admin).await;
    let created_id = assert_admin_user_actions(&admin).await;
    assert_admin_user_revocations(&admin, &created_id).await;
    assert_admin_settings_and_cleanup(&admin).await;
}

async fn set_admin(pool: &PgPool, user_id: Uuid, flag: &str) {
    let sql = if flag == "true" {
        "UPDATE users SET is_admin = true WHERE id = $1"
    } else {
        "UPDATE users SET is_admin = false WHERE id = $1"
    };
    let _ = sqlx::query(sql)
        .bind(user_id)
        .execute(pool)
        .await
        .expect("update admin flag");
}

async fn list_tool_names(agent: &Agent) -> Vec<String> {
    let reply = json_response(
        rpc(&agent.client, &agent.token, "tools/list", json!({})).await,
        200,
    )
    .await;
    reply["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name").to_owned())
        .collect()
}

async fn assert_non_admin_cannot_see_admin_tools(member: &Agent) {
    let names = list_tool_names(member).await;
    assert_eq!(names.len(), 38);
    assert!(!names.iter().any(|name| name.starts_with("admin_")));
    let profile = member.success("whoami", json!({})).await;
    assert_eq!(profile["is_admin"], false);
    let call = json!({"name": "admin_get_status", "arguments": {}});
    let denied = json_response(
        rpc(&member.client, &member.token, "tools/call", call).await,
        200,
    )
    .await;
    assert!(denied["error"].is_object(), "admin tool hidden");
}

async fn assert_admin_discovery(admin: &Agent) {
    let names = list_tool_names(admin).await;
    assert_eq!(names.len(), 43);
    for tool in ADMIN_TOOLS {
        assert!(names.iter().any(|name| name == tool), "missing {tool}");
    }
    let profile = admin.success("whoami", json!({})).await;
    assert_eq!(profile["is_admin"], true);
}

async fn assert_admin_reads(admin: &Agent) {
    let plain = admin.success("admin_get_status", json!({})).await;
    assert!(plain["overview"]["users"]["admins"].as_i64().unwrap_or(0) >= 1);
    assert!(plain.get("audit").is_none());
    let with_audit = admin
        .success("admin_get_status", json!({"audit_limit": 5}))
        .await;
    assert!(with_audit["audit"].is_array());
    let query = json!({"query": admin.client.login(), "filter": "admins"});
    let listed = admin.success("admin_list_users", query).await;
    assert_eq!(listed["users"][0]["id"], json!(admin.client.id()));
}

async fn assert_admin_user_actions(admin: &Agent) -> Value {
    let login = format!("mcp-admin-user-{}", Uuid::new_v4().simple());
    let create = json!({"operation": "create", "name": "Managed", "login": login});
    let created = admin.success("admin_manage_user", create).await;
    let user_id = created["created_user"]["user"]["id"].clone();
    assert!(created["created_user"]["reset"]["token"].is_string());
    let quota = json!({"mode": "custom", "bytes": 2_000_000});
    let update = json!({"operation": "update", "user_id": user_id, "changes": {"is_active": false, "quota": quota}});
    let updated = admin.success("admin_manage_user", update).await;
    assert_eq!(updated["user"]["is_active"], false);
    assert_eq!(updated["user"]["effective_quota_bytes"], 2_000_000);
    let reactivate =
        json!({"operation": "update", "user_id": user_id, "changes": {"is_active": true}});
    assert_eq!(
        admin.success("admin_manage_user", reactivate).await["user"]["is_active"],
        true
    );
    user_id
}

async fn assert_admin_user_revocations(admin: &Agent, user_id: &Value) {
    let rev_sess = json!({"operation": "revoke_sessions", "user_id": user_id});
    assert!(admin.success("admin_manage_user", rev_sess).await["revoked_sessions"].is_object());
    let rev_tok = json!({"operation": "revoke_tokens", "user_id": user_id});
    assert!(admin.success("admin_manage_user", rev_tok).await["revoked_tokens"].is_object());
    let reset = json!({"operation": "issue_password_reset", "user_id": user_id});
    assert!(admin.success("admin_manage_user", reset).await["password_reset"]["token"].is_string());
}

async fn assert_admin_settings_and_cleanup(admin: &Agent) {
    let set_banner = json!({"banner": {"message": "Maintenance", "tone": "warning"}});
    let saved = admin.success("admin_update_settings", set_banner).await;
    assert_eq!(saved["banner"]["message"], "Maintenance");
    let cleared = admin
        .success("admin_update_settings", json!({"banner": null}))
        .await;
    assert_eq!(cleared["banner"], Value::Null);
    let sweep = admin.success("admin_cleanup_storage", json!({})).await;
    assert!(sweep["processed"].is_u64());
}
