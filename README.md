<div align="center">

<img align="top" src=".github/resources/hero.webp" width="100%" alt="slot. A bespoke, Game Boy-centric frontend for the Anbernic RG SP."><br><a href="https://github.com/slot-cfw/slot/releases/latest"><img align="top" src="https://badges.slot-cfw.fyi/release.svg" width="20.7142%" alt="Download"></a><a href="https://slot-cfw.fyi"><img align="top" src=".github/resources/badges/guide.svg" width="19.5238%" alt="Guide"></a><a href="https://discord.gg/NYRWsSuPUu"><img align="top" src=".github/resources/badges/discord.svg" width="19.5238%" alt="Discord"></a><a href="https://github.com/slot-cfw/slot/stargazers"><img align="top" src="https://badges.slot-cfw.fyi/stars.svg" width="19.5238%" alt="Stars"></a><a href="https://github.com/slot-cfw/slot/releases"><img align="top" src="https://badges.slot-cfw.fyi/downloads.svg" width="20.7142%" alt="Downloads"></a>

</div>

---

# slot-brick: slot on the TrimUI Brick

> [!IMPORTANT]
> This is an unofficial fork of [slot](https://github.com/slot-cfw/slot) that ports it to the
> **TrimUI Brick**. It is a work in progress and not ready to play on yet. Please don't report
> problems with this fork to the slot project.

**The goal** is the same slot, on the Brick's 4:3 1024×768 screen. Only what the Brick's hardware
forces changes: the screen, the GPU, the buttons, power and sleep. There are no extra systems or
features, so it stays a straight port of slot.

**How it's built.** Everything for the Brick sits behind a `brick` build feature, the same way slot
handles the RG DS+, and new slot releases are merged in as they come out. slot already lays its
shelf out for a 1024×768 screen, so the Brick uses that layout as it is.

| Part | State |
|------|-------|
| Builds for the Brick (`task build:brick`) | Working |
| Shelf and menus at 1024×768 | Working on the Brick |
| Buttons | Working on the Brick, including the two small buttons under the screen (L3 and R3) and the FN switch (mute) |
| Battery, brightness, rumble, power off | Built; battery and brightness work on the Brick |
| Sleep | Working on the Brick: Power sleeps and wakes it |
| Wi-Fi | Working on the Brick: joining networks, the Wi-Fi list, signal bars |
| Updates from this fork's releases, link play, LEDs | Next |
| How to install it | Not decided yet |

To build it you need Rust (the version in `rust-toolchain.toml`), [zig](https://ziglang.org) and
`cargo-zigbuild`, then run `task build:brick`.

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
