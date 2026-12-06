#![cfg(feature = "brick")]

use std::collections::HashSet;

use slot::input::{pin_changes, Buttons, Pins, BRICK_PINS};
use slot_input::{Btn, RawEvent};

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
