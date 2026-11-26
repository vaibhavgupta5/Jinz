use crate::{Db, DbResult};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct Contact {
    pub id: Uuid,
    pub name: Option<String>,
    pub phone_e164: String,
    pub email: Option<String>,
    pub tags: Vec<String>,
    pub fields: Value,
    pub wa_consent: String,
    pub call_consent: String,
    pub created_at: DateTime<Utc>,
}

/// One cleaned row ready to save.
pub struct ImportRow {
    pub name: Option<String>,
    pub phone_e164: String,
    pub email: Option<String>,
    pub tags: Vec<String>,
    pub fields: Value,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct ImportCounts {
    pub created: usize,
    pub updated: usize,
}

const COLS: &str =
    "id, name, phone_e164, email, tags, fields, wa_consent, call_consent, created_at";

fn contact_from(r: &sqlx::postgres::PgRow) -> Contact {
    Contact {
        id: r.get("id"),
        name: r.get("name"),
        phone_e164: r.get("phone_e164"),
        email: r.get("email"),
        tags: r.get("tags"),
        fields: r.get("fields"),
        wa_consent: r.get("wa_consent"),
        call_consent: r.get("call_consent"),
        created_at: r.get("created_at"),
    }
}

impl Db {
    /// Insert or update by phone. Existing contacts keep their consent; tags are merged.
    /// `consent` is only applied to contacts that are new or still "unknown".
    pub async fn import_contacts(
        &self,
        org: Uuid,
        actor: Uuid,
        rows: &[ImportRow],
        wa_consent: &str,
        source: &str,
    ) -> DbResult<ImportCounts> {
        let mut tx = self.pool.begin().await?;
        let mut counts = ImportCounts::default();
        for r in rows {
            let row = sqlx::query(
                "insert into contacts (org_id, name, phone_e164, email, tags, fields, wa_consent, source)
                 values ($1, $2, $3, $4, $5, $6, $7, $8)
                 on conflict (org_id, phone_e164) do update set
                   name = coalesce(excluded.name, contacts.name),
                   email = coalesce(excluded.email, contacts.email),
                   tags = (select coalesce(array_agg(distinct t), '{}') from unnest(contacts.tags || excluded.tags) t),
                   fields = contacts.fields || excluded.fields,
                   wa_consent = case when contacts.wa_consent = 'unknown' then excluded.wa_consent else contacts.wa_consent end,
                   updated_at = now()
                 returning (xmax = 0) as inserted",
            )
            .bind(org)
            .bind(&r.name)
            .bind(&r.phone_e164)
            .bind(&r.email)
            .bind(&r.tags)
            .bind(&r.fields)
            .bind(wa_consent)
            .bind(source)
            .fetch_one(&mut *tx)
            .await?;
            if row.get::<bool, _>("inserted") {
                counts.created += 1;
            } else {
                counts.updated += 1;
            }
        }
        sqlx::query("insert into audit_log (org_id, actor_id, action, meta) values ($1, $2, 'contacts.imported', $3)")
            .bind(org)
            .bind(actor)
            .bind(serde_json::json!({ "created": counts.created, "updated": counts.updated, "source": source }))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(counts)
    }

    /// Newest first. `after` is the id of the last row of the previous page. UUIDv7 ids sort by time.
    pub async fn list_contacts(
        &self,
        org: Uuid,
        search: Option<&str>,
        tag: Option<&str>,
        after: Option<Uuid>,
        limit: i64,
    ) -> DbResult<Vec<Contact>> {
        let like = search.map(|s| format!("%{}%", s.replace(['%', '_'], "")));
        let rows = sqlx::query(&format!(
            "select {COLS} from contacts where org_id = $1
               and ($2::text is null or name ilike $2 or phone_e164 like $2 or email ilike $2)
               and ($3::text is null or $3 = any(tags))
               and ($4::uuid is null or id < $4)
             order by id desc limit $5"
        ))
        .bind(org)
        .bind(like)
        .bind(tag)
        .bind(after)
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(contact_from).collect())
    }

    pub async fn set_consent(
        &self,
        org: Uuid,
        contact: Uuid,
        actor: Uuid,
        channel: &str,
        value: &str,
    ) -> DbResult<()> {
        let col = match channel {
            "wa" => "wa_consent",
            "call" => "call_consent",
            _ => return Err(crate::DbError::NotFound),
        };
        let mut tx = self.pool.begin().await?;
        let n = sqlx::query(&format!(
            "update contacts set {col} = $3, updated_at = now() where org_id = $1 and id = $2"
        ))
        .bind(org)
        .bind(contact)
        .bind(value)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(crate::DbError::NotFound);
        }
        sqlx::query("insert into audit_log (org_id, actor_id, action, target_type, target_id, meta) values ($1, $2, 'contact.consent', 'contact', $3, $4)")
            .bind(org)
            .bind(actor)
            .bind(contact.to_string())
            .bind(serde_json::json!({ "channel": channel, "value": value }))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_contact(&self, org: Uuid, contact: Uuid) -> DbResult<()> {
        let n = sqlx::query("delete from contacts where org_id = $1 and id = $2")
            .bind(org)
            .bind(contact)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            Err(crate::DbError::NotFound)
        } else {
            Ok(())
        }
    }
}
