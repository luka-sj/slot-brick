#![cfg(feature = "brick")]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use slot::update::brick::{settle, tidy, PENDING, UPDATE};
use slot::update::{
    check_with, install_with, parse_release, stage, Device, Kind, Release, Running, UpdateEvent,
    UpdateFail, LATEST, REQUIRED,
};

const DIGEST: &str = "e78b2771abbc41a07774fe870e08d3d870c1a06c6db42a1d799626190156aba5";
const TOP: &str = "slot-v1.16.0.1/System/";
const UNRELATED: [&str; 3] = ["bootlogo.bmp", "coresave.sh", "bezels/640x480.png"];

fn channel(zip: &str) -> String {
    format!(
        r#"{{"version": "1.16.0.1", "tag": "v1.16.0.1", "zip": "{zip}", "size": 7000000, "sha256": "{DIGEST}"}}"#
    )
}

fn feed(zip: &str) -> String {
    format!(
        r#"{{"stable": {}, "current": {}}}"#,
        channel(zip),
        channel(zip)
    )
}

fn feed_with_baseos() -> String {
    format!(
        r#"{{
  "stable": {},
  "baseos": {{
    "version": "1.4.0",
    "tag": "v1.4.0",
    "files": {{"rgsp": {{"name": "baseos-rgsp-1.4.0.bosupd", "size": 1, "sha256": "{DIGEST}"}}}}
  }}
}}"#,
        channel("slot-v1.16.0.1-brick.zip")
    )
}

#[test]
fn the_brick_reads_its_own_feed_and_zip() {
    assert_eq!(
        LATEST,
        "https://github.com/luka-sj/slot-brick/releases/latest/download/versions.json"
    );
    for target in ["", "rg35xxsp", "rgdsplus"] {
        assert_eq!(Device::of_target(target), Device::Brick, "{target}");
    }
}

#[test]
fn parse_release_reads_a_brick_feed() {
    let r = parse_release(&feed("slot-v1.16.0.1-brick.zip"), Device::Brick).unwrap();
    assert_eq!(r.kind, Kind::Slot);
    assert_eq!(r.version, "1.16.0.1");
    assert_eq!(
        r.url,
        "https://github.com/luka-sj/slot-brick/releases/download/v1.16.0.1/slot-v1.16.0.1-brick.zip"
    );
    assert_eq!(r.size, 7000000);
    assert_eq!(&r.sha256[..2], &[0xe7, 0x8b]);
}

#[test]
fn parse_release_refuses_an_h700_zip_on_the_brick() {
    assert_eq!(
        parse_release(&feed("slot-v1.16.0.1-h700.zip"), Device::Brick),
        Err(UpdateFail::Bad)
    );
}

#[test]
fn a_check_reads_the_brick_feed_and_offers_the_brick_zip() {
    let json = feed("slot-v1.16.0.1-brick.zip");
    let mut asked = Vec::new();
    let mut fetch = |url: &str| {
        asked.push(url.to_string());
        Ok(json.clone().into_bytes())
    };
    let running = Running {
        slot: "1.16.0",
        baseos: None,
    };
    let UpdateEvent::Available(offers) = check_with(u64::MAX / 2, &mut fetch, running) else {
        panic!("no offer");
    };
    assert_eq!(offers.len(), 1);
    assert!(
        offers[0]
            .url
            .ends_with("/v1.16.0.1/slot-v1.16.0.1-brick.zip"),
        "{}",
        offers[0].url
    );
    let running = Running {
        slot: "1.16.0.1",
        baseos: None,
    };
    assert_eq!(
        check_with(u64::MAX / 2, &mut fetch, running),
        UpdateEvent::UpToDate
    );
    assert_eq!(asked, [LATEST, LATEST]);
}

#[test]
fn the_brick_never_offers_baseos() {
    let json = feed_with_baseos();
    let mut fetch = |_: &str| Ok(json.clone().into_bytes());
    let running = |slot| Running {
        slot,
        baseos: Some(("rgsp", "1.3.0")),
    };
    let UpdateEvent::Available(offers) = check_with(u64::MAX / 2, &mut fetch, running("1.16.0"))
    else {
        panic!("no offer");
    };
    assert_eq!(
        offers.iter().map(|r| r.kind).collect::<Vec<_>>(),
        [Kind::Slot]
    );
    assert_eq!(
        check_with(u64::MAX / 2, &mut fetch, running("1.16.0.1")),
        UpdateEvent::UpToDate
    );
}

fn zip_of(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        w.start_file(name.as_str(), opts).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn shipped(name: &str) -> (String, Vec<u8>) {
    (format!("{TOP}{name}"), format!("new {name}").into_bytes())
}

fn release_zip(skip: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = REQUIRED
        .iter()
        .filter(|f| **f != skip)
        .map(|f| shipped(f))
        .collect();
    entries.extend(extra.iter().map(|(n, b)| (n.to_string(), b.to_vec())));
    zip_of(&entries)
}

fn card_at(card: &Path, name: &str) -> PathBuf {
    let root = card.join(name);
    let system = root.join("System");
    fs::create_dir_all(system.join("bezels")).unwrap();
    for f in REQUIRED.iter().chain(&UNRELATED) {
        fs::write(system.join(f), format!("old {f}")).unwrap();
    }
    root
}

fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in fs::read_dir(&at).unwrap().flatten() {
            let path = entry.path();
            match path.is_dir() {
                true => stack.push(path),
                false => {
                    let rel = path.strip_prefix(dir).unwrap().to_path_buf();
                    out.insert(rel, fs::read(&path).unwrap());
                }
            }
        }
    }
    out
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn staging_refuses_a_zip_missing_a_brick_file() {
    for missing in REQUIRED {
        let d = tempfile::tempdir().unwrap();
        let root = card_at(d.path(), "Slot");
        let before = files(&root);
        assert_eq!(
            stage(&root, &release_zip(missing, &[])),
            Err(UpdateFail::Bad),
            "{missing}"
        );
        assert_eq!(files(&root), before, "{missing}");
        assert!(!d.path().join(UPDATE).exists(), "{missing}");
    }
}

#[test]
fn staging_refuses_an_h700_zip() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let before = files(&root);
    let h700: Vec<(String, Vec<u8>)> = [
        "slot",
        "launch_frontend.sh",
        "mgba_libretro.so",
        "gpsp_libretro.so",
        "gambatte_libretro.so",
    ]
    .iter()
    .map(|f| shipped(f))
    .collect();
    assert_eq!(stage(&root, &zip_of(&h700)), Err(UpdateFail::Bad));
    assert_eq!(files(&root), before);
    assert!(!d.path().join(UPDATE).exists());
}

#[test]
fn staging_refuses_an_entry_outside_system() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let before = files(&root);
    let zip = release_zip("", &[("slot-v1.16.0.1/System/../../escape", b"x")]);
    assert_eq!(stage(&root, &zip), Err(UpdateFail::Bad));
    assert_eq!(files(&root), before);
    assert!(!d.path().join("escape").exists());
    assert!(!root.join("escape").exists());
    assert!(!d.path().join(UPDATE).exists());
}

#[test]
fn an_update_moves_the_old_files_aside_and_puts_the_new_ones_in_place() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let zip = release_zip(
        "",
        &[
            ("slot-v1.16.0.1/System/web/index.html", b"new web"),
            ("slot-v1.16.0.1/Games/GBA/x.gba", b"rom"),
        ],
    );
    assert_eq!(stage(&root, &zip), Ok(()));
    let system = root.join("System");
    let update = d.path().join(UPDATE);
    let old = update.join("old/Slot/System");
    for f in REQUIRED {
        assert_eq!(text(&system.join(f)), format!("new {f}"));
        assert_eq!(text(&old.join(f)), format!("old {f}"));
    }
    assert_eq!(text(&system.join("web/index.html")), "new web");
    assert!(!old.join("web").exists());
    for f in UNRELATED {
        assert_eq!(text(&system.join(f)), format!("old {f}"));
        assert!(!old.join(f).exists(), "{f}");
    }
    assert!(!system.join(".manifest").exists());
    assert!(!d.path().join("Games").exists());
    assert!(!root.join("Games").exists());
    assert!(update.join(PENDING).is_file());
    assert!(!update.join("new").exists());
    for f in ["slot", "slotlink.sh", "brick_rfkill.sh", "brick_udhcpc.sh"] {
        let mode = fs::metadata(system.join(f)).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "{f} is not executable");
    }
}

#[test]
fn a_dev_root_keeps_its_update_beside_it() {
    let d = tempfile::tempdir().unwrap();
    let dev = d.path().join("slot-brick");
    let root = card_at(&dev, "root");
    assert_eq!(stage(&root, &release_zip("", &[])), Ok(()));
    assert!(dev.join(UPDATE).join(PENDING).is_file());
    assert!(dev.join(UPDATE).join("old/root/System/slot").is_file());
    assert!(!d.path().join(UPDATE).exists());
}

#[test]
fn a_failed_update_puts_every_old_file_back() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    fs::write(root.join("System/web"), b"not a folder").unwrap();
    let before = files(&root);
    let zip = release_zip("", &[("slot-v1.16.0.1/System/web/index.html", b"new web")]);
    assert_eq!(stage(&root, &zip), Err(UpdateFail::Bad));
    assert_eq!(files(&root), before);
    assert!(!d.path().join(UPDATE).exists());
}

#[test]
fn an_install_applies_a_verified_download() {
    use sha2::Digest;
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let zip = release_zip("", &[]);
    let release = Release {
        kind: Kind::Slot,
        running: "1.16.0".into(),
        version: "1.16.0.1".into(),
        url: "https://example.invalid/slot-v1.16.0.1-brick.zip".into(),
        sha256: sha2::Sha256::digest(&zip).into(),
        size: zip.len() as u64,
    };
    let mut fetch = |_: &str| Ok(zip.clone());
    assert_eq!(
        install_with(&root, &mut fetch, &release),
        UpdateEvent::Staged
    );
    assert_eq!(text(&root.join("System/slot")), "new slot");
    assert!(d.path().join(UPDATE).join(PENDING).is_file());
}

#[test]
fn settle_removes_the_update_once_it_is_pending() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    settle(&root);
    assert_eq!(stage(&root, &release_zip("", &[])), Ok(()));
    settle(&root);
    assert!(!d.path().join(UPDATE).exists());
    assert_eq!(text(&root.join("System/slot")), "new slot");
}

#[test]
fn settle_leaves_an_update_that_is_not_pending() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let old = d.path().join(UPDATE).join("old/Slot/System");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("slot"), b"old slot").unwrap();
    settle(&root);
    assert_eq!(text(&old.join("slot")), "old slot");
}

#[test]
fn tidy_removes_a_half_staged_update() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    tidy(&root);
    let new = d.path().join(UPDATE).join("new/Slot/System");
    fs::create_dir_all(&new).unwrap();
    fs::write(new.join("slot"), b"half").unwrap();
    tidy(&root);
    assert!(!d.path().join(UPDATE).join("new").exists());
    assert_eq!(text(&root.join("System/slot")), "old slot");
}

#[test]
fn tidy_leaves_a_pending_update() {
    let d = tempfile::tempdir().unwrap();
    let root = card_at(d.path(), "Slot");
    let update = d.path().join(UPDATE);
    let new = update.join("new/Slot/System");
    fs::create_dir_all(&new).unwrap();
    fs::write(new.join("slot"), b"new slot").unwrap();
    fs::write(update.join(PENDING), b"").unwrap();
    tidy(&root);
    assert!(update.join(PENDING).is_file());
    assert_eq!(text(&new.join("slot")), "new slot");
}
