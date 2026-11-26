mod error;
mod orgs;
mod state;

pub use error::ApiError;
pub use state::AppState;

use axum::{
    routing::{get, patch, post},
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
        .route("/invites/accept", post(orgs::accept_invite))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}
