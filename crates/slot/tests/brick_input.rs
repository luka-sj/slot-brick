#![cfg(feature = "brick")]

use std::collections::HashSet;

use slot::input::{
    btn_device, device_btn, fn_change, input_cfg, pin_changes, Buttons, Pins, BRICK_PINS, FN_PIN,
};
use slot_input::{Btn, RawEvent};
use slot_store::Device;

struct Fake([u32; 8]);

impl Fake {
    fn idle() -> Self {
        Self([u32::MAX; 8])
    }

    fn press(&mut self, pin: u32) {
        self.0[(pin / 32) as usize] &= !(1 << (pin % 32));
    }

    fn release(&mut self, pin: u32) {
        self.0[(pin / 32) as usize] |= 1 << (pin % 32);
    }
}

impl Pins for Fake {
    fn data(&self, bank: usize) -> u32 {
        self.0[bank]
    }
}

fn pin(btn: Btn) -> u32 {
    BRICK_PINS.iter().find(|(_, b)| *b == btn).unwrap().0
}

#[test]
fn idle_pins_give_no_events() {
    let mut buttons = Buttons::default();
    assert!(buttons.step(&Fake::idle()).is_empty());
    assert!(buttons.step(&Fake::idle()).is_empty());
}

#[test]
fn a_press_gives_one_down_and_a_release_one_up() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(pin(Btn::A));
    assert_eq!(buttons.step(&pins), vec![RawEvent::Down(Btn::A)]);
    pins.release(pin(Btn::A));
    assert_eq!(buttons.step(&pins), vec![RawEvent::Up(Btn::A)]);
    assert!(buttons.step(&pins).is_empty());
}

#[test]
fn buttons_in_different_banks_change_together() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(pin(Btn::L1));
    pins.press(pin(Btn::Up));
    pins.press(pin(Btn::Start));
    let events = buttons.step(&pins);
    assert_eq!(events.len(), 3);
    for btn in [Btn::L1, Btn::Up, Btn::Start] {
        assert!(events.contains(&RawEvent::Down(btn)));
    }
    pins.release(pin(Btn::L1));
    pins.release(pin(Btn::Start));
    let events = buttons.step(&pins);
    assert_eq!(events.len(), 2);
    assert!(events.contains(&RawEvent::Up(Btn::L1)));
    assert!(events.contains(&RawEvent::Up(Btn::Start)));
}

#[test]
fn holding_gives_no_repeat() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(pin(Btn::Right));
    assert_eq!(buttons.step(&pins).len(), 1);
    for _ in 0..5 {
        assert!(buttons.step(&pins).is_empty());
    }
}

#[test]
fn a_button_held_at_the_first_step_gives_a_down() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(pin(Btn::Menu));
    assert_eq!(buttons.step(&pins), vec![RawEvent::Down(Btn::Menu)]);
}

#[test]
fn the_kid_unlock_chord_held_at_open_is_read_from_the_pins() {
    let mut pins = Fake::idle();
    assert!(Buttons::held(&pins).is_empty());
    for btn in [Btn::Start, Btn::Select, Btn::L2, Btn::R2] {
        pins.press(pin(btn));
    }
    assert!(slot::kid::unlock_chord(&Buttons::held(&pins)));
}

#[test]
fn every_pin_is_a_distinct_button_inside_the_page() {
    let btns: HashSet<_> = BRICK_PINS.iter().map(|(_, b)| format!("{b:?}")).collect();
    assert_eq!(btns.len(), BRICK_PINS.len());
    let pins: HashSet<_> = BRICK_PINS.iter().map(|(p, _)| *p).collect();
    assert_eq!(pins.len(), BRICK_PINS.len());
    for (pin, _) in BRICK_PINS {
        let bank = (pin / 32) as usize;
        assert!(bank * 0x24 + 0x10 + 4 <= 4096, "pin {pin}");
    }
}

#[test]
fn pin_changes_names_every_pin_that_moved() {
    let before = [u32::MAX; 8];
    let mut after = before;
    after[7] &= !(1 << 19);
    after[1] &= !(1 << 2);
    assert_eq!(
        pin_changes(&before, &after),
        vec![(34, false), (243, false)]
    );
    assert_eq!(pin_changes(&after, &before), vec![(34, true), (243, true)]);
    assert!(pin_changes(&before, &before).is_empty());
}

#[test]
fn the_pills_give_l3_and_r3() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(236);
    assert_eq!(buttons.step(&pins), vec![RawEvent::Down(Btn::L3)]);
    pins.press(237);
    assert_eq!(buttons.step(&pins), vec![RawEvent::Down(Btn::R3)]);
    pins.release(236);
    pins.release(237);
    let events = buttons.step(&pins);
    assert_eq!(events.len(), 2);
    assert!(events.contains(&RawEvent::Up(Btn::L3)));
    assert!(events.contains(&RawEvent::Up(Btn::R3)));
}

#[test]
fn the_pills_are_bindable_buttons() {
    assert_eq!(btn_device(Btn::L3), Some(Device::L3));
    assert_eq!(btn_device(Btn::R3), Some(Device::R3));
    assert_eq!(device_btn(Device::L3), Btn::L3);
    assert_eq!(device_btn(Device::R3), Btn::R3);
}

#[test]
fn a_disabled_pin_is_set_to_input_and_its_neighbours_kept() {
    assert_eq!(input_cfg(0x7777_7777, 236), Some(0x7770_7777));
    assert_eq!(input_cfg(0x7770_7777, 237), Some(0x7700_7777));
    assert_eq!(input_cfg(0x7777_7777, 243), Some(0x7777_0777));
    assert_eq!(input_cfg(0x1234_5678, 32), Some(0x1234_5670));
    assert_eq!(input_cfg(0x1234_5678, 39), Some(0x0234_5678));
}

#[test]
fn a_pin_already_in_input_is_left_alone() {
    assert_eq!(input_cfg(0x7770_7777, 236), None);
    assert_eq!(input_cfg(0, 243), None);
    assert_eq!(input_cfg(0xffff_0fff, 243), None);
}

#[test]
fn the_fn_switch_reports_its_first_reading_then_only_changes() {
    let mut fn_on = None;
    let mut pins = Fake::idle();
    assert_eq!(fn_change(&mut fn_on, &pins), Some((true, false)));
    assert_eq!(fn_change(&mut fn_on, &pins), None);
    pins.press(FN_PIN);
    assert_eq!(fn_change(&mut fn_on, &pins), Some((false, true)));
    assert_eq!(fn_change(&mut fn_on, &pins), None);
    pins.release(FN_PIN);
    assert_eq!(fn_change(&mut fn_on, &pins), Some((true, true)));
}

#[test]
fn the_fn_switch_starting_back_is_sound_on() {
    let mut fn_on = None;
    let mut pins = Fake::idle();
    pins.press(FN_PIN);
    assert_eq!(fn_change(&mut fn_on, &pins), Some((false, false)));
    assert_eq!(fn_change(&mut fn_on, &pins), None);
}

#[test]
fn the_fn_switch_is_no_button() {
    let mut buttons = Buttons::default();
    let mut pins = Fake::idle();
    pins.press(FN_PIN);
    assert!(buttons.step(&pins).is_empty());
    assert!(BRICK_PINS.iter().all(|(pin, _)| *pin != FN_PIN));
}
