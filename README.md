<div align="center">

<img align="top" src=".github/resources/hero-brick.webp" width="100%" alt="slot-brick. A bespoke, Game Boy-centric frontend for the TrimUI Brick.">

</div>

---

# slot-brick: slot on the TrimUI Brick

> [!IMPORTANT]
> This is an unofficial fork of [slot](https://github.com/slot-cfw/slot) that ports it to the
> **TrimUI Brick** (not the Brick Pro). Please don't report problems with this fork to the slot
> project: open an issue here instead.

**The goal** is the same slot, on the Brick's 4:3 1024×768 screen. Only what the Brick's hardware
needs changes: the screen, the GPU, the buttons, power and sleep, Wi-Fi, Bluetooth and the lights.
There are no extra systems, so it stays a port of slot. The Brick extras are a settings page for
the lights, a night mode on the FN switch, and Syncthing, built in and off until you turn it on.

**How it's built.** Everything for the Brick sits behind a `brick` build feature, the same way slot
handles the RG DS+. The fork follows slot's 1.16 releases, the last ones that run on 4:3 screens,
and keeps their screen settings. A release is numbered after the slot release it's built on:
1.16.0.1 is the first one on slot 1.16.0.

## Installing

slot-brick runs on the firmware the Brick comes with, and has been tested on TrimUI's firmware
1.0.6. Once it is set up, the Brick starts straight into slot whenever the card is in, and into
TrimUI's own menu without it.

1. Format a card as FAT32. This erases it, so copy anything you want to keep off it first. If the
   card ever held a system image (one written with Raspberry Pi Imager or balenaEtcher), wipe the
   whole card rather than reformatting its partition, for example with SD Card Formatter's
   *Overwrite format*: the old image's start-up code survives a normal format, and the Brick would
   still try to start it.
2. Download `slot-v<version>-brick-card.zip` from the
   [latest release](https://github.com/luka-sj/slot-brick/releases/latest) and unpack it onto the
   card. The card now holds a `Slot` folder and a `trimui` folder.
3. Copy your games into `Slot/Games/GBA`, `Slot/Games/GBC` and `Slot/Games/GB`, and any BIOS files
   into `Slot/BIOS`.
4. Eject the card, put it in the Brick and turn it on. The first time, the Brick adds slot-brick to
   its start-up and restarts by itself; from then on it starts straight into slot.
5. Join your Wi-Fi network in slot's Settings. Networks saved in TrimUI's menu aren't used.

After that, **Check for Updates** in Settings installs new slot-brick releases. After a TrimUI
firmware update, slot-brick puts itself back the next time the Brick starts with the card in.

To go back to TrimUI's menu for good, create an empty file named `UNINSTALL` in the card's `Slot`
folder and restart the Brick. Delete the file to have slot-brick set itself up again.

## What works

| Part | State |
|------|-------|
| Shelf, menus and screen settings at 1024×768 | Working |
| Buttons | Working, including the two small buttons under the screen (L3 rewinds, R3 toggles fast-forward) |
| FN switch | Night mode: mutes, turns the lights off, dims the screen three steps and warms its colour; flipping back restores them |
| Battery, brightness | Working |
| Sleep | Working: Power sleeps and wakes it |
| Wi-Fi | Working: joining networks, the Wi-Fi list, signal bars |
| Link play | Working over Bluetooth. The Brick hosts and other slot devices join it. It can't join a game hosted on 5 GHz Wi-Fi, which other slot devices use, and says so |
| Lights | Working, with an LEDs page in Settings: the buttons show the battery by default, and the top light and shoulders can have a colour too |
| Updates | Working: Check for Updates installs this fork's releases |
| Power off, restart | Working |
| Syncthing | Working: Settings → Tools → Syncthing turns it on and shows the address of its web page |
| Rumble | Built, not checked on the Brick yet |
| Setting the clock over the internet | Not yet |

To build it you need Rust (the version in `rust-toolchain.toml`), [zig](https://ziglang.org) and
`cargo-zigbuild`, then run `task build:brick`. `task dist:brick VERSION=<version>` makes the
release zip.

**Thanks.** slot is Brandon T. Kowalski's, and its art is Markus's.
[LordNordyx's Slot-Brick](https://github.com/LordNordyx/Slot-Brick) port showed how the Brick's
hardware works, and is the reference for the hardware support here.

**AI disclosure.** Like slot's own frontend, the Brick port is being put together with Claude and
reviewed by me. This README, and the Brick drawn in its banner, were made by Claude too.
