//! AI agent definitions, voices, call log, compliance profile.
//! Agents are configuration only for now: running them on a live call needs a carrier (not connected).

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

pub async fn templates() -> Json<Value> {
    Json(json!({ "templates": [
        { "id": "lead_qualifier", "name": "Lead qualifier", "language": "hinglish",
          "greeting": "Namaste {name:ji}, main {business} se bol rahi hoon. Kya aapke paas ek minute hai?",
          "instructions": "Politely ask what the person is looking for, their budget and when they plan to buy. Keep answers short. If they are not interested, thank them and end the call. If they want a human, offer a callback." },
        { "id": "appointment", "name": "Appointment reminder", "language": "hinglish",
          "greeting": "Namaste {name:ji}, yeh {business} ki taraf se reminder call hai.",
          "instructions": "Remind the person of their appointment, confirm or offer to reschedule, then end the call politely." },
        { "id": "feedback", "name": "Feedback call", "language": "en",
          "greeting": "Hello {name:there}, this is {business}. Do you have a minute to share feedback?",
          "instructions": "Ask two short questions about their experience, thank them, and end the call." },
    ]}))
}

#[derive(Deserialize)]
pub struct AgentBody {
    name: String,
    language: String,
    greeting: String,
    instructions: String,
    #[serde(default)]
    knowledge: String,
    /// "gemini" | "openai" | "anthropic"
    provider: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    voice_id: Option<Uuid>,
}

fn check(b: &AgentBody) -> Result<(), ApiError> {
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the agent a name.".into()));
    }
    if !["hi", "en", "hinglish"].contains(&b.language.as_str()) {
        return Err(ApiError::BadRequest(
            "Choose Hindi, English or Hinglish.".into(),
        ));
    }
    if b.greeting.trim().is_empty() || b.instructions.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "Write what the agent says first and how it should behave.".into(),
        ));
    }
    if !["gemini", "openai", "anthropic"].contains(&b.provider.as_str()) {
        return Err(ApiError::BadRequest("Choose an AI provider.".into()));
    }
    if b.instructions.chars().count() > 8000 || b.knowledge.chars().count() > 20000 {
        return Err(ApiError::BadRequest(
            "That text is too long. Shorten it a little.".into(),
        ));
    }
    Ok(())
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<AgentBody>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    check(&b)?;
    let id: Uuid = sqlx::query_scalar("insert into agents (org_id, name, language, greeting, instructions, knowledge, brain, voice_id) values ($1,$2,$3,$4,$5,$6,$7,$8) returning id")
        .bind(org).bind(b.name.trim()).bind(&b.language).bind(json!({ "text": b.greeting })).bind(&b.instructions).bind(&b.knowledge)
        .bind(json!({ "provider": b.provider, "model": b.model })).bind(b.voice_id).fetch_one(&s.db.pool).await.map_err(DbError::from)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<AgentBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    check(&b)?;
    let n = sqlx::query("update agents set name=$3, language=$4, greeting=$5, instructions=$6, knowledge=$7, brain=$8, voice_id=$9, version = version + 1 where id=$1 and org_id=$2")
        .bind(id).bind(org).bind(b.name.trim()).bind(&b.language).bind(json!({ "text": b.greeting })).bind(&b.instructions).bind(&b.knowledge)
        .bind(json!({ "provider": b.provider, "model": b.model })).bind(b.voice_id).execute(&s.db.pool).await.map_err(DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select a.id, a.name, a.language, a.greeting, a.instructions, a.knowledge, a.brain, a.voice_id, a.version,
            exists (select 1 from provider_keys k where k.org_id = a.org_id and k.provider = a.brain->>'provider') as has_key
        from agents a where a.org_id = $1 order by a.created_at desc").bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| {
        let brain: Value = r.get("brain");
        json!({ "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "language": r.get::<String, _>("language"),
          "greeting": r.get::<Value, _>("greeting")["text"], "instructions": r.get::<String, _>("instructions"), "knowledge": r.get::<String, _>("knowledge"),
          "provider": brain["provider"], "model": brain["model"], "voice_id": r.get::<Option<Uuid>, _>("voice_id"),
          "version": r.get::<i32, _>("version"), "has_key": r.get::<bool, _>("has_key") })
    }).collect();
    Ok(Json(json!({ "agents": items })))
}

pub async fn delete(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    sqlx::query("delete from agents where id = $1 and org_id = $2")
        .bind(id)
        .bind(org)
        .execute(&s.db.pool)
        .await
        .map_err(DbError::from)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn voices(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query("select id, engine, name, language, gender from voices where org_id is null or org_id = $1 order by engine, name").bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "engine": r.get::<String, _>("engine"), "name": r.get::<String, _>("name"), "language": r.get::<Option<String>, _>("language"), "gender": r.get::<Option<String>, _>("gender") })).collect();
    Ok(Json(json!({ "voices": items })))
}

pub async fn calls(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let rows = sqlx::query("select id, direction, from_e164, to_e164, handled_by, status, duration_sec, summary, outcome, cost_paise, created_at from calls where org_id = $1 order by created_at desc limit 100").bind(org).fetch_all(&s.db.pool).await.map_err(DbError::from)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "direction": r.get::<String, _>("direction"), "from": r.get::<Option<String>, _>("from_e164"), "to": r.get::<Option<String>, _>("to_e164"),
        "handled_by": r.get::<Option<String>, _>("handled_by"), "status": r.get::<String, _>("status"), "duration_sec": r.get::<Option<i32>, _>("duration_sec"),
        "summary": r.get::<Option<String>, _>("summary"), "outcome": r.get::<Option<String>, _>("outcome"), "cost_paise": r.get::<i64, _>("cost_paise"),
        "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at") })).collect();
    Ok(Json(json!({ "calls": items })))
}

#[derive(Deserialize)]
pub struct ComplianceBody {
    legal_name: Option<String>,
    gstin: Option<String>,
    address: Option<String>,
    dlt_entity_id: Option<String>,
    call_start: String,
    call_end: String,
    ai_disclosure_text: Option<String>,
}

fn valid_time(t: &str) -> bool {
    chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok()
}

pub async fn get_compliance(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let r = sqlx::query("select legal_name, gstin, address, dlt_entity_id, calling_hours, ai_disclosure_text, status from compliance_profiles where org_id = $1").bind(org).fetch_optional(&s.db.pool).await.map_err(DbError::from)?;
    Ok(Json(match r {
        Some(r) => {
            let h: Value = r.get("calling_hours");
            json!({ "legal_name": r.get::<Option<String>, _>("legal_name"), "gstin": r.get::<Option<String>, _>("gstin"), "address": r.get::<Option<String>, _>("address"), "dlt_entity_id": r.get::<Option<String>, _>("dlt_entity_id"), "call_start": h["start"], "call_end": h["end"], "ai_disclosure_text": r.get::<Option<String>, _>("ai_disclosure_text"), "status": r.get::<String, _>("status") })
        }
        None => json!({ "call_start": "09:00", "call_end": "21:00", "status": "incomplete" }),
    }))
}

pub async fn put_compliance(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<ComplianceBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    if !valid_time(&b.call_start) || !valid_time(&b.call_end) || b.call_start >= b.call_end {
        return Err(ApiError::BadRequest(
            "Pick a start time that is earlier than the end time.".into(),
        ));
    }
    // Calling hours can only be made stricter than 9am-9pm, never looser (see docs/SPEC.md section 12).
    if b.call_start.as_str() < "09:00" || b.call_end.as_str() > "21:00" {
        return Err(ApiError::BadRequest(
            "Calls are only allowed between 9:00 AM and 9:00 PM.".into(),
        ));
    }
    let complete = [&b.legal_name, &b.gstin, &b.address, &b.dlt_entity_id]
        .iter()
        .all(|v| v.as_deref().is_some_and(|x| !x.trim().is_empty()));
    sqlx::query("insert into compliance_profiles (org_id, legal_name, gstin, address, dlt_entity_id, calling_hours, ai_disclosure_text, status) values ($1,$2,$3,$4,$5,$6,$7,$8)
        on conflict (org_id) do update set legal_name=$2, gstin=$3, address=$4, dlt_entity_id=$5, calling_hours=$6, ai_disclosure_text=$7, status=$8, updated_at=now()")
        .bind(org).bind(&b.legal_name).bind(&b.gstin).bind(&b.address).bind(&b.dlt_entity_id).bind(json!({ "start": b.call_start, "end": b.call_end })).bind(&b.ai_disclosure_text)
        .bind(if complete { "submitted" } else { "incomplete" }).execute(&s.db.pool).await.map_err(DbError::from)?;
    Ok(Json(
        json!({ "status": if complete { "submitted" } else { "incomplete" } }),
    ))
}
