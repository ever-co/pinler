// SPDX-License-Identifier: Apache-2.0
//! Refusals and failures as problem documents.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::DbErr;

/// The media type of a problem.
pub const PROBLEM_MEDIA_TYPE: &str = "application/problem+json";

/// What a handler returns.
pub type ApiResult<T> = Result<T, ApiError>;

/// A refusal or a failure. The caller reads the problem; the log gets what must not leave the server.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    /// What the caller reads.
    pub problem: Box<Problem>,
    /// What the log gets beside it.
    pub log: Option<String>,
    /// In how many seconds the same request may work.
    pub retry_after: Option<u64>,
}

impl ApiError {
    /// A failure nobody but the operator can do something about. The caller reads the general sentence.
    #[must_use]
    pub fn internal(error: impl std::fmt::Display) -> Self {
        Self {
            problem: Box::new(Problem::internal()),
            log: Some(error.to_string()),
            retry_after: None,
        }
    }

    /// Adds a line for the log.
    #[must_use]
    pub fn log(mut self, error: impl std::fmt::Display) -> Self {
        self.log = Some(error.to_string());
        self
    }

    /// Says in how many seconds the same request may work.
    #[must_use]
    pub const fn retry_after(mut self, seconds: u64) -> Self {
        self.retry_after = Some(seconds);
        self
    }
}

impl From<Problem> for ApiError {
    fn from(problem: Problem) -> Self {
        Self {
            problem: Box::new(problem),
            log: None,
            retry_after: None,
        }
    }
}

impl From<DbErr> for ApiError {
    fn from(error: DbErr) -> Self {
        Self::internal(error)
    }
}

/// A service of another module or a plugin did not answer. The caller reads its sentence, when it has one for people.
impl From<CallError> for ApiError {
    fn from(error: CallError) -> Self {
        let log = format!("{}: {}", error.code, error.log);
        let Some(sentence) = error.person else {
            return Self::internal(log);
        };
        let problem = Problem::unavailable("not_available", sentence);
        Self {
            retry_after: error.wait_seconds,
            ..Self::from(problem).log(log)
        }
    }
}

/// The line for the log, left on the response for the part of the server that writes it.
#[derive(Debug, Clone)]
pub struct FailureLog(pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.problem.status);
        let status = status.unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut response = (status, axum::Json(self.problem)).into_response();
        let headers = response.headers_mut();
        let media_type = HeaderValue::from_static(PROBLEM_MEDIA_TYPE);
        headers.insert(header::CONTENT_TYPE, media_type);
        if let Some(seconds) = self.retry_after {
            headers.insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        if let Some(log) = self.log {
            response.extensions_mut().insert(FailureLog(log));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_keeps_its_cause_from_the_caller() {
        let failure = ApiError::from(DbErr::Custom("secret table".to_owned()));
        let body = serde_json::to_string(&failure.problem).expect("a problem");
        assert!(!body.contains("secret table"), "{body}");
        let response = failure.into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(response.headers()[header::CONTENT_TYPE], PROBLEM_MEDIA_TYPE);
        let log = response.extensions().get::<FailureLog>().expect("a line");
        assert!(log.0.contains("secret table"));
    }
}
