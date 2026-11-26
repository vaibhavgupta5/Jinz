//! Envelope encryption for secrets (BYOK keys, WhatsApp session material).
//!
//! Each org has a random data key (DEK). The DEK is stored wrapped (encrypted) by a master key
//! that lives in the environment or a KMS. Secrets are encrypted with the DEK using AES-256-GCM.
//! `aad` (extra authenticated data) binds a ciphertext to where it belongs, e.g. "org:{id}:gemini",
//! so a ciphertext copied to another row will not decrypt.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::RngCore;
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

const NONCE_LEN: usize = 12;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("master key must be 32 bytes, base64 encoded")]
    BadMasterKey,
    #[error("decryption failed (wrong key, wrong context, or data was changed)")]
    Decrypt,
    #[error("wrapped key is malformed")]
    Malformed,
}

/// 32-byte key. Wiped from memory when dropped.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Key([u8; 32]);

impl Key {
    pub fn generate() -> Key {
        let mut k = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut k);
        Key(k)
    }

    /// Parse a base64 string holding exactly 32 bytes (the MASTER_KEY env var).
    pub fn from_base64(s: &str) -> Result<Key, CryptoError> {
        let mut bytes = STANDARD
            .decode(s.trim())
            .map_err(|_| CryptoError::BadMasterKey)?;
        let result = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| CryptoError::BadMasterKey);
        bytes.zeroize();
        result.map(Key)
    }

    pub fn to_base64(&self) -> String {
        STANDARD.encode(self.0)
    }
}

/// Output of encrypting a secret. Store both fields.
pub struct Sealed {
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: Vec<u8>,
}

fn cipher(key: &Key) -> Aes256Gcm {
    Aes256Gcm::new_from_slice(&key.0).expect("32 byte key")
}

pub fn encrypt(key: &Key, plaintext: &[u8], aad: &[u8]) -> Sealed {
    let mut nonce = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher(key)
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .expect("AES-GCM encryption does not fail for valid inputs");
    Sealed { nonce, ciphertext }
}

pub fn decrypt(
    key: &Key,
    nonce: &[u8],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    if nonce.len() != NONCE_LEN {
        return Err(CryptoError::Malformed);
    }
    cipher(key)
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| CryptoError::Decrypt)
}

const WRAP_AAD: &[u8] = b"jinz:dek:v1";

/// Encrypt a data key with the master key. Result is `nonce || ciphertext`.
pub fn wrap_dek(master: &Key, dek: &Key) -> Vec<u8> {
    let sealed = encrypt(master, &dek.0, WRAP_AAD);
    let mut out = sealed.nonce.to_vec();
    out.extend_from_slice(&sealed.ciphertext);
    out
}

pub fn unwrap_dek(master: &Key, wrapped: &[u8]) -> Result<Key, CryptoError> {
    if wrapped.len() <= NONCE_LEN {
        return Err(CryptoError::Malformed);
    }
    let (nonce, ct) = wrapped.split_at(NONCE_LEN);
    let mut bytes = decrypt(master, nonce, ct, WRAP_AAD)?;
    let result = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| CryptoError::Malformed);
    bytes.zeroize();
    result.map(Key)
}

/// Master key rotation: re-wrap a DEK under a new master key without touching any secrets.
pub fn rewrap_dek(old: &Key, new: &Key, wrapped: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let dek = unwrap_dek(old, wrapped)?;
    Ok(wrap_dek(new, &dek))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dek = Key::generate();
        let s = encrypt(&dek, b"sk-secret-value", b"org:1:gemini");
        let back = decrypt(&dek, &s.nonce, &s.ciphertext, b"org:1:gemini").unwrap();
        assert_eq!(back, b"sk-secret-value");
    }

    #[test]
    fn same_plaintext_gives_different_ciphertext() {
        let dek = Key::generate();
        let a = encrypt(&dek, b"x", b"");
        let b = encrypt(&dek, b"x", b"");
        assert_ne!(a.ciphertext, b.ciphertext);
        assert_ne!(a.nonce, b.nonce);
    }

    #[test]
    fn tampering_is_detected() {
        let dek = Key::generate();
        let mut s = encrypt(&dek, b"secret", b"ctx");
        s.ciphertext[0] ^= 1;
        assert!(decrypt(&dek, &s.nonce, &s.ciphertext, b"ctx").is_err());
    }

    #[test]
    fn wrong_context_or_key_fails() {
        let dek = Key::generate();
        let s = encrypt(&dek, b"secret", b"org:1");
        assert!(decrypt(&dek, &s.nonce, &s.ciphertext, b"org:2").is_err());
        assert!(decrypt(&Key::generate(), &s.nonce, &s.ciphertext, b"org:1").is_err());
    }

    #[test]
    fn dek_wrap_round_trip_and_rotation() {
        let (m1, m2) = (Key::generate(), Key::generate());
        let dek = Key::generate();
        let wrapped = wrap_dek(&m1, &dek);
        assert_eq!(
            unwrap_dek(&m1, &wrapped).unwrap().to_base64(),
            dek.to_base64()
        );
        assert!(unwrap_dek(&m2, &wrapped).is_err());

        let rotated = rewrap_dek(&m1, &m2, &wrapped).unwrap();
        assert_eq!(
            unwrap_dek(&m2, &rotated).unwrap().to_base64(),
            dek.to_base64()
        );
        assert!(unwrap_dek(&m1, &rotated).is_err());
    }

    #[test]
    fn master_key_parsing() {
        let k = Key::generate();
        assert!(Key::from_base64(&k.to_base64()).is_ok());
        assert!(Key::from_base64("not base64!!").is_err());
        assert!(Key::from_base64("c2hvcnQ=").is_err()); // too short
    }

    #[test]
    fn malformed_inputs_are_errors_not_panics() {
        let m = Key::generate();
        assert!(unwrap_dek(&m, &[1, 2, 3]).is_err());
        assert!(decrypt(&m, &[0; 5], &[0; 32], b"").is_err());
    }
}
