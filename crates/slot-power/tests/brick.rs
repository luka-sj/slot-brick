#![cfg(feature = "brick")]

use slot_power::{
    backlight_level, suspend, BrickPlatform, Charge, Platform, Suspend, SUSPEND_ATTEMPTS,
};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

const PAUSE: Duration = Duration::from_millis(1);

fn write(sysfs: &Path, file: &str, body: &str) {
    let path = sysfs.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn fifo(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

fn radios(sys: &Path) {
    write(sys, "class/rfkill/rfkill0/soft", "0\n");
    write(sys, "class/rfkill/rfkill1/soft", "1\n");
}

fn soft(sys: &Path, radio: &str) -> String {
    let path = sys.join("class/rfkill").join(radio).join("soft");
    fs::read_to_string(path).unwrap().trim().to_string()
}

fn platform(dir: &TempDir) -> BrickPlatform {
    BrickPlatform::at(
        dir.path().join("root"),
        &dir.path().join("sys"),
        &dir.path().join("disp"),
    )
}

fn supply(dir: &TempDir, capacity: &str, online: &str) {
    let sys = dir.path().join("sys");
    write(
        &sys,
        "class/power_supply/axp2202-battery/capacity",
        capacity,
    );
    write(&sys, "class/power_supply/axp2202-usb/online", online);
}

#[test]
fn battery_discharging() {
    let dir = TempDir::new().unwrap();
    supply(&dir, "57\n", "0\n");
    let battery = platform(&dir).battery().unwrap();
    assert_eq!(battery.percent, 57);
    assert_eq!(battery.charge, Charge::Discharging);
}

#[test]
fn battery_charging() {
    let dir = TempDir::new().unwrap();
    supply(&dir, "80\n", "1\n");
    let platform = platform(&dir);
    assert_eq!(platform.battery().unwrap().charge, Charge::Charging);
    assert_eq!(platform.charge(), Charge::Charging);
}

#[test]
fn battery_full_when_plugged_in_at_100() {
    let dir = TempDir::new().unwrap();
    supply(&dir, "100\n", "1\n");
    assert_eq!(platform(&dir).charge(), Charge::Full);
}

#[test]
fn missing_files_are_unknown() {
    let dir = TempDir::new().unwrap();
    let platform = platform(&dir);
    assert_eq!(platform.battery(), None);
    assert_eq!(platform.charge(), Charge::Unknown);
}

#[test]
fn backlight_levels() {
    assert_eq!(backlight_level(0), 0);
    assert_eq!(backlight_level(10), 255);
    assert_eq!(backlight_level(200), 255);
    let levels: Vec<u32> = (0..=10).map(backlight_level).collect();
    assert!(levels.windows(2).all(|w| w[0] < w[1]));
    assert!(levels.iter().all(|&l| l <= 255));
    assert!(levels[1] > 0);
}

#[test]
fn rumble_writes_gpio() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    write(&sys, "class/gpio/gpio227/direction", "out\n");
    write(&sys, "class/gpio/gpio227/value", "0\n");
    let value = sys.join("class/gpio/gpio227/value");
    let mut platform = platform(&dir);
    platform.set_rumble(500);
    assert_eq!(fs::read_to_string(&value).unwrap(), "1");
    platform.set_rumble(0);
    assert_eq!(fs::read_to_string(&value).unwrap(), "0");
}

#[test]
fn backlight_on_a_plain_file_does_not_panic() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("disp"), "").unwrap();
    let mut platform = platform(&dir);
    platform.set_backlight(5);
    platform.set_backlight(0);
}

#[test]
fn backlight_without_a_device_does_not_panic() {
    let dir = TempDir::new().unwrap();
    platform(&dir).set_backlight(5);
}

#[test]
fn suspend_blocks_the_radio_that_was_on_and_writes_mem() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    let wlan = sys.join("class/rfkill/rfkill0/soft");
    fifo(&wlan);
    write(&sys, "class/rfkill/rfkill1/soft", "1\n");
    write(&sys, "power/state", "");
    let run = {
        let sys = sys.clone();
        thread::spawn(move || suspend(&sys, &AtomicBool::new(false), PAUSE))
    };
    fs::write(&wlan, "0\n").unwrap();
    assert_eq!(fs::read_to_string(&wlan).unwrap(), "1");
    assert_eq!(fs::read_to_string(&wlan).unwrap(), "0");
    assert_eq!(fs::read_to_string(sys.join("power/state")).unwrap(), "mem");
    let report = run.join().unwrap();
    assert_eq!(
        report,
        Suspend {
            attempts: 1,
            ..Suspend::default()
        }
    );
    assert_eq!(soft(&sys, "rfkill1"), "1");
}

#[test]
fn cancelled_suspend_writes_nothing() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    radios(&sys);
    write(&sys, "power/state", "");
    let report = suspend(&sys, &AtomicBool::new(true), PAUSE);
    assert_eq!(
        report,
        Suspend {
            cancelled: true,
            ..Suspend::default()
        }
    );
    assert_eq!(fs::read_to_string(sys.join("power/state")).unwrap(), "");
    assert_eq!(soft(&sys, "rfkill0"), "0");
    assert_eq!(soft(&sys, "rfkill1"), "1");
}

fn assert_refused(sys: &Path) {
    let report = suspend(sys, &AtomicBool::new(false), PAUSE);
    assert_eq!(report.attempts, SUSPEND_ATTEMPTS);
    assert!(report.error.is_some());
    assert!(!report.cancelled);
    assert_eq!(report.slept, None);
    assert_eq!(soft(sys, "rfkill0"), "0");
    assert_eq!(soft(sys, "rfkill1"), "1");
}

#[test]
fn suspend_without_a_power_state_tries_every_attempt() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    radios(&sys);
    assert_refused(&sys);
}

#[test]
fn suspend_on_an_unwritable_power_state_tries_every_attempt() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    radios(&sys);
    fs::create_dir_all(sys.join("power/state")).unwrap();
    assert_refused(&sys);
}

#[test]
fn sleep_twice_starts_one_suspend() {
    let dir = TempDir::new().unwrap();
    let state = dir.path().join("sys/power/state");
    fifo(&state);
    let mut platform = platform(&dir);
    platform.sleep();
    platform.sleep();
    assert_eq!(fs::read_to_string(&state).unwrap(), "mem");
    assert_eq!(platform.settle_sleep().unwrap().attempts, 1);
    assert_eq!(platform.settle_sleep(), None);
}

#[test]
fn backlight_cancels_a_pending_suspend_before_the_radios_are_touched() {
    let dir = TempDir::new().unwrap();
    let sys = dir.path().join("sys");
    radios(&sys);
    write(&sys, "power/state", "");
    let mut platform = platform(&dir);
    platform.sleep();
    platform.set_backlight(5);
    assert_eq!(
        platform.settle_sleep(),
        Some(Suspend {
            cancelled: true,
            ..Suspend::default()
        })
    );
    assert_eq!(fs::read_to_string(sys.join("power/state")).unwrap(), "");
    let untouched = fs::read_to_string(sys.join("class/rfkill/rfkill0/soft")).unwrap();
    assert_eq!(untouched, "0\n");
}
