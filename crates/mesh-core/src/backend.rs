//! The pluggable generation backend contract.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Known backend kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    /// Deterministic CPU fixture (no model). For tests, CI and wiring checks.
    Fixture,
    /// The daimon-mesh GPU service contract (`POST /v1/generate`).
    Service,
    /// A hosted queue API (fal.ai). Requires the operator's key.
    Fal,
}

impl BackendKind {
    /// Every kind, in display order.
    pub const ALL: [Self; 3] = [Self::Fixture, Self::Service, Self::Fal];

    /// Parses a backend name.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "fixture" => Some(Self::Fixture),
            "service" | "local" | "gpu" => Some(Self::Service),
            "fal" | "hosted" => Some(Self::Fal),
            _ => None,
        }
    }

    /// Canonical name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fixture => "fixture",
            Self::Service => "service",
            Self::Fal => "fal",
        }
    }
}

/// One generation request handed to a backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateRequest {
    /// Reference image path, if any.
    pub image: Option<PathBuf>,
    /// Text prompt, if any.
    pub prompt: Option<String>,
    /// Seed.
    pub seed: u64,
}

/// What a backend reports after writing a GLB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenerateReceipt {
    /// Backend name.
    pub backend: String,
    /// Model identifier as reported by the backend.
    pub model: String,
    /// Wall-clock seconds observed by the caller.
    pub seconds: f64,
    /// Bytes written.
    pub bytes: u64,
    /// Peak VRAM in MiB when the backend reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_peak_mib: Option<u64>,
    /// Free-form, user-safe notes (no credentials or private endpoints).
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Backend failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The backend is not configured on this body (missing URL, key, ...).
    NotConfigured(String),
    /// The request is not supported by this backend.
    Unsupported(String),
    /// The backend ran and failed.
    Failed(String),
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured(d) => write!(f, "backend not configured: {d}"),
            Self::Unsupported(d) => write!(f, "unsupported request: {d}"),
            Self::Failed(d) => write!(f, "backend failed: {d}"),
        }
    }
}

impl std::error::Error for BackendError {}

/// A mesh generator: writes one GLB for one request.
///
/// Implementations live outside the core (they perform IO). The CLI and
/// MCP surfaces select one by [`BackendKind`]; adding a backend means one
/// new implementation plus one enum variant.
pub trait GenerateBackend {
    /// Backend kind.
    fn kind(&self) -> BackendKind;
    /// Whether the backend looks usable, with a user-safe reason.
    fn availability(&self) -> (bool, String);
    /// Generates a GLB at `output`.
    ///
    /// # Errors
    ///
    /// Returns [`BackendError`] when not configured, unsupported or failed.
    fn generate(
        &self,
        request: &GenerateRequest,
        output: &Path,
    ) -> Result<GenerateReceipt, BackendError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aliases() {
        assert_eq!(BackendKind::parse("GPU"), Some(BackendKind::Service));
        assert_eq!(BackendKind::parse("hosted"), Some(BackendKind::Fal));
        assert_eq!(BackendKind::parse("fixture"), Some(BackendKind::Fixture));
        assert_eq!(BackendKind::parse("nope"), None);
        for kind in BackendKind::ALL {
            assert_eq!(BackendKind::parse(kind.name()), Some(kind));
        }
    }
}
