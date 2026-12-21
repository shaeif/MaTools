//! Running as a Windows service, and registering / removing it.
//!
//! Thin on purpose: the work happens in [`crate::run`], which the console mode
//! and the tests also use.

use std::error::Error;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use matools_host::Host;
use matools_protocol::{DEFAULT_ENDPOINT, Reply, Request};
use windows_service::service::{
    Service, ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl,
    ServiceExitCode, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};
use windows_sys::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST;

/// The name Windows knows the service by.
pub const SERVICE_NAME: &str = "MaToolsService";
/// The name shown in the Services console.
pub const DISPLAY_NAME: &str = "MaTools Service";

/// Who may do what to the service: Windows' default for services, plus
/// "start" (RP) for signed-in users, so a widget can start it without a
/// permission prompt (ADR 0001). Stopping and changing it stay with
/// administrators.
const PERMISSIONS: &str = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)";

/// Windows calls `service_main` on its own thread, so the host is handed over here.
static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();

define_windows_service!(ffi_service_main, service_main);

/// Hands control to Windows; returns when the service has stopped.
pub fn run_as_service(host: Arc<dyn Host>) -> Result<(), Box<dyn Error>> {
    let _ = HOST.set(host);
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)?;
    Ok(())
}

fn service_main(_arguments: Vec<OsString>) {
    if let Err(error) = run_service() {
        tracing::error!(%error, "service stopped with an error");
    }
}

fn run_service() -> Result<(), Box<dyn Error>> {
    let host = HOST.get().ok_or("no host")?.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let stop_tx = Mutex::new(Some(stop_tx));

    let status = service_control_handler::register(SERVICE_NAME, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            if let Some(tx) = stop_tx.lock().ok().and_then(|mut tx| tx.take()) {
                let _ = tx.send(());
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;

    let report = |state, controls_accepted, wait_hint| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint,
            process_id: None,
        })
    };

    report(
        ServiceState::Running,
        ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        Duration::default(),
    )?;
    if let Err(error) = restart_after_failures() {
        tracing::warn!(%error, "could not set the service to restart after a failure");
    }
    let runtime = tokio::runtime::Runtime::new()?;
    // Only the MaTools programs installed with the service may use it.
    let apps = crate::transport::installed_apps()?;
    let result = runtime.block_on(crate::run(host, DEFAULT_ENDPOINT, Some(apps), async {
        let _ = stop_rx.await;
    }));
    report(
        ServiceState::StopPending,
        ServiceControlAccept::empty(),
        Duration::from_secs(5),
    )?;
    drop(runtime);
    report(
        ServiceState::Stopped,
        ServiceControlAccept::empty(),
        Duration::default(),
    )?;
    result?;
    Ok(())
}

/// Registers this executable as the MaTools Service (starts with Windows,
/// runs as LocalSystem) and starts it. If the service is already registered
/// (installing over an earlier version), it is stopped, pointed at this
/// executable and started again.
pub fn install() -> Result<(), Box<dyn Error>> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )?;
    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: std::env::current_exe()?,
        launch_arguments: vec![],
        dependencies: vec![],
        account_name: None,
        account_password: None,
    };
    let access = ServiceAccess::QUERY_STATUS
        | ServiceAccess::STOP
        | ServiceAccess::CHANGE_CONFIG
        | ServiceAccess::START
        | ServiceAccess::WRITE_DAC;
    let service = match open(&manager, access)? {
        Some(service) => {
            stop_and_wait(&service)?;
            service.change_config(&info)?;
            service
        }
        None => manager.create_service(&info, access)?,
    };
    service.set_description("Carries out MaTools network changes and runs its servers")?;
    set_permissions(&service)?;
    service.start::<&str>(&[])?;
    tracing::info!("service installed and started");
    Ok(())
}

/// Has Windows start the service again if it ever fails: after 5 seconds,
/// then 30, then a minute, counting afresh after a day without failing. Set
/// at every start, so the Store version's packaged service (registered by
/// Windows from the package manifest) gets it too.
fn restart_after_failures() -> Result<(), Box<dyn Error>> {
    use windows_service::service::{
        ServiceAction, ServiceActionType, ServiceFailureActions, ServiceFailureResetPeriod,
    };
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let Some(service) = open(
        &manager,
        ServiceAccess::CHANGE_CONFIG | ServiceAccess::START,
    )?
    else {
        return Ok(());
    };
    let restart = |seconds| ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(seconds),
    };
    service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 60 * 60)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![restart(5), restart(30), restart(60)]),
    })?;
    // Also when it stops with an error rather than crashing.
    service.set_failure_actions_on_non_crash_failures(true)?;
    Ok(())
}

/// Gives the service [`PERMISSIONS`].
fn set_permissions(service: &Service) -> Result<(), Box<dyn Error>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
    use windows_sys::Win32::System::Services::SetServiceObjectSecurity;

    let text: Vec<u16> = PERMISSIONS.encode_utf16().chain([0]).collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `text` is a NUL-terminated UTF-16 string that outlives the
    // call; Windows allocates `descriptor`, freed below with LocalFree.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: the handle is open with WRITE_DAC and the descriptor is valid.
    let set = unsafe {
        SetServiceObjectSecurity(service.raw_handle(), DACL_SECURITY_INFORMATION, descriptor)
    };
    let error = std::io::Error::last_os_error();
    // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
    unsafe { LocalFree(descriptor) };
    if set == 0 {
        return Err(error.into());
    }
    Ok(())
}

/// Stops the MaTools Service and waits until it has stopped, so its files
/// can be replaced. Not being registered counts as stopped.
///
/// The setup program stops it this way before replacing it, so the running
/// service is first asked to remember its servers: the new version starts
/// them again (see [`crate::resume`]).
pub fn stop() -> Result<(), Box<dyn Error>> {
    remember_servers();
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    if let Some(service) = open(&manager, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP)? {
        stop_and_wait(&service)?;
        tracing::info!("service stopped");
    }
    Ok(())
}

/// Asks the running service to remember its servers. Not running, or not
/// answering within a few seconds, is fine: there is nothing to remember.
fn remember_servers() {
    remember_servers_at(DEFAULT_ENDPOINT);
}

fn remember_servers_at(endpoint: &str) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::warn!(%error, "could not ask the service to remember its servers");
            return;
        }
    };
    // The timeout is made inside the runtime: its timer needs one.
    let asked = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut client = matools_client::Client::connect(endpoint).await?;
            client.request(Request::RememberServers).await
        })
        .await
    });
    match asked {
        Ok(Ok(Reply::RunningServers(reply))) => {
            tracing::info!(servers = ?reply.running, "the service remembered its servers");
        }
        Ok(Ok(other)) => tracing::warn!(?other, "unexpected reply to remember_servers"),
        Ok(Err(error)) => tracing::info!(%error, "no running service to remember servers"),
        Err(_) => tracing::warn!("the service did not answer remember_servers in time"),
    }
}

/// Stops and removes the MaTools Service, ends the Internet Sharing it turned
/// on (giving the adapter its settings back), then removes every firewall
/// rule named "MaTools – …". Not being registered is fine.
pub fn uninstall(host: Arc<dyn Host>) -> Result<(), Box<dyn Error>> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let access = ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE;
    if let Some(service) = open(&manager, access)? {
        stop_and_wait(&service)?;
        service.delete()?;
        tracing::info!("service removed");
    }
    // Not a reason to stop uninstalling: the rules still go.
    if let Err(error) = crate::uninstall::end_sharing(host.as_ref()) {
        tracing::warn!(%error, "could not end Internet Sharing");
        eprintln!("matools-service: could not end Internet Sharing: {error}");
    }
    crate::uninstall::remove_firewall_rules(host.as_ref())?;
    crate::uninstall::forget_kept_rules(host.as_ref());
    Ok(())
}

/// Opens the MaTools Service, or `None` if it is not registered.
fn open(
    manager: &ServiceManager,
    access: ServiceAccess,
) -> Result<Option<Service>, Box<dyn Error>> {
    match manager.open_service(SERVICE_NAME, access) {
        Ok(service) => Ok(Some(service)),
        Err(windows_service::Error::Winapi(error))
            if error.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Asks the service to stop and waits up to 30 s for it.
fn stop_and_wait(service: &Service) -> Result<(), Box<dyn Error>> {
    if service.query_status()?.current_state == ServiceState::Stopped {
        return Ok(());
    }
    let _ = service.stop();
    for _ in 0..150 {
        if service.query_status()?.current_state == ServiceState::Stopped {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("the MaTools Service did not stop within 30 seconds".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_a_service_that_is_not_there_to_remember_its_servers_does_not_panic() {
        remember_servers_at(r"\.\pipe\matools-test-nobody-listens");
    }
}
