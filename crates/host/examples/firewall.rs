//! Prints which Network profiles the firewall rules with a name cover:
//! `cargo run -p matools-host --example firewall -- "<rule name>"`. Changes
//! nothing.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use matools_host::Firewall;
    let name = std::env::args().nth(1).expect("a rule name");
    let profiles = matools_host::windows::WindowsHost::new().firewall_rule_profiles(&name)?;
    println!("{name}: {profiles:?}");
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the real host only runs on Windows");
}
