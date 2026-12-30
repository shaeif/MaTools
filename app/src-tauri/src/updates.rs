//! Updates: once a day the app asks this repository's GitHub releases for a
//! newer MaTools (Tauri's updater, `latest.json`). A newer one is offered in
//! the Toolbox; it is installed only when the technician clicks, which runs
//! its setup program: that restarts the MaTools Service (its running servers
//! come back) and the app.
//!
//! Only installed builds with the update signing key's public half look for
//! updates; development builds never do.

use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::widgets::Desktop;

/// How long after the app starts the first check may happen.
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(60);
/// How often whether a check is due is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);

/// A newer MaTools on GitHub.
#[derive(Debug, Clone, Serialize)]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: Option<String>,
}

/// The newer version the last check found, if any.
#[derive(Default)]
pub struct Updates(Mutex<Option<AvailableUpdate>>);

impl Updates {
    fn found(&self) -> Option<AvailableUpdate> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, update: Option<AvailableUpdate>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = update;
    }
}

/// Whether this build can check: an installed build whose configuration
/// carries the update signing key's public half (`tauri.release.conf.json`,
/// used for the setup program only: the Store updates its own version).
fn enabled<R: Runtime>(app: &AppHandle<R>) -> bool {
    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|updater| updater.get("pubkey"))
        .and_then(|key| key.as_str())
        .unwrap_or_default();
    !cfg!(debug_assertions) && !pubkey.is_empty()
}

/// Starts the daily check, on its own thread.
pub fn start(app: &AppHandle) {
    app.manage(Updates::default());
    if !enabled(app) {
        tracing::info!("updates are not checked in this build");
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_AFTER).await;
        loop {
            let last = app.state::<Desktop>().last_update_check();
            if matools_desktop::update_check_due(last, SystemTime::now()) {
                check(&app).await;
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
    });
}

async fn check(app: &AppHandle) {
    let found = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    // Counted as a check even when GitHub can't be reached: the next try is
    // a day later, never a stream of retries.
    app.state::<Desktop>().update_checked(SystemTime::now());
    match found {
        Ok(Some(update)) => {
            tracing::info!(version = %update.version, "a newer MaTools is available");
            let available = AvailableUpdate {
                version: update.version.clone(),
                notes: update.body.clone(),
            };
            app.state::<Updates>().set(Some(available.clone()));
            if let Err(error) = app.emit("update-available", available) {
                tracing::warn!(%error, "could not tell the widgets about the update");
            }
        }
        Ok(None) => {
            tracing::info!("MaTools is up to date");
            app.state::<Updates>().set(None);
        }
        Err(error) => tracing::warn!(%error, "could not check for updates"),
    }
}

/// The newer version the daily check found, if any.
#[tauri::command]
pub fn available_update(app: AppHandle) -> Option<AvailableUpdate> {
    app.state::<Updates>().found()
}

/// Downloads and installs the newer version. Its setup program restarts the
/// MaTools Service and this app.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if !enabled(&app) {
        return Err("this build is not set up for updates".into());
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("MaTools is already up to date")?;
    tracing::info!(version = %update.version, "installing the update");
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| {
            tracing::warn!(%error, "the update could not be installed");
            error.to_string()
        })?;
    // Windows runs the setup program and ends this app; elsewhere, restart.
    app.restart();
}

#[cfg(test)]
mod tests {
    fn pubkey(config: &str) -> String {
        let config: serde_json::Value = serde_json::from_str(config).unwrap();
        config["plugins"]["updater"]["pubkey"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn only_the_setup_programs_build_looks_for_updates() {
        assert!(!pubkey(include_str!("../tauri.release.conf.json")).is_empty());
        assert!(pubkey(include_str!("../tauri.conf.json")).is_empty());
    }
}
