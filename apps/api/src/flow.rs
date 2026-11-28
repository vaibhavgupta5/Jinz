//! Flows: the engine that walks people through a graph, and the API the builder uses.
//!
//! A person in a flow is a "run" with a pointer to the next step. Waits are timestamps in the database,
//! so nothing is lost when the service restarts. Messages are queued and sent by the WhatsApp service,
//! which paces them.

use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Duration, Utc};
use jinz_auth::Permission;
use jinz_db::inbox::Ingested;
use jinz_db::{Db, DbError, DbResult};
use jinz_wa::flowgraph::{self, next_node, node, trigger, validate};
use jinz_wa::render;
use rand::SeedableRng;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

const MAX_STEPS_PER_RUN: i32 = 200;
const MAX_NODES_PER_TICK: usize = 30;

// ---------------------------------------------------------------- engine

/// Put one person at the first step after the start. Returns false if they are already in this flow.
pub async fn enrol(
    db: &Db,
    org: Uuid,
    flow: Uuid,
    contact: Uuid,
    account: Option<Uuid>,
    why: &str,
) -> DbResult<bool> {
    let f = sqlx::query("select graph, settings from flows where id = $1 and org_id = $2")
        .bind(flow)
        .bind(org)
        .fetch_optional(&db.pool)
        .await?
        .ok_or(DbError::NotFound)?;
    let graph: Value = f.get("graph");
    let Some(start) = trigger(&graph).and_then(|t| t["id"].as_str().map(String::from)) else {
        return Ok(false);
    };
    let first = next_node(&graph, &start, "out");
    let account = account.or_else(|| {
        f.get::<Value, _>("settings")["account_id"]
            .as_str()
            .and_then(|s| s.parse().ok())
    });
    let n = sqlx::query("insert into flow_runs (org_id, flow_id, contact_id, node_id, status, wake_at, context) values ($1,$2,$3,$4,'running',now(),$5) on conflict do nothing")
        .bind(org).bind(flow).bind(contact).bind(first).bind(json!({ "account_id": account, "why": why, "since": Utc::now().to_rfc3339() }))
        .execute(&db.pool).await?.rows_affected();
    Ok(n > 0)
}

/// A message arrived. Start flows that listen for it, and let waiting runs continue if they were waiting for this reply.
pub async fn on_inbound(
    db: &Db,
    org: Uuid,
    account: Uuid,
    ing: &Ingested,
    body: &str,
) -> DbResult<usize> {
    let mut started = 0;
    // 1. Runs that were waiting for a reply from this person.
    let woke = sqlx::query("select r.id, r.flow_id, r.node_id, f.graph from flow_runs r join flows f on f.id = r.flow_id where r.contact_id = $1 and r.status = 'waiting' and r.context->>'waiting_reply' = 'true'")
        .bind(ing.contact_id).fetch_all(&db.pool).await?;
    for r in woke {
        let (graph, node_id): (Value, Option<String>) = (r.get("graph"), r.get("node_id"));
        let next = node_id
            .as_deref()
            .and_then(|n| next_node(&graph, n, "replied"));
        sqlx::query("update flow_runs set node_id = $2, status = 'running', wake_at = now(), context = context - 'waiting_reply', updated_at = now() where id = $1")
            .bind(r.get::<Uuid, _>("id")).bind(next).execute(&db.pool).await?;
        log(db, r.get("id"), node_id.as_deref(), "replied", json!({})).await?;
    }
    if ing.opted_out {
        return Ok(0);
    }
    // 2. Flows that start on a keyword or a new person.
    let flows = sqlx::query("select id, graph from flows where org_id = $1 and status = 'on'")
        .bind(org)
        .fetch_all(&db.pool)
        .await?;
    for f in flows {
        let graph: Value = f.get("graph");
        let Some(t) = trigger(&graph) else { continue };
        let hit = match t["type"].as_str() {
            Some("trigger_new") => ing.new_contact,
            Some("trigger_keyword") => {
                let low = body.to_lowercase();
                t["data"]["words"].as_array().is_some_and(|w| {
                    w.iter()
                        .filter_map(Value::as_str)
                        .any(|x| low.contains(&x.trim().to_lowercase()))
                })
            }
            _ => false,
        };
        if hit
            && enrol(
                db,
                org,
                f.get("id"),
                ing.contact_id,
                Some(account),
                "message",
            )
            .await?
        {
            started += 1;
        }
    }
    Ok(started)
}

/// Tags changed on a contact: start flows that wait for one of the new tags.
pub async fn on_tags_added(db: &Db, org: Uuid, contact: Uuid, added: &[String]) -> DbResult<usize> {
    if added.is_empty() {
        return Ok(0);
    }
    let flows = sqlx::query("select id, graph from flows where org_id = $1 and status = 'on'")
        .bind(org)
        .fetch_all(&db.pool)
        .await?;
    let mut started = 0;
    for f in flows {
        let graph: Value = f.get("graph");
        let Some(t) = trigger(&graph) else { continue };
        if t["type"] == "trigger_tag"
            && t["data"]["tag"]
                .as_str()
                .is_some_and(|x| added.iter().any(|a| a.eq_ignore_ascii_case(x.trim())))
            && enrol(db, org, f.get("id"), contact, None, "tag").await?
        {
            started += 1;
        }
    }
    Ok(started)
}

async fn log(db: &Db, run: Uuid, node: Option<&str>, event: &str, detail: Value) -> DbResult<()> {
    sqlx::query(
        "insert into flow_run_events (run_id, node_id, event, detail) values ($1,$2,$3,$4)",
    )
    .bind(run)
    .bind(node)
    .bind(event)
    .bind(detail)
    .execute(&db.pool)
    .await?;
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct FlowReport {
    pub enrolled: u64,
    pub steps: u32,
    pub finished: u32,
}

/// Fire date-and-time starts, then move every due run forward.
pub async fn tick(db: &Db, now: DateTime<Utc>) -> DbResult<FlowReport> {
    let mut rep = FlowReport::default();
    rep.enrolled += fire_schedules(db, now).await?;
    let due = sqlx::query("select r.id, r.org_id, r.flow_id, r.contact_id, r.node_id, r.status, r.context, r.steps, r.created_at, f.graph, f.settings, f.status as flow_status
                           from flow_runs r join flows f on f.id = r.flow_id
                           where r.status in ('running','waiting') and r.wake_at <= $1 order by r.wake_at limit 100")
        .bind(now).fetch_all(&db.pool).await?;
    for r in due {
        run_one(db, &r, now, &mut rep).await?;
    }
    Ok(rep)
}

async fn fire_schedules(db: &Db, now: DateTime<Utc>) -> DbResult<u64> {
    let flows =
        sqlx::query("select id, org_id, graph, settings, stats from flows where status = 'on'")
            .fetch_all(&db.pool)
            .await?;
    let mut total = 0;
    for f in flows {
        let (graph, stats): (Value, Value) = (f.get("graph"), f.get("stats"));
        let Some(t) = trigger(&graph) else { continue };
        let (Some(tid), Some(at)) = (
            t["id"].as_str(),
            t["data"]["at"]
                .as_str()
                .and_then(|a| DateTime::parse_from_rfc3339(a).ok()),
        ) else {
            continue;
        };
        if t["type"] != "trigger_time"
            || at.with_timezone(&Utc) > now
            || stats["fired"][tid].is_string()
        {
            continue;
        }
        let (org, id): (Uuid, Uuid) = (f.get("org_id"), f.get("id"));
        let first = next_node(&graph, tid, "out");
        let account = f.get::<Value, _>("settings")["account_id"]
            .as_str()
            .and_then(|s| s.parse::<Uuid>().ok());
        let tag = t["data"]["tag"]
            .as_str()
            .map(str::trim)
            .filter(|x| !x.is_empty());
        let n = sqlx::query("insert into flow_runs (org_id, flow_id, contact_id, node_id, status, wake_at, context)
                             select $1, $2, c.id, $3, 'running', now(), $4 from contacts c where c.org_id = $1 and c.wa_consent <> 'opted_out' and ($5::text is null or $5 = any(c.tags)) on conflict do nothing")
            .bind(org).bind(id).bind(first).bind(json!({ "account_id": account, "why": "schedule", "since": now.to_rfc3339() })).bind(tag)
            .execute(&db.pool).await?.rows_affected();
        sqlx::query("update flows set stats = jsonb_set(stats || jsonb_build_object('fired', coalesce(stats->'fired', '{}'::jsonb)), array['fired', $2], to_jsonb($3::text), true) where id = $1").bind(id).bind(tid).bind(now.to_rfc3339()).execute(&db.pool).await?;
        total += n;
    }
    Ok(total)
}

async fn finish(
    db: &Db,
    run: Uuid,
    status: &str,
    note: Option<&str>,
    rep: &mut FlowReport,
) -> DbResult<()> {
    sqlx::query("update flow_runs set status = $2, note = $3, wake_at = null, updated_at = now() where id = $1").bind(run).bind(status).bind(note).execute(&db.pool).await?;
    log(db, run, None, status, json!({ "note": note })).await?;
    rep.finished += 1;
    Ok(())
}

async fn run_one(
    db: &Db,
    r: &sqlx::postgres::PgRow,
    now: DateTime<Utc>,
    rep: &mut FlowReport,
) -> DbResult<()> {
    let (id, org, contact): (Uuid, Uuid, Uuid) =
        (r.get("id"), r.get("org_id"), r.get("contact_id"));
    let graph: Value = r.get("graph");
    let mut ctx: Value = r.get("context");
    let mut steps: i32 = r.get("steps");
    let mut current: Option<String> = r.get("node_id");
    if r.get::<String, _>("flow_status") == "off" {
        return Ok(()); // paused: keep their place
    }
    // Waiting for a reply and the time ran out: take the "no reply" exit.
    if r.get::<String, _>("status") == "waiting" && ctx["waiting_reply"] == true {
        current = current
            .as_deref()
            .and_then(|n| next_node(&graph, n, "timeout"));
        ctx.as_object_mut().map(|o| o.remove("waiting_reply"));
        log(
            db,
            id,
            r.get::<Option<String>, _>("node_id").as_deref(),
            "timeout",
            json!({}),
        )
        .await?;
    }
    let mut rng = rand::rngs::StdRng::from_entropy();
    for _ in 0..MAX_NODES_PER_TICK {
        let Some(nid) = current.clone() else {
            return finish(db, id, "done", None, rep).await;
        };
        let Some(n) = node(&graph, &nid) else {
            return finish(
                db,
                id,
                "failed",
                Some("A step was removed from the flow"),
                rep,
            )
            .await;
        };
        steps += 1;
        rep.steps += 1;
        if steps > MAX_STEPS_PER_RUN {
            return finish(db, id, "failed", Some("Too many steps in one run"), rep).await;
        }
        let data = &n["data"];
        let kind = n["type"].as_str().unwrap_or("");
        match kind {
            "end" => return finish(db, id, "done", None, rep).await,
            "wait" => {
                let at = now + Duration::minutes(data["minutes"].as_i64().unwrap_or(1));
                let next = next_node(&graph, &nid, "out");
                log(db, id, Some(&nid), "wait", json!({ "until": at })).await?;
                sqlx::query("update flow_runs set node_id = $2, status = 'waiting', wake_at = $3, context = $4, steps = $5, updated_at = now() where id = $1")
                    .bind(id).bind(next).bind(at).bind(&ctx).bind(steps).execute(&db.pool).await?;
                return Ok(());
            }
            "wait_reply" => {
                let at = now + Duration::minutes(data["minutes"].as_i64().unwrap_or(60));
                ctx["waiting_reply"] = json!(true);
                log(db, id, Some(&nid), "wait_reply", json!({ "until": at })).await?;
                sqlx::query("update flow_runs set node_id = $2, status = 'waiting', wake_at = $3, context = $4, steps = $5, updated_at = now() where id = $1")
                    .bind(id).bind(&nid).bind(at).bind(&ctx).bind(steps).execute(&db.pool).await?;
                return Ok(());
            }
            "tag" => {
                let tag = data["tag"].as_str().unwrap_or("").trim().to_string();
                if data["remove"] == true {
                    sqlx::query("update contacts set tags = array_remove(tags, $2) where id = $1")
                        .bind(contact)
                        .bind(&tag)
                        .execute(&db.pool)
                        .await?;
                } else {
                    sqlx::query("update contacts set tags = (select array_agg(distinct t) from unnest(tags || array[$2]) t) where id = $1").bind(contact).bind(&tag).execute(&db.pool).await?;
                }
                log(
                    db,
                    id,
                    Some(&nid),
                    if data["remove"] == true {
                        "tag_removed"
                    } else {
                        "tag_added"
                    },
                    json!({ "tag": tag }),
                )
                .await?;
                current = next_node(&graph, &nid, "out");
            }
            "send" => {
                let c = sqlx::query("select name, fields, wa_consent from contacts where id = $1")
                    .bind(contact)
                    .fetch_one(&db.pool)
                    .await?;
                if c.get::<String, _>("wa_consent") == "opted_out" {
                    return finish(
                        db,
                        id,
                        "stopped",
                        Some("They asked not to be messaged"),
                        rep,
                    )
                    .await;
                }
                let account: Option<Uuid> = ctx["account_id"].as_str().and_then(|s| s.parse().ok());
                let account = match account {
                    Some(a) => Some(a),
                    None => sqlx::query_scalar("select id from wa_accounts where org_id = $1 and status = 'connected' order by created_at limit 1").bind(org).fetch_optional(&db.pool).await?,
                };
                let Some(account) = account else {
                    // No number to send from yet: wait and try again.
                    sqlx::query("update flow_runs set node_id = $2, status = 'waiting', wake_at = $3, note = 'No connected WhatsApp number', steps = $4, updated_at = now() where id = $1")
                        .bind(id).bind(&nid).bind(now + Duration::minutes(5)).bind(steps - 1).execute(&db.pool).await?;
                    return Ok(());
                };
                let mut body = data["body"].as_str().unwrap_or("").to_string();
                if body.trim().is_empty() {
                    if let Some(t) = data["template_id"]
                        .as_str()
                        .and_then(|t| t.parse::<Uuid>().ok())
                    {
                        body = sqlx::query_scalar(
                            "select body from message_templates where id = $1 and org_id = $2",
                        )
                        .bind(t)
                        .bind(org)
                        .fetch_optional(&db.pool)
                        .await?
                        .unwrap_or_default();
                    }
                }
                let mut vars: HashMap<String, String> = HashMap::new();
                vars.insert(
                    "name".into(),
                    c.get::<Option<String>, _>("name")
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| {
                            if body.contains("{name}") {
                                "there".into()
                            } else {
                                String::new()
                            }
                        }),
                );
                if let Value::Object(m) = c.get::<Value, _>("fields") {
                    for (k, v) in m {
                        if let Some(s) = v.as_str() {
                            vars.insert(k, s.to_string());
                        }
                    }
                }
                let text = render(&body, &vars, &mut rng);
                let conv: Uuid = sqlx::query_scalar("insert into conversations (org_id, contact_id, wa_account_id, last_message_at) values ($1,$2,$3,$4) on conflict (wa_account_id, contact_id) do update set last_message_at = $4 returning id")
                    .bind(org).bind(contact).bind(account).bind(now).fetch_one(&db.pool).await?;
                sqlx::query("insert into messages (org_id, conversation_id, direction, kind, body, status, sent_by) values ($1,$2,'out','text',$3,'queued','automation')").bind(org).bind(conv).bind(&text).execute(&db.pool).await?;
                log(db, id, Some(&nid), "sent", json!({ "text": text })).await?;
                current = next_node(&graph, &nid, "out");
            }
            "condition" => {
                let yes = match data["kind"].as_str() {
                    Some("replied") => {
                        let since: DateTime<Utc> = ctx["since"].as_str().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|| r.get("created_at"));
                        sqlx::query_scalar::<_, i32>("select 1 from messages m join conversations cv on cv.id = m.conversation_id where cv.contact_id = $1 and m.direction = 'in' and m.created_at > $2 limit 1")
                            .bind(contact).bind(since).fetch_optional(&db.pool).await?.is_some()
                    }
                    Some("has_tag") => sqlx::query_scalar::<_, i32>("select 1 from contacts where id = $1 and $2 = any(tags)").bind(contact).bind(data["tag"].as_str().unwrap_or("").trim()).fetch_optional(&db.pool).await?.is_some(),
                    Some("field") => sqlx::query_scalar::<_, i32>("select 1 from contacts where id = $1 and lower(coalesce(fields->>$2, '')) = lower($3)").bind(contact).bind(data["field"].as_str().unwrap_or("").trim().to_lowercase()).bind(data["equals"].as_str().unwrap_or("").trim()).fetch_optional(&db.pool).await?.is_some(),
                    _ => false,
                };
                log(
                    db,
                    id,
                    Some(&nid),
                    if yes { "yes" } else { "no" },
                    json!({}),
                )
                .await?;
                current = next_node(&graph, &nid, if yes { "yes" } else { "no" });
            }
            "split" => {
                let pct = data["percent"].as_i64().unwrap_or(50) as u128;
                let salt = nid
                    .bytes()
                    .fold(7u128, |a, b| a.wrapping_mul(31).wrapping_add(u128::from(b)));
                let h = (contact.as_u128() ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15) % 100;
                let a = h < pct;
                log(
                    db,
                    id,
                    Some(&nid),
                    if a { "group_a" } else { "group_b" },
                    json!({}),
                )
                .await?;
                current = next_node(&graph, &nid, if a { "a" } else { "b" });
            }
            _ => return finish(db, id, "failed", Some("Unknown step"), rep).await,
        }
    }
    // Long run of instant steps: continue next tick.
    sqlx::query("update flow_runs set node_id = $2, status = 'running', wake_at = $3, context = $4, steps = $5, updated_at = now() where id = $1")
        .bind(id).bind(current).bind(now + Duration::seconds(2)).bind(&ctx).bind(steps).execute(&db.pool).await?;
    Ok(())
}

// ---------------------------------------------------------------- API

fn starter() -> Value {
    json!({
        "nodes": [
            { "id": "start", "type": "trigger_keyword", "position": { "x": 0, "y": 0 }, "data": { "words": ["price"] } },
            { "id": "hello", "type": "send", "position": { "x": 0, "y": 140 }, "data": { "body": "Hi {name:there}, thanks for writing! " } },
            { "id": "done", "type": "end", "position": { "x": 0, "y": 280 }, "data": {} }
        ],
        "edges": [
            { "id": "e1", "source": "start", "target": "hello" },
            { "id": "e2", "source": "hello", "target": "done" }
        ]
    })
}

#[derive(Deserialize)]
pub struct NewFlow {
    name: String,
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<NewFlow>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the flow a name.".into()));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into flows (org_id, name, graph, created_by) values ($1,$2,$3,$4) returning id",
    )
    .bind(org)
    .bind(b.name.trim())
    .bind(starter())
    .bind(c.sub)
    .fetch_one(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select f.id, f.name, f.status, f.graph, f.updated_at,
            (select count(*) from flow_runs r where r.flow_id = f.id and r.status in ('running','waiting')) as active,
            (select count(*) from flow_runs r where r.flow_id = f.id and r.status = 'done') as done
         from flows f where f.org_id = $1 order by f.updated_at desc").bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| {
        let g: Value = r.get("graph");
        json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
            "steps": g["nodes"].as_array().map_or(0, Vec::len), "trigger": trigger(&g).and_then(|t| t["type"].as_str()).map(flowgraph::label),
            "active": r.get::<i64, _>("active"), "done": r.get::<i64, _>("done"), "updated_at": r.get::<DateTime<Utc>, _>("updated_at"),
            "problems": validate(&g).len() })
    }).collect();
    Ok(Json(json!({ "flows": items })))
}

pub async fn get(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let r = sqlx::query("select id, name, status, graph, settings, version from flows where id = $1 and org_id = $2").bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(DbError::from)?.ok_or(ApiError::NotFound)?;
    let g: Value = r.get("graph");
    Ok(Json(
        json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
        "graph": g, "settings": r.get::<Value, _>("settings"), "version": r.get::<i32, _>("version"), "problems": validate(&g) }),
    ))
}

#[derive(Deserialize)]
pub struct Save {
    name: String,
    graph: Value,
    #[serde(default)]
    settings: Value,
}

pub async fn save(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<Save>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the flow a name.".into()));
    }
    if b.graph.to_string().len() > 400_000 {
        return Err(ApiError::BadRequest("This flow is too large.".into()));
    }
    let nodes = b.graph["nodes"].as_array().map_or(0, Vec::len);
    if nodes > flowgraph::MAX_NODES {
        return Err(ApiError::BadRequest(format!(
            "A flow can have up to {} steps.",
            flowgraph::MAX_NODES
        )));
    }
    let n = sqlx::query("update flows set name = $3, graph = $4, settings = $5, version = version + 1 where id = $1 and org_id = $2")
        .bind(id).bind(org).bind(b.name.trim()).bind(&b.graph).bind(if b.settings.is_object() { b.settings.clone() } else { json!({}) })
        .execute(&s.db.pool).await.map_err(DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "problems": validate(&b.graph) })))
}

#[derive(Deserialize)]
pub struct SetStatus {
    status: String,
}

pub async fn set_status(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<SetStatus>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if !["on", "off"].contains(&b.status.as_str()) {
        return Err(ApiError::BadRequest("Choose on or off.".into()));
    }
    let g: Value = sqlx::query_scalar("select graph from flows where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .fetch_optional(&s.db.pool)
        .await
        .map_err(DbError::from)?
        .ok_or(ApiError::NotFound)?;
    if b.status == "on" {
        if let Some(p) = validate(&g).first() {
            return Err(ApiError::BadRequest(format!(
                "Fix this first: {}",
                p.message
            )));
        }
    }
    sqlx::query("update flows set status = $3 where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .bind(&b.status)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    Ok(Json(json!({ "status": b.status })))
}

pub async fn delete(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    sqlx::query("delete from flows where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn runs(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select r.id, r.node_id, r.status, r.wake_at, r.note, r.steps, r.created_at, r.updated_at, ct.name, ct.phone_e164
                            from flow_runs r join contacts ct on ct.id = r.contact_id where r.flow_id = $1 and r.org_id = $2 order by r.updated_at desc limit 100")
        .bind(id).bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let counts = sqlx::query(
        "select status, count(*) as n from flow_runs where flow_id = $1 group by status",
    )
    .bind(id)
    .fetch_all(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    let counts: serde_json::Map<String, Value> = counts
        .iter()
        .map(|r| (r.get::<String, _>("status"), json!(r.get::<i64, _>("n"))))
        .collect();
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "node_id": r.get::<Option<String>, _>("node_id"), "status": r.get::<String, _>("status"),
        "wake_at": r.get::<Option<DateTime<Utc>>, _>("wake_at"), "note": r.get::<Option<String>, _>("note"), "steps": r.get::<i32, _>("steps"),
        "name": r.get::<Option<String>, _>("name"), "phone": r.get::<String, _>("phone_e164"), "started_at": r.get::<DateTime<Utc>, _>("created_at"), "updated_at": r.get::<DateTime<Utc>, _>("updated_at"),
    })).collect();
    Ok(Json(json!({ "counts": counts, "runs": items })))
}

pub async fn run_events(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, _id, run)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select e.node_id, e.event, e.detail, e.at from flow_run_events e join flow_runs r on r.id = e.run_id where e.run_id = $1 and r.org_id = $2 order by e.id")
        .bind(run).bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({ "node_id": r.get::<Option<String>, _>("node_id"), "event": r.get::<String, _>("event"), "detail": r.get::<Value, _>("detail"), "at": r.get::<DateTime<Utc>, _>("at") })).collect();
    Ok(Json(json!({ "events": items })))
}

#[derive(Deserialize)]
pub struct TestBody {
    contact_id: Uuid,
}

/// Run one contact through the flow right now, even when the flow is off. For trying it on yourself.
pub async fn test(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<TestBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let g: Value = sqlx::query_scalar("select graph from flows where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .fetch_optional(&s.db.pool)
        .await
        .map_err(DbError::from)?
        .ok_or(ApiError::NotFound)?;
    if let Some(p) = validate(&g).first() {
        return Err(ApiError::BadRequest(format!(
            "Fix this first: {}",
            p.message
        )));
    }
    let own: Option<i32> =
        sqlx::query_scalar("select 1 from contacts where id = $1 and org_id = $2")
            .bind(b.contact_id)
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(DbError::from)?;
    own.ok_or(ApiError::NotFound)?;
    // A test run proceeds even if the flow is off.
    let started = enrol(&s.db, org, id, b.contact_id, None, "test").await?;
    sqlx::query("update flow_runs set context = context || '{\"test\": true}'::jsonb where flow_id = $1 and contact_id = $2 and status in ('running','waiting')").bind(id).bind(b.contact_id).execute(&s.db.pool).await.map_err(DbError::from)?;
    if !started {
        return Err(ApiError::BadRequest(
            "This person is already going through the flow.".into(),
        ));
    }
    Ok(Json(json!({ "started": true })))
}
