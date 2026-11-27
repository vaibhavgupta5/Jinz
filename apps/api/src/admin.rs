//! Platform admin: log in with ADMIN_PASSWORD from the environment, then top up client credits by hand.
//! Separate from customer accounts. Disabled (404) when ADMIN_PASSWORD is empty.

use crate::state::AppState;
use crate::ApiError;
use axum::{
    extract::{FromRequestParts, Path, State},
    http::request::Parts,
    Json,
};
use hmac::{Hmac, Mac};
use jinz_db::DbError;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use uuid::Uuid;

const TOKEN_HOURS: i64 = 8;
const MAX_FAILS: u32 = 5;
const LOCK_FOR: Duration = Duration::from_secs(600);

fn key(s: &AppState, password: &str) -> Vec<u8> {
    // Changing either the password or the master key invalidates every admin token.
    Sha256::digest(
        [
            password.as_bytes(),
            b"|jinz-admin|",
            s.master.to_base64().as_bytes(),
        ]
        .concat(),
    )
    .to_vec()
}

fn sign(k: &[u8], msg: &str) -> String {
    let mut m = Hmac::<Sha256>::new_from_slice(k).expect("any key length");
    m.update(msg.as_bytes());
    hex::encode(m.finalize().into_bytes())
}

fn make_token(s: &AppState, password: &str) -> String {
    let exp = chrono::Utc::now().timestamp() + TOKEN_HOURS * 3600;
    format!("{exp}.{}", sign(&key(s, password), &exp.to_string()))
}

fn password(s: &AppState) -> Result<&str, ApiError> {
    s.admin_password
        .as_deref()
        .map(String::as_str)
        .filter(|p| !p.is_empty())
        .ok_or(ApiError::NotFound)
}

#[derive(Deserialize)]
pub struct Login {
    password: String,
}

pub async fn login(
    State(s): State<AppState>,
    Json(b): Json<Login>,
) -> Result<Json<Value>, ApiError> {
    let pw = password(&s)?.to_string();
    {
        let mut g = s.admin_fails.lock().unwrap();
        if g.1.elapsed() > LOCK_FOR {
            *g = (0, Instant::now());
        }
        if g.0 >= MAX_FAILS {
            return Err(ApiError::BadRequest(
                "Too many wrong tries. Wait 10 minutes and try again.".into(),
            ));
        }
    }
    let ok: bool = b.password.as_bytes().ct_eq(pw.as_bytes()).into();
    if !ok {
        let mut g = s.admin_fails.lock().unwrap();
        if g.0 == 0 {
            g.1 = Instant::now();
        }
        g.0 += 1;
        return Err(ApiError::Unauthorized);
    }
    *s.admin_fails.lock().unwrap() = (0, Instant::now());
    Ok(Json(json!({ "token": make_token(&s, &pw) })))
}

pub struct Admin;

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, s: &AppState) -> Result<Self, ApiError> {
        let pw = password(s)?;
        let tok = parts
            .headers
            .get("x-admin-token")
            .and_then(|v| v.to_str().ok())
            .ok_or(ApiError::Unauthorized)?;
        let (exp, sig) = tok.split_once('.').ok_or(ApiError::Unauthorized)?;
        let exp_n: i64 = exp.parse().map_err(|_| ApiError::Unauthorized)?;
        let good: bool = sign(&key(s, pw), exp)
            .as_bytes()
            .ct_eq(sig.as_bytes())
            .into();
        if !good || exp_n < chrono::Utc::now().timestamp() {
            return Err(ApiError::Unauthorized);
        }
        Ok(Admin)
    }
}

pub async fn orgs(State(s): State<AppState>, _a: Admin) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "select o.id, o.name, o.created_at,
           (select u.email from org_members m join auth.users u on u.id = m.user_id where m.org_id = o.id and m.role::text = 'owner' order by m.created_at limit 1) as owner_email,
           (select count(*) from org_members m where m.org_id = o.id) as members,
           (select count(*) from contacts c where c.org_id = o.id) as contacts,
           (select count(*) from messages x where x.org_id = o.id and x.direction = 'out' and x.status <> 'failed') as sent,
           coalesce((select balance_after_paise from credit_ledger l where l.org_id = o.id order by l.id desc limit 1), 0) as balance
         from orgs o order by o.created_at desc limit 500",
    )
    .fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "owner_email": r.get::<Option<String>, _>("owner_email"),
        "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"), "members": r.get::<i64, _>("members"),
        "contacts": r.get::<i64, _>("contacts"), "messages_sent": r.get::<i64, _>("sent"), "balance_paise": r.get::<i64, _>("balance"),
    })).collect();
    Ok(Json(json!({ "orgs": items })))
}

pub async fn ledger(
    State(s): State<AppState>,
    _a: Admin,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query("select entry_type, amount_paise, balance_after_paise, ref_type, meta, created_at from credit_ledger where org_id = $1 and entry_type <> 'hold' and entry_type <> 'release' order by id desc limit 50")
        .bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "type": r.get::<String, _>("entry_type"), "amount_paise": r.get::<i64, _>("amount_paise"), "balance_paise": r.get::<i64, _>("balance_after_paise"),
        "source": r.get::<Option<String>, _>("ref_type"), "note": r.get::<Value, _>("meta")["note"], "at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
    })).collect();
    Ok(Json(json!({ "entries": items })))
}

#[derive(Deserialize)]
pub struct Adjust {
    amount_rupees: i64,
    note: String,
}

pub async fn adjust(
    State(s): State<AppState>,
    _a: Admin,
    Path(org): Path<Uuid>,
    Json(b): Json<Adjust>,
) -> Result<Json<Value>, ApiError> {
    if b.amount_rupees == 0 || b.amount_rupees.abs() > 100_000 {
        return Err(ApiError::BadRequest(
            "Enter an amount up to ₹1,00,000 (use a minus sign to remove credits).".into(),
        ));
    }
    let note = b.note.trim();
    if note.chars().count() < 3 || note.chars().count() > 200 {
        return Err(ApiError::BadRequest(
            "Write a short reason, like the payment reference.".into(),
        ));
    }
    match s.db.admin_adjust(org, b.amount_rupees * 100, note).await {
        Ok(new) => Ok(Json(json!({ "balance_paise": new }))),
        Err(DbError::Conflict) => Err(ApiError::BadRequest(
            "That would take the balance below zero.".into(),
        )),
        Err(e) => Err(e.into()),
    }
}

/// For the GitHub watchdog: is the WhatsApp service alive, and is anything stuck?
pub async fn health(State(s): State<AppState>, _a: Admin) -> Result<Json<Value>, ApiError> {
    let db = |e: sqlx::Error| ApiError::from(DbError::from(e));
    let beat: Option<f64> = sqlx::query_scalar(
        "select extract(epoch from now() - beat_at)::float8 from engine_heartbeat where id = 1",
    )
    .fetch_optional(&s.db.pool)
    .await
    .map_err(db)?;
    let stuck = sqlx::query(
        "select c.id, c.name, round(extract(epoch from now() - (c.stats->>'next_send_at')::timestamptz) / 60)::int as minutes_late
           from campaigns c where c.status = 'running' and (c.stats->>'next_send_at')::timestamptz < now() - interval '30 minutes'
            and exists (select 1 from campaign_recipients r where r.campaign_id = c.id and r.status = 'pending' and (r.next_attempt_at is null or r.next_attempt_at <= now()))
            and exists (select 1 from wa_accounts a where a.id = any(c.wa_account_ids) and a.status = 'connected')",
    )
    .fetch_all(&s.db.pool).await.map_err(db)?;
    let stuck: Vec<Value> = stuck.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "minutes_late": r.get::<Option<i32>, _>("minutes_late") })).collect();
    let down = sqlx::query("select o.name as org, coalesce(a.display_name, 'WhatsApp') as number, a.status from wa_accounts a join orgs o on o.id = a.org_id where a.status in ('logged_out','reconnecting','banned_suspected')")
        .fetch_all(&s.db.pool).await.map_err(db)?;
    let down: Vec<Value> = down.iter().map(|r| json!({ "workspace": r.get::<String, _>("org"), "number": r.get::<String, _>("number"), "status": r.get::<String, _>("status") })).collect();
    let engine_ok = beat.is_some_and(|b| b < 120.0);
    Ok(Json(
        json!({ "ok": engine_ok && stuck.is_empty(), "engine_ok": engine_ok, "engine_heartbeat_age_secs": beat, "stuck_campaigns": stuck, "numbers_needing_attention": down }),
    ))
}
