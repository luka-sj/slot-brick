use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::sp::Run;

const LINK_FREQS: &str = "2412 2437 2462";
pub const TOP_FREQ_MHZ: u16 = 2500;
const BUSYBOX: &str = "/bin/busybox";
const UDHCPC: &str = "/sbin/udhcpc";
const IP: &str = "/sbin/ip";
const UDHCPC_SCRIPT: &str = "System/brick_udhcpc.sh";
const RFKILL_SCRIPT: &str = "System/brick_rfkill.sh";
const WPA_CLI: &str = "/usr/sbin/wpa_cli";
const SIGNAL_POLL: [&str; 5] = [
    "-p",
    "/var/run/wpa_supplicant",
    "-i",
    "wlan0",
    "signal_poll",
];

pub struct BrickRun {
    root: PathBuf,
}

impl BrickRun {
    pub fn new(root: &Path) -> BrickRun {
        BrickRun {
            root: root.to_path_buf(),
        }
    }

    fn prepare(&self, program: &str, args: &[&str]) -> Command {
        let (program, args) = command(&self.root, program, args);
        let mut cmd = Command::new(program);
        cmd.args(args)
            .env("AGS_RFKILL", self.root.join(RFKILL_SCRIPT));
        cmd
    }
}

pub fn command(root: &Path, program: &str, args: &[&str]) -> (String, Vec<String>) {
    let args = args.iter().map(|a| a.to_string());
    match program {
        UDHCPC => {
            let script = root.join(UDHCPC_SCRIPT).to_string_lossy().into_owned();
            let all = std::iter::once("udhcpc".to_string())
                .chain(args)
                .chain(["-s".to_string(), script])
                .collect();
            (BUSYBOX.to_string(), all)
        }
        IP => (
            BUSYBOX.to_string(),
            std::iter::once("ip".to_string()).chain(args).collect(),
        ),
        _ => (program.to_string(), args.collect()),
    }
}

impl Run for BrickRun {
    fn run(&mut self, program: &str, args: &[&str]) -> Option<String> {
        let out = self.prepare(program, args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn spawn(&mut self, program: &str, args: &[&str]) {
        if let Ok(mut child) = self
            .prepare(program, args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            std::thread::spawn(move || child.wait());
        }
    }

    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

pub fn link_env(root: &Path) -> [(&'static str, OsString); 2] {
    [
        ("AGS_LINK_FREQS", LINK_FREQS.into()),
        ("AGS_RFKILL", root.join(RFKILL_SCRIPT).into()),
    ]
}

pub fn reaches(freq_mhz: u16) -> bool {
    freq_mhz <= TOP_FREQ_MHZ
}

pub fn rssi() -> Option<i32> {
    let out = Command::new(WPA_CLI).args(SIGNAL_POLL).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_signal_poll(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_signal_poll(text: &str) -> Option<i32> {
    text.lines()
        .find_map(|line| line.strip_prefix("RSSI="))
        .and_then(|value| value.trim().parse().ok())
}
