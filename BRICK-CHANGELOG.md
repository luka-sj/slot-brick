# slot-brick changelog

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
