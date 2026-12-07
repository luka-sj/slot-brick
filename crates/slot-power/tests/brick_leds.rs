#![cfg(feature = "brick")]

use slot_power::{
    led_colour, led_writes, BrickPlatform, LedColour, LedEffect, LedSettings, LedState, Platform,
    LED_STEPS,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const ZONES: [&str; 4] = ["m", "f1", "f2", "lr"];

const LIT_STATES: [LedState; 4] = [
    LedState::Running,
    LedState::Charged,
    LedState::Charging,
    LedState::Low,
];

fn pair(file: &str, value: &str) -> (String, String) {
    (file.to_string(), value.to_string())
}

fn zone(z: &str, rgb: &str, effect: &str) -> Vec<(String, String)> {
    vec![
        pair(&format!("effect_rgb_hex_{z}"), &format!("{rgb} ")),
        pair(&format!("effect_duration_{z}"), "2000"),
        pair(&format!("effect_cycles_{z}"), "-1"),
        pair(&format!("effect_{z}"), effect),
    ]
}

fn sequence(scale: &str, lights: [(&str, &str); 4]) -> Vec<(String, String)> {
    let mut expected = vec![pair("effect_l", "0"), pair("effect_r", "0")];
    for cap in ["max_scale", "max_scale_f1f2", "max_scale_lr"] {
        expected.push(pair(cap, scale));
    }
    for (z, (rgb, effect)) in ZONES.into_iter().zip(lights) {
        expected.extend(zone(z, rgb, effect));
    }
    expected.push(pair("effect_enable", "1"));
    expected
}

fn shown(writes: &[(String, String)], z: &str) -> (String, String) {
    let value = |file: String| {
        writes
            .iter()
            .rev()
            .find(|(f, _)| *f == file)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    (
        value(format!("effect_rgb_hex_{z}")),
        value(format!("effect_{z}")),
    )
}

fn all_dark(writes: &[(String, String)]) -> bool {
    ZONES
        .iter()
        .all(|z| shown(writes, z) == ("000000 ".to_string(), "4".to_string()))
}

fn every_light(colour: LedColour) -> LedSettings {
    LedSettings {
        top: colour,
        buttons: colour,
        shoulders: colour,
        ..LedSettings::default()
    }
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
fn the_defaults_free_the_shoulder_sides_set_every_cap_then_write_each_light_in_order() {
    assert_eq!(
        led_writes(LedState::Charging, LedSettings::default()),
        sequence(
            "42",
            [
                ("000000", "4"),
                ("FF8C00", "4"),
                ("FF8C00", "4"),
                ("000000", "4"),
            ]
        )
    );
}

#[test]
fn each_light_takes_its_own_colour() {
    let leds = LedSettings {
        top: LedColour::Purple,
        buttons: LedColour::Cyan,
        shoulders: LedColour::Pink,
        ..LedSettings::default()
    };
    assert_eq!(
        led_writes(LedState::Running, leds),
        sequence(
            "42",
            [
                ("8000FF", "4"),
                ("00FFFF", "4"),
                ("00FFFF", "4"),
                ("FF2080", "4"),
            ]
        )
    );
}

#[test]
fn each_colour_has_its_hex() {
    let hexes = [
        (LedColour::White, "FFFFFF"),
        (LedColour::Red, "FF0000"),
        (LedColour::Orange, "FF8C00"),
        (LedColour::Yellow, "FFFF00"),
        (LedColour::Green, "00FF00"),
        (LedColour::Cyan, "00FFFF"),
        (LedColour::Blue, "0000FF"),
        (LedColour::Purple, "8000FF"),
        (LedColour::Pink, "FF2080"),
    ];
    for (colour, hex) in hexes {
        let writes = led_writes(LedState::Running, every_light(colour));
        for z in ZONES {
            assert_eq!(
                shown(&writes, z),
                (format!("{hex} "), "4".to_string()),
                "{colour:?} on {z}"
            );
        }
        for state in LIT_STATES {
            assert_eq!(colour.hex(state), Some(hex), "{colour:?} when {state:?}");
        }
    }
    assert_eq!(LedColour::Off.hex(LedState::Running), None);
}

#[test]
fn battery_follows_the_state_and_a_fixed_colour_stays_fixed() {
    let leds = LedSettings {
        top: LedColour::Blue,
        buttons: LedColour::Battery,
        shoulders: LedColour::Battery,
        ..LedSettings::default()
    };
    for (state, status) in [
        (LedState::Running, "00FF00 "),
        (LedState::Charged, "00FF00 "),
        (LedState::Charging, "FF8C00 "),
        (LedState::Low, "FF0000 "),
    ] {
        assert_eq!(LedColour::Battery.hex(state), led_colour(state));
        let writes = led_writes(state, leds);
        for z in ["f1", "f2", "lr"] {
            assert_eq!(shown(&writes, z).0, status, "{z} when {state:?}");
        }
        assert_eq!(shown(&writes, "m").0, "0000FF ", "top when {state:?}");
    }
}

#[test]
fn the_off_state_puts_every_light_out_with_a_static_black() {
    for colour in LedColour::ALL {
        for effect in [LedEffect::Static, LedEffect::Breathing] {
            let leds = LedSettings {
                effect,
                ..every_light(colour)
            };
            assert_eq!(
                led_writes(LedState::Off, leds),
                sequence("42", [("000000", "4"); 4]),
                "{colour:?} {effect:?}"
            );
        }
    }
}

#[test]
fn the_leds_setting_off_puts_every_light_out_with_a_static_black() {
    for colour in LedColour::ALL {
        let leds = LedSettings {
            on: false,
            effect: LedEffect::Breathing,
            ..every_light(colour)
        };
        for state in LIT_STATES {
            assert!(
                all_dark(&led_writes(state, leds)),
                "{colour:?} when {state:?}"
            );
        }
    }
}

#[test]
fn a_light_set_off_is_a_static_black_whatever_the_effect() {
    let leds = LedSettings {
        effect: LedEffect::Breathing,
        top: LedColour::Off,
        buttons: LedColour::Red,
        shoulders: LedColour::Off,
        ..LedSettings::default()
    };
    assert_eq!(
        led_writes(LedState::Running, leds),
        sequence(
            "42",
            [
                ("000000", "4"),
                ("FF0000", "2"),
                ("FF0000", "2"),
                ("000000", "4"),
            ]
        )
    );
    assert!(all_dark(&led_writes(
        LedState::Running,
        every_light(LedColour::Off)
    )));
}

#[test]
fn breathing_is_effect_two_for_two_seconds_without_end_on_every_lit_light() {
    let leds = LedSettings {
        effect: LedEffect::Breathing,
        ..every_light(LedColour::White)
    };
    let writes = led_writes(LedState::Running, leds);
    for z in ZONES {
        assert!(writes.contains(&pair(&format!("effect_{z}"), "2")));
        assert!(writes.contains(&pair(&format!("effect_duration_{z}"), "2000")));
        assert!(writes.contains(&pair(&format!("effect_cycles_{z}"), "-1")));
    }
}

#[test]
fn no_zone_but_the_shoulder_sides_is_ever_written_effect_zero() {
    for state in [LedState::Off, LedState::Running] {
        for on in [true, false] {
            let leds = LedSettings {
                on,
                ..LedSettings::default()
            };
            let zeros: Vec<String> = led_writes(state, leds)
                .into_iter()
                .filter(|(f, v)| f.starts_with("effect_") && f != "effect_enable" && v == "0")
                .map(|(f, _)| f)
                .collect();
            assert_eq!(zeros, ["effect_l", "effect_r"], "{state:?} on={on}");
        }
    }
}

#[test]
fn the_brightness_goes_to_all_three_caps() {
    for brightness in 1..=LED_STEPS {
        let leds = LedSettings {
            brightness,
            ..LedSettings::default()
        };
        let scale = leds.scale().to_string();
        let writes = led_writes(LedState::Running, leds);
        for cap in ["max_scale", "max_scale_f1f2", "max_scale_lr"] {
            assert!(writes.contains(&pair(cap, &scale)), "{cap} at {brightness}");
        }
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
fn the_colours_cycle_in_the_menu_order() {
    assert_eq!(
        LedColour::ALL.map(LedColour::key),
        [
            "off", "battery", "white", "red", "orange", "yellow", "green", "cyan", "blue",
            "purple", "pink",
        ]
    );
}

#[test]
fn the_defaults_are_on_seven_static_and_only_the_buttons_on_battery() {
    assert_eq!(
        LedSettings::default(),
        LedSettings {
            on: true,
            brightness: 7,
            effect: LedEffect::Static,
            top: LedColour::Off,
            buttons: LedColour::Battery,
            shoulders: LedColour::Off,
        }
    );
    assert_eq!(LedSettings::parse(""), LedSettings::default());
    assert_eq!(
        LedSettings::default().text(),
        "on=1\nbrightness=7\neffect=static\ntop=off\nbuttons=battery\nshoulders=off\n"
    );
}

#[test]
fn the_settings_file_round_trips() {
    let leds = LedSettings {
        on: false,
        brightness: 3,
        effect: LedEffect::Breathing,
        top: LedColour::Purple,
        buttons: LedColour::Yellow,
        shoulders: LedColour::Battery,
    };
    assert_eq!(
        leds.text(),
        "on=0\nbrightness=3\neffect=breathing\ntop=purple\nbuttons=yellow\nshoulders=battery\n"
    );
    assert_eq!(LedSettings::parse(&leds.text()), leds);
    for colour in LedColour::ALL {
        let leds = every_light(colour);
        assert_eq!(LedSettings::parse(&leds.text()), leds, "{colour:?}");
    }
}

#[test]
fn a_file_from_before_the_colours_reads_with_the_colour_defaults() {
    assert_eq!(
        LedSettings::parse("on=1\nbrightness=7\neffect=static\n"),
        LedSettings::default()
    );
    assert_eq!(
        LedSettings::parse("on=0\nbrightness=4\neffect=breathing\n"),
        LedSettings {
            on: false,
            brightness: 4,
            effect: LedEffect::Breathing,
            ..LedSettings::default()
        }
    );
}

#[test]
fn unknown_or_out_of_range_values_fall_back_to_the_defaults() {
    let text = "on=maybe\nbrightness=11\neffect=disco\nflash=1\nnonsense\n\
                top=rainbow\nbuttons=\nshoulders=Purple\n";
    assert_eq!(LedSettings::parse(text), LedSettings::default());
    assert_eq!(LedSettings::parse("brightness=0\n"), LedSettings::default());
    assert_eq!(
        LedSettings::parse(" brightness = 2 \r\n").brightness,
        2,
        "spaces and a CRLF line end still read"
    );
    assert_eq!(
        LedSettings::parse(" top = red \r\nbuttons=gold\n"),
        LedSettings {
            top: LedColour::Red,
            ..LedSettings::default()
        }
    );
}

#[test]
fn the_platform_lights_the_buttons_in_the_state_colour_and_blacks_out_the_rest() {
    let dir = TempDir::new().unwrap();
    let anim = anim(&dir);
    let mut platform = platform(&dir);
    platform.set_led(LedState::Low);
    for z in ["f1", "f2"] {
        assert_eq!(read(&anim, &format!("effect_rgb_hex_{z}")), "FF0000 ");
        assert_eq!(read(&anim, &format!("effect_{z}")), "4");
    }
    for z in ["m", "lr"] {
        assert_eq!(read(&anim, &format!("effect_rgb_hex_{z}")), "000000 ");
        assert_eq!(read(&anim, &format!("effect_{z}")), "4");
    }
    for z in ["l", "r"] {
        assert_eq!(read(&anim, &format!("effect_{z}")), "0");
    }
    for cap in ["max_scale", "max_scale_f1f2", "max_scale_lr"] {
        assert_eq!(read(&anim, cap), "42");
    }
    assert_eq!(read(&anim, "effect_enable"), "1");
    platform.set_led(LedState::Off);
    for z in ZONES {
        assert_eq!(read(&anim, &format!("effect_rgb_hex_{z}")), "000000 ");
        assert_eq!(read(&anim, &format!("effect_{z}")), "4");
    }
}

#[test]
fn a_settings_change_applies_at_once() {
    let dir = TempDir::new().unwrap();
    let anim = anim(&dir);
    let mut platform = platform(&dir);
    platform.set_led(LedState::Running);
    let breathing = LedSettings {
        brightness: 10,
        effect: LedEffect::Breathing,
        top: LedColour::Orange,
        ..LedSettings::default()
    };
    platform.set_led_settings(breathing);
    for cap in ["max_scale", "max_scale_f1f2", "max_scale_lr"] {
        assert_eq!(read(&anim, cap), "60");
    }
    assert_eq!(read(&anim, "effect_rgb_hex_m"), "FF8C00 ");
    for z in ["m", "f1", "f2"] {
        assert_eq!(read(&anim, &format!("effect_{z}")), "2");
    }
    assert_eq!(read(&anim, "effect_lr"), "4");
    platform.set_led_settings(LedSettings {
        on: false,
        ..breathing
    });
    for z in ZONES {
        assert_eq!(read(&anim, &format!("effect_rgb_hex_{z}")), "000000 ");
        assert_eq!(read(&anim, &format!("effect_{z}")), "4");
    }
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
