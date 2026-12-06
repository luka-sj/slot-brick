#![cfg(feature = "brick")]

use std::time::Duration;

use slot::brick::wait_for_file;
use slot_gfx::Canvas;

#[test]
fn the_brick_panel_lays_out_on_an_800_by_600_canvas() {
    let canvas = Canvas::of((1024, 768));
    assert_eq!((canvas.w, canvas.h), (800.0, 600.0));
}

#[test]
fn a_ready_file_already_there_needs_no_wait() {
    let d = tempfile::tempdir().unwrap();
    let ready = d.path().join("gpu-ready");
    std::fs::write(&ready, b"").unwrap();
    let waited = wait_for_file(&ready, Duration::from_secs(1)).expect("ready");
    assert!(waited < Duration::from_millis(50), "{waited:?}");
}

#[test]
fn a_ready_file_that_never_comes_gives_up_at_the_limit() {
    let d = tempfile::tempdir().unwrap();
    let missing = d.path().join("gpu-ready");
    assert_eq!(wait_for_file(&missing, Duration::from_millis(30)), None);
}

#[test]
fn a_ready_file_that_comes_late_is_seen() {
    let d = tempfile::tempdir().unwrap();
    let ready = d.path().join("gpu-ready");
    let late = ready.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        std::fs::write(late, b"").unwrap();
    });
    let waited = wait_for_file(&ready, Duration::from_secs(2)).expect("ready");
    writer.join().unwrap();
    assert!(waited >= Duration::from_millis(30), "{waited:?}");
}
