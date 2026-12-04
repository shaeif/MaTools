//! When the desktop app checks GitHub for a new version: once a day, and the
//! day is counted from the last check, which is remembered.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use matools_desktop::{SettingsFile, update_check_due};

const DAY: u64 = 24 * 60 * 60;

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn fresh_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("matools-updates-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("settings.json")
}

#[test]
fn a_new_install_checks_at_once() {
    assert!(update_check_due(None, at(1_800_000_000)));
}

#[test]
fn the_next_check_is_a_day_after_the_last() {
    let last = 1_800_000_000;

    assert!(!update_check_due(Some(last), at(last + DAY - 1)));
    assert!(update_check_due(Some(last), at(last + DAY)));
}

#[test]
fn a_clock_turned_back_does_not_stop_the_checks() {
    let last = 1_800_000_000;

    assert!(update_check_due(Some(last), at(last - 60)));
}

#[test]
fn the_last_check_is_remembered() {
    let path = fresh_path("remembered");
    let mut file = SettingsFile::load(path.clone());
    assert_eq!(file.settings().last_update_check, None);

    file.update_checked(at(1_800_000_000));
    file.save().unwrap();

    let again = SettingsFile::load(path);
    assert_eq!(again.settings().last_update_check, Some(1_800_000_000));
}
