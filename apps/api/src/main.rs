use jinz_api::{app, AppState};
use jinz_auth::JwtVerifier;
use jinz_db::Db;
use std::{net::SocketAddr, sync::Arc};
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::EnvFilter;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("missing environment variable {name}"))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let db = Db::connect(&env("DATABASE_URL"))
        .await
        .expect("connect to database");

    // Either a shared HS256 secret (older Supabase projects) or a JWKS document fetched at startup.
    // An empty value (a blank line in .env) counts as not set.
    let secret = std::env::var("SUPABASE_JWT_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let verifier = if let Some(secret) = secret {
        JwtVerifier::from_hs256_secret(secret.as_bytes())
    } else {
        let json = std::fs::read_to_string(env("SUPABASE_JWKS_FILE")).expect("read JWKS file");
        JwtVerifier::from_jwks_json(&json).expect("parse JWKS")
    };

    let master = jinz_crypto::Key::from_base64(&env("MASTER_KEY"))
        .expect("MASTER_KEY must be 32 bytes, base64");
    let simulate = std::env::var("SIMULATION")
        .map(|v| v == "true")
        .unwrap_or(false);
    if simulate {
        tracing::warn!("SIMULATION mode is on: no real WhatsApp messages are sent");
        jinz_api::sim::spawn(db.clone());
    }
    let state = AppState {
        db,
        verifier: Arc::new(verifier),
        master: Arc::new(master),
        simulate,
        razorpay: match (
            std::env::var("RAZORPAY_KEY_ID"),
            std::env::var("RAZORPAY_KEY_SECRET"),
        ) {
            (Ok(k), Ok(s)) if !k.is_empty() && !s.is_empty() => Some(Arc::new((k, s))),
            _ => None,
        },
        webhook_secret: Arc::new(
            std::env::var("RAZORPAY_WEBHOOK_SECRET")
                .unwrap_or_default()
                .into_bytes(),
        ),
    };
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_headers(Any)
        .allow_methods(Any);

    let port: u16 = std::env::var("API_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind port");
    tracing::info!(%addr, "api listening");
    axum::serve(listener, app(state).layer(cors))
        .await
        .expect("server");
}
