//! The Rust side of the MaTools desktop app.
//!
//! Widget screens (Svelte, in `app/src`) call the Tauri commands in
//! [`commands`] (the MaTools Service, through `matools-client`) and
//! [`widgets`] (their own window, through `matools-desktop`). The [`tray`]
//! icon (or Ctrl+Alt+M) shows and hides all widgets. [`updates`] looks for a newer
//! MaTools once a day.

mod commands;
mod devices;
mod engine;
mod relay;
mod status;
mod tray;
mod updates;
mod widgets;

use std::time::Duration;

use matools_desktop::{Launch, SettingsFile};
use matools_logging::Program;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::widgets::Desktop;

/// How often moved widgets are saved and the Windows accent colour checked.
const HOUSEKEEPING: Duration = Duration::from_secs(1);
/// How long Windows ending the app may wait for it: Windows allows 5 s.
#[cfg(windows)]
const SESSION_END: Duration = Duration::from_secs(4);
/// Hides or shows every widget, like a left click on the tray icon.
const TOGGLE_SHORTCUT: &str = "ctrl+alt+m";
/// How often a dragged widget is checked for having been let go, to snap it.
const SNAP_CHECK: Duration = Duration::from_millis(60);

pub fn run() {
    let _log = match matools_logging::init(Program::App) {
        Ok(guard) => Some(guard),
        Err(error) => {
            eprintln!("could not open the log files: {error}");
            None
        }
    };
    let launch = matools_desktop::launch();

    let app = tauri::Builder::default()
        // Started again (from the Start menu, say) while already running:
        // show the widgets of the running app instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            widgets::show_all(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        tray::toggle_widgets(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            start(app.handle(), launch)?;
            Ok(())
        })
        .on_window_event(widgets::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::service_status,
            commands::start_service,
            commands::approve_account,
            commands::running_servers,
            commands::service_request,
            commands::pick_folder,
            commands::pick_file,
            commands::open_folder,
            commands::open_hosts_file,
            commands::open_service_log,
            commands::log_ui_error,
            commands::open_log_folder,
            commands::open_npcap_download,
            commands::open_location_settings,
            commands::open_project_page,
            commands::save_file,
            devices::open_device,
            widgets::widget_state,
            widgets::widget_show,
            widgets::widget_set_pinned,
            widgets::widget_change_size,
            widgets::widget_close,
            widgets::open_widget,
            widgets::set_theme,
            widgets::set_restore_at_sign_in,
            updates::available_update,
            updates::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("the desktop app failed to start");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            // The last widget closing does not quit: the tray icon stays.
            // Quit from the tray asks with an exit code.
            if code.is_none() {
                api.prevent_exit();
            } else {
                app.state::<Desktop>().quit();
                engine::close();
            }
        }
    });
}

/// Saves and stops the servers when Windows ends the app (sign-out, or to
/// update or remove it), then ends the process: see
/// [`matools_desktop::on_session_end`].
#[cfg(windows)]
fn end_with_the_session(app: &AppHandle) {
    let app = app.clone();
    let hooked = matools_desktop::on_session_end(move || {
        tracing::info!("Windows is ending MaTools");
        // On its own thread, with a limit: this one may be in the middle of
        // something that holds what saving needs.
        let (done, finished) = std::sync::mpsc::channel();
        let app = app.clone();
        std::thread::spawn(move || {
            app.state::<Desktop>().quit();
            engine::close();
            let _ = done.send(());
        });
        let _ = finished.recv_timeout(SESSION_END);
        std::process::exit(0);
    });
    if let Err(error) = hooked {
        tracing::warn!(%error, "cannot tell when Windows ends the app");
    }
}

fn start(app: &AppHandle, launch: Launch) -> Result<(), Box<dyn std::error::Error>> {
    let settings = SettingsFile::load(app.path().app_config_dir()?.join("settings.json"));
    app.manage(Desktop::new(settings));
    tray::create(app)?;
    // Another app may own the shortcut already: the tray still works.
    if let Err(error) = app.global_shortcut().register(TOGGLE_SHORTCUT) {
        tracing::warn!(%error, "could not set up Ctrl+Alt+M");
    }
    #[cfg(windows)]
    end_with_the_session(app);
    engine::start();
    relay::start(app.clone());
    updates::start(app);

    let widgets = app.state::<Desktop>().widgets_at_start(launch);
    tracing::info!(?launch, count = widgets.len(), "opening widgets");
    for widget in &widgets {
        if let Err(error) = widgets::open(app, widget) {
            tracing::warn!(%error, tool = %widget.tool, "could not open a widget");
        }
    }

    // Development builds leave the sign-in start to the installed app.
    if !cfg!(debug_assertions) {
        match std::env::current_exe() {
            Ok(exe) => {
                if let Err(error) = matools_desktop::run_at_sign_in(&exe) {
                    tracing::warn!(%error, "could not set MaTools to start at sign-in");
                }
            }
            Err(error) => tracing::warn!(%error, "could not find the app's own path"),
        }
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(SNAP_CHECK);
            widgets::snap_settled(&handle);
        }
    });

    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(HOUSEKEEPING);
            let desktop = handle.state::<Desktop>();
            desktop.save_moves();
            // A widget closed or opened since: Show or Hide in the menu.
            tray::refresh(&handle);
            if desktop.refresh_accent() {
                widgets::broadcast_preferences(&handle);
            }
        }
    });
    Ok(())
}
