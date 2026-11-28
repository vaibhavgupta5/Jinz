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

const PROVIDERS: [&str; 5] = ["gemini", "openai", "anthropic", "sarvam", "edesy"];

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

#[derive(Deserialize)]
pub struct OrderBody {
    amount_rupees: i64,
}

/// Start a payment. The amount is what the customer pays including GST.
pub async fn create_order(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<OrderBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let Some(rz) = s.razorpay.clone() else {
        return Err(ApiError::ServiceUnavailable(
            "Paying online is not switched on yet.".into(),
        ));
    };
    if !(100..=50_000).contains(&b.amount_rupees) {
        return Err(ApiError::BadRequest(
            "Choose an amount between ₹100 and ₹50,000.".into(),
        ));
    }
    let paise = b.amount_rupees * 100;
    let res = reqwest::Client::new()
        .post("https://api.razorpay.com/v1/orders")
        .basic_auth(&rz.0, Some(&rz.1))
        .json(&json!({ "amount": paise, "currency": "INR", "notes": { "org_id": org } }))
        .send()
        .await
        .map_err(|_| {
            ApiError::ServiceUnavailable(
                "We could not reach the payment service. Please try again.".into(),
            )
        })?;
    if !res.status().is_success() {
        tracing::warn!(status = %res.status(), "razorpay order failed");
        return Err(ApiError::ServiceUnavailable(
            "The payment service refused this. Please try again.".into(),
        ));
    }
    let v: Value = res.json().await.map_err(|_| ApiError::Internal)?;
    let order_id = v["id"].as_str().ok_or(ApiError::Internal)?.to_string();
    let (_, gst) = jinz_billing::split_gst(jinz_core::money::Paise(paise));
    sqlx::query("insert into payments (org_id, razorpay_order_id, amount_paise, gst_paise) values ($1,$2,$3,$4)")
        .bind(org).bind(&order_id).bind(paise).bind(gst.0).execute(&s.db.pool).await.map_err(DbError::from)?;
    Ok(Json(
        json!({ "order_id": order_id, "key_id": rz.0, "amount_paise": paise }),
    ))
}

#[derive(Deserialize)]
pub struct VerifyBody {
    order_id: String,
    payment_id: String,
    signature: String,
}

/// Called by the browser after checkout. Credits only if the signature is genuine; safe to repeat.
pub async fn verify_payment(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<VerifyBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let Some(rz) = s.razorpay.clone() else {
        return Err(ApiError::ServiceUnavailable(
            "Paying online is not switched on yet.".into(),
        ));
    };
    if !jinz_billing::verify_checkout(rz.1.as_bytes(), &b.order_id, &b.payment_id, &b.signature) {
        return Err(ApiError::BadRequest(
            "We could not confirm this payment. If money was taken, it will be added shortly."
                .into(),
        ));
    }
    let row = sqlx::query(
        "select amount_paise from payments where org_id = $1 and razorpay_order_id = $2",
    )
    .bind(org)
    .bind(&b.order_id)
    .fetch_optional(&s.db.pool)
    .await
    .map_err(DbError::from)?
    .ok_or(ApiError::NotFound)?;
    let (credit, _) =
        jinz_billing::split_gst(jinz_core::money::Paise(row.get::<i64, _>("amount_paise")));
    let applied = s.db.topup(org, credit.0, &b.payment_id).await?;
    sqlx::query("update payments set razorpay_payment_id = $3, status = 'captured' where org_id = $1 and razorpay_order_id = $2").bind(org).bind(&b.order_id).bind(&b.payment_id).execute(&s.db.pool).await.map_err(DbError::from)?;
    Ok(Json(
        json!({ "credited_paise": credit.0, "newly_applied": applied }),
    ))
}

pub async fn payment_config(State(s): State<AppState>) -> Json<Value> {
    Json(json!({ "payments_enabled": s.razorpay.is_some() }))
}
