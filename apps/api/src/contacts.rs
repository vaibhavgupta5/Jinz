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

fn header_kind(h: &str) -> &'static str {
    match h.trim().to_lowercase().as_str() {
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
                    fields.insert(
                        headers[n].trim().to_string(),
                        Value::String(val.to_string()),
                    );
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
