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
There are no extra systems, so it stays a port of slot. The two Brick extras are a settings page
for the lights and a night mode on the FN switch.

**How it's built.** Everything for the Brick sits behind a `brick` build feature, the same way slot
handles the RG DS+. The fork follows slot's 1.16 releases, the last ones that run on 4:3 screens,
and keeps their screen settings. A release is numbered after the slot release it's built on:
1.16.0.1 is the first one on slot 1.16.0.

## Installing

slot-brick runs on Slot OS, the card image from LordNordyx's
[Slot-Brick](https://github.com/LordNordyx/Slot-Brick). It has been tested on Slot OS v0.50.
Nothing on the Brick itself is changed: take the card out and it starts its own firmware as before.

### 1. Put Slot OS on a card

Writing the image erases the whole card, so copy anything you want to keep off it first.

1. Download the Brick image, `slot-os-<version>…img.xz` (not the `brickpro` one), from
   [Slot-Brick's releases](https://github.com/LordNordyx/Slot-Brick/releases). There's no need to
   extract it.
2. Write it to the card with [Raspberry Pi Imager](https://www.raspberrypi.com/software/):
   **Choose Device**: *No filtering*; **Choose OS**: *Use custom*, and pick the image;
   **Choose Storage**: the card (check its size, the drive you pick is erased). Then **Next**, *No*
   to customisation, *Yes* to erase. balenaEtcher works too.
3. If Windows then asks you to format a drive, **always click Cancel**. Those are Slot OS's boot
   partitions, and formatting one breaks the card.
4. Put the card in the Brick and turn it on once. Slot OS grows the card to its full size, then
   LordNordyx's Slot starts. Hold Power to turn it off.

Slot-Brick's [installation guide](https://github.com/LordNordyx/Slot-Brick#installation) has more
detail.

### 2. Put slot-brick on it

1. Download `slot-v<version>-brick.zip` from the
   [latest release](https://github.com/luka-sj/slot-brick/releases/latest).
2. Put the card in a computer. It shows one drive, **SLOT**, with a `Slot` folder. If you want to be
   able to go back to LordNordyx's Slot, copy `Slot/System` somewhere first.
3. Copy the zip's `System` folder into `Slot`, replacing the files there.
4. Copy your games into `Slot/Games/GBA`, `Slot/Games/GBC` and `Slot/Games/GB`, and any BIOS files
   into `Slot/BIOS`. For link play, put `fw_xr829_bt.bin` (the Bluetooth firmware from TrimUI's
   Brick firmware) in `Slot/BIOS` too.
5. Eject the card, put it in the Brick and turn it on. Join your Wi-Fi network in Settings.

After that, **Check for Updates** in Settings installs new slot-brick releases.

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
| Rumble, power off | Built, not checked on the Brick yet |
| Setting the clock over the internet | Not yet |

To build it you need Rust (the version in `rust-toolchain.toml`), [zig](https://ziglang.org) and
`cargo-zigbuild`, then run `task build:brick`. `task dist:brick VERSION=<version>` makes the
release zip.

**Thanks.** slot is Brandon T. Kowalski's, and its art is Markus's.
[LordNordyx's Slot-Brick](https://github.com/LordNordyx/Slot-Brick) port and its Slot OS showed how
the Brick's hardware works, and are the reference for the hardware support here.

**AI disclosure.** Like slot's own frontend, the Brick port is being put together with Claude and
reviewed by me. This README, and the Brick drawn in its banner, were made by Claude too.
