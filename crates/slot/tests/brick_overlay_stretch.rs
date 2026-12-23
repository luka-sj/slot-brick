#![cfg(feature = "brick")]

mod common;

use std::path::Path;

use common::{tmp_root_with_gb_carts, tmp_root_with_gbc_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot::video_mode::{video_mode_for, write_video_mode, VideoMode};
use slot_gfx::GameLayout;
use slot_input::Btn;
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

const PANEL: (u32, u32) = (1024, 768);

fn put(root: &Path, platform: Platform, name: &str, (w, h): (u32, u32)) {
    let dir = root.join("Overlays").join(platform.dir_name());
    std::fs::create_dir_all(&dir).unwrap();
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    let mut writer = enc.write_header().unwrap();
    writer
        .write_image_data(&vec![0u8; (w * h * 4) as usize])
        .unwrap();
    drop(writer);
    std::fs::write(dir.join(name), out).unwrap();
}

fn root_for(platform: Platform) -> TempDir {
    match platform {
        Platform::Gb => tmp_root_with_gb_carts(&["Game", "Zzz"]),
        _ => tmp_root_with_gbc_carts(&["Game", "Zzz"]),
    }
}

fn boot(root: &Path, platform: Platform, overlay: Option<&str>) -> App {
    let overlay = overlay.map(str::to_owned);
    let state = match platform {
        Platform::Gb => SlotState {
            overlay_gb: overlay,
            ..SlotState::default()
        },
        _ => SlotState {
            overlay_gbc: overlay,
            ..SlotState::default()
        },
    };
    write_slot_state(
        root,
        &SlotState {
            cart: Some("Game".into()),
            cart_platform: Some(platform),
            clock_set: true,
            ..state
        },
    )
    .unwrap();
    let mut a = App::boot(root);
    a.set_panel(PANEL);
    a.set_platform(platform);
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "not playing: {:?}",
        a.phase()
    );
    assert_eq!(a.playing_platform(), platform);
    a.set_video_mode(video_mode_for(root, "Game"));
    a
}

fn shown(a: &App) -> ([f32; 4], GameLayout) {
    (a.source_rect(), a.game_layout())
}

fn reference(platform: Platform) -> (([f32; 4], GameLayout), ([f32; 4], GameLayout)) {
    let d = root_for(platform);
    let mut a = boot(d.path(), platform, None);
    a.set_video_mode(VideoMode::Actual);
    let actual = shown(&a);
    a.set_video_mode(VideoMode::Stretch);
    let stretched = shown(&a);
    assert_ne!(
        actual, stretched,
        "{platform:?}: stretch looks like actual size"
    );
    let mut a = boot(d.path(), platform, None);
    assert_eq!(a.taken_buttons(), [Btn::L1, Btn::R1], "{platform:?}");
    common::through(&mut a, Btn::L1);
    assert_eq!(shown(&a), stretched, "{platform:?}: L1 did not stretch");
    common::through(&mut a, Btn::R1);
    assert_eq!(shown(&a), actual, "{platform:?}: R1 did not go back");
    (actual, stretched)
}

fn with_full_overlay(platform: Platform) -> (TempDir, App) {
    let d = root_for(platform);
    put(d.path(), platform, "glass.png", PANEL);
    let a = boot(d.path(), platform, Some("glass"));
    assert_eq!(a.overlay_frame(), PANEL);
    assert!(
        a.resolved_overlay(platform)
            .is_some_and(|e| e.both.is_some()),
        "{platform:?}: the full-screen overlay was not picked up"
    );
    (d, a)
}

#[test]
fn a_full_screen_overlay_shows_a_stretched_cart_at_normal_size() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let (actual, _) = reference(platform);
        let (_d, mut a) = with_full_overlay(platform);
        a.set_video_mode(VideoMode::Stretch);
        assert_eq!(shown(&a), actual, "{platform:?}");
        assert!(!a.picture_fills(), "{platform:?}");
    }
}

#[test]
fn the_shoulders_do_nothing_under_a_full_screen_overlay_and_the_cart_keeps_its_choice() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let (actual, stretched) = reference(platform);
        let (d, mut a) = with_full_overlay(platform);
        write_video_mode(d.path(), "Game", VideoMode::Stretch).unwrap();
        a.set_video_mode(VideoMode::Stretch);
        common::through(&mut a, Btn::R1);
        assert_eq!(shown(&a), actual, "{platform:?}: after R1");
        assert_eq!(
            video_mode_for(d.path(), "Game"),
            VideoMode::Stretch,
            "{platform:?}: R1 overwrote the cart's stretch"
        );
        common::through(&mut a, Btn::L1);
        assert_eq!(shown(&a), actual, "{platform:?}: after L1");
        drop(a);

        let a = boot(d.path(), platform, None);
        assert_eq!(
            shown(&a),
            stretched,
            "{platform:?}: the cart did not stretch again without the overlay"
        );
    }
}

#[test]
fn l1_does_not_store_a_stretch_under_a_full_screen_overlay() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let (d, mut a) = with_full_overlay(platform);
        common::through(&mut a, Btn::L1);
        assert_eq!(
            video_mode_for(d.path(), "Game"),
            VideoMode::Actual,
            "{platform:?}"
        );
    }
}

#[test]
fn the_stretch_row_hides_under_a_full_screen_overlay() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let d = root_for(platform);
        let a = boot(d.path(), platform, None);
        assert!(
            !a.in_game_hidden().contains(&QuickRow::Stretch),
            "{platform:?}: the Stretch row is hidden without an overlay"
        );
        let (_d, a) = with_full_overlay(platform);
        assert!(
            a.in_game_hidden().contains(&QuickRow::Stretch),
            "{platform:?}"
        );
    }
}

#[test]
fn a_tile_overlay_still_stretches_on_l1() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let (_, stretched) = reference(platform);
        let d = root_for(platform);
        put(d.path(), platform, "grid_tile.png", (4, 4));
        let mut a = boot(d.path(), platform, Some("grid"));
        assert!(
            a.resolved_overlay(platform)
                .is_some_and(|e| e.tile.is_some()),
            "{platform:?}: the tile overlay was not picked up"
        );
        common::through(&mut a, Btn::L1);
        assert_eq!(shown(&a), stretched, "{platform:?}");
        assert_eq!(
            video_mode_for(d.path(), "Game"),
            VideoMode::Stretch,
            "{platform:?}"
        );
        assert!(!a.in_game_hidden().contains(&QuickRow::Stretch));
    }
}
