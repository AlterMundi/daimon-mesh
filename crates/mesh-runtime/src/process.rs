//! Bounded subprocess execution: deadline, kill on timeout, bounded log tail.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Largest log tail returned in an error.
const LOG_TAIL_BYTES: u64 = 4000;

/// A private scratch directory removed on drop.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Creates a fresh scratch directory under the system temp dir.
    ///
    /// # Errors
    ///
    /// Returns the IO error text when the directory cannot be created.
    pub fn new(tag: &str) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "daimon-mesh-{tag}-{}-{}-{nanos}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).map_err(|e| format!("scratch dir: {e}"))?;
        Ok(Self { path })
    }

    /// Path of the scratch directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Outcome of a bounded run.
#[derive(Debug)]
pub struct RunOutcome {
    /// Whether the process exited with status 0 before the deadline.
    pub success: bool,
    /// Human-readable status (exit code or timeout).
    pub status: String,
    /// Last bytes of combined stdout/stderr.
    pub log_tail: String,
}

/// Runs `command` with combined output in `log`, killing it after `timeout`.
///
/// # Errors
///
/// Returns the spawn error text when the program cannot start.
pub fn run_bounded(
    mut command: Command,
    log: &Path,
    timeout: Duration,
    stdin: Option<&[u8]>,
) -> Result<RunOutcome, String> {
    let out = std::fs::File::create(log).map_err(|e| format!("log file: {e}"))?;
    let err = out.try_clone().map_err(|e| format!("log file: {e}"))?;
    command.stdout(Stdio::from(out)).stderr(Stdio::from(err));
    command.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        use std::io::Write;
        let _ = pipe.write_all(bytes);
    }
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("waiting for {program}: {e}")),
        }
    };
    let log_tail = tail(log);
    Ok(match status {
        Some(s) => RunOutcome {
            success: s.success(),
            status: format!("{program} exited with {s}"),
            log_tail,
        },
        None => RunOutcome {
            success: false,
            status: format!(
                "{program} timed out after {}s and was stopped",
                timeout.as_secs()
            ),
            log_tail,
        },
    })
}

fn tail(path: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL_BYTES)));
    let mut buf = Vec::new();
    let _ = file.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_out_and_kills() {
        let scratch = Scratch::new("test").expect("scratch");
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg("echo started; sleep 5");
        let out = run_bounded(
            cmd,
            &scratch.path().join("log"),
            Duration::from_millis(300),
            None,
        )
        .expect("spawn");
        assert!(!out.success);
        assert!(out.status.contains("timed out"));
        assert!(out.log_tail.contains("started"));
    }

    #[test]
    fn passes_stdin() {
        let scratch = Scratch::new("test").expect("scratch");
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg("cat");
        let out = run_bounded(
            cmd,
            &scratch.path().join("log"),
            Duration::from_secs(5),
            Some(b"hi"),
        )
        .expect("spawn");
        assert!(out.success);
        assert_eq!(out.log_tail, "hi");
    }
}
