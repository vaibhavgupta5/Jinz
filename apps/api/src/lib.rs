mod campaigns;
mod contacts;
pub mod engine;
mod error;
mod orgs;
mod settings;
mod state;

pub use error::ApiError;
pub use settings::read_key;
pub use state::AppState;

use axum::{
    routing::{get, patch, post, put},
    Json, Router,
};
use serde_json::{json, Value};

pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/me", get(orgs::me))
        .route("/orgs", post(orgs::create_org))
        .route("/orgs/{org_id}/members", get(orgs::list_members))
        .route("/orgs/{org_id}/members/{user_id}", patch(orgs::change_role))
        .route("/orgs/{org_id}/invites", post(orgs::create_invite))
        .route("/orgs/{org_id}/contacts", get(contacts::list))
        .route("/orgs/{org_id}/contacts/import", post(contacts::import))
        .route(
            "/orgs/{org_id}/contacts/{contact_id}",
            axum::routing::delete(contacts::delete),
        )
        .route(
            "/orgs/{org_id}/contacts/{contact_id}/consent",
            put(contacts::set_consent),
        )
        .route("/orgs/{org_id}/credits", get(contacts::balance))
        .route(
            "/orgs/{org_id}/campaigns",
            get(campaigns::list).post(campaigns::create),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/estimate",
            get(campaigns::estimate),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/launch",
            post(campaigns::launch),
        )
        .route("/orgs/{org_id}/campaigns/{id}/stop", post(campaigns::stop))
        .route("/orgs/{org_id}/report", get(campaigns::report))
        .route("/orgs/{org_id}/provider-keys", get(settings::list_keys))
        .route(
            "/orgs/{org_id}/provider-keys/{provider}",
            put(settings::put_key).delete(settings::delete_key),
        )
        .route("/webhooks/razorpay", post(settings::razorpay_webhook))
        .route("/invites/accept", post(orgs::accept_invite))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}
