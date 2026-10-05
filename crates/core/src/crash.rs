//! Crash logging: a panic hook that writes a crash log file.
//!
//! On any panic, the hook writes `crash-<unix seconds>-<pid>.log` into the
//! crash folder with the panic message, location, thread, and a backtrace,
//! then calls the previous hook (which prints to stderr as usual).

use std::backtrace::Backtrace;
use std::fmt::Write as _;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Installs the crash-log panic hook. `app_name` and `version` are written to
/// the log header. Call once, early in `main`, after logging is set up.
pub fn install_panic_hook(crash_dir: PathBuf, app_name: &'static str, version: &'static str) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let report = format_report(info, app_name, version);
        match write_report(&crash_dir, &report) {
            Ok(path) => {
                tracing::error!(path = %path.display(), "panic: crash log written");
                eprintln!("crash log written to {}", path.display());
            }
            Err(e) => eprintln!("failed to write crash log to {}: {e}", crash_dir.display()),
        }
        previous(info);
    }));
}

fn format_report(info: &PanicHookInfo<'_>, app_name: &str, version: &str) -> String {
    let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_owned()
    };
    let location = info
        .location()
        .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_else(|| "<unknown>".to_owned());
    let thread = std::thread::current();

    let mut out = String::new();
    let _ = writeln!(out, "{app_name} {version} crashed");
    let _ = writeln!(out, "time (unix seconds): {}", unix_seconds());
    let _ = writeln!(
        out,
        "os: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(out, "thread: {}", thread.name().unwrap_or("<unnamed>"));
    let _ = writeln!(out, "location: {location}");
    let _ = writeln!(out, "message: {message}");
    let _ = writeln!(out, "\nbacktrace:\n{}", Backtrace::force_capture());
    out
}

fn write_report(dir: &Path, report: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!(
        "crash-{}-{}.log",
        unix_seconds(),
        std::process::id()
    ));
    std::fs::write(&path, report)?;
    Ok(path)
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_report_creates_folder_and_file() {
        let dir = std::env::temp_dir().join(format!("engine-crash-test-{}", std::process::id()));
        let path = write_report(&dir, "hello").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
