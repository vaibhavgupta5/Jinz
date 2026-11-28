mod admin;
mod agents;
pub mod automation;
mod campaigns;
mod contacts;
pub mod edesy;
pub mod engine;
mod error;
pub mod flow;
mod inbox;
mod library;
mod orgs;
mod settings;
mod state;
pub mod voice;

pub use error::ApiError;
pub use settings::read_key;
pub use state::AppState;

use axum::{
    routing::{delete, get, patch, post, put},
    Json, Router,
};
use serde_json::{json, Value};

pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/orgs/{org_id}/flows", get(flow::list).post(flow::create))
        .route(
            "/orgs/{org_id}/flows/{id}",
            get(flow::get)
                .put(flow::save)
                .patch(flow::set_status)
                .delete(flow::delete),
        )
        .route("/orgs/{org_id}/flows/{id}/runs", get(flow::runs))
        .route(
            "/orgs/{org_id}/flows/{id}/runs/{run}/events",
            get(flow::run_events),
        )
        .route("/orgs/{org_id}/flows/{id}/test", post(flow::test))
        .route("/admin/login", post(admin::login))
        .route("/admin/orgs", get(admin::orgs))
        .route("/admin/health", get(admin::health))
        .route("/admin/orgs/{org_id}/ledger", get(admin::ledger))
        .route("/admin/orgs/{org_id}/credits", post(admin::adjust))
        .route(
            "/orgs/{org_id}/wa-accounts/{id}/logout",
            post(library::logout),
        )
        .route("/me", get(orgs::me))
        .route("/orgs", post(orgs::create_org))
        .route("/orgs/{org_id}/members", get(orgs::list_members))
        .route("/orgs/{org_id}/members/{user_id}", patch(orgs::change_role))
        .route("/orgs/{org_id}/invites", post(orgs::create_invite))
        .route("/orgs/{org_id}/contacts", get(contacts::list))
        .route("/orgs/{org_id}/contacts/import", post(contacts::import))
        .route(
            "/orgs/{org_id}/contacts/{contact_id}",
            get(contacts::detail)
                .patch(contacts::update)
                .delete(contacts::delete),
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
            "/orgs/{org_id}/campaigns/{id}",
            get(campaigns::detail).put(campaigns::update),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/retry",
            post(campaigns::retry),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/winner",
            post(campaigns::winner),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/clone",
            post(campaigns::clone),
        )
        .route("/orgs/{org_id}/campaigns/{id}/check", get(campaigns::check))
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
        .route("/orgs/{org_id}/conversations", get(inbox::list))
        .route("/orgs/{org_id}/conversations/{id}", patch(inbox::update))
        .route(
            "/orgs/{org_id}/conversations/{id}/messages",
            get(inbox::messages).post(inbox::reply),
        )
        .route(
            "/orgs/{org_id}/contacts/{id}/notes",
            get(inbox::list_notes).post(inbox::add_note),
        )
        .route(
            "/orgs/{org_id}/automations",
            get(automation::list).post(automation::create),
        )
        .route(
            "/orgs/{org_id}/automations/{id}",
            get(automation::get)
                .put(automation::update)
                .patch(automation::set_status)
                .delete(automation::delete),
        )
        .route(
            "/orgs/{org_id}/wa-accounts",
            get(library::list_accounts).post(library::create_account),
        )
        .route("/orgs/{org_id}/wa-accounts/{id}", patch(library::set_speed))
        .route("/orgs/{org_id}/wa-accounts/{id}/qr", get(library::qr))
        .route(
            "/orgs/{org_id}/templates",
            get(library::list_templates).post(library::create_template),
        )
        .route(
            "/orgs/{org_id}/templates/{id}",
            delete(library::delete_template),
        )
        .route(
            "/orgs/{org_id}/quick-replies",
            get(library::list_quick).post(library::create_quick),
        )
        .route(
            "/orgs/{org_id}/quick-replies/{id}",
            delete(library::delete_quick),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/pause",
            post(campaigns::pause),
        )
        .route(
            "/orgs/{org_id}/campaigns/{id}/resume",
            post(campaigns::resume),
        )
        .route("/agent-templates", get(agents::templates))
        .route(
            "/orgs/{org_id}/agents",
            get(agents::list).post(agents::create),
        )
        .route(
            "/orgs/{org_id}/agents/{id}",
            put(agents::update).delete(agents::delete),
        )
        .route("/orgs/{org_id}/voices", get(agents::voices))
        .route("/orgs/{org_id}/calls", get(agents::calls))
        .route(
            "/orgs/{org_id}/compliance",
            get(agents::get_compliance).put(agents::put_compliance),
        )
        .route("/payments/config", get(settings::payment_config))
        .route(
            "/orgs/{org_id}/payments/order",
            post(settings::create_order),
        )
        .route(
            "/orgs/{org_id}/payments/verify",
            post(settings::verify_payment),
        )
        .route("/orgs/{org_id}/voice/setup", get(voice::setup))
        .route("/orgs/{org_id}/voice/numbers", post(voice::add_number))
        .route(
            "/orgs/{org_id}/voice/numbers/{id}",
            delete(voice::delete_number),
        )
        .route(
            "/orgs/{org_id}/voice/clips",
            post(voice::upload_clip).layer(axum::extract::DefaultBodyLimit::max(9 * 1024 * 1024)),
        )
        .route(
            "/orgs/{org_id}/voice/clips/{id}",
            delete(voice::delete_clip),
        )
        .route("/orgs/{org_id}/voice/clips/{id}/url", get(voice::clip_url))
        .route("/orgs/{org_id}/voice/script", post(voice::write_script))
        .route(
            "/orgs/{org_id}/voice/campaigns",
            get(voice::list).post(voice::create),
        )
        .route("/orgs/{org_id}/voice/campaigns/{id}", get(voice::detail))
        .route(
            "/orgs/{org_id}/voice/campaigns/{id}/pause",
            post(voice::pause),
        )
        .route(
            "/orgs/{org_id}/voice/campaigns/{id}/resume",
            post(voice::resume),
        )
        .route(
            "/orgs/{org_id}/voice/campaigns/{id}/stop",
            post(voice::stop),
        )
        .route("/invites/accept", post(orgs::accept_invite))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}
