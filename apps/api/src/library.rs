//! WhatsApp numbers, message templates, quick replies.

use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use jinz_auth::Permission;
use jinz_db::DbError;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct NewAccount {
    display_name: String,
}

pub async fn create_account(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<NewAccount>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let name = b.display_name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(ApiError::BadRequest(
            "Give this number a short name, like \"Sales\".".into(),
        ));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into wa_accounts (org_id, display_name) values ($1,$2) returning id",
    )
    .bind(org)
    .bind(name)
    .fetch_one(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "status": "pending_qr" })),
    ))
}

pub async fn list_accounts(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select id, display_name, phone_e164, status, speed_preset, daily_cap, health_score, inbox_scope from wa_accounts where org_id = $1 order by created_at")
        .bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "display_name": r.get::<Option<String>, _>("display_name"), "phone_e164": r.get::<Option<String>, _>("phone_e164"),
        "status": r.get::<String, _>("status"), "speed_preset": r.get::<String, _>("speed_preset"),
        "inbox_scope": r.get::<String, _>("inbox_scope"), "daily_cap": r.get::<i32, _>("daily_cap"), "health_score": r.get::<i16, _>("health_score"),
    })).collect();
    Ok(Json(json!({ "accounts": items })))
}

#[derive(Deserialize)]
pub struct SetSpeed {
    speed_preset: Option<String>,
    inbox_scope: Option<String>,
}

pub async fn set_speed(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<SetSpeed>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    if b.speed_preset
        .as_deref()
        .is_some_and(|v| !["safe", "normal", "fast"].contains(&v))
    {
        return Err(ApiError::BadRequest("Choose safe, normal or fast.".into()));
    }
    if b.inbox_scope
        .as_deref()
        .is_some_and(|v| !["known", "all"].contains(&v))
    {
        return Err(ApiError::BadRequest(
            "Choose known contacts or everyone.".into(),
        ));
    }
    let n = sqlx::query("update wa_accounts set speed_preset = coalesce($3, speed_preset), inbox_scope = coalesce($4, inbox_scope) where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .bind(&b.speed_preset)
        .bind(&b.inbox_scope)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Ask the WhatsApp service to connect this number and return the current QR code (if any).
/// The page calls this every couple of seconds until the status turns to connected.
pub async fn qr(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let row = sqlx::query("select status, qr_code, qr_expires_at > now() as qr_fresh from wa_accounts where id = $1 and org_id = $2")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(DbError::from)?.ok_or(ApiError::NotFound)?;
    let status: String = row.get("status");
    if status != "connected" {
        sqlx::query("update wa_accounts set connect_requested_at = now(), logout_requested_at = null where id = $1").bind(id).execute(&s.db.pool).await.map_err(DbError::from)?;
    }
    let fresh = row.get::<Option<bool>, _>("qr_fresh").unwrap_or(false);
    let qr = if fresh {
        row.get::<Option<String>, _>("qr_code")
    } else {
        None
    };
    Ok(Json(json!({ "status": status, "qr": qr })))
}

/// Unlink this number from WhatsApp. The WhatsApp service does the actual logout.
pub async fn logout(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let n = sqlx::query("update wa_accounts set logout_requested_at = now(), connect_requested_at = null where id = $1 and org_id = $2")
        .bind(id).bind(org).execute(&s.db.pool).await.map_err(DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct NewText {
    name: String,
    body: String,
}

macro_rules! text_crud {
    ($list:ident, $create:ident, $delete:ident, $table:literal, $name_col:literal) => {
        pub async fn $list(State(s): State<AppState>, AuthUser(c): AuthUser, Path(org): Path<Uuid>) -> Result<Json<Value>, ApiError> {
            s.authorize(org, c.sub, Permission::View).await?;
            let rows = sqlx::query(concat!("select id, ", $name_col, " as name, body from ", $table, " where org_id = $1 order by ", $name_col))
                .bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
            let items: Vec<Value> = rows.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "body": r.get::<String, _>("body") })).collect();
            Ok(Json(json!({ "items": items })))
        }
        pub async fn $create(State(s): State<AppState>, AuthUser(c): AuthUser, Path(org): Path<Uuid>, Json(b): Json<NewText>) -> Result<(StatusCode, Json<Value>), ApiError> {
            s.authorize(org, c.sub, Permission::ManageMarketing).await?;
            if b.name.trim().is_empty() || b.body.trim().is_empty() {
                return Err(ApiError::BadRequest("Fill in both the name and the message.".into()));
            }
            let id: Uuid = sqlx::query_scalar(concat!("insert into ", $table, " (org_id, ", $name_col, ", body) values ($1,$2,$3) returning id"))
                .bind(org).bind(b.name.trim()).bind(b.body.trim()).fetch_one(&s.db.pool).await.map_err(|e| match DbError::from(e) {
                    DbError::Conflict => ApiError::BadRequest("You already have one with that name.".into()),
                    other => other.into(),
                })?;
            Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
        }
        pub async fn $delete(State(s): State<AppState>, AuthUser(c): AuthUser, Path((org, id)): Path<(Uuid, Uuid)>) -> Result<Json<Value>, ApiError> {
            s.authorize(org, c.sub, Permission::ManageMarketing).await?;
            sqlx::query(concat!("delete from ", $table, " where id = $1 and org_id = $2")).bind(id).bind(org).execute(&s.db.pool).await.map_err(DbError::from)?;
            Ok(Json(json!({ "ok": true })))
        }
    };
}

text_crud!(
    list_templates,
    create_template,
    delete_template,
    "message_templates",
    "name"
);
text_crud!(
    list_quick,
    create_quick,
    delete_quick,
    "quick_replies",
    "shortcut"
);
