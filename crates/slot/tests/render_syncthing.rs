#![cfg(feature = "syncthing")]
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts};
use slot::app::Phase;
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface};
use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_power::SimPlatform;
use slot_ui::{pair_face, pair_text_width, PairSlot, QuickRow};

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

#[test]
fn the_tools_row_and_the_syncthing_screen_at_1024_by_768() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    std::fs::create_dir_all(d.path().join("System/syncthing")).unwrap();
    std::fs::write(d.path().join(slot::syncthing::START), "exit 0\n").unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    c.fit(PANEL);
    f.upload_faces(&mut c);
    f.upload_bezel(&mut c, PANEL);
    f.app_mut().set_wifi_probe(d.path().to_path_buf());
    common::connect(f.app_mut());
    let mut input = Script(VecDeque::new());
    tap(&mut f, &mut input, Btn::Menu);
    go_to(&mut f, &mut input, QuickRow::Network);
    tap(&mut f, &mut input, Btn::A);
    go_to(&mut f, &mut input, QuickRow::Syncthing);
    let shown = QuickRow::Syncthing.shown(&f.app().hidden_rows());
    assert_eq!(shown[..2], [QuickRow::Server, QuickRow::Syncthing]);
    shot(&mut f, &mut c, "syncthing-tools-1024x768");

    tap(&mut f, &mut input, Btn::A);
    assert!(matches!(f.app().phase(), Phase::Syncthing));
    assert!(!f.app().syncthing_on());
    let view = f.app().pair_view().expect("the screen has a view");
    assert_eq!(view.url, None);
    assert_eq!(
        view.lines,
        [
            (PairSlot::Scan, "Syncthing".to_string()),
            (PairSlot::Phone, "is off".to_string()),
        ]
    );
    shot(&mut f, &mut c, "syncthing-off-1024x768");

    tap(&mut f, &mut input, Btn::A);
    assert!(matches!(f.app().phase(), Phase::Syncthing));
    assert!(f.app().syncthing_on());
    f.app_mut().set_syncthing_running(true);
    let view = f.app().pair_view().expect("the screen has a view");
    assert_eq!(view.url.as_deref(), Some("http://192.168.1.42:8384"));
    assert_eq!(
        view.lines.last(),
        Some(&(PairSlot::Status, "Running".to_string()))
    );
    shot(&mut f, &mut c, "syncthing-on-1024x768");
    let room = pair_text_width(f.app().canvas());
    let widest = pair_face("255.255.255.255:8384", PairSlot::Code, room);
    assert!(widest.w as f32 <= room, "{} > {room}", widest.w);
}
