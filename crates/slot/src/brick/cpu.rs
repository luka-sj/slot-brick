use std::fs;
use std::path::{Path, PathBuf};

const POLICY: &str = "/sys/devices/system/cpu/cpu0/cpufreq";
const MIN: &str = "scaling_min_freq";

pub struct GameClock {
    dir: PathBuf,
    was: Option<String>,
}

impl GameClock {
    pub fn hold() -> Self {
        Self::hold_in(Path::new(POLICY))
    }

    pub fn hold_in(dir: &Path) -> Self {
        let was = read(dir, MIN);
        let held = match (&was, read(dir, "scaling_max_freq")) {
            (Some(_), Some(top)) => write(dir, MIN, &top).map(|()| top),
            _ => Err(format!("no cpufreq policy in {}", dir.display())),
        };
        match held {
            Ok(top) => eprintln!("slot: cpu: held at {top} kHz while the game runs"),
            Err(e) => eprintln!("slot: cpu: {e}"),
        }
        Self {
            dir: dir.to_path_buf(),
            was,
        }
    }
}

impl Drop for GameClock {
    fn drop(&mut self) {
        let Some(was) = self.was.take() else {
            return;
        };
        match write(&self.dir, MIN, &was) {
            Ok(()) => eprintln!("slot: cpu: back to {was} kHz"),
            Err(e) => eprintln!("slot: cpu: {e}"),
        }
    }
}

pub fn release_stale() {
    release_stale_in(Path::new(POLICY));
}

pub fn release_stale_in(dir: &Path) {
    let (Some(min), Some(floor)) = (read(dir, MIN), read(dir, "cpuinfo_min_freq")) else {
        return;
    };
    let raised = match (min.parse::<u64>(), floor.parse::<u64>()) {
        (Ok(min), Ok(floor)) => min > floor,
        _ => false,
    };
    if !raised {
        return;
    }
    match write(dir, MIN, &floor) {
        Ok(()) => eprintln!("slot: cpu: minimum left at {min} kHz, back to {floor} kHz"),
        Err(e) => eprintln!("slot: cpu: {e}"),
    }
}

fn read(dir: &Path, name: &str) -> Option<String> {
    let value = fs::read_to_string(dir.join(name)).ok()?;
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

fn write(dir: &Path, name: &str, value: &str) -> Result<(), String> {
    let path = dir.join(name);
    fs::write(&path, value).map_err(|e| format!("{}: {e}", path.display()))
}
