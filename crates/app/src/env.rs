//! Fix up the environment when the app is launched from Finder or the Dock.
//!
//! GUI apps get launchd's minimal environment: PATH is
//! /usr/bin:/bin:/usr/sbin:/sbin (no Homebrew, so no zellij), no locale is
//! set and nothing from the user's shell startup files is exported. Everything the app spawns (zellij, and through it every
//! shell) inherits this, so it's fixed once at startup.

use std::env;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Must run before any threads start, because it calls `env::set_var`.
pub fn fix_launch_environment() {
    raise_open_file_limit();
    // Launched from Finder or the Dock rather than a terminal: take the
    // environment the user's shell sets up, so zellij and the commands it
    // runs directly (not through a shell) see the same variables.
    if env::var_os("TERM").is_none()
        && let Some(vars) = login_shell_env()
    {
        for (key, value) in vars {
            // SAFETY: called at the start of main, before any other threads exist.
            unsafe { env::set_var(key, value) };
        }
    }
    if !on_path("zellij") {
        unsafe { env::set_var("PATH", fallback_path()) };
    }
    if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|v| env::var_os(v).is_none()) {
        // Without a UTF-8 locale zellij and shells mangle non-ASCII text.
        let lang = user_locale().unwrap_or_else(|| "en_US.UTF-8".into());
        unsafe { env::set_var("LANG", lang) };
    }
}

/// The most files a process may open on macOS (`OPEN_MAX`), and so the
/// highest soft limit setrlimit accepts.
const MAX_OPEN_FILES: libc::rlim_t = 10240;

/// GUI apps get launchd's soft limit of 256 open files, and so does every
/// zellij server box starts, since they inherit it. A server with many
/// panes and plugins can run into that, and when it does it stops
/// accepting connections and every zellij command, from any session,
/// waits on it. Raise the limit for box and everything it starts.
fn raise_open_file_limit() {
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit and setrlimit only read and write `limit`.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return;
        }
        let target = limit.rlim_max.min(MAX_OPEN_FILES);
        if limit.rlim_cur < target {
            limit.rlim_cur = target;
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
        }
    }
}

/// The user's macOS region setting as a UTF-8 locale, e.g. en_GB.UTF-8,
/// if the system has that locale.
fn user_locale() -> Option<String> {
    let out = run_with_timeout(Command::new("defaults").args(["read", "-g", "AppleLocale"]), Duration::from_secs(1))?;
    let locale = posix_locale(&out)?;
    Path::new("/usr/share/locale").join(&locale).is_dir().then_some(locale)
}

/// "en_GB@rg=gbzzzz" → "en_GB.UTF-8". Script tags like zh-Hans_CN are
/// dropped: zh_CN.UTF-8.
fn posix_locale(apple: &str) -> Option<String> {
    let id = apple.trim().split('@').next()?;
    let (lang, region) = id.split_once('_')?;
    let lang = lang.split('-').next()?;
    (!lang.is_empty() && !region.is_empty()).then(|| format!("{lang}_{region}.UTF-8"))
}

/// A message for when zellij can't be found, or None if it can.
pub fn missing_zellij() -> Option<String> {
    zellij::locate().is_none().then(|| "zellij isn't installed, or isn't on PATH".to_string())
}

/// Where Box looked for zellij, for showing when it isn't there.
pub fn zellij_search_dirs() -> Vec<String> {
    if let Some(path) = env::var_os(zellij::BINARY_ENV).filter(|v| !v.is_empty()) {
        return vec![format!("{} (from {})", path.to_string_lossy(), zellij::BINARY_ENV)];
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default()).map(|d| d.display().to_string()).collect()
}

fn on_path(program: &str) -> bool {
    has_program(&env::var_os("PATH").unwrap_or_default(), program)
}

fn has_program(path: &std::ffi::OsStr, program: &str) -> bool {
    env::split_paths(path).any(|dir| dir.join(program).is_file())
}

/// The user's $EDITOR, as their interactive shell sets it, since apps
/// launched from Finder don't get it. Falls back to vi. Looked up once.
pub fn editor() -> String {
    static EDITOR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EDITOR
        .get_or_init(|| {
            let from_env = env::var("VISUAL").or_else(|_| env::var("EDITOR")).ok().filter(|e| !e.trim().is_empty());
            from_env
                .or_else(|| {
                    let shell = env::var("SHELL").ok().filter(|s| Path::new(s).is_file()).unwrap_or("/bin/zsh".into());
                    let script = format!("printf '{MARKER}%s{MARKER}' \"${{VISUAL:-$EDITOR}}\"");
                    let out =
                        run_with_timeout(Command::new(&shell).args(["-l", "-i", "-c"]).arg(&script), Duration::from_secs(3))?;
                    between_markers(&out).map(str::to_string)
                })
                .unwrap_or_else(|| "vi".into())
        })
        .clone()
}

/// Printed around PATH so anything else the shell's startup files print
/// can be ignored.
const MARKER: &str = "__BOX_PATH__";

/// Variables describing the shell process itself or the terminal it runs
/// in, rather than the user's setup, so they aren't copied from it.
const SHELL_ONLY_VARS: &[&str] =
    &["PWD", "OLDPWD", "SHLVL", "_", "TERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION", "COLORTERM", "PS1", "PS2"];

/// The environment the user's shell sets up, e.g. `brew shellenv` in
/// .zprofile and exports in .zshenv. A login shell is tried first; if
/// zellij isn't on its PATH, an interactive one too, which also reads
/// .zshrc.
fn login_shell_env() -> Option<Vec<(String, String)>> {
    let shell = env::var("SHELL").ok().filter(|s| Path::new(s).is_file()).unwrap_or("/bin/zsh".into());
    let script = format!("printf '{MARKER}'; /usr/bin/env -0; printf '{MARKER}'");
    let mut fallback = None;
    for flags in [&["-l", "-c"][..], &["-l", "-i", "-c"][..]] {
        let Some(out) = run_with_timeout(Command::new(&shell).args(flags).arg(&script), Duration::from_secs(3)) else {
            continue;
        };
        let Some(vars) = between_markers(&out).map(parse_env) else { continue };
        let path = vars.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.as_str()).unwrap_or_default();
        if has_program(path.as_ref(), "zellij") {
            return Some(vars);
        }
        fallback.get_or_insert(vars);
    }
    fallback
}

/// Parses `env -0` output, skipping variables that only describe the shell.
fn parse_env(out: &str) -> Vec<(String, String)> {
    out.split('\0')
        .filter_map(|entry| entry.split_once('='))
        .filter(|(k, _)| !k.is_empty() && !SHELL_ONLY_VARS.contains(k))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Common install locations for zellij, for when the shell doesn't put it
/// on PATH.
fn fallback_path() -> String {
    let current = env::var("PATH").unwrap_or_default();
    let home = env::var("HOME").unwrap_or_default();
    format!("/opt/homebrew/bin:/usr/local/bin:{home}/.cargo/bin:{home}/.nix-profile/bin:{current}")
}

fn between_markers(out: &str) -> Option<&str> {
    let start = out.find(MARKER)? + MARKER.len();
    let len = out[start..].find(MARKER)?;
    Some(&out[start..start + len]).filter(|p| !p.is_empty())
}

/// Stdout of `cmd`, or None if it fails or takes longer than `timeout`
/// (a broken shell config shouldn't stop the app from starting).
fn run_with_timeout(cmd: &mut Command, timeout: Duration) -> Option<String> {
    use std::os::unix::process::CommandExt;
    // In its own process group, so a timeout kills anything the shell
    // started too, rather than leaving it running.
    let mut child =
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn().ok()?;
    // Read while the shell runs, so a noisy profile can't fill the pipe
    // and block it.
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut out);
        out
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() <= deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                // SAFETY: kill(2) with the child's process group id.
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                let _ = child.wait();
                return None;
            }
        }
    };
    let out = reader.join().ok()?;
    status.success().then(|| String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_is_read_between_markers() {
        let out = format!("Welcome!\n{MARKER}/opt/homebrew/bin:/usr/bin{MARKER}bye");
        assert_eq!(between_markers(&out), Some("/opt/homebrew/bin:/usr/bin"));
        assert_eq!(between_markers("no markers"), None);
        assert_eq!(between_markers(&format!("{MARKER}{MARKER}")), None);
    }

    #[test]
    fn env_output_is_parsed_without_shell_only_vars() {
        let vars = parse_env("PATH=/bin\0LG_CONFIG_FILE=a.yml,b=c.yml\0PWD=/tmp\0SHLVL=1\0");
        assert_eq!(
            vars,
            vec![("PATH".into(), "/bin".into()), ("LG_CONFIG_FILE".into(), "a.yml,b=c.yml".into())]
        );
    }

    #[test]
    fn apple_locales_become_posix_ones() {
        assert_eq!(posix_locale("en_GB\n").as_deref(), Some("en_GB.UTF-8"));
        assert_eq!(posix_locale("en_US@rg=sezzzz").as_deref(), Some("en_US.UTF-8"));
        assert_eq!(posix_locale("zh-Hans_CN").as_deref(), Some("zh_CN.UTF-8"));
        assert_eq!(posix_locale("en"), None);
    }
}
