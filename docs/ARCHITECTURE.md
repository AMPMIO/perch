# Architecture

*Rust on the Car Thing, a small hub on your computer, and screens described as data.*

[← Perch](../README.md) · [All docs](README.md)

```mermaid
flowchart LR
  subgraph host["Your computer / homelab box"]
    M1["module: sysmon (built in)"] --> H
    M2["module: media (any language, stdio)"] --> H
    C1["client: Claude Code hook (TCP 7780)"] --> H
    C2["client: cron / agents / scripts"] --> H
    H["perch-hub<br/>router · namespaces · replay<br/>image normalisation"]
  end
  H -- "JSON lines over TCP 7777<br/>(adb forward over USB)" --> D
  subgraph device["Car Thing (stock kernel, no flashing)"]
    D["perchd<br/>perch-ui state machine + renderer<br/>DRM/KMS page flips · evdev"]
  end
```

## Design goals

The Car Thing is a lovely input device: a big detented knob, four preset buttons, a back button,
a touchscreen and a light/proximity sensor, in a little box that sits on a desk. Perch turns it
into the place where agents get a human decision ("Run `git push`?" → turn, press, done), and
where the rest of your machines show what they're doing.

* **Native and light.** `perchd` is a ~3 MB static binary (fonts included) using ~6-8 MB of RAM. 60 fps with vsync
  for interaction, 30 fps for ambient motion, ~1% CPU when idle.
* **UI is data.** Modules send screens as widget grids (`stat`, `gauge`, `spark`, `bars`, `list`,
  `nowplaying`...); the device lays out, animates and renders them. No compiling for ARM, no
  redeploying the device to change a screen.
* **Modules in any language.** Anything that prints JSON lines. A stdlib-only Python SDK is included.
* **Humans as a primitive.** `request` → `decision` with routing, timeouts and cleanup is part of
  the core protocol. Claude Code permission prompts work out of the box.

## Principles

**The device is a stateless, fast renderer.** `perchd` holds only what it is showing. The hub
keeps screens, images and open requests, and replays them whenever the device (re)connects, so
the Car Thing can reboot, be unplugged or be swapped for the second unit without losing state.

**UI is data.** Modules describe screens as a grid of widgets (`stat`, `gauge`, `spark`,
`nowplaying`...). They never draw. That keeps modules tiny and language-agnostic, lets the
device own animation (eased values, self-advancing media progress, volume overlays) and keeps
every screen visually consistent. New capabilities arrive as new widget kinds or styles.

**Modules are processes.** Anything that can print JSON lines is a module: supervised children
of the hub over stdio, or short-lived clients over the local API. The Claude Code hook is just a
client that asks one question and exits.

**Humans are a primitive.** `request` → `decision` is part of the core protocol, with
routing, timeouts (via `cancel`) and cleanup when the asker disappears. Agents ask; the knob answers.

## Crates

| crate | runs on | role |
|---|---|---|
| `perch-proto` | everywhere | message and widget types, patch merging |
| `perch-ui` | everywhere | theme, text (embedded DejaVu and Archivo condensed, lazy ab_glyph cache), layout, widgets, overlays, navigation state machine; `perch-sim` renders frames to PNG |
| `perchd` | Car Thing | DRM/KMS scanout (two dumb buffers, vsync page flips, tiled rotate+swizzle into the 480x800 portrait panel), evdev knob/buttons/touch with tap/swipe detection, TCP server, built-in device stats screen |
| `perch-hub` | macOS/Linux | device link (adb forward + ping-verified reconnect), module supervisor, local API, image normalisation (any format → downscaled PNG), built-in `sysmon` |

## Frame scheduling

`Ui::anim()` classifies every moment as **Active** (knob, transitions, requests, toasts: every
vsync, 60 fps), **Ambient** (a playing media card: 30 fps) or **Idle** (redraw on change, plus once
a second for the clock). Full-frame redraw + rotation costs ~10 ms of one Cortex-A53 core, so
idle screens cost about 1% CPU and a playing media card about 25% of one core. Dirty-region
rendering is the next step.

## Why not a browser

The stock UI is Chromium 69 (2018) on Weston. Native rendering freed ~70 MB of the
system's memory (151 MB used with the stock UI, ~81 MB with Perch) and gives frame-exact control over vsync, latency and animation on a
quad A53 with 512 MB of RAM. `perchd` itself uses about 6-8 MB.

## Performance (Car Thing, full-screen redraw)

| | |
|---|---|
| render (tiny-skia + text) | ~3.6 ms |
| rotate + swizzle to scanout (tiled) | ~6.2 ms |
| frame pacing | DRM page flip, locked 60 fps |
| perchd RSS | ~6-8 MB (system: 151 MB used with the stock Chromium UI, ~80 MB with Perch) |
| idle / modern media / retro media | ~1% / ~25% / ~44% of one core |

Now Playing in the built-in themes draws its still parts once per track and only what moves each
frame: 2 to 4 ms a frame on the Car Thing (Phosphor, with its CRT glass, about 27 ms).

Real captures from the device (older builds): [stats](img/device-stats.png), [retro player](img/device-retro.png).
