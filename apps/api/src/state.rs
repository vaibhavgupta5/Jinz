use crate::ApiError;
use axum::{extract::FromRequestParts, http::request::Parts};
use jinz_auth::{bearer_token, Claims, JwtVerifier, Permission, Role};
use jinz_db::Db;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub verifier: Arc<JwtVerifier>,
    /// Master key that wraps each org's data key.
    pub master: Arc<jinz_crypto::Key>,
    /// Razorpay webhook secret. Empty means webhooks are refused.
    pub webhook_secret: Arc<Vec<u8>>,
    /// Razorpay (key id, key secret). None means paying is not switched on.
    /// ADMIN_PASSWORD from the environment. Empty or missing turns the admin side off.
    pub admin_password: Option<Arc<String>>,
    /// Failed admin logins: (count, first failure time). Locks the login for a while.
    pub admin_fails: Arc<std::sync::Mutex<(u32, std::time::Instant)>>,
    pub razorpay: Option<Arc<(String, String)>>,
    /// Free credits (paise) a person gets with their first workspace. 0 turns it off.
    pub welcome_paise: i64,
}

/// The signed-in user, from a verified Supabase token.
pub struct AuthUser(pub Claims);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let header = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok());
        let token = bearer_token(header).map_err(|_| ApiError::Unauthorized)?;
        let claims = state
            .verifier
            .verify(token)
            .map_err(|_| ApiError::Unauthorized)?;
        Ok(AuthUser(claims))
    }
}

impl AppState {
    /// Check the user belongs to the org and may do `perm`. Non-members get 403, never 404,
    /// so org ids cannot be probed.
    pub async fn authorize(
        &self,
        org: Uuid,
        user: Uuid,
        perm: Permission,
    ) -> Result<Role, ApiError> {
        let role = self
            .db
            .role_of(org, user)
            .await?
            .and_then(|r| Role::parse(&r))
            .ok_or(ApiError::Forbidden)?;
        if role.can(perm) {
            Ok(role)
        } else {
            Err(ApiError::Forbidden)
        }
    }
}
