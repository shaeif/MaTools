//! The real host on Windows. Each area is a thin wrapper over Windows APIs,
//! one file per area; logic belongs in the service or `matools-netlogic`.

mod adapters;
mod clock;
mod files;
mod firewall;
mod fixes;
mod frames;
mod hosts_file;
mod iperf;
mod listeners;
mod probes;
mod sharing;
mod sockets;
mod storage;
pub mod users;
mod wifi;

/// A Windows tool (`netsh.exe`, `ipconfig.exe`) by its full path in
/// System32, so a program of the same name elsewhere (beside the service,
/// on the PATH) is never run in its place.
pub(crate) fn system_tool(name: &str) -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    std::path::Path::new(&root)
        .join("System32")
        .join(format!("{name}.exe"))
}

/// The PC the service is running on.
#[derive(Debug, Default)]
pub struct WindowsHost;

impl WindowsHost {
    pub fn new() -> Self {
        WindowsHost
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_tools_are_run_from_system32() {
        for tool in ["netsh", "ipconfig"] {
            let path = super::system_tool(tool);
            assert!(path.is_file(), "{}", path.display());
            assert!(
                path.to_string_lossy()
                    .to_lowercase()
                    .ends_with(&format!(r"\system32\{tool}.exe")),
                "{}",
                path.display()
            );
        }
    }
}
