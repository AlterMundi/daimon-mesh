//! Generation backends: fixture (CPU), daimon-mesh GPU service, fal queue.
//!
//! HTTP goes through the system `curl` so the workspace carries no TLS
//! stack. Credentials are passed to curl on stdin (`-H @-`), never on
//! the command line or in logs.

use crate::process::{run_bounded, Scratch};
use mesh_core::{
    fixture_glb, BackendError, BackendKind, GenerateBackend, GenerateReceipt, GenerateRequest,
};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Largest image accepted for upload.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

fn failed(detail: impl Into<String>) -> BackendError {
    BackendError::Failed(detail.into())
}

/// Deterministic CPU fixture.
#[derive(Debug, Default)]
pub struct FixtureBackend;

impl GenerateBackend for FixtureBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Fixture
    }

    fn availability(&self) -> (bool, String) {
        (
            true,
            "always available; produces a seeded placeholder blob, not a model result".into(),
        )
    }

    fn generate(
        &self,
        request: &GenerateRequest,
        output: &Path,
    ) -> Result<GenerateReceipt, BackendError> {
        let started = Instant::now();
        let bytes = fixture_glb(request.seed, 4);
        std::fs::write(output, &bytes).map_err(|e| failed(format!("write output: {e}")))?;
        Ok(GenerateReceipt {
            backend: "fixture".into(),
            model: "daimon-mesh fixture blob (icosphere, 5120 tris)".into(),
            seconds: started.elapsed().as_secs_f64(),
            bytes: bytes.len() as u64,
            vram_peak_mib: None,
            notes: vec![
                "placeholder geometry for wiring tests; not generated from the input".into(),
            ],
        })
    }
}

/// Client for the daimon-mesh GPU service contract (see docs/service-contract.md).
#[derive(Debug)]
pub struct ServiceBackend {
    /// Base URL, e.g. an SSH-forwarded loopback port.
    pub url: Option<String>,
    /// Request timeout.
    pub timeout: Duration,
}

impl GenerateBackend for ServiceBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Service
    }

    fn availability(&self) -> (bool, String) {
        match &self.url {
            None => (false, "DAIMON_MESH_SERVICE_URL is not set".into()),
            Some(_) => (true, "service URL configured (health not probed)".into()),
        }
    }

    fn generate(
        &self,
        request: &GenerateRequest,
        output: &Path,
    ) -> Result<GenerateReceipt, BackendError> {
        let base = self.url.as_deref().ok_or_else(|| {
            BackendError::NotConfigured("DAIMON_MESH_SERVICE_URL is not set".into())
        })?;
        let scratch = Scratch::new("service").map_err(failed)?;
        let headers = scratch.path().join("headers.txt");
        let started = Instant::now();
        let mut cmd = Command::new("curl");
        cmd.args(["-sS", "--fail-with-body", "--max-time"])
            .arg(self.timeout.as_secs().to_string())
            .arg("-D")
            .arg(&headers)
            .arg("-o")
            .arg(output)
            .arg("--form-string")
            .arg(format!("seed={}", request.seed));
        if let Some(image) = &request.image {
            let mut part = std::ffi::OsString::from("image=@");
            part.push(image);
            cmd.arg("-F").arg(part);
        }
        if let Some(prompt) = &request.prompt {
            cmd.arg("--form-string").arg(format!("prompt={prompt}"));
        }
        cmd.arg(format!("{}/v1/generate", base.trim_end_matches('/')));
        let outcome = run_bounded(
            cmd,
            &scratch.path().join("curl.log"),
            self.timeout + Duration::from_secs(10),
            None,
        )
        .map_err(failed)?;
        if !outcome.success {
            let _ = std::fs::remove_file(output);
            return Err(failed(format!(
                "{}; {}",
                outcome.status,
                outcome.log_tail.trim()
            )));
        }
        let head = std::fs::read_to_string(&headers).unwrap_or_default();
        let header = |name: &str| -> Option<String> {
            head.lines().rev().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| value.trim().to_owned())
            })
        };
        let bytes = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
        Ok(GenerateReceipt {
            backend: "service".into(),
            model: header("x-mesh-model").unwrap_or_else(|| "unreported".into()),
            seconds: started.elapsed().as_secs_f64(),
            bytes,
            vram_peak_mib: header("x-mesh-vram-peak-mib").and_then(|v| v.parse().ok()),
            notes: header("x-mesh-seconds")
                .map(|s| vec![format!("service-side seconds: {s}")])
                .unwrap_or_default(),
        })
    }
}

/// Hosted fal.ai queue API client. Unverified until run with a real key.
#[derive(Debug)]
pub struct FalBackend {
    /// API key (from DAIMON_MESH_FAL_KEY_FILE or FAL_KEY); never logged.
    pub key: Option<String>,
    /// Model endpoint id, e.g. `fal-ai/trellis-2`.
    pub model: String,
    /// Overall timeout.
    pub timeout: Duration,
}

/// Standard base64 (RFC 4648) without line breaks.
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    }
}

/// Finds the first GLB URL in a fal result document.
pub fn find_glb_url(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for key in ["model_glb", "model_mesh", "glb", "model_file", "mesh"] {
                if let Some(url) = map.get(key).and_then(find_glb_url) {
                    return Some(url);
                }
            }
            if let Some(Value::String(url)) = map.get("url") {
                let ct = map
                    .get("content_type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if url.to_ascii_lowercase().contains(".glb") || ct.contains("gltf-binary") {
                    return Some(url.clone());
                }
            }
            map.values().find_map(find_glb_url)
        }
        Value::Array(items) => items.iter().find_map(find_glb_url),
        _ => None,
    }
}

impl FalBackend {
    fn curl_json(
        &self,
        scratch: &Scratch,
        args: &[&str],
        body: Option<&Path>,
        deadline: Instant,
    ) -> Result<Value, BackendError> {
        let key = self.key.as_deref().unwrap_or_default();
        let out = scratch.path().join("response.json");
        let mut cmd = Command::new("curl");
        cmd.args(["-sS", "--fail-with-body", "--max-time", "60", "-H", "@-"])
            .args(["-H", "Content-Type: application/json", "-o"])
            .arg(&out);
        if let Some(body) = body {
            let mut data = std::ffi::OsString::from("@");
            data.push(body);
            cmd.arg("--data-binary").arg(data);
        }
        cmd.args(args);
        let remaining = deadline.saturating_duration_since(Instant::now());
        let header = format!("Authorization: Key {key}\n");
        let outcome = run_bounded(
            cmd,
            &scratch.path().join("curl.log"),
            remaining.min(Duration::from_secs(70)),
            Some(header.as_bytes()),
        )
        .map_err(failed)?;
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        if !outcome.success {
            let detail: String = text.chars().take(600).collect();
            return Err(failed(format!("{}; {}", outcome.status, detail)));
        }
        serde_json::from_str(&text).map_err(|e| failed(format!("fal response is not JSON: {e}")))
    }
}

impl GenerateBackend for FalBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Fal
    }

    fn availability(&self) -> (bool, String) {
        match &self.key {
            None => (
                false,
                "no fal key (set DAIMON_MESH_FAL_KEY_FILE or FAL_KEY)".into(),
            ),
            Some(_) => (
                true,
                format!("key present; model {} (unverified)", self.model),
            ),
        }
    }

    fn generate(
        &self,
        request: &GenerateRequest,
        output: &Path,
    ) -> Result<GenerateReceipt, BackendError> {
        if self.key.is_none() {
            return Err(BackendError::NotConfigured(
                "no fal key (set DAIMON_MESH_FAL_KEY_FILE or FAL_KEY)".into(),
            ));
        }
        let started = Instant::now();
        let deadline = started + self.timeout;
        let scratch = Scratch::new("fal").map_err(failed)?;
        let mut body = json!({ "seed": request.seed });
        if let Some(image) = &request.image {
            let size = std::fs::metadata(image)
                .map_err(|e| failed(format!("image: {e}")))?
                .len();
            if size > MAX_IMAGE_BYTES {
                return Err(BackendError::Unsupported("image larger than 20 MiB".into()));
            }
            let bytes = std::fs::read(image).map_err(|e| failed(format!("image: {e}")))?;
            body["image_url"] = json!(format!(
                "data:{};base64,{}",
                mime_for(image),
                base64(&bytes)
            ));
        }
        if let Some(prompt) = &request.prompt {
            body["prompt"] = json!(prompt);
        }
        let body_path = scratch.path().join("body.json");
        std::fs::write(&body_path, body.to_string()).map_err(|e| failed(e.to_string()))?;
        let submit_url = format!("https://queue.fal.run/{}", self.model);
        let submitted = self.curl_json(&scratch, &[&submit_url], Some(&body_path), deadline)?;
        let status_url = submitted["status_url"]
            .as_str()
            .ok_or_else(|| failed("fal queue: no status_url"))?
            .to_owned();
        let response_url = submitted["response_url"]
            .as_str()
            .ok_or_else(|| failed("fal queue: no response_url"))?
            .to_owned();
        loop {
            if Instant::now() >= deadline {
                return Err(failed(format!(
                    "fal timed out after {}s",
                    self.timeout.as_secs()
                )));
            }
            let status = self.curl_json(&scratch, &[&status_url], None, deadline)?;
            match status["status"].as_str().unwrap_or("") {
                "COMPLETED" => break,
                "IN_QUEUE" | "IN_PROGRESS" => std::thread::sleep(Duration::from_secs(3)),
                other => return Err(failed(format!("fal status {other:?}"))),
            }
        }
        let result = self.curl_json(&scratch, &[&response_url], None, deadline)?;
        let url = find_glb_url(&result).ok_or_else(|| failed("fal result has no GLB url"))?;
        let mut cmd = Command::new("curl");
        cmd.args(["-sS", "--fail", "--max-time", "120", "-o"])
            .arg(output)
            .arg(&url);
        let outcome = run_bounded(
            cmd,
            &scratch.path().join("dl.log"),
            Duration::from_secs(130),
            None,
        )
        .map_err(failed)?;
        if !outcome.success {
            return Err(failed(format!("download: {}", outcome.status)));
        }
        Ok(GenerateReceipt {
            backend: "fal".into(),
            model: self.model.clone(),
            seconds: started.elapsed().as_secs_f64(),
            bytes: std::fs::metadata(output).map(|m| m.len()).unwrap_or(0),
            vram_peak_mib: None,
            notes: vec!["hosted generation; billed to the configured fal account".into()],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn finds_glb_urls_in_known_shapes() {
        let trellis = json!({"model_mesh": {"url": "https://x/y/model.glb", "content_type": "model/gltf-binary"}});
        assert_eq!(
            find_glb_url(&trellis).as_deref(),
            Some("https://x/y/model.glb")
        );
        let nested = json!({"outputs": [{"file": {"url": "https://x/a.bin", "content_type": "model/gltf-binary"}}]});
        assert_eq!(find_glb_url(&nested).as_deref(), Some("https://x/a.bin"));
        assert!(find_glb_url(&json!({"image": {"url": "https://x/a.png"}})).is_none());
    }

    #[test]
    fn fixture_writes_valid_glb() {
        let scratch = Scratch::new("fixture-test").expect("scratch");
        let out = scratch.path().join("x.glb");
        let receipt = FixtureBackend
            .generate(
                &GenerateRequest {
                    image: None,
                    prompt: Some("rib".into()),
                    seed: 3,
                },
                &out,
            )
            .expect("fixture");
        let bytes = std::fs::read(&out).expect("read");
        assert!(mesh_core::glb_json_chunk(&bytes).is_some());
        assert_eq!(receipt.bytes, bytes.len() as u64);
    }

    #[test]
    fn unconfigured_backends_say_so() {
        let service = ServiceBackend {
            url: None,
            timeout: Duration::from_secs(1),
        };
        assert!(!service.availability().0);
        let fal = FalBackend {
            key: None,
            model: "m".into(),
            timeout: Duration::from_secs(1),
        };
        let req = GenerateRequest {
            image: None,
            prompt: Some("p".into()),
            seed: 1,
        };
        assert!(matches!(
            fal.generate(&req, Path::new("/nonexistent/x.glb")),
            Err(BackendError::NotConfigured(_))
        ));
    }
}
