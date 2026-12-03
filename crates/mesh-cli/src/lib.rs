//! Command-line surface for daimon-mesh.
//!
//! Subcommands come from `mesh_runtime::ACTIONS`. Arguments are either
//! `--json '{...}'` or `--flag value` pairs (kebab-case → snake_case),
//! merged into one JSON input. Results are pretty JSON on stdout.
//!
//! ```text
//! mesh generate --image sheet.png --output out/helmet.glb --target-tris 3000 --anchors anchors.json --preview
//! mesh cleanup --input raw.glb --output low.glb --target-tris 800 --remesh voxel --anchors anchors.json
//! mesh preview --input low.glb --lang en
//! ```

use mesh_runtime::{find_action, invoke_action, Config, ACTIONS};
use serde_json::{json, Map, Value};

/// CLI failure with its exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    /// Message for stderr.
    pub message: String,
    /// Process exit code.
    pub exit_code: i32,
}

fn usage_error(message: String) -> CliError {
    CliError {
        message,
        exit_code: 2,
    }
}

/// Cleanup option names that `generate` nests under `cleanup`.
const CLEANUP_KEYS: &[&str] = &[
    "target_tris",
    "remesh",
    "merge",
    "keep_existing_anchors",
    "anchors",
    "anchors_file",
    "smooth_angle_deg",
    "uv",
    "voxel_size",
];

/// Usage text built from the action table.
pub fn usage() -> String {
    let mut text =
        String::from("Usage: mesh <action> [--flag value ...] [--json '<input>']\n\nActions:\n");
    for action in ACTIONS {
        text.push_str(&format!("  {:<9} {}\n", action.name, action.description));
    }
    text.push_str(
        "\nFlags map to input fields (--target-tris 800 → target_tris). A flag without a value\n\
         is true. --anchors takes a JSON file (array or {\"anchors\": [...]}) or inline JSON.\n\
         `mesh --list` prints every action with its JSON Schema.\n",
    );
    text
}

fn property_type(schema: &Value, key: &str) -> Option<String> {
    let prop = &schema["properties"][key];
    if let Some(t) = prop["type"].as_str() {
        return Some(t.to_owned());
    }
    prop.get("enum").map(|_| "string".to_owned())
}

fn parse_flags(action: &str, schema: &Value, args: &[String]) -> Result<Value, CliError> {
    let mut map = Map::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let Some(flag) = arg.strip_prefix("--") else {
            return Err(usage_error(format!(
                "unexpected argument {arg:?}\n\n{}",
                usage()
            )));
        };
        let next = args.get(i + 1).filter(|v| !v.starts_with("--"));
        if flag == "json" {
            let raw = next.ok_or_else(|| usage_error("--json needs a value".into()))?;
            let value: Value = serde_json::from_str(raw)
                .map_err(|e| usage_error(format!("invalid --json input: {e}")))?;
            let obj = value
                .as_object()
                .ok_or_else(|| usage_error("--json must be an object".into()))?;
            for (k, v) in obj {
                map.insert(k.clone(), v.clone());
            }
            i += 2;
            continue;
        }
        let key = flag.replace('-', "_");
        let value = match next {
            None => {
                i += 1;
                Value::Bool(true)
            }
            Some(raw) => {
                i += 2;
                if key == "anchors" {
                    match serde_json::from_str::<Value>(raw) {
                        Ok(v) if v.is_array() || v.is_object() => {
                            v.get("anchors").cloned().unwrap_or(v)
                        }
                        _ => {
                            map.insert("anchors_file".into(), json!(raw));
                            continue;
                        }
                    }
                } else {
                    let nested = action == "generate" && CLEANUP_KEYS.contains(&key.as_str());
                    let lookup = if nested {
                        &schema["properties"]["cleanup"]
                    } else {
                        schema
                    };
                    if property_type(lookup, &key).as_deref() == Some("string") {
                        json!(raw)
                    } else {
                        serde_json::from_str(raw).unwrap_or_else(|_| json!(raw))
                    }
                }
            }
        };
        map.insert(key, value);
    }
    if action == "generate" {
        let mut cleanup = map
            .remove("cleanup")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        for key in CLEANUP_KEYS {
            if let Some(v) = map.remove(*key) {
                cleanup.insert((*key).to_owned(), v);
            }
        }
        if !cleanup.is_empty() {
            map.insert("cleanup".into(), Value::Object(cleanup));
        }
    }
    Ok(Value::Object(map))
}

/// Executes one CLI invocation (args exclude the program name).
///
/// # Errors
///
/// Returns [`CliError`] with exit code 2 for usage errors and 1 for failures.
pub fn execute(config: &Config, args: &[String]) -> Result<String, CliError> {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => Ok(usage()),
        Some("--list") => {
            let table: Vec<Value> = ACTIONS
                .iter()
                .map(|a| json!({"name": a.name, "description": a.description, "inputSchema": (a.input_schema)()}))
                .collect();
            Ok(serde_json::to_string_pretty(&table).unwrap_or_default())
        }
        Some(name) => {
            let action = find_action(name)
                .ok_or_else(|| usage_error(format!("unknown action: {name}\n\n{}", usage())))?;
            let input = parse_flags(name, &(action.input_schema)(), &args[1..])?;
            let value = invoke_action(config, name, &input).map_err(|e| CliError {
                message: e.0,
                exit_code: 1,
            })?;
            Ok(serde_json::to_string_pretty(&value).unwrap_or_default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_owned()).collect()
    }

    fn schema(name: &str) -> Value {
        (find_action(name).expect("action").input_schema)()
    }

    #[test]
    fn flags_become_typed_fields() {
        let v = parse_flags(
            "cleanup",
            &schema("cleanup"),
            &args(&[
                "--input",
                "a.glb",
                "--output",
                "b.glb",
                "--target-tris",
                "800",
                "--remesh",
                "voxel",
            ]),
        )
        .expect("parse");
        assert_eq!(v["target_tris"], json!(800));
        assert_eq!(v["remesh"], json!("voxel"));
    }

    #[test]
    fn generate_nests_cleanup_and_keeps_prompts_as_strings() {
        let v = parse_flags(
            "generate",
            &schema("generate"),
            &args(&[
                "--prompt",
                "123",
                "--output",
                "x.glb",
                "--target-tris",
                "500",
                "--anchors",
                "a.json",
                "--preview",
            ]),
        )
        .expect("parse");
        assert_eq!(v["prompt"], json!("123"));
        assert_eq!(v["cleanup"]["target_tris"], json!(500));
        assert_eq!(v["cleanup"]["anchors_file"], json!("a.json"));
        assert_eq!(v["preview"], json!(true));
    }

    #[test]
    fn inline_anchor_json() {
        let v = parse_flags(
            "cleanup",
            &schema("cleanup"),
            &args(&["--anchors", r#"[{"name":"a","position":[0,0,0]}]"#]),
        )
        .expect("parse");
        assert_eq!(v["anchors"][0]["name"], json!("a"));
    }

    #[test]
    fn help_and_unknown() {
        let config = Config::from_env();
        assert!(execute(&config, &args(&["--help"]))
            .expect("help")
            .contains("cleanup"));
        assert_eq!(
            execute(&config, &args(&["nope"]))
                .expect_err("unknown")
                .exit_code,
            2
        );
    }
}
