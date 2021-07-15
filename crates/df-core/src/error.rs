use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Machine-readable error categories returned across CLI, HTTP API, and evidence bundles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidConfig,
    InvalidInput,
    UnsupportedVersion,
    CoordinateOutOfBounds,
    CoordinateFrameMismatch,
    PolicyRejectedEnforcement,
    PolicyExpiredFeed,
    PolicyUntrustedSource,
    PolicyFabricatedHazard,
    PolicyPrivacyViolation,
    GraphIntegrityError,
    NoLegalRoute,
    TollCapExceeded,
    DeadlineInfeasible,
    CacheRevisionMismatch,
    OfflineUnavailable,
    IoFailure,
    SerializationFailure,
    VerificationFailed,
}

impl ErrorCode {
    /// Returns the HTTP status code associated with this error category.
    pub fn http_status(self) -> u16 {
        match self {
            Self::InvalidConfig
            | Self::InvalidInput
            | Self::UnsupportedVersion
            | Self::CoordinateOutOfBounds
            | Self::CoordinateFrameMismatch => 400,
            Self::PolicyRejectedEnforcement
            | Self::PolicyExpiredFeed
            | Self::PolicyUntrustedSource
            | Self::PolicyFabricatedHazard
            | Self::PolicyPrivacyViolation => 422,
            Self::NoLegalRoute | Self::TollCapExceeded | Self::DeadlineInfeasible => 404,
            Self::OfflineUnavailable => 503,
            Self::CacheRevisionMismatch
            | Self::GraphIntegrityError
            | Self::IoFailure
            | Self::SerializationFailure
            | Self::VerificationFailed => 500,
        }
    }

    /// Returns whether an operator or caller can safely retry after fixing inputs.
    pub fn is_recoverable(self) -> bool {
        !matches!(
            self,
            Self::GraphIntegrityError | Self::VerificationFailed | Self::IoFailure
        )
    }
}

/// Typed domain error carrying code, detail, and actionable recovery hint.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[error("[{code:?}] {message}")]
pub struct DfError {
    pub code: ErrorCode,
    pub message: String,
    pub hint: Option<String>,
}

impl DfError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn invalid_config(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidConfig, message)
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn policy_rejected(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, message)
    }

    pub fn no_legal_route(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NoLegalRoute, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IoFailure, message)
    }

    pub fn verification(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::VerificationFailed, message)
    }
}

impl From<std::io::Error> for DfError {
    fn from(err: std::io::Error) -> Self {
        Self::new(ErrorCode::IoFailure, err.to_string())
    }
}

impl From<serde_json::Error> for DfError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(ErrorCode::SerializationFailure, err.to_string())
    }
}

pub type DfResult<T> = Result<T, DfError>;

/// Structured status record emitted in CLI JSON mode and API error responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedErrorPayload {
    pub status: String,
    pub code: ErrorCode,
    pub http_status: u16,
    pub recoverable: bool,
    pub message: String,
    pub hint: Option<String>,
}

impl From<&DfError> for TypedErrorPayload {
    fn from(err: &DfError) -> Self {
        Self {
            status: "error".to_string(),
            code: err.code,
            http_status: err.code.http_status(),
            recoverable: err.code.is_recoverable(),
            message: err.message.clone(),
            hint: err.hint.clone(),
        }
    }
}
