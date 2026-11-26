use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid phone number: {0}")]
    InvalidPhone(String),
    #[error("not found")]
    NotFound,
    #[error("not allowed")]
    Forbidden,
    #[error("{0}")]
    Invalid(String),
    #[error("internal error: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;
