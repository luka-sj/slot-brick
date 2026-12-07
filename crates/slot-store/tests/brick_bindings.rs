#![cfg(feature = "brick")]

use slot_store::{
    read_shortcuts, write_shortcuts, Binding, Device, Modifier, Shortcut, ShortcutKeys,
};

fn card() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    d
}

#[test]
fn the_pills_are_l3_and_r3() {
    assert_eq!((Device::L3.key(), Device::L3.label()), ("l3", "L3"));
    assert_eq!((Device::R3.key(), Device::R3.label()), ("r3", "R3"));
    assert!(Device::ALL.contains(&Device::L3));
    assert!(Device::ALL.contains(&Device::R3));
    assert_eq!(Binding::text(Binding::plain(Device::L3)), "L3");
    assert_eq!(
        Binding::text(Binding::with(Modifier::Select, Device::R3)),
        "SEL+R3"
    );
}

#[test]
fn the_pills_round_trip_through_the_shortcuts_file() {
    let d = card();
    let mut keys = ShortcutKeys::default();
    keys.set(Shortcut::Rewind, Binding::plain(Device::R3));
    keys.set(Shortcut::FastForwardToggle, Binding::plain(Device::L3));
    keys.set(
        Shortcut::SaveState,
        Binding::with(Modifier::Select, Device::L3),
    );
    keys.set(Shortcut::Screenshot, Binding::pair(Device::R3, Device::L3));
    write_shortcuts(d.path(), &keys).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config").join("shortcuts.txt")).unwrap();
    assert!(text.contains("rewind=r3\n"), "{text}");
    assert!(text.contains("fast_forward_toggle=l3\n"), "{text}");
    assert!(text.contains("save_state=select+l3\n"), "{text}");
    assert_eq!(read_shortcuts(d.path()), keys);
}

#[test]
fn a_hand_written_pill_reads_in_any_case() {
    let d = card();
    std::fs::write(
        d.path().join("Config").join("shortcuts.txt"),
        "rewind = R3\nfast_forward_toggle=L3\n",
    )
    .unwrap();
    let keys = read_shortcuts(d.path());
    assert_eq!(keys.get(Shortcut::Rewind), Binding::plain(Device::R3));
    assert_eq!(
        keys.get(Shortcut::FastForwardToggle),
        Binding::plain(Device::L3)
    );
}

#[test]
fn rewind_starts_on_l3_and_the_fast_forward_toggle_on_r3() {
    let d = card();
    for keys in [ShortcutKeys::default(), read_shortcuts(d.path())] {
        assert_eq!(keys.get(Shortcut::Rewind), Binding::plain(Device::L3));
        assert_eq!(
            keys.get(Shortcut::FastForwardToggle),
            Binding::plain(Device::R3)
        );
        assert_eq!(keys.get(Shortcut::FastForward), Binding::plain(Device::R2));
        for s in Shortcut::ALL {
            assert_ne!(
                keys.get(s),
                Binding::plain(Device::L2),
                "{s:?} starts on L2"
            );
        }
    }
}
