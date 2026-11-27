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
pub struct NewCampaign {
    name: String,
    body: String,
    tag: Option<String>,
    wa_account_id: Uuid,
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<NewCampaign>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() || b.body.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "Give the campaign a name and a message.".into(),
        ));
    }
    let own: Option<i32> =
        sqlx::query_scalar("select 1 from wa_accounts where id = $1 and org_id = $2")
            .bind(b.wa_account_id)
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(jinz_db::DbError::from)?;
    if own.is_none() {
        return Err(ApiError::BadRequest(
            "Pick one of your connected WhatsApp numbers.".into(),
        ));
    }
    let id = jinz_core::new_id();
    sqlx::query("insert into campaigns (id, org_id, name, goal, wa_account_ids, content, created_by) values ($1,$2,$3,'wa_broadcast',$4,$5,$6)")
        .bind(id).bind(org).bind(b.name.trim()).bind(vec![b.wa_account_id])
        .bind(json!({ "body": b.body, "tag": b.tag }))
        .bind(c.sub)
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
    let n: i64 = sqlx::query_scalar("select count(*) from contacts where org_id = $1 and wa_consent <> 'opted_out' and ($2::text is null or $2 = any(tags))")
        .bind(org).bind(tag).fetch_one(&s.db.pool).await.map_err(jinz_db::DbError::from)?;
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
        } => Ok(Json(
            json!({ "status": "running", "recipients": recipients, "skipped": skipped, "held_paise": held_paise }),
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
         where c.org_id = $1 group by c.id, a.id order by c.id desc limit 100",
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
    let r = sqlx::query("select c.id, c.name, c.status, c.content, c.estimate_paise, c.spent_paise, c.created_at, c.wa_account_ids[1] as account_id, a.display_name as account_name, a.status as account_status
                         from campaigns c left join wa_accounts a on a.id = c.wa_account_ids[1] where c.id = $1 and c.org_id = $2")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(db)?.ok_or(ApiError::NotFound)?;
    let content: Value = r.get("content");
    let rows = sqlx::query("select ct.id, ct.name, ct.phone_e164, r.status, r.last_error, r.updated_at from campaign_recipients r join contacts ct on ct.id = r.contact_id
                            where r.campaign_id = $1 order by case r.status when 'failed' then 0 when 'pending' then 1 else 2 end, r.updated_at desc limit 300")
        .bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    let recipients: Vec<Value> = rows.iter().map(|x| json!({
        "contact_id": x.get::<Uuid, _>("id"), "name": x.get::<Option<String>, _>("name"), "phone": x.get::<String, _>("phone_e164"),
        "status": x.get::<String, _>("status"), "error": x.get::<Option<String>, _>("last_error"), "at": x.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })).collect();
    Ok(Json(json!({
        "campaign": {
            "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
            "body": content["body"], "tag": content["tag"], "estimate_paise": r.get::<i64, _>("estimate_paise"), "spent_paise": r.get::<i64, _>("spent_paise"),
            "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"), "account_id": r.get::<Option<Uuid>, _>("account_id"),
            "account_name": r.get::<Option<String>, _>("account_name"), "account_status": r.get::<Option<String>, _>("account_status"),
        },
        "recipients": recipients,
    })))
}

#[derive(Deserialize)]
pub struct EditCampaign {
    name: String,
    body: String,
    tag: Option<String>,
}

/// Only drafts can be edited. A campaign that has started keeps the message it was started with.
pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<EditCampaign>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() || b.body.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "Give the campaign a name and a message.".into(),
        ));
    }
    let tag = b.tag.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let n = sqlx::query("update campaigns set name = $3, content = $4 where id = $1 and org_id = $2 and status = 'draft'")
        .bind(id).bind(org).bind(b.name.trim()).bind(json!({ "body": b.body, "tag": tag }))
        .execute(&s.db.pool).await.map_err(jinz_db::DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::BadRequest(
            "Only a draft can be edited. This campaign has already started.".into(),
        ));
    }
    Ok(Json(json!({ "ok": true })))
}
