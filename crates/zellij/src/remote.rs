//! Box's zellij config and plugin, copied to each remote host so its
//! sessions look and behave like local ones: frames on, locked, Box's
//! theme, and the plugin pushing changes back over ssh.
//!
//! They live in `~/.local/share/box/zellij` on the host and are copied
//! again whenever they change, e.g. when the theme does.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::process::Stdio;
use std::sync::Mutex;

use anyhow::{Context, Result, bail};

use crate::{LAYOUT, REMOTE_TIMEOUT, config_text, output, shell_quote, ssh};

struct Synced {
    dir: String,
    /// Each file copied over, with a hash of what it holds.
    files: HashMap<String, u64>,
    plugin: bool,
}

static SYNCED: Mutex<Option<HashMap<String, Synced>>> = Mutex::new(None);

fn with_synced<T>(f: impl FnOnce(&mut HashMap<String, Synced>) -> T) -> T {
    f(SYNCED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

/// Where box's config is on `host`, once it has been copied there.
pub(crate) fn config_path(host: &str) -> Option<String> {
    with_synced(|s| s.get(host).map(|s| format!("{}/config.kdl", s.dir)))
}

/// The plugin's url on `host`, once it has been copied there.
pub(crate) fn plugin_url(host: &str) -> Option<String> {
    with_synced(|s| s.get(host).filter(|s| s.plugin).map(|s| format!("file:{}/plugins/box-events.wasm", s.dir)))
}

/// Held while syncing, so a poll and a new session syncing a host at the
/// same time don't both copy the plugin over: the second finds it done.
static SYNCING: Mutex<()> = Mutex::new(());

/// Bring box's files on `host` up to date, copying only what changed.
pub(crate) fn sync(host: &str) -> Result<()> {
    let _syncing = SYNCING.lock().unwrap_or_else(|e| e.into_inner());
    let dir = match with_synced(|s| s.get(host).map(|s| s.dir.clone())) {
        Some(dir) => dir,
        None => format!("{}/.local/share/box/zellij", home(host)?),
    };
    let layout = format!("{dir}/layout.kdl");
    let plugin_path = format!("{dir}/plugins/box-events.wasm");
    let wasm = crate::events::plugin().and_then(|p| std::fs::read(p).ok());
    let config = config_text(&layout, wasm.is_some().then_some(plugin_path.as_str()));
    let mut files: Vec<(String, &[u8])> = vec![(layout, LAYOUT.as_bytes()), (format!("{dir}/config.kdl"), config.as_bytes())];
    if let Some(wasm) = &wasm {
        files.push((plugin_path.clone(), wasm));
    }
    let mut copied = with_synced(|s| s.get(host).map(|s| s.files.clone())).unwrap_or_default();
    for (path, bytes) in files {
        let hash = hash(bytes);
        if copied.get(&path) == Some(&hash) {
            continue;
        }
        upload(host, &path, bytes).with_context(|| format!("copying {path}"))?;
        if path == plugin_path {
            grant(host, &plugin_path)?;
        }
        copied.insert(path, hash);
    }
    with_synced(|s| s.insert(host.to_string(), Synced { dir, files: copied, plugin: wasm.is_some() }));
    Ok(())
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn home(host: &str) -> Result<String> {
    let out = output(ssh(host, "printf %s \"$HOME\"").stdin(Stdio::null()), REMOTE_TIMEOUT)?;
    let home = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() || !home.starts_with('/') {
        bail!("couldn't find the home directory: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(home)
}

/// Write `bytes` to `path` on `host`, replacing it in one step so zellij
/// never reads it half-written.
fn upload(host: &str, path: &str, bytes: &[u8]) -> Result<()> {
    let (parent, tmp) = (path.rsplit_once('/').map_or(".", |(d, _)| d), format!("{path}.tmp"));
    let line = format!(
        "mkdir -p {} && cat > {} && mv {} {}",
        shell_quote(parent),
        shell_quote(&tmp),
        shell_quote(&tmp),
        shell_quote(path)
    );
    let mut child = ssh(host, &line).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let bytes = bytes.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    let out = child.wait_with_output()?;
    let _ = writer.join();
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Grant the plugin its permissions in the host's zellij cache, as
/// `events::enable` does locally, so zellij doesn't prompt for them.
fn grant(host: &str, plugin: &str) -> Result<()> {
    let key = shell_quote(&format!("{plugin:?}"));
    let line = format!(
        "f=\"${{XDG_CACHE_HOME:-$HOME/.cache}}/zellij/permissions.kdl\"; mkdir -p \"$(dirname \"$f\")\"; \
         grep -qF {key} \"$f\" 2>/dev/null || printf '%s {{\\n    ReadApplicationState\\n    ReadCliPipes\\n}}\\n' {key} >> \"$f\""
    );
    let out = output(ssh(host, &line).stdin(Stdio::null()), REMOTE_TIMEOUT)?;
    if !out.status.success() {
        bail!("granting the plugin's permissions: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}
