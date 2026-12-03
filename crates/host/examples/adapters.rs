//! Prints what the real host sees of this PC's adapters:
//! `cargo run -p matools-host --example adapters`. With an address
//! (`-- 192.168.1.40`) it also asks whether that address answers on the
//! first adapter that has a gateway. Changes nothing.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use matools_host::Adapters;
    let host = matools_host::windows::WindowsHost::new();
    let adapters = host.adapters()?;
    let Some(address) = std::env::args().nth(1) else {
        for adapter in adapters {
            println!("{adapter:#?}");
        }
        return Ok(());
    };
    let address = address.parse().expect("an IPv4 address");
    let adapter = adapters
        .iter()
        .find(|a| a.gateway.is_some())
        .expect("an adapter with a gateway");
    let answers = host.address_answers(&adapter.id, address)?;
    println!("{address} on {}: answers = {answers}", adapter.name);
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the real host only runs on Windows");
}
