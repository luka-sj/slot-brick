#![cfg(feature = "brick")]
#![cfg(any(target_os = "macos", target_os = "linux"))]

mod common;

use std::io;
use std::time::{Duration, Instant};

use slot::app::{App, GameMenu, Phase};
use slot::ble::{Ble, BleWant, FakeBle, FakeBleRemote, Heard};
use slot::brick::link::FailFace;
use slot::link_kind::LinkKind;
use slot::link_net::{Cancel, TcpLink};
use slot::link_radio::{HostAp, RadioJob, RadioJobs};
use slot::link_screen::{LinkSprites, Sprite};
use slot::link_start::{LinkFail, LinkStarter};
use slot_gfx::{Compositor, Draw, HeadlessSurface, TexId, SRC_H, SRC_W};
use slot_input::{Action, Btn};
use slot_store::Core;
use slot_ui::{footer_ink, link_art, link_button_legends, CartFace};
use tempfile::TempDir;

const PANEL: (u32, u32) = (1024, 768);
const DT: f32 = 1.0 / 60.0;
const BAIL: Duration = Duration::from_secs(5);
const FIVE: HostAp = HostAp {
    freq_mhz: 5180,
    bssid: [2, 0, 0, 0, 0, 5],
};
const TEXT_Y: f32 = 44.0;
const LONGEST: &str = "WWWWWWWWWWWWWWWWWWWWWWWWWWWWW";

struct NoRadio;

impl RadioJobs for NoRadio {
    fn ask(&mut self, _job: RadioJob) {}

    fn warmed(&self) -> bool {
        true
    }
}

struct NoFirmware;

impl Ble for NoFirmware {
    fn set(&mut self, _want: BleWant) {}

    fn heard(&mut self) -> Vec<Heard> {
        Vec::new()
    }

    fn firmware(&self) -> Result<(), String> {
        Err("BIOS/fw_xr829_bt.bin: No such file or directory (os error 2)".into())
    }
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

fn upload(c: &mut Compositor, f: &CartFace) -> Sprite {
    Sprite {
        tex: c.create_texture(f.w, f.h, &f.rgba),
        w: f.w,
        h: f.h,
    }
}

fn playing(c: &mut Compositor, kind: LinkKind) -> (App, TempDir, FakeBleRemote) {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    match kind {
        LinkKind::Cable => common::write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE"),
        LinkKind::Wireless => common::write_retail_header(&d, "Emerald", "POKEMON EMER", "BPEE"),
    }
    let mut app = common::boot(d.path());
    app.set_panel(PANEL);
    let (ble, remote) = FakeBle::new();
    app.set_ble(Box::new(ble));
    app.set_radio_jobs(Box::new(NoRadio));
    app.apply(Action::Insert);
    app.set_core(Core::Gpsp);
    app.on_core_ready();
    app.set_game_ready(true);
    for _ in 0..120 {
        app.update(DT);
    }
    assert!(matches!(app.phase(), Phase::Playing { .. }), "never seated");
    app.set_link_spawn(Box::new(|role, _port, held| {
        LinkStarter::spawn_held_with(
            Box::new(|_, _| Ok(None)),
            Box::new(|| {}),
            role,
            0,
            Box::new(|_, cancel| until_cancelled(cancel)),
            held,
        )
    }));
    let art = link_art();
    app.set_link_sprites(LinkSprites {
        port: upload(c, &art.port),
        plug_host: upload(c, &art.plug_host),
        plug_join: upload(c, &art.plug_join),
        adapter: upload(c, &art.adapter),
        arcs_right: art.arcs_right.each_ref().map(|f| upload(c, f)),
        arcs_left: art.arcs_left.each_ref().map(|f| upload(c, f)),
        clicks: upload(c, &art.clicks),
        arrow_left: upload(c, &art.arrow_left),
        arrow_right: upload(c, &art.arrow_right),
    });
    let legends = link_button_legends(footer_ink(false))
        .into_iter()
        .map(|f| (c.create_texture(f.w, f.h, &f.rgba), f.w))
        .collect();
    app.set_link_legend_faces(legends);
    (app, d, remote)
}

fn until_cancelled(cancel: &Cancel) -> io::Result<TcpLink> {
    let deadline = Instant::now() + BAIL;
    while !cancel.is_cancelled() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(io::Error::new(io::ErrorKind::Interrupted, "from a test"))
}

fn pump(app: &mut App, done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + BAIL;
    while !done(app) {
        if Instant::now() >= deadline {
            return false;
        }
        app.update(DT);
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

fn failed(app: &App) -> Option<LinkFail> {
    match app.game_menu() {
        Some(GameMenu::Failed { fail, .. }) => Some(fail),
        _ => None,
    }
}

struct Frame {
    px: Vec<u8>,
    text: (f32, f32, f32, f32),
    art_top: f32,
    legend_top: f32,
}

fn shot(app: &mut App, c: &mut Compositor, faces: &mut FailFace, name: &str) -> Frame {
    for _ in 0..60 {
        app.update(DT);
    }
    faces.sync(app, c);
    c.fit(PANEL);
    c.set_picture(app.picture_rect());
    c.set_game_source_rect(app.source_rect());
    c.set_game_layout(app.game_layout());
    c.set_placeholder_bezel(app.placeholder_bezel());
    c.set_screen_power(app.screen_power());
    c.set_screen_footer(app.screen_footer());
    c.begin_frame();
    c.upload_game(&[0x60, 0x90, 0x30, 0xff].repeat((SRC_W * SRC_H) as usize));
    let mut draws: Vec<Draw> = Vec::new();
    app.draw(&mut draws);
    c.draw_list(&draws);
    let px = c.read_window(PANEL);
    write_png(name, PANEL.0, PANEL.1, &px);
    let rect = |d: &Draw| match *d {
        Draw::Tex {
            x, y, w, h, tex, ..
        }
        | Draw::Turned {
            x, y, w, h, tex, ..
        } => Some((tex, (x, y, w, h))),
        _ => None,
    };
    let rects: Vec<(TexId, (f32, f32, f32, f32))> = draws.iter().filter_map(rect).collect();
    assert!(app.brick_link_lines().is_some(), "{name}: no Brick failure");
    let (face, text) = *rects
        .iter()
        .find(|(_, r)| r.1 == TEXT_Y)
        .expect("nothing drawn where the link screen writes");
    let art_top = rects
        .iter()
        .filter(|(t, _)| *t != face)
        .map(|(_, r)| r.1)
        .filter(|y| *y > text.1)
        .fold(f32::INFINITY, f32::min);
    let legend_top = app.canvas().h - slot_ui::MOUTH_H;
    Frame {
        px,
        text,
        art_top,
        legend_top,
    }
}

fn fits(frame: &Frame, canvas_w: f32, name: &str) {
    let (x, y, w, h) = frame.text;
    assert!(
        x >= 0.0 && x + w <= canvas_w,
        "{name}: the message runs off the side: x {x}, w {w}"
    );
    assert!(
        y + h <= frame.art_top,
        "{name}: the message ({y} to {}) runs into the art at {}",
        y + h,
        frame.art_top
    );
    assert!(
        y + h <= frame.legend_top,
        "{name}: the message runs into the legend"
    );
    let inked = frame
        .px
        .chunks_exact(4)
        .filter(|p| p[0] > 0xe0 && p[1] > 0xe0 && p[2] > 0xe0)
        .count();
    assert!(inked > 500, "{name}: barely any text on screen ({inked})");
}

fn five_ghz(kind: LinkKind, nickname: &str, name: &str) {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let (mut app, d, ble) = playing(&mut c, kind);
    assert_eq!(app.link_mode("Emerald").0, kind);
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::Right));
    app.apply(Action::GbaDown(Btn::A));
    let mut host = common::heard_host(&d, "Emerald", 5, FIVE, -30);
    host.nickname = Some(nickname.to_string());
    ble.hear(host);
    assert!(
        pump(&mut app, |a| failed(a).is_some()),
        "{name}: no failure"
    );
    assert_eq!(failed(&app), Some(LinkFail::FiveGhz));
    let frame = shot(&mut app, &mut c, &mut FailFace::default(), name);
    fits(&frame, app.canvas().w, name);
}

#[test]
fn the_5_ghz_message_fits_above_the_cable() {
    five_ghz(LinkKind::Cable, "Dad", "brick-link-5ghz-cable-1024x768");
}

#[test]
fn the_5_ghz_message_fits_above_the_adapter() {
    five_ghz(
        LinkKind::Wireless,
        "Dad",
        "brick-link-5ghz-wireless-1024x768",
    );
}

#[test]
fn the_5_ghz_message_fits_with_the_longest_nickname() {
    five_ghz(LinkKind::Cable, LONGEST, "brick-link-5ghz-longest-1024x768");
}

#[test]
fn the_firmware_message_fits_above_the_cable_and_the_adapter() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    for (kind, name) in [
        (LinkKind::Cable, "brick-link-firmware-cable-1024x768"),
        (LinkKind::Wireless, "brick-link-firmware-wireless-1024x768"),
    ] {
        let (mut app, _d, _ble) = playing(&mut c, kind);
        assert_eq!(app.link_mode("Emerald").0, kind);
        app.set_ble(Box::new(NoFirmware));
        app.apply(Action::GameMenu);
        app.apply(Action::GbaDown(Btn::A));
        assert_eq!(failed(&app), Some(LinkFail::Firmware));
        let frame = shot(&mut app, &mut c, &mut FailFace::default(), name);
        fits(&frame, app.canvas().w, name);
    }
}
