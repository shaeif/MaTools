//! iperf3, without the service's rights. It is a separate program that
//! talks to other machines, so the service, which is SYSTEM, runs it as
//! Windows' own low-rights account for network services (LocalService),
//! with every privilege removed. The Store version, and a development
//! build, already run as the user and start it plainly.

use std::io::{self, BufRead, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows::Win32::Security::{
    CreateRestrictedToken, DISABLE_MAX_PRIVILEGE, LOGON32_LOGON_SERVICE, LOGON32_PROVIDER_DEFAULT,
    LogonUserW,
};
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::WindowsHost;
use super::users::running_as_system;
use crate::elevation::argument;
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
        let program = program()?;
        if running_as_system()? {
            return run_with_few_rights(&program, args);
        }
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW.0)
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

/// Ends the program when dropped.
struct Ending(OwnedHandle);

impl Drop for Ending {
    fn drop(&mut self) {
        // SAFETY: our own handle to it. It may have ended already.
        let _ = unsafe { TerminateProcess(HANDLE(self.0.as_raw_handle()), 1) };
    }
}

fn owned(handle: HANDLE) -> OwnedHandle {
    // SAFETY: every caller passes a handle Windows just gave it.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

/// A pipe: the end to read from, and the end the program writes to.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    // SAFETY: both receive handles owned below.
    unsafe { CreatePipe(&mut read, &mut write, None, 0) }?;
    let (read, write) = (owned(read), owned(write));
    // SAFETY: an open handle.
    unsafe {
        SetHandleInformation(
            HANDLE(write.as_raw_handle()),
            HANDLE_FLAG_INHERIT.0,
            HANDLE_FLAG_INHERIT,
        )
    }?;
    Ok((read, write))
}

/// LocalService, with no privileges.
fn few_rights() -> io::Result<OwnedHandle> {
    let mut service = HANDLE::default();
    // SAFETY: Windows' own account, which has no password.
    unsafe {
        LogonUserW(
            w!("LocalService"),
            w!("NT AUTHORITY"),
            PCWSTR::null(),
            LOGON32_LOGON_SERVICE,
            LOGON32_PROVIDER_DEFAULT,
            &mut service,
        )
    }?;
    let service = owned(service);
    let mut restricted = HANDLE::default();
    // SAFETY: a valid token; `restricted` receives a handle owned below.
    unsafe {
        CreateRestrictedToken(
            HANDLE(service.as_raw_handle()),
            DISABLE_MAX_PRIVILEGE,
            None,
            None,
            None,
            &mut restricted,
        )
    }?;
    Ok(owned(restricted))
}

fn run_with_few_rights(program: &std::path::Path, args: &[String]) -> io::Result<IperfProcess> {
    let token = few_rights()?;
    let token = HANDLE(token.as_raw_handle());
    let (out, out_end) = pipe()?;
    let (err, err_end) = pipe()?;

    let mut line = argument(&program.to_string_lossy());
    for arg in args {
        line.push(' ');
        line.push_str(&argument(arg));
    }
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let application = HSTRING::from(program);
    let folder = HSTRING::from(program.parent().unwrap_or(program));

    // It inherits only its own two ends, nothing else the service has open.
    let inherit = [
        HANDLE(out_end.as_raw_handle()),
        HANDLE(err_end.as_raw_handle()),
    ];
    let mut size = 0;
    // SAFETY: asks for the size only.
    let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
    let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
    let attributes = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdOutput = inherit[0];
    startup.StartupInfo.hStdError = inherit[1];
    startup.lpAttributeList = attributes;
    let mut environment = std::ptr::null_mut();
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: every buffer outlives the calls, and the list and environment
    // are freed whatever happens once they are made.
    unsafe {
        InitializeProcThreadAttributeList(Some(attributes), 1, None, &mut size)?;
        let result = UpdateProcThreadAttribute(
            attributes,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(inherit.as_ptr().cast()),
            size_of_val(&inherit),
            None,
            None,
        )
        .and_then(|()| CreateEnvironmentBlock(&mut environment, Some(token), false))
        .and_then(|()| {
            CreateProcessAsUserW(
                Some(token),
                &application,
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                true,
                CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                Some(environment),
                &folder,
                &startup.StartupInfo,
                &mut started,
            )
        });
        if !environment.is_null() {
            let _ = DestroyEnvironmentBlock(environment);
        }
        DeleteProcThreadAttributeList(attributes);
        result?;
    }
    drop(owned(started.hThread));
    let process = Ending(owned(started.hProcess));
    // Ours must close, or reading would never see the end.
    drop((out_end, err_end));

    let (sender, output) = mpsc::channel(256);
    read_lines(out.into(), sender.clone(), OutputLine::Out)?;
    read_lines(err.into(), sender, OutputLine::Err)?;
    Ok(IperfProcess::new(output, Box::new(process)))
}

fn read_lines(
    pipe: std::fs::File,
    sender: mpsc::Sender<OutputLine>,
    kind: fn(String) -> OutputLine,
) -> io::Result<()> {
    std::thread::Builder::new()
        .name("matools-iperf3".into())
        .spawn(move || forward_lines(pipe, &sender, kind))?;
    Ok(())
}

fn forward_lines(
    pipe: impl Read,
    sender: &mpsc::Sender<OutputLine>,
    kind: fn(String) -> OutputLine,
) {
    for line in io::BufReader::new(pipe).lines() {
        let Ok(line) = line else { return };
        if sender.blocking_send(kind(line)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run as SYSTEM, with MATOOLS_TEST_IPERF3 naming an iperf3.exe that
    /// LocalService can read.
    #[tokio::test]
    #[ignore = "needs SYSTEM and iperf3"]
    async fn the_service_runs_iperf3_with_few_rights() {
        assert!(running_as_system().unwrap());
        let program = std::path::PathBuf::from(std::env::var_os("MATOOLS_TEST_IPERF3").unwrap());
        let args = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();

        let whoami = super::super::system_tool("whoami");
        let mut who = run_with_few_rights(&whoami, &args("/all")).unwrap();
        let mut said = String::new();
        while let Some(OutputLine::Out(line) | OutputLine::Err(line)) = who.output.recv().await {
            said.push_str(&line);
            said.push('\n');
        }
        assert!(said.contains("S-1-5-19"), "LocalService: {said}");
        assert!(!said.contains("S-1-5-32-544"), "no administrator: {said}");
        assert!(!said.contains("SeImpersonatePrivilege"), "{said}");

        let mut server =
            run_with_few_rights(&program, &args("-s -p 52999 --json-stream --forceflush")).unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let mut client = run_with_few_rights(
            &program,
            &args("-c 127.0.0.1 -p 52999 -t 1 --json-stream --forceflush"),
        )
        .unwrap();
        let mut lines = Vec::new();
        while let Some(line) = client.output.recv().await {
            lines.push(line);
        }
        assert!(
            lines
                .iter()
                .any(|l| matches!(l, OutputLine::Out(t) if t.contains("\"event\":\"end\""))),
            "{lines:?}"
        );
        assert!(server.output.recv().await.is_some(), "the server reports");
        drop(server);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        std::net::TcpListener::bind("127.0.0.1:52999").expect("dropping it ends the server");
    }
}
