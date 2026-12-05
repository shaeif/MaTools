//! Rotating log files for the MaTools Service and the desktop app.
//!
//! | Program | Folder | Files |
//! |---|---|---|
//! | MaTools Service | `%ProgramData%\MaTools\logs` | `service.YYYY-MM-DD.log` |
//! | Desktop app | `%LOCALAPPDATA%\MaTools\logs` | `app.YYYY-MM-DD.log` |
//!
//! A new file starts every day; the newest [`KEEP_FILES`] are kept. Outside
//! Windows (development) both go to `$XDG_STATE_HOME/matools/logs`, or
//! `~/.local/state/matools/logs`. MaTools' own lines are kept down to
//! `debug` (every request, reply and change), other libraries' from `info`;
//! the `MATOOLS_LOG` environment variable changes that (e.g. `MATOOLS_LOG=trace`).
//!
//! Every line starts with its time (UTC): output that spans several lines,
//! such as what `netsh` printed, gets the time of its event on each line.
//!
//! A panic is logged and also written, with its thread and a backtrace, to
//! `service-crash.log` / `app-crash.log` in the same folder.

use std::io::Write;
use std::path::{Path, PathBuf};

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;

/// What is logged unless `MATOOLS_LOG` says otherwise: MaTools' crates (all
/// named `matools…`) in detail, other libraries' notices and up.
pub const DEFAULT_LEVELS: &str = "info,matools=debug";

/// How many daily log files are kept per program.
pub const KEEP_FILES: usize = 14;

/// Which program is logging; decides the folder and file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Service,
    App,
}

impl Program {
    fn file_prefix(self) -> &'static str {
        match self {
            Program::Service => "service",
            Program::App => "app",
        }
    }
}

/// The folder `program` writes its logs to.
pub fn log_dir(program: Program) -> PathBuf {
    platform_log_dir(program)
}

#[cfg(windows)]
fn platform_log_dir(program: Program) -> PathBuf {
    let base = match program {
        Program::Service => {
            std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into())
        }
        Program::App => std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()),
    };
    PathBuf::from(base).join("MaTools").join("logs")
}

#[cfg(not(windows))]
fn platform_log_dir(_program: Program) -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    state.join("matools").join("logs")
}

/// Sends `tracing` output to the rotating files in [`log_dir`] (and to stderr).
///
/// Keep the returned guard alive until the program exits; dropping it flushes
/// the last lines.
pub fn init(program: Program) -> Result<WorkerGuard, Box<dyn std::error::Error + Send + Sync>> {
    init_in(program, &log_dir(program))
}

/// Like [`init`], writing to `dir` instead of the standard folder.
pub fn init_in(
    program: Program,
    dir: &Path,
) -> Result<WorkerGuard, Box<dyn std::error::Error + Send + Sync>> {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    std::fs::create_dir_all(dir)?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix(program.file_prefix())
        .filename_suffix("log")
        .max_log_files(KEEP_FILES)
        .build(dir)?;
    let (file_writer, guard) = tracing_appender::non_blocking(appender);

    let filter =
        EnvFilter::try_from_env("MATOOLS_LOG").unwrap_or_else(|_| EnvFilter::new(DEFAULT_LEVELS));
    tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(move || Stamped(file_writer.clone()))
                .with_ansi(false),
        )
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .try_init()?;

    let crash_log = dir.join(format!("{}-crash.log", program.file_prefix()));
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        tracing::error!(thread, "panic: {info}");
        write_crash(&crash_log, program, thread, &info.to_string());
        default_panic(info);
    }));

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        dir = %dir.display(),
        "{} started",
        program.file_prefix()
    );
    Ok(guard)
}

/// Appends a crash report to `path`: when, which version, which thread, the
/// panic and a backtrace. Written straight to the file (not through the
/// background log writer), so it is there even if the program ends now.
fn write_crash(path: &Path, program: Program, thread: &str, panic: &str) {
    let report = format!(
        "{} CRASH {} {} in thread '{thread}': {panic}\nbacktrace:\n{}\n",
        now(),
        program.file_prefix(),
        env!("CARGO_PKG_VERSION"),
        std::backtrace::Backtrace::force_capture(),
    );
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(stamp_lines(&report).as_bytes()));
    if let Err(error) = written {
        tracing::error!(%error, path = %path.display(), "could not write the crash log");
    }
}

/// The time now, as the log lines show it.
fn now() -> String {
    use tracing_subscriber::fmt::time::{FormatTime, SystemTime};
    let mut text = String::new();
    let _ = SystemTime.format_time(&mut tracing_subscriber::fmt::format::Writer::new(&mut text));
    text
}

/// Gives every line of one logged event the event's time (its first word),
/// so no line in the file is without one; blank lines are dropped.
fn stamp_lines(event: &str) -> String {
    let stamp = event.split(' ').next().unwrap_or_default();
    let mut stamped = String::with_capacity(event.len() + 64);
    for (index, line) in event.lines().enumerate() {
        if index == 0 {
            stamped.push_str(line);
        } else if line.trim().is_empty() {
            continue;
        } else {
            stamped.push_str(stamp);
            stamped.push_str("    ");
            stamped.push_str(line);
        }
        stamped.push('\n');
    }
    stamped
}

/// The log file writer, with [`stamp_lines`] applied to each event (the
/// formatter writes one whole event per call).
struct Stamped<W>(W);

impl<W: Write> Write for Stamped<W> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(buffer);
        if text.trim_end().contains('\n') {
            self.0.write_all(stamp_lines(&text).as_bytes())?;
        } else {
            self.0.write_all(buffer)?;
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}
