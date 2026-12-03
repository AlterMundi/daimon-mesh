//! Typed, IO-free domain core for daimon-mesh.
//!
//! This crate reads no files, opens no sockets and spawns no processes. It
//! defines the request types shared by the CLI and MCP surfaces, validates
//! them, turns cleanup requests into the JSON job consumed by the headless
//! Blender script, declares the pluggable [`GenerateBackend`] trait and
//! synthesises the deterministic fixture mesh used by tests and CI.

mod backend;
mod fixture;
mod model;

pub use backend::{BackendError, BackendKind, GenerateBackend, GenerateReceipt, GenerateRequest};
pub use fixture::{fixture_glb, fnv1a64, glb_json_chunk};
pub use model::{
    blender_cleanup_job, parse_anchor_file, sidecar, validate_cleanup, validate_generate,
    validate_options, Align, AnchorSpec, CleanupInput, CleanupOptions, CoreError, GenerateInput,
    Merge, PreviewInput, Remesh, Sidecar, Snap, UvMode, MAX_TARGET_TRIS, MIN_TARGET_TRIS,
};
