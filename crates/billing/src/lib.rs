//! Pure billing helpers: GST, Razorpay signature checks, cost estimates. Amounts are paise.

use hmac::{Hmac, Mac};
use jinz_core::money::Paise;
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// GST rate, 18%. ⚠ VERIFY with an accountant before launch (SPEC §19).
pub const GST_PERCENT: i64 = 18;

/// A top-up of `total` paise includes GST. Returns (credit, gst) where credit + gst == total.
/// Credit is what lands in the wallet; GST is what the invoice shows as tax.
pub fn split_gst(total: Paise) -> (Paise, Paise) {
    let gst = (total.0 * GST_PERCENT + (100 + GST_PERCENT) / 2) / (100 + GST_PERCENT);
    (Paise(total.0 - gst), Paise(gst))
}

fn hmac_hex(secret: &[u8], msg: &[u8]) -> String {
    let mut m = Hmac::<Sha256>::new_from_slice(secret).expect("any key length");
    m.update(msg);
    hex::encode(m.finalize().into_bytes())
}

/// Verify a Razorpay webhook: `X-Razorpay-Signature` is HMAC-SHA256 of the raw body.
pub fn verify_webhook(secret: &[u8], raw_body: &[u8], signature_hex: &str) -> bool {
    let want = hmac_hex(secret, raw_body);
    want.as_bytes()
        .ct_eq(signature_hex.trim().as_bytes())
        .into()
}

/// Verify the checkout callback: HMAC of "order_id|payment_id".
pub fn verify_checkout(
    secret: &[u8],
    order_id: &str,
    payment_id: &str,
    signature_hex: &str,
) -> bool {
    let want = hmac_hex(secret, format!("{order_id}|{payment_id}").as_bytes());
    want.as_bytes()
        .ct_eq(signature_hex.trim().as_bytes())
        .into()
}

pub fn sign_for_tests(secret: &[u8], msg: &[u8]) -> String {
    hmac_hex(secret, msg)
}

/// Cost of one WhatsApp message in paise. Platform fee only; WhatsApp itself is free to us.
pub fn wa_message_cost(per_message_paise: i64, count: u64) -> Paise {
    Paise(per_message_paise * count as i64)
}

/// Seconds are billed per started minute, minimum one minute.
pub fn billed_minutes(seconds: u32) -> u32 {
    seconds.max(1).div_ceil(60)
}

pub fn call_cost(per_min_paise: i64, seconds: u32) -> Paise {
    Paise(per_min_paise * billed_minutes(seconds) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gst_split_adds_back_up() {
        for total in [11_800, 100_000, 59_900, 1, 99_999] {
            let (c, g) = split_gst(Paise(total));
            assert_eq!(c.0 + g.0, total);
        }
        let (c, g) = split_gst(Paise(11_800));
        assert_eq!((c.0, g.0), (10_000, 1_800));
    }

    #[test]
    fn webhook_signature_checks() {
        let body = br#"{"event":"payment.captured"}"#;
        let sig = sign_for_tests(b"whsec", body);
        assert!(verify_webhook(b"whsec", body, &sig));
        assert!(!verify_webhook(b"other", body, &sig));
        assert!(!verify_webhook(b"whsec", b"{}", &sig));
        assert!(!verify_webhook(b"whsec", body, ""));
    }

    #[test]
    fn checkout_signature_checks() {
        let sig = sign_for_tests(b"s", b"order_1|pay_1");
        assert!(verify_checkout(b"s", "order_1", "pay_1", &sig));
        assert!(!verify_checkout(b"s", "order_1", "pay_2", &sig));
    }

    #[test]
    fn calls_bill_per_started_minute() {
        assert_eq!(billed_minutes(0), 1);
        assert_eq!(billed_minutes(60), 1);
        assert_eq!(billed_minutes(61), 2);
        assert_eq!(call_cost(100, 125), Paise(300));
    }
}
