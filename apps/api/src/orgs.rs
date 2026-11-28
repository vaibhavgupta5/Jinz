use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, Utc};
use jinz_auth::{Permission, Role};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub async fn me(State(s): State<AppState>, AuthUser(c): AuthUser) -> Result<Json<Value>, ApiError> {
    let orgs = s.db.memberships(c.sub).await?;
    Ok(Json(
        json!({ "user": { "id": c.sub, "email": c.email }, "orgs": orgs }),
    ))
}

#[derive(Deserialize)]
pub struct NewOrg {
    name: String,
    industry: Option<String>,
}

pub async fn create_org(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Json(body): Json<NewOrg>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(ApiError::BadRequest(
            "Give your workspace a name (up to 80 characters).".into(),
        ));
    }
    // Free credits to try things, once per person: only their first workspace gets them.
    let owned: i64 = sqlx::query_scalar(
        "select count(*) from org_members where user_id = $1 and role = 'owner'",
    )
    .bind(c.sub)
    .fetch_one(&s.db.pool)
    .await
    .map_err(jinz_db::DbError::from)?;
    let id =
        s.db.create_org(c.sub, name, body.industry.as_deref())
            .await?;
    let mut welcome = 0;
    if owned == 0 && s.welcome_paise > 0 {
        match s
            .db
            .topup(id, s.welcome_paise, &format!("welcome:{id}"))
            .await
        {
            Ok(true) => welcome = s.welcome_paise,
            Ok(false) => {}
            Err(e) => tracing::warn!(error = ?e, "welcome credits"),
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "name": name, "welcome_paise": welcome })),
    ))
}

pub async fn list_members(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    Ok(Json(json!({ "members": s.db.list_members(org).await? })))
}

#[derive(Deserialize)]
pub struct NewInvite {
    email: String,
    role: String,
}

fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub async fn create_invite(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(body): Json<NewInvite>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let actor = s.authorize(org, c.sub, Permission::ManageTeam).await?;
    let role =
        Role::parse(&body.role).ok_or_else(|| ApiError::BadRequest("Unknown role.".into()))?;
    if !actor.can_grant(role) {
        return Err(ApiError::Forbidden);
    }
    let email = body.email.trim().to_lowercase();
    if !email.contains('@') || email.len() > 200 {
        return Err(ApiError::BadRequest("Enter a valid email address.".into()));
    }
    let mut raw = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let token = URL_SAFE_NO_PAD.encode(raw);
    let expires = Utc::now() + Duration::days(7);
    let id =
        s.db.create_invite(org, &email, &body.role, &hash_token(&token), expires, c.sub)
            .await?;
    // The token is shown once. Emailing it comes in a later phase.
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "token": token, "expires_at": expires })),
    ))
}

#[derive(Deserialize)]
pub struct AcceptInvite {
    token: String,
}

pub async fn accept_invite(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Json(body): Json<AcceptInvite>,
) -> Result<Json<Value>, ApiError> {
    let email = c.email.clone().ok_or(ApiError::Forbidden)?;
    let accepted =
        s.db.accept_invite(&hash_token(&body.token), c.sub, &email)
            .await?;
    Ok(Json(
        json!({ "org_id": accepted.org_id, "role": accepted.role }),
    ))
}

#[derive(Deserialize)]
pub struct RoleChange {
    role: String,
}

pub async fn change_role(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, target)): Path<(Uuid, Uuid)>,
    Json(body): Json<RoleChange>,
) -> Result<Json<Value>, ApiError> {
    let actor = s.authorize(org, c.sub, Permission::ManageTeam).await?;
    let new_role =
        Role::parse(&body.role).ok_or_else(|| ApiError::BadRequest("Unknown role.".into()))?;
    let current =
        s.db.role_of(org, target)
            .await?
            .and_then(|r| Role::parse(&r))
            .ok_or(ApiError::NotFound)?;
    // You can only change roles you could also grant, in both directions.
    if !actor.can_grant(new_role) || !actor.can_grant(current) {
        return Err(ApiError::Forbidden);
    }
    if current == Role::Owner && new_role != Role::Owner && s.db.owner_count(org).await? <= 1 {
        return Err(ApiError::Conflict("A workspace needs at least one owner."));
    }
    s.db.change_role(org, target, &body.role, c.sub).await?;
    Ok(Json(json!({ "ok": true })))
}
