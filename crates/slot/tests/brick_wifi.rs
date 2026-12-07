#![cfg(feature = "brick")]

mod common;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::App;
use slot::wifi::brick::{command, parse_signal_poll};
use slot::wifi::{Fake, Wifi};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::QuickRow;

fn mapped(program: &str, args: &[&str]) -> (String, Vec<String>) {
    command(Path::new("/mnt/SDCARD/Slot"), program, args)
}

#[test]
fn udhcpc_runs_from_busybox_with_the_brick_event_script() {
    let (program, args) = mapped(
        "/sbin/udhcpc",
        &[
            "-i",
            "wlan0",
            "-S",
            "-t",
            "5",
            "-T",
            "7",
            "-b",
            "-p",
            "/run/udhcpc.wlan0.pid",
        ],
    );
    assert_eq!(program, "/bin/busybox");
    assert_eq!(
        args,
        [
            "udhcpc",
            "-i",
            "wlan0",
            "-S",
            "-t",
            "5",
            "-T",
            "7",
            "-b",
            "-p",
            "/run/udhcpc.wlan0.pid",
            "-s",
            "/mnt/SDCARD/Slot/System/brick_udhcpc.sh",
        ]
    );
}

#[test]
fn ip_runs_from_busybox() {
    let (program, args) = mapped("/sbin/ip", &["addr", "flush", "dev", "wlan0"]);
    assert_eq!(program, "/bin/busybox");
    assert_eq!(args, ["ip", "addr", "flush", "dev", "wlan0"]);
}

#[test]
fn wpa_cli_sh_and_kill_pass_through() {
    let cli = ["-p", "/var/run/wpa_supplicant", "-i", "wlan0", "status"];
    assert_eq!(
        mapped("/usr/sbin/wpa_cli", &cli),
        (
            "/usr/sbin/wpa_cli".to_string(),
            cli.map(String::from).to_vec()
        )
    );
    let script = ["/mnt/SDCARD/Slot/System/slotlink.sh", "wifi", "stop"];
    assert_eq!(
        mapped("/bin/sh", &script),
        ("/bin/sh".to_string(), script.map(String::from).to_vec())
    );
    assert_eq!(
        mapped("kill", &["-USR1", "412"]),
        (
            "kill".to_string(),
            vec!["-USR1".to_string(), "412".to_string()]
        )
    );
}

#[test]
fn signal_poll_gives_the_rssi() {
    let text = "RSSI=-33\nLINKSPEED=65\nNOISE=9999\nFREQUENCY=2442\n";
    assert_eq!(parse_signal_poll(text), Some(-33));
}

#[test]
fn signal_poll_without_an_rssi_gives_nothing() {
    assert_eq!(parse_signal_poll("FAIL\n"), None);
    assert_eq!(parse_signal_poll(""), None);
    assert_eq!(parse_signal_poll("RSSI=\n"), None);
}

#[test]
fn the_brick_shows_check_for_updates() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = App::boot(d.path());
    let hidden = a.hidden_rows();
    assert!(
        !hidden.contains(&QuickRow::CheckUpdates),
        "Check for Updates is hidden"
    );
    assert!(!hidden.contains(&QuickRow::Wifi), "Wi-Fi is hidden");
    assert!(!hidden.contains(&QuickRow::Network), "Network is hidden");
}

fn settle(a: &mut App) {
    for _ in 0..4 {
        let t = a.now();
        a.tick_ms(t + 1_000);
    }
}

#[test]
fn the_brick_clock_screen_has_no_network_time() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            network_time: false,
            ..SlotState::default()
        },
    )
    .unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_wifi(Wifi::inline(Box::new(Fake::joined())));
    settle(&mut a);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::System.position(&a.hidden_rows()) {
        a.apply(Action::GbaDown(Btn::Down));
    }
    a.apply(Action::GbaDown(Btn::A));
    for _ in 0..QuickRow::DateTime.position(&a.hidden_rows()) {
        a.apply(Action::GbaDown(Btn::Down));
    }
    a.apply(Action::GbaDown(Btn::A));
    let picker = a.picker().expect("the clock screen did not open");
    assert_eq!(picker.network_time(), None);
}
