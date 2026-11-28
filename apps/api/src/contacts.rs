use crate::state::{AppState, AuthUser};
use crate::ApiError;
use axum::{
    extract::{Path, Query, State},
    Json,
};
use jinz_auth::Permission;
use jinz_core::E164;
use jinz_db::contacts::ImportRow;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use uuid::Uuid;

const MAX_IMPORT_ROWS: usize = 50_000;

#[derive(Deserialize)]
pub struct ImportBody {
    /// The CSV text. First row is the header.
    csv: String,
    /// Set only when the marketer confirms these people agreed to WhatsApp messages.
    #[serde(default)]
    wa_opted_in: bool,
    #[serde(default)]
    tag: Option<String>,
}

/// "Phone (required)", "tags (optional, use ; between tags)" and "phone*" all mean the plain column name.
fn clean_header(h: &str) -> String {
    let base = h.split('(').next().unwrap_or(h);
    base.trim().trim_end_matches('*').trim().to_lowercase()
}

fn header_kind(h: &str) -> &'static str {
    match clean_header(h).as_str() {
        "name" | "full name" | "full_name" => "name",
        "phone" | "mobile" | "phone number" | "phone_number" | "number" | "whatsapp" => "phone",
        "email" | "email id" | "e-mail" => "email",
        "tags" | "tag" => "tags",
        _ => "field",
    }
}

pub async fn import(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Json(body): Json<ImportBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(body.csv.as_bytes());
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|_| ApiError::BadRequest("We could not read that file as a CSV.".into()))?
        .iter()
        .map(|h| h.to_string())
        .collect();
    let kinds: Vec<&str> = headers.iter().map(|h| header_kind(h)).collect();
    if !kinds.contains(&"phone") {
        return Err(ApiError::BadRequest(
            "We could not find a phone column. Name one column \"phone\" or \"mobile\".".into(),
        ));
    }
    let extra_tag = body
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(String::from);

    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let (mut invalid, mut duplicates) = (Vec::new(), 0usize);
    for (i, rec) in rdr.records().enumerate() {
        let line = i + 2;
        let Ok(rec) = rec else {
            invalid.push(json!({ "row": line, "reason": "Could not read this row" }));
            continue;
        };
        if rows.len() >= MAX_IMPORT_ROWS {
            return Err(ApiError::BadRequest(format!(
                "That file has more than {MAX_IMPORT_ROWS} rows. Please split it."
            )));
        }
        let (mut name, mut phone, mut email) = (None, None, None);
        let mut tags: Vec<String> = extra_tag.iter().cloned().collect();
        let mut fields = Map::new();
        for (n, (kind, val)) in kinds.iter().zip(rec.iter()).enumerate() {
            let val = val.trim();
            if val.is_empty() {
                continue;
            }
            match *kind {
                "name" => name = Some(val.to_string()),
                "phone" => phone = Some(val.to_string()),
                "email" => email = Some(val.to_string()),
                "tags" => tags.extend(
                    val.split([',', ';'])
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty()),
                ),
                _ => {
                    fields.insert(clean_header(&headers[n]), Value::String(val.to_string()));
                }
            }
        }
        let Some(phone) = phone else {
            invalid.push(json!({ "row": line, "reason": "No phone number" }));
            continue;
        };
        let Ok(e164) = E164::parse_india(&phone) else {
            invalid.push(json!({ "row": line, "reason": "Not a valid Indian mobile number" }));
            continue;
        };
        if !seen.insert(e164.as_str().to_string()) {
            duplicates += 1;
            continue;
        }
        rows.push(ImportRow {
            name,
            phone_e164: e164.as_str().to_string(),
            email,
            tags,
            fields: Value::Object(fields),
        });
    }
    let consent = if body.wa_opted_in {
        "opted_in"
    } else {
        "unknown"
    };
    let counts =
        s.db.import_contacts(org, c.sub, &rows, consent, "csv")
            .await?;
    Ok(Json(json!({
        "created": counts.created,
        "updated": counts.updated,
        "duplicates_in_file": duplicates,
        "invalid": invalid,
    })))
}

#[derive(Deserialize)]
pub struct ListQuery {
    q: Option<String>,
    tag: Option<String>,
    after: Option<Uuid>,
    limit: Option<i64>,
}

pub async fn list(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let contacts =
        s.db.list_contacts(org, q.q.as_deref(), q.tag.as_deref(), q.after, limit)
            .await?;
    let next = if contacts.len() as i64 == limit {
        contacts.last().map(|c| c.id)
    } else {
        None
    };
    Ok(Json(json!({ "contacts": contacts, "next": next })))
}

#[derive(Deserialize)]
pub struct ConsentBody {
    channel: String,
    value: String,
}

pub async fn set_consent(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, contact)): Path<(Uuid, Uuid)>,
    Json(b): Json<ConsentBody>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    if !["wa", "call"].contains(&b.channel.as_str())
        || !["unknown", "opted_in", "opted_out"].contains(&b.value.as_str())
    {
        return Err(ApiError::BadRequest("Unknown consent choice.".into()));
    }
    s.db.set_consent(org, contact, c.sub, &b.channel, &b.value)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn delete(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, contact)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::ManageMarketing).await?;
    s.db.delete_contact(org, contact).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn balance(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path(org): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::View).await?;
    Ok(Json(json!(s.db.balance(org).await?)))
}

#[derive(Deserialize)]
pub struct Edit {
    name: Option<String>,
    email: Option<String>,
    tags: Option<Vec<String>>,
}

pub async fn update(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
    Json(b): Json<Edit>,
) -> Result<Json<Value>, ApiError> {
    s.authorize(org, c.sub, Permission::Work).await?;
    let clean = |o: &Option<String>| {
        o.as_deref()
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(String::from)
    };
    let (name, email) = (clean(&b.name), clean(&b.email));
    if name.as_deref().is_some_and(|n| n.chars().count() > 120) {
        return Err(ApiError::BadRequest("That name is too long.".into()));
    }
    if email
        .as_deref()
        .is_some_and(|e| !e.contains('@') || e.len() > 200)
    {
        return Err(ApiError::BadRequest(
            "That email does not look right.".into(),
        ));
    }
    let mut tags: Vec<String> = Vec::new();
    for t in b.tags.unwrap_or_default() {
        let t = t.trim().to_string();
        if !t.is_empty() && t.chars().count() <= 40 && !tags.contains(&t) {
            tags.push(t);
        }
    }
    if tags.len() > 20 {
        return Err(ApiError::BadRequest("Use up to 20 tags.".into()));
    }
    let before: Vec<String> =
        sqlx::query_scalar("select tags from contacts where id = $1 and org_id = $2")
            .bind(id)
            .bind(org)
            .fetch_optional(&s.db.pool)
            .await
            .map_err(jinz_db::DbError::from)?
            .unwrap_or_default();
    let n = sqlx::query("update contacts set name = $3, email = $4, tags = $5, updated_at = now() where id = $1 and org_id = $2")
        .bind(id).bind(org).bind(name).bind(email).bind(&tags)
        .execute(&s.db.pool).await.map_err(jinz_db::DbError::from)?.rows_affected();
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    let added: Vec<String> = tags
        .iter()
        .filter(|t| !before.contains(t))
        .cloned()
        .collect();
    crate::flow::on_tags_added(&s.db, org, id, &added).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Everything about one person: details, chats, messages, notes and campaigns they were part of.
pub async fn detail(
    State(s): State<AppState>,
    AuthUser(c): AuthUser,
    Path((org, id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    use sqlx::Row;
    s.authorize(org, c.sub, Permission::View).await?;
    let db = |e: sqlx::Error| ApiError::from(jinz_db::DbError::from(e));
    let r = sqlx::query("select id, name, phone_e164, email, tags, fields, wa_consent, call_consent, source, created_at from contacts where id = $1 and org_id = $2")
        .bind(id).bind(org).fetch_optional(&s.db.pool).await.map_err(db)?.ok_or(ApiError::NotFound)?;
    let contact = json!({
        "id": r.get::<Uuid, _>("id"), "name": r.get::<Option<String>, _>("name"), "phone_e164": r.get::<String, _>("phone_e164"),
        "email": r.get::<Option<String>, _>("email"), "tags": r.get::<Vec<String>, _>("tags"), "fields": r.get::<Value, _>("fields"),
        "wa_consent": r.get::<String, _>("wa_consent"), "source": r.get::<Option<String>, _>("source"),
        "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
    });
    let conv = sqlx::query("select cv.id, coalesce(a.display_name, 'WhatsApp') as account from conversations cv join wa_accounts a on a.id = cv.wa_account_id where cv.contact_id = $1 and cv.org_id = $2")
        .bind(id).bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let conversations: Vec<Value> = conv
        .iter()
        .map(|x| json!({ "id": x.get::<Uuid, _>("id"), "account": x.get::<String, _>("account") }))
        .collect();
    let msgs = sqlx::query("select m.direction, m.body, m.status, m.sent_by, m.created_at, ca.name as campaign from messages m join conversations cv on cv.id = m.conversation_id left join campaigns ca on ca.id = m.campaign_id where cv.contact_id = $1 and m.org_id = $2 order by m.created_at desc limit 30")
        .bind(id).bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let messages: Vec<Value> = msgs.iter().map(|x| json!({ "direction": x.get::<String, _>("direction"), "body": x.get::<Option<String>, _>("body"), "status": x.get::<String, _>("status"), "sent_by": x.get::<String, _>("sent_by"), "campaign": x.get::<Option<String>, _>("campaign"), "at": x.get::<chrono::DateTime<chrono::Utc>, _>("created_at") })).collect();
    let camps = sqlx::query("select ca.id, ca.name, r.status, r.last_error from campaign_recipients r join campaigns ca on ca.id = r.campaign_id where r.contact_id = $1 and r.org_id = $2 order by r.updated_at desc limit 20")
        .bind(id).bind(org).fetch_all(&s.db.pool).await.map_err(db)?;
    let campaigns: Vec<Value> = camps.iter().map(|x| json!({ "id": x.get::<Uuid, _>("id"), "name": x.get::<String, _>("name"), "status": x.get::<String, _>("status"), "error": x.get::<Option<String>, _>("last_error") })).collect();
    Ok(Json(
        json!({ "contact": contact, "conversations": conversations, "messages": messages, "campaigns": campaigns }),
    ))
}
