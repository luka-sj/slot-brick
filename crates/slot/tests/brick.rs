#![cfg(feature = "brick")]

mod common;

use std::time::Duration;

use common::{app_playing_in, app_playing_with_volume, tmp_root_with_carts};
use slot::app::App;
use slot::brick::wait_for_file;
use slot_gfx::Canvas;
use slot_input::{Action, Btn, Gestures, Millis, RawEvent};
use slot_store::read_slot_state;
use slot_ui::Icon;

#[test]
fn the_brick_panel_lays_out_on_an_800_by_600_canvas() {
    let canvas = Canvas::of((1024, 768));
    assert_eq!((canvas.w, canvas.h), (800.0, 600.0));
}

#[test]
fn a_ready_file_already_there_needs_no_wait() {
    let d = tempfile::tempdir().unwrap();
    let ready = d.path().join("gpu-ready");
    std::fs::write(&ready, b"").unwrap();
    let waited = wait_for_file(&ready, Duration::from_secs(1)).expect("ready");
    assert!(waited < Duration::from_millis(50), "{waited:?}");
}

#[test]
fn a_ready_file_that_never_comes_gives_up_at_the_limit() {
    let d = tempfile::tempdir().unwrap();
    let missing = d.path().join("gpu-ready");
    assert_eq!(wait_for_file(&missing, Duration::from_millis(30)), None);
}

#[test]
fn a_ready_file_that_comes_late_is_seen() {
    let d = tempfile::tempdir().unwrap();
    let ready = d.path().join("gpu-ready");
    let late = ready.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        std::fs::write(late, b"").unwrap();
    });
    let waited = wait_for_file(&ready, Duration::from_secs(2)).expect("ready");
    writer.join().unwrap();
    assert!(waited >= Duration::from_millis(30), "{waited:?}");
}

#[test]
fn flipping_the_fn_switch_mutes_and_flipping_it_back_unmutes() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with_volume(d.path(), 70);
    a.set_fn_mute(true, true);
    assert_eq!(a.output_volume(), 0);
    assert_eq!(a.hud_icon(), Icon::VolumeMuted);
    a.set_fn_mute(false, true);
    assert_eq!(a.output_volume(), 70);
    assert_eq!(a.hud_icon(), Icon::Volume);
}

#[test]
fn the_fn_switch_is_never_saved() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with_volume(d.path(), 70);
    a.set_fn_mute(true, true);
    a.flush_state();
    let saved = read_slot_state(d.path());
    assert!(!saved.muted, "the switch was saved as a mute");
    assert_eq!(saved.volume, 70);
}

#[test]
fn the_fn_switch_at_start_mutes_without_the_volume_bar() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with_volume(d.path(), 70);
    let before = a.hud_icon();
    a.set_fn_mute(true, false);
    assert_eq!(a.output_volume(), 0);
    assert_eq!(a.hud_icon(), before);
}

#[test]
fn a_volume_press_while_flipped_moves_the_level_but_stays_silent() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with_volume(d.path(), 70);
    a.set_fn_mute(true, true);
    a.apply_at(Action::VolumeUp, 1_000);
    assert_eq!(a.volume(), 75);
    assert_eq!(a.output_volume(), 0);
    assert_eq!(a.hud_icon(), Icon::VolumeMuted);
    a.set_fn_mute(false, true);
    assert_eq!(a.output_volume(), 75);
}

#[test]
fn a_stored_mute_survives_a_flip_and_a_flip_back() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with_volume(d.path(), 70);
    a.apply_at(Action::MuteToggle, 0);
    a.set_fn_mute(true, true);
    a.set_fn_mute(false, true);
    assert_eq!(a.output_volume(), 0);
    assert_eq!(a.hud_icon(), Icon::VolumeMuted);
    a.apply_at(Action::MuteToggle, 2_000);
    assert_eq!(a.output_volume(), 70);
}

fn press(a: &mut App, g: &mut Gestures, ev: RawEvent, at: Millis) -> Vec<Action> {
    g.set_context(a.input_context());
    let actions = g.feed(ev, at);
    for action in &actions {
        a.apply_at(*action, at);
    }
    actions
}

#[test]
fn l3_held_in_a_game_rewinds_until_it_is_let_go() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let mut g = Gestures::new();
    g.set_entries(a.binding_table().entries());
    let at = a.now();
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Down(Btn::L3), at),
        vec![Action::RewindStart]
    );
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Up(Btn::L3), at + 500),
        vec![Action::RewindStop]
    );
}

#[test]
fn r3_taps_in_a_game_turn_fast_forward_on_then_off() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let mut g = Gestures::new();
    g.set_entries(a.binding_table().entries());
    let at = a.now();
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Down(Btn::R3), at),
        vec![Action::FfStart]
    );
    assert!(press(&mut a, &mut g, RawEvent::Up(Btn::R3), at + 100).is_empty());
    assert!(g.ff_latched());
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Down(Btn::R3), at + 1_000),
        vec![Action::FfStop]
    );
    assert!(press(&mut a, &mut g, RawEvent::Up(Btn::R3), at + 1_100).is_empty());
    assert!(!g.ff_latched());
}

#[test]
fn l2_alone_does_nothing_in_a_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let mut g = Gestures::new();
    g.set_entries(a.binding_table().entries());
    let at = a.now();
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Down(Btn::L2), at),
        vec![Action::GbaDown(Btn::L2)]
    );
    assert_eq!(
        press(&mut a, &mut g, RawEvent::Up(Btn::L2), at + 500),
        vec![Action::GbaUp(Btn::L2)]
    );
}

#[test]
fn a_game_on_the_brick_panel_has_a_black_border_not_the_placeholder() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.set_panel((1024, 768));
    a.update(1.0 / 60.0);
    assert_ne!(a.canvas(), Canvas::FRAMED);
    assert_eq!(a.placeholder_bezel(), None);
}
