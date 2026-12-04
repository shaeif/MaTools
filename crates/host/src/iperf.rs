//! iperf3: the bundled program, run with arguments, its output read line by
//! line as it comes.

use std::io;

use tokio::sync::mpsc;

/// One line iperf3 wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputLine {
    /// Standard output (with `--json-stream`, one JSON event per line).
    Out(String),
    /// Standard error.
    Err(String),
}

/// A running iperf3. It is stopped when this is dropped.
pub struct IperfProcess {
    /// iperf3's lines; closed once it has exited.
    pub output: mpsc::Receiver<OutputLine>,
    /// Holds the process; dropping it ends the process.
    _guard: Box<dyn Send + Sync>,
}

impl IperfProcess {
    pub fn new(output: mpsc::Receiver<OutputLine>, guard: Box<dyn Send + Sync>) -> Self {
        IperfProcess {
            output,
            _guard: guard,
        }
    }
}

pub trait Iperf {
    /// Starts iperf3 with `args`. Fails with [`io::ErrorKind::NotFound`]
    /// when the program isn't installed. Needs a Tokio runtime.
    fn run_iperf(&self, args: &[String]) -> io::Result<IperfProcess>;
}
