#![cfg(feature = "syncthing")]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{app_playing_in, boot, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::session::Session;
use slot_input::{Action, Btn};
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
