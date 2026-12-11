# Architecture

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
