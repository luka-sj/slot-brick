#![cfg(feature = "brick")]

use slot_power::{
    led_colour, led_writes, BrickPlatform, LedEffect, LedSettings, LedState, Platform, LED_STEPS,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn pair(file: &str, value: &str) -> (String, String) {
    (file.to_string(), value.to_string())
}

fn dark_zones() -> Vec<(String, String)> {
    ["m", "l", "r", "lr"]
        .iter()
        .map(|z| pair(&format!("effect_{z}"), "0"))
        .collect()
}

fn anim(dir: &TempDir) -> PathBuf {
    let anim = dir.path().join("sys/class/led_anim");
    fs::create_dir_all(&anim).unwrap();
    anim
}

fn platform(dir: &TempDir) -> BrickPlatform {
    BrickPlatform::at(
        dir.path().join("root"),
        &dir.path().join("sys"),
        &dir.path().join("disp"),
    )
}

fn read(anim: &Path, file: &str) -> String {
    fs::read_to_string(anim.join(file)).unwrap()
}

#[test]
fn each_state_has_upstreams_colour() {
    assert_eq!(led_colour(LedState::Running), Some("00FF00"));
    assert_eq!(led_colour(LedState::Charged), Some("00FF00"));
    assert_eq!(led_colour(LedState::Charging), Some("FF8C00"));
    assert_eq!(led_colour(LedState::Low), Some("FF0000"));
    assert_eq!(led_colour(LedState::Off), None);
}

#[test]
fn a_lit_state_darkens_the_other_zones_then_writes_each_button_colour_first_and_effect_last() {
    let mut expected = dark_zones();
    expected.push(pair("max_scale_f1f2", "42"));
    for z in ["f1", "f2"] {
        expected.push(pair(&format!("effect_rgb_hex_{z}"), "FF8C00 "));
        expected.push(pair(&format!("effect_duration_{z}"), "2000"));
        expected.push(pair(&format!("effect_cycles_{z}"), "-1"));
        expected.push(pair(&format!("effect_{z}"), "4"));
    }
    expected.push(pair("effect_enable", "1"));
    assert_eq!(
        led_writes(LedState::Charging, LedSettings::default()),
        expected
    );
}

#[test]
fn breathing_is_effect_two_for_two_seconds_without_end() {
    let leds = LedSettings {
        effect: LedEffect::Breathing,
        ..LedSettings::default()
    };
    let writes = led_writes(LedState::Running, leds);
    for z in ["f1", "f2"] {
        assert!(writes.contains(&pair(&format!("effect_{z}"), "2")));
        assert!(writes.contains(&pair(&format!("effect_duration_{z}"), "2000")));
        assert!(writes.contains(&pair(&format!("effect_cycles_{z}"), "-1")));
    }
}

#[test]
fn off_and_the_off_setting_turn_both_buttons_off() {
    let mut expected = dark_zones();
    expected.push(pair("effect_f1", "0"));
    expected.push(pair("effect_f2", "0"));
    expected.push(pair("effect_enable", "1"));
    assert_eq!(led_writes(LedState::Off, LedSettings::default()), expected);
    let off = LedSettings {
        on: false,
        ..LedSettings::default()
    };
    for state in [
        LedState::Running,
        LedState::Charged,
        LedState::Charging,
        LedState::Low,
    ] {
        assert_eq!(led_writes(state, off), expected, "{state:?}");
    }
}

#[test]
fn brightness_steps_map_to_six_times_the_step() {
    let scale = |brightness| {
        LedSettings {
            brightness,
            ..LedSettings::default()
        }
        .scale()
    };
    let scales: Vec<u8> = (1..=LED_STEPS).map(scale).collect();
    assert_eq!(scales, [6, 12, 18, 24, 30, 36, 42, 48, 54, 60]);
    assert_eq!(scale(0), 6);
    assert_eq!(scale(11), 60);
}

#[test]
fn the_defaults_are_on_seven_and_static() {
    assert_eq!(
        LedSettings::default(),
        LedSettings {
            on: true,
            brightness: 7,
            effect: LedEffect::Static,
        }
    );
    assert_eq!(LedSettings::parse(""), LedSettings::default());
    assert_eq!(
        LedSettings::default().text(),
        "on=1\nbrightness=7\neffect=static\n"
    );
}

#[test]
fn the_settings_file_round_trips() {
    let leds = LedSettings {
        on: false,
        brightness: 3,
        effect: LedEffect::Breathing,
    };
    assert_eq!(leds.text(), "on=0\nbrightness=3\neffect=breathing\n");
    assert_eq!(LedSettings::parse(&leds.text()), leds);
}

#[test]
fn unknown_or_out_of_range_values_fall_back_to_the_defaults() {
    let text = "on=maybe\nbrightness=11\neffect=disco\nflash=1\nnonsense\n";
    assert_eq!(LedSettings::parse(text), LedSettings::default());
    assert_eq!(LedSettings::parse("brightness=0\n"), LedSettings::default());
    assert_eq!(
        LedSettings::parse(" brightness = 2 \r\n").brightness,
        2,
        "spaces and a CRLF line end still read"
    );
}

#[test]
fn the_platform_lights_both_buttons_in_the_state_colour() {
    let dir = TempDir::new().unwrap();
    let anim = anim(&dir);
    let mut platform = platform(&dir);
    platform.set_led(LedState::Low);
    for z in ["f1", "f2"] {
        assert_eq!(read(&anim, &format!("effect_rgb_hex_{z}")), "FF0000 ");
        assert_eq!(read(&anim, &format!("effect_{z}")), "4");
    }
    for z in ["m", "l", "r", "lr"] {
        assert_eq!(read(&anim, &format!("effect_{z}")), "0");
    }
    assert_eq!(read(&anim, "max_scale_f1f2"), "42");
    assert_eq!(read(&anim, "effect_enable"), "1");
    platform.set_led(LedState::Off);
    assert_eq!(read(&anim, "effect_f1"), "0");
    assert_eq!(read(&anim, "effect_f2"), "0");
}

#[test]
fn a_settings_change_applies_at_once() {
    let dir = TempDir::new().unwrap();
    let anim = anim(&dir);
    let mut platform = platform(&dir);
    platform.set_led(LedState::Running);
    let breathing = LedSettings {
        on: true,
        brightness: 10,
        effect: LedEffect::Breathing,
    };
    platform.set_led_settings(breathing);
    assert_eq!(read(&anim, "max_scale_f1f2"), "60");
    assert_eq!(read(&anim, "effect_f1"), "2");
    assert_eq!(read(&anim, "effect_f2"), "2");
    platform.set_led_settings(LedSettings {
        on: false,
        ..breathing
    });
    assert_eq!(read(&anim, "effect_f1"), "0");
    assert_eq!(read(&anim, "effect_f2"), "0");
    platform.set_led_settings(breathing);
    assert_eq!(read(&anim, "effect_rgb_hex_f1"), "00FF00 ");
    assert_eq!(read(&anim, "effect_f1"), "2");
}

#[test]
fn settings_before_any_state_write_nothing() {
    let dir = TempDir::new().unwrap();
    let anim = anim(&dir);
    platform(&dir).set_led_settings(LedSettings::default());
    assert_eq!(fs::read_dir(&anim).unwrap().count(), 0);
}

#[test]
fn a_missing_driver_does_not_panic() {
    let dir = TempDir::new().unwrap();
    let mut platform = platform(&dir);
    platform.set_led(LedState::Running);
    platform.set_led_settings(LedSettings::default());
    assert!(!dir.path().join("sys/class/led_anim").exists());
}
