use super::{
    client::{Client, database_url, json_response, rpc},
    project_api::project,
};
use serde_json::{Map, Value, json};
use sqlx::{
    PgPool, Postgres, Transaction,
    postgres::PgArguments,
    query::QueryScalar,
    types::{Decimal, Json},
};
use std::collections::BTreeSet;
use url::form_urlencoded;
use uuid::Uuid;

type ExplainStatement<'query> = QueryScalar<'query, Postgres, Json<Value>, PgArguments>;

struct SearchFixture {
    space: String,
    space_id: String,
    project: String,
    project_key: String,
    board_id: String,
    board_path: String,
    column_id: String,
}

struct McpUser {
    client: Client,
    token: String,
}

impl McpUser {
    async fn signed_in() -> Self {
        let client = Client::signed_in().await;
        let issued = json_response(
            client
                .request("POST", "/api/auth/tokens", json!({"name": "Search tests"}))
                .await,
            201,
        )
        .await;
        let token = issued["token"].as_str().expect("token").to_owned();
        Self { client, token }
    }

    async fn call_ok(&self, tool: &str, payload: Value) -> Value {
        let request = json!({"name": tool, "arguments": payload});
        let response = rpc(&self.client, &self.token, "tools/call", request).await;
        let body = json_response(response, 200).await;
        assert!(body.get("error").is_none(), "unexpected MCP error: {body}");
        assert_ne!(body["result"]["isError"], true, "tool failed: {body}");
        body["result"]["structuredContent"].clone()
    }
}

async fn add_open_column(client: &Client, board_path: &str) -> String {
    let url = format!("{board_path}/columns");
    let res = client.request("POST", &url, json!({"name": "Open"})).await;
    json_response(res, 201).await["id"]
        .as_str()
        .expect("column id")
        .to_owned()
}

async fn open_board(client: &Client, space: &str, key: &str) -> SearchFixture {
    let project_path = project(client, space, key).await;
    let board = &client.read(&format!("{project_path}/boards")).await[0];
    let board_id = board["id"].as_str().expect("board id").to_owned();
    let board_path = format!("{project_path}/boards/{board_id}");
    let column_id = add_open_column(client, &board_path).await;
    let space_id = space.strip_prefix("/api/spaces/").expect("space");
    SearchFixture {
        space: space.to_owned(),
        space_id: space_id.to_owned(),
        project: project_path,
        project_key: key.to_owned(),
        board_id,
        board_path,
        column_id,
    }
}

async fn setup_fixture(client: &Client, key: &str) -> SearchFixture {
    let space = client.create().await;
    open_board(client, &space, key).await
}

async fn add_task(
    client: &Client,
    fixture: &SearchFixture,
    title: &str,
    desc: Option<&str>,
) -> Value {
    let mut payload = json!({
        "title": title,
        "board_id": fixture.board_id,
        "column_id": fixture.column_id
    });
    if let Some(description) = desc {
        payload["description"] = json!(description);
    }
    let url = format!("{}/tasks", fixture.project);
    json_response(client.request("POST", &url, payload).await, 201).await
}

async fn add_comment(client: &Client, fixture: &SearchFixture, task: &Value, body: &str) -> Value {
    let task_id = task["id"].as_str().expect("task id");
    let url = format!("{}/tasks/{task_id}/comments", fixture.project);
    json_response(
        client.request("POST", &url, json!({"body": body})).await,
        201,
    )
    .await
}

fn encode_query(query: &str) -> String {
    form_urlencoded::Serializer::new(String::new())
        .append_pair("q", query)
        .finish()
}

async fn rest_space_refs(client: &Client, space: &str, query: &str) -> Vec<String> {
    let url = format!("{space}/task-search?{}", encode_query(query));
    extract_strings(&client.read(&url).await, "reference")
}

async fn board_refs(client: &Client, fixture: &SearchFixture, query: &str) -> Vec<String> {
    let url = format!("{}/tasks?{}", fixture.board_path, encode_query(query));
    extract_strings(&client.read(&url).await, "reference")
}

async fn mcp_space_refs(user: &McpUser, space_id: &str, query: &str) -> Vec<String> {
    let payload = json!({"space_id": space_id, "query": query});
    let reply = user.call_ok("search_space_tasks", payload).await;
    extract_strings(&reply["tasks"], "task_key")
}

async fn mcp_project_refs(user: &McpUser, fixture: &SearchFixture, query: &str) -> Vec<String> {
    let payload = json!({
        "space_id": fixture.space_id,
        "project_key": fixture.project_key,
        "query": query
    });
    let reply = user.call_ok("search_tasks", payload).await;
    extract_strings(&reply["tasks"], "task_key")
}

fn extract_strings(list: &Value, field: &str) -> Vec<String> {
    list.as_array()
        .expect("array response")
        .iter()
        .map(|row| row[field].as_str().expect("key field").to_owned())
        .collect()
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_supports_ru_en_morphology_mixed_queries_and_substrings() {
    let user = McpUser::signed_in().await;
    let fixture = setup_fixture(&user.client, "MORPH").await;
    let ru_task = add_task(
        &user.client,
        &fixture,
        "Обновление сессий пользователей",
        None,
    )
    .await;
    let en_task = add_task(&user.client, &fixture, "Running background webhooks", None).await;
    let desc = Some("Run worker for /v2/hooks endpoint ERR_429");
    let mixed = add_task(&user.client, &fixture, "Обновление сессий", desc).await;
    assert_morphology_queries(&user, &fixture, [&ru_task, &en_task, &mixed]).await;
}

async fn assert_morphology_queries(user: &McpUser, fixture: &SearchFixture, tasks: [&Value; 3]) {
    let ru_key = tasks[0]["reference"].as_str().expect("ru ref");
    let en_key = tasks[1]["reference"].as_str().expect("en ref");
    let mixed_key = tasks[2]["reference"].as_str().expect("mixed ref");
    let ru_hits = rest_space_refs(&user.client, &fixture.space, "сессия").await;
    assert!(
        ru_hits.iter().any(|key| key == ru_key),
        "RU stem: {ru_hits:?}"
    );
    let en_hits = rest_space_refs(&user.client, &fixture.space, "run").await;
    assert!(
        en_hits.iter().any(|key| key == en_key),
        "EN stem: {en_hits:?}"
    );
    assert_eq!(
        mcp_project_refs(user, fixture, "webhook").await,
        vec![en_key.to_owned()]
    );
    assert_mixed_and_substring(user, fixture, mixed_key).await;
}

async fn assert_mixed_and_substring(user: &McpUser, fixture: &SearchFixture, mixed_key: &str) {
    let expected = vec![mixed_key.to_owned()];
    assert_eq!(
        mcp_space_refs(user, &fixture.space_id, "сессия running").await,
        expected
    );
    assert_eq!(
        board_refs(&user.client, fixture, "/v2/hooks").await,
        expected
    );
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "ERR_429").await,
        expected
    );
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_finds_comment_text_without_duplicates_and_tracks_edits() {
    let user = McpUser::signed_in().await;
    let fixture = setup_fixture(&user.client, "CMT").await;
    let task = add_task(&user.client, &fixture, "Обычная задача", None).await;
    let key = task["reference"].as_str().expect("task ref").to_owned();
    let first_body = "Проблема с сертификатами zxq_unique_comment_token zxq_first_only";
    let second_body = "Повторное упоминание zxq_unique_comment_token и сертификатов";
    let first = add_comment(&user.client, &fixture, &task, first_body).await;
    let _ = add_comment(&user.client, &fixture, &task, second_body).await;
    assert_comment_search_paths(&user, &fixture, &key).await;
    assert_comment_edit_updates_index(&user, &fixture, &task, &first).await;
}

async fn assert_comment_search_paths(user: &McpUser, fixture: &SearchFixture, key: &str) {
    let expected = vec![key.to_owned()];
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "сертификат").await,
        expected
    );
    assert_eq!(
        mcp_space_refs(user, &fixture.space_id, "zxq_unique_comment_token").await,
        expected
    );
    assert_eq!(
        mcp_project_refs(user, fixture, "сертификат").await,
        expected
    );
    assert_eq!(
        board_refs(&user.client, fixture, "zxq_unique_comment_token").await,
        expected
    );
}

async fn assert_comment_edit_updates_index(
    user: &McpUser,
    fixture: &SearchFixture,
    task: &Value,
    first: &Value,
) {
    let task_id = task["id"].as_str().expect("task id");
    let comment_id = first["id"].as_str().expect("comment id");
    let path = format!("{}/tasks/{task_id}/comments/{comment_id}", fixture.project);
    let updated = json!({"body": "Заменённый текст без уникального токена"});
    assert_eq!(
        user.client.request("PATCH", &path, updated).await.status(),
        200
    );
    let edited_hits = rest_space_refs(&user.client, &fixture.space, "заменённый").await;
    assert_eq!(edited_hits.len(), 1);
    let stale_hits = rest_space_refs(&user.client, &fixture.space, "zxq_first_only").await;
    assert!(stale_hits.is_empty(), "stale comment text: {stale_hits:?}");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_ranks_exact_key_first_then_title_description_and_comment() {
    let user = McpUser::signed_in().await;
    let fixture = setup_fixture(&user.client, "RANK").await;
    let ordered = seed_ranking_tasks(&user.client, &fixture).await;
    assert_key_ranking(&user, &fixture, &ordered).await;
    assert_text_ranking_and_safety(&user, &fixture, &ordered).await;
}

async fn seed_ranking_tasks(client: &Client, fixture: &SearchFixture) -> Vec<String> {
    let in_comment = add_task(client, fixture, "Несвязанная карточка один", None).await;
    let _ = add_comment(client, fixture, &in_comment, "Диагностики сбоев RANK-4").await;
    let desc = Some("Подробная диагностика сервиса и ссылка RANK-4");
    let in_desc = add_task(client, fixture, "Несвязанная карточка два", desc).await;
    let in_title = add_task(client, fixture, "Диагностика RANK-4", None).await;
    let exact_key = add_task(client, fixture, "Целевая карточка", None).await;
    assert_eq!(exact_key["reference"], "RANK-4");
    [exact_key, in_title, in_desc, in_comment]
        .iter()
        .map(|task| task["reference"].as_str().expect("ref").to_owned())
        .collect()
}

async fn assert_key_ranking(user: &McpUser, fixture: &SearchFixture, refs: &[String]) {
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "rank-4").await,
        refs
    );
    assert_eq!(
        mcp_space_refs(user, &fixture.space_id, "RANK-4").await,
        refs
    );
    assert_eq!(mcp_project_refs(user, fixture, "RANK-4").await, refs);
}

async fn assert_text_ranking_and_safety(user: &McpUser, fixture: &SearchFixture, refs: &[String]) {
    let text_order = &refs[1..];
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "диагностик").await,
        text_order
    );
    assert_eq!(
        mcp_project_refs(user, fixture, "диагностика").await,
        text_order
    );
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "RANK-")
            .await
            .len(),
        refs.len()
    );
    let dash = rest_space_refs(&user.client, &fixture.space, "-целевая").await;
    assert_eq!(dash, vec!["RANK-4".to_owned()]);
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_respects_project_membership_for_tasks_keys_and_comments() {
    let owner = McpUser::signed_in().await;
    let member = McpUser::signed_in().await;
    let visible = setup_fixture(&owner.client, "PUB").await;
    let secret = setup_secret_project(&owner.client, &member.client, &visible).await;
    let pub_task = add_task(&owner.client, &visible, "Открытая задача", None).await;
    let _ = add_comment(&owner.client, &visible, &pub_task, "visible_delta_comment").await;
    let sec_desc = Some("secret_beta_token");
    let sec_task = add_task(&owner.client, &secret, "secret_alpha_token", sec_desc).await;
    let _ = add_comment(&owner.client, &secret, &sec_task, "secret_gamma_comment").await;
    assert_isolation(&owner, &member, &visible, &sec_task).await;
}

async fn setup_secret_project(
    owner: &Client,
    member: &Client,
    visible: &SearchFixture,
) -> SearchFixture {
    assert_eq!(owner.add(&visible.space, member, "member").await, 201);
    let add_pub = format!("{}/members", visible.project);
    let body = json!({"login": member.login(), "role": "member"});
    assert_eq!(owner.request("POST", &add_pub, body).await.status(), 201);
    open_board(owner, &visible.space, "SEC").await
}

async fn assert_isolation(
    owner: &McpUser,
    member: &McpUser,
    visible: &SearchFixture,
    sec_task: &Value,
) {
    let sec_key = sec_task["reference"].as_str().expect("secret key");
    let queries = [
        sec_key,
        "SEC-",
        "secret_alpha_token",
        "secret_beta_token",
        "secret_gamma_comment",
    ];
    for query in queries {
        assert_secret_hidden(owner, member, visible, (query, sec_key)).await;
    }
    let pub_hits = rest_space_refs(&member.client, &visible.space, "visible_delta_comment").await;
    assert_eq!(pub_hits, vec!["PUB-1".to_owned()]);
}

async fn assert_secret_hidden(
    owner: &McpUser,
    member: &McpUser,
    visible: &SearchFixture,
    target: (&str, &str),
) {
    let (query, sec_key) = target;
    let owner_hits = rest_space_refs(&owner.client, &visible.space, query).await;
    assert_eq!(owner_hits, vec![sec_key.to_owned()], "owner sees {query}");
    let member_rest = rest_space_refs(&member.client, &visible.space, query).await;
    assert!(member_rest.is_empty(), "member leaked {query}");
    let member_mcp = mcp_space_refs(member, &visible.space_id, query).await;
    assert!(member_mcp.is_empty(), "MCP member leaked {query}");
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_handles_stopwords_and_mixed_stopword_phrases() {
    let user = McpUser::signed_in().await;
    let fixture = setup_fixture(&user.client, "STOP").await;
    let en_task = add_task(&user.client, &fixture, "Running the worker", None).await;
    let ru_task = add_task(&user.client, &fixture, "Работа и тесты", None).await;
    let _ = add_task(&user.client, &fixture, "Обычный заголовок", None).await;
    let en_key = en_task["reference"].as_str().expect("en ref");
    let ru_key = ru_task["reference"].as_str().expect("ru ref");
    assert_stopword_queries(&user, &fixture, en_key, ru_key).await;
}

async fn assert_stopword_queries(
    user: &McpUser,
    fixture: &SearchFixture,
    en_key: &str,
    ru_key: &str,
) {
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "the").await,
        vec![en_key.to_owned()]
    );
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "и").await,
        vec![ru_key.to_owned()]
    );
    assert_eq!(
        rest_space_refs(&user.client, &fixture.space, "в running").await,
        vec![en_key.to_owned()]
    );
    assert_eq!(
        mcp_space_refs(user, &fixture.space_id, "в running").await,
        vec![en_key.to_owned()]
    );
}

#[derive(Clone, Copy)]
enum ExplainMode {
    KeyLookup,
    GinIndexes,
}

struct ExplainQuery {
    space_id: Uuid,
    user_id: Uuid,
    raw: &'static str,
    like_pattern: &'static str,
    key_project: Option<&'static str>,
    key_number: Option<Decimal>,
    key_prefix: Option<&'static str>,
}

#[derive(Default)]
struct PlanSummary {
    indexes: BTreeSet<String>,
    has_correlated_subplan: bool,
}

fn inspect_plan_node(node: &Value, summary: &mut PlanSummary) {
    if let Some(map) = node.as_object() {
        record_plan_fields(map, summary);
        for nested in map.values() {
            inspect_plan_node(nested, summary);
        }
    } else if let Some(children) = node.as_array() {
        for child in children {
            inspect_plan_node(child, summary);
        }
    } else {
        // Primitive JSON values do not contain nested plan nodes.
    }
}

fn record_plan_fields(map: &Map<String, Value>, summary: &mut PlanSummary) {
    if let Some(index_name) = map.get("Index Name").and_then(Value::as_str) {
        let _ = summary.indexes.insert(index_name.to_owned());
    }
    if map.get("Parent Relationship").and_then(Value::as_str) == Some("SubPlan") {
        summary.has_correlated_subplan = true;
    }
    if map
        .get("Filter")
        .and_then(Value::as_str)
        .is_some_and(|filter_text| filter_text.contains("SubPlan"))
    {
        summary.has_correlated_subplan = true;
    }
}

async fn explain_search_hits(
    pool: &PgPool,
    mode: ExplainMode,
    query_spec: &ExplainQuery,
) -> PlanSummary {
    const EXPLAIN_SQL: &str = concat!(
        "EXPLAIN (FORMAT JSON) ",
        include_str!("../../src/infrastructure/postgres/tasks/search_hits.sql")
    );
    let mut tx = pool.begin().await.expect("begin explain transaction");
    configure_explain_tx(&mut tx, mode).await;
    let plan: Json<Value> = bind_explain_query(sqlx::query_scalar(EXPLAIN_SQL), query_spec)
        .fetch_one(&mut *tx)
        .await
        .expect("explain search_hits");
    tx.rollback().await.expect("rollback explain transaction");
    let mut summary = PlanSummary::default();
    inspect_plan_node(&plan.0, &mut summary);
    summary
}

async fn configure_explain_tx(tx: &mut Transaction<'_, Postgres>, mode: ExplainMode) {
    let _ = sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut **tx)
        .await
        .expect("disable seqscan");
    match mode {
        ExplainMode::KeyLookup => {}
        ExplainMode::GinIndexes => {
            let _ = sqlx::query("SET LOCAL enable_nestloop = off")
                .execute(&mut **tx)
                .await
                .expect("disable nestloop");
            let _ = sqlx::query("SET LOCAL enable_mergejoin = off")
                .execute(&mut **tx)
                .await
                .expect("disable mergejoin");
        }
    }
}

fn bind_explain_query<'query>(
    statement: ExplainStatement<'query>,
    query_spec: &'query ExplainQuery,
) -> ExplainStatement<'query> {
    statement
        .bind(query_spec.space_id)
        .bind(query_spec.user_id)
        .bind(None::<Uuid>)
        .bind(query_spec.raw)
        .bind(query_spec.like_pattern)
        .bind(query_spec.key_project)
        .bind(query_spec.key_number)
        .bind(query_spec.key_prefix)
        .bind("")
        .bind("")
        .bind(None::<Decimal>)
        .bind(20_i64)
        .bind(0_i64)
}

#[tokio::test]
#[ignore = "requires a migrated PostgreSQL database in AUTH_TEST_DATABASE_URL"]
async fn search_explain_uses_key_and_gin_indexes_without_or_exists() {
    let user = McpUser::signed_in().await;
    let fixture = setup_fixture(&user.client, "PLAN").await;
    let desc = Some("Описание сертификата доступа");
    let task = add_task(&user.client, &fixture, "Сертификат доступа", desc).await;
    let _ = add_comment(&user.client, &fixture, &task, "Подробности сертификата").await;
    let space_id = Uuid::parse_str(&fixture.space_id).expect("space uuid");
    let pool = PgPool::connect(&database_url()).await.expect("test db");
    assert_key_explain_plan(&pool, space_id, user.client.id()).await;
    assert_gin_explain_plan(&pool, space_id, user.client.id()).await;
}

fn assert_plan_indexes(summary: &PlanSummary, expected: &[&str]) {
    assert!(!summary.has_correlated_subplan, "correlated OR EXISTS plan");
    for index in expected {
        assert!(
            summary.indexes.contains(*index),
            "expected {index} in {:?}",
            summary.indexes
        );
    }
}

async fn assert_key_explain_plan(pool: &PgPool, space_id: Uuid, user_id: Uuid) {
    let key_query = ExplainQuery {
        space_id,
        user_id,
        raw: "PLAN-1",
        like_pattern: "%plan-1%",
        key_project: Some("PLAN"),
        key_number: Some(Decimal::from(1)),
        key_prefix: Some("1%"),
    };
    let summary = explain_search_hits(pool, ExplainMode::KeyLookup, &key_query).await;
    assert_plan_indexes(
        &summary,
        &["projects_space_id_key_key", "tasks_project_id_number_key"],
    );
}

async fn assert_gin_explain_plan(pool: &PgPool, space_id: Uuid, user_id: Uuid) {
    let text_query = ExplainQuery {
        space_id,
        user_id,
        raw: "сертификат",
        like_pattern: "%сертификат%",
        key_project: None,
        key_number: None,
        key_prefix: None,
    };
    let summary = explain_search_hits(pool, ExplainMode::GinIndexes, &text_query).await;
    let expected = [
        "tasks_search_fts",
        "tasks_title_trgm",
        "tasks_description_trgm",
        "task_comments_search_fts",
        "task_comments_body_trgm",
    ];
    assert_plan_indexes(&summary, &expected);
}
