//! Smoke test against an installed MaTools Service: connects over the real
//! local endpoint and reads state, changing nothing. Exits non-zero if
//! anything is wrong. CI runs it after installing the setup program
//! (`.github/scripts/smoke-test.ps1`), in place of `matools.exe`: the
//! installed service talks only to the MaTools programs in its folder.
//!
//! Every tool that adds a read-only request (listing adapters, ...) adds a
//! call here.

use std::process::ExitCode;
use std::time::Duration;

use matools_client::Client;
use matools_protocol::{DEFAULT_ENDPOINT, PROTOCOL_VERSION, Reply, Request};

#[tokio::main]
async fn main() -> ExitCode {
    match smoke().await {
        Ok(()) => {
            println!("smoke test passed");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("smoke test failed: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn smoke() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = connect().await?;
    println!("connected to {DEFAULT_ENDPOINT}");

    let reply = client.request(Request::ServiceStatus).await?;
    let Reply::ServiceStatus(status) = reply else {
        return Err(format!("expected a status reply, got {reply:?}").into());
    };
    println!(
        "service {} (protocol {}), up {} s, this account: {:?}",
        status.version, status.protocol_version, status.uptime_seconds, status.permission
    );
    if status.protocol_version != PROTOCOL_VERSION {
        return Err(format!(
            "service speaks protocol {}, this client {PROTOCOL_VERSION}",
            status.protocol_version
        )
        .into());
    }
    if status.version != env!("CARGO_PKG_VERSION") {
        return Err(format!(
            "installed service is version {}, this build is {}",
            status.version,
            env!("CARGO_PKG_VERSION")
        )
        .into());
    }

    let reply = client.request(Request::SyslogState).await?;
    let Reply::SyslogState(syslog) = reply else {
        return Err(format!("expected the syslog state, got {reply:?}").into());
    };
    println!("syslog receiver running: {}", syslog.running);
    let reply = client.request(Request::SyslogMessages).await?;
    let Reply::SyslogMessages(_) = reply else {
        return Err(format!("expected syslog messages, got {reply:?}").into());
    };
    let reply = client.request(Request::DhcpState).await?;
    let Reply::DhcpState(dhcp) = reply else {
        return Err(format!("expected the DHCP state, got {reply:?}").into());
    };
    println!("DHCP Server running: {}", dhcp.running);
    let reply = client.request(Request::DhcpLeases).await?;
    let Reply::DhcpLeases(leases) = reply else {
        return Err(format!("expected the DHCP leases, got {reply:?}").into());
    };
    println!("DHCP leases: {}", leases.leases.len());
    let reply = client.request(Request::TftpState).await?;
    let Reply::TftpState(tftp) = reply else {
        return Err(format!("expected the TFTP state, got {reply:?}").into());
    };
    println!("TFTP Server running: {}", tftp.running);
    let reply = client.request(Request::ScannerState).await?;
    let Reply::ScannerState(scan) = reply else {
        return Err(format!("expected the scanner state, got {reply:?}").into());
    };
    println!("IP Scanner running: {}", scan.running);
    let reply = client.request(Request::PingState).await?;
    let Reply::PingState(ping) = reply else {
        return Err(format!("expected the ping state, got {reply:?}").into());
    };
    println!("Ping targets: {}", ping.targets.len());
    let reply = client.request(Request::TraceState).await?;
    let Reply::TraceState(trace) = reply else {
        return Err(format!("expected the trace state, got {reply:?}").into());
    };
    println!("Traceroute running: {}", trace.running);
    let reply = client.request(Request::WolState).await?;
    let Reply::WolState(wol) = reply else {
        return Err(format!("expected the Wake-on-LAN state, got {reply:?}").into());
    };
    println!("Wake-on-LAN devices: {}", wol.devices.len());
    let reply = client.request(Request::PortsState).await?;
    let Reply::PortsState(ports) = reply else {
        return Err(format!("expected the port check, got {reply:?}").into());
    };
    println!("Port Check running: {}", ports.running);
    let reply = client.request(Request::PortsListening).await?;
    let Reply::PortsListening(listening) = reply else {
        return Err(format!("expected the listening ports, got {reply:?}").into());
    };
    println!("Listening ports: {}", listening.ports.len());
    let reply = client.request(Request::FirewallState).await?;
    let Reply::FirewallState(firewall) = reply else {
        return Err(format!("expected the firewall state, got {reply:?}").into());
    };
    println!(
        "Firewall groups: {:?}; ports opened: {}",
        firewall.groups,
        firewall.open_ports.len()
    );
    Ok(())
}

/// The service may still be starting: try for up to 30 seconds.
async fn connect() -> Result<Client, matools_client::ClientError> {
    let mut attempts = 0;
    loop {
        match Client::connect(DEFAULT_ENDPOINT).await {
            Err(matools_client::ClientError::NotRunning) if attempts < 30 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            result => return result,
        }
    }
}
