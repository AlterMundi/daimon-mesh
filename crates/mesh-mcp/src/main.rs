//! Binary entry point for `mesh-mcp`.
//!
//! Frames newline-delimited JSON-RPC messages: one request per line on
//! stdin, one response per line on stdout. Framing lives here; all request
//! behaviour lives in the library so it stays unit-testable.

use std::io::{BufRead, Write};

fn main() {
    let config = mesh_runtime::Config::from_env();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(response) = mesh_mcp::handle_message(&config, &message) {
            let Ok(text) = serde_json::to_string(&response) else {
                continue;
            };
            if writeln!(stdout, "{text}").is_err() {
                break;
            }
            if stdout.flush().is_err() {
                break;
            }
        }
    }
}
