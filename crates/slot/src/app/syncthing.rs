use std::path::Path;

use slot_store::{atomic_write, CONFIG_DIR};

use super::{App, Phase};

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
}
