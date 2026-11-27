//! WhatsApp campaign engine: build the recipient list, reserve credits, send with pacing and
//! daily caps, then charge the real cost. Works with any `Sender`, so tests use a fake.

use chrono::Utc;
use jinz_compliance::{check, Channel, Policy, Recipient};
use jinz_db::credits::HoldResult;
use jinz_db::{Db, DbError, DbResult};
use jinz_wa::{daily_cap, next_delay, render, SendError, Sender, Speed};
use rand::SeedableRng;
use serde_json::Value;
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    Started {
        recipients: i64,
        skipped: i64,
        held_paise: i64,
    },
    NotEnoughCredits {
        needed_paise: i64,
        available_paise: i64,
    },
    NothingToSend,
    NotDraft,
}

pub async fn per_message_paise(db: &Db) -> DbResult<i64> {
    Ok(sqlx::query_scalar(
        "select price_paise from rates where key = 'wa.message' order by effective_from desc limit 1",
    )
    .fetch_optional(&db.pool)
    .await?
    .unwrap_or(10))
}

/// Move a draft to running: pick recipients, skip blocked ones (with a reason), hold credits.
pub async fn launch(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<Launch> {
    let row = sqlx::query("select status, content from campaigns where id = $1 and org_id = $2")
        .bind(campaign)
        .bind(org)
        .fetch_optional(&db.pool)
        .await?
        .ok_or(DbError::NotFound)?;
    if row.get::<String, _>("status") != "draft" {
        return Ok(Launch::NotDraft);
    }
    let content: Value = row.get("content");
    let tag = content.get("tag").and_then(Value::as_str);

    let contacts = sqlx::query(
        "select id, wa_consent, dnd_status from contacts where org_id = $1 and ($2::text is null or $2 = any(tags))",
    )
    .bind(org)
    .bind(tag)
    .fetch_all(&db.pool)
    .await?;

    let policy = Policy::default();
    let now = Utc::now();
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for c in &contacts {
        let consent: String = c.get("wa_consent");
        let dnd: String = c.get("dnd_status");
        let id: Uuid = c.get("id");
        let r = Recipient {
            consent: &consent,
            dnd: &dnd,
        };
        match check(&policy, Channel::WhatsApp, &r, now) {
            None => ok.push(id),
            Some(b) => skipped.push((id, b)),
        }
    }
    if ok.is_empty() {
        return Ok(Launch::NothingToSend);
    }
    let cost = per_message_paise(db).await? * ok.len() as i64;
    match db
        .place_hold(org, "campaign", &campaign.to_string(), cost)
        .await?
    {
        HoldResult::Insufficient { available_paise } => {
            return Ok(Launch::NotEnoughCredits {
                needed_paise: cost,
                available_paise,
            })
        }
        HoldResult::AlreadyHeld | HoldResult::Placed => {}
    }
    let mut tx = db.pool.begin().await?;
    for id in &ok {
        sqlx::query("insert into campaign_recipients (campaign_id, contact_id, org_id) values ($1,$2,$3) on conflict do nothing")
            .bind(campaign).bind(id).bind(org).execute(&mut *tx).await?;
    }
    for (id, b) in &skipped {
        sqlx::query("insert into campaign_recipients (campaign_id, contact_id, org_id, status, last_error) values ($1,$2,$3,'skipped',$4) on conflict do nothing")
            .bind(campaign).bind(id).bind(org).bind(b.reason()).execute(&mut *tx).await?;
    }
    sqlx::query("update campaigns set status = 'running', estimate_paise = $2 where id = $1")
        .bind(campaign)
        .bind(cost)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Launch::Started {
        recipients: ok.len() as i64,
        skipped: skipped.len() as i64,
        held_paise: cost,
    })
}

pub enum Pacing {
    /// No waiting (tests).
    Off,
    /// Sleep a human-like random gap between messages.
    Human(Speed),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RunResult {
    pub sent: u32,
    pub failed: u32,
    pub stopped_by_cap: bool,
    pub finished: bool,
}

/// Send pending messages for a running campaign. Stops when paused, at the daily cap, or when done.
pub async fn run(
    db: &Db,
    org: Uuid,
    campaign: Uuid,
    sender: &impl Sender,
    pacing: Pacing,
) -> DbResult<RunResult> {
    let c = sqlx::query(
        "select status, content, wa_account_ids from campaigns where id = $1 and org_id = $2",
    )
    .bind(campaign)
    .bind(org)
    .fetch_optional(&db.pool)
    .await?
    .ok_or(DbError::NotFound)?;
    let content: Value = c.get("content");
    let body = content
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let accounts: Vec<Uuid> = c.get("wa_account_ids");
    let account = *accounts.first().ok_or(DbError::NotFound)?;
    let a = sqlx::query("select status, speed_preset, daily_cap, coalesce(extract(day from now() - warmup_started_at)::int, 999) as age from wa_accounts where id = $1 and org_id = $2")
        .bind(account).bind(org).fetch_optional(&db.pool).await?.ok_or(DbError::NotFound)?;
    let mut res = RunResult::default();
    if a.get::<String, _>("status") != "connected" {
        return Ok(res);
    }
    let speed = Speed::parse(&a.get::<String, _>("speed_preset"));
    let cap = daily_cap(
        a.get::<i32, _>("daily_cap") as u32,
        a.get::<i32, _>("age") as u32,
    );
    let today = jinz_core::time::ist_day_of(Utc::now());
    let mut rng = rand::rngs::StdRng::from_entropy();

    loop {
        let status: String = sqlx::query_scalar("select status from campaigns where id = $1")
            .bind(campaign)
            .fetch_one(&db.pool)
            .await?;
        if status != "running" {
            return Ok(res);
        }
        let sent_today: i32 = sqlx::query_scalar("select coalesce((select sent from wa_daily_counters where wa_account_id = $1 and day = $2), 0)")
            .bind(account).bind(today).fetch_one(&db.pool).await?;
        if sent_today as u32 >= cap {
            res.stopped_by_cap = true;
            return Ok(res);
        }
        let next = sqlx::query("select r.contact_id, c.name, c.phone_e164, c.fields from campaign_recipients r join contacts c on c.id = r.contact_id where r.campaign_id = $1 and r.status = 'pending' order by c.id limit 1")
            .bind(campaign).fetch_optional(&db.pool).await?;
        let Some(next) = next else { break };
        let contact: Uuid = next.get("contact_id");
        let phone: String = next.get("phone_e164");
        let mut vars: HashMap<String, String> = HashMap::new();
        if let Some(n) = next.get::<Option<String>, _>("name") {
            vars.insert("name".into(), n);
        }
        if let Value::Object(m) = next.get::<Value, _>("fields") {
            for (k, v) in m {
                if let Some(s) = v.as_str() {
                    vars.insert(k, s.to_string());
                }
            }
        }
        let text = render(&body, &vars, &mut rng);
        let outcome = sender.send_text(&phone, &text).await;
        let (status, err, wa_id) = match &outcome {
            Ok(id) => ("sent", None, Some(id.clone())),
            Err(SendError::NotOnWhatsApp) => ("failed", Some("Not on WhatsApp".to_string()), None),
            Err(e) => ("failed", Some(e.to_string()), None),
        };
        let mut tx = db.pool.begin().await?;
        let conv: Uuid = sqlx::query_scalar("insert into conversations (org_id, contact_id, wa_account_id, last_message_at) values ($1,$2,$3,now()) on conflict (wa_account_id, contact_id) do update set last_message_at = now() returning id")
            .bind(org).bind(contact).bind(account).fetch_one(&mut *tx).await?;
        let msg: Uuid = sqlx::query_scalar("insert into messages (org_id, conversation_id, direction, wa_message_id, kind, body, status, error, campaign_id, sent_by) values ($1,$2,'out',$3,'text',$4,$5,$6,$7,'campaign') returning id")
            .bind(org).bind(conv).bind(wa_id).bind(&text).bind(if status == "sent" { "sent" } else { "failed" }).bind(&err).bind(campaign)
            .fetch_one(&mut *tx).await?;
        sqlx::query("update campaign_recipients set status = $3, last_error = $4, message_id = $5, attempt = attempt + 1, updated_at = now() where campaign_id = $1 and contact_id = $2")
            .bind(campaign).bind(contact).bind(status).bind(&err).bind(msg).execute(&mut *tx).await?;
        sqlx::query("insert into wa_daily_counters (wa_account_id, day, sent, failed) values ($1,$2,$3,$4) on conflict (wa_account_id, day) do update set sent = wa_daily_counters.sent + $3, failed = wa_daily_counters.failed + $4")
            .bind(account).bind(today).bind((status == "sent") as i32).bind((status == "failed") as i32)
            .execute(&mut *tx).await?;
        tx.commit().await?;
        if status == "sent" {
            res.sent += 1;
            let remaining: i64 = sqlx::query_scalar("select count(*) from campaign_recipients where campaign_id = $1 and status = 'pending'")
                .bind(campaign)
                .fetch_one(&db.pool)
                .await?;
            // Only wait between messages. After the last one the campaign should finish at once.
            if remaining > 0 && matches!(pacing, Pacing::Human(_)) {
                tokio::time::sleep(next_delay(speed, res.sent, &mut rng)).await;
            }
        } else {
            res.failed += 1;
        }
    }
    finish(db, org, campaign).await?;
    res.finished = true;
    Ok(res)
}

/// Close a campaign: charge only for messages actually sent, free the rest of the hold.
async fn finish(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<()> {
    let sent: i64 = sqlx::query_scalar(
        "select count(*) from campaign_recipients where campaign_id = $1 and status = 'sent'",
    )
    .bind(campaign)
    .fetch_one(&db.pool)
    .await?;
    let cost = per_message_paise(db).await? * sent;
    db.settle_hold(org, "campaign", &campaign.to_string(), cost)
        .await?;
    sqlx::query("update campaigns set status = 'completed', spent_paise = $2 where id = $1")
        .bind(campaign)
        .bind(cost)
        .execute(&db.pool)
        .await?;
    Ok(())
}

/// Stop a running or paused campaign early and give back unused credits.
pub async fn stop(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<bool> {
    let n = sqlx::query("update campaigns set status = 'stopped' where id = $1 and org_id = $2 and status in ('running','paused')")
        .bind(campaign).bind(org).execute(&db.pool).await?.rows_affected();
    if n == 0 {
        return Ok(false);
    }
    let sent: i64 = sqlx::query_scalar(
        "select count(*) from campaign_recipients where campaign_id = $1 and status = 'sent'",
    )
    .bind(campaign)
    .fetch_one(&db.pool)
    .await?;
    let cost = per_message_paise(db).await? * sent;
    db.settle_hold(org, "campaign", &campaign.to_string(), cost)
        .await?;
    sqlx::query("update campaigns set spent_paise = $2 where id = $1")
        .bind(campaign)
        .bind(cost)
        .execute(&db.pool)
        .await?;
    Ok(true)
}
