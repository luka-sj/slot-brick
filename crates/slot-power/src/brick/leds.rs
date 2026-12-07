use crate::LedState;
use std::fs;
use std::path::{Path, PathBuf};

const LED_ANIM: &str = "class/led_anim";

const SHOULDER_SIDES: [&str; 2] = ["l", "r"];

const SCALES: [&str; 3] = ["max_scale", "max_scale_f1f2", "max_scale_lr"];

const EFFECT_OFF: u8 = 0;

const EFFECT_BREATH: u8 = 2;

const EFFECT_STATIC: u8 = 4;

const DURATION_MS: u32 = 2000;

const ENDLESS: i32 = -1;

const BLACK: &str = "000000";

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
pub enum LedColour {
    Off,
    Battery,
    White,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
}

impl LedColour {
    pub const ALL: [LedColour; 11] = [
        LedColour::Off,
        LedColour::Battery,
        LedColour::White,
        LedColour::Red,
        LedColour::Orange,
        LedColour::Yellow,
        LedColour::Green,
        LedColour::Cyan,
        LedColour::Blue,
        LedColour::Purple,
        LedColour::Pink,
    ];

    pub fn key(self) -> &'static str {
        match self {
            LedColour::Off => "off",
            LedColour::Battery => "battery",
            LedColour::White => "white",
            LedColour::Red => "red",
            LedColour::Orange => "orange",
            LedColour::Yellow => "yellow",
            LedColour::Green => "green",
            LedColour::Cyan => "cyan",
            LedColour::Blue => "blue",
            LedColour::Purple => "purple",
            LedColour::Pink => "pink",
        }
    }

    pub fn hex(self, state: LedState) -> Option<&'static str> {
        match self {
            LedColour::Off => None,
            LedColour::Battery => led_colour(state),
            LedColour::White => Some("FFFFFF"),
            LedColour::Red => Some("FF0000"),
            LedColour::Orange => Some("FF8C00"),
            LedColour::Yellow => Some("FFFF00"),
            LedColour::Green => Some("00FF00"),
            LedColour::Cyan => Some("00FFFF"),
            LedColour::Blue => Some("0000FF"),
            LedColour::Purple => Some("8000FF"),
            LedColour::Pink => Some("FF2080"),
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        LedColour::ALL.into_iter().find(|c| c.key() == key)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct LedSettings {
    pub on: bool,
    pub brightness: u8,
    pub effect: LedEffect,
    pub top: LedColour,
    pub buttons: LedColour,
    pub shoulders: LedColour,
}

impl Default for LedSettings {
    fn default() -> Self {
        LedSettings {
            on: true,
            brightness: 7,
            effect: LedEffect::Static,
            top: LedColour::Off,
            buttons: LedColour::Battery,
            shoulders: LedColour::Off,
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
                ("top", c) => leds.top = LedColour::from_key(c).unwrap_or(leds.top),
                ("buttons", c) => leds.buttons = LedColour::from_key(c).unwrap_or(leds.buttons),
                ("shoulders", c) => {
                    leds.shoulders = LedColour::from_key(c).unwrap_or(leds.shoulders);
                }
                _ => {}
            }
        }
        leds
    }

    pub fn text(&self) -> String {
        format!(
            "on={}\nbrightness={}\neffect={}\ntop={}\nbuttons={}\nshoulders={}\n",
            u8::from(self.on),
            self.brightness,
            self.effect.key(),
            self.top.key(),
            self.buttons.key(),
            self.shoulders.key()
        )
    }

    pub fn scale(&self) -> u8 {
        self.brightness.clamp(1, LED_STEPS) * SCALE_STEP
    }

    fn zones(&self) -> [(&'static str, LedColour); 4] {
        [
            ("m", self.top),
            ("f1", self.buttons),
            ("f2", self.buttons),
            ("lr", self.shoulders),
        ]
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
    let mut writes: Vec<(String, String)> = SHOULDER_SIDES
        .iter()
        .map(|z| (format!("effect_{z}"), EFFECT_OFF.to_string()))
        .collect();
    let scale = leds.scale().to_string();
    writes.extend(SCALES.iter().map(|f| (f.to_string(), scale.clone())));
    for (z, colour) in leds.zones() {
        let lit = colour
            .hex(state)
            .filter(|_| leds.on && state != LedState::Off);
        let (rgb, effect) = match lit {
            Some(rgb) => (rgb, leds.effect.code()),
            None => (BLACK, EFFECT_STATIC),
        };
        writes.push((format!("effect_rgb_hex_{z}"), format!("{rgb} ")));
        writes.push((format!("effect_duration_{z}"), DURATION_MS.to_string()));
        writes.push((format!("effect_cycles_{z}"), ENDLESS.to_string()));
        writes.push((format!("effect_{z}"), effect.to_string()));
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
