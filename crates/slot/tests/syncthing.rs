#![cfg(feature = "syncthing")]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{app_playing_in, boot, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_ui::{PairSlot, QuickRow};
use tempfile::TempDir;

fn card(script: bool, switch: Option<&str>) -> TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    if script {
        std::fs::create_dir_all(d.path().join("System/syncthing")).unwrap();
        std::fs::write(d.path().join(slot::syncthing::START), "exit 0\n").unwrap();
    }
    if let Some(text) = switch {
        std::fs::write(switch_file(d.path()), text).unwrap();
    }
    d
}

fn card_with_syncthing_on() -> TempDir {
    card(true, Some("on\n"))
}

fn switch_file(root: &Path) -> std::path::PathBuf {
    root.join("Config/syncthing.txt")
}

fn step_until_shelf(a: &mut App) {
    for _ in 0..600 {
        if matches!(a.phase(), Phase::Shelf) {
            return;
        }
        a.update(1.0 / 60.0);
    }
    panic!("never got back to the shelf: {:?}", a.phase());
}

#[test]
fn syncthing_runs_on_the_shelf_and_its_menus() {
    let d = card_with_syncthing_on();
    let mut a = boot(d.path());
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(a.syncthing_on());
    assert!(a.syncthing_wanted());
    a.apply(Action::QuickMenu);
    assert!(matches!(a.phase(), Phase::QuickMenu { .. }));
    assert!(a.syncthing_wanted());
}

#[test]
fn syncthing_stops_from_insert_until_the_cart_is_back_out() {
    let d = card_with_syncthing_on();
    let mut a = boot(d.path());
    a.apply_at(Action::GbaDown(Btn::A), 0);
    a.apply_at(Action::GbaUp(Btn::A), 120);
    assert!(
        matches!(a.phase(), Phase::Inserting { .. }),
        "{:?}",
        a.phase()
    );
    assert!(!a.syncthing_wanted());

    let mut a = app_playing_in(d.path(), "Emerald");
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert!(!a.syncthing_wanted());
    a.apply(Action::Eject);
    assert!(
        matches!(a.phase(), Phase::Ejecting { .. }),
        "{:?}",
        a.phase()
    );
    assert!(!a.syncthing_wanted());
    step_until_shelf(&mut a);
    assert!(a.syncthing_wanted());
}

#[test]
fn syncthing_stops_while_the_handheld_dozes() {
    let d = card_with_syncthing_on();
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::PowerTap);
    assert!(matches!(a.phase(), Phase::Doze { .. }), "{:?}", a.phase());
    assert!(!a.syncthing_wanted());
}

#[test]
fn syncthing_stays_off_until_the_switch_is_on() {
    let d = card(true, Some("off\n"));
    let a = boot(d.path());
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(!a.syncthing_on());
    assert!(!a.syncthing_wanted());

    let d = card(true, None);
    let a = boot(d.path());
    assert!(!a.syncthing_on());
    assert!(!a.syncthing_wanted());
}

#[test]
fn syncthing_is_not_wanted_without_the_script_even_when_on() {
    let d = card(false, Some("on\n"));
    let a = boot(d.path());
    assert!(a.syncthing_on());
    assert!(!a.syncthing_wanted());
}

#[test]
fn the_switch_is_kept_on_the_card() {
    let d = card(true, None);
    let mut a = boot(d.path());
    a.set_syncthing_on(true);
    assert!(a.syncthing_wanted());
    assert_eq!(
        std::fs::read_to_string(switch_file(d.path())).unwrap(),
        "on\n"
    );
    assert!(boot(d.path()).syncthing_wanted());

    a.set_syncthing_on(false);
    assert!(!a.syncthing_wanted());
    assert_eq!(
        std::fs::read_to_string(switch_file(d.path())).unwrap(),
        "off\n"
    );
    assert!(!boot(d.path()).syncthing_on());
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_session_runs_the_script_while_it_is_wanted_and_ends_it() {
    let d = card_with_syncthing_on();
    let root = d.path();
    let pid_file = root.join("pid");
    std::fs::write(
        root.join(slot::syncthing::START),
        format!(
            "echo $$ > '{}'\ntrap 'exit 0' TERM\nwhile :; do sleep 0.05; done\n",
            pid_file.display()
        ),
    )
    .unwrap();
    let mut s = Session::boot(root.to_path_buf());
    assert!(!s.app().syncthing_running());
    s.update(1.0 / 60.0);
    assert!(s.app().syncthing_running());
    wait_until("it never started", || {
        std::fs::read_to_string(&pid_file).is_ok_and(|t| t.ends_with('\n'))
    });
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    let proc_dir = Path::new("/proc").join(pid.trim());
    assert!(proc_dir.exists());

    s.app_mut().set_syncthing_on(false);
    s.update(1.0 / 60.0);
    assert!(!s.app().syncthing_running(), "it reports the stop at once");
    wait_until("it never ended", || {
        s.update(1.0 / 60.0);
        !proc_dir.exists()
    });

    std::fs::remove_file(&pid_file).unwrap();
    s.app_mut().set_syncthing_on(true);
    s.update(1.0 / 60.0);
    assert!(
        s.app().syncthing_running(),
        "it starts again when turned on"
    );
    wait_until("it never started again", || {
        std::fs::read_to_string(&pid_file).is_ok_and(|t| t.ends_with('\n'))
    });
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    let proc_dir = Path::new("/proc").join(pid.trim());
    s.end_syncthing();
    assert!(!proc_dir.exists(), "slot quitting ends it");
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App) {
    for _ in 0..4 {
        let t = a.now();
        a.tick_ms(t + 1_000);
    }
}

fn to_tools_row(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    for _ in 0..12 {
        if a.quick_menu() == Some(QuickRow::Network) {
            break;
        }
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    for _ in 0..6 {
        if a.quick_menu() == Some(row) {
            break;
        }
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(row), "{:?}", a.hidden_rows());
}

fn open_screen(a: &mut App) {
    to_tools_row(a, QuickRow::Syncthing);
    press(a, Btn::A);
    assert!(matches!(a.phase(), Phase::Syncthing), "{:?}", a.phase());
}

fn lines(slots: &[(PairSlot, &str)]) -> Vec<(PairSlot, String)> {
    slots.iter().map(|(s, t)| (*s, t.to_string())).collect()
}

#[test]
fn syncthing_follows_gamebit_on_the_tools_page() {
    assert_eq!(QuickRow::NETWORK[1], QuickRow::Syncthing);
    assert_eq!(QuickRow::Syncthing.label(), "Syncthing");
    assert_eq!(QuickRow::Syncthing.parent(), Some(QuickRow::Network));
    assert!(QuickRow::Syncthing.opens());
    assert!(QuickRow::Syncthing.centred());
    assert_eq!(
        QuickRow::ALL[QuickRow::Syncthing.index()],
        QuickRow::Syncthing
    );
}

#[test]
fn tools_has_no_syncthing_row_without_the_script() {
    let d = card(false, Some("on\n"));
    let a = boot(d.path());
    assert!(a.hidden_rows().contains(&QuickRow::Syncthing));

    let d = card(true, None);
    let a = boot(d.path());
    assert!(!a.hidden_rows().contains(&QuickRow::Syncthing));
}

#[test]
fn the_syncthing_row_waits_for_wifi() {
    let d = card_with_syncthing_on();
    let mut a = boot(d.path());
    to_tools_row(&mut a, QuickRow::Syncthing);
    press(&mut a, Btn::A);
    assert!(a.update_text().is_some(), "no network notice");
    assert_eq!(a.quick_menu(), Some(QuickRow::Syncthing));
}

#[test]
fn the_syncthing_screen_shows_the_web_page_and_goes_back_to_its_row() {
    let d = card_with_syncthing_on();
    let mut a = boot(d.path());
    common::connect(&mut a);
    open_screen(&mut a);
    assert!(
        a.syncthing_wanted(),
        "it keeps running behind its own screen"
    );
    let view = a.pair_view().expect("the screen has a view");
    assert_eq!(view.url.as_deref(), Some("http://192.168.1.42:8384"));
    assert_eq!(
        view.lines,
        lines(&[
            (PairSlot::Scan, "Scan with"),
            (PairSlot::Phone, "Your phone"),
            (PairSlot::Enter, "Or go to"),
            (PairSlot::Code, "192.168.1.42:8384"),
            (PairSlot::Status, "Not running"),
        ])
    );
    a.set_syncthing_running(true);
    let view = a.pair_view().unwrap();
    assert_eq!(
        view.lines.last(),
        Some(&(PairSlot::Status, "Running".to_string()))
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Syncthing));
    assert!(a.pair_view().is_none());

    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Syncthing), "{:?}", a.phase());
    a.apply(Action::QuickMenu);
    assert_eq!(a.quick_menu(), Some(QuickRow::Syncthing));
    assert!(a.syncthing_on(), "leaving the screen keeps the switch");
}

#[test]
fn losing_wifi_on_the_syncthing_screen_goes_back_to_its_row() {
    let d = card_with_syncthing_on();
    let mut a = boot(d.path());
    common::connect(&mut a);
    open_screen(&mut a);
    a.wifi_send(slot::wifi::Cmd::Disconnect);
    settle(&mut a);
    assert!(!a.wifi_up());
    assert_eq!(a.quick_menu(), Some(QuickRow::Syncthing));
    assert!(a.update_text().is_some(), "no network notice");
}

#[test]
fn a_on_the_syncthing_screen_turns_it_on_and_off_and_the_card_keeps_it() {
    let d = card(true, None);
    let mut a = boot(d.path());
    common::connect(&mut a);
    open_screen(&mut a);
    let off = a.pair_view().expect("the screen has a view");
    assert_eq!(off.url, None);
    assert_eq!(
        off.lines,
        lines(&[(PairSlot::Scan, "Syncthing"), (PairSlot::Phone, "is off")])
    );

    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Syncthing), "{:?}", a.phase());
    assert!(a.syncthing_on());
    assert!(a.syncthing_wanted());
    assert_eq!(
        std::fs::read_to_string(switch_file(d.path())).unwrap(),
        "on\n"
    );
    assert_eq!(
        a.pair_view().and_then(|v| v.url).as_deref(),
        Some("http://192.168.1.42:8384")
    );
    assert!(boot(d.path()).syncthing_on(), "a fresh boot comes up on");

    press(&mut a, Btn::A);
    assert!(!a.syncthing_on());
    assert!(!a.syncthing_wanted());
    assert_eq!(
        std::fs::read_to_string(switch_file(d.path())).unwrap(),
        "off\n"
    );
    assert_eq!(a.pair_view(), Some(off));
    assert!(!boot(d.path()).syncthing_on());
}
