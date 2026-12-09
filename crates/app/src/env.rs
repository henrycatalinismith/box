//! Fix up the environment when the app is launched from Finder or the Dock.
//!
//! GUI apps get launchd's minimal environment: PATH is
//! /usr/bin:/bin:/usr/sbin:/sbin (no Homebrew, so no zellij) and no
//! locale is set. Everything the app spawns (zellij, and through it every
//! shell) inherits this, so it's fixed once at startup.

use std::env;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Must run before any threads start, because it calls `env::set_var`.
pub fn fix_launch_environment() {
    if !on_path("zellij")
        && let Some(path) = login_shell_path()
    {
        // SAFETY: called at the start of main, before any other threads exist.
        unsafe { env::set_var("PATH", path) };
    }
    if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|v| env::var_os(v).is_none()) {
        // Without a UTF-8 locale zellij and shells mangle non-ASCII text.
        unsafe { env::set_var("LANG", "en_US.UTF-8") };
    }
}

fn on_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|paths| env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// PATH as the user's login shell sets it up (e.g. via `brew shellenv` in
/// .zprofile). Falls back to common Homebrew locations if that fails.
fn login_shell_path() -> Option<String> {
    let shell = env::var("SHELL").ok().filter(|s| Path::new(s).is_file()).unwrap_or("/bin/zsh".into());
    let from_shell = run_with_timeout(
        Command::new(shell).args(["-l", "-c", "printf %s \"$PATH\""]),
        Duration::from_secs(3),
    )
    .filter(|p| !p.is_empty());
    from_shell.or_else(|| {
        let current = env::var("PATH").unwrap_or_default();
        Some(format!("/opt/homebrew/bin:/usr/local/bin:{current}"))
    })
}

/// Stdout of `cmd`, or None if it fails or takes longer than `timeout`
/// (a broken shell config shouldn't stop the app from starting).
fn run_with_timeout(cmd: &mut Command, timeout: Duration) -> Option<String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if Instant::now() > deadline => {
                let _ = child.kill();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out)
}
