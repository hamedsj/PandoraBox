//! Supervises the Go `pandorabox serve` sidecar process.
//!
//! This replaces the Electron main-process logic in `ui/electron/main.cjs`
//! (`startBackend` + `waitForBackend`): it locates the Go binary, spawns it,
//! waits for the REST API to answer, and kills it on shutdown.
//!
//! The child is held behind an `Arc<Mutex<Option<Child>>>` so that both the
//! normal quit path (`Drop`, when `run_native` returns) and an OS-signal
//! handler (SIGINT/SIGTERM) can terminate it. Without the signal path the Go
//! backend would be orphaned on `kill`/Ctrl-C and keep holding ports 7777/8080.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Default REST/UI base used for the readiness probe and all API calls.
pub const API_BASE: &str = "http://localhost:7777";

/// Shared, killable handle to the backend child process.
pub type ChildHandle = Arc<Mutex<Option<Child>>>;

/// Options for launching the backend. Mirrors the Electron `startBackend` args.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub project_path: Option<String>,
    pub proxy_port: Option<u16>,
    pub mcp_port: Option<u16>,
    pub verbose: bool,
}

/// A running Go backend child process. Killed automatically on drop, and also
/// reachable via [`Backend::handle`] for signal-driven shutdown.
pub struct Backend {
    child: ChildHandle,
}

impl Backend {
    /// Resolve the path to the `pandorabox` Go binary.
    ///
    /// Resolution order:
    ///   1. `PANDORABOX_BIN` env var (explicit override).
    ///   2. Next to this executable (packaged layout).
    ///   3. `../bin/pandorabox` relative to the crate dir (dev layout).
    pub fn resolve_binary() -> PathBuf {
        let bin_name = if cfg!(windows) { "pandorabox.exe" } else { "pandorabox" };

        if let Ok(explicit) = std::env::var("PANDORABOX_BIN") {
            if !explicit.is_empty() {
                return PathBuf::from(explicit);
            }
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                // Next to the executable (Windows/Linux packaged layout).
                let candidate = dir.join(bin_name);
                if candidate.exists() {
                    return candidate;
                }
                // macOS .app bundle: exe in Contents/MacOS, binary in Resources.
                let resources = dir.join("..").join("Resources").join(bin_name);
                if resources.exists() {
                    return resources;
                }
            }
        }

        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("bin")
            .join(bin_name)
    }

    /// Spawn the backend with the given options.
    pub fn spawn(opts: &LaunchOptions) -> std::io::Result<Self> {
        let bin = Self::resolve_binary();
        log::info!("spawning backend: {}", bin.display());

        let mut cmd = Command::new(&bin);
        cmd.arg("serve");
        if let Some(p) = &opts.project_path {
            cmd.arg("--project").arg(p);
        }
        if let Some(port) = opts.proxy_port {
            cmd.arg("--proxy-port").arg(port.to_string());
        }
        if let Some(port) = opts.mcp_port {
            cmd.arg("--mcp-port").arg(port.to_string());
        }
        if opts.verbose {
            cmd.arg("--verbose");
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd.spawn()?;

        // Relay backend logs to our own logger with a prefix, like Electron did.
        if let Some(out) = child.stdout.take() {
            thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    log::debug!("[backend] {line}");
                }
            });
        }
        if let Some(err) = child.stderr.take() {
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    log::debug!("[backend] {line}");
                }
            });
        }

        Ok(Backend {
            child: Arc::new(Mutex::new(Some(child))),
        })
    }

    /// A cloneable handle usable from a signal handler to kill the child.
    pub fn handle(&self) -> ChildHandle {
        Arc::clone(&self.child)
    }

    /// Kill the child (idempotent). Safe to call from `Drop` or a handler.
    pub fn kill(handle: &ChildHandle) {
        if let Ok(mut guard) = handle.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Block until the REST API answers `GET /api/proxy/status`, or time out.
    /// Mirrors Electron's `waitForBackend` (retries × 500ms).
    pub fn wait_ready(&self, retries: u32) -> Result<(), String> {
        let url = format!("{API_BASE}/api/proxy/status");
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(800))
            .build()
            .map_err(|e| e.to_string())?;

        for attempt in 0..=retries {
            if let Ok(resp) = client.get(&url).send() {
                if resp.status().is_success() {
                    log::info!("backend ready");
                    return Ok(());
                }
            }
            if attempt == retries {
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }
        Err("backend did not become ready in time".into())
    }

    /// Returns true if the child has not yet exited.
    pub fn is_running(&self) -> bool {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                return matches!(child.try_wait(), Ok(None));
            }
        }
        false
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        log::info!("killing backend sidecar");
        Backend::kill(&self.child);
    }
}
