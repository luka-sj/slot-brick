#![cfg(feature = "brick")]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{clocked, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_power::{BrickPlatform, LedState, Power};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

struct Rig {
    root: TempDir,
    sys: TempDir,
}

impl Rig {
    fn new() -> Self {
        let rig = Rig {
            root: tmp_root_with_carts(&["Emerald", "Fusion"]),
            sys: TempDir::new().unwrap(),
        };
        clocked(rig.root.path());
        fs::create_dir_all(rig.anim()).unwrap();
        fs::create_dir_all(rig.sys.path().join("power")).unwrap();
        fs::write(rig.sys.path().join("power/state"), "").unwrap();
        rig
    }

    fn anim(&self) -> PathBuf {
        self.sys.path().join("class/led_anim")
    }

    fn supply(&self, capacity: &str, online: &str) {
        let supply = self.sys.path().join("class/power_supply");
        fs::create_dir_all(supply.join("axp2202-battery")).unwrap();
        fs::create_dir_all(supply.join("axp2202-usb")).unwrap();
        fs::write(supply.join("axp2202-battery/capacity"), capacity).unwrap();
        fs::write(supply.join("axp2202-usb/online"), online).unwrap();
    }

    fn boot(&self) -> App {
        let root = self.root.path();
        let mut a = App::boot(root);
        let platform = BrickPlatform::at(
            root.to_path_buf(),
            self.sys.path(),
            &self.sys.path().join("disp"),
        );
        a.set_power(Power::new(Box::new(platform), Duration::from_secs(300)));
        a.tick_ms(1_000);
        a
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.anim().join(file)).unwrap()
    }

    fn buttons(&self) -> [String; 2] {
        [self.read("effect_f1"), self.read("effect_f2")]
    }

    fn saved(&self) -> String {
        fs::read_to_string(leds_file(self.root.path())).unwrap()
    }
}

fn leds_file(root: &Path) -> PathBuf {
    root.join("Config/leds.txt")
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

fn values(a: &App) -> [Option<QuickValue>; 3] {
    QuickRow::LEDS.map(|r| a.quick_value(r))
}

#[test]
fn the_buttons_light_green_from_start_and_the_other_lights_stay_off() {
    let rig = Rig::new();
    let _a = rig.boot();
    for z in ["f1", "f2"] {
        assert_eq!(rig.read(&format!("effect_rgb_hex_{z}")), "00FF00 ");
        assert_eq!(rig.read(&format!("effect_{z}")), "4");
    }
    for z in ["m", "l", "r", "lr"] {
        assert_eq!(rig.read(&format!("effect_{z}")), "0", "{z}");
    }
    assert_eq!(rig.read("max_scale_f1f2"), "42");
    assert_eq!(rig.read("effect_enable"), "1");
}

#[test]
fn charging_turns_the_buttons_orange_and_a_low_battery_red() {
    let rig = Rig::new();
    rig.supply("50\n", "1\n");
    let mut a = rig.boot();
    a.tick_ms(2_000);
    assert_eq!(a.led_state(), LedState::Charging);
    assert_eq!(rig.read("effect_rgb_hex_f1"), "FF8C00 ");
    assert_eq!(rig.read("effect_rgb_hex_f2"), "FF8C00 ");
    rig.supply("15\n", "0\n");
    a.tick_ms(12_000);
    a.tick_ms(13_000);
    assert_eq!(a.led_state(), LedState::Low);
    assert_eq!(rig.read("effect_rgb_hex_f1"), "FF0000 ");
    assert_eq!(rig.read("effect_rgb_hex_f2"), "FF0000 ");
}

#[test]
fn dozing_darkens_the_buttons_and_waking_lights_them_again() {
    let rig = Rig::new();
    let mut a = rig.boot();
    assert_eq!(rig.buttons(), ["4", "4"]);
    a.apply(Action::LidClose);
    assert!(matches!(a.phase(), Phase::Doze { .. }));
    assert_eq!(a.led_state(), LedState::Off);
    assert_eq!(rig.buttons(), ["0", "0"]);
    a.tick_ms(30_000);
    assert_eq!(
        rig.buttons(),
        ["0", "0"],
        "a charge poll relit a dozing Brick"
    );
    a.apply(Action::LidOpen);
    assert_eq!(a.led_state(), LedState::Running);
    assert_eq!(rig.buttons(), ["4", "4"]);
}

#[test]
fn power_off_darkens_the_buttons() {
    let rig = Rig::new();
    let mut a = rig.boot();
    a.apply(Action::PowerHold);
    assert_eq!(rig.buttons(), ["0", "0"]);
}

#[test]
fn the_leds_entry_opens_a_page_of_three_rows_with_the_defaults() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::Leds);
    let hidden = a.hidden_rows();
    assert_eq!(
        QuickRow::Leds.shown(&hidden),
        [
            QuickRow::General,
            QuickRow::Game,
            QuickRow::Controls,
            QuickRow::Screen,
            QuickRow::Leds,
            QuickRow::Network,
            QuickRow::System,
        ]
    );
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::LedPower));
    assert_eq!(QuickRow::LedPower.shown(&hidden), QuickRow::LEDS);
    assert_eq!(
        values(&a),
        [
            Some(QuickValue::On),
            Some(QuickValue::Level7),
            Some(QuickValue::Static),
        ]
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Leds));
}

#[test]
fn brightness_applies_at_once_and_stops_at_one_and_ten() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedBrightness);
    press(&mut a, Btn::Right);
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level8)
    );
    assert_eq!(rig.read("max_scale_f1f2"), "48");
    assert_eq!(rig.saved(), "on=1\nbrightness=8\neffect=static\n");
    for _ in 0..5 {
        press(&mut a, Btn::Right);
    }
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level10)
    );
    assert_eq!(rig.read("max_scale_f1f2"), "60");
    for _ in 0..12 {
        press(&mut a, Btn::Left);
    }
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level1)
    );
    assert_eq!(rig.read("max_scale_f1f2"), "6");
    assert_eq!(rig.buttons(), ["4", "4"]);
}

#[test]
fn turning_the_leds_off_darkens_both_buttons_at_once() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedPower);
    press(&mut a, Btn::Left);
    assert_eq!(a.quick_value(QuickRow::LedPower), Some(QuickValue::Off));
    assert_eq!(rig.buttons(), ["0", "0"]);
    assert_eq!(rig.saved(), "on=0\nbrightness=7\neffect=static\n");
    a.tick_ms(5_000);
    assert_eq!(
        rig.buttons(),
        ["0", "0"],
        "a charge poll relit LEDs set off"
    );
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LedPower), Some(QuickValue::On));
    assert_eq!(rig.buttons(), ["4", "4"]);
}

#[test]
fn the_effect_switches_between_static_and_breathing_at_once() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedEffect);
    press(&mut a, Btn::Right);
    assert_eq!(
        a.quick_value(QuickRow::LedEffect),
        Some(QuickValue::Breathing)
    );
    assert_eq!(rig.buttons(), ["2", "2"]);
    assert_eq!(rig.read("effect_duration_f1"), "2000");
    assert_eq!(rig.read("effect_cycles_f1"), "-1");
    assert_eq!(rig.saved(), "on=1\nbrightness=7\neffect=breathing\n");
    press(&mut a, Btn::Left);
    assert_eq!(a.quick_value(QuickRow::LedEffect), Some(QuickValue::Static));
    assert_eq!(rig.buttons(), ["4", "4"]);
}

#[test]
fn the_settings_survive_a_restart() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedEffect);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Left);
    drop(a);
    fs::write(rig.anim().join("max_scale_f1f2"), "").unwrap();
    let a = rig.boot();
    assert_eq!(
        values(&a),
        [
            Some(QuickValue::On),
            Some(QuickValue::Level6),
            Some(QuickValue::Breathing),
        ]
    );
    assert_eq!(rig.read("max_scale_f1f2"), "36");
    assert_eq!(rig.buttons(), ["2", "2"]);
}

#[test]
fn a_missing_or_garbled_settings_file_reads_as_the_defaults() {
    let rig = Rig::new();
    assert!(!leds_file(rig.root.path()).exists());
    let a = rig.boot();
    let defaults = [
        Some(QuickValue::On),
        Some(QuickValue::Level7),
        Some(QuickValue::Static),
    ];
    assert_eq!(values(&a), defaults);
    drop(a);
    fs::write(
        leds_file(rig.root.path()),
        "on=yes\nbrightness=99\neffect=strobe\n",
    )
    .unwrap();
    assert_eq!(values(&rig.boot()), defaults);
}

#[test]
fn the_leds_page_is_not_in_the_in_game_settings() {
    for page in [
        &QuickRow::SETTINGS[..],
        &QuickRow::PLAY,
        &QuickRow::PLAY_SCREEN,
    ] {
        assert!(!page.contains(&QuickRow::Leds));
    }
}
