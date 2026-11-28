//! One-way phone calls: we dial, play a spoken message or an uploaded MP3, then the call ends.
//! No talking back. Calls go through Edesy (see edesy.rs). The AI part only writes the words
//! you review first, using the customer's own key (BYOK).

use crate::edesy::{our_status, Edesy, EdesyError, Source};
use crate::state::{AppState, AuthUser};
use crate::{settings, ApiError};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Duration, Utc};
use jinz_auth::Permission;
use jinz_db::DbError;
use jinz_wa::plan::Window;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

const RATE_KEY: &str = "call.outbound.per_min";
const MAX_AUDIO_BYTES: usize = 8 * 1024 * 1024;
const ROUTE_ERR: &str = "Add your Edesy API key in Settings first.";

fn db(e: sqlx::Error) -> ApiError {
    DbError::from(e).into()
}

async fn rate_paise(pool: &sqlx::PgPool) -> Result<i64, sqlx::Error> {
    Ok(sqlx::query_scalar(
        "select price_paise from rates where key = $1 and effective_from <= now() order by effective_from desc limit 1",
    )
    .bind(RATE_KEY)
    .fetch_optional(pool)
    .await?
    .unwrap_or(100))
}

/// The Edesy account to use: the customer's own key, or ours. The bool says it is their own.
async fn edesy_for(s: &AppState, org: Uuid) -> Result<Option<(Edesy, bool)>, ApiError> {
    if let Some(k) = settings::read_key(s, org, "edesy").await? {
        return Ok(Some((Edesy::new(k), true)));
    }
    Ok(std::env::var("EDESY_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .map(|k| (Edesy::new(k), false)))
}

// ---------- file storage (Supabase Storage over its HTTP API) ----------

struct Store {
    url: String,
    key: String,
    bucket: String,
    http: reqwest::Client,
}

fn store() -> Result<Store, ApiError> {
    let get = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
    match (get("SUPABASE_URL"), get("SUPABASE_SERVICE_ROLE_KEY")) {
        (Some(url), Some(key)) => Ok(Store {
            url: url.trim_end_matches('/').to_string(),
            key,
            bucket: get("STORAGE_BUCKET").unwrap_or_else(|| "jinz".into()),
            http: reqwest::Client::new(),
        }),
        _ => Err(ApiError::ServiceUnavailable(
            "File storage is not set up on this server.".into(),
        )),
    }
}

impl Store {
    fn auth(&self, r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let r = r.header("apikey", &self.key);
        // Older service keys are JWTs and go in Authorization too; newer secret keys only go in apikey.
        if self.key.starts_with("eyJ") {
            r.bearer_auth(&self.key)
        } else {
            r
        }
    }

    async fn put(&self, path: &str, content_type: &str, bytes: Vec<u8>) -> Result<(), ApiError> {
        let res = self
            .auth(self.http.post(format!(
                "{}/storage/v1/object/{}/{}",
                self.url, self.bucket, path
            )))
            .header("content-type", content_type)
            .body(bytes)
            .send()
            .await
            .map_err(|_| ApiError::ServiceUnavailable("Could not reach file storage.".into()))?;
        if res.status().is_success() {
            Ok(())
        } else {
            tracing::error!(status = %res.status(), "storage upload failed");
            Err(ApiError::ServiceUnavailable(
                "Could not save the file. Try again.".into(),
            ))
        }
    }

    async fn sign(&self, path: &str, secs: u32) -> Result<String, ApiError> {
        let res = self
            .auth(self.http.post(format!(
                "{}/storage/v1/object/sign/{}/{}",
                self.url, self.bucket, path
            )))
            .json(&json!({ "expiresIn": secs }))
            .send()
            .await
            .map_err(|_| ApiError::ServiceUnavailable("Could not reach file storage.".into()))?;
        let v: Value = res.json().await.unwrap_or(Value::Null);
        let rel = v["signedURL"]
            .as_str()
            .or_else(|| v["signedUrl"].as_str())
            .ok_or_else(|| ApiError::ServiceUnavailable("Could not open the file.".into()))?;
        let rel = if rel.starts_with('/') {
            rel.to_string()
        } else {
            format!("/{rel}")
        };
        Ok(if rel.starts_with("/storage/v1") {
            format!("{}{}", self.url, rel)
        } else {
            format!("{}/storage/v1{}", self.url, rel)
        })
    }

    async fn remove(&self, path: &str) {
        let _ = self
            .auth(self.http.delete(format!(
                "{}/storage/v1/object/{}/{}",
                self.url, self.bucket, path
            )))
            .send()
            .await;
    }
}

/// "mp3" or "wav" when the bytes really are one of those, else None.
fn audio_kind(b: &[u8]) -> Option<&'static str> {
    if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        Some("wav")
    } else if b.len() > 3 && (&b[0..3] == b"ID3" || (b[0] == 0xFF && b[1] & 0xE0 == 0xE0)) {
        Some("mp3")
    } else {
        None
    }
}

// ---------- setup: numbers, keys, clips ----------

pub async fn setup(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let own = settings::read_key(&s, org, "edesy").await?.is_some();
    let platform = std::env::var("EDESY_API_KEY").is_ok_and(|k| !k.trim().is_empty());
    let numbers = sqlx::query("select id, e164, label from phone_numbers where org_id = $1 and carrier = 'edesy' order by created_at")
        .bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let clips = sqlx::query("select id, name, content_type, bytes, created_at from audio_clips where org_id = $1 and call_key is not null order by created_at desc limit 50")
        .bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let keys = sqlx::query_scalar::<_, String>(
        "select provider from provider_keys where org_id = $1 and provider in ('gemini','openai','anthropic')",
    )
    .bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    Ok(Json(json!({
        "own_key": own,
        "can_call": own || platform,
        "rate_paise": rate_paise(&s.db.pool).await.map_err(db)?,
        "ai_providers": keys,
        "numbers": numbers.iter().map(|r| json!({ "id": r.get::<Uuid, _>("id"), "e164": r.get::<String, _>("e164"), "label": r.get::<Option<String>, _>("label") })).collect::<Vec<_>>(),
        "clips": clips.iter().map(|r| json!({
            "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"),
            "type": r.get::<Option<String>, _>("content_type"), "bytes": r.get::<Option<i32>, _>("bytes"),
            "created_at": r.get::<DateTime<Utc>, _>("created_at") })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
pub struct NumberInput {
    e164: String,
    label: Option<String>,
}

fn clean_e164(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let d = match digits.len() {
        10 => format!("91{digits}"),
        12 if digits.starts_with("91") => digits,
        11 if digits.starts_with('0') => format!("91{}", &digits[1..]),
        _ => return None,
    };
    Some(format!("+{d}"))
}

pub async fn add_number(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<NumberInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    let e164 = clean_e164(&b.e164).ok_or_else(|| {
        ApiError::BadRequest(
            "Enter the Indian number you bought on Edesy, for example 80 1234 5678.".into(),
        )
    })?;
    let id = jinz_core::new_id();
    let n = sqlx::query("insert into phone_numbers (id, org_id, carrier, e164, label) values ($1,$2,'edesy',$3,$4) on conflict (e164) do nothing")
        .bind(id).bind(org).bind(&e164).bind(b.label.as_deref().map(str::trim).filter(|l| !l.is_empty()))
        .execute(&s.db.pool).await.map_err(db)?.rows_affected();
    if n == 0 {
        return Err(ApiError::Conflict("That number is already added."));
    }
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "e164": e164 }))))
}

pub async fn delete_number(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageSettings).await?;
    sqlx::query("delete from phone_numbers where id = $1 and org_id = $2 and carrier = 'edesy'")
        .bind(id)
        .bind(org)
        .execute(&s.db.pool)
        .await
        .map_err(db)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ClipQuery {
    name: Option<String>,
}

/// The body is the file itself (MP3 or WAV), not a form.
pub async fn upload_clip(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Query(q): Query<ClipQuery>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if body.len() > MAX_AUDIO_BYTES {
        return Err(ApiError::BadRequest(
            "That file is too big. Keep it under 8 MB.".into(),
        ));
    }
    let kind = audio_kind(&body)
        .ok_or_else(|| ApiError::BadRequest("Upload an MP3 or WAV file.".into()))?;
    let id = jinz_core::new_id();
    let path = format!("{org}/voice/{id}.{kind}");
    let ct = if kind == "mp3" {
        "audio/mpeg"
    } else {
        "audio/wav"
    };
    let name = q
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Recording")
        .chars()
        .take(80)
        .collect::<String>();
    store()?.put(&path, ct, body.to_vec()).await?;
    sqlx::query("insert into audio_clips (id, org_id, name, original_key, call_key, content_type, bytes, uploaded_by) values ($1,$2,$3,$4,$4,$5,$6,$7)")
        .bind(id).bind(org).bind(&name).bind(&path).bind(ct).bind(body.len() as i32).bind(c.sub)
        .execute(&s.db.pool).await.map_err(db)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "name": name }))))
}

pub async fn clip_url(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let key: String = sqlx::query_scalar(
        "select call_key from audio_clips where id = $1 and org_id = $2 and call_key is not null",
    )
    .bind(id)
    .bind(org)
    .fetch_optional(&s.db.pool)
    .await
    .map_err(db)?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(json!({ "url": store()?.sign(&key, 3600).await? })))
}

pub async fn delete_clip(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let used: i64 = sqlx::query_scalar("select count(*) from campaigns where org_id = $1 and goal = 'voice_broadcast' and status in ('running','paused') and content->>'clip_id' = $2")
        .bind(org).bind(id.to_string()).fetch_one(&s.db.pool).await.map_err(db)?;
    if used > 0 {
        return Err(ApiError::BadRequest(
            "A running call campaign is using this recording.".into(),
        ));
    }
    let key: Option<String> = sqlx::query_scalar(
        "delete from audio_clips where id = $1 and org_id = $2 returning call_key",
    )
    .bind(id)
    .bind(org)
    .fetch_optional(&s.db.pool)
    .await
    .map_err(db)?
    .flatten();
    if let (Some(k), Ok(st)) = (key, store()) {
        st.remove(&k).await;
    }
    Ok(Json(json!({ "ok": true })))
}

// ---------- AI writes the words (bring your own key) ----------

#[derive(Deserialize)]
pub struct ScriptInput {
    brief: String,
    language: Option<String>,
    seconds: Option<u32>,
    provider: Option<String>,
}

fn script_prompt(brief: &str, language: &str, seconds: u32) -> (String, String) {
    let words = (seconds as f32 * 2.3) as u32;
    let lang = match language {
        "hi-IN" => "Hindi, written in Devanagari",
        _ => "clear, simple Indian English",
    };
    let system = format!(
        "You write the exact words a phone will speak aloud to one person, once. It is a one-way recorded message: \
the person cannot answer and nobody listens back. Write {lang}. About {words} words, at most 600 characters. \
Say who is calling and why in the first sentence. Give one clear thing to know or do, and if there is a number or \
website, say it slowly and only once. No greetings like 'Dear customer', no emojis, no bullet points, no stage \
directions, no markdown, no questions that need an answer, never ask the person to press or say anything. \
You may use {{name}} once for the person's name, only if it fits. End with a short polite closing line. \
Return only the words to speak."
    );
    (system, format!("What the message is about:\n{brief}"))
}

async fn ask_model(
    provider: &str,
    key: &str,
    system: &str,
    user: &str,
) -> Result<String, ApiError> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(40))
        .build()
        .unwrap_or_default();
    let fail = |m: &str| ApiError::ServiceUnavailable(m.to_string());
    let (req, pick): (reqwest::RequestBuilder, fn(&Value) -> Option<String>) = match provider {
        "openai" => (
            http.post("https://api.openai.com/v1/chat/completions")
                .bearer_auth(key)
                .json(&json!({ "model": "gpt-4o-mini", "temperature": 0.7, "messages": [
                    { "role": "system", "content": system }, { "role": "user", "content": user } ] })),
            |v| v["choices"][0]["message"]["content"].as_str().map(String::from),
        ),
        "anthropic" => (
            http.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({ "model": "claude-haiku-5-5", "max_tokens": 600, "system": system,
                    "messages": [{ "role": "user", "content": user }] })),
            |v| v["content"][0]["text"].as_str().map(String::from),
        ),
        "gemini" => (
            http.post("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent")
                .header("x-goog-api-key", key)
                .json(&json!({ "systemInstruction": { "parts": [{ "text": system }] },
                    "contents": [{ "role": "user", "parts": [{ "text": user }] }] })),
            |v| v["candidates"][0]["content"]["parts"][0]["text"].as_str().map(String::from),
        ),
        _ => return Err(ApiError::BadRequest("Unknown AI provider.".into())),
    };
    let res = req
        .send()
        .await
        .map_err(|_| fail("Could not reach the AI service. Try again."))?;
    let status = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(ApiError::BadRequest(
            "The AI company refused your key. Check it in Settings.".into(),
        ));
    }
    if status.as_u16() == 429 {
        return Err(ApiError::BadRequest(
            "Your AI account is out of quota or busy. Try again soon.".into(),
        ));
    }
    pick(&v)
        .map(|t| t.trim().trim_matches('"').trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| fail("The AI did not write anything. Try again."))
}

pub async fn write_script(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<ScriptInput>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let brief = b.brief.trim();
    if brief.len() < 8 || brief.len() > 1200 {
        return Err(ApiError::BadRequest(
            "Say in a sentence or two what the call is about.".into(),
        ));
    }
    let language = b.language.as_deref().unwrap_or("en-IN");
    let seconds = b.seconds.unwrap_or(25).clamp(10, 60);
    // The chosen company, or the first one the customer has added a key for.
    let order: Vec<&str> = match b.provider.as_deref() {
        Some(p) => vec![p],
        None => vec!["gemini", "openai", "anthropic"],
    };
    for provider in order {
        if let Some(key) = settings::read_key(&s, org, provider).await? {
            let (system, user) = script_prompt(brief, language, seconds);
            let text = ask_model(provider, &key, &system, &user).await?;
            let text: String = text.chars().take(1500).collect();
            return Ok(Json(json!({ "text": text, "provider": provider })));
        }
    }
    Err(ApiError::BadRequest(
        "Add a Gemini, OpenAI or Claude key in Settings to let AI write the message.".into(),
    ))
}

// ---------- call campaigns ----------

#[derive(Deserialize)]
pub struct CampaignInput {
    name: String,
    /// text | audio
    source: String,
    text: Option<String>,
    /// hi-IN | en-IN
    language: Option<String>,
    clip_id: Option<Uuid>,
    from_number_id: Uuid,
    tag: Option<String>,
    name_fallback: Option<String>,
    /// The sender says these people agreed to calls and are not on the Do Not Disturb list.
    attested: bool,
    window_from: Option<String>,
    window_to: Option<String>,
    concurrency: Option<u32>,
}

pub async fn create(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(b): Json<CampaignInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if b.name.trim().is_empty() {
        return Err(ApiError::BadRequest("Give the campaign a name.".into()));
    }
    if !b.attested {
        return Err(ApiError::BadRequest(
            "Confirm these people agreed to get calls and are not on the Do Not Disturb list."
                .into(),
        ));
    }
    let language = match b.language.as_deref() {
        Some("hi-IN") => "hi-IN",
        _ => "en-IN",
    };
    match b.source.as_str() {
        "text" => {
            let t = b.text.as_deref().unwrap_or("").trim();
            if t.is_empty() || t.chars().count() > 1900 {
                return Err(ApiError::BadRequest(
                    "Write what the call says, in 1,900 characters or fewer.".into(),
                ));
            }
        }
        "audio" => {
            let ok: i64 = sqlx::query_scalar("select count(*) from audio_clips where id = $1 and org_id = $2 and call_key is not null")
                .bind(b.clip_id).bind(org).fetch_one(&s.db.pool).await.map_err(db)?;
            if ok == 0 {
                return Err(ApiError::BadRequest("Pick a recording to play.".into()));
            }
        }
        _ => {
            return Err(ApiError::BadRequest(
                "Choose to speak a message or play a recording.".into(),
            ))
        }
    }
    let from_ok: i64 = sqlx::query_scalar(
        "select count(*) from phone_numbers where id = $1 and org_id = $2 and carrier = 'edesy'",
    )
    .bind(b.from_number_id)
    .bind(org)
    .fetch_one(&s.db.pool)
    .await
    .map_err(db)?;
    if from_ok == 0 {
        return Err(ApiError::BadRequest(
            "Choose the number to call from. Add it first if you have not.".into(),
        ));
    }
    let Some((_, own_key)) = edesy_for(&s, org).await? else {
        return Err(ApiError::BadRequest(ROUTE_ERR.into()));
    };
    let window = Window {
        days: vec![1, 2, 3, 4, 5, 6, 7],
        from: b.window_from.clone().unwrap_or_else(|| "09:00".into()),
        to: b.window_to.clone().unwrap_or_else(|| "21:00".into()),
    };
    if !window.valid() {
        return Err(ApiError::BadRequest(
            "The calling hours need an opening time earlier than the closing time.".into(),
        ));
    }
    let tag = b.tag.as_deref().map(str::trim).filter(|t| !t.is_empty());

    // Who may be called: not opted out, not on Do Not Disturb.
    let people = sqlx::query("select id, phone_e164 from contacts where org_id = $1 and ($2::text is null or $2 = any(tags)) and wa_consent <> 'opted_out' and dnd_status <> 'dnd' order by id")
        .bind(org).bind(tag).fetch_all(&s.db.pool).await.map_err(db)?;
    if people.is_empty() {
        return Err(ApiError::BadRequest("No one to call in that list.".into()));
    }
    let ids: Vec<Uuid> = people.iter().map(|p| p.get("id")).collect();
    let phones: Vec<String> = people.iter().map(|p| p.get("phone_e164")).collect();

    let rate = rate_paise(&s.db.pool).await.map_err(db)?;
    let estimate = if own_key { 0 } else { rate * ids.len() as i64 };
    let id = jinz_core::new_id();
    if !own_key {
        if let jinz_db::credits::HoldResult::Insufficient { available_paise } =
            s.db.place_hold(org, "voice", &id.to_string(), estimate)
                .await?
        {
            return Err(ApiError::BadRequest(format!(
                "Not enough credits. This list needs about ₹{:.0} and you have ₹{:.0}.",
                estimate as f64 / 100.0,
                available_paise.max(0) as f64 / 100.0
            )));
        }
    }
    let content = json!({
        "source": b.source, "text": b.text.as_deref().map(str::trim), "language": language,
        "clip_id": b.clip_id, "from_number_id": b.from_number_id, "tag": tag,
        "name_fallback": b.name_fallback.as_deref().map(str::trim).filter(|t| !t.is_empty()),
        "billing": if own_key { "own_key" } else { "credits" },
    });
    let pacing = json!({ "concurrency": b.concurrency.unwrap_or(3).clamp(1, 10) });
    let mut tx = s.db.pool.begin().await.map_err(db)?;
    sqlx::query("insert into campaigns (id, org_id, name, goal, status, content, pacing, schedule, estimate_paise, created_by) values ($1,$2,$3,'voice_broadcast','running',$4,$5,$6,$7,$8)")
        .bind(id).bind(org).bind(b.name.trim()).bind(&content).bind(&pacing)
        .bind(json!({ "window": window })).bind(estimate).bind(c.sub)
        .execute(&mut *tx).await.map_err(db)?;
    sqlx::query("insert into calls (org_id, carrier, direction, from_e164, to_e164, contact_id, phone_number_id, handled_by, campaign_id, status)
                 select $1, 'edesy', 'outbound', pn.e164, p.phone, p.id, pn.id, 'ivr', $2, 'queued'
                 from unnest($3::uuid[], $4::text[]) as p(id, phone), phone_numbers pn where pn.id = $5")
        .bind(org).bind(id).bind(&ids).bind(&phones).bind(b.from_number_id)
        .execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": id, "people": ids.len(), "estimate_paise": estimate })),
    ))
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let rows = sqlx::query(
        "select c.id, c.name, c.status, c.spent_paise, c.estimate_paise, c.created_at, c.content, c.stats,
           count(k.*) as total,
           count(k.*) filter (where k.status = 'completed') as answered,
           count(k.*) filter (where k.status in ('busy','no_answer')) as missed,
           count(k.*) filter (where k.status in ('failed','canceled')) as failed,
           count(k.*) filter (where k.status in ('queued','ringing','in_progress')) as waiting
         from campaigns c left join calls k on k.campaign_id = c.id
         where c.org_id = $1 and c.goal = 'voice_broadcast' group by c.id order by c.id desc limit 100",
    )
    .bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
        "spent_paise": r.get::<i64, _>("spent_paise"), "estimate_paise": r.get::<i64, _>("estimate_paise"),
        "created_at": r.get::<DateTime<Utc>, _>("created_at"),
        "source": r.get::<Value, _>("content")["source"], "note": r.get::<Value, _>("stats")["note"],
        "total": r.get::<i64, _>("total"), "answered": r.get::<i64, _>("answered"), "missed": r.get::<i64, _>("missed"),
        "failed": r.get::<i64, _>("failed"), "waiting": r.get::<i64, _>("waiting"),
    })).collect();
    Ok(Json(json!({ "campaigns": items })))
}

pub async fn detail(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let r = sqlx::query("select id, name, status, content, schedule, stats, spent_paise, estimate_paise, created_at from campaigns where id = $1 and org_id = $2 and goal = 'voice_broadcast'")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(db)?.ok_or(ApiError::NotFound)?;
    let calls = sqlx::query("select k.id, k.to_e164, k.status, k.duration_sec, k.cost_paise, k.error, k.outcome, k.created_at, k.ended_at, ct.name
                             from calls k left join contacts ct on ct.id = k.contact_id where k.campaign_id = $1
                             order by case k.status when 'in_progress' then 0 when 'ringing' then 1 when 'queued' then 3 else 2 end, k.ended_at desc nulls last, k.created_at limit 300")
        .bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    let counts = sqlx::query(
        "select status, count(*) as n from calls where campaign_id = $1 group by status",
    )
    .bind(id)
    .fetch_all(&s.db.pool)
    .await
    .map_err(db)?;
    let mut by: serde_json::Map<String, Value> = serde_json::Map::new();
    for x in &counts {
        by.insert(x.get::<String, _>("status"), json!(x.get::<i64, _>("n")));
    }
    let content: Value = r.get("content");
    let clip_name: Option<String> = match content["clip_id"]
        .as_str()
        .and_then(|c| c.parse::<Uuid>().ok())
    {
        Some(cid) => sqlx::query_scalar("select name from audio_clips where id = $1")
            .bind(cid)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(db)?,
        None => None,
    };
    Ok(Json(json!({
        "campaign": { "id": r.get::<Uuid, _>("id"), "name": r.get::<String, _>("name"), "status": r.get::<String, _>("status"),
            "source": content["source"], "text": content["text"], "language": content["language"], "clip_name": clip_name,
            "tag": content["tag"], "billing": content["billing"], "window": r.get::<Value, _>("schedule")["window"],
            "note": r.get::<Value, _>("stats")["note"],
            "spent_paise": r.get::<i64, _>("spent_paise"), "estimate_paise": r.get::<i64, _>("estimate_paise"),
            "created_at": r.get::<DateTime<Utc>, _>("created_at") },
        "counts": by,
        "calls": calls.iter().map(|k| json!({
            "id": k.get::<Uuid, _>("id"), "name": k.get::<Option<String>, _>("name"), "to": k.get::<Option<String>, _>("to_e164"),
            "status": k.get::<String, _>("status"), "duration_sec": k.get::<Option<i32>, _>("duration_sec"),
            "cost_paise": k.get::<i64, _>("cost_paise"), "error": k.get::<Option<String>, _>("error"),
            "outcome": k.get::<Option<String>, _>("outcome"), "at": k.get::<Option<DateTime<Utc>>, _>("ended_at").unwrap_or_else(|| k.get::<DateTime<Utc>, _>("created_at")),
        })).collect::<Vec<_>>(),
    })))
}

async fn change(
    s: &AppState,
    org: Uuid,
    id: Uuid,
    from: &[&str],
    to: &str,
) -> Result<bool, ApiError> {
    let n = sqlx::query("update campaigns set status = $3, stats = stats - 'note' where id = $1 and org_id = $2 and goal = 'voice_broadcast' and status = any($4)")
        .bind(id).bind(org).bind(to).bind(from.iter().map(|x| x.to_string()).collect::<Vec<_>>())
        .execute(&s.db.pool).await.map_err(db)?.rows_affected();
    Ok(n > 0)
}

pub async fn pause(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if change(&s, org, id, &["running"], "paused").await? {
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
    if change(&s, org, id, &["paused"], "running").await? {
        Ok(Json(json!({ "status": "running" })))
    } else {
        Err(ApiError::BadRequest(
            "Only a paused campaign can be resumed.".into(),
        ))
    }
}

/// Stop for good. Calls not yet made are cancelled and unused credits go back.
pub async fn stop(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    if !change(&s, org, id, &["running", "paused"], "stopped").await? {
        return Err(ApiError::BadRequest("This campaign is not running.".into()));
    }
    sqlx::query("update calls set status = 'canceled', error = 'Campaign stopped' where campaign_id = $1 and status = 'queued'")
        .bind(id).execute(&s.db.pool).await.map_err(db)?;
    // Calls already ringing finish on their own and the worker settles after them. With none ringing, settle now.
    let live: i64 = sqlx::query_scalar(
        "select count(*) from calls where campaign_id = $1 and status in ('ringing','in_progress')",
    )
    .bind(id)
    .fetch_one(&s.db.pool)
    .await
    .map_err(db)?;
    if live == 0 {
        let billing: Option<String> =
            sqlx::query_scalar("select content->>'billing' from campaigns where id = $1")
                .bind(id)
                .fetch_one(&s.db.pool)
                .await
                .map_err(db)?;
        settle(&s, org, id, billing.as_deref().unwrap_or("credits")).await?;
    }
    Ok(Json(json!({ "status": "stopped" })))
}

// ---------- the worker ----------

/// Charge what the campaign really used and give back the rest of the hold.
async fn settle(s: &AppState, org: Uuid, id: Uuid, billing: &str) -> Result<(), ApiError> {
    let total: i64 = sqlx::query_scalar(
        "select coalesce(sum(cost_paise), 0)::bigint from calls where campaign_id = $1",
    )
    .bind(id)
    .fetch_one(&s.db.pool)
    .await
    .map_err(db)?;
    let mut charged = 0;
    if billing == "credits" {
        let key = id.to_string();
        charged = match s.db.settle_hold(org, "voice", &key, total).await? {
            Some(c) => c,
            None if total > 0 => s.db.debit(org, total, "voice", &key).await?,
            None => 0,
        };
    }
    sqlx::query("update campaigns set spent_paise = $2 where id = $1")
        .bind(id)
        .bind(charged)
        .execute(&s.db.pool)
        .await
        .map_err(db)?;
    Ok(())
}

async fn pause_with(s: &AppState, id: Uuid, note: &str) -> Result<(), ApiError> {
    sqlx::query("update campaigns set status = 'paused', stats = stats || $2 where id = $1 and status = 'running'")
        .bind(id).bind(json!({ "note": note })).execute(&s.db.pool).await.map_err(db)?;
    Ok(())
}

/// What is spoken for one person: {name} and {name:fallback} filled in, odd gaps closed.
fn spoken(text: &str, name: Option<&str>, fallback: Option<&str>, fields: &Value) -> String {
    let mut vars: HashMap<String, String> = HashMap::new();
    if let Value::Object(m) = fields {
        for (k, v) in m {
            if let Some(x) = v.as_str() {
                vars.insert(k.clone(), x.to_string());
            }
        }
    }
    let n = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .or(fallback.filter(|f| !f.is_empty()))
        .unwrap_or("there");
    vars.insert("name".into(), n.to_string());
    jinz_wa::tidy(&jinz_wa::render(text, &vars, &mut rand::thread_rng()))
}

pub async fn tick(s: &AppState, now: DateTime<Utc>) -> Result<(), ApiError> {
    let camps = sqlx::query("select id, org_id, content, schedule, pacing, stats from campaigns where goal = 'voice_broadcast' and status in ('running','paused','stopped') and (status = 'running' or exists (select 1 from calls k where k.campaign_id = campaigns.id and k.status in ('ringing','in_progress')))")
        .fetch_all(&s.db.pool).await.map_err(db)?;
    for camp in camps {
        if let Err(e) = run_campaign(s, now, &camp).await {
            tracing::warn!(error = ?e, "voice campaign tick");
        }
    }
    Ok(())
}

async fn run_campaign(
    s: &AppState,
    now: DateTime<Utc>,
    camp: &sqlx::postgres::PgRow,
) -> Result<(), ApiError> {
    let id: Uuid = camp.get("id");
    let org: Uuid = camp.get("org_id");
    let content: Value = camp.get("content");
    let stats: Value = camp.get("stats");
    let billing = content["billing"].as_str().unwrap_or("credits").to_string();
    let Some((edesy, _)) = edesy_for(s, org).await? else {
        return pause_with(s, id, ROUTE_ERR).await;
    };

    // 1. Ask Edesy how the calls in progress are doing.
    let rate = rate_paise(&s.db.pool).await.map_err(db)?;
    let live = sqlx::query("select id, carrier_call_id, started_at from calls where campaign_id = $1 and status in ('ringing','in_progress') order by started_at limit 40")
        .bind(id).fetch_all(&s.db.pool).await.map_err(db)?;
    for k in &live {
        let (cid, sid, started): (Uuid, Option<String>, Option<DateTime<Utc>>) =
            (k.get("id"), k.get("carrier_call_id"), k.get("started_at"));
        let age = now - started.unwrap_or(now);
        let Some(sid) = sid else {
            // We marked it as started but never got an id back: it may or may not have been dialled. Never redial.
            if age > Duration::minutes(3) {
                sqlx::query("update calls set status = 'failed', ended_at = $2, error = 'We lost track of this call, so it was not tried again.' where id = $1")
                    .bind(cid).bind(now).execute(&s.db.pool).await.map_err(db)?;
            }
            continue;
        };
        match edesy.status(&sid).await {
            Ok(info) if info.is_final() => {
                let st = our_status(&info.status);
                let cost = if st == "completed" && billing == "credits" {
                    i64::from(((info.duration_secs.max(1) + 59) / 60).max(1)) * rate
                } else {
                    0
                };
                let err = (st != "completed")
                    .then(|| info.hangup_cause.clone().unwrap_or_else(|| st.to_string()));
                sqlx::query("update calls set status = $2, duration_sec = $3, cost_paise = $4, outcome = $5, error = $6, ended_at = $7 where id = $1")
                    .bind(cid).bind(st).bind(info.duration_secs).bind(cost).bind(info.outcome).bind(err).bind(now)
                    .execute(&s.db.pool).await.map_err(db)?;
            }
            Ok(info) => {
                let st = our_status(&info.status);
                sqlx::query("update calls set status = $2 where id = $1 and status <> $2")
                    .bind(cid)
                    .bind(st)
                    .execute(&s.db.pool)
                    .await
                    .map_err(db)?;
                if age > Duration::minutes(15) {
                    sqlx::query("update calls set status = 'failed', ended_at = $2, error = 'No result from Edesy after 15 minutes.' where id = $1")
                        .bind(cid).bind(now).execute(&s.db.pool).await.map_err(db)?;
                }
            }
            Err(EdesyError::BadKey) => {
                return pause_with(
                    s,
                    id,
                    "Edesy refused the API key. Check it in Settings, then resume.",
                )
                .await
            }
            Err(_) => {} // try again next round
        }
    }

    let status: String = sqlx::query_scalar("select status from campaigns where id = $1")
        .bind(id)
        .fetch_one(&s.db.pool)
        .await
        .map_err(db)?;

    // 2. Done?
    let (queued, active): (i64, i64) = sqlx::query_as("select count(*) filter (where status = 'queued'), count(*) filter (where status in ('ringing','in_progress')) from calls where campaign_id = $1")
        .bind(id).fetch_one(&s.db.pool).await.map_err(db)?;
    if status == "stopped" {
        if active == 0 {
            settle(s, org, id, &billing).await?;
            sqlx::query("update campaigns set stats = stats || '{\"settled\":true}' where id = $1")
                .bind(id)
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
        }
        return Ok(());
    }
    if status != "running" {
        return Ok(());
    }
    if queued == 0 && active == 0 {
        settle(s, org, id, &billing).await?;
        sqlx::query(
            "update campaigns set status = 'completed' where id = $1 and status = 'running'",
        )
        .bind(id)
        .execute(&s.db.pool)
        .await
        .map_err(db)?;
        return Ok(());
    }

    // 3. Place the next call, inside calling hours and within the allowed number at once.
    let window = Window::parse(&camp.get::<Value, _>("schedule")["window"]);
    if !window.is_open(now) {
        return Ok(());
    }
    let pacing: Value = camp.get("pacing");
    let concurrency = pacing["concurrency"].as_i64().unwrap_or(3).clamp(1, 10);
    if active >= concurrency || queued == 0 {
        return Ok(());
    }
    if let Some(t) = stats["next_call_at"]
        .as_str()
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
    {
        if t.with_timezone(&Utc) > now {
            return Ok(());
        }
    }
    let Some(next) = sqlx::query("select k.id, k.from_e164, k.to_e164, ct.name, ct.fields from calls k left join contacts ct on ct.id = k.contact_id
                                   where k.campaign_id = $1 and k.status = 'queued' and k.carrier_call_id is null order by k.created_at, k.id limit 1")
        .bind(id).fetch_optional(&s.db.pool).await.map_err(db)? else { return Ok(()) };
    let cid: Uuid = next.get("id");
    let (from, to): (String, String) = (next.get("from_e164"), next.get("to_e164"));

    let language = content["language"].as_str().unwrap_or("en-IN").to_string();
    let words;
    let url;
    let src = if content["source"] == "audio" {
        let key: Option<String> = match content["clip_id"]
            .as_str()
            .and_then(|c| c.parse::<Uuid>().ok())
        {
            Some(c) => sqlx::query_scalar("select call_key from audio_clips where id = $1")
                .bind(c)
                .fetch_optional(&s.db.pool)
                .await
                .map_err(db)?
                .flatten(),
            None => None,
        };
        let Some(key) = key else {
            return pause_with(s, id, "The recording for this campaign was deleted.").await;
        };
        url = store()?.sign(&key, 86_400).await?;
        Source::Audio { url: &url }
    } else {
        words = spoken(
            content["text"].as_str().unwrap_or(""),
            next.get::<Option<String>, _>("name").as_deref(),
            content["name_fallback"].as_str(),
            &next
                .get::<Option<Value>, _>("fields")
                .unwrap_or(Value::Null),
        );
        if words.is_empty() {
            sqlx::query("update calls set status = 'failed', ended_at = $2, error = 'Nothing left to say after filling in the details.' where id = $1")
                .bind(cid).bind(now).execute(&s.db.pool).await.map_err(db)?;
            return Ok(());
        }
        Source::Text {
            text: &words,
            language: &language,
        }
    };

    // Mark it started before dialling, so a crash can never lead to a second call to the same person.
    sqlx::query("update calls set status = 'ringing', started_at = $2 where id = $1")
        .bind(cid)
        .bind(now)
        .execute(&s.db.pool)
        .await
        .map_err(db)?;
    let gap = Duration::seconds(3);
    match edesy
        .place(&from, &to, &src, json!({ "jinz_call": cid }))
        .await
    {
        Ok(sid) => {
            sqlx::query("update calls set carrier_call_id = $2 where id = $1")
                .bind(cid)
                .bind(sid)
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
            sqlx::query("update campaigns set stats = stats || $2 where id = $1")
                .bind(id)
                .bind(json!({ "next_call_at": (now + gap).to_rfc3339() }))
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
        }
        Err(EdesyError::NoBalance) => {
            sqlx::query("update calls set status = 'queued', started_at = null where id = $1")
                .bind(cid)
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
            return pause_with(
                s,
                id,
                "Your Edesy wallet is empty. Add money there, then resume.",
            )
            .await;
        }
        Err(EdesyError::BadKey) => {
            sqlx::query("update calls set status = 'queued', started_at = null where id = $1")
                .bind(cid)
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
            return pause_with(
                s,
                id,
                "Edesy refused the API key. Check it in Settings, then resume.",
            )
            .await;
        }
        Err(EdesyError::Busy) | Err(EdesyError::Down(_)) => {
            sqlx::query("update calls set status = 'queued', started_at = null where id = $1")
                .bind(cid)
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
            sqlx::query("update campaigns set stats = stats || $2 where id = $1")
                .bind(id)
                .bind(json!({ "next_call_at": (now + Duration::seconds(20)).to_rfc3339() }))
                .execute(&s.db.pool)
                .await
                .map_err(db)?;
        }
        Err(EdesyError::Rejected(msg)) => {
            sqlx::query(
                "update calls set status = 'failed', ended_at = $2, error = $3 where id = $1",
            )
            .bind(cid)
            .bind(now)
            .bind(&msg)
            .execute(&s.db.pool)
            .await
            .map_err(db)?;
            // The same refusal again and again means something is wrong with our setup, not the people.
            let streak: i64 = sqlx::query_scalar("select count(*) from (select status, carrier_call_id from calls where campaign_id = $1 and status not in ('queued') order by coalesce(ended_at, started_at) desc nulls last limit 5) t where status = 'failed' and carrier_call_id is null")
                .bind(id).fetch_one(&s.db.pool).await.map_err(db)?;
            if streak >= 5 {
                return pause_with(s, id, &format!("Edesy keeps refusing the calls: {msg}")).await;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_real_audio() {
        assert_eq!(audio_kind(b"ID3\x04\x00\x00\x00\x00\x00\x00"), Some("mp3"));
        assert_eq!(audio_kind(&[0xFF, 0xFB, 0x90, 0x00, 0, 0]), Some("mp3"));
        assert_eq!(audio_kind(b"RIFF\x00\x00\x00\x00WAVEfmt "), Some("wav"));
        assert_eq!(audio_kind(b"<html>not audio</html>"), None);
        assert_eq!(audio_kind(b""), None);
    }

    #[test]
    fn cleans_numbers() {
        assert_eq!(clean_e164("80 1234 5678").as_deref(), Some("+918012345678"));
        assert_eq!(
            clean_e164("+91 80123 45678").as_deref(),
            Some("+918012345678")
        );
        assert_eq!(clean_e164("12345"), None);
    }

    #[test]
    fn speaks_with_name_or_fallback() {
        let none = Value::Null;
        assert_eq!(
            spoken("Hello {name}, welcome.", Some("Asha"), None, &none),
            "Hello Asha, welcome."
        );
        assert_eq!(
            spoken("Hello {name}, welcome.", None, Some("friend"), &none),
            "Hello friend, welcome."
        );
        assert_eq!(
            spoken("Hello {name}, welcome.", Some(" "), None, &none),
            "Hello there, welcome."
        );
    }
}
