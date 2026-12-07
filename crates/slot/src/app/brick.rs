use std::collections::HashSet;
use std::path::Path;

use slot_power::{LedEffect, LedSettings, LED_STEPS};
use slot_store::{atomic_write, CONFIG_DIR};
use slot_ui::{HudKind, Millis, QuickRow, QuickValue, TexId};

use super::{bios_of, App, GameMenu, LinkRow, Phase};
use crate::ble::Heard;
use crate::invite::{best_host, worth_a_look, Advert, Spot};
use crate::invite_card::NO_NAME;
use crate::link_start::LinkFail;
use crate::wifi::brick::{reaches, TOP_FREQ_MHZ};

const LEDS_FILE: &str = "leds.txt";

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

impl App {
    pub fn set_fn_mute(&mut self, on: bool, moved: bool) {
        self.fn_muted = on;
        if !moved {
            return;
        }
        let now = self.now();
        self.hud
            .show(HudKind::Volume, self.output_volume(), self.muted(), now);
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
