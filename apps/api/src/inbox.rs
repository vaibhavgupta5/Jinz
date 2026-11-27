use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, Query, State},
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
pub struct ListQ {
    status: Option<String>,
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Query(q): Query<ListQ>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let status = if q.status.as_deref() == Some("closed") {
        "closed"
    } else {
        "open"
    };
    Ok(Json(
        json!({ "conversations": s.db.list_conversations(org, status, 100).await? }),
    ))
}

pub async fn messages(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, conv)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let m = s.db.conversation_messages(org, conv).await?;
    s.db.mark_read(org, conv).await?;
    Ok(Json(json!({ "messages": m })))
}

#[derive(Deserialize)]
pub struct Reply {
    body: String,
}

pub async fn reply(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, conv)): Path<(Uuid, Uuid)>,
    Json(b): Json<Reply>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let body = b.body.trim();
    if body.is_empty() || body.chars().count() > 4000 {
        return Err(ApiError::BadRequest(
            "Write a message (up to 4000 characters).".into(),
        ));
    }
    match s.db.queue_reply(org, conv, body).await {
        Ok(id) => Ok((
            StatusCode::CREATED,
            Json(json!({ "id": id, "status": "queued" })),
        )),
        Err(DbError::Conflict) => Err(ApiError::BadRequest(
            "This person asked not to be messaged.".into(),
        )),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
pub struct Patch {
    status: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    assignee_id: Option<Option<Uuid>>,
}

fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Ok(Some(Option::<Uuid>::deserialize(d)?))
}

pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, conv)): Path<(Uuid, Uuid)>,
    Json(p): Json<Patch>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    if let Some(st) = &p.status {
        if !["open", "closed"].contains(&st.as_str()) {
            return Err(ApiError::BadRequest("Unknown status.".into()));
        }
    }
    s.db.update_conversation(org, conv, p.status.as_deref(), p.assignee_id)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct NoteBody {
    body: String,
}

pub async fn add_note(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, contact)): Path<(Uuid, Uuid)>,
    Json(b): Json<NoteBody>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    if b.body.trim().is_empty() {
        return Err(ApiError::BadRequest("Write a note first.".into()));
    }
    let own: Option<i32> =
        sqlx::query_scalar("select 1 from contacts where id = $1 and org_id = $2")
            .bind(contact)
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(DbError::from)?;
    own.ok_or(ApiError::NotFound)?;
    let id: Uuid = sqlx::query_scalar(
        "insert into notes (org_id, contact_id, author_id, body) values ($1,$2,$3,$4) returning id",
    )
    .bind(org)
    .bind(contact)
    .bind(c.sub)
    .bind(b.body.trim())
    .fetch_one(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn list_notes(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, contact)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let rows = sqlx::query("select id, body, created_at from notes where org_id = $1 and contact_id = $2 order by created_at desc limit 100")
        .bind(org).bind(contact).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let notes: Vec<Value> = rows.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "body": r.get::<String, _>("body"), "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at") })).collect();
    Ok(Json(json!({ "notes": notes })))
}
