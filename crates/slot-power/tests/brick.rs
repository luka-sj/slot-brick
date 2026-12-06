#![cfg(feature = "brick")]

use slot_power::{backlight_level, BrickPlatform, Charge, Platform};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn write(sysfs: &Path, file: &str, body: &str) {
    let path = sysfs.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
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
