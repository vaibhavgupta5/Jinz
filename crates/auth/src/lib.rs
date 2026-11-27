//! Verifying Supabase access tokens and deciding what each role may do.

use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("missing or malformed token")]
    Missing,
    #[error("invalid or expired token")]
    Invalid,
}

/// The parts of a Supabase access token we use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub exp: u64,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub aud: Option<serde_json::Value>,
}

enum Keys {
    Secret(DecodingKey),
    Jwks(JwkSet),
}

pub struct JwtVerifier {
    keys: Keys,
}

impl JwtVerifier {
    /// Legacy Supabase projects sign with a shared HS256 secret.
    pub fn from_hs256_secret(secret: &[u8]) -> Self {
        Self {
            keys: Keys::Secret(DecodingKey::from_secret(secret)),
        }
    }

    /// Newer projects publish public keys at a JWKS URL; pass the fetched JSON here.
    pub fn from_jwks_json(json: &str) -> Result<Self, AuthError> {
        let set: JwkSet = serde_json::from_str(json).map_err(|_| AuthError::Invalid)?;
        Ok(Self {
            keys: Keys::Jwks(set),
        })
    }

    pub fn verify(&self, token: &str) -> Result<Claims, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError::Missing)?;
        let (key, alg) = match &self.keys {
            Keys::Secret(k) => (k.clone(), Algorithm::HS256),
            Keys::Jwks(set) => {
                let kid = header.kid.as_deref().ok_or_else(|| {
                    tracing::warn!("token rejected: no kid in header");
                    AuthError::Invalid
                })?;
                let jwk = set.find(kid).ok_or_else(|| {
                    tracing::warn!(kid, "token rejected: kid not in JWKS file (key rotated? re-download supabase/jwks.json)");
                    AuthError::Invalid
                })?;
                let key = DecodingKey::from_jwk(jwk).map_err(|_| AuthError::Invalid)?;
                // Only asymmetric algorithms are accepted for JWKS keys.
                match header.alg {
                    Algorithm::RS256 | Algorithm::ES256 | Algorithm::EdDSA => (key, header.alg),
                    other => {
                        tracing::warn!(alg = ?other, "token rejected: algorithm not allowed with JWKS");
                        return Err(AuthError::Invalid);
                    }
                }
            }
        };
        let mut v = Validation::new(alg);
        v.set_audience(&["authenticated"]);
        v.set_required_spec_claims(&["exp", "sub", "aud"]);
        decode::<Claims>(token, &key, &v)
            .map(|d| d.claims)
            .map_err(|e| {
                tracing::warn!(reason = ?e.kind(), alg = ?alg, "token rejected");
                AuthError::Invalid
            })
    }
}

/// Pull the token out of an `Authorization: Bearer ...` header value.
pub fn bearer_token(header: Option<&str>) -> Result<&str, AuthError> {
    header
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or(AuthError::Missing)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Marketer,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Invite people, change roles.
    ManageTeam,
    /// Billing, AI keys, compliance, phone numbers, WhatsApp numbers.
    ManageSettings,
    /// Campaigns, automations, audiences, agents, library.
    ManageMarketing,
    /// Inbox, contacts, calls.
    Work,
    /// Read anything in the org that is not owner/admin-only.
    View,
}

impl Role {
    pub fn can(self, p: Permission) -> bool {
        use Permission::*;
        use Role::*;
        matches!(
            (self, p),
            (_, View)
                | (Owner | Admin | Marketer | Agent, Work)
                | (Owner | Admin | Marketer, ManageMarketing)
                | (Owner | Admin, ManageSettings | ManageTeam)
        )
    }

    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "owner" => Some(Role::Owner),
            "admin" => Some(Role::Admin),
            "marketer" => Some(Role::Marketer),
            "agent" => Some(Role::Agent),
            _ => None,
        }
    }

    /// Only an owner can hand out the owner role.
    pub fn can_grant(self, target: Role) -> bool {
        match self {
            Role::Owner => true,
            Role::Admin => target != Role::Owner,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{encode, EncodingKey, Header};
    use std::time::{SystemTime, UNIX_EPOCH};

    const SECRET: &[u8] = b"test-secret-test-secret-test-secret";

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn token(exp: u64, aud: &str, secret: &[u8]) -> String {
        let claims = serde_json::json!({
            "sub": Uuid::nil().to_string(), "exp": exp, "aud": aud, "email": "a@x.com"
        });
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret),
        )
        .unwrap()
    }

    #[test]
    fn accepts_valid_token() {
        let v = JwtVerifier::from_hs256_secret(SECRET);
        let c = v
            .verify(&token(now() + 60, "authenticated", SECRET))
            .unwrap();
        assert_eq!(c.sub, Uuid::nil());
        assert_eq!(c.email.as_deref(), Some("a@x.com"));
    }

    #[test]
    fn rejects_expired_wrong_audience_and_wrong_secret() {
        let v = JwtVerifier::from_hs256_secret(SECRET);
        assert!(v
            .verify(&token(now() - 3600, "authenticated", SECRET))
            .is_err());
        assert!(v.verify(&token(now() + 60, "anon", SECRET)).is_err());
        assert!(v
            .verify(&token(
                now() + 60,
                "authenticated",
                b"another-secret-another-secret-xx"
            ))
            .is_err());
        assert!(v.verify("garbage").is_err());
    }

    #[test]
    fn bearer_parsing() {
        assert_eq!(bearer_token(Some("Bearer abc")), Ok("abc"));
        assert_eq!(bearer_token(Some("Basic abc")), Err(AuthError::Missing));
        assert_eq!(bearer_token(Some("Bearer ")), Err(AuthError::Missing));
        assert_eq!(bearer_token(None), Err(AuthError::Missing));
    }

    #[test]
    fn role_matrix() {
        use Permission::*;
        assert!(Role::Owner.can(ManageTeam));
        assert!(Role::Admin.can(ManageSettings));
        assert!(!Role::Marketer.can(ManageSettings));
        assert!(Role::Marketer.can(ManageMarketing));
        assert!(!Role::Agent.can(ManageMarketing));
        assert!(Role::Agent.can(Work));
        assert!(Role::Agent.can(View));
        assert!(!Role::Agent.can(ManageTeam));
    }

    #[test]
    fn granting_roles() {
        assert!(Role::Owner.can_grant(Role::Owner));
        assert!(Role::Admin.can_grant(Role::Marketer));
        assert!(!Role::Admin.can_grant(Role::Owner));
        assert!(!Role::Marketer.can_grant(Role::Agent));
    }

    #[test]
    fn rejects_garbage_jwks() {
        assert!(JwtVerifier::from_jwks_json("not json").is_err());
    }
}
