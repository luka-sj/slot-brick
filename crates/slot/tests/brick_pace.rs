#![cfg(feature = "brick")]

use std::fs;
use std::path::Path;
use std::time::Duration;

use slot::brick::cpu::{release_stale_in, GameClock};
use slot::brick::refreshes;

const FRAME: Duration = Duration::from_micros(16_667);

fn us(n: u64) -> Duration {
    Duration::from_micros(n)
}

#[test]
fn a_present_on_time_counts_one_refresh() {
    assert_eq!(refreshes(us(16_600), FRAME, 3), 1);
    assert_eq!(refreshes(us(17_900), FRAME, 3), 1);
    assert_eq!(refreshes(us(24_000), FRAME, 3), 1);
}

#[test]
fn a_late_present_counts_the_refreshes_it_missed() {
    assert_eq!(refreshes(us(26_000), FRAME, 3), 2);
    assert_eq!(refreshes(us(33_300), FRAME, 3), 2);
    assert_eq!(refreshes(us(50_200), FRAME, 3), 3);
}

#[test]
fn a_long_gap_or_an_early_present_counts_one() {
    assert_eq!(refreshes(us(70_000), FRAME, 3), 1);
    assert_eq!(refreshes(Duration::from_secs(2), FRAME, 3), 1);
    assert_eq!(refreshes(us(5_000), FRAME, 3), 1);
    assert_eq!(refreshes(Duration::ZERO, FRAME, 3), 1);
}

fn policy(min: &str, max: &str, floor: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("scaling_min_freq"), format!("{min}\n")).unwrap();
    fs::write(d.path().join("scaling_max_freq"), format!("{max}\n")).unwrap();
    fs::write(d.path().join("cpuinfo_min_freq"), format!("{floor}\n")).unwrap();
    d
}

fn min(dir: &Path) -> String {
    fs::read_to_string(dir.join("scaling_min_freq"))
        .unwrap()
        .trim()
        .to_string()
}

#[test]
fn a_game_holds_the_cpu_at_full_speed_and_gives_it_back() {
    let d = policy("408000", "2000000", "408000");
    let clock = GameClock::hold_in(d.path());
    assert_eq!(min(d.path()), "2000000");
    drop(clock);
    assert_eq!(min(d.path()), "408000");
}

#[test]
fn a_game_gives_back_whatever_minimum_it_found() {
    let d = policy("816000", "1800000", "408000");
    let clock = GameClock::hold_in(d.path());
    assert_eq!(min(d.path()), "1800000");
    drop(clock);
    assert_eq!(min(d.path()), "816000");
}

#[test]
fn no_cpu_policy_is_left_alone() {
    let d = tempfile::tempdir().unwrap();
    drop(GameClock::hold_in(d.path()));
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn a_minimum_left_raised_is_put_back_at_start() {
    let d = policy("2000000", "2000000", "408000");
    release_stale_in(d.path());
    assert_eq!(min(d.path()), "408000");
}

#[test]
fn the_stock_minimum_is_not_rewritten_at_start() {
    let d = policy("408000", "2000000", "408000");
    release_stale_in(d.path());
    assert_eq!(
        fs::read_to_string(d.path().join("scaling_min_freq")).unwrap(),
        "408000\n"
    );
}
