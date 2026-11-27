use axum::{http::StatusCode, response::IntoResponse, response::Response, Json};
use jinz_db::DbError;
use serde_json::json;

#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict(&'static str),
    BadRequest(String),
    ServiceUnavailable(String),
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::Unauthorized => {
                (StatusCode::UNAUTHORIZED, "Please log in again.".to_string())
            }
            ApiError::Forbidden => (
                StatusCode::FORBIDDEN,
                "You do not have access to do this.".to_string(),
            ),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "Not found.".to_string()),
            ApiError::Conflict(m) => (StatusCode::CONFLICT, m.to_string()),
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::ServiceUnavailable(m) => (StatusCode::SERVICE_UNAVAILABLE, m),
            ApiError::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong on our side.".to_string(),
            ),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

impl From<DbError> for ApiError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::NotFound => ApiError::NotFound,
            DbError::Conflict => ApiError::Conflict("That already exists."),
            DbError::Sql(err) => {
                tracing::error!(error = %err, "database error");
                ApiError::Internal
            }
        }
    }
}
