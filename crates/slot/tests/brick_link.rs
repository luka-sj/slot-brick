#![cfg(feature = "brick")]

mod common;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::app::{App, GameMenu, LinkRow, Phase};
use slot::ble::{BleWant, FakeBle, FakeBleRemote, Heard};
use slot::brick_bt::{power, read_firmware, FIRMWARE_LEN};
use slot::invite::{best_host, worth_a_look, Advert, Spot};
use slot::link_kind::LinkKind;
use slot::link_net::{Cancel, TcpLink};
use slot::link_radio::{HostAp, RadioJob, RadioJobs, RadioRole};
use slot::link_start::{LinkStarter, LinkStep};
use slot::wifi::brick::{link_env, reaches};
use slot_input::{Action, Btn};
use slot_store::{Core, Platform};
use tempfile::TempDir;

const BAIL: Duration = Duration::from_secs(5);

const FIVE: HostAp = HostAp {
    freq_mhz: 5180,
    bssid: [2, 0, 0, 0, 0, 5],
};

const TWO: HostAp = HostAp {
    freq_mhz: 2437,
    bssid: [2, 0, 0, 0, 0, 2],
};

static ROOT: Mutex<()> = Mutex::new(());

fn with_root<T>(root: &Path, f: impl FnOnce() -> T) -> T {
    let _held = ROOT.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SLOT_ROOT", root);
    let out = f();
    std::env::remove_var("SLOT_ROOT");
    out
}

#[test]
fn a_link_gets_the_bricks_frequencies_and_rfkill_script() {
    assert_eq!(
        link_env(Path::new("/mnt/SDCARD/Slot")),
        [
            ("AGS_LINK_FREQS", "2412 2437 2462".into()),
            (
                "AGS_RFKILL",
                "/mnt/SDCARD/Slot/System/brick_rfkill.sh".into()
            ),
        ]
    );
}

#[test]
fn the_link_script_runs_with_the_bricks_frequencies_and_rfkill_script() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir_all(d.path().join("System")).unwrap();
    let seen = d.path().join("seen.txt");
    fs::write(
        d.path().join("System/slotlink.sh"),
        format!(
            "printf '%s|%s|%s\\n' \"$*\" \"$AGS_LINK_FREQS\" \"$AGS_RFKILL\" > '{}'\n",
            seen.display()
        ),
    )
    .unwrap();
    with_root(d.path(), slot::link_radio::down);
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        format!(
            "link down|2412 2437 2462|{}\n",
            d.path().join("System/brick_rfkill.sh").display()
        )
    );
}

#[test]
fn only_2_4_ghz_is_reachable() {
    for freq in [2412, 2437, 2462, 2484] {
        assert!(reaches(freq), "{freq}");
    }
    for freq in [5180, 5240, 5745, 5825] {
        assert!(!reaches(freq), "{freq}");
    }
}

fn advert(session: u16, ap: HostAp) -> Advert {
    Advert {
        session,
        game_crc: 0xDEAD_BEEF,
        core: Core::Gpsp,
        bios_crc: 0,
        kind: LinkKind::Wireless,
        freq_mhz: ap.freq_mhz,
        bssid: ap.bssid,
        platform: Platform::Gba,
    }
}

#[test]
fn a_host_on_5_ghz_is_not_worth_a_look() {
    let none = HashSet::new();
    let playing = Spot::Playing {
        platform: Platform::Gba,
        crc: 0xDEAD_BEEF,
    };
    for spot in [Spot::Shelf, playing] {
        assert!(worth_a_look(&advert(1, TWO), &spot, &none, 0), "{spot:?}");
        assert!(!worth_a_look(&advert(1, FIVE), &spot, &none, 0), "{spot:?}");
    }
}

#[test]
fn a_weaker_host_on_2_4_ghz_beats_a_stronger_one_on_5_ghz() {
    let heard = |session, ap, rssi| Heard {
        advert: advert(session, ap),
        nickname: None,
        rssi,
        at: 1000,
    };
    let none = HashSet::new();
    let all = HashMap::from([(1, heard(1, FIVE, -30)), (2, heard(2, TWO, -70))]);
    let best = best_host(&all, |a| worth_a_look(a, &Spot::Shelf, &none, 0), 1000);
    assert_eq!(best.map(|h| h.advert.session), Some(2));
    let only_five = HashMap::from([(1, heard(1, FIVE, -30))]);
    let best = best_host(
        &only_five,
        |a| worth_a_look(a, &Spot::Shelf, &none, 0),
        1000,
    );
    assert_eq!(best, None);
}

struct NoRadio;

impl RadioJobs for NoRadio {
    fn ask(&mut self, _job: RadioJob) {}

    fn warmed(&self) -> bool {
        true
    }
}

type Roles = Arc<Mutex<Vec<RadioRole>>>;

fn until_cancelled(cancel: &Cancel) -> io::Result<TcpLink> {
    let deadline = Instant::now() + BAIL;
    while !cancel.is_cancelled() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(io::Error::new(io::ErrorKind::Interrupted, "from a test"))
}

fn playing() -> (App, TempDir, FakeBleRemote, Roles) {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    common::write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE");
    let mut app = common::boot(d.path());
    let (ble, remote) = FakeBle::new();
    app.set_ble(Box::new(ble));
    app.set_radio_jobs(Box::new(NoRadio));
    app.apply(Action::Insert);
    app.set_core(Core::Gpsp);
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    assert!(matches!(app.phase(), Phase::Playing { .. }), "never seated");
    let roles: Roles = Arc::new(Mutex::new(Vec::new()));
    let seen = roles.clone();
    app.set_link_spawn(Box::new(move |role, _port, held| {
        seen.lock().unwrap().push(role);
        LinkStarter::spawn_held_with(
            Box::new(|_, _| Ok(None)),
            Box::new(|| {}),
            role,
            0,
            Box::new(|_, cancel| until_cancelled(cancel)),
            held,
        )
    }));
    (app, d, remote, roles)
}

fn pump(app: &mut App, done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + BAIL;
    while !done(app) {
        if Instant::now() >= deadline {
            return false;
        }
        app.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

fn idle(app: &mut App, ms: u64) {
    let until = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < until {
        app.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn waiting(app: &App) -> bool {
    matches!(
        app.game_menu(),
        Some(GameMenu::Working {
            role: LinkRow::Join,
            step: LinkStep::Waiting,
            ..
        })
    )
}

#[test]
fn join_passes_over_a_5_ghz_host_and_joins_a_2_4_ghz_one() {
    let (mut app, d, ble, roles) = playing();
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::Right));
    app.apply(Action::GbaDown(Btn::A));
    assert_eq!(ble.wants().last(), Some(&BleWant::Listen));
    assert!(waiting(&app), "Join did not wait: {:?}", app.game_menu());
    ble.hear(common::heard_host(&d, "Emerald", 5, FIVE, -30));
    idle(&mut app, 200);
    assert!(
        waiting(&app),
        "a 5 GHz host moved the menu: {:?}",
        app.game_menu()
    );
    assert!(roles.lock().unwrap().is_empty(), "a 5 GHz host was joined");
    ble.hear(common::heard_host(&d, "Emerald", 2, TWO, -70));
    assert!(
        pump(&mut app, |_| !roles.lock().unwrap().is_empty()),
        "the 2.4 GHz host was never joined"
    );
    assert_eq!(*roles.lock().unwrap(), vec![RadioRole::Join(TWO)]);
    assert_eq!(app.join_target(), Some(TWO));
}

fn kid_on_shelf() -> (App, TempDir, FakeBleRemote) {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let state = slot_store::SlotState {
        clock_set: true,
        kid_mode: slot_store::KidMode::Shelves,
        ..slot_store::SlotState::default()
    };
    slot_store::write_slot_state(d.path(), &state).expect("write slot.state");
    let mut app = App::boot(d.path());
    let (ble, remote) = FakeBle::new();
    app.set_ble(Box::new(ble));
    app.set_radio_jobs(Box::new(NoRadio));
    idle(&mut app, 50);
    assert!(matches!(app.phase(), Phase::Shelf), "{:?}", app.phase());
    (app, d, remote)
}

#[test]
fn a_kid_sees_no_invite_from_a_5_ghz_host_and_one_from_2_4_ghz() {
    let (mut app, d, ble) = kid_on_shelf();
    ble.hear(common::heard_host(&d, "Emerald", 5, FIVE, -30));
    idle(&mut app, 300);
    assert!(app.invite_card().is_none(), "a 5 GHz host showed a card");
    ble.hear(common::heard_host(&d, "Emerald", 2, TWO, -70));
    assert!(
        pump(&mut app, |a| a.invite_card().is_some()),
        "the 2.4 GHz host never showed a card"
    );
    assert_eq!(app.invite_card().unwrap().heard.advert.session, 2);
}

#[test]
fn bluetooth_without_the_firmware_stops_at_the_file_check() {
    let d = tempfile::tempdir().unwrap();
    let firmware = d.path().join("BIOS/fw_xr829_bt.bin");
    let named = format!("{}: ", firmware.display());

    let missing = with_root(d.path(), || power(true)).unwrap_err();
    assert!(missing.starts_with(&named), "{missing}");
    assert_eq!(Err(missing), read_firmware(&firmware).map(|_| ()));

    fs::create_dir_all(firmware.parent().unwrap()).unwrap();
    fs::write(&firmware, [0u8; 1000]).unwrap();
    let short = with_root(d.path(), || power(true)).unwrap_err();
    assert_eq!(
        short,
        format!("{named}the Bluetooth firmware is 1000 bytes, not the {FIRMWARE_LEN} of TrimUI's fw_xr829_bt.bin")
    );

    fs::write(&firmware, vec![0u8; FIRMWARE_LEN]).unwrap();
    let wrong = with_root(d.path(), || power(true)).unwrap_err();
    assert!(
        wrong.starts_with(&format!(
            "{named}the Bluetooth firmware is not TrimUI's fw_xr829_bt.bin: sha256 "
        )),
        "{wrong}"
    );
    assert_eq!(Err(wrong), read_firmware(&firmware).map(|_| ()));
}
