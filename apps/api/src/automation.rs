//! Automations: "when X happens, do these steps". Triggers start runs; `run_due` advances them.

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
use jinz_wa::render;
use rand::SeedableRng;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

const MAX_STEPS: usize = 20;

/// Check a trigger/steps pair from the user. Returns a plain-language problem if invalid.
pub fn validate(trigger: &Value, steps: &Value) -> Result<(), String> {
    match trigger.get("type").and_then(Value::as_str) {
        Some("new_contact") => {}
        Some("keyword") => {
            let ok = trigger
                .get("words")
                .and_then(Value::as_array)
                .is_some_and(|w| {
                    !w.is_empty()
                        && w.iter()
                            .all(|x| x.as_str().is_some_and(|s| !s.trim().is_empty()))
                });
            if !ok {
                return Err("Add at least one word to listen for.".into());
            }
        }
        _ => return Err("Choose what starts this automation.".into()),
    }
    let list = steps.as_array().ok_or("Add at least one step.")?;
    if list.is_empty() || list.len() > MAX_STEPS {
        return Err(format!("Use between 1 and {MAX_STEPS} steps."));
    }
    for s in list {
        match s.get("type").and_then(Value::as_str) {
            Some("send")
                if s.get("body")
                    .and_then(Value::as_str)
                    .is_some_and(|b| !b.trim().is_empty()) => {}
            Some("send") => return Err("A message step needs some text.".into()),
            Some("wait")
                if s.get("minutes")
                    .and_then(Value::as_i64)
                    .is_some_and(|m| (1..=60 * 24 * 30).contains(&m)) => {}
            Some("wait") => return Err("Wait time must be between 1 minute and 30 days.".into()),
            Some("tag")
                if s.get("tag")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.trim().is_empty()) => {}
            Some("tag") => return Err("A tag step needs a tag name.".into()),
            _ => return Err("Unknown step.".into()),
        }
    }
    Ok(())
}

fn keyword_matches(words: &[String], mode: Option<&str>, text: &str) -> bool {
    jinz_wa::keyword_hit(words, mode, text)
}

/// Start runs for every active automation whose trigger matches. Opted-out people start nothing.
pub async fn on_inbound(db: &Db, org: Uuid, ing: &Ingested, body: &str) -> DbResult<usize> {
    if ing.opted_out {
        return Ok(0);
    }
    let rows = sqlx::query(
        "select id, version, trigger from automations where org_id = $1 and status = 'on'",
    )
    .bind(org)
    .fetch_all(&db.pool)
    .await?;
    let mut started = 0;
    for r in rows {
        let trigger: Value = r.get("trigger");
        let hit = match trigger["type"].as_str() {
            Some("new_contact") => ing.new_contact,
            Some("keyword") => {
                let words: Vec<String> = trigger["words"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|w| w.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                keyword_matches(&words, trigger["match"].as_str(), body)
            }
            _ => false,
        };
        if !hit {
            continue;
        }
        let id: Uuid = r.get("id");
        let busy: Option<i32> = sqlx::query_scalar("select 1 from automation_runs where automation_id = $1 and contact_id = $2 and status = 'running'").bind(id).bind(ing.contact_id).fetch_optional(&db.pool).await?;
        if busy.is_some() {
            continue;
        }
        sqlx::query("insert into automation_runs (org_id, automation_id, automation_version, contact_id, next_run_at, context) values ($1,$2,$3,$4,now(),$5)")
            .bind(org).bind(id).bind(r.get::<i32, _>("version")).bind(ing.contact_id).bind(json!({ "conversation_id": ing.conversation_id })).execute(&db.pool).await?;
        started += 1;
    }
    Ok(started)
}

/// Advance every run that is due. Returns how many steps ran.
/// Message steps are queued; the WhatsApp service sends them from the right number.
pub async fn run_due(db: &Db, now: DateTime<Utc>) -> DbResult<usize> {
    let runs = sqlx::query("select r.id, r.org_id, r.contact_id, r.current_step, r.context, a.steps from automation_runs r join automations a on a.id = r.automation_id where r.status = 'running' and r.next_run_at <= $1 order by r.next_run_at limit 200")
        .bind(now).fetch_all(&db.pool).await?;
    let mut ran = 0;
    let mut rng = rand::rngs::StdRng::from_entropy();
    for run in runs {
        let (id, org, contact): (Uuid, Uuid, Uuid) =
            (run.get("id"), run.get("org_id"), run.get("contact_id"));
        let steps: Value = run.get("steps");
        let mut step = run.get::<i32, _>("current_step") as usize;
        let context: Value = run.get("context");
        let list = steps.as_array().cloned().unwrap_or_default();
        loop {
            let Some(s) = list.get(step) else {
                sqlx::query("update automation_runs set status = 'done', current_step = $2, next_run_at = null where id = $1").bind(id).bind(step as i32).execute(&db.pool).await?;
                break;
            };
            ran += 1;
            match s["type"].as_str() {
                Some("wait") => {
                    let at = now + Duration::minutes(s["minutes"].as_i64().unwrap_or(1));
                    sqlx::query("update automation_runs set current_step = $2, next_run_at = $3 where id = $1").bind(id).bind(step as i32 + 1).bind(at).execute(&db.pool).await?;
                    break;
                }
                Some("tag") => {
                    let tag = s["tag"].as_str().unwrap_or("");
                    sqlx::query("update contacts set tags = (select array_agg(distinct t) from unnest(tags || array[$2]) t) where id = $1").bind(contact).bind(tag).execute(&db.pool).await?;
                }
                Some("send") => {
                    let c = sqlx::query(
                        "select name, phone_e164, wa_consent, fields from contacts where id = $1",
                    )
                    .bind(contact)
                    .fetch_one(&db.pool)
                    .await?;
                    if c.get::<String, _>("wa_consent") == "opted_out" {
                        sqlx::query("update automation_runs set status = 'stopped', next_run_at = null where id = $1").bind(id).execute(&db.pool).await?;
                        break;
                    }
                    let mut vars: HashMap<String, String> = HashMap::new();
                    if let Some(n) = c.get::<Option<String>, _>("name") {
                        vars.insert("name".into(), n);
                    }
                    let text = render(s["body"].as_str().unwrap_or(""), &vars, &mut rng);
                    let conv: Option<Uuid> = context["conversation_id"]
                        .as_str()
                        .and_then(|x| x.parse().ok());
                    if let Some(conv) = conv {
                        sqlx::query("insert into messages (org_id, conversation_id, direction, kind, body, status, sent_by) values ($1,$2,'out','text',$3,'queued','automation')")
                            .bind(org).bind(conv).bind(&text).execute(&db.pool).await?;
                    }
                }
                _ => {}
            }
            step += 1;
        }
    }
    Ok(ran)
}

#[derive(Deserialize)]
pub struct Upsert {
    name: String,
    trigger: Value,
    steps: Value,
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<Upsert>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the automation a name.".into()));
    }
    validate(&b.trigger, &b.steps).map_err(ApiError::BadRequest)?;
    let id: Uuid = sqlx::query_scalar(
        "insert into automations (org_id, name, trigger, steps) values ($1,$2,$3,$4) returning id",
    )
    .bind(org)
    .bind(b.name.trim())
    .bind(&b.trigger)
    .bind(&b.steps)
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
    let rows = sqlx::query("select a.id, a.name, a.status, a.trigger, a.steps, (select count(*) from automation_runs r where r.automation_id = a.id) as runs from automations a where a.org_id = $1 order by a.created_at desc")
        .bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"), "trigger": r.get::<Value, _>("trigger"), "steps": r.get::<Value, _>("steps"), "runs": r.get::<i64, _>("runs") })).collect();
    Ok(Json(json!({ "automations": items })))
}

pub async fn get(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let r = sqlx::query("select a.id, a.name, a.status, a.trigger, a.steps, (select count(*) from automation_runs x where x.automation_id = a.id) as runs,
            (select count(*) from automation_runs x where x.automation_id = a.id and x.status = 'running') as active
         from automations a where a.id = $1 and a.org_id = $2")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(DbError::from)?.ok_or(ApiError::NotFound)?;
    Ok(Json(
        json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
        "trigger": r.get::<Value, _>("trigger"), "steps": r.get::<Value, _>("steps"), "runs": r.get::<i64, _>("runs"), "active": r.get::<i64, _>("active") }),
    ))
}

pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<Upsert>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the automation a name.".into()));
    }
    validate(&b.trigger, &b.steps).map_err(ApiError::BadRequest)?;
    let n = sqlx::query("update automations set name = $3, trigger = $4, steps = $5, version = version + 1 where id = $1 and org_id = $2")
        .bind(id).bind(org).bind(b.name.trim()).bind(&b.trigger).bind(&b.steps).execute(&s.db.pool).await.map_err(DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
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
    let n = sqlx::query("update automations set status = $3 where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .bind(&b.status)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "status": b.status })))
}

pub async fn delete(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    sqlx::query("delete from automations where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_triggers_and_steps() {
        let ok_steps = json!([{ "type": "send", "body": "Hi" }, { "type": "wait", "minutes": 5 }, { "type": "tag", "tag": "x" }]);
        assert!(validate(&json!({ "type": "new_contact" }), &ok_steps).is_ok());
        assert!(validate(&json!({ "type": "keyword", "words": ["price"] }), &ok_steps).is_ok());
        assert!(validate(&json!({ "type": "keyword", "words": [] }), &ok_steps).is_err());
        assert!(validate(&json!({ "type": "nope" }), &ok_steps).is_err());
        assert!(validate(&json!({ "type": "new_contact" }), &json!([])).is_err());
        assert!(validate(
            &json!({ "type": "new_contact" }),
            &json!([{ "type": "send", "body": " " }])
        )
        .is_err());
        assert!(validate(
            &json!({ "type": "new_contact" }),
            &json!([{ "type": "wait", "minutes": 0 }])
        )
        .is_err());
    }

    #[test]
    fn keywords_match_whole_words_ignoring_case() {
        let w = vec!["Price".to_string(), "rate".to_string()];
        assert!(keyword_matches(&w, None, "What is the PRICE?"));
        assert!(!keyword_matches(&w, None, "hello"));
        assert!(!keyword_matches(&w, None, "pricey"));
    }
}
