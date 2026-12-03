//! Effects for daimon-mesh and the single action table.
//!
//! `mesh-core` stays IO-free; this crate reads configuration from the
//! environment, runs headless Blender with deadlines, talks to generation
//! backends and writes outputs. The CLI and MCP surfaces enumerate
//! [`ACTIONS`], so one entry here is one subcommand and one MCP tool.

pub mod backends;
pub mod process;

use backends::{FalBackend, FixtureBackend, ServiceBackend};
use mesh_core::{
    blender_cleanup_job, fnv1a64, glb_json_chunk, parse_anchor_file, sidecar, validate_cleanup,
    validate_generate, BackendKind, CleanupInput, GenerateBackend, GenerateInput, GenerateRequest,
    PreviewInput,
};
use mesh_ui::{a2ui_surface, viewer_html, AnchorView, PreviewView};
use process::{run_bounded, Scratch};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Default model for the hosted fal backend (endpoint id; unverified).
pub const DEFAULT_FAL_MODEL: &str = "fal-ai/trellis-2";

/// Runtime failure surfaced to the CLI/MCP caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError(pub String);

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RuntimeError {}

fn err(detail: impl std::fmt::Display) -> RuntimeError {
    RuntimeError(detail.to_string())
}

/// Runtime configuration, normally read from the environment.
#[derive(Debug, Clone)]
pub struct Config {
    /// Blender executable (`DAIMON_MESH_BLENDER`, default `blender`).
    pub blender: PathBuf,
    /// Directory holding cleanup.py and preview.py (`DAIMON_MESH_SCRIPTS`).
    pub scripts: PathBuf,
    /// Default backend (`DAIMON_MESH_BACKEND`).
    pub backend: Option<String>,
    /// GPU service base URL (`DAIMON_MESH_SERVICE_URL`).
    pub service_url: Option<String>,
    /// fal key (file named by `DAIMON_MESH_FAL_KEY_FILE`, else `FAL_KEY`).
    pub fal_key: Option<String>,
    /// fal model endpoint (`DAIMON_MESH_FAL_MODEL`).
    pub fal_model: String,
    /// Per-step timeout (`DAIMON_MESH_TIMEOUT_SECS`, default 900).
    pub timeout: Duration,
    /// Engine used when a preview asks for `auto` (`DAIMON_MESH_PREVIEW_ENGINE`).
    pub preview_engine: Option<String>,
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn default_scripts() -> PathBuf {
    if let Some(dir) = env_nonempty("DAIMON_MESH_SCRIPTS") {
        return PathBuf::from(dir);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            for candidate in [
                bin.join("../share/daimon-mesh/blender"),
                bin.join("blender"),
            ] {
                if candidate.join("cleanup.py").is_file() {
                    return candidate;
                }
            }
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blender")
}

impl Config {
    /// Reads the configuration from the environment.
    pub fn from_env() -> Self {
        let fal_key = env_nonempty("DAIMON_MESH_FAL_KEY_FILE")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty())
            .or_else(|| env_nonempty("FAL_KEY"));
        Self {
            blender: env_nonempty("DAIMON_MESH_BLENDER")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("blender")),
            scripts: default_scripts(),
            backend: env_nonempty("DAIMON_MESH_BACKEND"),
            service_url: env_nonempty("DAIMON_MESH_SERVICE_URL"),
            fal_key,
            fal_model: env_nonempty("DAIMON_MESH_FAL_MODEL")
                .unwrap_or_else(|| DEFAULT_FAL_MODEL.to_owned()),
            timeout: Duration::from_secs(
                env_nonempty("DAIMON_MESH_TIMEOUT_SECS")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(900),
            ),
            preview_engine: env_nonempty("DAIMON_MESH_PREVIEW_ENGINE"),
        }
    }

    fn backend(&self, kind: BackendKind) -> Box<dyn GenerateBackend> {
        match kind {
            BackendKind::Fixture => Box::new(FixtureBackend),
            BackendKind::Service => Box::new(ServiceBackend {
                url: self.service_url.clone(),
                timeout: self.timeout,
            }),
            BackendKind::Fal => Box::new(FalBackend {
                key: self.fal_key.clone(),
                model: self.fal_model.clone(),
                timeout: self.timeout,
            }),
        }
    }

    /// Chooses the backend: explicit name, configured default, then the
    /// first configured real backend. Never silently falls back to the fixture.
    fn select_backend(&self, explicit: Option<&str>) -> Result<BackendKind, RuntimeError> {
        if let Some(name) = explicit.or(self.backend.as_deref()) {
            return BackendKind::parse(name)
                .ok_or_else(|| err(format!("unknown backend {name:?}")));
        }
        if self.service_url.is_some() {
            return Ok(BackendKind::Service);
        }
        if self.fal_key.is_some() {
            return Ok(BackendKind::Fal);
        }
        Err(err(
            "no generation backend is configured on this body (set DAIMON_MESH_SERVICE_URL or a \
             fal key); pass backend \"fixture\" for a wiring test",
        ))
    }
}

/// Handler signature shared by every action.
pub type ActionHandler = fn(&Config, &Value) -> Result<Value, RuntimeError>;

/// One entry of the shared action table.
#[derive(Debug, Clone, Copy)]
pub struct ActionDef {
    /// CLI subcommand and MCP tool name.
    pub name: &'static str,
    /// Description for help and `tools/list`.
    pub description: &'static str,
    /// JSON Schema provider for the input.
    pub input_schema: fn() -> Value,
    /// Handler.
    pub handler: ActionHandler,
}

/// The single action table shared by the CLI and MCP surfaces.
pub const ACTIONS: &[ActionDef] = &[
    ActionDef {
        name: "generate",
        description: "Generate a GLB from an image and/or text prompt through the selected backend; \
                      optionally clean it to low poly with anchors and render a preview.",
        input_schema: generate_schema,
        handler: generate_handler,
    },
    ActionDef {
        name: "cleanup",
        description: "Retopologise/decimate a GLB to a triangle budget with headless Blender \
                      (optional voxel/quadriflow remesh, smooth normals, UVs) and add named anchor empties.",
        input_schema: cleanup_schema,
        handler: cleanup_handler,
    },
    ActionDef {
        name: "preview",
        description: "Render a preview PNG of a GLB (wireframe + anchor markers) and write a \
                      model-viewer page and an A2UI surface beside it.",
        input_schema: preview_schema,
        handler: preview_handler,
    },
    ActionDef {
        name: "backends",
        description: "List generation backends and Blender availability on this body.",
        input_schema: empty_schema,
        handler: backends_handler,
    },
];

/// Looks up an action.
pub fn find_action(name: &str) -> Option<&'static ActionDef> {
    ACTIONS.iter().find(|a| a.name == name)
}

/// Invokes an action by name.
///
/// # Errors
///
/// Returns [`RuntimeError`] for unknown actions, invalid input or failed effects.
pub fn invoke_action(config: &Config, name: &str, input: &Value) -> Result<Value, RuntimeError> {
    let action = find_action(name).ok_or_else(|| err(format!("unknown action: {name}")))?;
    let empty = json!({});
    (action.handler)(config, if input.is_null() { &empty } else { input })
}

fn anchor_schema() -> Value {
    json!({
        "type": "object",
        "required": ["name"],
        "properties": {
            "name": {"type": "string", "pattern": "^[A-Za-z0-9_.-]{1,63}$"},
            "position": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3,
                         "description": "glTF metres, Y up"},
            "bbox": {"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1},
                     "minItems": 3, "maxItems": 3, "description": "normalised within the cleaned bounds"},
            "snap": {"enum": ["none", "surface"]},
            "align": {"enum": ["none", "normal"]},
            "size": {"type": "number"},
            "extras": {"type": "object"}
        },
        "additionalProperties": false
    })
}

fn cleanup_properties() -> Value {
    json!({
        "target_tris": {"type": "integer", "minimum": mesh_core::MIN_TARGET_TRIS,
                        "maximum": mesh_core::MAX_TARGET_TRIS},
        "remesh": {"enum": ["none", "voxel", "quadriflow"]},
        "merge": {"enum": ["per_object", "join"]},
        "keep_existing_anchors": {"type": "boolean"},
        "anchors": {"type": "array", "items": anchor_schema()},
        "anchors_file": {"type": "string", "description": "JSON file: array or {\"anchors\": [...]}"},
        "smooth_angle_deg": {"type": "number", "minimum": 0, "maximum": 180},
        "uv": {"enum": ["auto", "smart", "keep"]},
        "voxel_size": {"type": "number", "exclusiveMinimum": 0}
    })
}

fn cleanup_schema() -> Value {
    let mut props = cleanup_properties();
    props["input"] = json!({"type": "string", "description": "source .glb (read only)"});
    props["output"] = json!({"type": "string", "description": "output .glb"});
    json!({"type": "object", "required": ["input", "output", "target_tris"],
           "properties": props, "additionalProperties": false})
}

fn generate_schema() -> Value {
    json!({
        "type": "object",
        "required": ["output"],
        "properties": {
            "image": {"type": "string", "description": "reference image path"},
            "prompt": {"type": "string", "maxLength": 2000},
            "output": {"type": "string", "description": "raw output .glb"},
            "backend": {"enum": ["fixture", "service", "fal"]},
            "seed": {"type": "integer", "minimum": 0},
            "cleanup": {"type": "object", "required": ["target_tris"], "properties": cleanup_properties(),
                        "additionalProperties": false},
            "preview": {"type": "boolean"}
        },
        "additionalProperties": false
    })
}

fn preview_schema() -> Value {
    json!({
        "type": "object",
        "required": ["input"],
        "properties": {
            "input": {"type": "string"},
            "size": {"type": "array", "items": {"type": "integer", "minimum": 64, "maximum": 2048},
                     "minItems": 2, "maxItems": 2},
            "wireframe": {"type": "boolean"},
            "engine": {"enum": ["auto", "workbench", "cycles"]},
            "lang": {"enum": ["es", "en"]}
        },
        "additionalProperties": false
    })
}

fn empty_schema() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

/// Rejects keys a schema does not declare (serde flatten would ignore them).
fn reject_unknown(input: &Value, schema: &Value) -> Result<(), RuntimeError> {
    let (Some(map), Some(props)) = (input.as_object(), schema["properties"].as_object()) else {
        return Err(err("input must be a JSON object"));
    };
    for key in map.keys() {
        if !props.contains_key(key) {
            return Err(err(format!("unknown field {key:?}")));
        }
    }
    Ok(())
}

/// Replaces `anchors_file` with the anchors it contains (appended).
fn expand_anchor_file(options: &mut Value) -> Result<(), RuntimeError> {
    let Some(obj) = options.as_object_mut() else {
        return Ok(());
    };
    let Some(path) = obj.remove("anchors_file") else {
        return Ok(());
    };
    let path = path
        .as_str()
        .ok_or_else(|| err("anchors_file must be a string"))?;
    let text = std::fs::read_to_string(path).map_err(|e| err(format!("anchors_file: {e}")))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| err(format!("anchors_file: {e}")))?;
    let extra = parse_anchor_file(&doc).map_err(err)?;
    let list = obj.entry("anchors").or_insert_with(|| json!([]));
    let arr = list
        .as_array_mut()
        .ok_or_else(|| err("anchors must be an array"))?;
    for anchor in extra {
        arr.push(serde_json::to_value(anchor).map_err(err)?);
    }
    Ok(())
}

fn ensure_parent(path: &str) -> Result<(), RuntimeError> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| err(format!("create {}: {e}", parent.display())))?;
        }
    }
    Ok(())
}

fn run_blender(config: &Config, script: &str, job: &Value, tag: &str) -> Result<(), RuntimeError> {
    let script_path = config.scripts.join(script);
    if !script_path.is_file() {
        return Err(err(format!(
            "Blender script {script} not found; set DAIMON_MESH_SCRIPTS to the repo's blender/ directory"
        )));
    }
    let scratch = Scratch::new(tag).map_err(err)?;
    let job_path = scratch.path().join("job.json");
    std::fs::write(&job_path, job.to_string()).map_err(|e| err(format!("job file: {e}")))?;
    let mut cmd = Command::new(&config.blender);
    cmd.args([
        "-b",
        "--factory-startup",
        "--python-exit-code",
        "1",
        "--python",
    ])
    .arg(&script_path)
    .arg("--")
    .arg(&job_path);
    let outcome = run_bounded(
        cmd,
        &scratch.path().join("blender.log"),
        config.timeout,
        None,
    )
    .map_err(err)?;
    if outcome.success {
        Ok(())
    } else {
        Err(err(format!(
            "{}\n{}",
            outcome.status,
            outcome.log_tail.trim()
        )))
    }
}

fn read_json(path: &str) -> Result<Value, RuntimeError> {
    let text = std::fs::read_to_string(path).map_err(|e| err(format!("read {path}: {e}")))?;
    serde_json::from_str(&text).map_err(|e| err(format!("parse {path}: {e}")))
}

fn cleanup_handler(config: &Config, input: &Value) -> Result<Value, RuntimeError> {
    reject_unknown(input, &cleanup_schema())?;
    let mut input = input.clone();
    expand_anchor_file(&mut input)?;
    let typed: CleanupInput =
        serde_json::from_value(input).map_err(|e| err(format!("invalid input: {e}")))?;
    run_cleanup(config, &typed)
}

fn run_cleanup(config: &Config, typed: &CleanupInput) -> Result<Value, RuntimeError> {
    validate_cleanup(typed).map_err(err)?;
    if !Path::new(&typed.input).is_file() {
        return Err(err(format!("input not found: {}", typed.input)));
    }
    ensure_parent(&typed.output)?;
    let report_path = sidecar(&typed.output).report;
    let job = blender_cleanup_job(typed, &report_path);
    run_blender(config, "cleanup.py", &job, "cleanup")?;
    let bytes = std::fs::read(&typed.output).map_err(|e| err(format!("output: {e}")))?;
    if glb_json_chunk(&bytes).is_none() {
        return Err(err("Blender wrote an invalid GLB"));
    }
    let mut report = read_json(&report_path)?;
    report["report"] = json!(report_path);
    report["bytes"] = json!(bytes.len());
    Ok(report)
}

fn preview_handler(config: &Config, input: &Value) -> Result<Value, RuntimeError> {
    reject_unknown(input, &preview_schema())?;
    let typed: PreviewInput =
        serde_json::from_value(input.clone()).map_err(|e| err(format!("invalid input: {e}")))?;
    run_preview(config, &typed)
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn run_preview(config: &Config, typed: &PreviewInput) -> Result<Value, RuntimeError> {
    if !typed.input.to_ascii_lowercase().ends_with(".glb") || !Path::new(&typed.input).is_file() {
        return Err(err(format!(
            "input must be an existing .glb: {}",
            typed.input
        )));
    }
    if typed.size.iter().any(|s| !(64..=2048).contains(s)) {
        return Err(err("size must be within 64..=2048 pixels"));
    }
    let paths = sidecar(&typed.input);
    let engine = match (typed.engine.as_str(), &config.preview_engine) {
        ("auto", Some(configured)) => configured.clone(),
        (chosen, _) => chosen.to_owned(),
    };
    let render_report = format!("{}.render.json", paths.png.trim_end_matches(".png"));
    let job = json!({
        "input": typed.input, "output": paths.png, "size": typed.size,
        "wireframe": typed.wireframe, "anchors": true, "engine": engine,
        "report": render_report,
    });
    run_blender(config, "preview.py", &job, "preview")?;
    let render = read_json(&render_report)?;
    let _ = std::fs::remove_file(&render_report);
    let anchors: Vec<AnchorView> = render["anchor_positions"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    let p = a["position"].as_array()?;
                    Some(AnchorView {
                        name: a["name"].as_str()?.to_owned(),
                        position: [
                            p.first()?.as_f64()?,
                            p.get(1)?.as_f64()?,
                            p.get(2)?.as_f64()?,
                        ],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let glb_file = file_name(&typed.input);
    let view = PreviewView {
        title: glb_file.trim_end_matches(".glb").to_owned(),
        glb_file,
        png_file: file_name(&paths.png),
        viewer_file: file_name(&paths.viewer),
        tris: render["tris"].as_u64(),
        anchors,
        other_anchors: Vec::new(),
        lang: typed.lang.clone(),
    };
    std::fs::write(&paths.viewer, viewer_html(&view)).map_err(|e| err(format!("viewer: {e}")))?;
    let surface = a2ui_surface(&view, &format!("mesh-preview-{}", view.title));
    let text = serde_json::to_string_pretty(&surface).map_err(err)?;
    std::fs::write(&paths.surface, text).map_err(|e| err(format!("surface: {e}")))?;
    Ok(json!({
        "png": paths.png, "viewer": paths.viewer, "surface": paths.surface,
        "engine": render["engine"], "tris": render["tris"], "anchors": render["anchors"],
        "seconds": render["seconds"],
    }))
}

fn generate_handler(config: &Config, input: &Value) -> Result<Value, RuntimeError> {
    reject_unknown(input, &generate_schema())?;
    let mut input = input.clone();
    if let Some(cleanup) = input.get_mut("cleanup") {
        reject_unknown(cleanup, &json!({"properties": cleanup_properties()}))?;
        expand_anchor_file(cleanup)?;
    }
    let typed: GenerateInput =
        serde_json::from_value(input).map_err(|e| err(format!("invalid input: {e}")))?;
    validate_generate(&typed).map_err(err)?;
    let kind = config.select_backend(typed.backend.as_deref())?;
    let image = match typed.image.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| err(format!("image {path}: {e}")))?;
            Some((PathBuf::from(path), fnv1a64(&bytes)))
        }
        None => None,
    };
    let prompt = typed.prompt.clone().filter(|p| !p.trim().is_empty());
    let seed = typed.seed.unwrap_or_else(|| {
        let mut material = image
            .as_ref()
            .map(|(_, h)| h.to_le_bytes().to_vec())
            .unwrap_or_default();
        material.extend(prompt.as_deref().unwrap_or("").as_bytes());
        fnv1a64(&material) & 0x7fff_ffff
    });
    let request = GenerateRequest {
        image: image.map(|(p, _)| p),
        prompt,
        seed,
    };
    ensure_parent(&typed.output)?;
    let backend = config.backend(kind);
    let receipt = backend
        .generate(&request, Path::new(&typed.output))
        .map_err(err)?;
    let bytes = std::fs::read(&typed.output).map_err(|e| err(format!("output: {e}")))?;
    if glb_json_chunk(&bytes).is_none() {
        let _ = std::fs::remove_file(&typed.output);
        return Err(err("backend returned something that is not a valid GLB"));
    }
    let mut result = json!({ "output": typed.output, "seed": seed, "receipt": receipt });
    let mut final_glb = typed.output.clone();
    if let Some(options) = typed.cleanup {
        let low = format!("{}.low.glb", typed.output.trim_end_matches(".glb"));
        let cleanup = CleanupInput {
            input: typed.output.clone(),
            output: low.clone(),
            options,
        };
        result["cleanup"] = run_cleanup(config, &cleanup)?;
        final_glb = low;
    }
    if typed.preview {
        let preview = PreviewInput {
            input: final_glb,
            size: [800, 600],
            wireframe: true,
            engine: "auto".into(),
            lang: "es".into(),
        };
        result["preview"] = run_preview(config, &preview)?;
    }
    Ok(result)
}

fn backends_handler(config: &Config, input: &Value) -> Result<Value, RuntimeError> {
    reject_unknown(input, &empty_schema())?;
    let list: Vec<Value> = BackendKind::ALL
        .iter()
        .map(|kind| {
            let (available, detail) = config.backend(*kind).availability();
            json!({"backend": kind.name(), "available": available, "detail": detail})
        })
        .collect();
    let blender = Command::new(&config.blender)
        .args(["-b", "--factory-startup", "--version"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(str::to_owned)
        });
    Ok(json!({
        "backends": list,
        "default": config.select_backend(None).map(BackendKind::name).ok(),
        "blender": blender,
        "scripts_found": config.scripts.join("cleanup.py").is_file(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config {
            blender: PathBuf::from("blender"),
            scripts: default_scripts(),
            backend: None,
            service_url: None,
            fal_key: None,
            fal_model: DEFAULT_FAL_MODEL.into(),
            timeout: Duration::from_secs(5),
            preview_engine: None,
        }
    }

    #[test]
    fn table_has_the_four_actions() {
        let names: Vec<&str> = ACTIONS.iter().map(|a| a.name).collect();
        assert_eq!(names, ["generate", "cleanup", "preview", "backends"]);
        for action in ACTIONS {
            assert_eq!((action.input_schema)()["type"], json!("object"));
        }
    }

    #[test]
    fn no_silent_fixture_fallback() {
        let e = config().select_backend(None).expect_err("must refuse");
        assert!(e.0.contains("no generation backend"));
        assert_eq!(
            config().select_backend(Some("fixture")),
            Ok(BackendKind::Fixture)
        );
        let mut c = config();
        c.service_url = Some("http://127.0.0.1:1".into());
        assert_eq!(c.select_backend(None), Ok(BackendKind::Service));
    }

    #[test]
    fn rejects_unknown_fields() {
        let e = invoke_action(
            &config(),
            "cleanup",
            &json!({
                "input": "a.glb", "output": "b.glb", "target_tris": 100, "targt": 1
            }),
        )
        .expect_err("unknown field");
        assert!(e.0.contains("targt"));
    }

    #[test]
    fn generate_fixture_without_blender() {
        let scratch = Scratch::new("gen-test").expect("scratch");
        let out = scratch.path().join("blob.glb");
        let value = invoke_action(
            &config(),
            "generate",
            &json!({
                "prompt": "costilla orgánica", "backend": "fixture",
                "output": out.to_string_lossy()
            }),
        )
        .expect("fixture generate");
        assert_eq!(value["receipt"]["backend"], json!("fixture"));
        assert!(out.is_file());
    }

    #[test]
    fn anchors_file_is_expanded() {
        let scratch = Scratch::new("anchors-test").expect("scratch");
        let path = scratch.path().join("a.json");
        std::fs::write(
            &path,
            r#"{"anchors": [{"name": "top", "bbox": [0.5, 1, 0.5]}]}"#,
        )
        .expect("write");
        let mut options = json!({"target_tris": 10, "anchors_file": path.to_string_lossy()});
        expand_anchor_file(&mut options).expect("expand");
        assert_eq!(options["anchors"][0]["name"], json!("top"));
        assert!(options.get("anchors_file").is_none());
    }
}
