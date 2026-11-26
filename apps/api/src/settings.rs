//! Provider (BYOK) keys and payment webhooks.

use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use jinz_auth::Permission;
use jinz_crypto::{decrypt, encrypt, unwrap_dek, wrap_dek, Key};
use jinz_db::DbError;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

const PROVIDERS: [&str; 4] = ["gemini", "openai", "anthropic", "sarvam"];

async fn org_dek(s: &AppState, org: Uuid) -> Result<Key, ApiError> {
    let existing: Option<Vec<u8>> =
        sqlx::query_scalar("select wrapped_dek from org_keys where org_id = $1")
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(DbError::from)?;
    if let Some(w) = existing {
        return unwrap_dek(&s.master, &w).map_err(|_| ApiError::Internal);
    }
    let dek = Key::generate();
    sqlx::query("insert into org_keys (org_id, wrapped_dek) values ($1,$2) on conflict do nothing")
        .bind(org)
        .bind(wrap_dek(&s.master, &dek))
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    // Re-read in case a parallel request won the insert.
    let w: Vec<u8> = sqlx::query_scalar("select wrapped_dek from org_keys where org_id = $1")
        .bind(org)
        .fetch_one(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    unwrap_dek(&s.master, &w).map_err(|_| ApiError::Internal)
}

fn aad(org: Uuid, provider: &str) -> Vec<u8> {
    format!("provider_key:{org}:{provider}").into_bytes()
}

#[derive(Deserialize)]
pub struct PutKey {
    key: String,
}

/// Save or replace a key. The key is encrypted; only the last 4 characters are ever shown again.
pub async fn put_key(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, provider)): Path<(Uuid, String)>,
    Json(b): Json<PutKey>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err(ApiError::BadRequest("Unknown provider.".into()));
    }
    let key = b.key.trim();
    if key.len() < 8 {
        return Err(ApiError::BadRequest("That key looks too short.".into()));
    }
    let dek = org_dek(&s, org).await?;
    let sealed = encrypt(&dek, key.as_bytes(), &aad(org, &provider));
    let last4: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    sqlx::query("insert into provider_keys (org_id, provider, ciphertext, nonce, last4) values ($1,$2,$3,$4,$5)
                 on conflict (org_id, provider) do update set ciphertext = $3, nonce = $4, last4 = $5, status = 'unknown'")
        .bind(org).bind(&provider).bind(&sealed.ciphertext).bind(sealed.nonce.to_vec()).bind(&last4)
        .execute(&s.db.pool).await.map_err(DbError::from)?;
    sqlx::query("insert into audit_log (org_id, actor_id, action, target_type, target_id) values ($1,$2,'provider_key.saved','provider',$3)")
        .bind(org).bind(c.sub).bind(&provider).execute(&s.db.pool).await.map_err(DbError::from)?;
    Ok(Json(json!({ "provider": provider, "last4": last4 })))
}

pub async fn list_keys(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let rows = sqlx::query(
        "select provider, last4, status from provider_keys where org_id = $1 order by provider",
    )
    .bind(org)
    .fetch_all(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    let keys: Vec<Value> = rows.iter().map(|r| json!({
        "provider": r.get::<String, _>("provider"), "last4": r.get::<String, _>("last4"), "status": r.get::<String, _>("status"),
    })).collect();
    Ok(Json(json!({ "keys": keys })))
}

/// For server-side use only (workers calling the AI provider). Never exposed over HTTP.
pub async fn read_key(s: &AppState, org: Uuid, provider: &str) -> Result<Option<String>, ApiError> {
    let row = sqlx::query(
        "select ciphertext, nonce from provider_keys where org_id = $1 and provider = $2",
    )
    .bind(org)
    .bind(provider)
    .fetch_optional(&s.db.pool)
    .await
    .map_err(DbError::from)?;
    let Some(row) = row else { return Ok(None) };
    let dek = org_dek(s, org).await?;
    let pt = decrypt(
        &dek,
        &row.get::<Vec<u8>, _>("nonce"),
        &row.get::<Vec<u8>, _>("ciphertext"),
        &aad(org, provider),
    )
    .map_err(|_| ApiError::Internal)?;
    Ok(String::from_utf8(pt).ok())
}

pub async fn delete_key(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, provider)): Path<(Uuid, String)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    sqlx::query("delete from provider_keys where org_id = $1 and provider = $2")
        .bind(org)
        .bind(provider)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    Ok(Json(json!({ "ok": true })))
}

/// Razorpay calls this when a payment succeeds. The body is signed; anything unsigned is refused.
pub async fn razorpay_webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    let sig = headers
        .get("x-razorpay-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if s.webhook_secret.is_empty() || !jinz_billing::verify_webhook(&s.webhook_secret, &body, sig) {
        return Err(ApiError::Unauthorized);
    }
    let v: Value =
        serde_json::from_slice(&body).map_err(|_| ApiError::BadRequest("bad payload".into()))?;
    if v["event"] != "payment.captured" {
        return Ok(Json(json!({ "ignored": true })));
    }
    let p = &v["payload"]["payment"]["entity"];
    let (Some(pay), Some(order), Some(amount), Some(org)) = (
        p["id"].as_str(),
        p["order_id"].as_str(),
        p["amount"].as_i64(),
        p["notes"]["org_id"]
            .as_str()
            .and_then(|o| o.parse::<Uuid>().ok()),
    ) else {
        return Err(ApiError::BadRequest("missing fields".into()));
    };
    let (credit, gst) = jinz_billing::split_gst(jinz_core::money::Paise(amount));
    let applied = s.db.topup(org, credit.0, pay).await?;
    if applied {
        sqlx::query("insert into payments (org_id, razorpay_order_id, razorpay_payment_id, amount_paise, gst_paise, status) values ($1,$2,$3,$4,$5,'captured') on conflict do nothing")
            .bind(org).bind(order).bind(pay).bind(amount).bind(gst.0)
            .execute(&s.db.pool).await.map_err(DbError::from)?;
    }
    Ok(Json(json!({ "credited": applied })))
}
