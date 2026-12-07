#![cfg(feature = "brick")]

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::{panel, tmp_root_with_carts};
use slot::app::App;
use slot_input::Action;
use slot_power::{BrickPlatform, LedState, Power};
use slot_store::{read_slot_state, write_slot_state};
use slot_ui::Icon;
use tempfile::TempDir;

const GREEN: &str = "00FF00 ";

const BLACK: &str = "000000 ";

struct Rig {
    root: TempDir,
    sys: TempDir,
}

impl Rig {
    fn new(brightness: u8, dim: u8, blue_light: u8) -> Self {
        let rig = Rig {
            root: tmp_root_with_carts(&["Emerald", "Fusion"]),
            sys: TempDir::new().unwrap(),
        };
        let mut s = read_slot_state(rig.root.path());
        s.clock_set = true;
        s.brightness = brightness;
        s.dim = dim;
        s.blue_light = blue_light;
        write_slot_state(rig.root.path(), &s).unwrap();
        fs::create_dir_all(rig.sys.path().join("class/led_anim")).unwrap();
        fs::create_dir_all(rig.sys.path().join("power")).unwrap();
        fs::write(rig.sys.path().join("power/state"), "").unwrap();
        rig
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

    fn night(&self) -> PathBuf {
        self.root.path().join("Config/night.txt")
    }

    fn save_day(&self, text: &str) {
        fs::write(self.night(), text).unwrap();
    }

    fn day(&self) -> Option<String> {
        fs::read_to_string(self.night()).ok()
    }

    fn led(&self, file: &str) -> String {
        fs::read_to_string(self.sys.path().join("class/led_anim").join(file)).unwrap()
    }

    fn buttons(&self) -> [String; 2] {
        [self.led("effect_rgb_hex_f1"), self.led("effect_rgb_hex_f2")]
    }

    fn effects(&self) -> [String; 2] {
        [self.led("effect_f1"), self.led("effect_f2")]
    }

    fn saved(&self, a: &App) -> (u8, u8, u8) {
        a.flush_state();
        let s = read_slot_state(self.root.path());
        (s.brightness, s.dim, s.blue_light)
    }
}

fn levels(a: &App) -> (u8, u8, u8) {
    (a.brightness(), a.dim(), a.blue_light())
}

fn volume_hud(a: &App, muted: bool) -> Icon {
    match (a.headphones(), muted) {
        (true, true) => Icon::HeadphonesMuted,
        (true, false) => Icon::Headphones,
        (false, true) => Icon::VolumeMuted,
        (false, false) => Icon::Volume,
    }
}

#[test]
fn flipping_up_dims_three_steps_warms_by_three_darkens_the_leds_and_mutes() {
    let rig = Rig::new(6, 0, 2);
    let mut a = rig.boot();
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
    a.set_fn_mute(true, true);
    assert_eq!(levels(&a), (3, 0, 5));
    assert_eq!(rig.saved(&a), (3, 0, 5));
    assert_eq!(
        rig.day().as_deref(),
        Some("brightness=6\ndim=0\nblue_light=2\n")
    );
    assert_eq!(a.led_state(), LedState::Off);
    assert_eq!(rig.buttons(), [BLACK, BLACK]);
    assert!(a.muted());
    assert_eq!(a.hud_icon(), volume_hud(&a, true));
}

#[test]
fn flipping_up_from_brightness_one_runs_on_into_the_dim_levels() {
    let rig = Rig::new(1, 0, 0);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    assert_eq!(levels(&a), (0, 2, 3));
    assert_eq!(rig.saved(&a), (0, 2, 3));
    assert_eq!(
        rig.day().as_deref(),
        Some("brightness=1\ndim=0\nblue_light=0\n")
    );
}

#[test]
fn flipping_up_at_the_dimmest_and_warmest_stays_there() {
    let rig = Rig::new(0, 5, 8);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    assert_eq!(levels(&a), (0, 6, 9));
}

#[test]
fn the_backlight_follows_the_night_and_day_brightness() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut s = read_slot_state(d.path());
    s.clock_set = true;
    s.brightness = 7;
    write_slot_state(d.path(), &s).unwrap();
    let mut a = App::boot(d.path());
    let (power, backlight) = panel(d.path(), Duration::from_secs(300));
    a.set_power(power);
    assert_eq!(backlight.load(Ordering::Relaxed), 8);
    a.set_fn_mute(true, true);
    assert_eq!(backlight.load(Ordering::Relaxed), 5);
    a.set_fn_mute(false, true);
    assert_eq!(backlight.load(Ordering::Relaxed), 8);
}

#[test]
fn the_shortcuts_while_flipped_change_the_night_values_only() {
    let rig = Rig::new(5, 0, 1);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    assert_eq!(levels(&a), (2, 0, 4));
    a.apply(Action::BrightnessDown);
    a.apply(Action::BrightnessDown);
    a.apply(Action::BrightnessDown);
    a.apply(Action::BlueLightUp);
    assert_eq!(levels(&a), (0, 1, 5));
    assert_eq!(rig.saved(&a), (0, 1, 5));
    assert_eq!(a.hud_icon(), Icon::BlueLight);
    assert_eq!(
        rig.day().as_deref(),
        Some("brightness=5\ndim=0\nblue_light=1\n")
    );
    a.set_fn_mute(false, true);
    assert_eq!(levels(&a), (5, 0, 1));
}

#[test]
fn flipping_back_restores_the_exact_day_values_and_removes_the_file() {
    let rig = Rig::new(1, 0, 7);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    assert_eq!(levels(&a), (0, 2, 9));
    a.set_fn_mute(false, true);
    assert_eq!(levels(&a), (1, 0, 7));
    assert_eq!(read_slot_state(rig.root.path()).dim, 0);
    assert_eq!(rig.saved(&a), (1, 0, 7));
    assert_eq!(rig.day(), None);
    assert!(!a.muted());
    assert_eq!(a.hud_icon(), volume_hud(&a, false));
    assert_eq!(a.led_state(), LedState::Running);
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
}

#[test]
fn the_leds_come_back_with_their_own_settings_after_flipping_back() {
    let rig = Rig::new(5, 0, 0);
    fs::write(
        rig.root.path().join("Config/leds.txt"),
        "on=1\nbrightness=5\neffect=breathing\n",
    )
    .unwrap();
    let mut a = rig.boot();
    assert_eq!(rig.effects(), ["2", "2"]);
    a.set_fn_mute(true, true);
    assert_eq!(rig.buttons(), [BLACK, BLACK]);
    a.tick_ms(30_000);
    assert_eq!(
        rig.buttons(),
        [BLACK, BLACK],
        "a charge poll relit the LEDs"
    );
    a.set_fn_mute(false, true);
    assert_eq!(rig.effects(), ["2", "2"]);
    assert_eq!(rig.led("max_scale_f1f2"), "30");
    assert_eq!(rig.led("effect_cycles_f1"), "-1");
    assert_eq!(
        fs::read_to_string(rig.root.path().join("Config/leds.txt")).unwrap(),
        "on=1\nbrightness=5\neffect=breathing\n"
    );
}

#[test]
fn leds_set_off_stay_off_after_flipping_back() {
    let rig = Rig::new(5, 0, 0);
    fs::write(
        rig.root.path().join("Config/leds.txt"),
        "on=0\nbrightness=7\neffect=static\n",
    )
    .unwrap();
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    a.set_fn_mute(false, true);
    assert_eq!(rig.buttons(), [BLACK, BLACK]);
}

#[test]
fn starting_flipped_with_the_file_keeps_the_saved_night_values() {
    let rig = Rig::new(2, 0, 6);
    rig.save_day("brightness=5\ndim=0\nblue_light=3\n");
    let mut a = rig.boot();
    let before = a.hud_icon();
    a.set_fn_mute(true, false);
    assert_eq!(levels(&a), (2, 0, 6));
    assert!(a.muted());
    assert_eq!(a.hud_icon(), before);
    assert_eq!(rig.buttons(), [BLACK, BLACK]);
    assert_eq!(
        rig.day().as_deref(),
        Some("brightness=5\ndim=0\nblue_light=3\n")
    );
    a.set_fn_mute(false, true);
    assert_eq!(levels(&a), (5, 0, 3));
    assert_eq!(rig.day(), None);
}

#[test]
fn starting_flipped_without_the_file_turns_night_mode_on_without_a_hud() {
    let rig = Rig::new(5, 0, 3);
    let mut a = rig.boot();
    let before = a.hud_icon();
    a.set_fn_mute(true, false);
    assert_eq!(levels(&a), (2, 0, 6));
    assert_eq!(a.hud_icon(), before);
    assert!(a.muted());
    assert_eq!(rig.buttons(), [BLACK, BLACK]);
    assert_eq!(
        rig.day().as_deref(),
        Some("brightness=5\ndim=0\nblue_light=3\n")
    );
}

#[test]
fn starting_with_the_switch_down_and_the_file_brings_the_day_values_back() {
    let rig = Rig::new(0, 3, 9);
    rig.save_day("brightness=2\ndim=0\nblue_light=6\n");
    let mut a = rig.boot();
    let before = a.hud_icon();
    a.set_fn_mute(false, false);
    assert_eq!(levels(&a), (2, 0, 6));
    assert_eq!(read_slot_state(rig.root.path()).dim, 0);
    assert_eq!(rig.saved(&a), (2, 0, 6));
    assert_eq!(rig.day(), None);
    assert_eq!(a.hud_icon(), before);
    assert!(!a.muted());
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
}

#[test]
fn starting_with_the_switch_down_and_no_file_changes_nothing() {
    let rig = Rig::new(4, 0, 2);
    let mut a = rig.boot();
    a.set_fn_mute(false, false);
    assert_eq!(levels(&a), (4, 0, 2));
    assert_eq!(rig.day(), None);
    assert!(!a.muted());
    assert_eq!(rig.buttons(), [GREEN, GREEN]);
}

#[test]
fn an_unreadable_file_never_changes_the_brightness() {
    for text in [
        "",
        "brightness=4\ndim=0\n",
        "brightness=12\ndim=0\nblue_light=1\n",
    ] {
        let rig = Rig::new(3, 0, 5);
        rig.save_day(text);
        let mut a = rig.boot();
        a.set_fn_mute(false, false);
        assert_eq!(levels(&a), (3, 0, 5), "{text:?}");
        assert_eq!(rig.day(), None, "{text:?}");
    }
}

#[test]
fn a_file_gone_while_flipped_leaves_the_night_values() {
    let rig = Rig::new(6, 0, 0);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    fs::remove_file(rig.night()).unwrap();
    a.set_fn_mute(false, true);
    assert_eq!(levels(&a), (3, 0, 3));
    assert!(!a.muted());
}

#[test]
fn a_restart_while_flipped_keeps_the_day_values() {
    let rig = Rig::new(6, 0, 2);
    let mut a = rig.boot();
    a.set_fn_mute(true, true);
    a.flush_state();
    drop(a);
    let mut a = rig.boot();
    a.set_fn_mute(true, false);
    assert_eq!(levels(&a), (3, 0, 5));
    drop(a);
    let mut a = rig.boot();
    a.set_fn_mute(false, false);
    assert_eq!(levels(&a), (6, 0, 2));
    assert_eq!(rig.day(), None);
}
