//! Simulation mode (SIMULATION=true). Nothing is sent to WhatsApp. Queued messages, campaigns and
//! automations are processed against a fake sender so the whole product can be tried end to end.
//! The web app shows a banner whenever this is on.

use crate::automation::run_due;
use crate::engine::{run, Pacing};
use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, State},
    Json,
};
use jinz_auth::Permission;
use jinz_db::{Db, DbError};
use jinz_wa::{SendError, Sender};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

pub struct SimSender;

impl Sender for SimSender {
    async fn send_text(&self, _to: &str, _body: &str) -> Result<String, SendError> {
        Ok(format!("sim-{}", Uuid::now_v7()))
    }
}

/// One pass: send queued replies, advance running campaigns, run due automations.
pub async fn tick(db: &Db) {
    let queued = sqlx::query("update messages set status = 'sent', wa_message_id = 'sim-' || id::text where direction = 'out' and status = 'queued'")
        .execute(&db.pool).await;
    if let Err(e) = queued {
        tracing::warn!(error = %e, "simulation: queued messages");
    }
    let camps = sqlx::query("select id, org_id from campaigns where status = 'running'")
        .fetch_all(&db.pool)
        .await
        .unwrap_or_default();
    for c in camps {
        if let Err(e) = run(db, c.get("org_id"), c.get("id"), &SimSender, Pacing::Off).await {
            tracing::warn!(error = ?e, "simulation: campaign");
        }
    }
    if let Err(e) = run_due(db, &SimSender, chrono::Utc::now()).await {
        tracing::warn!(error = ?e, "simulation: automations");
    }
}

pub fn spawn(db: Db) {
    tokio::spawn(async move {
        loop {
            tick(&db).await;
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    });
}

fn require_sim(s: &AppState) -> Result<(), ApiError> {
    if s.simulate {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

pub async fn config(State(s): State<AppState>) -> Json<Value> {
    Json(json!({ "simulation": s.simulate }))
}

/// Pretend the QR was scanned.
pub async fn connect(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    require_sim(&s)?;
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let phone = format!("+9199{:08}", (id.as_u128() % 100_000_000) as u32);
    let n = sqlx::query("update wa_accounts set status = 'connected', phone_e164 = $3, warmup_started_at = now() where id = $1 and org_id = $2")
        .bind(id).bind(org).bind(&phone).execute(&s.db.pool).await.map_err(DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "status": "connected", "phone_e164": phone })))
}

#[derive(Deserialize)]
pub struct Inbound {
    wa_account_id: Uuid,
    from: String,
    body: String,
}

/// Pretend a customer sent a WhatsApp message.
pub async fn inbound(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<Inbound>,
) -> Result<Json<Value>, ApiError> {
    require_sim(&s)?;
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let phone = jinz_core::E164::parse_india(&b.from)
        .map_err(|_| ApiError::BadRequest("That is not a valid Indian mobile number.".into()))?;
    let own: Option<i32> =
        sqlx::query_scalar("select 1 from wa_accounts where id = $1 and org_id = $2")
            .bind(b.wa_account_id)
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(DbError::from)?;
    own.ok_or(ApiError::NotFound)?;
    let ing =
        s.db.ingest_inbound(
            org,
            b.wa_account_id,
            phone.as_str(),
            &b.body,
            &format!("sim-in-{}", Uuid::now_v7()),
        )
        .await?;
    let started = crate::automation::on_inbound(&s.db, org, &ing, &b.body).await?;
    Ok(Json(
        json!({ "conversation_id": ing.conversation_id, "opted_out": ing.opted_out, "automations_started": started }),
    ))
}
