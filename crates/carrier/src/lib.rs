//! Telephony behind a trait so the first carrier (Plivo) can be swapped for another.
//! The real Plivo client needs an account and is not built yet; `FakeCarrier` is for dev/tests.

use std::sync::Mutex;

#[derive(Debug, thiserror::Error)]
pub enum CarrierError {
    #[error("carrier rejected the call: {0}")]
    Rejected(String),
    #[error("carrier unavailable")]
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundCall<'a> {
    pub from_e164: &'a str,
    pub to_e164: &'a str,
    /// Where the carrier should connect the audio stream / webhooks.
    pub answer_url: &'a str,
}

pub trait Carrier: Send + Sync {
    /// Starts a call, returns the carrier's call id.
    fn place_call(
        &self,
        call: &OutboundCall<'_>,
    ) -> impl std::future::Future<Output = Result<String, CarrierError>> + Send;
    fn hang_up(
        &self,
        carrier_call_id: &str,
    ) -> impl std::future::Future<Output = Result<(), CarrierError>> + Send;
}

#[derive(Default)]
pub struct FakeCarrier {
    pub placed: Mutex<Vec<(String, String)>>,
    pub fail_numbers: Vec<String>,
}

impl Carrier for FakeCarrier {
    async fn place_call(&self, c: &OutboundCall<'_>) -> Result<String, CarrierError> {
        if self.fail_numbers.iter().any(|n| n == c.to_e164) {
            return Err(CarrierError::Rejected("number unreachable".into()));
        }
        let mut p = self.placed.lock().unwrap();
        p.push((c.from_e164.to_string(), c.to_e164.to_string()));
        Ok(format!("call-{}", p.len()))
    }
    async fn hang_up(&self, _id: &str) -> Result<(), CarrierError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fake_carrier_places_and_rejects() {
        let f = FakeCarrier {
            fail_numbers: vec!["+919999999999".into()],
            ..Default::default()
        };
        let ok = OutboundCall {
            from_e164: "+911",
            to_e164: "+912",
            answer_url: "x",
        };
        assert_eq!(f.place_call(&ok).await.unwrap(), "call-1");
        let bad = OutboundCall {
            to_e164: "+919999999999",
            ..ok
        };
        assert!(f.place_call(&bad).await.is_err());
    }
}
