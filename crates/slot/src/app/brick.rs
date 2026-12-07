use std::collections::HashSet;
use std::path::{Path, PathBuf};

use slot_power::{LedColour, LedEffect, LedSettings, LED_STEPS};
use slot_store::{atomic_write, SlotState, BLUE_LIGHT_MAX, BRIGHTNESS_MAX, CONFIG_DIR, DIM_MAX};
use slot_ui::{HudKind, Millis, QuickRow, QuickValue, TexId};

use super::{bios_of, up, App, GameMenu, LinkRow, Phase};
use crate::ble::Heard;
use crate::invite::{best_host, worth_a_look, Advert, Spot};
use crate::invite_card::NO_NAME;
use crate::link_start::LinkFail;
use crate::wifi::brick::{reaches, TOP_FREQ_MHZ};

const LEDS_FILE: &str = "leds.txt";
const NIGHT_FILE: &str = "night.txt";
const NIGHT_STEPS: usize = 3;
const NIGHT_WARMTH: u8 = 3;

#[derive(Default)]
pub struct Link {
    host: String,
    face: Option<(TexId, u32, u32)>,
}

impl Link {
    pub fn face(&self) -> Option<(TexId, u32, u32)> {
        self.face
    }
}

struct Day {
    brightness: u8,
    dim: u8,
    blue_light: u8,
}

impl Day {
    fn of(s: &SlotState) -> Self {
        Day {
            brightness: s.brightness,
            dim: s.dim,
            blue_light: s.blue_light,
        }
    }

    fn text(&self) -> String {
        format!(
            "brightness={}\ndim={}\nblue_light={}\n",
            self.brightness, self.dim, self.blue_light
        )
    }

    fn parse(text: &str) -> Option<Self> {
        let mut values = [None; 3];
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (at, max) = match key.trim() {
                "brightness" => (0, BRIGHTNESS_MAX),
                "dim" => (1, DIM_MAX),
                "blue_light" => (2, BLUE_LIGHT_MAX),
                _ => continue,
            };
            values[at] = value.trim().parse().ok().filter(|v| *v <= max);
        }
        let [Some(brightness), Some(dim), Some(blue_light)] = values else {
            return None;
        };
        Some(Day {
            brightness,
            dim,
            blue_light,
        })
    }
}

impl App {
    pub fn set_fn_mute(&mut self, on: bool, moved: bool) {
        self.fn_muted = on;
        if let Some(file) = self.night_file() {
            match (on, file.exists()) {
                (true, saved) if moved || !saved => self.begin_night(&file),
                (false, true) => self.end_night(&file),
                _ => {}
            }
        }
        self.show_leds();
        if !moved {
            return;
        }
        let now = self.now();
        self.hud
            .show(HudKind::Volume, self.output_volume(), self.muted(), now);
    }

    fn night_file(&self) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join(CONFIG_DIR).join(NIGHT_FILE))
    }

    fn begin_night(&mut self, file: &Path) {
        let written = atomic_write(file, Day::of(&self.state).text().as_bytes());
        if let Err(e) = &written {
            eprintln!("slot: night: {e}");
        }
        self.card_writes.wrote("night", &written);
        if written.is_err() {
            return;
        }
        for _ in 0..NIGHT_STEPS {
            self.step_brightness(false);
        }
        let warmer = up(self.state.blue_light, NIGHT_WARMTH, BLUE_LIGHT_MAX);
        self.set_level(HudKind::BlueLight, warmer);
    }

    fn end_night(&mut self, file: &Path) {
        let text = std::fs::read_to_string(file).ok();
        match text.as_deref().and_then(Day::parse) {
            Some(day) => {
                self.state.dim = day.dim;
                self.set_level(HudKind::Brightness, day.brightness);
                self.set_level(HudKind::BlueLight, day.blue_light);
                self.persist();
            }
            None => eprintln!("slot: night: {} unreadable", file.display()),
        }
        if let Err(e) = std::fs::remove_file(file) {
            eprintln!("slot: night: {e}");
        }
    }

    pub fn brick_link_lines(&self) -> Option<Vec<String>> {
        match self.game_menu? {
            GameMenu::Failed {
                fail: fail @ (LinkFail::FiveGhz | LinkFail::Firmware),
                ..
            } => Some(crate::brick::link::sentences(fail, &self.brick_link.host)),
            _ => None,
        }
    }

    pub fn set_brick_link_face(&mut self, face: (TexId, u32, u32)) {
        self.brick_link.face = Some(face);
    }

    pub(super) fn no_firmware(&mut self, role: LinkRow) -> bool {
        let Err(e) = self.ble.firmware() else {
            return false;
        };
        eprintln!("slot: bt: {e}");
        self.fail_link(role, LinkFail::Firmware);
        true
    }

    pub(super) fn host_out_of_reach(&mut self, clock: Millis) -> bool {
        let Some(heard) = self.far_host(clock) else {
            return false;
        };
        if !self.named_or_waited(&heard, clock) {
            return false;
        }
        let host = match heard.nickname.as_deref() {
            Some(name) if !name.trim().is_empty() => name,
            _ => NO_NAME,
        };
        eprintln!(
            "slot: invite: {host:?} hosts on {} MHz, which the Brick cannot join",
            heard.advert.freq_mhz
        );
        self.brick_link.host = host.to_string();
        self.ble_off();
        self.fail_link(LinkRow::Join, LinkFail::FiveGhz);
        true
    }

    fn far_host(&self, clock: Millis) -> Option<Heard> {
        let cart = self.seated_cart()?;
        let (crc, bios) = self.game_known()?;
        let spot = Spot::Playing {
            platform: cart.platform.hardware(),
            crc: *crc,
        };
        let ignored = HashSet::new();
        best_host(
            &self.heard,
            |a| {
                let near = Advert {
                    freq_mhz: TOP_FREQ_MHZ,
                    ..*a
                };
                !reaches(a.freq_mhz) && worth_a_look(&near, &spot, &ignored, bios_of(bios, a.core))
            },
            clock,
        )
        .cloned()
    }

    pub(super) fn load_leds(&mut self, root: &Path) {
        self.brick_leds = std::fs::read_to_string(root.join(CONFIG_DIR).join(LEDS_FILE))
            .map_or_else(|_| LedSettings::default(), |text| LedSettings::parse(&text));
    }

    pub(super) fn show_leds(&mut self) {
        let state = self.led_state();
        self.set_led(state);
    }

    pub(super) fn led_value(&self, row: QuickRow) -> Option<QuickValue> {
        let leds = self.brick_leds;
        match row {
            QuickRow::LedPower => Some(QuickValue::flag(leds.on)),
            QuickRow::LedBrightness => Some(QuickValue::level(leds.brightness)),
            QuickRow::LedEffect => Some(match leds.effect {
                LedEffect::Static => QuickValue::Static,
                LedEffect::Breathing => QuickValue::Breathing,
            }),
            QuickRow::LedTop => Some(colour_value(leds.top)),
            QuickRow::LedButtons => Some(colour_value(leds.buttons)),
            QuickRow::LedShoulders => Some(colour_value(leds.shoulders)),
            _ => None,
        }
    }

    pub(super) fn open_led_row(&mut self, row: QuickRow) {
        if let Some(row) = row.child() {
            let row = row.shown(&self.hidden_rows())[0];
            self.phase = Phase::QuickMenu { row };
        }
    }

    pub(super) fn step_leds(&mut self, row: QuickRow, right: bool) {
        let mut leds = self.brick_leds;
        match (row, right) {
            (QuickRow::LedPower, _) => leds.on = !leds.on,
            (QuickRow::LedBrightness, true) => {
                leds.brightness = leds.brightness.saturating_add(1).min(LED_STEPS);
            }
            (QuickRow::LedBrightness, false) => {
                leds.brightness = leds.brightness.saturating_sub(1).max(1);
            }
            (QuickRow::LedEffect, _) => {
                leds.effect = match leds.effect {
                    LedEffect::Static => LedEffect::Breathing,
                    LedEffect::Breathing => LedEffect::Static,
                };
            }
            (QuickRow::LedTop, _) => leds.top = cycle_colour(leds.top, right),
            (QuickRow::LedButtons, _) => leds.buttons = cycle_colour(leds.buttons, right),
            (QuickRow::LedShoulders, _) => leds.shoulders = cycle_colour(leds.shoulders, right),
            _ => return,
        }
        if leds == self.brick_leds {
            return;
        }
        self.brick_leds = leds;
        if let Some(power) = self.power.as_mut() {
            power.set_led_settings(leds);
        }
        let Some(root) = &self.root else {
            return;
        };
        let written = atomic_write(
            &root.join(CONFIG_DIR).join(LEDS_FILE),
            leds.text().as_bytes(),
        );
        if let Err(e) = &written {
            eprintln!("slot: leds: {e}");
        }
        self.card_writes.wrote("leds", &written);
    }

    fn fail_link(&mut self, role: LinkRow, fail: LinkFail) {
        let (role, worked) = self.working_role(role.client_id());
        self.game_menu = Some(GameMenu::Failed {
            role,
            fail,
            worked,
            since: self.now(),
        });
    }
}

fn colour_value(colour: LedColour) -> QuickValue {
    match colour {
        LedColour::Off => QuickValue::Off,
        LedColour::Battery => QuickValue::Battery,
        LedColour::White => QuickValue::White,
        LedColour::Red => QuickValue::Red,
        LedColour::Orange => QuickValue::Orange,
        LedColour::Yellow => QuickValue::Yellow,
        LedColour::Green => QuickValue::Green,
        LedColour::Cyan => QuickValue::Cyan,
        LedColour::Blue => QuickValue::Blue,
        LedColour::Purple => QuickValue::Purple,
        LedColour::Pink => QuickValue::Pink,
    }
}

fn cycle_colour(colour: LedColour, right: bool) -> LedColour {
    let choices = LedColour::ALL;
    let at = choices.iter().position(|&c| c == colour).unwrap_or(0);
    let n = choices.len();
    choices[if right {
        (at + 1) % n
    } else {
        (at + n - 1) % n
    }]
}
