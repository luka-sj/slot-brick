use slot_ui::QuickRow;

#[cfg(feature = "brick")]
use slot_ui::QuickValue;

fn main_labels() -> Vec<&'static str> {
    QuickRow::MAIN.iter().map(|r| r.label()).collect()
}

#[cfg(not(feature = "brick"))]
#[test]
fn without_brick_the_main_menu_is_upstreams() {
    assert_eq!(
        main_labels(),
        ["Shelf", "Gameplay", "Controls", "Screen", "Tools", "System"]
    );
}

#[cfg(feature = "brick")]
#[test]
fn the_main_menu_has_leds_between_screen_and_tools() {
    assert_eq!(
        main_labels(),
        ["Shelf", "Gameplay", "Controls", "Screen", "LEDs", "Tools", "System"]
    );
    assert!(QuickRow::Leds.opens());
    assert!(QuickRow::Leds.centred());
    assert_eq!(QuickRow::Leds.child(), Some(QuickRow::LedPower));
}

#[cfg(feature = "brick")]
#[test]
fn the_leds_page_lists_power_brightness_and_effect() {
    assert_eq!(
        QuickRow::LEDS,
        [
            QuickRow::LedPower,
            QuickRow::LedBrightness,
            QuickRow::LedEffect
        ]
    );
    let labels: Vec<&str> = QuickRow::LEDS.iter().map(|r| r.label()).collect();
    assert_eq!(labels, ["LEDs", "Brightness", "Effect"]);
    for row in QuickRow::LEDS {
        assert_eq!(row.page(), QuickRow::LEDS);
        assert_eq!(row.parent(), Some(QuickRow::Leds));
        assert!(!row.opens(), "{row:?} changes a value, it does not open");
        assert!(!row.centred());
        assert!(!row.binds());
    }
    assert_eq!(QuickRow::LedPower.up(&[]), QuickRow::LedEffect);
    assert_eq!(QuickRow::LedEffect.down(&[]), QuickRow::LedPower);
}

#[cfg(feature = "brick")]
#[test]
fn the_effect_values_read_static_and_breathing() {
    assert_eq!(QuickValue::Static.text(), "Static");
    assert_eq!(QuickValue::Breathing.text(), "Breathing");
    let n = QuickValue::ALL.len();
    assert_eq!(
        QuickValue::ALL[n - 2..],
        [QuickValue::Static, QuickValue::Breathing]
    );
    for (i, value) in QuickValue::ALL.iter().enumerate() {
        assert_eq!(value.index(), i);
    }
}

#[cfg(feature = "brick")]
#[test]
fn the_led_rows_sit_in_all_at_their_own_index() {
    for row in [
        QuickRow::Leds,
        QuickRow::LedPower,
        QuickRow::LedBrightness,
        QuickRow::LedEffect,
    ] {
        assert_eq!(QuickRow::ALL[row.index()], row);
    }
}
