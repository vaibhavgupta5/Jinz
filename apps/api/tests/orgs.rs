//! Runs the API against a real Postgres. Needs the jinz-pg container (`make db-test` starts it)
//! or TEST_DATABASE_URL pointing at any Postgres superuser connection.

use axum::{body::Body, http::Request, Router};
use http_body_util::BodyExt;
use jinz_api::{app, AppState};
use jinz_auth::JwtVerifier;
use jinz_db::Db;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, Executor};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

const SECRET: &[u8] = b"test-secret-test-secret-test-secret";
const MIGRATIONS: [&str; 13] = [
    include_str!("../../../supabase/tests/prelude.sql"),
    include_str!("../../../supabase/migrations/20260101000001_tenancy.sql"),
    include_str!("../../../supabase/migrations/20260101000002_whatsapp_contacts.sql"),
    include_str!("../../../supabase/migrations/20260101000003_messaging_campaigns.sql"),
    include_str!("../../../supabase/migrations/20260101000004_calls_voice_billing.sql"),
    include_str!("../../../supabase/migrations/20260101000005_rls.sql"),
    include_str!("../../../supabase/migrations/20260101000006_rates_seed.sql"),
    include_str!("../../../supabase/migrations/20260101000007_voices_seed.sql"),
    include_str!("../../../supabase/migrations/20260101000008_wa_connect.sql"),
    include_str!("../../../supabase/migrations/20260101000009_campaign_engine_v2.sql"),
    include_str!("../../../supabase/migrations/20260101000010_flows.sql"),
    include_str!("../../../supabase/migrations/20260101000011_inbox_scope.sql"),
    include_str!("../../../supabase/migrations/20260101000012_voice_edesy.sql"),
];

struct Harness {
    router: Router,
    pool: sqlx::PgPool,
    state: AppState,
}

impl Harness {
    /// Fresh database per test. Returns None (and says so) when no Postgres is reachable.
    async fn new() -> Option<Harness> {
        Self::with_welcome(0).await
    }

    /// `welcome` is the free credit (paise) a first workspace gets. Most tests turn it off.
    async fn with_welcome(welcome: i64) -> Option<Harness> {
        let base = std::env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| "postgres://postgres:pg@127.0.0.1:54398/postgres".into());
        let admin = match PgPoolOptions::new().max_connections(1).connect(&base).await {
            Ok(p) => p,
            Err(e) => {
                eprintln!("SKIPPING: no test database ({e}). Run `make db-test` to start one.");
                return None;
            }
        };
        let name = format!("jinz_t_{}", Uuid::now_v7().simple());
        admin
            .execute(format!("create database {name}").as_str())
            .await
            .unwrap();
        let url = format!("{}/{}", base.rsplit_once('/').unwrap().0, name);
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(&url)
            .await
            .unwrap();
        for sql in MIGRATIONS {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        }
        let state = AppState {
            db: Db::from_pool(pool.clone()),
            verifier: Arc::new(JwtVerifier::from_hs256_secret(SECRET)),
            master: Arc::new(jinz_crypto::Key::generate()),
            webhook_secret: Arc::new(b"whsec".to_vec()),
            admin_password: Some(Arc::new("admin-pass-123".into())),
            admin_fails: Arc::new(std::sync::Mutex::new((0, std::time::Instant::now()))),
            razorpay: Some(Arc::new(("rzp_test_key".into(), "rzp_secret".into()))),
            welcome_paise: welcome,
        };
        Some(Harness {
            router: app(state.clone()),
            pool,
            state,
        })
    }

    async fn user(&self, email: &str) -> (Uuid, String) {
        let id = Uuid::now_v7();
        sqlx::query("insert into auth.users (id, email) values ($1, $2)")
            .bind(id)
            .bind(email)
            .execute(&self.pool)
            .await
            .unwrap();
        let exp = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs())
            + 600;
        let claims = json!({ "sub": id, "exp": exp, "aud": "authenticated", "email": email });
        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(SECRET),
        )
        .unwrap();
        (id, token)
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let req = req
            .body(
                body.map(|b| Body::from(b.to_string()))
                    .unwrap_or_else(Body::empty),
            )
            .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

macro_rules! harness {
    () => {
        match Harness::new().await {
            Some(h) => h,
            None => return,
        }
    };
}

#[tokio::test]
async fn requests_without_a_valid_token_get_401() {
    let h = harness!();
    assert_eq!(h.call("GET", "/me", None, None).await.0, 401);
    assert_eq!(h.call("GET", "/me", Some("garbage"), None).await.0, 401);
}

#[tokio::test]
async fn create_org_then_me_lists_it_as_owner() {
    let h = harness!();
    let (_, tok) = h.user("owner@x.com").await;
    let (s, org) = h
        .call(
            "POST",
            "/orgs",
            Some(&tok),
            Some(json!({"name": "Acme Ads"})),
        )
        .await;
    assert_eq!(s, 201);
    let (s, me) = h.call("GET", "/me", Some(&tok), None).await;
    assert_eq!(s, 200);
    assert_eq!(me["orgs"][0]["id"], org["id"]);
    assert_eq!(me["orgs"][0]["role"], "owner");

    let (s, _) = h
        .call("POST", "/orgs", Some(&tok), Some(json!({"name": "   "})))
        .await;
    assert_eq!(s, 400);

    let n: i64 = sqlx::query_scalar("select count(*) from audit_log where action = 'org.created'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn other_orgs_members_are_not_visible() {
    let h = harness!();
    let (_, a) = h.user("a@x.com").await;
    let (_, b) = h.user("b@x.com").await;
    let (_, org_a) = h
        .call("POST", "/orgs", Some(&a), Some(json!({"name": "A"})))
        .await;
    let uri = format!("/orgs/{}/members", org_a["id"].as_str().unwrap());
    assert_eq!(h.call("GET", &uri, Some(&a), None).await.0, 200);
    assert_eq!(h.call("GET", &uri, Some(&b), None).await.0, 403);
    // A made-up org id looks the same as someone else's, so ids cannot be probed.
    let fake = format!("/orgs/{}/members", Uuid::now_v7());
    assert_eq!(h.call("GET", &fake, Some(&b), None).await.0, 403);
}

#[tokio::test]
async fn invite_flow_and_role_rules() {
    let h = harness!();
    let (owner_id, owner) = h.user("owner@x.com").await;
    let (agent_id, agent) = h.user("agent@x.com").await;
    let (_, stranger) = h.user("stranger@x.com").await;
    let (_, org) = h
        .call("POST", "/orgs", Some(&owner), Some(json!({"name": "A"})))
        .await;
    let org_id = org["id"].as_str().unwrap();

    // Invite an agent, accept with the wrong email (fails), then the right one.
    let (s, inv) = h
        .call(
            "POST",
            &format!("/orgs/{org_id}/invites"),
            Some(&owner),
            Some(json!({"email": "Agent@x.com", "role": "agent"})),
        )
        .await;
    assert_eq!(s, 201);
    let token = inv["token"].as_str().unwrap().to_string();
    let (s, _) = h
        .call(
            "POST",
            "/invites/accept",
            Some(&stranger),
            Some(json!({"token": token})),
        )
        .await;
    assert_eq!(s, 404);
    let (s, acc) = h
        .call(
            "POST",
            "/invites/accept",
            Some(&agent),
            Some(json!({"token": token})),
        )
        .await;
    assert_eq!(s, 200);
    assert_eq!(acc["role"], "agent");
    // The token works once.
    let (s, _) = h
        .call(
            "POST",
            "/invites/accept",
            Some(&agent),
            Some(json!({"token": token})),
        )
        .await;
    assert_eq!(s, 404);

    // The agent cannot invite or change roles.
    let (s, _) = h
        .call(
            "POST",
            &format!("/orgs/{org_id}/invites"),
            Some(&agent),
            Some(json!({"email": "x@y.com", "role": "agent"})),
        )
        .await;
    assert_eq!(s, 403);
    let (s, _) = h
        .call(
            "PATCH",
            &format!("/orgs/{org_id}/members/{agent_id}"),
            Some(&agent),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(s, 403);

    // Owner can promote the agent to admin; an admin cannot create owners.
    let (s, _) = h
        .call(
            "PATCH",
            &format!("/orgs/{org_id}/members/{agent_id}"),
            Some(&owner),
            Some(json!({"role": "admin"})),
        )
        .await;
    assert_eq!(s, 200);
    let (s, _) = h
        .call(
            "PATCH",
            &format!("/orgs/{org_id}/members/{agent_id}"),
            Some(&agent),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(s, 403);
    let (s, _) = h
        .call(
            "POST",
            &format!("/orgs/{org_id}/invites"),
            Some(&agent),
            Some(json!({"email": "o@y.com", "role": "owner"})),
        )
        .await;
    assert_eq!(s, 403);

    // The last owner cannot be demoted.
    let (s, _) = h
        .call(
            "PATCH",
            &format!("/orgs/{org_id}/members/{owner_id}"),
            Some(&owner),
            Some(json!({"role": "admin"})),
        )
        .await;
    assert_eq!(s, 409);
}

/// Run the engine as if time passes: ten minutes per tick, starting at noon IST today.
async fn drain(
    db: &Db,
    sender: &jinz_wa::FakeSender,
    steps: usize,
) -> jinz_api::engine::TickReport {
    use jinz_wa::Sender;
    let mut now = noon();
    let mut total = jinz_api::engine::TickReport::default();
    let send = |_acct: Uuid, phone: String, text: String| async move {
        sender.send_text(&phone, &text).await
    };
    for _ in 0..steps {
        let r = jinz_api::engine::tick(db, now, &send).await.unwrap();
        total.sent += r.sent;
        total.failed += r.failed;
        total.retry_scheduled += r.retry_scheduled;
        total.finished += r.finished;
        now += chrono::Duration::minutes(10);
    }
    total
}

fn noon() -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    let d = chrono::Utc::now().date_naive();
    chrono::Utc.from_utc_datetime(&d.and_hms_opt(6, 30, 0).unwrap())
}

async fn org_with_owner(h: &Harness, email: &str) -> (String, String, Uuid) {
    let (id, tok) = h.user(email).await;
    let (_, org) = h
        .call("POST", "/orgs", Some(&tok), Some(json!({"name": "A"})))
        .await;
    (tok, org["id"].as_str().unwrap().to_string(), id)
}

#[tokio::test]
async fn csv_import_cleans_dedupes_and_keeps_consent() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let csv = "Name,Mobile,City,Tags\nAsha,98765 43210,Pune,vip;lead\nRaj,+919876543210,,\nBad,12345,,\nNoPhone,,,\nMeera,9123456780,Delhi,lead\n";
    let uri = format!("/orgs/{org}/contacts/import");
    let (s, r) = h
        .call(
            "POST",
            &uri,
            Some(&tok),
            Some(json!({"csv": csv, "wa_opted_in": true, "tag": "Diwali"})),
        )
        .await;
    assert_eq!(s, 200, "{r}");
    assert_eq!(r["created"], 2);
    assert_eq!(r["duplicates_in_file"], 1);
    assert_eq!(r["invalid"].as_array().unwrap().len(), 2);

    // Mark Asha opted out, then re-import: consent must not be overwritten, tags merge.
    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/contacts?q=Asha"),
            Some(&tok),
            None,
        )
        .await;
    let asha = list["contacts"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(list["contacts"][0]["phone_e164"], "+919876543210");
    assert_eq!(
        list["contacts"][0]["fields"]["city"], "Pune",
        "extra columns are saved with lowercase names so the city variable works"
    );
    let (s, _) = h
        .call(
            "PUT",
            &format!("/orgs/{org}/contacts/{asha}/consent"),
            Some(&tok),
            Some(json!({"channel": "wa", "value": "opted_out"})),
        )
        .await;
    assert_eq!(s, 200);
    let (_, r) = h
        .call(
            "POST",
            &uri,
            Some(&tok),
            Some(json!({"csv": "phone,tags\n9876543210,newtag\n", "wa_opted_in": true})),
        )
        .await;
    assert_eq!(r["updated"], 1);
    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/contacts?tag=newtag"),
            Some(&tok),
            None,
        )
        .await;
    let c = &list["contacts"][0];
    assert_eq!(c["wa_consent"], "opted_out");
    assert!(c["tags"].as_array().unwrap().len() >= 3);

    let (s, _) = h
        .call("POST", &uri, Some(&tok), Some(json!({"csv": "name\nx\n"})))
        .await;
    assert_eq!(s, 400);
}

#[tokio::test]
async fn contacts_are_private_to_their_org_and_agents_cannot_import() {
    let h = harness!();
    let (a, org_a, _) = org_with_owner(&h, "a@x.com").await;
    let (b, _, _) = org_with_owner(&h, "b@x.com").await;
    let uri = format!("/orgs/{org_a}/contacts/import");
    h.call(
        "POST",
        &uri,
        Some(&a),
        Some(json!({"csv": "phone\n9876543210\n"})),
    )
    .await;
    assert_eq!(
        h.call("GET", &format!("/orgs/{org_a}/contacts"), Some(&b), None)
            .await
            .0,
        403
    );
    assert_eq!(
        h.call(
            "POST",
            &uri,
            Some(&b),
            Some(json!({"csv": "phone\n9876543211\n"}))
        )
        .await
        .0,
        403
    );
}

#[tokio::test]
async fn credits_hold_settle_release_and_idempotent_topup() {
    use jinz_db::credits::HoldResult;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let db = Db::from_pool(h.pool.clone());

    assert!(db.topup(org_id, 100_000, "pay_1").await.unwrap());
    assert!(
        !db.topup(org_id, 100_000, "pay_1").await.unwrap(),
        "repeat webhook must not double credit"
    );
    assert_eq!(
        db.place_hold(org_id, "campaign", "c1", 60_000)
            .await
            .unwrap(),
        HoldResult::Placed
    );
    assert_eq!(
        db.place_hold(org_id, "campaign", "c1", 60_000)
            .await
            .unwrap(),
        HoldResult::AlreadyHeld
    );
    assert!(matches!(
        db.place_hold(org_id, "campaign", "c2", 60_000)
            .await
            .unwrap(),
        HoldResult::Insufficient {
            available_paise: 40_000
        }
    ));
    let (_, bal) = h
        .call("GET", &format!("/orgs/{org}/credits"), Some(&tok), None)
        .await;
    assert_eq!(bal["available_paise"], 40_000);

    assert_eq!(
        db.settle_hold(org_id, "campaign", "c1", 45_000)
            .await
            .unwrap(),
        Some(45_000)
    );
    assert_eq!(
        db.settle_hold(org_id, "campaign", "c1", 45_000)
            .await
            .unwrap(),
        None,
        "settle twice is a no-op"
    );
    assert_eq!(db.balance(org_id).await.unwrap().balance_paise, 55_000);

    assert_eq!(
        db.place_hold(org_id, "call", "k1", 5_000).await.unwrap(),
        HoldResult::Placed
    );
    assert!(db.release_hold(org_id, "call", "k1").await.unwrap());
    assert_eq!(db.balance(org_id).await.unwrap().available_paise, 55_000);
}

#[tokio::test]
async fn parallel_holds_cannot_overspend() {
    use jinz_db::credits::HoldResult;
    let h = harness!();
    let (_, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 10_000, "p").await.unwrap();
    let mut tasks = Vec::new();
    for i in 0..8 {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            db.place_hold(org_id, "call", &format!("k{i}"), 3_000)
                .await
                .unwrap()
        }));
    }
    let mut placed = 0;
    for t in tasks {
        if t.await.unwrap() == HoldResult::Placed {
            placed += 1;
        }
    }
    assert_eq!(placed, 3, "10,000 paise only covers three holds of 3,000");
}

async fn wa_account(h: &Harness, org: &str, cap: i32) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "insert into wa_accounts (id, org_id, status, daily_cap, inbox_scope) values ($1, $2, 'connected', $3, 'all')",
    )
    .bind(id)
    .bind(org.parse::<Uuid>().unwrap())
    .bind(cap)
    .execute(&h.pool)
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn campaign_runs_end_to_end_and_charges_only_for_sent() {
    use jinz_wa::FakeSender;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let csv = "name,phone,tags\nAsha,9876543210,promo\nRaj,9876543211,promo\nMeera,9876543212,promo\nOut,9876543213,promo\n";
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": csv})),
    )
    .await;
    // One person opted out: must be skipped, not messaged.
    sqlx::query("update contacts set wa_consent = 'opted_out' where phone_e164 = '+919876543213'")
        .execute(&h.pool)
        .await
        .unwrap();

    let (s, c) = h.call("POST", &format!("/orgs/{org}/campaigns"), Some(&tok),
        Some(json!({"name": "Diwali", "body": "Hi {name:friend}, {sale|offer} today!", "tag": "promo", "wa_account_ids": [acct]}))).await;
    assert_eq!(s, 201);
    let cid = c["id"].as_str().unwrap().to_string();

    let (_, est) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{cid}/estimate"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(est["recipients"], 3);

    // No credits yet: launching must fail with a clear message.
    let launch = format!("/orgs/{org}/campaigns/{cid}/launch");
    let (s, e) = h.call("POST", &launch, Some(&tok), None).await;
    assert_eq!(s, 400);
    assert!(
        e["error"].as_str().unwrap().contains("Not enough credits"),
        "{e}"
    );

    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p1").await.unwrap();
    let (s, l) = h.call("POST", &launch, Some(&tok), None).await;
    assert_eq!(s, 200, "{l}");
    assert_eq!(
        (
            l["recipients"].as_i64(),
            l["skipped"].as_i64(),
            l["held_paise"].as_i64()
        ),
        (Some(3), Some(1), Some(30))
    );
    assert_eq!(
        h.call("POST", &launch, Some(&tok), None).await.0,
        400,
        "no double launch"
    );

    // One number is not on WhatsApp: it fails, and is not charged.
    let sender = FakeSender {
        not_on_whatsapp: vec!["+919876543211".into()],
        ..Default::default()
    };
    let r = drain(&db, &sender, 40).await;
    assert_eq!((r.sent, r.failed, r.finished), (2, 1, 1));
    let sent = sender.sent.lock().unwrap().clone();
    assert!(
        sent.iter()
            .all(|(_, b)| b.starts_with("Hi ") && !b.contains('{')),
        "{sent:?}"
    );
    assert!(sent
        .iter()
        .any(|(p, b)| p == "+919876543210" && b.starts_with("Hi Asha")));

    let bal = db.balance(org_id).await.unwrap();
    assert_eq!(
        (bal.balance_paise, bal.held_paise),
        (980, 0),
        "2 sent x 10 paise"
    );
    let (_, list) = h
        .call("GET", &format!("/orgs/{org}/campaigns"), Some(&tok), None)
        .await;
    let row = &list["campaigns"][0];
    assert_eq!(
        (
            row["status"].as_str(),
            row["sent"].as_i64(),
            row["failed"].as_i64(),
            row["skipped"].as_i64()
        ),
        (Some("completed"), Some(2), Some(1), Some(1))
    );
    let (_, rep) = h
        .call("GET", &format!("/orgs/{org}/report"), Some(&tok), None)
        .await;
    assert_eq!(
        (rep["messages_sent"].as_i64(), rep["spent_paise"].as_i64()),
        (Some(2), Some(20))
    );
}

#[tokio::test]
async fn daily_cap_pauses_sending_and_stop_refunds_unused() {
    use jinz_wa::FakeSender;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 2).await;
    let csv = "phone\n9876543210\n9876543211\n9876543212\n9876543213\n";
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": csv})),
    )
    .await;
    let (_, c) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns"),
            Some(&tok),
            Some(json!({"name": "x", "body": "hello", "wa_account_ids": [acct]})),
        )
        .await;
    let cid = c["id"].as_str().unwrap().to_string();
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p").await.unwrap();
    h.call(
        "POST",
        &format!("/orgs/{org}/campaigns/{cid}/launch"),
        Some(&tok),
        None,
    )
    .await;
    let sender = FakeSender::default();
    let r = drain(&db, &sender, 40).await;
    assert_eq!((r.sent, r.finished), (2, 0), "stops at the daily cap");
    let (s, _) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/stop"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(s, 200);
    let bal = db.balance(org_id).await.unwrap();
    assert_eq!((bal.balance_paise, bal.available_paise), (980, 980));
}

#[tokio::test]
async fn provider_keys_are_encrypted_and_never_returned() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let uri = format!("/orgs/{org}/provider-keys/gemini");
    let (s, r) = h
        .call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"key": "AIzaSyDUMMYSECRET1234"})),
        )
        .await;
    assert_eq!(s, 200);
    assert_eq!(r["last4"], "1234");
    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/provider-keys"),
            Some(&tok),
            None,
        )
        .await;
    assert!(!list.to_string().contains("DUMMYSECRET"));
    let raw: Vec<u8> = sqlx::query_scalar("select ciphertext from provider_keys")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("DUMMYSECRET"));
    assert_eq!(
        h.call(
            "PUT",
            &format!("/orgs/{org}/provider-keys/bogus"),
            Some(&tok),
            Some(json!({"key": "12345678"}))
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn razorpay_webhook_needs_signature_and_credits_once() {
    let h = harness!();
    let (_, org, _) = org_with_owner(&h, "o@x.com").await;
    let body = json!({"event": "payment.captured", "payload": {"payment": {"entity": {
        "id": "pay_1", "order_id": "order_1", "amount": 11800, "notes": {"org_id": org}}}}})
    .to_string();
    let send = |sig: String| {
        let req = Request::builder()
            .method("POST")
            .uri("/webhooks/razorpay")
            .header("x-razorpay-signature", sig)
            .body(Body::from(body.clone()))
            .unwrap();
        h.router.clone().oneshot(req)
    };
    assert_eq!(send("bad".into()).await.unwrap().status().as_u16(), 401);
    let good = jinz_billing::sign_for_tests(b"whsec", body.as_bytes());
    assert_eq!(send(good.clone()).await.unwrap().status().as_u16(), 200);
    assert_eq!(send(good).await.unwrap().status().as_u16(), 200);
    let db = Db::from_pool(h.pool.clone());
    assert_eq!(
        db.balance(org.parse().unwrap())
            .await
            .unwrap()
            .balance_paise,
        10_000,
        "18% GST removed, credited once"
    );
}

#[tokio::test]
async fn inbox_keeps_out_people_we_never_messaged() {
    let h = harness!();
    let (_, org, _) = org_with_owner(&h, "k@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    sqlx::query("update wa_accounts set inbox_scope = 'known' where id = $1")
        .bind(acct)
        .execute(&h.pool)
        .await
        .unwrap();
    assert!(!db
        .accepts_inbound(org_id, acct, "+919833333333")
        .await
        .unwrap());
    // Once we have sent them something, their replies count.
    let ing = db
        .ingest_inbound(org_id, acct, "+919833333333", "hello", "k1")
        .await
        .unwrap();
    sqlx::query("insert into messages (org_id, conversation_id, direction, kind, body, status, sent_by) values ($1,$2,'out','text','hi','sent','automation')")
        .bind(org_id)
        .bind(ing.conversation_id)
        .execute(&h.pool)
        .await
        .unwrap();
    assert!(db
        .accepts_inbound(org_id, acct, "+919833333333")
        .await
        .unwrap());
    assert!(!db
        .accepts_inbound(org_id, acct, "+919844444444")
        .await
        .unwrap());
}

#[tokio::test]
async fn inbound_messages_opt_out_and_inbox_flow() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());

    let first = db
        .ingest_inbound(org_id, acct, "+919811111111", "Hi, price?", "wa1")
        .await
        .unwrap();
    assert!(first.new_contact && !first.opted_out);
    let again = db
        .ingest_inbound(org_id, acct, "+919811111111", "ok", "wa2")
        .await
        .unwrap();
    assert!(!again.new_contact);
    assert_eq!(again.conversation_id, first.conversation_id);

    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/conversations"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(list["conversations"][0]["unread_count"], 2);
    assert_eq!(list["conversations"][0]["preview"], "ok");
    let conv = first.conversation_id;
    let (_, m) = h
        .call(
            "GET",
            &format!("/orgs/{org}/conversations/{conv}/messages"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(m["messages"].as_array().unwrap().len(), 2);
    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/conversations"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        list["conversations"][0]["unread_count"], 0,
        "opening marks read"
    );

    let (s, r) = h
        .call(
            "POST",
            &format!("/orgs/{org}/conversations/{conv}/messages"),
            Some(&tok),
            Some(json!({"body": "Rs 499"})),
        )
        .await;
    assert_eq!((s, r["status"].as_str()), (201, Some("queued")));
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/conversations/{conv}/messages"),
            Some(&tok),
            Some(json!({"body": "  "}))
        )
        .await
        .0,
        400
    );

    // STOP opts the contact out; replying afterwards is refused.
    let stop = db
        .ingest_inbound(org_id, acct, "+919811111111", " Stop ", "wa3")
        .await
        .unwrap();
    assert!(stop.opted_out);
    let (s, e) = h
        .call(
            "POST",
            &format!("/orgs/{org}/conversations/{conv}/messages"),
            Some(&tok),
            Some(json!({"body": "hello"})),
        )
        .await;
    assert_eq!(s, 400);
    assert!(e["error"].as_str().unwrap().contains("not to be messaged"));

    let (s, _) = h
        .call(
            "PATCH",
            &format!("/orgs/{org}/conversations/{conv}"),
            Some(&tok),
            Some(json!({"status": "closed"})),
        )
        .await;
    assert_eq!(s, 200);
    let (_, open) = h
        .call(
            "GET",
            &format!("/orgs/{org}/conversations"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(open["conversations"].as_array().unwrap().len(), 0);

    let (s, _) = h
        .call(
            "POST",
            &format!("/orgs/{org}/contacts/{}/notes", first.contact_id),
            Some(&tok),
            Some(json!({"body": "Wants a demo"})),
        )
        .await;
    assert_eq!(s, 201);
    // Another org cannot read this conversation.
    let (other, _, _) = org_with_owner(&h, "z@x.com").await;
    assert_eq!(
        h.call(
            "GET",
            &format!("/orgs/{org}/conversations"),
            Some(&other),
            None
        )
        .await
        .0,
        403
    );
}

#[tokio::test]
async fn automations_trigger_wait_and_stop_for_opted_out() {
    use jinz_api::automation::{on_inbound, run_due};
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());

    let bad = h
        .call(
            "POST",
            &format!("/orgs/{org}/automations"),
            Some(&tok),
            Some(json!({"name": "x", "trigger": {"type": "keyword", "words": []}, "steps": []})),
        )
        .await;
    assert_eq!(bad.0, 400);
    let (s, a) = h.call("POST", &format!("/orgs/{org}/automations"), Some(&tok), Some(json!({
        "name": "Price reply", "trigger": {"type": "keyword", "words": ["price"]},
        "steps": [{"type": "send", "body": "Hi {name:there}, plans start at Rs 499"}, {"type": "tag", "tag": "asked-price"}, {"type": "wait", "minutes": 60}, {"type": "send", "body": "Still interested?"}]}))).await;
    assert_eq!(s, 201);
    let aid = a["id"].as_str().unwrap().to_string();

    // Off by default: nothing starts.
    let ing = db
        .ingest_inbound(org_id, acct, "+919822222222", "what is the price", "w1")
        .await
        .unwrap();
    assert_eq!(
        on_inbound(&db, org_id, &ing, "what is the price")
            .await
            .unwrap(),
        0
    );
    h.call(
        "PATCH",
        &format!("/orgs/{org}/automations/{aid}"),
        Some(&tok),
        Some(json!({"status": "on"})),
    )
    .await;
    let ing = db
        .ingest_inbound(org_id, acct, "+919822222222", "price please", "w2")
        .await
        .unwrap();
    assert_eq!(
        on_inbound(&db, org_id, &ing, "price please").await.unwrap(),
        1
    );
    assert_eq!(
        on_inbound(&db, org_id, &ing, "price please").await.unwrap(),
        0,
        "no duplicate run while one is active"
    );

    let now = chrono::Utc::now();
    let queued = || async {
        sqlx::query_scalar::<_, String>("select body from messages where sent_by = 'automation' and status = 'queued' order by created_at")
            .fetch_all(&h.pool)
            .await
            .unwrap()
    };
    run_due(&db, now).await.unwrap();
    assert_eq!(
        queued().await,
        vec!["Hi there, plans start at Rs 499".to_string()]
    );
    let tags: Vec<String> =
        sqlx::query_scalar("select unnest(tags) from contacts where phone_e164 = '+919822222222'")
            .fetch_all(&h.pool)
            .await
            .unwrap();
    assert_eq!(tags, vec!["asked-price".to_string()]);

    // The follow-up waits an hour. Not yet due now, due after 61 minutes.
    run_due(&db, now).await.unwrap();
    assert_eq!(queued().await.len(), 1);
    // They opt out during the wait: the follow-up must not be sent.
    db.ingest_inbound(org_id, acct, "+919822222222", "STOP", "w3")
        .await
        .unwrap();
    run_due(&db, now + chrono::Duration::minutes(61))
        .await
        .unwrap();
    assert_eq!(queued().await.len(), 1);
    let st: String = sqlx::query_scalar("select status from automation_runs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(st, "stopped");
}

#[tokio::test]
async fn numbers_templates_and_quick_replies() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let (s, a) = h
        .call(
            "POST",
            &format!("/orgs/{org}/wa-accounts"),
            Some(&tok),
            Some(json!({"display_name": "Sales"})),
        )
        .await;
    assert_eq!((s, a["status"].as_str()), (201, Some("pending_qr")));
    let id = a["id"].as_str().unwrap();
    assert_eq!(
        h.call(
            "PATCH",
            &format!("/orgs/{org}/wa-accounts/{id}"),
            Some(&tok),
            Some(json!({"speed_preset": "turbo"}))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        h.call(
            "PATCH",
            &format!("/orgs/{org}/wa-accounts/{id}"),
            Some(&tok),
            Some(json!({"speed_preset": "normal"}))
        )
        .await
        .0,
        200
    );
    let (qs, qr) = h
        .call(
            "GET",
            &format!("/orgs/{org}/wa-accounts/{id}/qr"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        (qs, qr["status"].as_str()),
        (200, Some("pending_qr")),
        "asks the engine to connect; no code yet"
    );
    for (path, name) in [("templates", "Diwali"), ("quick-replies", "/thanks")] {
        let uri = format!("/orgs/{org}/{path}");
        assert_eq!(
            h.call(
                "POST",
                &uri,
                Some(&tok),
                Some(json!({"name": name, "body": "Hello {name}"}))
            )
            .await
            .0,
            201
        );
        assert_eq!(
            h.call(
                "POST",
                &uri,
                Some(&tok),
                Some(json!({"name": "", "body": "x"}))
            )
            .await
            .0,
            400
        );
        let (_, l) = h.call("GET", &uri, Some(&tok), None).await;
        assert_eq!(l["items"].as_array().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn pause_resume_agents_compliance_and_payment_verify() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;

    // Pause and resume a campaign.
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": "phone\n9876543210\n"})),
    )
    .await;
    let (_, c) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns"),
            Some(&tok),
            Some(json!({"name": "x", "body": "hi", "wa_account_ids": [acct]})),
        )
        .await;
    let cid = c["id"].as_str().unwrap();
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p").await.unwrap();
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/pause"),
            Some(&tok),
            None
        )
        .await
        .0,
        400,
        "draft cannot pause"
    );
    h.call(
        "POST",
        &format!("/orgs/{org}/campaigns/{cid}/launch"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/pause"),
            Some(&tok),
            None
        )
        .await
        .0,
        200
    );
    let sender = jinz_wa::FakeSender::default();
    let r = drain(&db, &sender, 10).await;
    assert_eq!(r.sent, 0, "paused campaigns send nothing");
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/resume"),
            Some(&tok),
            None
        )
        .await
        .0,
        200
    );
    let r = drain(&db, &sender, 10).await;
    assert_eq!(r.sent, 1);

    // Agents.
    let body = json!({"name": "Qualifier", "language": "hinglish", "greeting": "Namaste", "instructions": "Be polite", "provider": "gemini"});
    let (s, a) = h
        .call(
            "POST",
            &format!("/orgs/{org}/agents"),
            Some(&tok),
            Some(body.clone()),
        )
        .await;
    assert_eq!(s, 201);
    let mut bad = body.clone();
    bad["provider"] = json!("llama");
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/agents"),
            Some(&tok),
            Some(bad)
        )
        .await
        .0,
        400
    );
    let (_, l) = h
        .call("GET", &format!("/orgs/{org}/agents"), Some(&tok), None)
        .await;
    assert_eq!(
        (
            l["agents"][0]["provider"].as_str(),
            l["agents"][0]["has_key"].as_bool()
        ),
        (Some("gemini"), Some(false))
    );
    h.call(
        "PUT",
        &format!("/orgs/{org}/provider-keys/gemini"),
        Some(&tok),
        Some(json!({"key": "AIzaDUMMY12345678"})),
    )
    .await;
    let (_, l) = h
        .call("GET", &format!("/orgs/{org}/agents"), Some(&tok), None)
        .await;
    assert_eq!(l["agents"][0]["has_key"], true);
    assert_eq!(
        h.call(
            "PUT",
            &format!("/orgs/{org}/agents/{}", a["id"].as_str().unwrap()),
            Some(&tok),
            Some(body)
        )
        .await
        .0,
        200
    );
    assert_eq!(
        h.call("GET", &format!("/orgs/{org}/calls"), Some(&tok), None)
            .await
            .0,
        200
    );

    // Compliance: hours can be stricter than 9-9 but never looser.
    let ok = json!({"call_start": "10:00", "call_end": "20:00"});
    assert_eq!(
        h.call(
            "PUT",
            &format!("/orgs/{org}/compliance"),
            Some(&tok),
            Some(ok)
        )
        .await
        .0,
        200
    );
    assert_eq!(
        h.call(
            "PUT",
            &format!("/orgs/{org}/compliance"),
            Some(&tok),
            Some(json!({"call_start": "07:00", "call_end": "20:00"}))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        h.call(
            "PUT",
            &format!("/orgs/{org}/compliance"),
            Some(&tok),
            Some(json!({"call_start": "10:00", "call_end": "23:00"}))
        )
        .await
        .0,
        400
    );

    // Payments: a forged signature is refused, a genuine one credits once (GST removed).
    sqlx::query("insert into payments (org_id, razorpay_order_id, amount_paise) values ($1, 'order_9', 11800)").bind(org_id).execute(&h.pool).await.unwrap();
    let verify = format!("/orgs/{org}/payments/verify");
    let forged = json!({"order_id": "order_9", "payment_id": "pay_9", "signature": "deadbeef"});
    assert_eq!(
        h.call("POST", &verify, Some(&tok), Some(forged)).await.0,
        400
    );
    let sig = jinz_billing::sign_for_tests(b"rzp_secret", b"order_9|pay_9");
    let good = json!({"order_id": "order_9", "payment_id": "pay_9", "signature": sig});
    let before = db.balance(org_id).await.unwrap().balance_paise;
    let (s, r) = h
        .call("POST", &verify, Some(&tok), Some(good.clone()))
        .await;
    assert_eq!((s, r["credited_paise"].as_i64()), (200, Some(10_000)));
    h.call("POST", &verify, Some(&tok), Some(good)).await;
    assert_eq!(
        db.balance(org_id).await.unwrap().balance_paise,
        before + 10_000
    );
}

#[tokio::test]
async fn admin_logs_in_with_the_env_password_and_adjusts_credits() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "client@x.com").await;
    let raw = |method: &str, uri: &str, token: Option<&str>, body: Option<Value>| {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(t) = token {
            req = req.header("x-admin-token", t);
        }
        let req = req
            .body(
                body.map(|b| Body::from(b.to_string()))
                    .unwrap_or_else(Body::empty),
            )
            .unwrap();
        let router = h.router.clone();
        async move {
            let res = router.oneshot(req).await.unwrap();
            let status = res.status().as_u16();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };

    // Customer tokens do not open the admin side; no token and a forged token do not either.
    assert_eq!(raw("GET", "/admin/orgs", None, None).await.0, 401);
    assert_eq!(
        raw("GET", "/admin/orgs", Some("9999999999.deadbeef"), None)
            .await
            .0,
        401
    );
    assert_eq!(raw("GET", "/admin/orgs", Some(&tok), None).await.0, 401);

    assert_eq!(
        raw(
            "POST",
            "/admin/login",
            None,
            Some(json!({"password": "nope"}))
        )
        .await
        .0,
        401
    );
    let (s, t) = raw(
        "POST",
        "/admin/login",
        None,
        Some(json!({"password": "admin-pass-123"})),
    )
    .await;
    assert_eq!(s, 200);
    let token = t["token"].as_str().unwrap().to_string();

    let (s, list) = raw("GET", "/admin/orgs", Some(&token), None).await;
    assert_eq!(s, 200);
    assert_eq!(list["orgs"][0]["owner_email"], "client@x.com");

    // Health: with no engine heartbeat the watchdog must say so.
    let (s, hl) = raw("GET", "/admin/health", Some(&token), None).await;
    assert_eq!(
        (s, hl["engine_ok"].as_bool(), hl["ok"].as_bool()),
        (200, Some(false), Some(false))
    );
    sqlx::query("insert into engine_heartbeat (id, beat_at) values (1, now())")
        .execute(&h.pool)
        .await
        .unwrap();
    let (_, hl) = raw("GET", "/admin/health", Some(&token), None).await;
    assert_eq!(hl["ok"], true);
    assert_eq!(raw("GET", "/admin/health", None, None).await.0, 401);

    let uri = format!("/admin/orgs/{org}/credits");
    assert_eq!(
        raw(
            "POST",
            &uri,
            Some(&token),
            Some(json!({"amount_rupees": 500, "note": ""}))
        )
        .await
        .0,
        400,
        "a reason is required"
    );
    assert_eq!(
        raw(
            "POST",
            &uri,
            Some(&token),
            Some(json!({"amount_rupees": 0, "note": "zero"}))
        )
        .await
        .0,
        400
    );
    let (s, r) = raw(
        "POST",
        &uri,
        Some(&token),
        Some(json!({"amount_rupees": 500, "note": "UPI ref 12345"})),
    )
    .await;
    assert_eq!((s, r["balance_paise"].as_i64()), (200, Some(50_000)));
    assert_eq!(
        raw(
            "POST",
            &uri,
            Some(&token),
            Some(json!({"amount_rupees": -9999, "note": "too much"}))
        )
        .await
        .0,
        400,
        "cannot go below zero"
    );
    assert_eq!(
        raw(
            "POST",
            &uri,
            Some(&token),
            Some(json!({"amount_rupees": -100, "note": "refund mistake"}))
        )
        .await
        .0,
        200
    );

    let (_, bal) = h
        .call("GET", &format!("/orgs/{org}/credits"), Some(&tok), None)
        .await;
    assert_eq!(
        bal["available_paise"], 40_000,
        "the customer sees the new balance"
    );
    let (_, led) = raw(
        "GET",
        &format!("/admin/orgs/{org}/ledger"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(led["entries"][1]["note"], "UPI ref 12345");
    let n: i64 = sqlx::query_scalar("select count(*) from audit_log where action = 'admin.credit'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(n, 2);

    // Too many wrong passwords lock the login, even for the right password.
    for _ in 0..5 {
        raw(
            "POST",
            "/admin/login",
            None,
            Some(json!({"password": "bad"})),
        )
        .await;
    }
    assert_eq!(
        raw(
            "POST",
            "/admin/login",
            None,
            Some(json!({"password": "admin-pass-123"}))
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn detail_and_edit_for_contacts_campaigns_and_automations() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    // Header notes such as "(required)" are ignored, so the downloadable sample file imports as is.
    let csv = "Phone (required),Name (optional),Email (optional),Tags (optional; use ; between tags),City\n98765 43210,Asha,asha@x.com,vip;lead,Pune\n";
    let (s, r) = h
        .call(
            "POST",
            &format!("/orgs/{org}/contacts/import"),
            Some(&tok),
            Some(json!({"csv": csv})),
        )
        .await;
    assert_eq!((s, r["created"].as_i64()), (200, Some(1)), "{r}");
    let (_, list) = h
        .call("GET", &format!("/orgs/{org}/contacts"), Some(&tok), None)
        .await;
    let c = &list["contacts"][0];
    assert_eq!(
        (c["name"].as_str(), c["fields"]["city"].as_str()),
        (Some("Asha"), Some("Pune"))
    );
    let cid = c["id"].as_str().unwrap();

    // Edit a contact, then read the full detail.
    let (s, _) = h.call("PATCH", &format!("/orgs/{org}/contacts/{cid}"), Some(&tok), Some(json!({"name": " Asha V ", "email": "a@x.com", "tags": ["vip", " vip ", "diwali", ""]}))).await;
    assert_eq!(s, 200);
    assert_eq!(
        h.call(
            "PATCH",
            &format!("/orgs/{org}/contacts/{cid}"),
            Some(&tok),
            Some(json!({"email": "nope"}))
        )
        .await
        .0,
        400
    );
    let (s, d) = h
        .call(
            "GET",
            &format!("/orgs/{org}/contacts/{cid}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(s, 200);
    assert_eq!(
        (
            d["contact"]["name"].as_str(),
            d["contact"]["tags"].as_array().unwrap().len()
        ),
        (Some("Asha V"), 2)
    );

    // Campaign: detail, edit while draft, no edit after start.
    let (_, c1) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns"),
            Some(&tok),
            Some(json!({"name": "Old", "body": "hi", "wa_account_ids": [acct]})),
        )
        .await;
    let camp = c1["id"].as_str().unwrap();
    let uri = format!("/orgs/{org}/campaigns/{camp}");
    assert_eq!(
        h.call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"name": "New name", "body": "hello {name}", "tag": "vip", "wa_account_ids": [acct]}))
        )
        .await
        .0,
        200
    );
    let (_, det) = h.call("GET", &uri, Some(&tok), None).await;
    assert_eq!(
        (
            det["campaign"]["name"].as_str(),
            det["campaign"]["body"].as_str(),
            det["campaign"]["tag"].as_str()
        ),
        (Some("New name"), Some("hello {name}"), Some("vip"))
    );
    Db::from_pool(h.pool.clone())
        .topup(org_id, 1_000, "p")
        .await
        .unwrap();
    h.call("POST", &format!("{uri}/launch"), Some(&tok), None)
        .await;
    assert_eq!(
        h.call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"name": "x", "body": "y", "wa_account_ids": [acct]}))
        )
        .await
        .0,
        400,
        "started campaigns are locked"
    );
    let (_, det) = h.call("GET", &uri, Some(&tok), None).await;
    assert_eq!(det["recipients"].as_array().unwrap().len(), 1);

    // Automation: edit and read back.
    let (_, a) = h.call("POST", &format!("/orgs/{org}/automations"), Some(&tok), Some(json!({"name": "A", "trigger": {"type": "new_contact"}, "steps": [{"type": "send", "body": "hi"}]}))).await;
    let au = format!("/orgs/{org}/automations/{}", a["id"].as_str().unwrap());
    assert_eq!(h.call("PUT", &au, Some(&tok), Some(json!({"name": "A2", "trigger": {"type": "keyword", "words": ["price"]}, "steps": [{"type": "wait", "minutes": 5}]}))).await.0, 200);
    assert_eq!(
        h.call(
            "PUT",
            &au,
            Some(&tok),
            Some(json!({"name": "A3", "trigger": {"type": "keyword", "words": []}, "steps": []}))
        )
        .await
        .0,
        400
    );
    let (_, g) = h.call("GET", &au, Some(&tok), None).await;
    assert_eq!(
        (g["name"].as_str(), g["trigger"]["words"][0].as_str()),
        (Some("A2"), Some("price"))
    );
}

async fn campaign_with(h: &Harness, tok: &str, org: &str, mut body: Value, acct: Uuid) -> String {
    body["wa_account_ids"] = body.get("wa_account_ids").cloned().unwrap_or(json!([acct]));
    let (s, c) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns"),
            Some(tok),
            Some(body),
        )
        .await;
    assert_eq!(s, 201, "{c}");
    c["id"].as_str().unwrap().to_string()
}

async fn start(h: &Harness, tok: &str, org: &str, cid: &str) -> (u16, Value) {
    h.call(
        "POST",
        &format!("/orgs/{org}/campaigns/{cid}/launch"),
        Some(tok),
        None,
    )
    .await
}

#[tokio::test]
async fn transient_failures_retry_later_and_charge_once() {
    use jinz_api::engine::tick;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p").await.unwrap();
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": "phone\n9876543210\n"})),
    )
    .await;
    let cid = campaign_with(&h, &tok, &org, json!({"name": "R", "body": "hi"}), acct).await;
    start(&h, &tok, &org, &cid).await;

    // First try times out, second works. The retry must wait (15+ minutes), not fire at once.
    let calls = std::sync::atomic::AtomicU32::new(0);
    let send = |_a: Uuid, _p: String, _t: String| {
        let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        async move {
            if n == 0 {
                Err(jinz_wa::SendError::Other("request timed out".into()))
            } else {
                Ok("wa1".to_string())
            }
        }
    };
    let t0 = noon();
    let r = tick(&db, t0, &send).await.unwrap();
    assert_eq!((r.sent, r.retry_scheduled, r.failed), (0, 1, 0));
    let r = tick(&db, t0 + chrono::Duration::minutes(5), &send)
        .await
        .unwrap();
    assert_eq!(r.sent, 0, "too early to retry");
    let r = tick(&db, t0 + chrono::Duration::minutes(40), &send)
        .await
        .unwrap();
    assert_eq!(r.sent, 1);
    tick(&db, t0 + chrono::Duration::minutes(50), &send)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("select count(*) from campaign_recipient_attempts")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(n, 2, "one failed try and one good try");
    let st: String = sqlx::query_scalar("select status from campaigns")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(st, "completed");
    assert_eq!(
        db.balance(org_id).await.unwrap().balance_paise,
        990,
        "charged once, 10 paise"
    );
}

#[tokio::test]
async fn permanent_errors_never_retry_and_manual_retry_works() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p").await.unwrap();
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": "phone\n9876543210\n9876543211\n"})),
    )
    .await;
    // Manual mode: a timeout is left for a person to retry.
    let cid = campaign_with(
        &h,
        &tok,
        &org,
        json!({"name": "M", "body": "hi", "retry": {"mode": "manual"}}),
        acct,
    )
    .await;
    start(&h, &tok, &org, &cid).await;
    let bad = jinz_wa::FakeSender {
        not_on_whatsapp: vec!["+919876543211".into()],
        ..Default::default()
    };
    let r = drain(&db, &bad, 20).await;
    assert_eq!((r.sent, r.failed, r.retry_scheduled), (1, 1, 0));
    let kinds: Vec<(String, String)> = sqlx::query_as(
        "select status, error_kind from campaign_recipients where status = 'failed'",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap();
    assert_eq!(kinds, vec![("failed".to_string(), "permanent".to_string())]);
    // "Not on WhatsApp" is permanent, so retrying it is refused.
    let uri = format!("/orgs/{org}/campaigns/{cid}/retry");
    assert_eq!(
        h.call(
            "POST",
            &uri,
            Some(&tok),
            Some(json!({"kinds": ["transient", "unknown"]}))
        )
        .await
        .0,
        400
    );

    // A timeout in manual mode lands in "failed" as transient, and manual retry sends it.
    sqlx::query("update campaign_recipients set error_kind = 'transient', last_error = 'timed out' where status = 'failed'").execute(&h.pool).await.unwrap();
    let (s, r) = h
        .call(
            "POST",
            &uri,
            Some(&tok),
            Some(json!({"kinds": ["transient"]})),
        )
        .await;
    assert_eq!((s, r["queued"].as_i64()), (200, Some(1)));
    let good = jinz_wa::FakeSender::default();
    let r = drain(&db, &good, 20).await;
    assert_eq!(r.sent, 1);
    let (_, spent): (i32, i64) = sqlx::query_as("select 1, spent_paise from campaigns")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(
        spent, 20,
        "two messages went out in total, each charged once"
    );
    assert_eq!(db.balance(org_id).await.unwrap().balance_paise, 980);
}

#[tokio::test]
async fn a_crash_mid_send_is_uncertain_and_never_auto_retried() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 1_000, "p").await.unwrap();
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": "phone\n9876543210\n"})),
    )
    .await;
    let cid = campaign_with(&h, &tok, &org, json!({"name": "U", "body": "hi"}), acct).await;
    start(&h, &tok, &org, &cid).await;
    // Pretend the service died after claiming the send, ten minutes ago.
    sqlx::query("update campaign_recipients set status = 'sending'")
        .execute(&h.pool)
        .await
        .unwrap();
    sqlx::query("insert into campaign_recipient_attempts (org_id, campaign_id, contact_id, attempt_no, account_id, status, started_at) select org_id, campaign_id, contact_id, 1, $1, 'sending', timestamptz '2000-01-01' from campaign_recipients")
        .bind(acct).execute(&h.pool).await.unwrap();
    let sender = jinz_wa::FakeSender::default();
    let r = drain(&db, &sender, 10).await;
    assert_eq!(r.sent, 0, "must not send again");
    assert!(sender.sent.lock().unwrap().is_empty());
    let (st, kind): (String, String) =
        sqlx::query_as("select status, error_kind from campaign_recipients")
            .fetch_one(&h.pool)
            .await
            .unwrap();
    assert_eq!((st.as_str(), kind.as_str()), ("uncertain", "uncertain"));
    let (_, d) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{cid}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(d["counts"]["uncertain"], 1);
}

#[tokio::test]
async fn several_numbers_share_the_load_and_failover() {
    use jinz_api::engine::tick;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let (a1, a2) = (
        wa_account(&h, &org, 300).await,
        wa_account(&h, &org, 300).await,
    );
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 10_000, "p").await.unwrap();
    let csv: String = std::iter::once("phone".to_string())
        .chain((0..6).map(|i| format!("98765432{i}0")))
        .collect::<Vec<_>>()
        .join("\n");
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": csv})),
    )
    .await;
    let cid = campaign_with(
        &h,
        &tok,
        &org,
        json!({"name": "S", "body": "hi", "wa_account_ids": [a1, a2]}),
        a1,
    )
    .await;
    start(&h, &tok, &org, &cid).await;
    let used = std::sync::Mutex::new(Vec::<Uuid>::new());
    let send = |a: Uuid, _p: String, _t: String| {
        used.lock().unwrap().push(a);
        async move { Ok("w".to_string()) }
    };
    let mut now = noon();
    for _ in 0..12 {
        tick(&db, now, &send).await.unwrap();
        now += chrono::Duration::minutes(10);
    }
    let used = used.lock().unwrap().clone();
    assert_eq!(used.len(), 6);
    assert_eq!(
        (
            used.iter().filter(|x| **x == a1).count(),
            used.iter().filter(|x| **x == a2).count()
        ),
        (3, 3),
        "spread evenly"
    );

    // If one number is disconnected, the other carries the rest.
    let cid2 = campaign_with(
        &h,
        &tok,
        &org,
        json!({"name": "F", "body": "yo", "wa_account_ids": [a1, a2]}),
        a1,
    )
    .await;
    start(&h, &tok, &org, &cid2).await;
    sqlx::query("update wa_accounts set status = 'logged_out' where id = $1")
        .bind(a1)
        .execute(&h.pool)
        .await
        .unwrap();
    let used2 = std::sync::Mutex::new(Vec::<Uuid>::new());
    let send2 = |a: Uuid, _p: String, _t: String| {
        used2.lock().unwrap().push(a);
        async move { Ok("w".to_string()) }
    };
    let mut now = noon() + chrono::Duration::hours(3);
    for _ in 0..12 {
        tick(&db, now, &send2).await.unwrap();
        now += chrono::Duration::minutes(10);
    }
    let used2 = used2.lock().unwrap().clone();
    assert_eq!(used2.len(), 6);
    assert!(
        used2.iter().all(|x| *x == a2),
        "all went through the connected number"
    );
}

#[tokio::test]
async fn ab_test_name_fallback_clone_schedule_and_window() {
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    db.topup(org_id, 10_000, "p").await.unwrap();
    // Ten people, none with a name.
    let csv: String = std::iter::once("phone".to_string())
        .chain((0..10).map(|i| format!("9876543{i}00")))
        .collect::<Vec<_>>()
        .join("\n");
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": csv})),
    )
    .await;

    // Missing-name check and fallback.
    let cid = campaign_with(&h, &tok, &org, json!({"name": "AB", "body": "Hi {name}", "name_fallback": "ji",
        "variants": [{"key": "A", "body": "A: Hi {name}"}, {"key": "B", "body": "B: Hello {name:friend}"}],
        "ab": {"mode": "test", "test_percent": 20}}), acct).await;
    let (_, chk) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{cid}/check"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        (
            chk["total"].as_i64(),
            chk["variables"][0]["variable"].as_str(),
            chk["variables"][0]["missing"].as_i64(),
            chk["variables"][0]["covered"].as_bool()
        ),
        (Some(10), Some("name"), Some(10), Some(true))
    );
    let (s, _) = h.call("POST", &format!("/orgs/{org}/campaigns"), Some(&tok), Some(json!({"name": "bad", "body": "x", "wa_account_ids": [acct], "variants": [{"key": "A", "body": "only one"}]}))).await;
    assert_eq!(s, 400, "A/B needs at least two versions");

    start(&h, &tok, &org, &cid).await;
    let sender = jinz_wa::FakeSender::default();
    let r = drain(&db, &sender, 30).await;
    assert_eq!(r.sent, 2, "only the 20 percent test group goes out first");
    let texts: Vec<String> = sender
        .sent
        .lock()
        .unwrap()
        .iter()
        .map(|(_, t)| t.clone())
        .collect();
    assert!(
        texts.contains(&"A: Hi ji".to_string()) && texts.contains(&"B: Hello friend".to_string()),
        "{texts:?}"
    );
    let (_, d) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{cid}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        (
            d["campaign"]["status"].as_str(),
            d["campaign"]["awaiting_winner"].as_bool(),
            d["counts"]["held"].as_i64()
        ),
        (Some("paused"), Some(true), Some(8))
    );
    assert_eq!(d["variant_stats"].as_array().unwrap().len(), 2);

    // The user picks the winner; the rest get exactly that version.
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/winner"),
            Some(&tok),
            Some(json!({"variant": "Z"}))
        )
        .await
        .0,
        400
    );
    assert_eq!(
        h.call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/winner"),
            Some(&tok),
            Some(json!({"variant": "B"}))
        )
        .await
        .0,
        200
    );
    let sender2 = jinz_wa::FakeSender::default();
    let r = drain(&db, &sender2, 80).await;
    assert_eq!((r.sent, r.finished), (8, 1));
    assert!(sender2
        .sent
        .lock()
        .unwrap()
        .iter()
        .all(|(_, t)| t == "B: Hello friend"));

    // Clone: failed-only gets exactly the failed people, and starts as a draft.
    sqlx::query("update campaign_recipients set status = 'failed', error_kind = 'transient' where contact_id in (select contact_id from campaign_recipients limit 3)").execute(&h.pool).await.unwrap();
    let (s, cl) = h
        .call(
            "POST",
            &format!("/orgs/{org}/campaigns/{cid}/clone"),
            Some(&tok),
            Some(json!({"mode": "failed"})),
        )
        .await;
    assert_eq!(s, 201);
    let copy = cl["id"].as_str().unwrap();
    let (_, e) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{copy}/estimate"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(e["recipients"], 3, "{e}");
    let (_, cd) = h
        .call(
            "GET",
            &format!("/orgs/{org}/campaigns/{copy}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        (
            cd["campaign"]["status"].as_str(),
            cd["campaign"]["name"].as_str(),
            cd["campaign"]["parent_id"].as_str()
        ),
        (Some("draft"), Some("AB (copy)"), Some(cid.as_str()))
    );

    // A bad window is refused; a future start is "scheduled" and waits.
    let (s, _) = h.call("POST", &format!("/orgs/{org}/campaigns"), Some(&tok), Some(json!({"name": "w", "body": "x", "wa_account_ids": [acct], "schedule": {"window": {"from": "20:00", "to": "10:00"}}}))).await;
    assert_eq!(s, 400);
    let future = (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339();
    let sc = campaign_with(
        &h,
        &tok,
        &org,
        json!({"name": "later", "body": "x", "schedule": {"start_at": future}}),
        acct,
    )
    .await;
    let (_, l) = start(&h, &tok, &org, &sc).await;
    assert_eq!(l["status"], "scheduled");
    let sender3 = jinz_wa::FakeSender::default();
    assert_eq!(
        drain(&db, &sender3, 10).await.sent,
        0,
        "not before its start time"
    );
}

fn nurture_graph() -> Value {
    json!({
      "nodes": [
        {"id": "t", "type": "trigger_keyword", "data": {"words": ["price"]}},
        {"id": "s1", "type": "send", "data": {"body": "Hi {name}, plans start at Rs 499"}},
        {"id": "g", "type": "tag", "data": {"tag": "asked-price"}},
        {"id": "w", "type": "wait_reply", "data": {"minutes": 60}},
        {"id": "yes", "type": "send", "data": {"body": "Great, here is the link"}},
        {"id": "no", "type": "send", "data": {"body": "Still interested?"}},
        {"id": "e", "type": "end", "data": {}}
      ],
      "edges": [
        {"id": "1", "source": "t", "target": "s1"}, {"id": "2", "source": "s1", "target": "g"}, {"id": "3", "source": "g", "target": "w"},
        {"id": "4", "source": "w", "target": "yes", "sourceHandle": "replied"}, {"id": "5", "source": "w", "target": "no", "sourceHandle": "timeout"},
        {"id": "6", "source": "yes", "target": "e"}, {"id": "7", "source": "no", "target": "e"}
      ]
    })
}

async fn queued(h: &Harness) -> Vec<String> {
    sqlx::query_scalar("select body from messages where sent_by = 'automation' and status = 'queued' order by created_at, id").fetch_all(&h.pool).await.unwrap()
}

#[tokio::test]
async fn flows_start_wait_for_replies_and_branch() {
    use jinz_api::flow::{on_inbound, tick};
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());

    let (s, f) = h
        .call(
            "POST",
            &format!("/orgs/{org}/flows"),
            Some(&tok),
            Some(json!({"name": "Nurture"})),
        )
        .await;
    assert_eq!(s, 201);
    let fid = f["id"].as_str().unwrap().to_string();
    let uri = format!("/orgs/{org}/flows/{fid}");
    // A broken graph can be saved as a draft but cannot be turned on.
    let mut broken = nurture_graph();
    broken["edges"]
        .as_array_mut()
        .unwrap()
        .retain(|e| e["id"] != "5");
    let (s, r) = h
        .call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"name": "Nurture", "graph": broken})),
        )
        .await;
    assert_eq!(s, 200);
    assert!(!r["problems"].as_array().unwrap().is_empty());
    let (s, e) = h
        .call("PATCH", &uri, Some(&tok), Some(json!({"status": "on"})))
        .await;
    assert_eq!(s, 400);
    assert!(
        e["error"].as_str().unwrap().contains("Fix this first"),
        "{e}"
    );
    let (s, _) = h
        .call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"name": "Nurture", "graph": nurture_graph()})),
        )
        .await;
    assert_eq!(s, 200);
    assert_eq!(
        h.call("PATCH", &uri, Some(&tok), Some(json!({"status": "on"})))
            .await
            .0,
        200
    );

    // Two people write "price". Asha replies later; Raj never does.
    let asha = db
        .ingest_inbound(org_id, acct, "+919811111111", "what is the price", "w1")
        .await
        .unwrap();
    let raj = db
        .ingest_inbound(org_id, acct, "+919822222222", "price?", "w2")
        .await
        .unwrap();
    assert_eq!(
        on_inbound(&db, org_id, acct, &asha, "what is the price")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        on_inbound(&db, org_id, acct, &raj, "price?").await.unwrap(),
        1
    );
    assert_eq!(
        on_inbound(&db, org_id, acct, &asha, "what is the price")
            .await
            .unwrap(),
        0,
        "already in the flow"
    );
    sqlx::query("update contacts set name = 'Asha' where phone_e164 = '+919811111111'")
        .execute(&h.pool)
        .await
        .unwrap();

    let t0 = chrono::Utc::now();
    tick(&db, t0 + chrono::Duration::seconds(5)).await.unwrap();
    let q = queued(&h).await;
    assert_eq!(q.len(), 2);
    assert!(
        q.contains(&"Hi Asha, plans start at Rs 499".to_string())
            && q.contains(&"Hi there, plans start at Rs 499".to_string()),
        "{q:?}"
    );
    let tagged: i64 =
        sqlx::query_scalar("select count(*) from contacts where 'asked-price' = any(tags)")
            .fetch_one(&h.pool)
            .await
            .unwrap();
    assert_eq!(tagged, 2);

    // Asha replies inside the hour: she takes the "replied" path. Raj times out.
    let again = db
        .ingest_inbound(org_id, acct, "+919811111111", "yes please", "w3")
        .await
        .unwrap();
    on_inbound(&db, org_id, acct, &again, "yes please")
        .await
        .unwrap();
    tick(&db, t0 + chrono::Duration::minutes(10)).await.unwrap();
    assert!(queued(&h)
        .await
        .contains(&"Great, here is the link".to_string()));
    assert!(
        !queued(&h).await.contains(&"Still interested?".to_string()),
        "not yet: Raj still has time"
    );
    tick(&db, t0 + chrono::Duration::minutes(90)).await.unwrap();
    let q = queued(&h).await;
    assert_eq!(
        q.iter().filter(|x| *x == "Still interested?").count(),
        1,
        "only Raj got the nudge: {q:?}"
    );
    let (_, runs) = h
        .call("GET", &format!("{uri}/runs"), Some(&tok), None)
        .await;
    assert_eq!(runs["counts"]["done"], 2);
    let run_id = runs["runs"][0]["id"].as_str().unwrap();
    let (_, ev) = h
        .call(
            "GET",
            &format!("{uri}/runs/{run_id}/events"),
            Some(&tok),
            None,
        )
        .await;
    assert!(ev["events"].as_array().unwrap().len() >= 4);

    // Opting out mid-flow stops the run.
    let sam = db
        .ingest_inbound(org_id, acct, "+919833333333", "price", "w9")
        .await
        .unwrap();
    on_inbound(&db, org_id, acct, &sam, "price").await.unwrap();
    db.ingest_inbound(org_id, acct, "+919833333333", "STOP", "w10")
        .await
        .unwrap();
    let before = queued(&h).await.len();
    tick(&db, t0 + chrono::Duration::minutes(100))
        .await
        .unwrap();
    assert_eq!(
        queued(&h).await.len(),
        before,
        "nothing is sent to someone who opted out"
    );
    let st: String = sqlx::query_scalar("select status from flow_runs where contact_id = $1")
        .bind(sam.contact_id)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(st, "stopped");
}

#[tokio::test]
async fn flows_split_conditions_and_scheduled_start() {
    use jinz_api::flow::tick;
    let h = harness!();
    let (tok, org, _) = org_with_owner(&h, "o@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    let acct = wa_account(&h, &org, 300).await;
    let db = Db::from_pool(h.pool.clone());
    let csv: String = std::iter::once("phone,city".to_string())
        .chain((0..20).map(|i| {
            format!(
                "9876543{i:02}0,{}",
                if i % 2 == 0 { "Pune" } else { "Delhi" }
            )
        }))
        .collect::<Vec<_>>()
        .join("\n");
    h.call(
        "POST",
        &format!("/orgs/{org}/contacts/import"),
        Some(&tok),
        Some(json!({"csv": csv, "tag": "diwali"})),
    )
    .await;

    // At a set time, everyone tagged diwali enters; Pune people get one message, everyone else gets another via an even split.
    let at = (chrono::Utc::now() - chrono::Duration::minutes(1)).to_rfc3339();
    let graph = json!({
      "nodes": [
        {"id": "t", "type": "trigger_time", "data": {"at": at, "tag": "diwali"}},
        {"id": "c", "type": "condition", "data": {"kind": "field", "field": "City", "equals": "pune"}},
        {"id": "p", "type": "send", "data": {"body": "Pune offer"}},
        {"id": "x", "type": "split", "data": {"percent": 50}},
        {"id": "a", "type": "send", "data": {"body": "Version A"}},
        {"id": "b", "type": "send", "data": {"body": "Version B"}},
        {"id": "e", "type": "end", "data": {}}
      ],
      "edges": [
        {"id": "1", "source": "t", "target": "c"},
        {"id": "2", "source": "c", "target": "p", "sourceHandle": "yes"}, {"id": "3", "source": "c", "target": "x", "sourceHandle": "no"},
        {"id": "4", "source": "x", "target": "a", "sourceHandle": "a"}, {"id": "5", "source": "x", "target": "b", "sourceHandle": "b"},
        {"id": "6", "source": "p", "target": "e"}, {"id": "7", "source": "a", "target": "e"}, {"id": "8", "source": "b", "target": "e"}
      ]
    });
    let (_, f) = h
        .call(
            "POST",
            &format!("/orgs/{org}/flows"),
            Some(&tok),
            Some(json!({"name": "Diwali"})),
        )
        .await;
    let uri = format!("/orgs/{org}/flows/{}", f["id"].as_str().unwrap());
    let (s, r) = h
        .call(
            "PUT",
            &uri,
            Some(&tok),
            Some(json!({"name": "Diwali", "graph": graph, "settings": {"account_id": acct}})),
        )
        .await;
    assert_eq!(
        (s, r["problems"].as_array().unwrap().len()),
        (200, 0),
        "{r}"
    );
    assert_eq!(
        h.call("PATCH", &uri, Some(&tok), Some(json!({"status": "on"})))
            .await
            .0,
        200
    );

    let now = chrono::Utc::now();
    let r = tick(&db, now).await.unwrap();
    assert_eq!(r.enrolled, 20);
    tick(&db, now + chrono::Duration::seconds(10))
        .await
        .unwrap();
    let q = queued(&h).await;
    assert_eq!(q.len(), 20);
    assert_eq!(
        q.iter().filter(|x| *x == "Pune offer").count(),
        10,
        "the 10 Pune people"
    );
    let (a, b) = (
        q.iter().filter(|x| *x == "Version A").count(),
        q.iter().filter(|x| *x == "Version B").count(),
    );
    assert_eq!(a + b, 10);
    assert!(a > 0 && b > 0, "the split sends both versions, got {a}/{b}");
    // The start fires once only.
    assert_eq!(
        tick(&db, now + chrono::Duration::minutes(5))
            .await
            .unwrap()
            .enrolled,
        0
    );

    // Test button: runs one contact now.
    let (_, list) = h
        .call(
            "GET",
            &format!("/orgs/{org}/contacts?limit=1"),
            Some(&tok),
            None,
        )
        .await;
    let cid = list["contacts"][0]["id"].as_str().unwrap();
    assert_eq!(
        h.call(
            "POST",
            &format!("{uri}/test"),
            Some(&tok),
            Some(json!({"contact_id": cid}))
        )
        .await
        .0,
        200,
        "a finished run can be tried again"
    );
    assert_eq!(
        h.call(
            "POST",
            &format!("{uri}/test"),
            Some(&tok),
            Some(json!({"contact_id": cid}))
        )
        .await
        .0,
        400,
        "but not twice at once"
    );
    // Another workspace cannot see or run it.
    let (other, _, _) = org_with_owner(&h, "z@x.com").await;
    assert_eq!(h.call("GET", &uri, Some(&other), None).await.0, 403);
    let _ = org_id;
}

/// A stand-in for Edesy: remembers every call we place and says each one was answered for 70 seconds.
async fn fake_edesy() -> (String, Arc<std::sync::Mutex<Vec<Value>>>) {
    use axum::{
        extract::State,
        routing::{get, post},
        Json,
    };
    type Seen = Arc<std::sync::Mutex<Vec<Value>>>;
    let seen: Seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/v1/calls",
            post(|State(s): State<Seen>, Json(b): Json<Value>| async move {
                let mut v = s.lock().unwrap();
                v.push(b);
                (
                    axum::http::StatusCode::CREATED,
                    Json(json!({ "data": { "call_sid": format!("CA_{}", v.len()) } })),
                )
            }),
        )
        .route(
            "/v1/calls/{sid}",
            get(|| async {
                Json(json!({ "data": { "status": "completed", "duration": 70, "call_outcome": "answered" } }))
            }),
        )
        .with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, seen)
}

#[tokio::test]
async fn phone_campaign_speaks_per_person_places_calls_and_charges_by_the_minute() {
    use chrono::TimeZone;
    let h = harness!();
    let (url, seen) = fake_edesy().await;
    std::env::set_var("EDESY_BASE_URL", &url);
    std::env::set_var("EDESY_API_KEY", "sk_test_platform_key");
    let (tok, org, _) = org_with_owner(&h, "voice@x.com").await;
    let org_id: Uuid = org.parse().unwrap();
    h.state
        .db
        .topup(org_id, 100_000, "pay_voice")
        .await
        .unwrap();
    for (name, phone, dnd) in [
        (Some("Asha"), "+919811111111", "not_dnd"),
        (None, "+919822222222", "unknown"),
        (Some("Blocked"), "+919833333333", "dnd"),
    ] {
        sqlx::query("insert into contacts (org_id, name, phone_e164, tags, dnd_status) values ($1,$2,$3,'{leads}',$4)")
            .bind(org_id).bind(name).bind(phone).bind(dnd)
            .execute(&h.pool).await.unwrap();
    }
    std::env::set_var("EDESY_FROM_NUMBERS", "80 1234 5678, 8012345679");
    let (st, setup) = h
        .call("GET", &format!("/orgs/{org}/voice/setup"), Some(&tok), None)
        .await;
    assert_eq!(st, 200, "{setup}");
    assert_eq!(setup["can_call"], true);
    assert_eq!(setup["numbers"][0]["e164"], "+918012345678");
    assert_eq!(setup["numbers"].as_array().unwrap().len(), 2);
    let body = |attested: bool| {
        json!({
            "name": "Diwali offer", "source": "text", "text": "Hello {name}, Jinz here. Big sale this week. Thank you.",
            "language": "en-IN", "from_number": "+918012345678", "tag": "leads", "name_fallback": "friend", "attested": attested,
        })
    };

    // A number we do not hold is refused.
    let mut other = body(true);
    other["from_number"] = json!("+919000000000");
    let (st, _) = h
        .call(
            "POST",
            &format!("/orgs/{org}/voice/campaigns"),
            Some(&tok),
            Some(other),
        )
        .await;
    assert_eq!(st, 400);
    // They must confirm consent first.
    let (st, _) = h
        .call(
            "POST",
            &format!("/orgs/{org}/voice/campaigns"),
            Some(&tok),
            Some(body(false)),
        )
        .await;
    assert_eq!(st, 400);
    let (st, made) = h
        .call(
            "POST",
            &format!("/orgs/{org}/voice/campaigns"),
            Some(&tok),
            Some(body(true)),
        )
        .await;
    assert_eq!(st, 201, "{made}");
    assert_eq!(made["people"], 2, "the Do Not Disturb contact is left out");
    assert_eq!(made["estimate_paise"], 200);
    let id = made["id"].as_str().unwrap().to_string();

    // Outside calling hours (3 am IST) nothing is dialled.
    let night = chrono::Utc
        .with_ymd_and_hms(2026, 3, 10, 21, 30, 0)
        .unwrap();
    jinz_api::voice::tick(&h.state, night).await.unwrap();
    assert!(seen.lock().unwrap().is_empty());

    // At noon IST calls go out, one every few seconds, and finish with the right cost.
    let noon = chrono::Utc.with_ymd_and_hms(2026, 3, 10, 6, 30, 0).unwrap();
    for i in 0..12 {
        jinz_api::voice::tick(&h.state, noon + chrono::Duration::seconds(i * 5))
            .await
            .unwrap();
    }
    let said: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|c| c["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(said.len(), 2);
    assert!(
        said.contains(&"Hello Asha, Jinz here. Big sale this week. Thank you.".to_string()),
        "{said:?}"
    );
    assert!(
        said.contains(&"Hello friend, Jinz here. Big sale this week. Thank you.".to_string()),
        "{said:?}"
    );
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .all(|c| c["from"] == "+918012345678" && c["language"] == "en-IN"));

    let (_, d) = h
        .call(
            "GET",
            &format!("/orgs/{org}/voice/campaigns/{id}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(d["campaign"]["status"], "completed", "{d}");
    assert_eq!(d["counts"]["completed"], 2);
    // 70 seconds is two started minutes, at 100 paise a minute, for two people.
    assert_eq!(d["campaign"]["spent_paise"], 400);
    let (_, bal) = h
        .call("GET", &format!("/orgs/{org}/credits"), Some(&tok), None)
        .await;
    assert_eq!(bal["balance_paise"], 100_000 - 400, "{bal}");
}

#[tokio::test]
async fn first_workspace_gets_free_credits_once() {
    let h = match Harness::with_welcome(1000).await {
        Some(h) => h,
        None => return,
    };
    let (id, tok) = h.user("new@x.com").await;
    let _ = id;
    let (st, a) = h
        .call(
            "POST",
            "/orgs",
            Some(&tok),
            Some(json!({ "name": "First" })),
        )
        .await;
    assert_eq!(st, 201);
    assert_eq!(a["welcome_paise"], 1000);
    let (_, bal) = h
        .call(
            "GET",
            &format!("/orgs/{}/credits", a["id"].as_str().unwrap()),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(bal["balance_paise"], 1000, "{bal}");
    // A second workspace for the same person gets nothing.
    let (_, b) = h
        .call(
            "POST",
            "/orgs",
            Some(&tok),
            Some(json!({ "name": "Second" })),
        )
        .await;
    assert_eq!(b["welcome_paise"], 0);
    let (_, bal2) = h
        .call(
            "GET",
            &format!("/orgs/{}/credits", b["id"].as_str().unwrap()),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(bal2["balance_paise"], 0, "{bal2}");
}
