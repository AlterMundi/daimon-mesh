//! Request types, validation and the Blender cleanup job plan.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Smallest accepted triangle budget for a cleanup.
pub const MIN_TARGET_TRIS: u32 = 12;
/// Largest accepted triangle budget for a cleanup.
pub const MAX_TARGET_TRIS: u32 = 2_000_000;
/// Largest number of anchors one cleanup may add.
const MAX_ANCHORS: usize = 256;

/// Errors reported by the domain core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// The request failed validation.
    InvalidInput(String),
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(detail) => write!(f, "invalid input: {detail}"),
        }
    }
}

impl std::error::Error for CoreError {}

fn invalid(detail: impl Into<String>) -> CoreError {
    CoreError::InvalidInput(detail.into())
}

/// Remeshing applied before decimation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Remesh {
    /// Keep topology; only decimate. Preserves UVs and materials.
    #[default]
    None,
    /// Voxel remesh (watertight, uniform). Good for messy generated meshes.
    Voxel,
    /// Quadriflow quad remesh; falls back to voxel on non-manifold input.
    Quadriflow,
}

/// How mesh objects are grouped before cleanup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Merge {
    /// Keep each object (and its material); split the budget by triangle share.
    #[default]
    PerObject,
    /// Join every mesh into one object first.
    Join,
}

/// UV handling after cleanup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UvMode {
    /// Keep existing UVs; Smart UV Project when they were lost or remeshed.
    #[default]
    Auto,
    /// Always Smart UV Project.
    Smart,
    /// Keep whatever survives; never unwrap.
    Keep,
}

/// Surface snapping for an anchor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Snap {
    /// Place exactly at the given point.
    #[default]
    None,
    /// Move to the nearest point on the cleaned surface.
    Surface,
}

/// Orientation for an anchor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// Identity rotation.
    #[default]
    None,
    /// Local +Y (glTF up) follows the surface normal; needs `snap: surface`.
    Normal,
}

/// One named anchor (an empty node in the output GLB).
///
/// Give exactly one of `position` (glTF metres, Y up) or `bbox`
/// (normalised `[x, y, z]` within the cleaned mesh bounds, 0..1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorSpec {
    /// Node name, `[A-Za-z0-9_.-]{1,63}`, unique in the request.
    pub name: String,
    /// Absolute glTF position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f64; 3]>,
    /// Normalised position within the bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f64; 3]>,
    /// Surface snapping.
    #[serde(default)]
    pub snap: Snap,
    /// Orientation.
    #[serde(default)]
    pub align: Align,
    /// Display size of the empty in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Extra properties copied to the node's glTF `extras`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<serde_json::Map<String, Value>>,
}

/// Cleanup options shared by `cleanup` and `generate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CleanupOptions {
    /// Triangle budget for the whole output.
    pub target_tris: u32,
    /// Remeshing before decimation.
    #[serde(default)]
    pub remesh: Remesh,
    /// Object grouping.
    #[serde(default)]
    pub merge: Merge,
    /// Keep empties already present in the input.
    #[serde(default = "default_true")]
    pub keep_existing_anchors: bool,
    /// Anchors to add.
    #[serde(default)]
    pub anchors: Vec<AnchorSpec>,
    /// Smooth-by-angle threshold in degrees.
    #[serde(default = "default_angle")]
    pub smooth_angle_deg: f64,
    /// UV handling.
    #[serde(default)]
    pub uv: UvMode,
    /// Voxel size in metres; automatic (bounds diagonal / 160) when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voxel_size: Option<f64>,
}

fn default_true() -> bool {
    true
}

fn default_angle() -> f64 {
    35.0
}

/// Input of the `cleanup` action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CleanupInput {
    /// Source GLB (read only).
    pub input: String,
    /// Output GLB path.
    pub output: String,
    /// Cleanup options.
    #[serde(flatten)]
    pub options: CleanupOptions,
}

/// Input of the `generate` action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenerateInput {
    /// Reference image (PNG/JPEG/WebP).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Text prompt (backends may run text-to-image first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Output GLB path.
    pub output: String,
    /// Backend: `fixture`, `service` or `fal`; defaults to configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    /// Seed; derived from the inputs when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// Optional cleanup applied to the raw result (written as `<stem>.low.glb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup: Option<CleanupOptions>,
    /// Render preview PNG, viewer page and A2UI surface for the final GLB.
    #[serde(default)]
    pub preview: bool,
}

/// Input of the `preview` action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewInput {
    /// GLB to preview.
    pub input: String,
    /// Image size in pixels.
    #[serde(default = "default_size")]
    pub size: [u32; 2],
    /// Draw a wireframe overlay.
    #[serde(default = "default_true")]
    pub wireframe: bool,
    /// Render engine: `auto`, `workbench` or `cycles`.
    #[serde(default = "default_engine")]
    pub engine: String,
    /// Surface language: `es` or `en`.
    #[serde(default = "default_lang")]
    pub lang: String,
}

fn default_size() -> [u32; 2] {
    [800, 600]
}

fn default_engine() -> String {
    "auto".to_owned()
}

fn default_lang() -> String {
    "es".to_owned()
}

/// Files written beside a GLB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sidecar {
    /// Cleanup report JSON.
    pub report: String,
    /// Preview PNG.
    pub png: String,
    /// Standalone viewer page.
    pub viewer: String,
    /// A2UI surface messages.
    pub surface: String,
}

/// Sidecar paths for a GLB path (`x.glb` → `x.report.json`, ...).
pub fn sidecar(glb: &str) -> Sidecar {
    let stem = glb.strip_suffix(".glb").unwrap_or(glb);
    Sidecar {
        report: format!("{stem}.report.json"),
        png: format!("{stem}.preview.png"),
        viewer: format!("{stem}.viewer.html"),
        surface: format!("{stem}.a2ui.json"),
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn require_glb(path: &str, field: &str) -> Result<(), CoreError> {
    if path.trim().is_empty() {
        return Err(invalid(format!("{field} is required")));
    }
    if !path.to_ascii_lowercase().ends_with(".glb") {
        return Err(invalid(format!("{field} must be a .glb path")));
    }
    Ok(())
}

/// Validates cleanup options.
///
/// # Errors
///
/// Returns [`CoreError::InvalidInput`] describing the first violated rule.
pub fn validate_options(options: &CleanupOptions) -> Result<(), CoreError> {
    if !(MIN_TARGET_TRIS..=MAX_TARGET_TRIS).contains(&options.target_tris) {
        return Err(invalid(format!(
            "target_tris must be within {MIN_TARGET_TRIS}..={MAX_TARGET_TRIS}"
        )));
    }
    if !(0.0..=180.0).contains(&options.smooth_angle_deg) {
        return Err(invalid("smooth_angle_deg must be within 0..=180"));
    }
    if let Some(size) = options.voxel_size {
        if !(size.is_finite() && size > 0.0) {
            return Err(invalid("voxel_size must be a positive number"));
        }
    }
    if options.anchors.len() > MAX_ANCHORS {
        return Err(invalid(format!("at most {MAX_ANCHORS} anchors")));
    }
    let mut seen = std::collections::BTreeSet::new();
    for anchor in &options.anchors {
        if !valid_name(&anchor.name) {
            return Err(invalid(format!(
                "anchor name {:?} must match [A-Za-z0-9_.-]{{1,63}}",
                anchor.name
            )));
        }
        if !seen.insert(anchor.name.as_str()) {
            return Err(invalid(format!("duplicate anchor name {:?}", anchor.name)));
        }
        match (anchor.position, anchor.bbox) {
            (Some(p), None) if p.iter().all(|v| v.is_finite()) => {}
            (None, Some(b)) if b.iter().all(|v| (0.0..=1.0).contains(v)) => {}
            (None, Some(_)) => {
                return Err(invalid(format!(
                    "anchor {:?}: bbox components must be within 0..=1",
                    anchor.name
                )))
            }
            _ => {
                return Err(invalid(format!(
                    "anchor {:?}: give exactly one finite position or bbox",
                    anchor.name
                )))
            }
        }
        if anchor.align == Align::Normal && anchor.snap != Snap::Surface {
            return Err(invalid(format!(
                "anchor {:?}: align normal requires snap surface",
                anchor.name
            )));
        }
        if let Some(size) = anchor.size {
            if !(size.is_finite() && size > 0.0) {
                return Err(invalid(format!(
                    "anchor {:?}: size must be positive",
                    anchor.name
                )));
            }
        }
    }
    Ok(())
}

/// Validates a cleanup request.
///
/// # Errors
///
/// Returns [`CoreError::InvalidInput`] for bad paths or options.
pub fn validate_cleanup(input: &CleanupInput) -> Result<(), CoreError> {
    require_glb(&input.input, "input")?;
    require_glb(&input.output, "output")?;
    if input.input == input.output {
        return Err(invalid(
            "output must differ from input (sources are read only)",
        ));
    }
    validate_options(&input.options)
}

/// Validates a generate request.
///
/// # Errors
///
/// Returns [`CoreError::InvalidInput`] when neither image nor prompt is
/// given, the prompt is too long, or the output/cleanup is invalid.
pub fn validate_generate(input: &GenerateInput) -> Result<(), CoreError> {
    let has_image = input.image.as_deref().is_some_and(|s| !s.trim().is_empty());
    let has_prompt = input
        .prompt
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    if !has_image && !has_prompt {
        return Err(invalid("give an image, a prompt, or both"));
    }
    if input
        .prompt
        .as_deref()
        .is_some_and(|p| p.chars().count() > 2000)
    {
        return Err(invalid("prompt must be at most 2000 characters"));
    }
    require_glb(&input.output, "output")?;
    if let Some(cleanup) = &input.cleanup {
        validate_options(cleanup)?;
    }
    Ok(())
}

/// Parses an anchor spec document: a JSON array or `{"anchors": [...]}`.
///
/// # Errors
///
/// Returns [`CoreError::InvalidInput`] when the document has neither shape.
pub fn parse_anchor_file(value: &Value) -> Result<Vec<AnchorSpec>, CoreError> {
    let list = match value {
        Value::Array(_) => value.clone(),
        Value::Object(map) => map
            .get("anchors")
            .cloned()
            .ok_or_else(|| invalid("anchor spec object needs an \"anchors\" array"))?,
        _ => {
            return Err(invalid(
                "anchor spec must be an array or {\"anchors\": [...]}",
            ))
        }
    };
    serde_json::from_value(list).map_err(|err| invalid(format!("anchor spec: {err}")))
}

/// Builds the job JSON consumed by `blender/cleanup.py`.
pub fn blender_cleanup_job(input: &CleanupInput, report: &str) -> Value {
    let options = &input.options;
    json!({
        "input": input.input,
        "output": input.output,
        "report": report,
        "target_tris": options.target_tris,
        "remesh": options.remesh,
        "merge": options.merge,
        "keep_existing_anchors": options.keep_existing_anchors,
        "anchors": options.anchors,
        "smooth_angle_deg": options.smooth_angle_deg,
        "uv": options.uv,
        "voxel_size": options.voxel_size,
        "min_part_tris": MIN_TARGET_TRIS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(value: Value) -> CleanupOptions {
        serde_json::from_value(value).expect("options decode")
    }

    #[test]
    fn defaults_are_conservative() {
        let o = options(json!({"target_tris": 500}));
        assert_eq!(o.remesh, Remesh::None);
        assert_eq!(o.merge, Merge::PerObject);
        assert!(o.keep_existing_anchors);
        assert_eq!(o.uv, UvMode::Auto);
        assert!(validate_options(&o).is_ok());
    }

    #[test]
    fn rejects_out_of_range_budget() {
        assert!(validate_options(&options(json!({"target_tris": 3}))).is_err());
    }

    #[test]
    fn anchor_rules() {
        let ok = options(json!({"target_tris": 100, "anchors": [
            {"name": "anchor_top", "bbox": [0.5, 1.0, 0.5], "snap": "surface", "align": "normal"},
            {"name": "socket.L", "position": [0.0, 1.0, 0.0]}
        ]}));
        assert!(validate_options(&ok).is_ok());
        let dup = options(json!({"target_tris": 100, "anchors": [
            {"name": "a", "position": [0, 0, 0]}, {"name": "a", "position": [0, 0, 0]}
        ]}));
        assert!(validate_options(&dup).is_err());
        let both = options(json!({"target_tris": 100, "anchors": [
            {"name": "a", "position": [0, 0, 0], "bbox": [0, 0, 0]}
        ]}));
        assert!(validate_options(&both).is_err());
        let bad_name = options(json!({"target_tris": 100, "anchors": [
            {"name": "has space", "position": [0, 0, 0]}
        ]}));
        assert!(validate_options(&bad_name).is_err());
        let unsnapped = options(json!({"target_tris": 100, "anchors": [
            {"name": "a", "bbox": [0, 0, 0], "align": "normal"}
        ]}));
        assert!(validate_options(&unsnapped).is_err());
        let outside = options(json!({"target_tris": 100, "anchors": [
            {"name": "a", "bbox": [0, 1.5, 0]}
        ]}));
        assert!(validate_options(&outside).is_err());
    }

    #[test]
    fn cleanup_paths_must_be_distinct_glb() {
        let mut input: CleanupInput = serde_json::from_value(
            json!({"input": "a.glb", "output": "b.glb", "target_tris": 100}),
        )
        .expect("decode");
        assert!(validate_cleanup(&input).is_ok());
        input.output = "a.glb".into();
        assert!(validate_cleanup(&input).is_err());
        input.output = "b.obj".into();
        assert!(validate_cleanup(&input).is_err());
    }

    #[test]
    fn generate_needs_image_or_prompt() {
        let none: GenerateInput =
            serde_json::from_value(json!({"output": "x.glb"})).expect("decode");
        assert!(validate_generate(&none).is_err());
        let prompt: GenerateInput =
            serde_json::from_value(json!({"output": "x.glb", "prompt": "casco orgánico"}))
                .expect("decode");
        assert!(validate_generate(&prompt).is_ok());
    }

    #[test]
    fn anchor_file_shapes() {
        let list = json!([{"name": "a", "position": [0, 0, 0]}]);
        assert_eq!(parse_anchor_file(&list).expect("array").len(), 1);
        let wrapped = json!({"anchors": list});
        assert_eq!(parse_anchor_file(&wrapped).expect("object").len(), 1);
        assert!(parse_anchor_file(&json!(3)).is_err());
    }

    #[test]
    fn job_carries_options() {
        let input: CleanupInput = serde_json::from_value(json!({
            "input": "a.glb", "output": "b.glb", "target_tris": 640, "remesh": "voxel"
        }))
        .expect("decode");
        let job = blender_cleanup_job(&input, "b.report.json");
        assert_eq!(job["target_tris"], json!(640));
        assert_eq!(job["remesh"], json!("voxel"));
        assert_eq!(job["merge"], json!("per_object"));
        assert_eq!(job["report"], json!("b.report.json"));
    }

    #[test]
    fn sidecar_paths() {
        let s = sidecar("out/rib.low.glb");
        assert_eq!(s.report, "out/rib.low.report.json");
        assert_eq!(s.png, "out/rib.low.preview.png");
        assert_eq!(s.viewer, "out/rib.low.viewer.html");
        assert_eq!(s.surface, "out/rib.low.a2ui.json");
    }
}
