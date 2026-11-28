use crate::engine::{self, Launch};
use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use jinz_auth::Permission;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Variant {
    key: String,
    body: String,
}

/// Everything a marketer sets for a campaign. Used to create and to edit a draft.
#[derive(Deserialize)]
pub struct CampaignInput {
    name: String,
    body: String,
    tag: Option<String>,
    /// One or more WhatsApp numbers.
    wa_account_ids: Vec<Uuid>,
    /// even | fill | sticky
    distribution: Option<String>,
    pacing: Option<Value>,
    retry: Option<Value>,
    /// {start_at, window:{days,from,to}}
    schedule: Option<Value>,
    /// Said when {name} is used and the person has no name.
    name_fallback: Option<String>,
    variants: Option<Vec<Variant>>,
    /// {mode:"split"|"test", test_percent}
    ab: Option<Value>,
}

type Parsed = (Vec<Uuid>, Value, Value, Value, Value);

/// Check the input and build the stored pieces: (numbers, content, pacing, retry, schedule).
async fn parse(s: &AppState, org: Uuid, b: &CampaignInput) -> Result<Parsed, ApiError> {
    if b.name.trim().is_empty() || b.body.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "Give the campaign a name and a message.".into(),
        ));
    }
    if b.wa_account_ids.is_empty() || b.wa_account_ids.len() > 10 {
        return Err(ApiError::BadRequest(
            "Pick at least one of your WhatsApp numbers.".into(),
        ));
    }
    let owned: i64 =
        sqlx::query_scalar("select count(*) from wa_accounts where org_id = $1 and id = any($2)")
            .bind(org)
            .bind(&b.wa_account_ids)
            .fetch_one(&s.db.pool)
            .await
            .map_err(jinz_db::DbError::from)?;
    if owned != b.wa_account_ids.len() as i64 {
        return Err(ApiError::BadRequest(
            "Pick your own WhatsApp numbers.".into(),
        ));
    }
    let variants: Vec<Value> = b
        .variants
        .iter()
        .flatten()
        .filter(|v| !v.body.trim().is_empty())
        .map(|v| json!({ "key": v.key.trim(), "body": v.body }))
        .collect();
    if variants.len() == 1 || variants.len() > 3 {
        return Err(ApiError::BadRequest(
            "A/B testing needs 2 or 3 messages.".into(),
        ));
    }
    let keys: std::collections::HashSet<&str> =
        variants.iter().filter_map(|v| v["key"].as_str()).collect();
    if !variants.is_empty() && keys.len() != variants.len() {
        return Err(ApiError::BadRequest(
            "Each message version needs its own letter.".into(),
        ));
    }
    let dist = b.distribution.as_deref().unwrap_or("even");
    if !["even", "fill", "sticky"].contains(&dist) {
        return Err(ApiError::BadRequest(
            "Choose how to spread messages across numbers.".into(),
        ));
    }
    let pacing = engine::pacing_of(&b.pacing.clone().unwrap_or(Value::Null));
    let retry = engine::retry_of(&b.retry.clone().unwrap_or(Value::Null));
    let mut schedule = b.schedule.clone().unwrap_or_else(|| json!({}));
    let window = jinz_wa::plan::Window::parse(&schedule["window"]);
    if !window.valid() {
        return Err(ApiError::BadRequest("The sending window needs an opening time earlier than its closing time, on at least one day.".into()));
    }
    schedule["window"] = serde_json::to_value(&window).unwrap_or(Value::Null);
    if let Some(t) = schedule["start_at"].as_str() {
        if chrono::DateTime::parse_from_rfc3339(t).is_err() {
            return Err(ApiError::BadRequest(
                "That start time does not look right.".into(),
            ));
        }
    }
    let ab = b.ab.clone().unwrap_or_else(|| json!({ "mode": "split" }));
    let content = json!({
        "body": b.body, "tag": b.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()),
        "distribution": dist, "name_fallback": b.name_fallback.as_deref().map(str::trim).filter(|t| !t.is_empty()),
        "variants": variants, "ab": ab,
    });
    Ok((
        b.wa_account_ids.clone(),
        content,
        serde_json::to_value(pacing).unwrap_or(Value::Null),
        serde_json::to_value(retry).unwrap_or(Value::Null),
        schedule,
    ))
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<CampaignInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let (accounts, content, pacing, retry, schedule) = parse(&s, org, &b).await?;
    let id = jinz_core::new_id();
    sqlx::query("insert into campaigns (id, org_id, name, goal, wa_account_ids, content, pacing, retry, schedule, created_by) values ($1,$2,$3,'wa_broadcast',$4,$5,$6,$7,$8,$9)")
        .bind(id).bind(org).bind(b.name.trim()).bind(accounts).bind(content).bind(pacing).bind(retry).bind(schedule).bind(c.sub)
        .execute(&s.db.pool).await.map_err(jinz_db::DbError::from)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

/// Cost and size before launching, so the marketer sees the price first.
pub async fn estimate(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let row = sqlx::query("select content from campaigns where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .fetch_optional(&s.db.pool)
        .await
        .map_err(jinz_db::DbError::from)?
        .ok_or(ApiError::NotFound)?;
    let content: Value = row.get("content");
    let tag = content.get("tag").and_then(Value::as_str);
    let ids: Option<Vec<Uuid>> = content["contact_ids"].as_array().map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()))
            .collect()
    });
    let n: i64 = sqlx::query_scalar("select count(*) from contacts where org_id = $1 and wa_consent <> 'opted_out' and ($2::text is null or $2 = any(tags)) and ($3::uuid[] is null or id = any($3))")
        .bind(org).bind(tag).bind(ids).fetch_one(&s.db.pool).await.map_err(jinz_db::DbError::from)?;
    let per = engine::per_message_paise(&s.db).await?;
    Ok(Json(
        json!({ "recipients": n, "cost_paise": n * per, "per_message_paise": per }),
    ))
}

pub async fn launch(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    match engine::launch(&s.db, org, id).await? {
        Launch::Started {
            recipients,
            skipped,
            held_paise,
            scheduled,
        } => Ok(Json(
            json!({ "status": if scheduled { "scheduled" } else { "running" }, "recipients": recipients, "skipped": skipped, "held_paise": held_paise }),
        )),
        Launch::NotEnoughCredits {
            needed_paise,
            available_paise,
        } => Err(ApiError::BadRequest(format!(
            "Not enough credits. This campaign needs {} paise and you have {} available.",
            needed_paise, available_paise
        ))),
        Launch::NothingToSend => Err(ApiError::BadRequest(
            "Nobody in this audience can be messaged.".into(),
        )),
        Launch::NotDraft => Err(ApiError::BadRequest(
            "This campaign was already launched.".into(),
        )),
    }
}

pub async fn stop(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if engine::stop(&s.db, org, id).await? {
        Ok(Json(json!({ "status": "stopped" })))
    } else {
        Err(ApiError::BadRequest(
            "Only a running campaign can be stopped.".into(),
        ))
    }
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query(
        "select c.id, c.name, c.status, c.estimate_paise, c.spent_paise, c.created_at,
           a.display_name as account_name, a.status as account_status,
           count(r.*) filter (where r.status = 'sent') as sent,
           count(r.*) filter (where r.status = 'failed') as failed,
           count(r.*) filter (where r.status = 'pending') as pending,
           count(r.*) filter (where r.status = 'skipped') as skipped
         from campaigns c left join campaign_recipients r on r.campaign_id = c.id
         left join wa_accounts a on a.id = c.wa_account_ids[1]
         where c.org_id = $1 and c.goal <> 'voice_broadcast' group by c.id, a.id order by c.id desc limit 100",
    )
    .bind(org)
    .fetch_all(&s.db.pool)
    .await
    .map_err(jinz_db::DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
        "estimate_paise": r.get::<i64, _>("estimate_paise"), "spent_paise": r.get::<i64, _>("spent_paise"),
        "sent": r.get::<i64, _>("sent"), "failed": r.get::<i64, _>("failed"),
        "pending": r.get::<i64, _>("pending"), "skipped": r.get::<i64, _>("skipped"),
        "account_name": r.get::<Option<String>, _>("account_name"), "account_status": r.get::<Option<String>, _>("account_status"),
    })).collect();
    Ok(Json(json!({ "campaigns": items })))
}

/// Account-wide numbers for the Reports page.
pub async fn report(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let r = sqlx::query(
        "select
           (select count(*) from contacts where org_id = $1) as contacts,
           (select count(*) from messages where org_id = $1 and direction = 'out' and status <> 'failed') as sent,
           (select count(*) from messages where org_id = $1 and direction = 'out' and status = 'failed') as failed,
           (select coalesce(sum(spent_paise), 0)::bigint from campaigns where org_id = $1) as spent",
    )
    .bind(org).fetch_one(&s.db.pool).await.map_err(jinz_db::DbError::from)?;
    Ok(Json(json!({
        "contacts": r.get::<i64, _>("contacts"), "messages_sent": r.get::<i64, _>("sent"),
        "messages_failed": r.get::<i64, _>("failed"), "spent_paise": r.get::<i64, _>("spent"),
    })))
}

async fn set_running(
    s: &AppState,
    org: Uuid,
    id: Uuid,
    from: &str,
    to: &str,
) -> Result<bool, ApiError> {
    let n = sqlx::query(
        "update campaigns set status = $4 where id = $1 and org_id = $2 and status = $3",
    )
    .bind(id)
    .bind(org)
    .bind(from)
    .bind(to)
    .execute(&s.db.pool)
    .await
    .map_err(jinz_db::DbError::from)?
    .rows_affected();
    Ok(n > 0)
}

pub async fn pause(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if set_running(&s, org, id, "running", "paused").await? {
        Ok(Json(json!({ "status": "paused" })))
    } else {
        Err(ApiError::BadRequest(
            "Only a running campaign can be paused.".into(),
        ))
    }
}

pub async fn resume(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if set_running(&s, org, id, "paused", "running").await? {
        Ok(Json(json!({ "status": "running" })))
    } else {
        Err(ApiError::BadRequest(
            "Only a paused campaign can be resumed.".into(),
        ))
    }
}

/// One campaign with its message and who it went to.
pub async fn detail(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let db = |e: sqlx::Error| ApiError::from(jinz_db::DbError::from(e));
    let r = sqlx::query("select c.id, c.name, c.status, c.content, c.pacing, c.retry, c.schedule, c.stats, c.parent_campaign_id, c.estimate_paise, c.spent_paise, c.created_at, c.wa_account_ids
                         from campaigns c where c.id = $1 and c.org_id = $2")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(db)?.ok_or(ApiError::NotFound)?;
    let content: Value = r.get("content");
    let account_ids: Vec<Uuid> = r.get("wa_account_ids");
    let accts = sqlx::query("select id, display_name, status, phone_e164, health_score from wa_accounts where id = any($1)").bind(&account_ids).fetch_all(&s.db.pool).await.map_err(db)?;
    let numbers: Vec<Value> = accts.iter().map(|a| json!({ "id": a.get::<Uuid, _>("id"), "name": a.get::<Option<String>, _>("display_name"), "status": a.get::<String, _>("status"), "phone": a.get::<Option<String>, _>("phone_e164"), "health": a.get::<i16, _>("health_score") })).collect();
    let all_connected = !numbers.is_empty() && numbers.iter().all(|n| n["status"] == "connected");
    let any_connected = numbers.iter().any(|n| n["status"] == "connected");
    let rows = sqlx::query("select ct.id, ct.name, ct.phone_e164, r.status, r.last_error, r.error_kind, r.variant, r.attempt as attempts, r.next_attempt_at, r.updated_at, a.display_name as via, m.body as sent_text
                            from campaign_recipients r join contacts ct on ct.id = r.contact_id left join wa_accounts a on a.id = r.account_id left join messages m on m.id = r.message_id
                            where r.campaign_id = $1 order by case r.status when 'failed' then 0 when 'uncertain' then 1 when 'pending' then 2 else 3 end, r.updated_at desc limit 300")
        .bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    let recipients: Vec<Value> = rows.iter().map(|x| json!({
        "contact_id": x.get::<Uuid, _>("id"), "name": x.get::<Option<String>, _>("name"), "phone": x.get::<String, _>("phone_e164"),
        "status": x.get::<String, _>("status"), "error": x.get::<Option<String>, _>("last_error"), "error_kind": x.get::<Option<String>, _>("error_kind"),
        "variant": x.get::<Option<String>, _>("variant"), "attempts": x.get::<i32, _>("attempts"), "next_attempt_at": x.get::<Option<chrono::DateTime<chrono::Utc>>, _>("next_attempt_at"),
        "via": x.get::<Option<String>, _>("via"), "sent_text": x.get::<Option<String>, _>("sent_text"), "at": x.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })).collect();
    let totals = sqlx::query("select status, count(*) as n from campaign_recipients where campaign_id = $1 group by status").bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    let counts: serde_json::Map<String, Value> = totals
        .iter()
        .map(|t| (t.get::<String, _>("status"), json!(t.get::<i64, _>("n"))))
        .collect();
    let vstats = sqlx::query("select r.variant, count(*) filter (where r.status = 'sent') as sent,
              count(*) filter (where r.status = 'sent' and exists (select 1 from messages m join conversations cv on cv.id = m.conversation_id
                  where cv.contact_id = r.contact_id and m.direction = 'in' and m.created_at > r.updated_at)) as replied
            from campaign_recipients r where r.campaign_id = $1 and r.variant is not null group by r.variant order by r.variant").bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    let variant_stats: Vec<Value> = vstats.iter().map(|v| json!({ "key": v.get::<String, _>("variant"), "sent": v.get::<i64, _>("sent"), "replied": v.get::<i64, _>("replied") })).collect();
    let stats: Value = r.get("stats");
    let pacing = engine::pacing_of(&r.get::<Value, _>("pacing"));
    Ok(Json(json!({
        "campaign": {
            "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
            "body": content["body"], "tag": content["tag"], "variants": content["variants"], "ab": content["ab"], "distribution": content["distribution"], "name_fallback": content["name_fallback"],
            "estimate_paise": r.get::<i64, _>("estimate_paise"), "spent_paise": r.get::<i64, _>("spent_paise"),
            "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            "pacing": pacing, "risk": pacing.risk(), "retry": engine::retry_of(&r.get::<Value, _>("retry")), "schedule": r.get::<Value, _>("schedule"),
            "next_send_at": stats["next_send_at"], "awaiting_winner": stats["awaiting_winner"],
            "parent_id": r.get::<Option<Uuid>, _>("parent_campaign_id"), "specific_audience": content["contact_ids"].as_array().map(|a| a.len()),
            "numbers": numbers, "account_status": if all_connected { "connected" } else if any_connected { "partial" } else { "disconnected" },
            "account_name": numbers.first().and_then(|n| n["name"].as_str()),
        },
        "counts": counts, "variant_stats": variant_stats,
        "recipients": recipients,
    })))
}

/// Only drafts can be edited. A campaign that has started keeps the settings it was started with.
pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<CampaignInput>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let (accounts, content, pacing, retry, schedule) = parse(&s, org, &b).await?;
    let n = sqlx::query("update campaigns set name = $3, wa_account_ids = $4, pacing = $6, retry = $7, schedule = $8,
            content = case when content ? 'contact_ids' then $5::jsonb || jsonb_build_object('contact_ids', content->'contact_ids') else $5::jsonb end
          where id = $1 and org_id = $2 and status = 'draft'")
        .bind(id).bind(org).bind(b.name.trim()).bind(accounts).bind(content).bind(pacing).bind(retry).bind(schedule)
        .execute(&s.db.pool).await.map_err(jinz_db::DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::BadRequest(
            "Only a draft can be edited. This campaign has already started.".into(),
        ));
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct RetryBody {
    /// transient | unknown | uncertain
    kinds: Vec<String>,
}

pub async fn retry(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<RetryBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    match engine::retry_failed(&s.db, org, id, &b.kinds).await? {
        engine::RetryOutcome::Queued(n) => Ok(Json(json!({ "queued": n }))),
        engine::RetryOutcome::Nothing => Err(ApiError::BadRequest("There is nothing to retry for that choice.".into())),
        engine::RetryOutcome::NotEnoughCredits { needed_paise, available_paise } => Err(ApiError::BadRequest(format!(
            "Not enough credits to retry. It needs {needed_paise} paise and you have {available_paise} available."
        ))),
    }
}

#[derive(Deserialize)]
pub struct WinnerBody {
    variant: String,
}

pub async fn winner(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<WinnerBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    match engine::send_winner(&s.db, org, id, &b.variant).await? {
        Some(n) => Ok(Json(json!({ "queued": n }))),
        None => Err(ApiError::BadRequest(
            "This campaign is not waiting for a winner.".into(),
        )),
    }
}

#[derive(Deserialize)]
pub struct CloneBody {
    /// same | failed | not_sent | no_reply
    mode: Option<String>,
}

pub async fn clone(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<CloneBody>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let mode = b.mode.as_deref().unwrap_or("same");
    if !["same", "failed", "not_sent", "no_reply"].contains(&mode) {
        return Err(ApiError::BadRequest("Choose who the copy goes to.".into()));
    }
    let new = engine::clone_campaign(&s.db, org, id, c.sub, mode).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": new }))))
}

/// Before starting: how many people lack each variable the message uses.
pub async fn check(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let db = |e: sqlx::Error| ApiError::from(jinz_db::DbError::from(e));
    let row = sqlx::query("select content from campaigns where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .fetch_optional(&s.db.pool)
        .await
        .map_err(db)?
        .ok_or(ApiError::NotFound)?;
    let content: Value = row.get("content");
    let tag = content["tag"].as_str();
    let mut bodies: Vec<String> = content["body"]
        .as_str()
        .map(String::from)
        .into_iter()
        .collect();
    bodies.extend(
        content["variants"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["body"].as_str().map(String::from)),
    );
    // Variables are written {name} or {name:fallback}. Wording choices contain a "|" and are not variables.
    let mut vars: Vec<(String, bool)> = Vec::new();
    for b in &bodies {
        for cap in b.split('{').skip(1) {
            let Some(inner) = cap.split('}').next() else {
                continue;
            };
            if inner.contains('|') || inner.is_empty() {
                continue;
            }
            let (k, fb) = inner
                .split_once(':')
                .map_or((inner, false), |(k, _)| (k, true));
            let k = k.trim().to_string();
            if !vars.iter().any(|(v, _)| *v == k) {
                vars.push((k, fb));
            } else if fb {
                if let Some(e) = vars.iter_mut().find(|(v, _)| *v == k) {
                    e.1 = true;
                }
            }
        }
    }
    let total: i64 = sqlx::query_scalar("select count(*) from contacts where org_id = $1 and wa_consent <> 'opted_out' and ($2::text is null or $2 = any(tags))").bind(org).bind(tag).fetch_one(&s.db.pool).await.map_err(db)?;
    let mut out = Vec::new();
    for (k, has_fallback) in vars {
        let missing: i64 = if k == "name" {
            sqlx::query_scalar("select count(*) from contacts where org_id = $1 and wa_consent <> 'opted_out' and ($2::text is null or $2 = any(tags)) and coalesce(trim(name), '') = ''").bind(org).bind(tag).fetch_one(&s.db.pool).await.map_err(db)?
        } else {
            sqlx::query_scalar("select count(*) from contacts where org_id = $1 and wa_consent <> 'opted_out' and ($2::text is null or $2 = any(tags)) and coalesce(trim(fields->>$3), '') = ''").bind(org).bind(tag).bind(&k).fetch_one(&s.db.pool).await.map_err(db)?
        };
        let covered = has_fallback
            || (k == "name"
                && content["name_fallback"]
                    .as_str()
                    .is_some_and(|f| !f.trim().is_empty()));
        out.push(json!({ "variable": k, "missing": missing, "covered": covered }));
    }
    Ok(Json(json!({ "total": total, "variables": out })))
}
