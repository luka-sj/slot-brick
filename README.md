<div align="center">

<img align="top" src=".github/resources/hero.webp" width="100%" alt="slot. A bespoke, Game Boy-centric frontend for the Anbernic RG SP."><br><a href="https://github.com/slot-cfw/slot/releases/latest"><img align="top" src="https://badges.slot-cfw.fyi/release.svg" width="20.7142%" alt="Download"></a><a href="https://slot-cfw.fyi"><img align="top" src=".github/resources/badges/guide.svg" width="19.5238%" alt="Guide"></a><a href="https://discord.gg/NYRWsSuPUu"><img align="top" src=".github/resources/badges/discord.svg" width="19.5238%" alt="Discord"></a><a href="https://github.com/slot-cfw/slot/stargazers"><img align="top" src="https://badges.slot-cfw.fyi/stars.svg" width="19.5238%" alt="Stars"></a><a href="https://github.com/slot-cfw/slot/releases"><img align="top" src="https://badges.slot-cfw.fyi/downloads.svg" width="20.7142%" alt="Downloads"></a>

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
reviewed by me. This section was drafted by Claude too.

Everything below is slot's own README.

---

# What is slot?

A bespoke, Game Boy-centric frontend for the Anbernic RG SP.

Has support for GBA, GBC, and GB titles only.

---

# What does it look like?

<p align="center">
<img src=".github/resources/screenshots/carousel.gif" width="48%" alt="Scrolling the cart carousel across the Game Boy Advance, Game Boy and Game Boy Color shelves">
<img src=".github/resources/screenshots/core-picker.gif" width="48%" alt="Flipping a cart to its circuit board to choose mGBA or gpSP">
</p>

<p align="center">
<img src=".github/resources/screenshots/link.gif" width="96.5%" alt="Two SPs racing in Mario Kart over the emulated link">
</p>

---

# Supported Devices

| Device                | Since Version |
|-----------------------|---------------|
| Anbernic RG SP        | Always        |
| Anbernic RG 34XX      | 1.4.0         |
| Anbernic RG 34XXSP    | 1.4.0         |

## Devices I never wanted to support that slot works on

| Device                | Since Version |
|-----------------------|---------------|
| Anbernic RG 35XXSP    | 1.5.0         |
| Anbernic RG 35XX Plus | 1.5.0         |
| Anbernic RG 35XX-H    | 1.7.0         |
| Anbernic RG 35XX Pro  | 1.15.0        |
| Anbernic RG 28XX      | 1.6.0         |

---

# AI Disclosure

The Rust frontend, and the SVGs on [slot-cfw.fyi](https://slot-cfw.fyi), were put together by Claude.
I reviewed everything that was produced. All documentation is 100% free-range, meatbag prose.

My goal with this project was to recreate the feeling of playing my GBA SP in the back seat as a kid,
but with a few modern creature comforts.

Nothing about this project is exciting or groundbreaking from a technological perspective, and as a
result, I delegated the glue code. mGBA, gpSP and Gambatte have been around forever and are the true stars of
this show. The incredible skeuomorphic art is the work of [Markus](https://github.com/MarkusMaribu), an
artist who saw the bare-bones version and offered to dress it up.

I understand if my use of AI is a dealbreaker for you. Just know it's the least interesting part of
what's here.

Figured I should share the end result of all the wasted water. ✌🏻

---

# Spread Joy!

I've spent a lot of time building slot.

If you enjoy using it and feel inclined to pay it forward, go do something nice for someone! ❤️
