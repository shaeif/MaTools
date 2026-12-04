//! Rotating log files for the MaTools Service and the desktop app.
//!
//! | Program | Folder | Files |
//! |---|---|---|
//! | MaTools Service | `%ProgramData%\MaTools\logs` | `service.YYYY-MM-DD.log` |
//! | Desktop app | `%LOCALAPPDATA%\MaTools\logs` | `app.YYYY-MM-DD.log` |
//!
//! A new file starts every day; the newest [`KEEP_FILES`] are kept. Outside
//! Windows (development) both go to `$XDG_STATE_HOME/matools/logs`, or
//! `~/.local/state/matools/logs`. The level defaults to `info` and can be
//! changed with the `MATOOLS_LOG` environment variable (e.g. `MATOOLS_LOG=debug`).

use std::path::{Path, PathBuf};

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;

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

    let filter = EnvFilter::try_from_env("MATOOLS_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(file_writer)
                .with_ansi(false),
        )
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .try_init()?;

    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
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
