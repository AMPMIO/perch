<div align="center">

<img src="docs/img/logo.png" alt="Perch" width="160" />

# Perch

**A native agent console and command center for the Spotify Car Thing.**

***The full potential of the Car Thing. Unlocked.***

[Get started](#get-started) · [Screens](docs/screens.md) · [Themes](#themes) · [Agents](#agents) · [Build your own](#build-your-own) · [All docs](docs/README.md)

[![license](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![tests](https://img.shields.io/github/actions/workflow/status/AMPMIO/perch/ci.yml?branch=main&style=flat-square&label=tests)](https://github.com/AMPMIO/perch/actions/workflows/ci.yml)
[![rust](https://img.shields.io/badge/Rust-stable-000000?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![runs on](https://img.shields.io/badge/runs%20on-Car%20Thing%20%2B%20macOS-555555?style=flat-square)](docs/setup.md)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-orange?style=flat-square)](docs/develop.md)
[![buy me a coffee](https://img.shields.io/badge/buy%20me%20a%20coffee-FFDD00?style=flat-square&logo=buymeacoffee&logoColor=black)](https://www.buymeacoffee.com/alexcahiz)

</div>

---

Your AI agents ask; the knob answers. Perch turns the Car Thing into the place where agents get a
human decision ("Run `git push`?": turn, press, done), next to live dashboards for your machines
and a music player built for the knob. Rust all the way down: the Car Thing draws straight to its
display, and a small hub on your computer feeds it screens from modules in any language.

| | | |
|---|---|---|
| ![Now Playing](docs/img/screens/nowplaying.png) | ![An agent asks](docs/img/screens/request.png) | ![System monitor](docs/img/screens/sysmon.png) |
| ![Bots](docs/img/screens/bots-idle.png) | ![Work](docs/img/screens/work.png) | ![Standby](docs/img/screens/standby-clock.png) |

<sub>Shown in the Daylight theme; the sections below use Object, the default. Every screen is in [Screens](docs/screens.md).</sub>

> **Status: v0.1, early but real.** Runs on a Car Thing with ADB access, no flashing: installing
> is one click in Perch for Mac and undoing it is another. Built and tested on a Mac mini host.

## Get started

*Perch for Mac sets everything up.*

A small Mac app finds the Car Thing over USB, makes a verified backup, installs Perch as its boot
screen and starts the hub at login. From then on you arrange screens, agents, music and themes
there, without touching a file. Prefer a terminal? Everything works by hand too.

| | |
|---|---|
| ![Perch for Mac: the overview](docs/img/app-overview.png) | ![Perch for Mac: device setup](docs/img/app-setup.png) |

**[Setup guide →](docs/setup.md)**

## Themes

*Seven looks, each with its own Now Playing.*

![Now Playing in Object, Sleeve, Daylight, Nightfall, Nocturnal, Phosphor and Swiss](docs/img/themes.png)

Object, Sleeve, Daylight, Nightfall, Nocturnal, Phosphor and Swiss change the type, the panels,
the motion and the whole player layout, on the Car Thing and in Perch for Mac together. Daylight
and Nightfall can follow your Mac's light and dark mode, and a warm filter (in the quick menu)
takes the blue out of any of them at night. Make your own from any of them. And there's one more
that isn't in the list.

**[Themes →](docs/themes.md)**

## Agents

*Your agents ask; the knob answers.*

Claude Code's permission prompts, Claude's questions, Herdr, or any script with `perch ask`: the
question pops up on the Car Thing and you answer with the knob, a tap or your voice. The Bots
screen gives each agent a face you can talk to: Hermes, Claude Code, Grok, or anything that speaks
ACP.

| | |
|---|---|
| ![An agent asks](docs/img/object/request.png) | ![The Bots screen](docs/img/object/bots-idle.png) |

**[Agents →](docs/agents.md)**

## Music and voice

*A player built for the knob, and a mic under the Back button.*

Spotify and Apple Music with artwork, finger-sized controls, your library, a visualiser that
follows what the Mac plays, and classic skins for the retro player. Hold Back to answer an agent,
ask for a song, dictate into any app, or take a quick note.

| | |
|---|---|
| ![Now Playing](docs/img/object/nowplaying.png) | ![Your library](docs/img/object/library.png) |

**[Music →](docs/media.md) · [Voice →](docs/voice.md)**

## Notifications and controls

*Banners that wait for you, and a menu that turns with the knob.*

Notifications show as a banner and wait in a Notification Center until you deal with them, with do
not disturb and "important only" a turn away; make the banners bigger, longer or quieter, and let
the Mac chime for Perch's reminders if you like. Hold the button above the knob for a wheel of
quick actions: brightness, quiet, inbox, dictation, a quick note. Every button does one thing
pressed and another held, including holding one to talk to an agent from any screen.

| | |
|---|---|
| ![The Notification Center](docs/img/object/inbox.png) | ![The quick menu](docs/img/object/radial.png) |

**[Notifications →](docs/notifications.md) · [Controls →](docs/controls.md)**

## Modules

*Screens for work, play and the quiet in between.*

A focus timer next to your Linear issue and builds; a deck of programmable buttons; a gaming
dashboard; calm standby faces; video and a webcam mirror; a monitor for a local AI box.

| | | |
|---|---|---|
| ![Work](docs/img/object/work.png) | ![Deck](docs/img/object/deck.png) | ![Standby](docs/img/object/standby-clock.png) |

**[Modules →](docs/modules.md)**

## Build your own

*Anything that prints JSON lines can put a screen on the Car Thing.*

Modules describe screens as data (gauges, sparklines, lists, buttons, a player) and the device lays
them out and draws them, so nothing is compiled for the Car Thing. A stdlib-only Python SDK is
included. Rearrange any screen, or build new ones from other screens' tiles.

| | |
|---|---|
| ![A homelab screen](docs/img/object/homelab.png) | ![A gaming screen](docs/img/object/gaming.png) |

**[Write a module →](docs/develop.md) · [Customise layouts →](docs/customise.md) · [Protocol →](docs/PROTOCOL.md)**

## How it works

*Rust on the device, a hub on your computer.*

`perchd` is a ~3 MB static binary that draws straight to the Car Thing's display (DRM/KMS, no
browser) at 60 fps, using about 1% of a core when idle. `perch-hub` runs your modules and talks to
it over USB.

<img src="docs/img/object/sysmon.png" alt="The system monitor, drawn by perchd" width="400" />

**Private by design.** There's no Perch server and no account, and Perch collects nothing. The
Car Thing talks only to your Mac, speech is transcribed on the Mac, and the few outside services
(weather, Spotify, Slack…) stay off until you turn them on. The app's Privacy page lists each
one and every macOS permission, live.

**[Privacy →](docs/privacy.md) · [Architecture →](docs/ARCHITECTURE.md) · [Hardware notes →](docs/HARDWARE.md) · [Roadmap →](docs/roadmap.md) · [Changelog →](CHANGELOG.md)**

## Thanks

[DeskThing](https://github.com/ItsRiprod/DeskThing) (app platform, web client),
[Nocturne](https://github.com/usenocturne/nocturne) and [Mira](https://github.com/mira-thing)
(Spotify firmwares), [LlizardOS](https://github.com/pautown/llizardOS) (native raylib GUI),
[Car Thang](https://github.com/BounceU/car_thang) and [tt](https://github.com/null-dev/tt) (Rust UIs),
and the people who opened the device: [frederic](https://github.com/frederic/superbird-bulkcmd),
[bishopdynamics](https://github.com/bishopdynamics/superbird-debian-kiosk) and
[Thing Labs](https://github.com/thinglabsoss/superbird-tool). Perch's angle is the combination:
native rendering on the stock OS, host-side modules that describe UI as data, and agents as
first-class citizens.

"Spotify" and "Car Thing" are trademarks of Spotify AB. Perch is not affiliated with or endorsed by
Spotify. MIT licensed. Bundled fonts are under the SIL Open Font License (DejaVu under its own
licence), and the icons are [Lucide](https://lucide.dev) under the ISC licence.
