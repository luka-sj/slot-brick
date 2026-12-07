#![cfg(feature = "brick")]
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_ui::{quick_window, QuickRow};

const PANEL: (u32, u32) = (1024, 768);

struct Script(VecDeque<Vec<RawEvent>>);

impl InputSource for Script {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

fn tap(f: &mut Frontend, input: &mut Script, btn: Btn) {
    input.0.push_back(vec![RawEvent::Down(btn)]);
    f.advance(input);
    input.0.push_back(vec![RawEvent::Up(btn)]);
    f.advance(input);
}

fn go_to(f: &mut Frontend, input: &mut Script, row: QuickRow) {
    let hidden = f.app().hidden_rows();
    let at = f.app().quick_menu().expect("menu open").position(&hidden);
    for _ in at..row.position(&hidden) {
        tap(f, input, Btn::Down);
    }
    assert_eq!(f.app().quick_menu(), Some(row));
}

fn write_png(name: &str, w: u32, h: u32, rgba: &[u8]) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let path = format!("{dir}/{name}.png");
    let file = std::fs::File::create(&path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
    println!("wrote {path}");
}

fn shot(f: &mut Frontend, c: &mut Compositor, name: &str) {
    f.compose(c);
    let px = c.read_window(PANEL);
    write_png(name, PANEL.0, PANEL.1, &px);
}

fn shows(f: &Frontend, page: QuickRow, rows: &[QuickRow]) {
    let hidden = f.app().hidden_rows();
    assert_eq!(page.shown(&hidden), rows);
    assert_eq!(
        quick_window(f.app().canvas(), page, &hidden),
        (0, rows.len())
    );
}

#[test]
fn the_screen_settings_open_at_1024_by_768() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    c.fit(PANEL);
    f.upload_faces(&mut c);
    f.upload_bezel(&mut c, PANEL);
    let mut input = Script(VecDeque::new());
    tap(&mut f, &mut input, Btn::Menu);
    assert!(!f.app().hidden_rows().contains(&QuickRow::Screen));
    go_to(&mut f, &mut input, QuickRow::Screen);
    tap(&mut f, &mut input, Btn::A);
    assert_eq!(f.app().quick_menu(), Some(QuickRow::ScreenGeneral));
    shows(&f, QuickRow::ScreenGeneral, &QuickRow::SCREEN);
    shot(&mut f, &mut c, "brick-screen-1024x768");
    let pages: [(QuickRow, &[QuickRow], &str); 4] = [
        (
            QuickRow::ScreenGeneral,
            &QuickRow::SCREEN_GENERAL,
            "general",
        ),
        (
            QuickRow::ScreenGba,
            &[
                QuickRow::GbaShader,
                QuickRow::GbaColourCorrection,
                QuickRow::GbaBlending,
            ],
            "gba",
        ),
        (
            QuickRow::ScreenGbc,
            &[
                QuickRow::GbcShader,
                QuickRow::GbcColourCorrection,
                QuickRow::GbcBlending,
                QuickRow::GbcBezel,
                QuickRow::GbcScale,
                QuickRow::GbcStretch,
            ],
            "gbc",
        ),
        (
            QuickRow::ScreenGb,
            &[
                QuickRow::GbShader,
                QuickRow::GbColourCorrection,
                QuickRow::GbBlending,
                QuickRow::GbPalette,
                QuickRow::GbBezel,
                QuickRow::GbScale,
                QuickRow::GbStretch,
            ],
            "gb",
        ),
    ];
    for (page, rows, name) in pages {
        go_to(&mut f, &mut input, page);
        tap(&mut f, &mut input, Btn::A);
        assert_eq!(f.app().quick_menu(), Some(rows[0]));
        shows(&f, rows[0], rows);
        shot(&mut f, &mut c, &format!("brick-screen-{name}-1024x768"));
        tap(&mut f, &mut input, Btn::B);
        assert_eq!(f.app().quick_menu(), Some(page));
    }
}
