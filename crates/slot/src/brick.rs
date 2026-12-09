pub mod cpu;
pub mod link;

use std::path::Path;
use std::time::{Duration, Instant};

const GPU_READY_ENV: &str = "SLOT_GPU_READY";

const GPU_WAIT: Duration = Duration::from_secs(10);

const GPU_POLL: Duration = Duration::from_millis(5);

pub fn wait_for_gpu() {
    let Some(ready) = std::env::var_os(GPU_READY_ENV) else {
        return;
    };
    let waited = wait_for_file(Path::new(&ready), GPU_WAIT);
    eprintln!(
        "slot: GPU driver ready after {} ms",
        waited.unwrap_or(GPU_WAIT).as_millis()
    );
}

pub fn wait_for_file(path: &Path, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() >= limit {
            return None;
        }
        std::thread::sleep(GPU_POLL);
    }
    Some(start.elapsed())
}

pub fn refreshes(since: Duration, present: Duration, cap: u64) -> u64 {
    let n = (since.as_secs_f64() / present.as_secs_f64().max(1e-3)).round() as u64;
    if (1..=cap).contains(&n) {
        n
    } else {
        1
    }
}
