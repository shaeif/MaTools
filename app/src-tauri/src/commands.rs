//! Tauri commands about the MaTools Service. Each one mirrors a method of
//! the `ServiceClient` interface in `app/src/lib/service/client.ts`, and its
//! return type matches the TypeScript type there. The widget window commands
//! are in [`crate::widgets`].

use matools_client::ClientError;
use matools_protocol::service::{Server, StatusReply};
use matools_protocol::{ErrorReply, PROTOCOL_VERSION, Reply, Request};

use crate::engine;
use crate::status::{self, ServiceStatus};

#[tauri::command]
pub async fn service_status() -> ServiceStatus {
    match ask_status().await {
        Ok(reply) => status::from_reply(reply, env!("CARGO_PKG_VERSION"), PROTOCOL_VERSION),
        Err(ClientError::NotRunning) => ServiceStatus::NotRunning,
        Err(error) => {
            tracing::warn!(%error, "could not get the service status");
            ServiceStatus::NotRunning
        }
    }
}

async fn ask_status() -> Result<StatusReply, ClientError> {
    let mut client = engine::connect().await?;
    match client.request(Request::ServiceStatus).await? {
        Reply::ServiceStatus(status) => Ok(status),
        other => Err(ClientError::UnexpectedReply(Box::new(other))),
    }
}

/// The servers running in the MaTools Service; none if it is not running.
#[tauri::command]
pub async fn running_servers() -> Vec<Server> {
    let ask = async {
        let mut client = engine::connect().await?;
        match client.request(Request::RunningServers).await? {
            Reply::RunningServers(reply) => Ok(reply.running),
            other => Err(ClientError::UnexpectedReply(Box::new(other))),
        }
    };
    match ask.await {
        Ok(running) => running,
        Err(ClientError::NotRunning) => Vec::new(),
        Err(error) => {
            tracing::warn!(%error, "could not ask which servers are running");
            Vec::new()
        }
    }
}

/// Asks Windows to start the MaTools Service. `false` if it could not.
#[tauri::command]
pub async fn start_service() -> bool {
    let started = tauri::async_runtime::spawn_blocking(matools_desktop::start_service).await;
    match started {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not start the MaTools Service");
            false
        }
        Err(error) => {
            tracing::warn!(%error, "starting the MaTools Service did not finish");
            false
        }
    }
}

/// Asks an administrator to approve this Windows account for changes
/// (ADR 0005), through Windows' own prompt. Resolves once the prompt and
/// its command are done: `approved`, `cancelled` or `failed`. The widgets
/// then ask the service for its status again: that, not this, says whether
/// the account may now change the PC.
#[tauri::command]
pub async fn approve_account() -> &'static str {
    let asked = tauri::async_runtime::spawn_blocking(matools_desktop::approve_this_account).await;
    match asked {
        Ok(Ok(matools_desktop::Approval::Done)) => {
            tracing::info!("an administrator approved this account");
            "approved"
        }
        Ok(Ok(matools_desktop::Approval::Cancelled)) => "cancelled",
        Ok(Ok(matools_desktop::Approval::Failed(code))) => {
            tracing::warn!(code, "approving this account failed");
            "failed"
        }
        Ok(Err(error)) => {
            tracing::warn!(%error, "could not ask an administrator to approve this account");
            "failed"
        }
        Err(error) => {
            tracing::warn!(%error, "approving this account did not finish");
            "failed"
        }
    }
}

/// Sends one request to the MaTools Service and returns its reply's data.
/// Behind `ServiceClient.request` in the widgets, so a new service request
/// needs no command of its own. Fails with the service's `{code, detail}`,
/// or `not_running` / `failed` when it could not be asked.
#[tauri::command]
pub async fn service_request(request: Request) -> Result<serde_json::Value, ErrorReply> {
    let mut client = engine::connect().await.map_err(request_failed)?;
    let reply = client.request(request).await.map_err(request_failed)?;
    Ok(reply_data(&reply))
}

/// The `data` of a reply as the service sends it (`{"reply": …, "data": …}`).
fn reply_data(reply: &Reply) -> serde_json::Value {
    match serde_json::to_value(reply) {
        Ok(serde_json::Value::Object(mut fields)) => {
            fields.remove("data").unwrap_or(serde_json::Value::Null)
        }
        _ => serde_json::Value::Null,
    }
}

fn request_failed(error: ClientError) -> ErrorReply {
    match error {
        ClientError::Refused(reply) => reply,
        ClientError::NotRunning => ErrorReply {
            code: "not_running".into(),
            detail: error.to_string(),
        },
        other => {
            tracing::warn!(error = %other, "a request to the MaTools Service failed");
            ErrorReply {
                code: "failed".into(),
                detail: other.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use matools_protocol::service::RunningServersReply;

    #[test]
    fn project_pages_go_only_to_the_projects_own_addresses() {
        for page in [
            "website", "author", "source", "issues", "privacy", "licence",
        ] {
            let url = project_page_url(page).expect(page);
            assert!(
                url.starts_with("https://github.com/shaeif")
                    || url.starts_with("https://shaeif.github.io/MaTools"),
                "{page}: {url}"
            );
        }
        assert_eq!(
            project_page_url("issues"),
            Some("https://github.com/shaeif/MaTools/issues")
        );
        assert_eq!(project_page_url("https://example.com"), None);
        assert_eq!(project_page_url(""), None);
    }

    #[test]
    fn the_service_log_opened_is_the_newest_one() {
        let folder = std::env::temp_dir().join(format!("matools-logs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in [
            "service.2026-12-04.log",
            "service.2026-12-05.log",
            "app.2026-12-06.log",
            "service.2026-12-03.log",
            "notes.txt",
        ] {
            std::fs::write(folder.join(name), "").unwrap();
        }

        let newest = newest_log(&folder, "service.");
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(newest, Some(folder.join("service.2026-12-05.log")));
        assert_eq!(newest_log(&folder, "service."), None);
    }

    #[test]
    fn hands_the_widget_only_the_reply_data() {
        let reply = Reply::RunningServers(RunningServersReply {
            running: vec![Server::Tftp],
        });

        assert_eq!(
            reply_data(&reply),
            serde_json::json!({ "running": ["tftp"] })
        );
    }

    #[test]
    fn widgets_send_requests_as_method_and_params() {
        let request: Request =
            serde_json::from_value(serde_json::json!({ "method": "ip_config.adapters" })).unwrap();

        assert_eq!(request, Request::IpConfigAdapters);
    }
}

/// Asks the technician to choose a folder, starting in `start` if it exists.
/// `None` if they cancelled.
#[tauri::command]
pub async fn pick_folder(app: tauri::AppHandle, start: Option<String>) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file();
    if let Some(start) = start.filter(|s| std::path::Path::new(s).is_dir()) {
        dialog = dialog.set_directory(start);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .ok()
        .flatten()?;
    picked
        .into_path()
        .ok()
        .map(|path| path.display().to_string())
}

/// Asks the technician to choose a file with one of these extensions (the
/// `filter` type), starting in `start` if it exists. `None` if they
/// cancelled.
#[tauri::command]
pub async fn pick_file(
    app: tauri::AppHandle,
    filter: String,
    extensions: Vec<String>,
    start: Option<String>,
) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let mut dialog = app.dialog().file().add_filter(filter, &extensions);
    if let Some(start) = start.filter(|s| std::path::Path::new(s).is_dir()) {
        dialog = dialog.set_directory(start);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .ok()
        .flatten()?;
    picked
        .into_path()
        .ok()
        .map(|path| path.display().to_string())
}

/// Asks where to save a file (suggesting `name`, of the `filter` type, e.g.
/// "CSV" with extension "csv") and writes `contents` there. The path
/// written, or `None` if they cancelled.
#[tauri::command]
pub async fn save_file(
    app: tauri::AppHandle,
    name: String,
    filter: String,
    extension: String,
    contents: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter(filter, &[extension.as_str()]);
    let Some(picked) = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .ok()
        .flatten()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|error| error.to_string())?;
    std::fs::write(&path, contents).map_err(|error| error.to_string())?;
    Ok(Some(path.display().to_string()))
}

/// Opens the hosts file in Notepad, to read it as a whole. (Notepad runs
/// as the user, so saving there needs it started as administrator; MaTools
/// saves through the service.)
#[tauri::command]
pub fn open_hosts_file() -> Result<(), String> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let hosts = std::path::Path::new(&root).join(r"System32\drivers\etc\hosts");
    std::process::Command::new("notepad.exe")
        .arg(hosts)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Where Npcap is downloaded from (Neighbor Discovery and Packet Capture need it;
/// MaTools may not bundle it, see ADR 0003).
const NPCAP_DOWNLOAD: &str = "https://npcap.com/#download";

/// Opens Npcap's official download page in the default browser.
#[tauri::command]
pub fn open_npcap_download() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(NPCAP_DOWNLOAD)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Opens Windows' settings page for apps that may use the location, which
/// reading the Wi-Fi needs.
#[tauri::command]
pub fn open_location_settings() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-location")
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The address of one of the project's own pages, by the name the About
/// widget uses. Only these open: the widget cannot send any other address.
fn project_page_url(page: &str) -> Option<&'static str> {
    Some(match page {
        "website" => "https://shaeif.github.io/MaTools/",
        "author" => "https://github.com/shaeif",
        "source" => "https://github.com/shaeif/MaTools",
        "issues" => "https://github.com/shaeif/MaTools/issues",
        "privacy" => "https://github.com/shaeif/MaTools/blob/main/PRIVACY.md",
        "licence" => "https://github.com/shaeif/MaTools/blob/main/LICENSE",
        _ => return None,
    })
}

/// Opens one of the project's own pages in the default browser.
#[tauri::command]
pub fn open_project_page(page: String) -> Result<(), String> {
    let url = project_page_url(&page).ok_or_else(|| format!("{page} is not a project page"))?;
    std::process::Command::new("explorer.exe")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// An error in a widget's screen (JavaScript), for the app log.
#[tauri::command]
pub fn log_ui_error(window: tauri::WebviewWindow, message: String) {
    tracing::error!(target: "matools::ui", window = window.label(), "{message}");
}

/// Opens the MaTools Service's newest log in Notepad, or its log folder if
/// it has none yet. Signed-in users can read the log; the service writes it.
#[tauri::command]
pub fn open_service_log() -> Result<(), String> {
    // Without the service, the app's log has what it would have written.
    let (writer, prefix) = if engine::in_app() {
        (matools_logging::Program::App, "app.")
    } else {
        (matools_logging::Program::Service, "service.")
    };
    let folder = matools_logging::log_dir(writer);
    let (program, path) = match newest_log(&folder, prefix) {
        Some(log) => ("notepad.exe", log),
        None if folder.is_dir() => ("explorer.exe", folder),
        None => return Err("there are no logs yet".into()),
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Shows the log folder of the service (`service`) or this app (`app`) in
/// File Explorer: every day's log and the crash reports.
#[tauri::command]
pub fn open_log_folder(program: String) -> Result<(), String> {
    let program = match program.as_str() {
        "service" => matools_logging::Program::Service,
        "app" => matools_logging::Program::App,
        _ => return Err(format!("{program} has no logs")),
    };
    let folder = matools_logging::log_dir(program);
    if !folder.is_dir() {
        return Err("there are no logs yet".into());
    }
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The newest `<prefix>YYYY-MM-DD.log` in `folder`: the names sort by date.
fn newest_log(folder: &std::path::Path, prefix: &str) -> Option<std::path::PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(prefix) && name.ends_with(".log"))
        })
        .max()
}

/// Shows a folder in File Explorer. Only existing folders are opened.
#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    let folder = std::path::Path::new(&path);
    if !folder.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
