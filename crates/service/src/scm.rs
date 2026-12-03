//! Running as a Windows service, and registering / removing it.
//!
//! Thin on purpose: the work happens in [`crate::run`], which the console mode
//! and the tests also use.

use std::error::Error;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use matools_host::Host;
use matools_protocol::DEFAULT_ENDPOINT;
use windows_service::service::{
    ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

/// The name Windows knows the service by.
pub const SERVICE_NAME: &str = "MaToolsService";
/// The name shown in the Services console.
pub const DISPLAY_NAME: &str = "MaTools Service";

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
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(crate::run(host, DEFAULT_ENDPOINT, async {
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
/// runs as LocalSystem) and starts it.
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
    let service =
        manager.create_service(&info, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START)?;
    service.set_description("Carries out MaTools network changes and runs its servers")?;
    service.start::<&str>(&[])?;
    tracing::info!("service installed and started");
    Ok(())
}

/// Stops and removes the MaTools Service.
pub fn uninstall() -> Result<(), Box<dyn Error>> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    let service = manager.open_service(
        SERVICE_NAME,
        ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
    )?;
    if service.query_status()?.current_state != ServiceState::Stopped {
        let _ = service.stop();
        for _ in 0..50 {
            if service.query_status()?.current_state == ServiceState::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    service.delete()?;
    tracing::info!("service removed");
    Ok(())
}
