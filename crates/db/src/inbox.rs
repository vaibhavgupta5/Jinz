use crate::{Db, DbError, DbResult};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct ConversationRow {
    pub id: Uuid,
    pub contact_id: Uuid,
    pub contact_name: Option<String>,
    pub phone_e164: String,
    pub status: String,
    pub assignee_id: Option<Uuid>,
    pub unread_count: i32,
    pub last_message_at: Option<DateTime<Utc>>,
    pub preview: Option<String>,
    pub wa_consent: String,
    pub account_name: Option<String>,
    pub contact_source: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageRow {
    pub id: Uuid,
    pub direction: String,
    pub body: Option<String>,
    pub status: String,
    pub sent_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ingested {
    pub conversation_id: Uuid,
    pub contact_id: Uuid,
    pub new_contact: bool,
    pub opted_out: bool,
}

/// Words that mean "stop messaging me". Matched on the whole trimmed message, case-insensitive.
const OPT_OUT: [&str; 8] = [
    "stop",
    "unsubscribe",
    "cancel",
    "optout",
    "opt out",
    "band karo",
    "रोकें",
    "बंद",
];

pub fn is_opt_out(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    OPT_OUT.iter().any(|w| t == *w)
}

impl Db {
    /// Should this incoming chat go to Inbox? With the number set to "known", only people we have already
    /// messaged (campaign, automation, flow or a reply) count; strangers and personal chats are skipped.
    pub async fn accepts_inbound(
        &self,
        org: Uuid,
        wa_account: Uuid,
        from_e164: &str,
    ) -> DbResult<bool> {
        let scope: Option<String> =
            sqlx::query_scalar("select inbox_scope from wa_accounts where id = $1")
                .bind(wa_account)
                .fetch_optional(&self.pool)
                .await?;
        if scope.as_deref() == Some("all") {
            return Ok(true);
        }
        let known: Option<i32> = sqlx::query_scalar(
            "select 1 from contacts c where c.org_id = $1 and c.phone_e164 = $2
               and exists (select 1 from conversations cv join messages m on m.conversation_id = cv.id
                           where cv.contact_id = c.id and m.direction = 'out')",
        )
        .bind(org)
        .bind(from_e164)
        .fetch_optional(&self.pool)
        .await?;
        Ok(known.is_some())
    }

    /// Called by the WhatsApp engine for every incoming message.
    pub async fn ingest_inbound(
        &self,
        org: Uuid,
        wa_account: Uuid,
        from_e164: &str,
        body: &str,
        wa_message_id: &str,
    ) -> DbResult<Ingested> {
        let mut tx = self.pool.begin().await?;
        let c = sqlx::query("insert into contacts (org_id, phone_e164, source, last_activity_at) values ($1,$2,'whatsapp',now())
                             on conflict (org_id, phone_e164) do update set last_activity_at = now()
                             returning id, (xmax = 0) as inserted")
            .bind(org).bind(from_e164).fetch_one(&mut *tx).await?;
        let contact: Uuid = c.get("id");
        let conv: Uuid = sqlx::query_scalar("insert into conversations (org_id, contact_id, wa_account_id, last_message_at, unread_count, status)
                values ($1,$2,$3,now(),1,'open')
                on conflict (wa_account_id, contact_id) do update set last_message_at = now(), unread_count = conversations.unread_count + 1, status = 'open'
                returning id")
            .bind(org).bind(contact).bind(wa_account).fetch_one(&mut *tx).await?;
        sqlx::query("insert into messages (org_id, conversation_id, direction, wa_message_id, kind, body, status) values ($1,$2,'in',$3,'text',$4,'delivered')")
            .bind(org).bind(conv).bind(wa_message_id).bind(body).execute(&mut *tx).await?;
        let opted_out = is_opt_out(body);
        if opted_out {
            sqlx::query("update contacts set wa_consent = 'opted_out' where id = $1")
                .bind(contact)
                .execute(&mut *tx)
                .await?;
            sqlx::query("insert into audit_log (org_id, action, target_type, target_id, meta) values ($1,'contact.opt_out','contact',$2,'{\"via\":\"keyword\"}')")
                .bind(org).bind(contact.to_string()).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(Ingested {
            conversation_id: conv,
            contact_id: contact,
            new_contact: c.get("inserted"),
            opted_out,
        })
    }

    pub async fn list_conversations(
        &self,
        org: Uuid,
        status: &str,
        limit: i64,
    ) -> DbResult<Vec<ConversationRow>> {
        let rows = sqlx::query("select cv.id, cv.contact_id, c.name, c.phone_e164, c.wa_consent, a.display_name as account_name, c.source as contact_source, c.tags, cv.status, cv.assignee_id, cv.unread_count, cv.last_message_at,
                (select body from messages m where m.conversation_id = cv.id order by m.created_at desc limit 1) as preview
              from conversations cv join contacts c on c.id = cv.contact_id join wa_accounts a on a.id = cv.wa_account_id
              where cv.org_id = $1 and cv.status = $2
                and (a.inbox_scope = 'all' or exists (select 1 from messages mo where mo.conversation_id = cv.id and mo.direction = 'out'))
              order by cv.last_message_at desc nulls last limit $3")
            .bind(org).bind(status).bind(limit.clamp(1, 200)).fetch_all(&self.pool).await?;
        Ok(rows
            .iter()
            .map(|r| ConversationRow {
                id: r.get("id"),
                contact_id: r.get("contact_id"),
                contact_name: r.get("name"),
                phone_e164: r.get("phone_e164"),
                status: r.get("status"),
                assignee_id: r.get("assignee_id"),
                unread_count: r.get("unread_count"),
                last_message_at: r.get("last_message_at"),
                wa_consent: r.get("wa_consent"),
                account_name: r.get("account_name"),
                contact_source: r.get("contact_source"),
                tags: r.get("tags"),
                preview: r.get("preview"),
            })
            .collect())
    }

    pub async fn conversation_messages(&self, org: Uuid, conv: Uuid) -> DbResult<Vec<MessageRow>> {
        let own: Option<i32> =
            sqlx::query_scalar("select 1 from conversations where id = $1 and org_id = $2")
                .bind(conv)
                .bind(org)
                .fetch_optional(&self.pool)
                .await?;
        own.ok_or(DbError::NotFound)?;
        let rows = sqlx::query("select id, direction, body, status, sent_by, created_at from messages where conversation_id = $1 order by created_at asc limit 500")
            .bind(conv).fetch_all(&self.pool).await?;
        Ok(rows
            .iter()
            .map(|r| MessageRow {
                id: r.get("id"),
                direction: r.get("direction"),
                body: r.get("body"),
                status: r.get("status"),
                sent_by: r.get("sent_by"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn mark_read(&self, org: Uuid, conv: Uuid) -> DbResult<()> {
        sqlx::query("update conversations set unread_count = 0 where id = $1 and org_id = $2")
            .bind(conv)
            .bind(org)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Queue a reply. The WhatsApp engine picks up 'queued' messages and sends them.
    /// Refuses when the person opted out.
    pub async fn queue_reply(&self, org: Uuid, conv: Uuid, body: &str) -> DbResult<Uuid> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("select c.wa_consent from conversations cv join contacts c on c.id = cv.contact_id where cv.id = $1 and cv.org_id = $2")
            .bind(conv).bind(org).fetch_optional(&mut *tx).await?.ok_or(DbError::NotFound)?;
        if row.get::<String, _>("wa_consent") == "opted_out" {
            return Err(DbError::Conflict);
        }
        let id: Uuid = sqlx::query_scalar("insert into messages (org_id, conversation_id, direction, kind, body, status, sent_by) values ($1,$2,'out','text',$3,'queued','user') returning id")
            .bind(org).bind(conv).bind(body).fetch_one(&mut *tx).await?;
        sqlx::query("update conversations set last_message_at = now() where id = $1")
            .bind(conv)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn update_conversation(
        &self,
        org: Uuid,
        conv: Uuid,
        status: Option<&str>,
        assignee: Option<Option<Uuid>>,
    ) -> DbResult<()> {
        let mut tx = self.pool.begin().await?;
        if let Some(s) = status {
            sqlx::query("update conversations set status = $3 where id = $1 and org_id = $2")
                .bind(conv)
                .bind(org)
                .bind(s)
                .execute(&mut *tx)
                .await?;
        }
        if let Some(a) = assignee {
            sqlx::query("update conversations set assignee_id = $3 where id = $1 and org_id = $2")
                .bind(conv)
                .bind(org)
                .bind(a)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
