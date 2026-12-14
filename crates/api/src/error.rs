//! The error envelope of `contracts/schemas/error.schema.json`.
//!
//! One item → `{"error":{...}}`; several (HTTP 422 field errors) → `{"errors":[...]}`.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::json;
use tp_store::StoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorItem {
    pub code: &'static str,
    pub field: Option<String>,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

impl ErrorItem {
    pub fn new(code: &'static str, field: Option<&str>, message: impl Into<String>) -> Self {
        ErrorItem {
            code,
            field: field.map(str::to_string),
            retryable: false,
            message: Some(message.into()),
            retry_after_ms: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub items: Vec<ErrorItem>,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn one(status: StatusCode, item: ErrorItem) -> Self {
        ApiError {
            status,
            items: vec![item],
        }
    }
    pub fn new(
        status: StatusCode,
        code: &'static str,
        field: Option<&str>,
        msg: impl Into<String>,
    ) -> Self {
        Self::one(status, ErrorItem::new(code, field, msg))
    }
    pub fn retryable(mut self, retry_after_ms: Option<u64>) -> Self {
        for i in &mut self.items {
            i.retryable = true;
            i.retry_after_ms = retry_after_ms;
        }
        self
    }
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", None, "Not found.")
    }
    /// 400 `invalid_request`: malformed JSON.
    pub fn bad_json(e: impl std::fmt::Display) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            None,
            format!("Malformed JSON body: {e}"),
        )
    }
    /// 422 `invalid_request` on a field.
    pub fn invalid(field: Option<&str>, msg: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            field,
            msg,
        )
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!(error = %e, "internal error");
        // `internal` is not a contract code; the closest stable, retryable code is used.
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "model_unavailable",
            None,
            "Temporary server error; retry shortly.",
        )
        .retryable(Some(1000))
    }
    /// 422 with one or many field errors.
    pub fn fields(items: Vec<ErrorItem>) -> Self {
        ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            items,
        }
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        match &e {
            StoreError::NotFound => ApiError::not_found(),
            StoreError::StaleRevision { current } => ApiError::new(
                StatusCode::CONFLICT,
                "stale_revision",
                None,
                format!("Stale revision; the current revision is {current}."),
            ),
            StoreError::IdempotencyConflict => ApiError::new(
                StatusCode::CONFLICT,
                "idempotency_conflict",
                Some("Idempotency-Key"),
                "This Idempotency-Key was already used with a different request body.",
            ),
            StoreError::Pending { state } => {
                let err = ApiError::new(
                    StatusCode::CONFLICT,
                    "pending",
                    None,
                    format!("The run is {state}; its result is not available."),
                );
                if state.is_terminal() {
                    err
                } else {
                    err.retryable(Some(1000))
                }
            }
            StoreError::Terminal { state } => ApiError::new(
                StatusCode::CONFLICT,
                "invalid_request",
                None,
                format!("The run is already {state}."),
            ),
            StoreError::Invalid(msg) => ApiError::invalid(None, msg.clone()),
            StoreError::Fixture(_) | StoreError::Db(_) => ApiError::internal(&e),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = if self.items.len() == 1 {
            json!({ "error": self.items[0] })
        } else {
            json!({ "errors": self.items })
        };
        let retry_secs = self
            .items
            .iter()
            .filter_map(|i| i.retry_after_ms)
            .max()
            .map(|ms| ms.div_ceil(1000));
        let mut resp = (self.status, axum::Json(body)).into_response();
        if let Some(s) = retry_secs
            && let Ok(v) = HeaderValue::from_str(&s.to_string())
        {
            resp.headers_mut().insert(header::RETRY_AFTER, v);
        }
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        resp
    }
}
