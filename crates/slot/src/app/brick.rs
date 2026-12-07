use slot_ui::HudKind;

use super::App;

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
}
