use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{unpack, UpdateFail, MANIFEST};

pub const LATEST: &str =
    "https://github.com/luka-sj/slot-brick/releases/latest/download/versions.json";
pub const RELEASES: &str = "https://github.com/luka-sj/slot-brick/releases/download";
pub const REQUIRED: [&str; 7] = [
    "slot",
    "mgba_libretro.so",
    "gpsp_libretro.so",
    "gambatte_libretro.so",
    "slotlink.sh",
    "brick_rfkill.sh",
    "brick_udhcpc.sh",
];

pub const UPDATE: &str = ".slot-update";
pub const PENDING: &str = "pending";
const NEW: &str = "new";
const OLD: &str = "old";
const SYSTEM: &str = "System";
const RELAUNCH_CODE: i32 = 66;

enum Step {
    Moved(PathBuf, PathBuf),
    Placed(PathBuf),
}

fn card_of(root: &Path) -> Option<(&Path, &OsStr)> {
    Some((root.parent()?, root.file_name()?))
}

pub fn stage(root: &Path, zip: &[u8]) -> Result<(), UpdateFail> {
    let (card, name) = card_of(root).ok_or(UpdateFail::Bad)?;
    let update = card.join(UPDATE);
    let _ = fs::remove_dir_all(&update);
    let new = update.join(NEW).join(name).join(SYSTEM);
    let old = update.join(OLD).join(name).join(SYSTEM);
    let result = unpack(&new, zip).and_then(|()| apply(&new, &old, &root.join(SYSTEM), &update));
    if result.is_err() {
        let _ = fs::remove_dir_all(&update);
    }
    result
}

fn apply(new: &Path, old: &Path, system: &Path, update: &Path) -> Result<(), UpdateFail> {
    let listed = fs::read_to_string(new.join(MANIFEST)).map_err(|_| UpdateFail::Bad)?;
    fs::create_dir_all(old)
        .and_then(|()| fs::write(update.join(PENDING), b""))
        .map_err(|_| UpdateFail::Bad)?;
    unsafe { libc::sync() };
    let mut done = Vec::new();
    let result = listed
        .lines()
        .try_for_each(|rel| swap(rel, new, old, system, &mut done));
    if result.is_err() {
        undo(done);
        return Err(UpdateFail::Bad);
    }
    let _ = fs::remove_dir_all(update.join(NEW));
    unsafe { libc::sync() };
    Ok(())
}

fn swap(rel: &str, new: &Path, old: &Path, system: &Path, done: &mut Vec<Step>) -> io::Result<()> {
    let to = system.join(rel);
    if to.symlink_metadata().is_ok() {
        let kept = old.join(rel);
        make_parent(&kept)?;
        fs::rename(&to, &kept)?;
        done.push(Step::Moved(to.clone(), kept));
    }
    make_parent(&to)?;
    fs::rename(new.join(rel), &to)?;
    done.push(Step::Placed(to.clone()));
    if rel == "slot" || rel.ends_with(".sh") {
        let _ = fs::set_permissions(&to, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

fn make_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) => fs::create_dir_all(dir),
        None => Ok(()),
    }
}

fn undo(done: Vec<Step>) {
    for step in done.into_iter().rev() {
        let _ = match step {
            Step::Moved(to, kept) => fs::rename(kept, to),
            Step::Placed(to) => fs::remove_file(to),
        };
    }
}

pub fn settle(root: &Path) {
    let Some((card, _)) = card_of(root) else {
        return;
    };
    let update = card.join(UPDATE);
    if fs::remove_file(update.join(PENDING)).is_ok() {
        let _ = fs::remove_dir_all(&update);
        eprintln!("slot: update: in place, removed {}", update.display());
    }
}

pub fn tidy(root: &Path) {
    let Some((card, _)) = card_of(root) else {
        return;
    };
    let update = card.join(UPDATE);
    if !update.join(PENDING).exists() {
        let _ = fs::remove_dir_all(update.join(NEW));
    }
}

pub fn relaunch() {
    unsafe { libc::sync() };
    std::process::exit(RELAUNCH_CODE)
}
