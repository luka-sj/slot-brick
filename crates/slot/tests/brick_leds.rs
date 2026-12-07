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

const ZONES: [&str; 4] = ["m", "f1", "f2", "lr"];

const GREEN: &str = "00FF00 ";

const BLACK: &str = "000000 ";

const DEFAULTS: [Option<QuickValue>; 6] = [
    Some(QuickValue::On),
    Some(QuickValue::Level7),
    Some(QuickValue::Static),
    Some(QuickValue::Off),
    Some(QuickValue::Battery),
    Some(QuickValue::Off),
];

const SAVED_DEFAULTS: &str =
    "on=1\nbrightness=7\neffect=static\ntop=off\nbuttons=battery\nshoulders=off\n";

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
        [
            self.read("effect_rgb_hex_f1"),
            self.read("effect_rgb_hex_f2"),
        ]
    }

    fn effects(&self) -> [String; 2] {
        [self.read("effect_f1"), self.read("effect_f2")]
    }

    fn light(&self, z: &str) -> (String, String) {
        (
            self.read(&format!("effect_rgb_hex_{z}")),
            self.read(&format!("effect_{z}")),
        )
    }

    fn all_dark(&self) -> bool {
        ZONES
            .iter()
            .all(|z| self.light(z) == (BLACK.to_string(), "4".to_string()))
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

fn values(a: &App) -> [Option<QuickValue>; 6] {
    QuickRow::LEDS.map(|r| a.quick_value(r))
}

#[test]
fn the_buttons_light_green_from_start_and_the_other_lights_are_black() {
    let rig = Rig::new();
    let _a = rig.boot();
    for z in ["f1", "f2"] {
        assert_eq!(rig.light(z), (GREEN.to_string(), "4".to_string()), "{z}");
    }
    for z in ["m", "lr"] {
        assert_eq!(rig.light(z), (BLACK.to_string(), "4".to_string()), "{z}");
    }
    for z in ["l", "r"] {
        assert_eq!(rig.read(&format!("effect_{z}")), "0", "{z}");
    }
    for cap in ["max_scale", "max_scale_f1f2", "max_scale_lr"] {
        assert_eq!(rig.read(cap), "42", "{cap}");
    }
    assert_eq!(rig.read("effect_enable"), "1");
}

#[test]
fn charging_turns_the_buttons_orange_and_a_low_battery_red() {
    let rig = Rig::new();
    rig.supply("50\n", "1\n");
    let mut a = rig.boot();
    a.tick_ms(2_000);
    assert_eq!(a.led_state(), LedState::Charging);
    assert_eq!(rig.buttons(), ["FF8C00 ", "FF8C00 "]);
    rig.supply("15\n", "0\n");
    a.tick_ms(12_000);
    a.tick_ms(13_000);
    assert_eq!(a.led_state(), LedState::Low);
    assert_eq!(rig.buttons(), ["FF0000 ", "FF0000 "]);
}

#[test]
fn dozing_darkens_the_buttons_and_waking_lights_them_again() {
    let rig = Rig::new();
    let mut a = rig.boot();
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
    a.apply(Action::LidClose);
    assert!(matches!(a.phase(), Phase::Doze { .. }));
    assert_eq!(a.led_state(), LedState::Off);
    assert!(rig.all_dark());
    a.tick_ms(30_000);
    assert!(rig.all_dark(), "a charge poll relit a dozing Brick");
    a.apply(Action::LidOpen);
    assert_eq!(a.led_state(), LedState::Running);
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
    assert_eq!(rig.effects(), ["4", "4"]);
}

#[test]
fn dozing_and_the_fn_switch_put_every_light_out() {
    let rig = Rig::new();
    fs::write(
        leds_file(rig.root.path()),
        "on=1\nbrightness=7\neffect=breathing\ntop=white\nbuttons=red\nshoulders=blue\n",
    )
    .unwrap();
    let mut a = rig.boot();
    let lit = [
        ("m", "FFFFFF "),
        ("f1", "FF0000 "),
        ("f2", "FF0000 "),
        ("lr", "0000FF "),
    ];
    let shows_lit = |rig: &Rig| {
        for (z, rgb) in lit {
            assert_eq!(rig.light(z), (rgb.to_string(), "2".to_string()), "{z}");
        }
    };
    shows_lit(&rig);
    a.apply(Action::LidClose);
    assert!(rig.all_dark(), "dozing left a light on");
    a.apply(Action::LidOpen);
    shows_lit(&rig);
    a.set_fn_mute(true, true);
    assert_eq!(a.led_state(), LedState::Off);
    assert!(rig.all_dark(), "the FN switch left a light on");
    a.tick_ms(30_000);
    assert!(rig.all_dark(), "a charge poll relit the lights");
    a.set_fn_mute(false, true);
    shows_lit(&rig);
}

#[test]
fn power_off_darkens_every_light() {
    let rig = Rig::new();
    let mut a = rig.boot();
    a.apply(Action::PowerHold);
    assert!(rig.all_dark());
}

#[test]
fn the_leds_entry_opens_a_page_of_six_rows_with_the_defaults() {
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
    assert_eq!(QuickRow::LEDS.len(), 6);
    assert_eq!(values(&a), DEFAULTS);
    for _ in 0..5 {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::LedShoulders));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::LedPower));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Leds));
}

#[test]
fn brightness_applies_at_once_to_every_light_and_stops_at_one_and_ten() {
    let rig = Rig::new();
    let mut a = rig.boot();
    let caps = |rig: &Rig| ["max_scale", "max_scale_f1f2", "max_scale_lr"].map(|c| rig.read(c));
    open_at(&mut a, QuickRow::LedBrightness);
    press(&mut a, Btn::Right);
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level8)
    );
    assert_eq!(caps(&rig), ["48", "48", "48"]);
    assert_eq!(
        rig.saved(),
        "on=1\nbrightness=8\neffect=static\ntop=off\nbuttons=battery\nshoulders=off\n"
    );
    for _ in 0..5 {
        press(&mut a, Btn::Right);
    }
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level10)
    );
    assert_eq!(caps(&rig), ["60", "60", "60"]);
    for _ in 0..12 {
        press(&mut a, Btn::Left);
    }
    assert_eq!(
        a.quick_value(QuickRow::LedBrightness),
        Some(QuickValue::Level1)
    );
    assert_eq!(caps(&rig), ["6", "6", "6"]);
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
}

#[test]
fn turning_the_leds_off_puts_every_light_out_at_once() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedPower);
    press(&mut a, Btn::Left);
    assert_eq!(a.quick_value(QuickRow::LedPower), Some(QuickValue::Off));
    assert!(rig.all_dark());
    assert_eq!(
        rig.saved(),
        "on=0\nbrightness=7\neffect=static\ntop=off\nbuttons=battery\nshoulders=off\n"
    );
    a.tick_ms(5_000);
    assert!(rig.all_dark(), "a charge poll relit LEDs set off");
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LedPower), Some(QuickValue::On));
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
    assert_eq!(rig.effects(), ["4", "4"]);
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
    assert_eq!(rig.effects(), ["2", "2"]);
    assert_eq!(rig.read("effect_duration_f1"), "2000");
    assert_eq!(rig.read("effect_cycles_f1"), "-1");
    assert_eq!(
        rig.light("m"),
        (BLACK.to_string(), "4".to_string()),
        "a light set off breathed"
    );
    assert_eq!(
        rig.saved(),
        "on=1\nbrightness=7\neffect=breathing\ntop=off\nbuttons=battery\nshoulders=off\n"
    );
    press(&mut a, Btn::Left);
    assert_eq!(a.quick_value(QuickRow::LedEffect), Some(QuickValue::Static));
    assert_eq!(rig.effects(), ["4", "4"]);
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
}

#[test]
fn a_colour_row_cycles_through_every_colour_and_wraps_both_ways() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedTop);
    let mut seen = Vec::new();
    for _ in 0..11 {
        press(&mut a, Btn::Right);
        seen.push(a.quick_value(QuickRow::LedTop).unwrap());
    }
    assert_eq!(
        seen,
        [
            QuickValue::Battery,
            QuickValue::White,
            QuickValue::Red,
            QuickValue::Orange,
            QuickValue::Yellow,
            QuickValue::Green,
            QuickValue::Cyan,
            QuickValue::Blue,
            QuickValue::Purple,
            QuickValue::Pink,
            QuickValue::Off,
        ]
    );
    assert_eq!(rig.light("m"), (BLACK.to_string(), "4".to_string()));
    press(&mut a, Btn::Left);
    assert_eq!(a.quick_value(QuickRow::LedTop), Some(QuickValue::Pink));
    assert_eq!(rig.light("m"), ("FF2080 ".to_string(), "4".to_string()));
    assert_eq!(
        rig.saved(),
        "on=1\nbrightness=7\neffect=static\ntop=pink\nbuttons=battery\nshoulders=off\n"
    );
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LedTop), Some(QuickValue::Off));
    assert_eq!(rig.light("m"), (BLACK.to_string(), "4".to_string()));
    assert_eq!(rig.saved(), SAVED_DEFAULTS);
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LedTop), Some(QuickValue::Battery));
    assert_eq!(rig.light("m"), (GREEN.to_string(), "4".to_string()));
}

#[test]
fn the_top_and_shoulders_light_in_the_chosen_colour() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedTop);
    for _ in 0..9 {
        press(&mut a, Btn::Right);
    }
    assert_eq!(a.quick_value(QuickRow::LedTop), Some(QuickValue::Purple));
    assert_eq!(rig.light("m"), ("8000FF ".to_string(), "4".to_string()));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::LedShoulders));
    press(&mut a, Btn::Left);
    press(&mut a, Btn::Left);
    assert_eq!(
        a.quick_value(QuickRow::LedShoulders),
        Some(QuickValue::Purple)
    );
    assert_eq!(rig.light("lr"), ("8000FF ".to_string(), "4".to_string()));
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
    assert_eq!(
        rig.saved(),
        "on=1\nbrightness=7\neffect=static\ntop=purple\nbuttons=battery\nshoulders=purple\n"
    );
    rig.supply("50\n", "1\n");
    a.tick_ms(12_000);
    assert_eq!(a.led_state(), LedState::Charging);
    assert_eq!(rig.buttons(), ["FF8C00 ", "FF8C00 "]);
    assert_eq!(
        rig.light("m").0,
        "8000FF ",
        "a fixed colour followed the charger"
    );
}

#[test]
fn the_settings_survive_a_restart() {
    let rig = Rig::new();
    let mut a = rig.boot();
    open_at(&mut a, QuickRow::LedEffect);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Left);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::Right);
    drop(a);
    fs::write(rig.anim().join("max_scale_f1f2"), "").unwrap();
    let a = rig.boot();
    assert_eq!(
        values(&a),
        [
            Some(QuickValue::On),
            Some(QuickValue::Level6),
            Some(QuickValue::Breathing),
            Some(QuickValue::White),
            Some(QuickValue::Battery),
            Some(QuickValue::Off),
        ]
    );
    assert_eq!(rig.read("max_scale_f1f2"), "36");
    assert_eq!(rig.effects(), ["2", "2"]);
    assert_eq!(rig.light("m"), ("FFFFFF ".to_string(), "2".to_string()));
}

#[test]
fn a_missing_garbled_or_older_settings_file_reads_as_the_defaults() {
    let rig = Rig::new();
    assert!(!leds_file(rig.root.path()).exists());
    let a = rig.boot();
    assert_eq!(values(&a), DEFAULTS);
    drop(a);
    fs::write(
        leds_file(rig.root.path()),
        "on=yes\nbrightness=99\neffect=strobe\ntop=rainbow\nbuttons=\nshoulders=gold\n",
    )
    .unwrap();
    assert_eq!(values(&rig.boot()), DEFAULTS);
    fs::write(
        leds_file(rig.root.path()),
        "on=1\nbrightness=7\neffect=static\n",
    )
    .unwrap();
    assert_eq!(values(&rig.boot()), DEFAULTS);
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
