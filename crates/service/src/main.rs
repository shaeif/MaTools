//! `matools-service` command line.
//!
//! - no arguments: started by Windows as the MaTools Service (outside Windows:
//!   same as `--console`)
//! - `--console`: run in this terminal until Ctrl+C (development)
//! - `install` (Windows): register the Windows service, or update an existing
//!   registration, and start it
//! - `stop` (Windows): stop the service and wait for it (before replacing files)
//! - `uninstall` (Windows): stop and remove the service, end the Internet
//!   Sharing it turned on, then remove every firewall rule named "MaTools – …"
//!
//! The setup program runs `install`, `stop` and `uninstall`
//! (`app/src-tauri/windows/hooks.nsh`).

use std::process::ExitCode;
use std::sync::Arc;

use matools_host::Host;
use matools_logging::Program;
use matools_protocol::DEFAULT_ENDPOINT;

fn main() -> ExitCode {
    let argument = std::env::args().nth(1);
    // Before anything is read or written there, the log included.
    #[cfg(windows)]
    let secured = (argument.as_deref() != Some("--console")).then(|| {
        use matools_host::windows::{data_folder, storage};
        data_folder::secure().and_then(|aside| storage::move_secrets().map(|()| aside))
    });
    #[cfg(windows)]
    let log_to_file = !matches!(secured, Some(Err(_)));
    #[cfg(not(windows))]
    let log_to_file = true;
    let _log = match log_to_file.then(|| matools_logging::init(Program::Service)) {
        None => None,
        Some(Ok(guard)) => Some(guard),
        Some(Err(error)) => {
            eprintln!("could not open the log files: {error}");
            None
        }
    };
    #[cfg(windows)]
    match secured {
        Some(Ok(aside)) if !aside.is_empty() => {
            tracing::warn!(
                ?aside,
                "set aside files in the data folder that others made"
            );
        }
        Some(Err(error)) => {
            tracing::error!(%error, "could not secure the data folder; saved settings are not used");
            eprintln!("matools-service: could not secure the data folder: {error}");
        }
        _ => {}
    }
    let result = match argument.as_deref() {
        Some("--console") => run_in_console(),
        #[cfg(not(windows))]
        None => run_in_console(),
        #[cfg(windows)]
        None => matools_service::scm::run_as_service(host()),
        #[cfg(windows)]
        Some("install") => matools_service::scm::install(),
        #[cfg(windows)]
        Some("stop") => matools_service::scm::stop(),
        #[cfg(windows)]
        Some("uninstall") => matools_service::scm::uninstall(host()),
        Some(other) => Err(format!("unknown argument {other:?}").into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "service failed");
            // Also on stderr, so the setup program's details log shows it.
            eprintln!("matools-service: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_in_console() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Runtime::new()?;
    // Development: any program may connect.
    runtime.block_on(matools_service::run(
        host(),
        DEFAULT_ENDPOINT,
        None,
        async {
            let _ = tokio::signal::ctrl_c().await;
        },
    ))?;
    Ok(())
}

#[cfg(windows)]
fn host() -> Arc<dyn Host> {
    Arc::new(matools_host::windows::WindowsHost::new())
}

/// Outside Windows there is no real host; the development build pretends.
#[cfg(not(windows))]
fn host() -> Arc<dyn Host> {
    tracing::warn!("not on Windows: running against the fake host");
    Arc::new(matools_host::fake::FakeHost::new())
}
