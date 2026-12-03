//! End-to-end smoke: fixture generate → Blender cleanup with anchors → preview.
//!
//! Needs Blender. Skips when none is found unless DAIMON_MESH_REQUIRE_BLENDER=1
//! (CI sets it, so a missing Blender fails there instead of passing silently).

use mesh_core::glb_json_chunk;
use mesh_runtime::{invoke_action, process::Scratch, Config};
use serde_json::{json, Value};

fn blender_or_skip(config: &Config) -> bool {
    let found = std::process::Command::new(&config.blender)
        .args(["-b", "--factory-startup", "--version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !found {
        assert!(
            std::env::var("DAIMON_MESH_REQUIRE_BLENDER").as_deref() != Ok("1"),
            "Blender is required (DAIMON_MESH_REQUIRE_BLENDER=1) but was not found"
        );
        eprintln!("skipping: Blender not found");
    }
    found
}

fn node_names(glb: &[u8]) -> Vec<String> {
    let json = glb_json_chunk(glb).expect("valid GLB");
    json["nodes"]
        .as_array()
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|n| n["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn generate_cleanup_preview_chain() {
    let config = Config::from_env();
    if !blender_or_skip(&config) {
        return;
    }
    let scratch = Scratch::new("smoke").expect("scratch");
    let raw = scratch.path().join("blob.glb");
    let raw = raw.to_string_lossy();
    let result: Value = invoke_action(
        &config,
        "generate",
        &json!({
            "prompt": "costilla orgánica", "backend": "fixture", "output": raw,
            "cleanup": {
                "target_tris": 600, "remesh": "voxel",
                "anchors": [
                    {"name": "anchor_top", "bbox": [0.5, 1.0, 0.5], "snap": "surface", "align": "normal"},
                    {"name": "anchor_origin", "position": [0.0, 0.0, 0.0], "extras": {"role": "floor"}}
                ]
            },
            "preview": true
        }),
    )
    .unwrap_or_else(|e| panic!("chain failed: {e}"));

    let cleanup = &result["cleanup"];
    let after = cleanup["tris_after"].as_u64().expect("tris_after");
    assert!(after <= 630, "decimated to {after} > budget");
    assert!(after >= 100, "decimated suspiciously far: {after}");
    assert!(cleanup["tris_before"].as_u64().expect("before") > after);
    assert_eq!(cleanup["anchors_added"][0]["snapped"], json!(true));

    let low = std::fs::read(scratch.path().join("blob.low.glb")).expect("low glb");
    let names = node_names(&low);
    assert!(names.iter().any(|n| n == "anchor_top"), "nodes: {names:?}");
    assert!(
        names.iter().any(|n| n == "anchor_origin"),
        "nodes: {names:?}"
    );

    let preview = &result["preview"];
    let png = std::fs::read(preview["png"].as_str().expect("png")).expect("png bytes");
    assert_eq!(&png[1..4], b"PNG");
    let surface: Value = serde_json::from_str(
        &std::fs::read_to_string(preview["surface"].as_str().expect("surface")).expect("surface"),
    )
    .expect("surface json");
    assert_eq!(surface[0]["version"], json!("1.0"));
    let html = std::fs::read_to_string(preview["viewer"].as_str().expect("viewer")).expect("html");
    assert!(html.contains("anchor_top"));
}

#[test]
fn cleanup_keeps_existing_anchors_and_materials() {
    let config = Config::from_env();
    if !blender_or_skip(&config) {
        return;
    }
    let scratch = Scratch::new("smoke-keep").expect("scratch");
    let first = scratch
        .path()
        .join("first.glb")
        .to_string_lossy()
        .into_owned();
    let second = scratch
        .path()
        .join("second.glb")
        .to_string_lossy()
        .into_owned();
    invoke_action(
        &config,
        "generate",
        &json!({"prompt": "casco", "backend": "fixture", "output": first}),
    )
    .expect("fixture");
    let with_anchor = scratch
        .path()
        .join("with.glb")
        .to_string_lossy()
        .into_owned();
    invoke_action(
        &config,
        "cleanup",
        &json!({"input": first, "output": with_anchor, "target_tris": 2000,
                "anchors": [{"name": "socket_a", "bbox": [0, 0, 0]}]}),
    )
    .expect("first cleanup");
    let report = invoke_action(
        &config,
        "cleanup",
        &json!({"input": with_anchor, "output": second, "target_tris": 300}),
    )
    .expect("second cleanup");
    assert_eq!(report["anchors_kept"], json!(["socket_a"]));
    assert_eq!(report["parts"][0]["materials"], json!(["fixture_clay"]));
    assert!(report["tris_after"].as_u64().expect("after") <= 315);
}
