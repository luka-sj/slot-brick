use std::path::{Path, PathBuf};
use std::time::Duration;

use slot::persist::{adopt_sav, flush, read_resume, read_sav, retire_stale_resume, write_sav};
use slot_store::{Core, Platform, StateRing};

const RAM: usize = 0x8000;
const STAMP: &str = "2026-12-25_12-00-00";

fn file(root: &Path, name: &str) -> PathBuf {
    let path = root.join("Saves").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

fn mgba_clock(latched: [u32; 5], unix: u64) -> Vec<u8> {
    let mut out: Vec<u8> = latched
        .iter()
        .chain(latched.iter())
        .flat_map(|r| r.to_le_bytes())
        .collect();
    out.extend_from_slice(&unix.to_le_bytes());
    out
}

fn with_clock(ram: u8, clock: &[u8]) -> Vec<u8> {
    let mut sav = vec![ram; RAM];
    sav.extend_from_slice(clock);
    sav
}

fn retire(root: &Path, core: Core) -> Option<PathBuf> {
    retire_stale_resume(root, Platform::Gba, core, "Emerald", STAMP).unwrap()
}

#[test]
fn a_save_is_written_as_retroarchs_srm_and_rtc() {
    let d = tempfile::tempdir().unwrap();
    let sav = with_clock(7, &mgba_clock([5, 4, 3, 2, 0], 1_800_000_000));
    assert!(write_sav(d.path(), Platform::Gbc, "Crystal", &sav).unwrap());
    let base = 1_800_000_000u64 - (5 + 240 + 10_800 + 2 * 86_400);
    assert_eq!(
        std::fs::read(file(d.path(), "GBC/Crystal.srm")).unwrap(),
        vec![7; RAM]
    );
    assert_eq!(
        std::fs::read(file(d.path(), "GBC/Crystal.rtc")).unwrap(),
        base.to_le_bytes()
    );
    assert!(!file(d.path(), "GBC/Crystal.sav").exists());
    let back = read_sav(d.path(), Platform::Gbc, "Crystal").unwrap();
    assert_eq!(back, Some(with_clock(7, &base.to_le_bytes())));
}

#[test]
fn a_clock_that_only_ran_on_is_not_written_again() {
    let d = tempfile::tempdir().unwrap();
    let at = |secs: u32| {
        with_clock(
            7,
            &mgba_clock([secs, 0, 0, 2, 0], 1_800_000_000 + u64::from(secs)),
        )
    };
    assert!(write_sav(d.path(), Platform::Gbc, "Crystal", &at(0)).unwrap());
    assert!(!write_sav(d.path(), Platform::Gbc, "Crystal", &at(40)).unwrap());
}

#[test]
fn armgbas_clock_keeps_its_start() {
    let d = tempfile::tempdir().unwrap();
    let mut clock = vec![0; 80];
    clock[..8].copy_from_slice(&1_795_868_664u64.to_le_bytes());
    clock[8..12].copy_from_slice(b"aGBm");
    write_sav(d.path(), Platform::Gbc, "Silver", &with_clock(1, &clock)).unwrap();
    assert_eq!(
        std::fs::read(file(d.path(), "GBC/Silver.rtc")).unwrap(),
        1_795_868_664u64.to_le_bytes()
    );
}

#[test]
fn an_old_sav_moves_to_srm_and_every_replaced_file_is_kept() {
    let d = tempfile::tempdir().unwrap();
    let sav = with_clock(2, &mgba_clock([0; 5], 1_800_000_000));
    std::fs::write(file(d.path(), "GBC/Crystal.sav"), &sav).unwrap();
    std::fs::write(file(d.path(), "GBC/Crystal.srm"), vec![1; RAM]).unwrap();
    let before = std::fs::metadata(file(d.path(), "GBC/Crystal.sav"))
        .unwrap()
        .modified()
        .unwrap();
    adopt_sav(d.path(), Platform::Gbc, "Crystal").unwrap();
    adopt_sav(d.path(), Platform::Gbc, "Crystal").unwrap();
    let read = |name: &str| std::fs::read(file(d.path(), name)).unwrap();
    assert_eq!(read("GBC/Crystal.srm"), vec![2; RAM]);
    assert_eq!(read("GBC/Crystal.rtc"), 1_800_000_000u64.to_le_bytes());
    assert_eq!(read("GBC/Crystal.srm.old"), vec![1; RAM]);
    assert_eq!(read("GBC/Crystal.sav.old"), sav);
    assert!(!file(d.path(), "GBC/Crystal.sav").exists());
    let after = std::fs::metadata(file(d.path(), "GBC/Crystal.srm"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(after, before);
}

#[test]
fn an_unreadable_sav_is_left_where_it_is() {
    let d = tempfile::tempdir().unwrap();
    let broken = b"#RZIPv\x01#\0\0\0\0";
    std::fs::write(file(d.path(), "GBA/Emerald.sav"), broken).unwrap();
    assert!(adopt_sav(d.path(), Platform::Gba, "Emerald").is_err());
    assert_eq!(
        std::fs::read(file(d.path(), "GBA/Emerald.sav")).unwrap(),
        broken
    );
    assert!(!file(d.path(), "GBA/Emerald.srm").exists());
}

#[test]
fn a_resume_is_kept_while_its_save_is_unchanged() {
    let d = tempfile::tempdir().unwrap();
    flush(
        d.path(),
        Platform::Gba,
        Core::Mgba,
        "Emerald",
        Some(b"state"),
        Some(b"one"),
    )
    .unwrap();
    assert_eq!(retire(d.path(), Core::Mgba), None);
    assert!(read_resume(d.path(), Platform::Gba, Core::Mgba, "Emerald")
        .unwrap()
        .is_some());
}

#[test]
fn a_save_synced_from_elsewhere_sets_the_resume_aside_even_when_it_looks_older() {
    let d = tempfile::tempdir().unwrap();
    flush(
        d.path(),
        Platform::Gba,
        Core::Mgba,
        "Emerald",
        Some(b"state"),
        Some(b"one"),
    )
    .unwrap();
    let srm = file(d.path(), "GBA/Emerald.srm");
    std::fs::write(&srm, b"two").unwrap();
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    std::fs::File::options()
        .write(true)
        .open(&srm)
        .unwrap()
        .set_modified(ring.resume_modified().unwrap() - Duration::from_secs(86_400))
        .unwrap();
    let to = retire(d.path(), Core::Mgba).expect("the old resume was kept");
    assert_eq!(std::fs::read(to).unwrap(), b"state");
    assert_eq!(ring.read_resume().unwrap(), None);
    assert_eq!(ring.read_resume_mark().unwrap(), None);
    assert_eq!(std::fs::read(srm).unwrap(), b"two");
}

#[test]
fn a_clock_change_alone_keeps_the_resume() {
    let d = tempfile::tempdir().unwrap();
    let sav = with_clock(7, &mgba_clock([0; 5], 1_800_000_000));
    flush(
        d.path(),
        Platform::Gbc,
        Core::Mgba,
        "Crystal",
        Some(b"state"),
        Some(&sav),
    )
    .unwrap();
    std::fs::write(file(d.path(), "GBC/Crystal.rtc"), 5u64.to_le_bytes()).unwrap();
    let kept = retire_stale_resume(d.path(), Platform::Gbc, Core::Mgba, "Crystal", STAMP).unwrap();
    assert_eq!(kept, None);
}

#[test]
fn a_resume_from_before_the_marks_goes_by_the_file_times() {
    let d = tempfile::tempdir().unwrap();
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    ring.write_resume(b"state").unwrap();
    let srm = file(d.path(), "GBA/Emerald.srm");
    std::fs::write(&srm, b"one").unwrap();
    let set = |secs: u64| {
        std::fs::File::options()
            .write(true)
            .open(&srm)
            .unwrap()
            .set_modified(ring.resume_modified().unwrap() + Duration::from_secs(secs))
            .unwrap()
    };
    set(1);
    assert_eq!(retire(d.path(), Core::Mgba), None);
    set(3600);
    assert!(retire(d.path(), Core::Mgba).is_some());
}
