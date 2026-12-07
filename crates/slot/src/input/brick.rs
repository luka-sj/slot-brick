use std::path::Path;

use slot_input::{Btn, InputSource, Millis, RawEvent};

use super::evdev::Keymap;
use super::DeviceInput;

const PIO_BASE: libc::off_t = 0x0300_B000;
const MAP_LEN: usize = 4096;
const BANK_STRIDE: usize = 0x24;
const CFG0: usize = 0x00;
const DATA: usize = 0x10;
const SURVEY_BANKS: usize = 8;

pub const FN_PIN: u32 = 243;

pub const BRICK_PINS: [(u32, Btn); 19] = [
    (113, Btn::Up),
    (110, Btn::Down),
    (111, Btn::Left),
    (112, Btn::Right),
    (108, Btn::A),
    (109, Btn::B),
    (114, Btn::X),
    (115, Btn::Y),
    (36, Btn::L1),
    (241, Btn::R1),
    (34, Btn::L2),
    (37, Btn::R2),
    (239, Btn::Select),
    (240, Btn::Start),
    (238, Btn::Menu),
    (116, Btn::VolDown),
    (117, Btn::VolUp),
    (236, Btn::L3),
    (237, Btn::R3),
];

pub trait Pins {
    fn data(&self, bank: usize) -> u32;
}

pub fn input_cfg(cfg: u32, pin: u32) -> Option<u32> {
    let field = 0xf << ((pin % 8) * 4);
    (cfg & field != 0).then_some(cfg & !field)
}

fn cfg_offset(pin: u32) -> usize {
    (pin / 32) as usize * BANK_STRIDE + CFG0 + (pin % 32 / 8) as usize * 4
}

pub struct PinMap {
    base: *mut u8,
    writable: bool,
}

impl PinMap {
    pub fn open() -> Result<Self, String> {
        Self::map(true).or_else(|e| {
            eprintln!("slot: brick buttons: {e}, reading only");
            Self::map(false)
        })
    }

    fn map(writable: bool) -> Result<Self, String> {
        let (flags, prot) = match writable {
            true => (libc::O_RDWR, libc::PROT_READ | libc::PROT_WRITE),
            false => (libc::O_RDONLY, libc::PROT_READ),
        };
        let fd = unsafe { libc::open(c"/dev/mem".as_ptr(), flags | libc::O_SYNC) };
        if fd < 0 {
            return Err(format!("/dev/mem: {}", std::io::Error::last_os_error()));
        }
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                MAP_LEN,
                prot,
                libc::MAP_SHARED,
                fd,
                PIO_BASE,
            )
        };
        let err = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        if map == libc::MAP_FAILED {
            return Err(format!("mmap: {err}"));
        }
        Ok(Self {
            base: map.cast(),
            writable,
        })
    }

    pub fn set_inputs(&self, pins: impl IntoIterator<Item = u32>) {
        if !self.writable {
            return;
        }
        for pin in pins {
            let reg = self.base.wrapping_add(cfg_offset(pin)).cast::<u32>();
            let cfg = unsafe { std::ptr::read_volatile(reg) };
            if let Some(input) = input_cfg(cfg, pin) {
                unsafe { std::ptr::write_volatile(reg, input) };
            }
        }
    }
}

impl Pins for PinMap {
    fn data(&self, bank: usize) -> u32 {
        let reg = self.base.wrapping_add(bank * BANK_STRIDE + DATA);
        unsafe { std::ptr::read_volatile(reg.cast::<u32>()) }
    }
}

impl Drop for PinMap {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.base.cast(), MAP_LEN) };
    }
}

#[derive(Default)]
pub struct Buttons {
    held: [bool; BRICK_PINS.len()],
}

impl Buttons {
    pub fn step(&mut self, pins: &impl Pins) -> Vec<RawEvent> {
        let mut out = Vec::new();
        for (held, &(pin, btn)) in self.held.iter_mut().zip(BRICK_PINS.iter()) {
            let bank = (pin / 32) as usize;
            let down = pins.data(bank) >> (pin % 32) & 1 == 0;
            if down == *held {
                continue;
            }
            *held = down;
            out.push(if down {
                RawEvent::Down(btn)
            } else {
                RawEvent::Up(btn)
            });
        }
        out
    }

    pub fn held(pins: &impl Pins) -> Vec<Btn> {
        Buttons::default()
            .step(pins)
            .into_iter()
            .filter_map(|e| match e {
                RawEvent::Down(btn) => Some(btn),
                _ => None,
            })
            .collect()
    }
}

pub fn fn_change(fn_on: &mut Option<bool>, pins: &impl Pins) -> Option<(bool, bool)> {
    let on = pins.data((FN_PIN / 32) as usize) >> (FN_PIN % 32) & 1 == 1;
    match fn_on.replace(on) {
        Some(was) if was == on => None,
        was => Some((on, was.is_some())),
    }
}

pub fn pin_changes(before: &[u32], after: &[u32]) -> Vec<(u32, bool)> {
    let mut out = Vec::new();
    for (bank, (was, now)) in before.iter().zip(after).enumerate() {
        let changed = was ^ now;
        for bit in (0..32).filter(|bit| changed >> bit & 1 == 1) {
            out.push((bank as u32 * 32 + bit, now >> bit & 1 == 1));
        }
    }
    out
}

pub struct BrickInput {
    device: DeviceInput,
    pins: Option<PinMap>,
    buttons: Buttons,
    held: Vec<Btn>,
    fn_on: Option<bool>,
    fn_moved: Option<(bool, bool)>,
    trace: bool,
    survey: Option<[u32; SURVEY_BANKS]>,
}

impl BrickInput {
    pub fn open(keymap: Keymap, root: &Path) -> Self {
        let pins = PinMap::open()
            .map_err(|e| eprintln!("slot: brick buttons: {e}"))
            .ok();
        if let Some(pins) = &pins {
            pins.set_inputs(BRICK_PINS.iter().map(|(pin, _)| *pin).chain([FN_PIN]));
        }
        let held = pins.as_ref().map(Buttons::held).unwrap_or_default();
        Self {
            device: DeviceInput::open(keymap, root),
            pins,
            buttons: Buttons::default(),
            held,
            fn_on: None,
            fn_moved: None,
            trace: super::trace::enabled(),
            survey: None,
        }
    }

    pub fn held_at_open(&self) -> &[Btn] {
        &self.held
    }

    pub fn steer_with_stick(&self, on: bool) {
        self.device.steer_with_stick(on);
    }

    pub fn touch(&self) -> Option<(u8, u8)> {
        self.device.touch()
    }

    pub fn fn_switch(&mut self) -> Option<(bool, bool)> {
        self.fn_moved.take()
    }
}

impl InputSource for BrickInput {
    fn poll(&mut self, now: Millis) -> Vec<RawEvent> {
        let mut out: Vec<RawEvent> = self
            .device
            .poll(now)
            .into_iter()
            .filter(|e| matches!(e, RawEvent::Down(Btn::Power) | RawEvent::Up(Btn::Power)))
            .collect();
        if let Some(pins) = &self.pins {
            out.extend(self.buttons.step(pins));
            if let Some(change) = fn_change(&mut self.fn_on, pins) {
                self.fn_moved = Some(change);
            }
        }
        if self.trace {
            if let Some(pins) = &self.pins {
                let banks: [u32; SURVEY_BANKS] = std::array::from_fn(|bank| pins.data(bank));
                if let Some(before) = &self.survey {
                    for (pin, high) in pin_changes(before, &banks) {
                        let level = if high { "high" } else { "low" };
                        eprintln!("slot: brick pin {pin} {level} at {now} ms");
                    }
                }
                self.survey = Some(banks);
            }
            for event in &out {
                eprintln!("slot: brick input {event:?} at {now} ms");
            }
        }
        out
    }
}
