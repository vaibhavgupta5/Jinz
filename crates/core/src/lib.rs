//! Shared basics: ids, money, phone numbers, IST time, errors.

pub mod error;
pub mod id;
pub mod money;
pub mod phone;
pub mod time;

pub use error::{Error, Result};
pub use id::new_id;
pub use money::Paise;
pub use phone::E164;
