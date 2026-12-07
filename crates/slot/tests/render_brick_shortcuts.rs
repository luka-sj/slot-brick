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

#[test]
fn the_shortcuts_page_shows_the_pills_at_1024_by_768() {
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
    for _ in 0..QuickRow::Controls.position(&[]) {
        tap(&mut f, &mut input, Btn::Down);
    }
    tap(&mut f, &mut input, Btn::A);
    for _ in 0..QuickRow::Shortcuts.position(&[]) {
        tap(&mut f, &mut input, Btn::Down);
    }
    tap(&mut f, &mut input, Btn::A);
    assert_eq!(f.app().quick_menu(), Some(QuickRow::ScSave));
    let hidden = f.app().hidden_rows();
    let (start, len) = quick_window(f.app().canvas(), QuickRow::ScSave, &hidden);
    for row in [QuickRow::ScRewind, QuickRow::ScFastForwardToggle] {
        let at = row.position(&hidden);
        assert!(
            (start..start + len).contains(&at),
            "{row:?} is out of frame"
        );
    }
    let texts = f.app().binding_texts();
    for text in ["L3", "R3"] {
        assert!(texts.iter().any(|t| t == text), "no {text} in {texts:?}");
    }
    f.compose(&mut c);
    let px = c.read_window(PANEL);
    write_png("brick-shortcuts-1024x768", PANEL.0, PANEL.1, &px);
}
