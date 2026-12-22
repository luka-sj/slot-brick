#![cfg(feature = "brick")]

use slot_store::{Cart, Platform};
use slot_ui::{Canvas, Draw, Shelf};

const DT: f32 = 1.0 / 60.0;

fn shelf_of(platform: Platform, n: usize) -> Shelf {
    Shelf::new(
        (0..n)
            .map(|i| Cart {
                platform,
                stem: format!("Game {i}"),
                rom: format!("Games/Game {i}").into(),
                label: None,
                code: String::new(),
                shell: None,
                title: format!("GAME {i}"),
                tags: Vec::new(),
            })
            .collect(),
    )
}

fn carts(out: &[Draw]) -> Vec<(f32, f32, f32)> {
    let mut spans: Vec<(f32, f32, f32)> = out
        .iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, w, colour, .. } => Some((x, x + w, colour[3])),
            Draw::Tex { x, w, alpha, .. } => Some((x, x + w, alpha)),
            _ => None,
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans
}

fn held(platform: Platform, right: bool) {
    let canvas = Canvas::of((1024, 768));
    let mut s = shelf_of(platform, 30);
    let mut widest_between = 0.0f32;
    let mut widest_edge = (0.0f32, 0);
    match right {
        true => s.hold_right(0),
        false => s.hold_left(0),
    }
    for frame in 1..240u64 {
        let now = frame * 1000 / 60;
        s.tick(now);
        s.update(DT);
        let mut out = Vec::new();
        s.draw_row(canvas, None, 0.0, 0.0, 1.0, &mut out);
        let spans = carts(&out);
        for &(x0, x1, alpha) in &spans {
            assert_eq!(
                alpha, 1.0,
                "frame {frame}: the cart at {x0}..{x1} is drawn at alpha {alpha}"
            );
        }
        for pair in spans.windows(2) {
            widest_between = widest_between.max(pair[1].0 - pair[0].1);
        }
        let left = spans.first().map_or(canvas.w, |s| s.0.max(0.0));
        let right_gap = spans
            .last()
            .map_or(canvas.w, |s| canvas.w - s.1.min(canvas.w));
        let edge = left.max(right_gap);
        if edge > widest_edge.0 {
            widest_edge = (edge, frame);
        }
    }
    assert!(
        widest_edge.0 <= widest_between + 0.5,
        "frame {}: {} px of empty shelf at an edge, more than the {widest_between} px between two carts",
        widest_edge.1,
        widest_edge.0
    );
}

#[test]
fn holding_right_slides_gba_carts_on_and_off_the_brick_screen() {
    held(Platform::Gba, true);
}

#[test]
fn holding_left_slides_gba_carts_on_and_off_the_brick_screen() {
    held(Platform::Gba, false);
}

#[test]
fn holding_right_slides_game_boy_carts_on_and_off_the_brick_screen() {
    held(Platform::Gb, true);
}

#[test]
fn holding_left_slides_game_boy_carts_on_and_off_the_brick_screen() {
    held(Platform::Gb, false);
}
