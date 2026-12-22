use std::path::Path;

use slot_input::{Action, Btn};
use slot_store::{atomic_write, CONFIG_DIR};
use slot_ui::{QuickRow, TexId};

use super::{App, NetLegends, NetNotice, PairView, Phase, UpdateState};

const SWITCH_FILE: &str = "syncthing.txt";

#[derive(Default)]
pub struct Syncthing {
    on_card: bool,
    on: bool,
    running: bool,
}

impl App {
    pub(super) fn load_syncthing(&mut self, root: &Path) {
        self.syncthing.on_card = root.join(crate::syncthing::START).is_file();
        self.syncthing.on = std::fs::read_to_string(root.join(CONFIG_DIR).join(SWITCH_FILE))
            .is_ok_and(|text| text.trim() == "on");
    }

    pub fn syncthing_wanted(&self) -> bool {
        self.syncthing.on_card
            && self.syncthing.on
            && !matches!(
                self.phase,
                Phase::Inserting { .. }
                    | Phase::Playing { .. }
                    | Phase::Ejecting { .. }
                    | Phase::Polaroids { .. }
                    | Phase::Doze { .. }
            )
    }

    pub fn syncthing_on(&self) -> bool {
        self.syncthing.on
    }

    pub fn syncthing_running(&self) -> bool {
        self.syncthing.running
    }

    pub fn set_syncthing_running(&mut self, running: bool) {
        self.syncthing.running = running;
    }

    pub fn set_syncthing_on(&mut self, on: bool) {
        self.syncthing.on = on;
        let Some(root) = &self.root else {
            return;
        };
        let text = if on { "on\n" } else { "off\n" };
        let written = atomic_write(&root.join(CONFIG_DIR).join(SWITCH_FILE), text.as_bytes());
        if let Err(e) = &written {
            eprintln!("slot: syncthing: {e}");
        }
        self.card_writes.wrote("syncthing", &written);
    }

    pub(super) fn hide_syncthing(&self, hidden: &mut Vec<QuickRow>) {
        if !self.syncthing.on_card {
            hidden.push(QuickRow::Syncthing);
        }
    }

    pub(super) fn syncthing_input(&mut self, action: Action) {
        match action {
            Action::GbaDown(Btn::A) => self.set_syncthing_on(!self.syncthing.on),
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Syncthing,
                }
            }
            _ => {}
        }
    }

    pub(super) fn syncthing_view(&self) -> PairView {
        use slot_ui::PairSlot::*;
        if !self.syncthing.on {
            return PairView {
                url: None,
                lines: vec![(Scan, "Syncthing".into()), (Phone, "is off".into())],
            };
        }
        let Some(ip) = &self.wifi().status.ip else {
            return PairView {
                url: None,
                lines: vec![(Scan, "No network".into())],
            };
        };
        let address = format!("{ip}:{}", crate::syncthing::GUI_PORT);
        let status = if self.syncthing.running {
            "Running"
        } else {
            "Not running"
        };
        PairView {
            url: Some(format!("http://{address}")),
            lines: vec![
                (Scan, "Scan with".into()),
                (Phone, "Your phone".into()),
                (Enter, "Or go to".into()),
                (Code, address),
                (Status, status.into()),
            ],
        }
    }

    pub(super) fn syncthing_legends(
        &self,
        net: &NetLegends,
        light: usize,
    ) -> Option<[(TexId, u32); 2]> {
        if !matches!(self.phase, Phase::Syncthing) {
            return None;
        }
        let toggle = if self.syncthing.on {
            net.turn_off
        } else {
            net.turn_on
        };
        Some([net.back[light], toggle[light]])
    }

    pub(super) fn leave_syncthing_without_wifi(&mut self) {
        if matches!(self.phase, Phase::Syncthing) && self.update.is_none() && !self.wifi_up() {
            self.phase = Phase::QuickMenu {
                row: QuickRow::Syncthing,
            };
            self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
        }
    }
}
