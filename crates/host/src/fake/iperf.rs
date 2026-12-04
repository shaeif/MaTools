use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::mpsc;

use super::FakeHost;
use crate::iperf::{Iperf, IperfProcess, OutputLine};

/// What the fake iperf3 writes for a run: lines after delays, then it
/// exits, or keeps running (a server) until stopped.
#[derive(Debug, Clone, Default)]
pub struct IperfScript {
    pub lines: Vec<(Duration, OutputLine)>,
    pub keep_running: bool,
}

#[derive(Debug, Default)]
pub(super) struct Iperf3 {
    installed: bool,
    script: IperfScript,
    runs: Vec<Vec<String>>,
    alive: Arc<AtomicUsize>,
}

impl Iperf for FakeHost {
    fn run_iperf(&self, args: &[String]) -> io::Result<IperfProcess> {
        let (script, alive) = {
            let mut state = self.state();
            if !state.iperf.installed {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "iperf3.exe is missing",
                ));
            }
            state.iperf.runs.push(args.to_vec());
            (state.iperf.script.clone(), state.iperf.alive.clone())
        };
        alive.fetch_add(1, Ordering::SeqCst);
        let guard = Alive(alive);
        let (sender, output) = mpsc::channel(256);
        let task = tokio::spawn(async move {
            for (delay, line) in script.lines {
                tokio::time::sleep(delay).await;
                if sender.send(line).await.is_err() {
                    return;
                }
            }
            if script.keep_running {
                std::future::pending::<()>().await;
            }
        });
        Ok(IperfProcess::new(output, Box::new((guard, Abort(task)))))
    }
}

/// Counts the fake processes still running.
struct Alive(Arc<AtomicUsize>);

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Ends the fake process's writing when it is stopped.
struct Abort(tokio::task::JoinHandle<()>);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl FakeHost {
    /// iperf3 is installed and every run writes `script`.
    pub fn set_iperf(&self, script: IperfScript) {
        let mut state = self.state();
        state.iperf.installed = true;
        state.iperf.script = script;
    }

    /// The arguments of every iperf3 run, oldest first.
    pub fn iperf_runs(&self) -> Vec<Vec<String>> {
        self.state().iperf.runs.clone()
    }

    /// How many iperf3 processes are still running.
    pub fn iperf_running(&self) -> usize {
        self.state().iperf.alive.load(Ordering::SeqCst)
    }
}
