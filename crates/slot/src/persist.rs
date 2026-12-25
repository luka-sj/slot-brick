use std::io::Read;
use std::path::{Path, PathBuf};

use slot_store::{atomic_write, sync_dir, write_slot_state, Core, Platform, SlotState, StateRing};

pub trait Snapshot {
    fn state(&self) -> Option<Vec<u8>>;
    fn save_ram(&self) -> Option<Vec<u8>>;
    fn thumb(&self) -> Option<Vec<u8>>;
    fn load(&self, state: Vec<u8>);

    fn reset(&self) {}

    fn resume_trusted(&self) -> bool {
        true
    }

    fn save_ram_trusted(&self) -> bool {
        true
    }
}

pub fn flush(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    state: Option<&[u8]>,
    sav: Option<&[u8]>,
) -> std::io::Result<()> {
    if let Some(state) = state {
        let ring = StateRing::new(root, platform, core, stem);
        if !matches!(ring.read_resume(), Ok(Some(old)) if old == state) {
            ring.write_resume(state)?;
        }
    }
    if let Some(sav) = sav {
        write_sav(root, platform, stem, sav)?;
    }
    if state.is_some() {
        if let Ok(mark) = sav_mark(root, platform, stem) {
            StateRing::new(root, platform, core, stem).write_resume_mark(&mark)?;
        }
    }
    Ok(())
}

pub fn eject(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    state: Option<&[u8]>,
    sav: Option<&[u8]>,
    slot: &SlotState,
) -> std::io::Result<()> {
    flush(root, platform, core, stem, state, sav)?;
    let mut slot = slot.clone();
    slot.cart = None;
    slot.cart_platform = None;
    write_slot_state(root, &slot)
}

pub fn write_sav(root: &Path, platform: Platform, stem: &str, sav: &[u8]) -> std::io::Result<bool> {
    if let Some(dir) = sav_path(root, platform, stem).parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !shares_srm(platform) {
        return write_changed(&sav_path(root, platform, stem), sav);
    }
    adopt_sav(root, platform, stem)?;
    let (ram, clock) = split_clock(platform, sav);
    let wrote = write_changed(&srm_path(root, platform, stem), ram)?;
    Ok(write_clock(root, platform, stem, clock)? || wrote)
}

pub fn read_sav(root: &Path, platform: Platform, stem: &str) -> std::io::Result<Option<Vec<u8>>> {
    if let Some(sav) = read_file(&sav_path(root, platform, stem))? {
        return Ok(Some(sav));
    }
    let Some(mut srm) = read_file(&srm_path(root, platform, stem))? else {
        return Ok(None);
    };
    if has_clock(platform) && split_clock(platform, &srm).1.is_empty() {
        if let Some(clock) = read_file(&rtc_path(root, platform, stem))? {
            if CLOCKS.contains(&clock.len()) {
                srm.extend_from_slice(&clock);
            }
        }
    }
    Ok(Some(srm))
}

/// Moves a `.sav` into the `.srm` and `.rtc` RetroArch reads, keeping the files it replaces as
/// `.old`. The `.sav` goes last, so an interrupted move starts over from it.
pub fn adopt_sav(root: &Path, platform: Platform, stem: &str) -> std::io::Result<()> {
    if !shares_srm(platform) {
        return Ok(());
    }
    let sav = sav_path(root, platform, stem);
    let Some(bytes) = read_file(&sav)? else {
        return Ok(());
    };
    let modified = std::fs::metadata(&sav)?.modified()?;
    let (ram, clock) = split_clock(platform, &bytes);
    let srm = srm_path(root, platform, stem);
    if srm.exists() && !matches!(read_file(&srm), Ok(Some(old)) if old == ram) {
        std::fs::rename(&srm, free_old(&srm))?;
    }
    atomic_write(&srm, ram)?;
    std::fs::File::options()
        .write(true)
        .open(&srm)?
        .set_modified(modified)?;
    write_clock(root, platform, stem, clock)?;
    std::fs::rename(&sav, free_old(&sav))?;
    sync_dir(&sav);
    Ok(())
}

const CLOCKS: [usize; 3] = [8, 48, 80];
const GB_RAMS: [usize; 6] = [0x200, 0x800, 0x2000, 0x8000, 0x1_0000, 0x2_0000];
const CLOCK_DRIFT_SECS: u64 = 2;

fn shares_srm(platform: Platform) -> bool {
    matches!(platform, Platform::Gba | Platform::Gb | Platform::Gbc)
}

fn has_clock(platform: Platform) -> bool {
    matches!(platform, Platform::Gb | Platform::Gbc)
}

fn split_clock(platform: Platform, sav: &[u8]) -> (&[u8], &[u8]) {
    let ram = GB_RAMS
        .into_iter()
        .filter(|_| has_clock(platform))
        .find(|ram| CLOCKS.iter().any(|clock| ram + clock == sav.len()));
    sav.split_at(ram.unwrap_or(sav.len()))
}

fn write_clock(root: &Path, platform: Platform, stem: &str, clock: &[u8]) -> std::io::Result<bool> {
    let Some(base) = slot_retro::rtc::start(clock) else {
        return Ok(false);
    };
    let path = rtc_path(root, platform, stem);
    let old = read_file(&path).ok().flatten();
    if old
        .and_then(|old| slot_retro::rtc::start(&old))
        .is_some_and(|old| old.abs_diff(base) <= CLOCK_DRIFT_SECS)
    {
        return Ok(false);
    }
    atomic_write(&path, &base.to_le_bytes())?;
    Ok(true)
}

fn write_changed(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if matches!(read_file(path), Ok(Some(old)) if old == bytes) {
        return Ok(false);
    }
    atomic_write(path, bytes)?;
    Ok(true)
}

fn read_file(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) if bytes.starts_with(RZIP_MAGIC) => unrzip(&bytes).map(Some),
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn free_old(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (1u32..)
        .map(|n| match n {
            1 => path.with_file_name(format!("{name}.old")),
            _ => path.with_file_name(format!("{name}.old-{n}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.with_file_name(format!("{name}.old")))
}

const RZIP_MAGIC: &[u8] = b"#RZIPv\x01#";

fn unrzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "bad rzip save");
    let total = bytes.get(12..20).ok_or_else(bad)?;
    let total = u64::from_le_bytes(total.try_into().map_err(|_| bad())?);
    let mut rest = &bytes[20..];
    let mut out = Vec::new();
    while let Some((len, body)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        let chunk = body.get(..len).ok_or_else(bad)?;
        flate2::read::ZlibDecoder::new(chunk).read_to_end(&mut out)?;
        rest = &body[len..];
    }
    if out.len() as u64 == total {
        Ok(out)
    } else {
        Err(bad())
    }
}

pub fn read_resume(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
) -> std::io::Result<Option<Vec<u8>>> {
    StateRing::new(root, platform, core, stem).read_resume()
}

/// A flush writes the resume and the save within moments of each other, so without a mark a save
/// has to be this much newer before it counts as written by a later session.
const SAVED_SINCE: std::time::Duration = std::time::Duration::from_secs(5);

/// Moves `core`'s resume aside when the battery save is no longer the one it was written with. A
/// resume carries the save as it was, so loading it would put that save back over the newer file.
pub fn retire_stale_resume(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    stamp: &str,
) -> std::io::Result<Option<PathBuf>> {
    let ring = StateRing::new(root, platform, core, stem);
    let stale = match ring.read_resume_mark()? {
        Some(mark) => mark != sav_mark(root, platform, stem)?,
        None => {
            let saved = [
                sav_path(root, platform, stem),
                srm_path(root, platform, stem),
            ]
            .iter()
            .find_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
            matches!((ring.resume_modified(), saved), (Some(resume), Some(saved)) if saved > resume + SAVED_SINCE)
        }
    };
    match stale {
        true => ring.retire_resume(stamp),
        false => Ok(None),
    }
}

fn sav_mark(root: &Path, platform: Platform, stem: &str) -> std::io::Result<String> {
    Ok(match read_sav(root, platform, stem)? {
        Some(sav) => {
            let ram = split_clock(platform, &sav).0;
            format!("{} {:08x}", ram.len(), crc32fast::hash(ram))
        }
        None => "none".into(),
    })
}

fn sav_path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    save_file(root, platform, stem, "sav")
}

fn srm_path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    save_file(root, platform, stem, "srm")
}

fn rtc_path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    save_file(root, platform, stem, "rtc")
}

fn save_file(root: &Path, platform: Platform, stem: &str, ext: &str) -> PathBuf {
    crate::root::saves_dir(root)
        .join(platform.dir_name())
        .join(format!("{stem}.{ext}"))
}
