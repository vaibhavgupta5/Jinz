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
const MIGRATIONS: [&str; 7] = [
    include_str!("../../../supabase/tests/prelude.sql"),
    include_str!("../../../supabase/migrations/20260101000001_tenancy.sql"),
    include_str!("../../../supabase/migrations/20260101000002_whatsapp_contacts.sql"),
    include_str!("../../../supabase/migrations/20260101000003_messaging_campaigns.sql"),
    include_str!("../../../supabase/migrations/20260101000004_calls_voice_billing.sql"),
    include_str!("../../../supabase/migrations/20260101000005_rls.sql"),
    include_str!("../../../supabase/migrations/20260101000006_rates_seed.sql"),
];

struct Harness {
    router: Router,
    pool: sqlx::PgPool,
}

impl Harness {
    /// Fresh database per test. Returns None (and says so) when no Postgres is reachable.
    async fn new() -> Option<Harness> {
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
        };
        Some(Harness {
            router: app(state),
            pool,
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
    assert_eq!(list["contacts"][0]["fields"]["City"], "Pune");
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
        "insert into wa_accounts (id, org_id, status, daily_cap) values ($1, $2, 'connected', $3)",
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
    use jinz_api::engine::{run, Pacing};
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
        Some(json!({"name": "Diwali", "body": "Hi {name:friend}, {sale|offer} today!", "tag": "promo", "wa_account_id": acct}))).await;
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
    let r = run(&db, org_id, cid.parse().unwrap(), &sender, Pacing::Off)
        .await
        .unwrap();
    assert_eq!((r.sent, r.failed, r.finished), (2, 1, true));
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
    use jinz_api::engine::{run, Pacing};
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
            Some(json!({"name": "x", "body": "hello", "wa_account_id": acct})),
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
    let r = run(&db, org_id, cid.parse().unwrap(), &sender, Pacing::Off)
        .await
        .unwrap();
    assert_eq!((r.sent, r.stopped_by_cap, r.finished), (2, true, false));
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
