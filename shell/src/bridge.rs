//! Native bridge for the webview shell.
//!
//! Injects a `window.electron` shim so the real React UI gets native folder
//! dialogs and CLI-PATH install when it runs inside the shell (exactly the
//! methods it used under Electron). The shim posts a JSON message per call over
//! `window.ipc.postMessage`; main.rs forwards it to `handle` and resolves the
//! JS promise with the returned value.
//!
//! `decodeBody` is intentionally NOT shimmed: the UI already falls back to the
//! backend `POST /api/decode` endpoint when it is absent, so there is nothing to
//! duplicate in Rust.

use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

/// JS injected before page load: defines window.electron and the resolver that
/// main.rs calls back into.
pub const INIT_SCRIPT: &str = r#"
(function () {
  // Mark the document so the UI can round the window corners and go transparent
  // only inside the shell (never in a plain browser).
  try { document.documentElement.classList.add('pb-shell'); } catch (e) {}
  if (window.electron) return;
  const pending = {};
  let seq = 0;
  function call(method) {
    return new Promise((resolve) => {
      const id = ++seq;
      pending[id] = resolve;
      window.ipc.postMessage(JSON.stringify({ id: id, method: method }));
    });
  }
  window.__pbResolve = function (id, json) {
    const r = pending[id];
    if (r) { delete pending[id]; r(JSON.parse(json)); }
  };
  window.electron = {
    openFolder: function () { return call('openFolder'); },
    newFolder: function () { return call('newFolder'); },
    getCliStatus: function () { return call('getCliStatus'); },
    installCli: function () { return call('installCli'); },
    // Grow the small launcher window to the full app size when entering the app.
    enterApp: function () { return call('enterApp'); },
    // Custom window controls (the native title bar is hidden).
    minimizeWindow: function () { return call('minimizeWindow'); },
    maximizeWindow: function () { return call('maximizeWindow'); },
    closeWindow: function () { return call('closeWindow'); },
    startDrag: function () { return call('startDrag'); },
  };
})();
"#;

/// A parsed IPC request from the shim.
pub struct IpcCall {
    pub id: u64,
    pub method: String,
}

/// Parse a `window.ipc.postMessage` body. Returns None for anything unexpected.
pub fn parse(body: &str) -> Option<IpcCall> {
    let v: Value = serde_json::from_str(body).ok()?;
    let id = v.get("id")?.as_u64()?;
    let method = v.get("method")?.as_str()?.to_string();
    Some(IpcCall { id, method })
}

/// Run a bridge method and return the value the JS promise should resolve to.
/// `binary` is the resolved path to the pandorabox Go binary (for CLI install).
pub fn handle(method: &str, binary: &PathBuf) -> Value {
    match method {
        "openFolder" | "newFolder" => match pick_folder() {
            Some(p) => Value::String(p),
            None => Value::Null,
        },
        "getCliStatus" => cli_status(binary),
        "installCli" => install_cli(binary),
        _ => Value::Null,
    }
}

const CLI_LINK: &str = "/usr/local/bin/pandorabox";

fn cli_status(binary: &PathBuf) -> Value {
    let installed = std::fs::canonicalize(CLI_LINK)
        .ok()
        .zip(std::fs::canonicalize(binary).ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    json!({ "installed": installed, "path": CLI_LINK })
}

fn install_cli(binary: &PathBuf) -> Value {
    #[cfg(windows)]
    {
        // PATH registration on Windows needs a privileged/registry step; surface
        // a manual command rather than guess.
        let manual = format!("copy \"{}\" into a directory on your PATH", binary.display());
        return json!({ "ok": false, "error": "Automatic install is not supported on Windows yet", "manualCommand": manual });
    }
    #[cfg(not(windows))]
    {
        // Try unprivileged symlink first.
        if symlink_unprivileged(binary) {
            return json!({ "ok": true, "path": CLI_LINK, "restartShell": false });
        }
        // Fall back to a privileged symlink via the OS auth prompt.
        if symlink_privileged(binary) {
            return json!({ "ok": true, "path": CLI_LINK, "restartShell": false });
        }
        let manual = format!("sudo mkdir -p /usr/local/bin && sudo ln -sf \"{}\" {}", binary.display(), CLI_LINK);
        json!({ "ok": false, "error": "Could not install CLI command", "manualCommand": manual })
    }
}

#[cfg(not(windows))]
fn symlink_unprivileged(binary: &PathBuf) -> bool {
    use std::os::unix::fs::symlink;
    if std::fs::create_dir_all("/usr/local/bin").is_err() {
        return false;
    }
    let _ = std::fs::remove_file(CLI_LINK);
    symlink(binary, CLI_LINK).is_ok()
}

#[cfg(not(windows))]
fn symlink_privileged(binary: &PathBuf) -> bool {
    let inner = format!(
        "mkdir -p /usr/local/bin && ln -sf '{}' '{}'",
        binary.display().to_string().replace('\'', "'\\''"),
        CLI_LINK
    );
    if cfg!(target_os = "macos") {
        // Prompt for admin rights via AppleScript.
        let script = format!("do shell script \"{}\" with administrator privileges", inner.replace('"', "\\\""));
        Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        Command::new("pkexec")
            .args(["sh", "-c", &inner])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

/// Open a native folder picker and return the chosen path, or None if cancelled
/// or no picker is available. Uses the platform's standard helper so the shell
/// needs no heavy dialog dependency.
fn pick_folder() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("osascript")
            .args(["-e", "POSIX path of (choose folder with prompt \"Select a project folder\")"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None; // user cancelled
        }
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return if p.is_empty() { None } else { Some(p) };
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=Select a project folder"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return if p.is_empty() { None } else { Some(p) };
    }
    #[cfg(windows)]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { [Console]::Out.Write($d.SelectedPath) }";
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return if p.is_empty() { None } else { Some(p) };
    }
    #[allow(unreachable_code)]
    None
}
