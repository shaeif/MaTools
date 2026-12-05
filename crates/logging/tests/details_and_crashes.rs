//! What the log keeps: MaTools' detail lines, a timestamp on every line, and
//! a crash report when a thread panics. (Its own process: logging starts once.)

use matools_logging::{Program, init_in};

fn starts_with_a_timestamp(line: &str) -> bool {
    // 2026-12-05T10:50:05.628364Z ...
    let bytes = line.as_bytes();
    line.len() > 20 && line[..4].parse::<u32>().is_ok() && bytes[4] == b'-' && bytes[10] == b'T'
}

#[test]
fn every_line_is_stamped_details_are_kept_and_a_panic_leaves_a_crash_report() {
    let dir = std::env::temp_dir().join(format!("matools-crash-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let guard = init_in(Program::Service, &dir).expect("logging starts");
    tracing::debug!(target: "matools_service::tools::dhcp", "a detail line");
    tracing::warn!("netsh said:\r\nResetting Global, OK!\r\nResetting , failed.\r\n");
    let crashed = std::thread::Builder::new()
        .name("dhcp-worker".into())
        .spawn(|| panic!("boom in a test"))
        .unwrap()
        .join();
    assert!(crashed.is_err());
    drop(guard); // flushes

    let log_name = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .find(|name| name.starts_with("service.") && name.ends_with(".log"))
        .expect("a service log");
    let log = std::fs::read_to_string(dir.join(log_name)).unwrap();
    assert!(log.contains("a detail line"), "{log}");
    assert!(log.contains("Resetting , failed."), "{log}");
    for line in log.lines().filter(|line| !line.trim().is_empty()) {
        assert!(
            starts_with_a_timestamp(line),
            "no timestamp: {line:?}\n{log}"
        );
    }

    let crash = std::fs::read_to_string(dir.join("service-crash.log")).expect("a crash log");
    assert!(starts_with_a_timestamp(&crash), "{crash}");
    assert!(crash.contains("boom in a test"), "{crash}");
    assert!(crash.contains("dhcp-worker"), "{crash}");
    assert!(crash.contains(env!("CARGO_PKG_VERSION")), "{crash}");
    assert!(crash.contains("backtrace"), "{crash}");

    std::fs::remove_dir_all(&dir).unwrap();
}
