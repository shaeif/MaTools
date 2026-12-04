use std::io;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use super::WindowsHost;
use crate::iperf::{Iperf, IperfProcess, OutputLine};

/// iperf3.exe is installed in an `iperf3` folder next to the service (with
/// the DLLs it needs).
fn program() -> io::Result<std::path::PathBuf> {
    let path = std::env::current_exe()?.with_file_name(r"iperf3\iperf3.exe");
    if path.is_file() {
        Ok(path)
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is missing", path.display()),
        ))
    }
}

impl Iperf for WindowsHost {
    fn run_iperf(&self, args: &[String]) -> io::Result<IperfProcess> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut child = Command::new(program()?)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .spawn()?;
        let (sender, output) = mpsc::channel(256);
        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(forward(stdout, sender.clone(), OutputLine::Out));
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(forward(stderr, sender, OutputLine::Err));
        }
        Ok(IperfProcess::new(
            output,
            Box::new(std::sync::Mutex::new(child)),
        ))
    }
}

async fn forward(
    stream: impl AsyncRead + Unpin,
    sender: mpsc::Sender<OutputLine>,
    kind: fn(String) -> OutputLine,
) {
    let mut lines = BufReader::new(stream).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if sender.send(kind(line)).await.is_err() {
            return;
        }
    }
}
