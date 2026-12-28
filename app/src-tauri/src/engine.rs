//! How the app reaches MaTools' engine: in the MaTools Service, or, in the
//! Microsoft Store version, which has no service, in this process with the
//! user's own rights (ADR 0007).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use matools_client::{Client, ClientError};
use matools_protocol::DEFAULT_ENDPOINT;
use matools_service::Service;

/// The engine in this process; never set where the service runs it.
static ENGINE: OnceLock<Arc<Service>> = OnceLock::new();

/// How long quitting waits for the servers to stop.
const CLOSING: Duration = Duration::from_secs(3);

/// How much fits between the app and its engine before the sender waits.
const BUFFER: usize = 64 * 1024;

/// Whether this app runs the engine itself. Development builds can be told
/// to, to try it without a package.
pub fn in_app() -> bool {
    matools_desktop::packaged()
        || (cfg!(debug_assertions) && std::env::var_os("MATOOLS_IN_APP").is_some())
}

/// Starts the engine if it runs in this app. To call once, before the
/// first [`connect`].
pub fn start() {
    if !in_app() {
        return;
    }
    #[cfg(windows)]
    {
        let host = Arc::new(matools_host::windows::WindowsHost::asking());
        tauri::async_runtime::block_on(async {
            ENGINE.get_or_init(|| matools_service::open_in_app(host));
        });
        tracing::info!("MaTools runs without its service: Windows asks before each change");
    }
}

/// Stops the servers this app runs, before it quits.
pub fn close() {
    if let Some(engine) = ENGINE.get() {
        let closed = tauri::async_runtime::block_on(async {
            tokio::time::timeout(CLOSING, matools_service::close(engine)).await
        });
        if closed.is_err() {
            tracing::warn!("the servers took too long to stop");
        }
    }
}

pub async fn connect() -> Result<Client, ClientError> {
    match ENGINE.get() {
        Some(engine) => {
            let (ours, theirs) = tokio::io::duplex(BUFFER);
            matools_service::transport::attach(engine, theirs);
            Ok(Client::over(ours))
        }
        None => Client::connect(DEFAULT_ENDPOINT).await,
    }
}
