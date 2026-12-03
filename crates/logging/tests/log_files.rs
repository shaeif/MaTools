//! What a program leaves in its log folder.

use matools_logging::{Program, init_in};

#[test]
fn the_service_writes_its_log_lines_to_a_dated_service_log_file() {
    let dir = std::env::temp_dir().join(format!("matools-log-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let guard = init_in(Program::Service, &dir).expect("logging starts");
    tracing::info!("hello from the test");
    drop(guard); // flushes

    let files: Vec<_> = std::fs::read_dir(&dir)
        .expect("log folder exists")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(files.len(), 1, "files: {files:?}");
    let name = &files[0];
    // service.YYYY-MM-DD.log
    assert!(
        name.starts_with("service.") && name.ends_with(".log"),
        "{name}"
    );
    let date = &name["service.".len()..name.len() - ".log".len()];
    assert!(
        date.len() == 10 && date.chars().filter(|c| *c == '-').count() == 2,
        "{name}"
    );
    let contents = std::fs::read_to_string(dir.join(name)).unwrap();
    assert!(contents.contains("hello from the test"), "{contents}");

    std::fs::remove_dir_all(&dir).unwrap();
}
