use crate::LedState;
use std::fs;
use std::path::{Path, PathBuf};

const LED_ANIM: &str = "class/led_anim";

const BUTTONS: [&str; 2] = ["f1", "f2"];

const DARK: [&str; 4] = ["m", "l", "r", "lr"];

const EFFECT_OFF: u8 = 0;

const EFFECT_BREATH: u8 = 2;

const EFFECT_STATIC: u8 = 4;

const DURATION_MS: u32 = 2000;

const ENDLESS: i32 = -1;

const SCALE_STEP: u8 = 6;

pub const LED_STEPS: u8 = 10;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LedEffect {
    Static,
    Breathing,
}

impl LedEffect {
    pub fn key(self) -> &'static str {
        match self {
            LedEffect::Static => "static",
            LedEffect::Breathing => "breathing",
        }
    }

    fn code(self) -> u8 {
        match self {
            LedEffect::Static => EFFECT_STATIC,
            LedEffect::Breathing => EFFECT_BREATH,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct LedSettings {
    pub on: bool,
    pub brightness: u8,
    pub effect: LedEffect,
}

impl Default for LedSettings {
    fn default() -> Self {
        LedSettings {
            on: true,
            brightness: 7,
            effect: LedEffect::Static,
        }
    }
}

impl LedSettings {
    pub fn parse(text: &str) -> Self {
        let mut leds = LedSettings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("on", "1") => leds.on = true,
                ("on", "0") => leds.on = false,
                ("brightness", n) => {
                    if let Some(n) = n.parse().ok().filter(|n| (1..=LED_STEPS).contains(n)) {
                        leds.brightness = n;
                    }
                }
                ("effect", "static") => leds.effect = LedEffect::Static,
                ("effect", "breathing") => leds.effect = LedEffect::Breathing,
                _ => {}
            }
        }
        leds
    }

    pub fn text(&self) -> String {
        format!(
            "on={}\nbrightness={}\neffect={}\n",
            u8::from(self.on),
            self.brightness,
            self.effect.key()
        )
    }

    pub fn scale(&self) -> u8 {
        self.brightness.clamp(1, LED_STEPS) * SCALE_STEP
    }
}

pub fn led_colour(state: LedState) -> Option<&'static str> {
    match state {
        LedState::Off => None,
        LedState::Running | LedState::Charged => Some("00FF00"),
        LedState::Charging => Some("FF8C00"),
        LedState::Low => Some("FF0000"),
    }
}

pub fn led_writes(state: LedState, leds: LedSettings) -> Vec<(String, String)> {
    let mut writes: Vec<(String, String)> = DARK
        .iter()
        .map(|z| (format!("effect_{z}"), EFFECT_OFF.to_string()))
        .collect();
    match led_colour(state).filter(|_| leds.on) {
        Some(colour) => {
            writes.push(("max_scale_f1f2".to_string(), leds.scale().to_string()));
            for z in BUTTONS {
                writes.push((format!("effect_rgb_hex_{z}"), format!("{colour} ")));
                writes.push((format!("effect_duration_{z}"), DURATION_MS.to_string()));
                writes.push((format!("effect_cycles_{z}"), ENDLESS.to_string()));
                writes.push((format!("effect_{z}"), leds.effect.code().to_string()));
            }
        }
        None => {
            for z in BUTTONS {
                writes.push((format!("effect_{z}"), EFFECT_OFF.to_string()));
            }
        }
    }
    writes.push(("effect_enable".to_string(), "1".to_string()));
    writes
}

pub(crate) struct LedAnim {
    dir: PathBuf,
    leds: LedSettings,
    state: Option<LedState>,
    failed: bool,
}

impl LedAnim {
    pub(crate) fn at(sysfs: &Path) -> Self {
        LedAnim {
            dir: sysfs.join(LED_ANIM),
            leds: LedSettings::default(),
            state: None,
            failed: false,
        }
    }

    pub(crate) fn show(&mut self, state: LedState) {
        self.state = Some(state);
        self.write();
    }

    pub(crate) fn set_settings(&mut self, leds: LedSettings) {
        self.leds = leds;
        self.write();
    }

    fn write(&mut self) {
        let Some(state) = self.state else {
            return;
        };
        for (file, value) in led_writes(state, self.leds) {
            if let Err(e) = fs::write(self.dir.join(&file), value) {
                if !self.failed {
                    eprintln!("slot: leds {file}: {e}");
                    self.failed = true;
                }
            }
        }
    }
}
