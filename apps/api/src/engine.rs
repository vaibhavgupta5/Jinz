//! WhatsApp campaign engine.
//!
//! `launch` builds the recipient list and reserves credits. `tick` is called every couple of seconds
//! by the WhatsApp service: it sends at most one message per running campaign, then writes when the
//! next one is due. Nothing waits in memory, so a restart loses nothing. Every send is claimed in an
//! attempt row first, so a retry can never send the same message twice.

use chrono::{DateTime, Duration, Utc};
use jinz_compliance::{check, Channel, Policy, Recipient};
use jinz_db::credits::HoldResult;
use jinz_db::{Db, DbError, DbResult};
use jinz_wa::plan::{
    classify, next_gap, pick_account, retry_at, Candidate, Distribution, ErrorKind, Pacing,
    PacingState, RetryPolicy, Window,
};
use jinz_wa::{daily_cap, render, tidy, SendError};
use rand::SeedableRng;
use serde_json::{json, Value};
use sqlx::Row;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    Started {
        recipients: i64,
        skipped: i64,
        held_paise: i64,
        scheduled: bool,
    },
    NotEnoughCredits {
        needed_paise: i64,
        available_paise: i64,
    },
    NothingToSend,
    NotDraft,
}

pub async fn per_message_paise(db: &Db) -> DbResult<i64> {
    Ok(sqlx::query_scalar("select price_paise from rates where key = 'wa.message' order by effective_from desc limit 1")
        .fetch_optional(&db.pool)
        .await?
        .unwrap_or(10))
}

pub fn pacing_of(v: &Value) -> Pacing {
    serde_json::from_value::<Pacing>(v.clone())
        .unwrap_or_default()
        .validated()
}

pub fn retry_of(v: &Value) -> RetryPolicy {
    serde_json::from_value::<RetryPolicy>(v.clone())
        .unwrap_or_default()
        .validated()
}

fn variants_of(content: &Value) -> Vec<(String, String)> {
    content["variants"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    Some((
                        v["key"].as_str()?.to_string(),
                        v["body"].as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn start_at(schedule: &Value) -> Option<DateTime<Utc>> {
    schedule["start_at"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
}

/// Move a draft to running (or scheduled): pick recipients, skip blocked ones with a reason, assign
/// A/B variants, and reserve credits for everyone who may be sent to.
pub async fn launch(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<Launch> {
    let row = sqlx::query(
        "select status, content, schedule from campaigns where id = $1 and org_id = $2",
    )
    .bind(campaign)
    .bind(org)
    .fetch_optional(&db.pool)
    .await?
    .ok_or(DbError::NotFound)?;
    if row.get::<String, _>("status") != "draft" {
        return Ok(Launch::NotDraft);
    }
    let content: Value = row.get("content");
    let schedule: Value = row.get("schedule");
    let tag = content.get("tag").and_then(Value::as_str);
    let ids: Option<Vec<Uuid>> = content["contact_ids"].as_array().map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()))
            .collect()
    });

    let contacts = sqlx::query(
        "select id, wa_consent, dnd_status from contacts where org_id = $1
           and ($2::text is null or $2 = any(tags)) and ($3::uuid[] is null or id = any($3)) order by id",
    )
    .bind(org).bind(tag).bind(ids).fetch_all(&db.pool).await?;

    let policy = Policy::default();
    let now = Utc::now();
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for c in &contacts {
        let (consent, dnd): (String, String) = (c.get("wa_consent"), c.get("dnd_status"));
        let id: Uuid = c.get("id");
        match check(
            &policy,
            Channel::WhatsApp,
            &Recipient {
                consent: &consent,
                dnd: &dnd,
            },
            now,
        ) {
            None => ok.push(id),
            Some(b) => skipped.push((id, b)),
        }
    }
    if ok.is_empty() {
        return Ok(Launch::NothingToSend);
    }
    let cost = per_message_paise(db).await? * ok.len() as i64;
    if let HoldResult::Insufficient { available_paise } = db
        .place_hold(org, "campaign", &campaign.to_string(), cost)
        .await?
    {
        return Ok(Launch::NotEnoughCredits {
            needed_paise: cost,
            available_paise,
        });
    }

    // A/B: a stable variant per person; in "test" mode only a slice goes out now.
    let variants = variants_of(&content);
    let mut order = ok.clone();
    order.sort_by_key(|u| u.as_u128().wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let test_n = if content["ab"]["mode"] == "test" && variants.len() > 1 {
        let pct = content["ab"]["test_percent"]
            .as_u64()
            .unwrap_or(20)
            .clamp(5, 50) as usize;
        Some(
            (order.len() * pct)
                .div_ceil(100)
                .max(variants.len())
                .min(order.len()),
        )
    } else {
        None
    };

    let mut tx = db.pool.begin().await?;
    for (i, id) in order.iter().enumerate() {
        let variant = if variants.is_empty() {
            None
        } else {
            Some(variants[i % variants.len()].0.clone())
        };
        let held = test_n.is_some_and(|n| i >= n);
        let variant = if held { None } else { variant };
        sqlx::query("insert into campaign_recipients (campaign_id, contact_id, org_id, status, variant) values ($1,$2,$3,$4,$5) on conflict do nothing")
            .bind(campaign).bind(id).bind(org).bind(if held { "held" } else { "pending" }).bind(variant)
            .execute(&mut *tx).await?;
    }
    for (id, b) in &skipped {
        sqlx::query("insert into campaign_recipients (campaign_id, contact_id, org_id, status, last_error) values ($1,$2,$3,'skipped',$4) on conflict do nothing")
            .bind(campaign).bind(id).bind(org).bind(b.reason()).execute(&mut *tx).await?;
    }
    let scheduled = start_at(&schedule).is_some_and(|t| t > now);
    sqlx::query("update campaigns set status = $2, estimate_paise = $3 where id = $1")
        .bind(campaign)
        .bind(if scheduled { "scheduled" } else { "running" })
        .bind(cost)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Launch::Started {
        recipients: ok.len() as i64,
        skipped: skipped.len() as i64,
        held_paise: cost,
        scheduled,
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TickReport {
    pub sent: u32,
    pub failed: u32,
    pub retry_scheduled: u32,
    pub finished: u32,
}

/// Anything still "sending" after two minutes died mid-send. We cannot know if it went out, so it is
/// marked uncertain and never retried on its own.
pub async fn recover_uncertain(db: &Db, now: DateTime<Utc>) -> DbResult<u64> {
    let stale = now - Duration::minutes(2);
    let rows = sqlx::query("update campaign_recipient_attempts set status = 'uncertain', finished_at = $1 where status = 'sending' and started_at < $2 returning campaign_id, contact_id")
        .bind(now).bind(stale).fetch_all(&db.pool).await?;
    for r in &rows {
        sqlx::query("update campaign_recipients set status = 'uncertain', error_kind = 'uncertain', last_error = 'May have been sent: the service stopped while sending' where campaign_id = $1 and contact_id = $2 and status = 'sending'")
            .bind(r.get::<Uuid, _>("campaign_id")).bind(r.get::<Uuid, _>("contact_id")).execute(&db.pool).await?;
    }
    Ok(rows.len() as u64)
}

pub async fn activate_scheduled(db: &Db, now: DateTime<Utc>) -> DbResult<u64> {
    Ok(sqlx::query("update campaigns set status = 'running' where status = 'scheduled' and (schedule->>'start_at')::timestamptz <= $1")
        .bind(now).execute(&db.pool).await?.rows_affected())
}

/// One pass over every running campaign. `send(account, phone, text)` sends through that number.
pub async fn tick<F, Fut>(db: &Db, now: DateTime<Utc>, send: &F) -> DbResult<TickReport>
where
    F: Fn(Uuid, String, String) -> Fut,
    Fut: Future<Output = Result<String, SendError>>,
{
    recover_uncertain(db, now).await?;
    activate_scheduled(db, now).await?;
    let mut report = TickReport::default();
    let running = sqlx::query(
        "select id, org_id from campaigns where status = 'running' order by created_at",
    )
    .fetch_all(&db.pool)
    .await?;
    for c in running {
        step(db, c.get("org_id"), c.get("id"), now, send, &mut report).await?;
    }
    Ok(report)
}

async fn step<F, Fut>(
    db: &Db,
    org: Uuid,
    id: Uuid,
    now: DateTime<Utc>,
    send: &F,
    report: &mut TickReport,
) -> DbResult<()>
where
    F: Fn(Uuid, String, String) -> Fut,
    Fut: Future<Output = Result<String, SendError>>,
{
    let c = sqlx::query("select content, pacing, retry, schedule, wa_account_ids, stats from campaigns where id = $1")
        .bind(id).fetch_one(&db.pool).await?;
    let (content, schedule, stats): (Value, Value, Value) =
        (c.get("content"), c.get("schedule"), c.get("stats"));
    let window = Window::parse(&schedule["window"]);
    if !window.is_open(now) {
        return Ok(());
    }
    if let Some(t) = stats["next_send_at"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
    {
        if t.with_timezone(&Utc) > now {
            return Ok(());
        }
    }
    let pacing = pacing_of(&c.get::<Value, _>("pacing"));
    let retry = retry_of(&c.get::<Value, _>("retry"));
    let selected: Vec<Uuid> = c.get("wa_account_ids");
    let mut rng = rand::rngs::StdRng::from_entropy();

    // Claim the next due person.
    let mut tx = db.pool.begin().await?;
    let next = sqlx::query(
        "select r.contact_id, r.attempt as attempts, r.variant, ct.name, ct.phone_e164, ct.fields, ct.wa_consent
           from campaign_recipients r join contacts ct on ct.id = r.contact_id
          where r.campaign_id = $1 and r.status = 'pending' and (r.next_attempt_at is null or r.next_attempt_at <= $2)
          order by r.next_attempt_at nulls first, r.contact_id limit 1 for update of r skip locked",
    )
    .bind(id).bind(now).fetch_optional(&mut *tx).await?;
    let Some(next) = next else {
        tx.commit().await?;
        return maybe_finish(db, org, id, report).await;
    };
    let contact: Uuid = next.get("contact_id");
    let tries: i32 = next.get("attempts");
    let phone: String = next.get("phone_e164");

    if next.get::<String, _>("wa_consent") == "opted_out" {
        sqlx::query("update campaign_recipients set status = 'skipped', last_error = 'They asked not to be messaged', updated_at = now() where campaign_id = $1 and contact_id = $2")
            .bind(id).bind(contact).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(());
    }

    // Which number sends this one.
    let today = jinz_core::time::ist_day_of(now);
    let accts = sqlx::query(
        "select a.id, a.health_score, a.daily_cap,
                coalesce(extract(day from $2::timestamptz - a.warmup_started_at)::int, 999) as age,
                coalesce((select w.sent from wa_daily_counters w where w.wa_account_id = a.id and w.day = $3), 0) as sent_today
           from wa_accounts a where a.id = any($1) and a.status = 'connected'",
    )
    .bind(&selected).bind(now).bind(today).fetch_all(&mut *tx).await?;
    let usual: HashSet<Uuid> =
        sqlx::query_scalar("select wa_account_id from conversations where contact_id = $1")
            .bind(contact)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let mut cands: Vec<Candidate> = accts
        .iter()
        .map(|a| {
            let cap = daily_cap(
                a.get::<i32, _>("daily_cap") as u32,
                a.get::<i32, _>("age").max(0) as u32,
            );
            let aid: Uuid = a.get("id");
            Candidate {
                id: aid,
                remaining_today: cap.saturating_sub(a.get::<i32, _>("sent_today") as u32),
                health: a.get("health_score"),
                is_usual: usual.contains(&aid),
            }
        })
        .collect();
    cands.sort_by_key(|c| selected.iter().position(|s| *s == c.id));
    let dist = Distribution::parse(content["distribution"].as_str().unwrap_or("even"));
    let Some(account) = pick_account(dist, &cands) else {
        tx.rollback().await?;
        return Ok(()); // none connected, none with room today, or none healthy: wait
    };

    let attempt_no = tries + 1;
    sqlx::query("update campaign_recipients set status = 'sending', account_id = $3, updated_at = now() where campaign_id = $1 and contact_id = $2")
        .bind(id).bind(contact).bind(account).execute(&mut *tx).await?;
    sqlx::query("insert into campaign_recipient_attempts (org_id, campaign_id, contact_id, attempt_no, account_id) values ($1,$2,$3,$4,$5)")
        .bind(org).bind(id).bind(contact).bind(attempt_no).bind(account).execute(&mut *tx).await?;
    tx.commit().await?;

    // Build the text for this person.
    let variants = variants_of(&content);
    let body = next
        .get::<Option<String>, _>("variant")
        .and_then(|k| {
            variants
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, b)| b.clone())
        })
        .or_else(|| content["body"].as_str().map(String::from))
        .unwrap_or_default();
    let mut vars: HashMap<String, String> = HashMap::new();
    match next
        .get::<Option<String>, _>("name")
        .filter(|n| !n.trim().is_empty())
    {
        Some(n) => {
            vars.insert("name".into(), n);
        }
        None => {
            // No saved name: use the campaign's fallback, or "there".
            if body.contains("{name}") {
                let f = content["name_fallback"]
                    .as_str()
                    .map(str::trim)
                    .filter(|f| !f.is_empty())
                    .unwrap_or("there");
                vars.insert("name".into(), f.to_string());
            }
        }
    }
    if let Value::Object(m) = next.get::<Value, _>("fields") {
        for (k, v) in m {
            if let Some(s) = v.as_str() {
                vars.insert(k, s.to_string());
            }
        }
    }
    let text = tidy(&render(&body, &vars, &mut rng));

    // Never send an empty message because every value was missing.
    let result = if text.is_empty() {
        Err(SendError::Other(
            "invalid message: nothing left after filling in the details".into(),
        ))
    } else {
        send(account, phone, text.clone()).await
    };
    let kind = result.as_ref().err().map(classify);

    if kind == Some(ErrorKind::Account) {
        // Our number is the problem, so this does not count as a try for the person.
        sqlx::query("delete from campaign_recipient_attempts where campaign_id = $1 and contact_id = $2 and attempt_no = $3").bind(id).bind(contact).bind(attempt_no).execute(&db.pool).await?;
        sqlx::query("update campaign_recipients set status = 'pending', updated_at = now() where campaign_id = $1 and contact_id = $2").bind(id).bind(contact).execute(&db.pool).await?;
        sqlx::query("update campaigns set stats = stats || $2 where id = $1")
            .bind(id)
            .bind(json!({ "next_send_at": (now + Duration::seconds(30)).to_rfc3339() }))
            .execute(&db.pool)
            .await?;
        return Ok(());
    }

    let mut tx = db.pool.begin().await?;
    match &result {
        Ok(wa_id) => {
            let conv: Uuid = sqlx::query_scalar("insert into conversations (org_id, contact_id, wa_account_id, last_message_at) values ($1,$2,$3,$4) on conflict (wa_account_id, contact_id) do update set last_message_at = $4 returning id")
                .bind(org).bind(contact).bind(account).bind(now).fetch_one(&mut *tx).await?;
            let msg: Uuid = sqlx::query_scalar("insert into messages (org_id, conversation_id, direction, wa_message_id, kind, body, status, campaign_id, sent_by) values ($1,$2,'out',$3,'text',$4,'sent',$5,'campaign') returning id")
                .bind(org).bind(conv).bind(wa_id).bind(&text).bind(id).fetch_one(&mut *tx).await?;
            sqlx::query("update campaign_recipients set status = 'sent', attempt = $3, message_id = $4, last_error = null, error_kind = null, next_attempt_at = null, updated_at = $5 where campaign_id = $1 and contact_id = $2")
                .bind(id).bind(contact).bind(attempt_no).bind(msg).bind(now).execute(&mut *tx).await?;
            sqlx::query("update campaign_recipient_attempts set status = 'sent', wa_message_id = $4, finished_at = $5 where campaign_id = $1 and contact_id = $2 and attempt_no = $3")
                .bind(id).bind(contact).bind(attempt_no).bind(wa_id).bind(now).execute(&mut *tx).await?;
            report.sent += 1;
        }
        Err(e) => {
            let kind = kind.unwrap_or(ErrorKind::Unknown);
            let msg = match e {
                SendError::NotOnWhatsApp => "Not on WhatsApp".to_string(),
                other => other.to_string(),
            };
            let again = retry_at(&retry, kind, attempt_no as u32, now, &mut rng);
            if let Some(at) = again {
                // Retry only inside the sending window.
                let at = if window.is_open(at) {
                    at
                } else {
                    window.next_open(at).unwrap_or(at)
                };
                sqlx::query("update campaign_recipients set status = 'pending', attempt = $3, last_error = $4, error_kind = $5, next_attempt_at = $6, updated_at = $7 where campaign_id = $1 and contact_id = $2")
                    .bind(id).bind(contact).bind(attempt_no).bind(&msg).bind(kind.as_str()).bind(at).bind(now).execute(&mut *tx).await?;
                report.retry_scheduled += 1;
            } else {
                sqlx::query("update campaign_recipients set status = 'failed', attempt = $3, last_error = $4, error_kind = $5, next_attempt_at = null, updated_at = $6 where campaign_id = $1 and contact_id = $2")
                    .bind(id).bind(contact).bind(attempt_no).bind(&msg).bind(kind.as_str()).bind(now).execute(&mut *tx).await?;
                report.failed += 1;
            }
            sqlx::query("update campaign_recipient_attempts set status = 'failed', error = $4, error_kind = $5, finished_at = $6 where campaign_id = $1 and contact_id = $2 and attempt_no = $3")
                .bind(id).bind(contact).bind(attempt_no).bind(&msg).bind(kind.as_str()).bind(now).execute(&mut *tx).await?;
        }
    }
    sqlx::query("insert into wa_daily_counters (wa_account_id, day, sent, failed) values ($1,$2,$3,$4) on conflict (wa_account_id, day) do update set sent = wa_daily_counters.sent + $3, failed = wa_daily_counters.failed + $4")
        .bind(account).bind(today).bind(result.is_ok() as i32).bind(result.is_err() as i32).execute(&mut *tx).await?;
    // Health: how many of this number's last 20 tries failed for reasons that are not the person's fault.
    sqlx::query(
        "update wa_accounts set health_score = (
            select case when count(*) < 10 then 100
                        else greatest(0, 100 - (100 * count(*) filter (where status = 'failed' and error_kind in ('transient','unknown')) / count(*))::int) end
              from (select status, error_kind from campaign_recipient_attempts where account_id = $1 and status in ('sent','failed') order by started_at desc limit 20) t)
          where id = $1",
    ).bind(account).execute(&mut *tx).await?;

    // When is the next one due?
    if result.is_ok() {
        let total: i64 = sqlx::query_scalar("select count(*) from campaign_recipients where campaign_id = $1 and status <> 'skipped'").bind(id).fetch_one(&mut *tx).await?;
        let mut st: PacingState =
            serde_json::from_value(stats["pacing"].clone()).unwrap_or_default();
        let gap = next_gap(&pacing, &mut st, total as u32, &mut rng);
        sqlx::query("update campaigns set stats = stats || $2 where id = $1")
            .bind(id)
            .bind(json!({ "next_send_at": (now + gap).to_rfc3339(), "pacing": st }))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Nothing is due. If nothing is waiting either, the campaign is done (or waiting for a winner).
async fn maybe_finish(db: &Db, org: Uuid, id: Uuid, report: &mut TickReport) -> DbResult<()> {
    let open: i64 = sqlx::query_scalar("select count(*) from campaign_recipients where campaign_id = $1 and status in ('pending','sending')").bind(id).fetch_one(&db.pool).await?;
    if open > 0 {
        return Ok(());
    }
    let held: i64 = sqlx::query_scalar(
        "select count(*) from campaign_recipients where campaign_id = $1 and status = 'held'",
    )
    .bind(id)
    .fetch_one(&db.pool)
    .await?;
    if held > 0 {
        sqlx::query("update campaigns set status = 'paused', stats = stats || '{\"awaiting_winner\": true}'::jsonb where id = $1").bind(id).execute(&db.pool).await?;
        return Ok(());
    }
    settle(db, org, id).await?;
    sqlx::query("update campaigns set status = 'completed' where id = $1 and status = 'running'")
        .bind(id)
        .execute(&db.pool)
        .await?;
    report.finished += 1;
    Ok(())
}

/// Charge for what was actually sent: the first time from the hold, later (after a retry) directly.
pub async fn settle(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<()> {
    let sent: i64 = sqlx::query_scalar(
        "select count(*) from campaign_recipients where campaign_id = $1 and status = 'sent'",
    )
    .bind(campaign)
    .fetch_one(&db.pool)
    .await?;
    let spent: i64 = sqlx::query_scalar("select spent_paise from campaigns where id = $1")
        .bind(campaign)
        .fetch_one(&db.pool)
        .await?;
    let total = per_message_paise(db).await? * sent;
    let delta = (total - spent).max(0);
    let key = campaign.to_string();
    let charged = match db.settle_hold(org, "campaign", &key, delta).await? {
        Some(c) => c,
        None if delta > 0 => db.debit(org, delta, "campaign", &key).await?,
        None => 0,
    };
    sqlx::query("update campaigns set spent_paise = spent_paise + $2 where id = $1")
        .bind(campaign)
        .bind(charged)
        .execute(&db.pool)
        .await?;
    Ok(())
}

/// Stop for good and give back unused credits.
pub async fn stop(db: &Db, org: Uuid, campaign: Uuid) -> DbResult<bool> {
    let n = sqlx::query("update campaigns set status = 'stopped' where id = $1 and org_id = $2 and status in ('running','paused','scheduled')")
        .bind(campaign).bind(org).execute(&db.pool).await?.rows_affected();
    if n == 0 {
        return Ok(false);
    }
    settle(db, org, campaign).await?;
    Ok(true)
}

#[derive(Debug, PartialEq, Eq)]
pub enum RetryOutcome {
    Queued(i64),
    NotEnoughCredits {
        needed_paise: i64,
        available_paise: i64,
    },
    Nothing,
}

/// Put failed people back in line. `kinds` picks which failures: "transient", "unknown", "uncertain".
pub async fn retry_failed(
    db: &Db,
    org: Uuid,
    campaign: Uuid,
    kinds: &[String],
) -> DbResult<RetryOutcome> {
    let st: String =
        sqlx::query_scalar("select status from campaigns where id = $1 and org_id = $2")
            .bind(campaign)
            .bind(org)
            .fetch_optional(&db.pool)
            .await?
            .ok_or(DbError::NotFound)?;
    if !["completed", "running", "paused", "failed"].contains(&st.as_str()) {
        return Ok(RetryOutcome::Nothing);
    }
    let kinds: Vec<String> = kinds
        .iter()
        .filter(|k| ["transient", "unknown", "uncertain"].contains(&k.as_str()))
        .cloned()
        .collect();
    let n: i64 = sqlx::query_scalar("select count(*) from campaign_recipients where campaign_id = $1 and status in ('failed','uncertain') and error_kind = any($2)")
        .bind(campaign).bind(&kinds).fetch_one(&db.pool).await?;
    if n == 0 {
        return Ok(RetryOutcome::Nothing);
    }
    let needed = per_message_paise(db).await? * n;
    let available = db.balance(org).await?.available_paise;
    if available < needed {
        return Ok(RetryOutcome::NotEnoughCredits {
            needed_paise: needed,
            available_paise: available,
        });
    }
    sqlx::query("update campaign_recipients set status = 'pending', next_attempt_at = null, last_error = null, updated_at = now() where campaign_id = $1 and status in ('failed','uncertain') and error_kind = any($2)")
        .bind(campaign).bind(&kinds).execute(&db.pool).await?;
    sqlx::query("update campaigns set status = 'running' where id = $1 and status in ('completed','failed')").bind(campaign).execute(&db.pool).await?;
    Ok(RetryOutcome::Queued(n))
}

/// A/B "test then send winner": release everyone who was held and send them the chosen variant.
pub async fn send_winner(
    db: &Db,
    org: Uuid,
    campaign: Uuid,
    variant: &str,
) -> DbResult<Option<i64>> {
    let row = sqlx::query("select content, stats from campaigns where id = $1 and org_id = $2")
        .bind(campaign)
        .bind(org)
        .fetch_optional(&db.pool)
        .await?
        .ok_or(DbError::NotFound)?;
    let (content, stats): (Value, Value) = (row.get("content"), row.get("stats"));
    if stats["awaiting_winner"] != true || !variants_of(&content).iter().any(|(k, _)| k == variant)
    {
        return Ok(None);
    }
    let n = sqlx::query("update campaign_recipients set status = 'pending', variant = $2, updated_at = now() where campaign_id = $1 and status = 'held'")
        .bind(campaign).bind(variant).execute(&db.pool).await?.rows_affected() as i64;
    sqlx::query("update campaigns set status = 'running', stats = stats || '{\"awaiting_winner\": false}'::jsonb where id = $1").bind(campaign).execute(&db.pool).await?;
    Ok(Some(n))
}

/// Copy a campaign as a new draft. `mode`: same | failed | not_sent | no_reply.
pub async fn clone_campaign(
    db: &Db,
    org: Uuid,
    campaign: Uuid,
    user: Uuid,
    mode: &str,
) -> DbResult<Uuid> {
    let row = sqlx::query("select name, content, pacing, retry, schedule, wa_account_ids from campaigns where id = $1 and org_id = $2")
        .bind(campaign).bind(org).fetch_optional(&db.pool).await?.ok_or(DbError::NotFound)?;
    let mut content: Value = row.get("content");
    let sql = match mode {
        "failed" => "select contact_id from campaign_recipients where campaign_id = $1 and status in ('failed','uncertain')",
        "not_sent" => "select contact_id from campaign_recipients where campaign_id = $1 and status in ('pending','held','failed','uncertain','skipped')",
        "no_reply" => "select r.contact_id from campaign_recipients r where r.campaign_id = $1 and r.status = 'sent' and not exists (
                         select 1 from messages m join conversations cv on cv.id = m.conversation_id
                          where cv.contact_id = r.contact_id and m.direction = 'in' and m.created_at > r.updated_at)",
        _ => "",
    };
    if !sql.is_empty() {
        let ids: Vec<Uuid> = sqlx::query_scalar(sql)
            .bind(campaign)
            .fetch_all(&db.pool)
            .await?;
        content["contact_ids"] = json!(ids);
    } else if let Some(o) = content.as_object_mut() {
        o.remove("contact_ids");
    }
    let mut schedule: Value = row.get("schedule");
    if let Some(o) = schedule.as_object_mut() {
        o.remove("start_at");
    }
    let id = jinz_core::new_id();
    sqlx::query("insert into campaigns (id, org_id, name, goal, wa_account_ids, content, pacing, retry, schedule, parent_campaign_id, created_by) values ($1,$2,$3,'wa_broadcast',$4,$5,$6,$7,$8,$9,$10)")
        .bind(id).bind(org).bind(format!("{} (copy)", row.get::<String, _>("name"))).bind(row.get::<Vec<Uuid>, _>("wa_account_ids"))
        .bind(content).bind(row.get::<Value, _>("pacing")).bind(row.get::<Value, _>("retry")).bind(schedule).bind(campaign).bind(user)
        .execute(&db.pool).await?;
    Ok(id)
}
