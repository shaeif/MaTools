//! The Rust side of the MaTools desktop app.
//!
//! Widget screens (Svelte, in `app/src`) call the Tauri commands in
//! [`commands`]; those reach the MaTools Service through `matools-client`.

mod commands;

use matools_logging::Program;

pub fn run() {
    let _log = match matools_logging::init(Program::App) {
        Ok(guard) => Some(guard),
        Err(error) => {
            eprintln!("could not open the log files: {error}");
            None
        }
    };
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::service_status])
        .run(tauri::generate_context!())
        .expect("the desktop app failed to start");
}
