//! Prints what the real host sees of this PC's adapters:
//! `cargo run -p matools-host --example adapters`.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use matools_host::Adapters;
    for adapter in matools_host::windows::WindowsHost::new().adapters()? {
        println!("{adapter:#?}");
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the real host only runs on Windows");
}
