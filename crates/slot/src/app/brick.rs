use std::collections::HashSet;

use slot_ui::{HudKind, Millis, TexId};

use super::{bios_of, App, GameMenu, LinkRow};
use crate::ble::Heard;
use crate::invite::{best_host, worth_a_look, Advert, Spot};
use crate::invite_card::NO_NAME;
use crate::link_start::LinkFail;
use crate::wifi::brick::{reaches, TOP_FREQ_MHZ};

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
