mod leds;

use crate::{Battery, Charge, DevicePlatform, LedState, Platform, RepairResult};
use leds::LedAnim;
pub use leds::{led_colour, led_writes, LedColour, LedEffect, LedSettings, LED_STEPS};
use std::fs::{self, File, OpenOptions};
use std::os::raw::{c_int, c_long, c_ulong};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const SYSFS: &str = "/sys";

const DISP: &str = "/dev/disp";

const DISP_LCD_SET_BRIGHTNESS: c_ulong = 0x102;

const BATTERY: &str = "class/power_supply/axp2202-battery/capacity";

const USB: &str = "class/power_supply/axp2202-usb/online";

const RUMBLE_GPIO: &str = "class/gpio/gpio227";

const GPIO_EXPORT: &str = "class/gpio/export";

const TOP_STEP: u32 = 10;

const MIN_LEVEL: u32 = 10;

const MAX_LEVEL: u32 = 255;

const POWEROFF_CODE: i32 = 64;

const POWER_STATE: &str = "power/state";

const RFKILL: &str = "class/rfkill";

pub const SUSPEND_ATTEMPTS: u32 = 60;

const SUSPEND_PAUSE: Duration = Duration::from_secs(1);

const MIN_SLEEP: Duration = Duration::from_secs(1);

const CLOCK_MONOTONIC: c_int = 1;

const CLOCK_BOOTTIME: c_int = 7;

#[repr(C)]
struct Timespec {
    sec: c_long,
    nsec: c_long,
}

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn sync();
    fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
}

pub fn backlight_level(step: u8) -> u32 {
    let step = u32::from(step).min(TOP_STEP);
    if step == 0 {
        return 0;
    }
    MIN_LEVEL + (step - 1) * (MAX_LEVEL - MIN_LEVEL) / (TOP_STEP - 1)
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Suspend {
    pub slept: Option<Duration>,
    pub attempts: u32,
    pub cancelled: bool,
    pub error: Option<String>,
}

pub fn suspend(sysfs: &Path, cancel: &AtomicBool, pause: Duration) -> Suspend {
    let mut report = Suspend::default();
    thread::sleep(pause);
    if cancel.load(Ordering::SeqCst) {
        report.cancelled = true;
        return report;
    }
    let radios = block_radios(sysfs);
    unsafe { sync() };
    for attempt in 1..=SUSPEND_ATTEMPTS {
        if attempt > 1 {
            thread::sleep(pause);
        }
        if cancel.load(Ordering::SeqCst) {
            report.cancelled = true;
            break;
        }
        report.attempts = attempt;
        let before = time_suspended();
        let written = fs::write(sysfs.join(POWER_STATE), "mem");
        let slept = time_suspended().saturating_sub(before);
        if slept >= MIN_SLEEP {
            report.slept = Some(slept);
        }
        match written {
            Err(e) if report.slept.is_none() => report.error = Some(e.to_string()),
            _ => {
                report.error = None;
                break;
            }
        }
    }
    for radio in &radios {
        let _ = fs::write(radio, "0");
    }
    report
}

fn block_radios(sysfs: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(sysfs.join(RFKILL)) else {
        return Vec::new();
    };
    let mut blocked = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("rfkill") {
            continue;
        }
        let soft = entry.path().join("soft");
        let on = fs::read_to_string(&soft).is_ok_and(|s| s.trim() == "0");
        if on && fs::write(&soft, "1").is_ok() {
            blocked.push(soft);
        }
    }
    blocked
}

fn clock(id: c_int) -> Duration {
    let mut time = Timespec { sec: 0, nsec: 0 };
    unsafe { clock_gettime(id, &mut time) };
    Duration::new(time.sec as u64, time.nsec as u32)
}

fn time_suspended() -> Duration {
    clock(CLOCK_BOOTTIME).saturating_sub(clock(CLOCK_MONOTONIC))
}

fn log_suspend(report: &Suspend) {
    if report.cancelled {
        eprintln!("slot: sleep: cancelled");
    } else if let Some(slept) = report.slept {
        eprintln!(
            "slot: sleep: suspended {:.1} s on attempt {}",
            slept.as_secs_f64(),
            report.attempts
        );
    } else if let Some(e) = &report.error {
        eprintln!(
            "slot: sleep: kernel refused after {} attempts: {e}",
            report.attempts
        );
    } else {
        eprintln!("slot: sleep: suspended under 1 s");
    }
}

pub struct BrickPlatform {
    inner: DevicePlatform,
    sysfs: PathBuf,
    disp: PathBuf,
    panel: Option<File>,
    rumbling: bool,
    backlight_failed: bool,
    rumble_failed: bool,
    sleeping: Option<JoinHandle<Suspend>>,
    cancel: Arc<AtomicBool>,
    leds: LedAnim,
}

impl BrickPlatform {
    pub fn new(root: PathBuf) -> Self {
        Self::at(root, Path::new(SYSFS), Path::new(DISP))
    }

    pub fn at(root: PathBuf, sysfs: &Path, disp: &Path) -> Self {
        BrickPlatform {
            inner: DevicePlatform::probe(sysfs, root),
            sysfs: sysfs.to_path_buf(),
            disp: disp.to_path_buf(),
            panel: None,
            rumbling: false,
            backlight_failed: false,
            rumble_failed: false,
            sleeping: None,
            cancel: Arc::new(AtomicBool::new(false)),
            leds: LedAnim::at(sysfs),
        }
    }

    pub fn trace_boot(&self) {
        self.inner.trace_boot();
    }

    pub fn report(&self) -> String {
        let battery = match self.battery() {
            Some(b) => format!("battery {}%", b.percent),
            None => "no battery".to_string(),
        };
        format!("brick backlight {}, {battery}", self.disp.display())
    }

    pub fn settle_sleep(&mut self) -> Option<Suspend> {
        self.sleeping.take()?.join().ok()
    }

    fn read(&self, file: &str) -> Option<u32> {
        fs::read_to_string(self.sysfs.join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    fn panel(&mut self) -> Option<&File> {
        if self.panel.is_none() {
            match OpenOptions::new().read(true).write(true).open(&self.disp) {
                Ok(file) => self.panel = Some(file),
                Err(e) => self.fail_backlight(format!("{}: {e}", self.disp.display())),
            }
        }
        self.panel.as_ref()
    }

    fn fail_backlight(&mut self, what: String) {
        if !self.backlight_failed {
            eprintln!("slot: brightness {what}");
            self.backlight_failed = true;
        }
    }

    fn write_rumble(&self, on: bool) -> std::io::Result<()> {
        let gpio = self.sysfs.join(RUMBLE_GPIO);
        let direction = gpio.join("direction");
        if fs::read_to_string(&direction).map_or(true, |d| d.trim() != "out") {
            if !gpio.exists() {
                fs::write(self.sysfs.join(GPIO_EXPORT), "227")?;
            }
            fs::write(&direction, "out")?;
        }
        fs::write(gpio.join("value"), if on { "1" } else { "0" })
    }

    fn finish(&mut self, code: i32) -> ! {
        self.set_rumble(0);
        let _ = std::process::Command::new("sync").status();
        std::process::exit(code)
    }
}

impl Platform for BrickPlatform {
    fn set_backlight(&mut self, step: u8) {
        if step > 0 {
            self.cancel.store(true, Ordering::SeqCst);
        }
        let args: [c_ulong; 4] = [0, c_ulong::from(backlight_level(step)), 0, 0];
        let Some(panel) = self.panel() else {
            return;
        };
        let result = unsafe { ioctl(panel.as_raw_fd(), DISP_LCD_SET_BRIGHTNESS, args.as_ptr()) };
        if result < 0 {
            self.fail_backlight(std::io::Error::last_os_error().to_string());
        }
    }

    fn battery(&self) -> Option<Battery> {
        let percent = self.read(BATTERY)?;
        Some(Battery {
            percent: percent.min(100) as u8,
            charge: self.charge(),
        })
    }

    fn charge(&self) -> Charge {
        match self.read(USB) {
            Some(1) if self.read(BATTERY) == Some(100) => Charge::Full,
            Some(1) => Charge::Charging,
            Some(0) => Charge::Discharging,
            _ => Charge::Unknown,
        }
    }

    fn set_led(&mut self, state: LedState) {
        self.leds.show(state);
    }

    fn set_led_settings(&mut self, leds: LedSettings) {
        self.leds.set_settings(leds);
    }

    fn poweroff(&mut self) -> ! {
        if std::env::var_os("SLOT_OS").is_some() {
            self.finish(POWEROFF_CODE);
        }
        self.inner.poweroff()
    }

    fn restart(&mut self) -> ! {
        if std::env::var_os("SLOT_OS").is_some() {
            self.finish(0);
        }
        self.inner.restart()
    }

    fn root(&self) -> &Path {
        self.inner.root()
    }

    fn now(&self) -> i64 {
        self.inner.now()
    }

    fn set_clock(&mut self, secs: i64) {
        self.inner.set_clock(secs);
    }

    fn set_rumble(&mut self, strength: u16) {
        let on = strength > 0;
        if on == self.rumbling {
            return;
        }
        match self.write_rumble(on) {
            Ok(()) => self.rumbling = on,
            Err(e) if !self.rumble_failed => {
                eprintln!("slot: rumble {e}");
                self.rumble_failed = true;
            }
            Err(_) => {}
        }
    }

    fn sleep(&mut self) {
        if self.sleeping.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&self.cancel);
        let sysfs = self.sysfs.clone();
        let spawned = thread::Builder::new()
            .name("slot-sleep".to_string())
            .spawn(move || {
                let report = suspend(&sysfs, &cancel, SUSPEND_PAUSE);
                log_suspend(&report);
                report
            });
        match spawned {
            Ok(thread) => self.sleeping = Some(thread),
            Err(e) => eprintln!("slot: sleep: {e}"),
        }
    }

    fn headphones(&self) -> bool {
        self.inner.headphones()
    }

    fn card_read_only(&self) -> bool {
        self.inner.card_read_only()
    }

    fn card_log(&self) -> Option<PathBuf> {
        self.inner.card_log()
    }

    fn card_kernel_lines(&self) -> Vec<String> {
        self.inner.card_kernel_lines()
    }

    fn repair_card(&mut self) -> ! {
        self.restart()
    }

    fn take_repair_result(&mut self) -> Option<RepairResult> {
        self.inner.take_repair_result()
    }
}
