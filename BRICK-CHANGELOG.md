# slot-brick changelog

## [1.16.0.5]

- Game Boy, Game Boy Color and GBA saves are now `.srm` files, the same as RetroArch's, so
  Syncthing can keep one save in step between the Brick and devices that run RetroArch. Games
  with a clock keep it beside the save in an `.rtc` file.
- An existing `.sav` is turned into `.srm` when you open its game, and the original stays beside
  it as `.sav.old`. A `.sav` you copy over later replaces the game's `.srm`, which is kept as
  `.srm.old`.
- When a save has changed since you last played, for example because it synced from another
  device, the game starts from that save instead of the old resume point. The old resume point is
  kept in the game's states folder as `resume-refused`.
- Use the same ROM on every device you sync. A save only loads with the ROM it was made with.
- Versions before 1.16.0.5 don't read `.srm` saves. If you go back to one, rename the game's
  `.sav.old` to `.sav`; anything you saved since the update is only in the `.srm`.

## [1.16.0.4]

- Syncthing now comes with slot-brick, to keep folders such as your saves in step with your
  other devices. It's off until you turn it on in Settings → Tools → Syncthing, which then shows
  a QR code and the address of Syncthing's web page, where you pair devices and pick folders.
- Syncthing runs while you're on the shelf and in the menus, and stops while you play and while
  the Brick sleeps. Its settings stay on the Brick's internal storage, so changing cards keeps
  the pairing.
- Syncthing's web page has no password at first. Set one in its Settings → GUI.
- Game Boy and Game Boy Color games stay at their normal size while a full-screen overlay is
  picked, because the overlay doesn't stretch with them. L1, R1 and the Stretch row come back
  when the overlay is off. Tile overlays still stretch.
- Carts at the screen edges now slide in and out smoothly when you scroll the shelf, instead of
  popping in late or blinking out, also while holding Left or Right.
- The download is bigger, about 26 MB, because Syncthing is included.

## [1.16.0.3]

- slot-brick now runs on the firmware the Brick comes with. Unpack the new
  `slot-v1.16.0.3-brick-card.zip` onto a FAT32 card and the Brick starts straight into slot
  whenever the card is in; the README has the steps.
- To go back to TrimUI's menu, create an empty `UNINSTALL` file in the card's `Slot` folder and
  restart the Brick.

## [1.16.0.2]

- GBA and Game Boy games no longer slow down or drop in pitch. The processor now runs at full
  speed while a game is open, and when the Brick misses a screen refresh the game skips one
  frame instead of slowing down.
- mGBA, the emulator for GBA and Game Boy games, is now built for the Brick's processor
  (Cortex-A53), as gpSP already was.
- Link play no longer needs `fw_xr829_bt.bin` copied into `Slot/BIOS`: slot-brick now comes with
  it, taken unchanged from TrimUI's Brick firmware 1.1.1. A copy already in `Slot/BIOS` is no
  longer needed.

## [1.16.0.1]

The first slot-brick release: slot 1.16.0 on the TrimUI Brick (not the
Brick Pro), for Slot OS.

- Runs on the Brick's 1024x768 screen, with slot's screen settings
  (scaling, shaders, frame blending, colour).
- Every button works, including the two small buttons under the
  screen (L3 rewinds, R3 toggles fast-forward; both can be rebound
  in Settings).
- The FN switch is a night mode: flipped, it mutes, turns the lights
  off, dims the screen three steps and warms its colour. Flipping it
  back restores them.
- Power puts the Brick to sleep and wakes it.
- Wi-Fi: join networks and see signal strength.
- Link play over Bluetooth: the Brick hosts and other slot devices
  join it. It can't join a game hosted on 5 GHz Wi-Fi, which other
  slot devices use, and says so. Link play needs `fw_xr829_bt.bin`
  (from TrimUI's Brick firmware) in the `Slot/BIOS` folder.
- The lights: an LEDs page in Settings. The two small buttons show
  the battery (green, orange while charging, red when low), and the
  top light and shoulders can each have a colour too. Brightness and
  a breathing effect apply to all of them.
- Check for Updates installs new slot-brick releases.
- Not yet: setting the clock over the internet.
