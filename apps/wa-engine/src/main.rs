//! WhatsApp connection service. One linked-device session per WhatsApp number.
//!
//! - Pairs numbers by QR when the API asks (`connect_requested_at`) and writes the QR to the database.
//! - Receives messages: saves them, handles STOP, starts automations.
//! - Sends queued replies and automation messages, and runs campaigns with human-like pacing.
//!
//! Sessions are stored as SQLite files in WA_DATA_DIR (a Docker volume). See docs/DECISIONS.md.

use jinz_api::automation;
use jinz_api::{engine, flow};
use jinz_db::Db;
use jinz_wa::{SendError, Sender};
use rand::Rng;
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{info, warn};
use uuid::Uuid;
use whatsapp_rust::prelude::*;
use whatsapp_rust::Jid;

type Registry = Arc<Mutex<HashMap<Uuid, Arc<Client>>>>;

/// Sends through one linked WhatsApp number.
struct WaSender(Arc<Client>);

impl Sender for WaSender {
    async fn send_text(&self, to_e164: &str, body: &str) -> Result<String, SendError> {
        let jid = Jid::pn(to_e164.trim_start_matches('+').to_string());
        match self
            .0
            .contacts()
            .is_on_whatsapp(std::slice::from_ref(&jid))
            .await
        {
            Ok(found) => {
                if found.first().is_some_and(|r| !r.is_registered) {
                    return Err(SendError::NotOnWhatsApp);
                }
            }
            Err(e) => return Err(SendError::Other(e.to_string())),
        }
        self.0
            .send_message(&jid, wa::Message::text(body))
            .await
            .map(|r| r.message_id)
            .map_err(|e| SendError::Other(e.to_string()))
    }
}

struct Ctx {
    db: Db,
    registry: Registry,
    /// Earliest time each number may send its next automated message.
    next_auto: Mutex<HashMap<Uuid, std::time::Instant>>,
    data_dir: PathBuf,
}

fn session_file(ctx: &Ctx, id: Uuid) -> PathBuf {
    ctx.data_dir.join(format!("{id}.db"))
}

#[tokio::main]
async fn main() {
    // The WhatsApp library logs every history sync at info level, so it is kept at warn unless ENGINE_LOG says otherwise.
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("ENGINE_LOG").unwrap_or_else(|_| "info,whatsapp_rust=warn".into()),
        )
        .init();
    let url = std::env::var("DATABASE_URL").expect("missing DATABASE_URL");
    let data_dir =
        PathBuf::from(std::env::var("WA_DATA_DIR").unwrap_or_else(|_| "./wa-data".into()));
    std::fs::create_dir_all(&data_dir).expect("create WA_DATA_DIR");
    let ctx = Arc::new(Ctx {
        db: Db::connect(&url).await.expect("connect to database"),
        registry: Arc::new(Mutex::new(HashMap::new())),
        next_auto: Mutex::new(HashMap::new()),
        data_dir,
    });
    info!("wa-engine started");
    loop {
        if let Err(e) = sync_accounts(&ctx).await {
            warn!(error = %e, "sync accounts");
        }
        if let Err(e) = dispatch_queued(&ctx).await {
            warn!(error = %e, "send queued messages");
        }
        if let Err(e) = automation::run_due(&ctx.db, chrono::Utc::now()).await {
            warn!(error = ?e, "automations");
        }
        match flow::tick(&ctx.db, chrono::Utc::now()).await {
            Ok(r) if r.enrolled + u64::from(r.steps) + u64::from(r.finished) > 0 => info!(
                enrolled = r.enrolled,
                steps = r.steps,
                finished = r.finished,
                "flows"
            ),
            Ok(_) => {}
            Err(e) => warn!(error = ?e, "flows"),
        }
        // One step for every running campaign: pacing, retries, numbers, schedules and costs live in the engine.
        let send = |account: Uuid, phone: String, text: String| {
            let client = ctx.registry.lock().unwrap().get(&account).cloned();
            async move {
                match client {
                    Some(c) => WaSender(c).send_text(&phone, &text).await,
                    None => Err(SendError::NotConnected),
                }
            }
        };
        match engine::tick(&ctx.db, chrono::Utc::now(), &send).await {
            Ok(r) if r.sent + r.failed + r.retry_scheduled + r.finished > 0 => {
                info!(
                    sent = r.sent,
                    failed = r.failed,
                    retry = r.retry_scheduled,
                    finished = r.finished,
                    "campaign tick"
                );
            }
            Ok(_) => {}
            Err(e) => warn!(error = ?e, "campaigns"),
        }
        let _ = sqlx::query("insert into engine_heartbeat (id, beat_at) values (1, now()) on conflict (id) do update set beat_at = now()")
            .execute(&ctx.db.pool)
            .await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Start sessions that should be running; handle logout requests.
async fn sync_accounts(ctx: &Arc<Ctx>) -> Result<(), sqlx::Error> {
    let rows = sqlx::query(
        "select id, org_id, status,
                (connect_requested_at > now() - interval '10 minutes') as connect_wanted,
                logout_requested_at is not null as logout_wanted
         from wa_accounts",
    )
    .fetch_all(&ctx.db.pool)
    .await?;
    for r in rows {
        let id: Uuid = r.get("id");
        let org: Uuid = r.get("org_id");
        let status: String = r.get("status");
        let running = ctx.registry.lock().unwrap().contains_key(&id);
        if r.get::<bool, _>("logout_wanted") {
            logout(ctx, id, running).await;
            continue;
        }
        let resume = matches!(status.as_str(), "connected" | "reconnecting")
            && session_file(ctx, id).exists();
        let pairing = r.get::<Option<bool>, _>("connect_wanted").unwrap_or(false);
        if !running && (resume || pairing) {
            if let Err(e) = start(ctx, id, org).await {
                warn!(account = %id, error = %e, "could not start session");
            }
        }
    }
    Ok(())
}

async fn logout(ctx: &Arc<Ctx>, id: Uuid, running: bool) {
    let client = ctx.registry.lock().unwrap().remove(&id);
    if let (true, Some(c)) = (running, client) {
        c.logout().await;
    }
    let _ = std::fs::remove_file(session_file(ctx, id));
    let _ = sqlx::query(
        "update wa_accounts set status = 'logged_out', qr_code = null, qr_expires_at = null, logout_requested_at = null, connect_requested_at = null where id = $1",
    )
    .bind(id)
    .execute(&ctx.db.pool)
    .await;
    info!(account = %id, "logged out");
}

async fn start(ctx: &Arc<Ctx>, id: Uuid, org: Uuid) -> Result<(), Box<dyn std::error::Error>> {
    let path = session_file(ctx, id);
    let store = SqliteStore::new(path.to_str().ok_or("bad path")?).await?;
    let (db_qr, db_conn, db_out, db_msg) = (
        ctx.db.clone(),
        ctx.db.clone(),
        ctx.db.clone(),
        ctx.db.clone(),
    );
    let bot = Bot::builder()
        .with_backend(store)
        .on_qr_code(move |code, timeout| {
            let db = db_qr.clone();
            async move {
                let _ = sqlx::query("update wa_accounts set qr_code = $2, qr_expires_at = now() + make_interval(secs => $3), status = 'pending_qr' where id = $1")
                    .bind(id)
                    .bind(code)
                    .bind(timeout.as_secs() as f64)
                    .execute(&db.pool)
                    .await;
            }
        })
        .on_connected(move |client| {
            let db = db_conn.clone();
            async move {
                let phone = client.pn().map(|j| format!("+{}", j.user));
                let _ = sqlx::query("update wa_accounts set status = 'connected', phone_e164 = coalesce($2, phone_e164), qr_code = null, qr_expires_at = null, connect_requested_at = null, warmup_started_at = coalesce(warmup_started_at, now()), last_seen_at = now() where id = $1")
                    .bind(id)
                    .bind(phone)
                    .execute(&db.pool)
                    .await;
                info!(account = %id, "connected");
            }
        })
        .on_logged_out(move |_| {
            let db = db_out.clone();
            async move {
                let _ = sqlx::query("update wa_accounts set status = 'logged_out' where id = $1").bind(id).execute(&db.pool).await;
                warn!(account = %id, "logged out from the phone");
            }
        })
        .on_message(move |m| {
            let db = db_msg.clone();
            async move { inbound(db, org, id, m).await }
        })
        .build()
        .await?;
    let handle = bot.spawn();
    ctx.registry.lock().unwrap().insert(id, handle.client());
    let ctx2 = ctx.clone();
    tokio::spawn(async move {
        handle.await;
        ctx2.registry.lock().unwrap().remove(&id);
        let _ = sqlx::query(
            "update wa_accounts set status = 'reconnecting' where id = $1 and status = 'connected'",
        )
        .bind(id)
        .execute(&ctx2.db.pool)
        .await;
        warn!(account = %id, "session ended");
    });
    info!(account = %id, "session started");
    Ok(())
}

/// A message arrived. Save it, honour STOP, start automations.
async fn inbound(db: Db, org: Uuid, account: Uuid, ctx: MessageContext) {
    let src = &ctx.info.source;
    if src.is_from_me || src.is_group {
        return;
    }
    // WhatsApp sometimes identifies people by an internal id; the phone number is then in sender_alt.
    let phone_jid = if src.sender.is_pn() {
        Some(&src.sender)
    } else {
        src.sender_alt.as_ref().filter(|j| j.is_pn())
    };
    let Some(jid) = phone_jid else {
        warn!("message from a sender without a phone number; skipped");
        return;
    };
    let phone = format!("+{}", jid.user);
    let text = ctx
        .message
        .text_content()
        .map(str::to_string)
        .unwrap_or_else(|| "[Media message]".into());
    match db.accepts_inbound(org, account, &phone).await {
        Ok(true) => {}
        Ok(false) => return,
        Err(e) => {
            warn!(error = ?e, "check inbox scope");
            return;
        }
    }
    match db
        .ingest_inbound(org, account, &phone, &text, &ctx.info.id.to_string())
        .await
    {
        Ok(ing) => {
            if let Err(e) = automation::on_inbound(&db, org, &ing, &text).await {
                warn!(error = ?e, "start automations");
            }
            if let Err(e) = flow::on_inbound(&db, org, account, &ing, &text).await {
                warn!(error = ?e, "start flows");
            }
        }
        Err(e) => warn!(error = ?e, "save inbound message"),
    }
}

/// Send replies and automation messages that are waiting.
async fn dispatch_queued(ctx: &Arc<Ctx>) -> Result<(), sqlx::Error> {
    let rows = sqlx::query(
        "select m.id, m.body, m.sent_by, c.phone_e164, c.wa_consent, cv.wa_account_id
         from messages m join conversations cv on cv.id = m.conversation_id join contacts c on c.id = cv.contact_id
         where m.direction = 'out' and m.status = 'queued' order by m.created_at limit 50",
    )
    .fetch_all(&ctx.db.pool)
    .await?;
    for r in rows {
        let id: Uuid = r.get("id");
        let account: Uuid = r.get("wa_account_id");
        let client = ctx.registry.lock().unwrap().get(&account).cloned();
        let Some(client) = client else { continue };
        // Replies typed by a person go at once. Automated messages (automations and flows) are spaced out per number,
        // so enrolling a big list can never send a burst.
        if r.get::<String, _>("sent_by") != "user" {
            let ready = ctx
                .next_auto
                .lock()
                .unwrap()
                .get(&account)
                .is_none_or(|t| *t <= std::time::Instant::now());
            if !ready {
                continue;
            }
            let gap = rand::thread_rng().gen_range(10..=25);
            ctx.next_auto.lock().unwrap().insert(
                account,
                std::time::Instant::now() + Duration::from_secs(gap),
            );
        }
        let result = if r.get::<String, _>("wa_consent") == "opted_out" {
            Err(SendError::Other(
                "This person asked not to be messaged".into(),
            ))
        } else {
            WaSender(client)
                .send_text(
                    &r.get::<String, _>("phone_e164"),
                    &r.get::<String, _>("body"),
                )
                .await
        };
        let (status, wa_id, err) = match result {
            Ok(w) => ("sent", Some(w), None),
            Err(e) => ("failed", None, Some(e.to_string())),
        };
        sqlx::query(
            "update messages set status = $2, wa_message_id = $3, error = $4 where id = $1",
        )
        .bind(id)
        .bind(status)
        .bind(wa_id)
        .bind(err)
        .execute(&ctx.db.pool)
        .await?;
    }
    Ok(())
}
