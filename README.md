# Perch

**A native agent console for the Spotify Car Thing.** Your AI agents ask; the knob answers.
Plus live system and homelab dashboards, and a media player with a modern face and a retro one.

Rust all the way down: the Car Thing draws straight to the display with DRM/KMS (no browser,
no Weston), and a small hub on your computer feeds it screens from modules written in any language.

| | |
|---|---|
| ![System monitor](docs/img/sysmon.png) | ![Agent request](docs/img/request.png) |
| ![Now playing](docs/img/nowplaying.png) | ![Retro player](docs/img/retro.png) |
| ![Homelab](docs/img/homelab.png) | ![Toast](docs/img/toast.png) |

<sub>Rendered with `perch-sim` from [`examples/showcase.jsonl`](examples/showcase.jsonl) (demo data). Real captures from the device: [stats](docs/img/device-stats.png), [retro player](docs/img/device-retro.png).</sub>

> Status: **v0.1, early but real.** Runs on a Car Thing's stock OS (ADB access required), no
> flashing; a reboot restores whatever it ran before. Built and tested on a Mac mini host.

## Why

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

## How it works

```
module (stdio) ─┐
hook / script ──┼──> perch-hub ──JSON lines over adb forward──> perchd on the Car Thing
module (stdio) ─┘   (your Mac)                                   (DRM/KMS, evdev)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Perch for Mac

The easiest way in. `apps/perch-app` is a small Mac app (Tauri) that sets everything up and lets
you arrange things without touching a file:

* **Device setup**: finds the Car Thing over adb, makes a verified backup, installs Perch as the
  boot screen (or restores the stock UI), and starts the hub at login
* **Screens**: show or hide each screen with a switch, and a drag-and-drop builder over a
  pixel-exact preview (the same renderer the device
  runs): move tiles (drop one on another to swap them), resize, hide and rename them, add hidden
  ones back from the tile list, change the grid, pick the pager order. **New screen** makes one of
  your own from any screens' tiles (CPU next to your focus timer and ping, say). The player and the
  Bots screen are made for the whole screen, so their layout is fixed. It writes `layouts.json`;
  the device updates within two seconds
* **Modules**: each module's screens, on/off, whether it's running (with its log) and what it needs
* **Agents**: the agent CLIs on this Mac (Claude Code, Hermes, Grok, Gemini CLI, Codex): sign in or
  install them in Terminal with one click, choose which get a face on the Bots screen, connect
  Claude's questions and permission prompts, Herdr, and install the `perch` command
* **Music**: connect Spotify, and classic `.wsz` skins for the retro player; **Voice**:
  push-to-talk, where your words go, speech recognition; **Notifications**: hub-wide switches, do
  not disturb, the Notification Center; **Appearance**: theme, accent colour, brightness and idle
  behaviour
* A live view of what the Car Thing is showing, and a menu-bar icon

```sh
apps/perch-app/build-app.sh      # -> apps/perch-app/src-tauri/target/release/bundle/macos/Perch.app
```

`build-app.sh` signs perch-hub with your Developer ID or Apple Development certificate if you
have one (`scripts/sign-mac.sh`), so the Accessibility permission push-to-talk needs survives
rebuilds. macOS only notices a new grant when the hub restarts.

Everything it changes is a plain file in `~/.config/perch/` that perch-hub hot-reloads, so the hub
keeps working with or without the app, and on a homelab box with no app at all.

## Quick start (by hand)

You need a Car Thing with ADB access (for example one flashed with the ThingLabs image via
[superbird-tool](https://github.com/thinglabsoss/superbird-tool), as DeskThing does) and Rust.

```sh
rustup target add aarch64-unknown-linux-musl
git clone https://github.com/AMPMIO/perch && cd perch

scripts/device.sh up --build       # build perchd, push it to /tmp, take over the screen
cargo run --release -p perch-hub   # on your computer: device link + system monitor
python3 modules/examples/hello.py  # a module in 30 lines (in another terminal)
```

`scripts/device.sh down` (or a reboot) gives the screen back to the stock UI.
`scripts/device.sh shot out.png` captures the panel.

### Make it permanent

```sh
scripts/device.sh install        # perchd becomes the boot UI (stock Chromium/Weston switched off, originals kept on the device)
scripts/device.sh uninstall      # back to the stock boot UI
scripts/macos/install-hub.sh     # perch-hub as a login item (LaunchAgent); '... uninstall' removes it
```

Take a full backup first: `scripts/device-backup.sh` reads every partition over adb, verifies each against the
device and saves them to `~/Perch Backups/`. The install only edits a few files on the system partition and never
touches the bootloader or kernel.

## Customising layouts

Modules send their default layout; yours lives in `~/.config/perch/layouts.json` and wins. It is hot-reloaded,
so changes appear on the device within a couple of seconds:

```json
{
  "sysmon/main": {
    "widgets": {
      "mem":   { "at": [1, 0] },
      "cores": { "hidden": true },
      "top":   { "at": [3, 0], "span": [1, 2] }
    }
  }
}
```

Per screen: `cols`, `rows`, `title`, `hidden` (true keeps it off the Car Thing while its module
keeps running; false shows one its module hides). Per widget: `at`, `span`, `hidden`, `style` (e.g. `"retro"`), `label`.
This is the file the Mac app's screen builder edits.

A key under `mix/` is a screen of your own, made of other screens' tiles:

```json
{
  "mix/desk": {
    "title": "Desk",
    "tiles": [
      { "from": "sysmon/main", "widget": "cpu" },
      { "from": "work/focus", "widget": "focus" },
      { "from": "gaming/main", "widget": "ping" }
    ],
    "widgets": { "work/focus#focus": { "span": [1, 2] } }
  }
}
```

Each tile keeps working: the hub copies its module's updates over (on the mix its id is
`<screen>#<widget>`), sends taps on it back to that module, and tells the module its screen is
showing so it keeps the tile fresh. A tile hidden on its own screen can still go on yours. The
player, bot faces and video can't be borrowed (they need the whole screen); a tile whose module
isn't running says so.

Preview without hardware: `python3 examples/make-art.py && cargo run -p perch-ui --bin perch-sim -- examples/showcase.jsonl`.

## Writing a module

```python
from perch_sdk import Perch, w           # sdk/python/perch_sdk.py, stdlib only

p = Perch("backups")
p.screen("main", [
    w.list("jobs", "Jobs", [("Photos", "3h ago", "ok"), ("Offsite", "failed", "err")]),
    w.gauge("disk", "Disk", 0.71, "71%", sub="of 27 TB"),
], title="Backups", cols=2, rows=1)

if p.ask("Retry offsite sync?", "Last error: timeout", ["Retry", "Later"]) == "Retry":
    ...
```

Run it by hand (it connects to the hub on `127.0.0.1:7780`) or let the hub supervise it via
`hub.toml` ([example](examples/hub.toml)). The built-in `sysmon` module is the Rust reference.

## Agents on the Car Thing

When an agent needs you, its question pops up on the Car Thing, so you can answer it without
leaving what's on your monitor.

| control | in a popup |
|---|---|
| knob | scrolls long text, then moves through the options |
| knob press / tap | picks the highlighted option |
| hold Back, or double-press it | answer by voice: you see the transcript for 3 s (press Back to cancel), then it goes to the agent |
| Back (short) or preset **1** | dismiss; the agent falls back to asking on the Mac |
| preset **2** | open the app that's asking |
| preset **3** | later: hide it for 10 minutes |
| preset **4** | next, when several are waiting |

### Claude (desktop app and Claude Code)

`modules/mcp/perch_mcp.py` is a small MCP server with two tools, `ask_user` (title, detail, up to
four options; returns the choice or your spoken reply) and `notify_user`. Connect it from the Mac
app's **Modules** page (it backs up the config it edits), or by hand:

```sh
claude mcp add --scope user perch -- python3 /path/to/perch/modules/mcp/perch_mcp.py
```

For the Claude desktop app, add it under `mcpServers` in
`~/Library/Application Support/Claude/claude_desktop_config.json` and restart Claude.

### Claude Code permission prompts

`modules/claude-code/perch-hook.py` handles `PermissionRequest` (Approve / Deny / Always on the
device, or a spoken reply that goes back to Claude as the reason for the denial),
`Notification` and `Stop`. If the hub isn't running, the device is unplugged or nobody answers in
90 s, it stays silent and Claude Code shows its usual prompt. **Agents → Claude → Claude Code: permission prompts →
Connect** adds it to `~/.claude/settings.json`, or by hand:

```json
{
  "hooks": {
    "PermissionRequest": [{ "hooks": [{ "type": "command", "timeout": 130,
      "command": "python3 /path/to/perch/modules/claude-code/perch-hook.py" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "timeout": 10,
      "command": "python3 /path/to/perch/modules/claude-code/perch-hook.py" }] }]
  }
}
```

### Herdr

`modules/herdr/herdr.py` watches the agents in [Herdr](https://herdr.dev) through its
`herdr-core` CLI. When one is blocked, its question and numbered choices pop up; a tap presses
that number in the agent's terminal, and a voice reply is typed into it, all in the background.
Put agent names in `PERCH_HERDR_DONE` (e.g. `"front desk,orchestrator"`) to also hear when they
finish a turn.

### Anything else

```sh
perch ask "Deploy to prod?" -o Deploy -o Wait --source CI --open https://ci.example.com
perch notify "Backup finished" --tone ok
```

`perch` (Perch for Mac installs it from the Agents page, as a link in `~/.local/bin` to
`sdk/python/perch_cli.py`) prints the answer; exit code 0 = answered,
2 = dismissed, opened on the Mac or questions switched off, 3 = timed out. `--json` gives
`{choice, index, via, text}`. From Python, `p.ask(..., full=True)` returns the same.

## Notification Center

Notifications show as a banner and wait on the **Notifications** screen, next to questions you
put off with **Later** (or that arrived during do not disturb). A badge in the header counts
them: accent when a question is waiting. Tap the badge, or page to the screen with the knob.
Press a notification to read it all, clear it or open it on the Mac; **Clear all** is at the
bottom. The hub keeps the last 50 and refills the screen if perchd restarts.

| | |
|---|---|
| ![Notification Center](docs/img/inbox.png) | ![Settings on the Car Thing](docs/img/settings.png) |

```sh
perch notify "Backup finished" -d "412 GB in 3h 12m" --tone ok --source homelab
perch notify "Disk 4 is warm" --tone warn --open https://nas.local    # Open button on the device
perch notify "Playing Strobe" --banner-only                            # banner, not kept
```

From Python: `p.notify(title, detail, tone="ok", keep=True, open=None, source="")`.

Switches, from most to least drastic:

| | where | effect |
|---|---|---|
| `[notifications] enabled = false` | hub.toml / Mac app | the hub drops notifications |
| `[notifications] requests = false` | hub.toml / Mac app | agent questions are answered `off` at once, so agents ask on the computer |
| Notification Center off | Car Thing Settings / Mac app | no Notifications screen or badge; banners still show |
| Important only | quick menu / Car Thing Settings / Mac app / `perch settings --level important` | banners only for agent questions, warnings and errors |
| Do not disturb | quick menu / Car Thing Settings / Mac app / `perch settings --dnd on` | no banners; questions wait in the center (moon in the header); "Quiet for 1 hour" turns itself off |

## Quick menu

Hold button 5 (the top-right one, above the knob) for half a second: a wheel of actions
opens round the knob and turns with it, so the one you're on always sits right next to the
knob, its name big on the left. Press the knob to choose. Holding 5 again, any top button, or
Back closes the menu.

Brightness and Notifications go a level in: the item you picked slides in beside the knob and
stays there, the others fade, and a dial or a second ring opens one layer further out, round
the same knob. Back goes up a level.

| | | |
|---|---|---|
| ![Quick menu](docs/img/radial.png) | ![Notification level](docs/img/radial-notify.png) | ![Brightness dial](docs/img/radial-brightness.png) |

* **Brightness** opens a dial up the arc: turn to change it live, past 100% for automatic,
  below 5% for Off (the screen goes dark while you're there; press to turn it off until the
  next touch), press to keep, Back to undo
* **Notifications** opens a second ring: All, Important only (banners just for agent
  questions, warnings and errors), Quiet for 1 hour, Do not disturb
* **Quiet 1 h**, **Inbox**, **Dictate** (mic on until you press Back), **Now Playing**,
  **Screen off** (any touch wakes it) and **Settings** act at once

`perch show menu` opens it from a script, which is handy for testing.

**Perch for Mac → Buttons** draws the Car Thing: click a button to choose the screen it opens,
which top button opens the quick menu when held (or none), the knob's direction and whether
holding Back is push-to-talk. On the right, switch quick-menu items on or off and put them in
order; the little screen shows the wheel as the Car Thing will.

![Buttons page in Perch for Mac](docs/img/app-buttons.png)

### Quick note

Hold button 5, pick **Quick note**, say it, press Back. The words show on the Car Thing and
land as a timestamped line (`- 14:05 call the landlord`; "todo …" becomes `- [ ] …`) in one of:

* **Obsidian**: today's daily note in a vault you pick, named and placed the way the vault's
  Daily notes setting says (or a folder you set), optionally under a heading
* **Markdown files**: one `.md` per day in a folder (`~/Perch Notes` by default)
* **Apple Notes**: a note per day in a Notes folder

Pick on the Voice page of Perch for Mac, or in hub.toml:

```toml
[notes]
target = "obsidian"            # obsidian | markdown | apple
vault = "~/Obsidian/My Vault"
heading = "Captures"           # optional
```

Back on the "saved" card (6 seconds) takes the note out again. Quick notes always use the Car
Thing's mics and Whisper on the Mac, whatever push-to-talk is set to.

## Work

![Work: a focus timer, a Linear issue, builds and reviews](docs/img/work.png)

One screen for doing one thing (`modules/work`). A focus timer: turn the knob to set it, press to
start or pause. Tapping the ring works without the knob (start, pause, then reset), so it also
works on a screen of your own; notifications drop to Important only during a block, then
a break starts (5 minutes, every fourth 15). Your Linear issue next to it (in progress first):
tap it for the list, to mark one In Progress or Done, or to open it on the Mac. Under them the
latest GitHub Actions run of each repo you list (a banner when one breaks) and the pull requests
waiting for your review, both through the `gh` CLI. Its options (a Linear API key, the repos) are
on the Modules page of Perch for Mac.

## Gaming

A screen for playing on the Mac (`modules/gaming`): CPU and GPU load, ping with jitter and packet
loss to your game's server, how long you've been playing with a "stop at" reminder, controller
and headset batteries, and Discord mute / deafen buttons. Frame rates need the game's own data or
Windows tools, so they wait for perch-hub on Windows.

## Deck

![The Deck: buttons for mic, media, a screenshot, the bots](docs/img/deck.png)

A screen of programmable buttons (`modules/deck`). Tap one, or turn the knob to pick one and
press. A button can press a shortcut, type text, open an app, file or link, run a shell command,
a macOS Shortcut or AppleScript, control music and volume, mute the Mac's microphone (it lights
up while muted), go to another page, show a Perch screen, or send a prompt to a bot.

While the Deck is showing, pages for Photoshop, Lightroom, Figma, VS Code (and Cursor, Windsurf),
Xcode, Zoom, browsers, Logic Pro, Final Cut Pro and Blender come up by themselves when that app
is in front (`modules/deck/presets.toml`, each app's default shortcuts).

Arrange it on the **Deck** page of Perch for Mac (grid size, pages, each button's name, glyph,
colour and action); it saves `~/.config/perch/deck.toml`, which the module reloads on its own.
Shortcuts are pressed by perch-hub with the Accessibility permission push-to-talk already uses
(modules send `{"type":"keys","combo":"cmd+shift+5"}` or `{"type":"keys","text":"…"}`).

## Standby

![Standby faces: big clock, album art, weather, photo frame, analog clock, word clock](docs/img/standby.png)

Calm full-screen faces for when nothing is going on: a big clock, the album art of what's
playing, the weather, a photo frame (slow pan and zoom), an analog clock and a word clock
("It's twenty past nine"). It starts after the idle time you pick, while the Mac is locked
(and ends when you unlock it), or from the quick menu. The knob flips faces; any other button
or a touch brings Perch back; agent questions still pop up.

Set it up on the **Standby** page of Perch for Mac: when it starts, which faces in which order
(with a preview of each), how often it changes face, your city for the weather (Open-Meteo, no
account), and photos (drop them in; they live in `~/Pictures/Perch Standby`). The weather and
photos come from the `standby` module.

## Settings on the Car Thing

The last screen in the pager (turn the knob left from the first one) is **Settings**:

* **Brightness**: press, then turn the knob (5-100%). Choosing a level switches off
  **Automatic brightness** until you switch it back on. Automatic is Perch's own: it follows
  the light sensor from 30% in a dark room up to full brightness in daylight (the stock
  light-sensor service, which perchd stops, turned a dim room nearly black on this panel)
* **Dim when idle** (to 5%) and **Screen off when idle**: any button or touch wakes it, and
  the touch that wakes it doesn't count as a tap
* **Notifications** (All, Important only, Do not disturb), **Notification Center**, **Knob direction**
* **About** (temperature, uptime, light level, hub) and **Restart Perch**

Settings live on the device (`/var/lib/perch/settings.json`), so they hold without the hub. The
Mac app's Appearance and Notifications pages and `perch settings` change them remotely:

```sh
perch settings --brightness 40 --dim-after 5 --off-after 60
perch settings --level important           # all | important | off
perch settings --auto-brightness on
perch show settings
```

## Modules in this repo

| module | what it does |
|---|---|
| `sysmon` (built into the hub) | iStat-style CPU, cores, memory, network, disk, top processes (press: CPU / memory) |
| `modules/nowplaying-mac` | Spotify + Apple Music: now playing, transport, shuffle/repeat, library browser, voice search (modern or retro player) |
| `modules/tiiny` | Tiiny Pocket: NPU / SoC / memory / disk, loaded models, knob-driven model picker with on-device confirm |
| `modules/claude-code` | Claude Code permission requests, notifications, "finished" toasts |
| `modules/mcp` | MCP server so Claude (desktop app or Claude Code) can ask you things on the Car Thing |
| `modules/herdr` | Herdr agents that are blocked pop up with their choices; answer by tap or voice |
| `modules/camera` | Webcam mirror, or the person on your video call shown right under the webcam (macOS) |
| `modules/bots` | Your agents (Hermes, Claude Code, Grok, any ACP agent or CLI) with faces that show idle / listening / thinking / talking |
| `modules/examples` | `hello.py`, `media_demo.py` |

## Media

`modules/nowplaying-mac` follows Spotify and Apple Music on macOS (it only talks to apps that are
already running; macOS asks once for Automation permission). Knob = volume, press = play/pause.
Finger-sized buttons for previous / play / next, shuffle and repeat (off → one → all), tap the
progress bar to seek, **Library** for playlists, albums, artists and recent, and **Retro / Modern**
to switch between the two player styles (remembered).

Playback control, shuffle and repeat-all work with no login. The library browser, repeat-one and
voice search use Spotify's Web API, which Spotify only offers through a developer app you create
(free, needs Premium, one per account since February 2026):

1. [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard) → **Create app**,
   redirect URI `http://127.0.0.1:7781/callback`, tick **Web API**.
2. `python3 modules/nowplaying-mac/spotify_api.py login <CLIENT_ID>` (opens the browser once;
   tokens go to `~/.config/perch/spotify.json`).

Spotify's API has no switch for Smart Shuffle or song radio: Perch shows Smart Shuffle when it's
on, and the library's "Radio" row asks the desktop app for a station.

**The visualiser** follows whatever the Mac plays. While Now Playing is on screen and music is
playing, a small helper (`spectrum.swift`, built on first use) listens to the system's audio
through ScreenCaptureKit, splits it into 24 bands (an FFT, log-spaced from 40 Hz to 16 kHz, with a
level that adapts over a few seconds so quiet and loud masters both fill the bars) and sends them
about 20 times a second. Tall soft bars rise behind the controls in the album's colour, the glow
around the artwork pulses with the bass, and the retro player's spectrum shows the real thing.
macOS asks once to let perch-hub use **Screen & System Audio Recording** (only the sound is used;
the picture is 2×2 pixels, once a second, and thrown away). Without it, or with
`PERCH_MEDIA_VISUALISER=off`, the bars stay animated but don't follow the music.
`perch-spectrum --file song.mp3` prints the bands for a file, for tuning without a sound.

### Skins

The retro player can wear a classic Winamp 2.x skin (`.wsz`). Perch ships none (they're other
people's artwork; the [Winamp Skin Museum](https://skins.webamp.org) has plenty). Drop one onto the
Mac app's Music page, or put it in `~/.config/perch/skins/` and set it in `hub.toml`:

```toml
[skin]
path = "~/.config/perch/skins/MySkin.wsz"
```

The hub unpacks the sprite sheets and sends them to the device, which draws the classic window
with crisp, scaled pixels, left of the knob, with big touch buttons underneath. Eject and the
playlist button open the library. `python3 examples/make-skin.py` builds an original demo skin.

| | |
|---|---|
| ![Built-in retro player](docs/img/retro.png) | ![A classic skin](docs/img/skin.png) |

### Push-to-talk

**Back** is the small round button below the knob. Hold it and talk until you let go, or
double-press it to keep listening until you press it once more. Music pauses while the mic is
on. Where your words go:

1. A popup is open: they answer that agent (see [Agents](#agents-on-the-car-thing)).
2. You're on Now Playing: they're music commands (below).
3. Anywhere else, with `[voice] target = "auto"`: if you set `hotkey`, Back holds your dictation
   app's shortcut (Hex, Wispr Flow, superwhisper...) so it listens with the Mac's mic and types for
   you; without one, Perch transcribes and pastes into the app in front. Both need Accessibility
   permission for perch-hub, which macOS asks for once.

```toml
[voice]
target = "auto"          # auto | hotkey | paste | perch
hotkey = "option+command"
hotkey_app = "Hex"
```

On Now Playing, talk to the music: "play Strobe by deadmau5", "playlist chill vibes", "album Random Access
Memories", "artist Porter Robinson", "pause", "next", "shuffle on", "repeat one", "volume 40".
The Car Thing's four microphones stream to the hub, which transcribes locally with whisper.cpp:

```sh
brew install whisper-cpp
mkdir -p ~/.local/share/perch/whisper
curl -L -o ~/.local/share/perch/whisper/ggml-small.en-q5_1.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin
```

With `target = "perch"`, transcripts go to the module that owns the screen you were looking
at, so any module can take voice (`@p.on("voice")`).

### Designing for the knob

The knob overlaps the top-right of the screen. Perch treats it as a keep-out zone (see
[docs/PROTOCOL.md](docs/PROTOCOL.md#keep-out-zone)): layouts, lists, headers and dialogs all stop
short of it, and the media players keep their controls along the bottom.

## Themes

![Now Playing in each built-in theme](docs/img/themes.png)

A theme sets the whole look of the Car Thing and of Perch for Mac, not just colours: the type
family, panels (filled cards, outline frames with corner brackets, or flat with a rule along the
top), a background layer (hex grid, grid, dots, scanlines), gauges (a smooth ring or segments),
how agent questions arrive (a card, or a full-screen alarm with hazard stripes), and how screens
change (slide, fade, a wipe with a bright edge, a glitch). Each built-in theme also lays out Now
Playing its own way, with every control at least 64 px (about 7 mm on the Car Thing).

Built in:

- **Object** (the default): warm graphite, raised round controls, one amber. The knob's no-go
  zone becomes a ring that hugs the knob and fills as the track plays.
- **Sleeve**: the artwork leads. Cover flush in the corner, the title big and condensed, hairline
  rules, the ground tinted from the record, every control in one full-width strip.
- **Daylight**: light, soft rounded tiles and plain words.
- **Nightfall**: Daylight's night twin, every accent turned to its opposite on the colour wheel
  (status colours keep their meaning).
- **Phosphor**: a late-90s field radio on a green CRT. Scan lines, a dithered picture window,
  blocky readouts, the knob as a tuning dial, and the track as a subtitle.
- **Swiss**: white paper, black ink, one red. A huge flush-left title on a six-column grid and
  seven equal squares to press.

Pick one on the Appearance page of Perch for Mac (each tile is the screen your Car Thing is
showing, drawn in that theme), or in hub.toml:

```toml
[theme]
name = "sleeve"
accent = "#ff3b8d"   # optional: any key here overrides the theme's own
```

Make your own on the Appearance page: start from any theme, change every colour, the panels,
type, gauges, alerts and motion, and watch it on the current screen as you go. Or by hand: copy
[`examples/themes/mine.toml`](examples/themes/mine.toml) to `~/.config/perch/themes/<name>.toml`,
change what you like, and pick `<name>`. Every key is optional; anything you leave out is the
default look. `font` picks a type family (`manrope`, `archivo`, `figtree`, `vt323`, `inter`) and
`layout` a Now Playing layout (`object`, `sleeve`, `tiles`, `radio`, `swiss`). Changes apply
live, no restart. Older names still work: Perch, Hexfield, Relay, Paper and High contrast became
Object.

The type is bundled and free: Manrope, Archivo and Archivo Narrow, Figtree, Inter Tight, VT323,
Oswald, IBM Plex Mono, JetBrains Mono and Shippori Mincho B1, all under the SIL Open Font License
(see `crates/perch-ui/fonts` and `apps/perch-app/ui/fonts`). `scripts/fonts.py` rebuilds them from
the Google Fonts sources. Icons are [Lucide](https://lucide.dev) (ISC licence), the set the designs
use; `scripts/icons.py` turns the ones Perch draws into path data.

### Second Impact

![Second Impact: the launch sequence, the player, and a question arriving](docs/img/second-impact.png)

There's one more theme, and it isn't in the list. Find it at the bottom of the Appearance page.

It isn't a palette: it's a fully designed emergency console, the same for everyone and not
editable. Starting it takes over Perch for Mac and the Car Thing together: an alarm, a title card,
a countdown and a sync rate filling, then the launch, a white flash and everything in its colours.
On the Car Thing every screen gets a slanted tab with its sector code, status cells, a crawling
hazard band, a seconds-ticking clock and a ruler that never stops; a scan sweeps the hex field; a
ticker along the bottom streams codes and the system state; a gauge running hot gets a CAUTION or
a blinking DANGER flag. The player becomes a signal console, the Bots screen a consensus console,
lists a numbered index with a blinking cursor, and a question arrives as a full-screen ALERT
strobe. It's always moving, so it draws 30 frames a second (about 20 ms a frame on the Car Thing).
Stand down from the same place to get your own theme back as it was. Inspired by 90s anime mecha
interfaces; every name, code and letter in it is Perch's own.

## Bots

![Hermes on the Car Thing](docs/img/bots-idle.png)

`modules/bots` puts your agents on the Car Thing, one face each. It smiles when it's ready,
its eyes go wide while you talk, dots circle while it thinks or uses a tool, and its mouth moves
as the answer streams in. Hold Back to talk to the one on screen, turn the knob or swipe for the
next, press to stop it mid-answer (or, when it's idle, to see the conversation and start a new
one). `perch say "…"` types to it from the Mac.

| Thinking | Talking | Can't connect |
|---|---|---|
| ![](docs/img/bots-thinking.png) | ![](docs/img/bots-talking.png) | ![](docs/img/bots-error.png) |

With no config it finds Hermes, Claude Code and Grok on the Mac:

* **Hermes** and **Grok** speak ACP (the [Agent Client Protocol](https://agentclientprotocol.com)):
  each keeps one live session that survives restarts, and when the agent asks to use a tool the
  request pops up on the Car Thing with what it's about to do (the file, the command) to allow
  or deny. Hermes asks before it edits files or runs a command it thinks is risky; reading,
  searching and harmless commands go ahead.
* **Claude Code** runs once per message (`claude -p`) and resumes the same conversation. Its
  permission prompts come to the Car Thing too, through Perch's MCP server (`approve_tool`).
* Dismissing an approval (button 1), or no answer within five minutes, denies it.
* The first message of a conversation asks for short answers, since the screen is small
  (`brief = false` turns that off).

List your own in `~/.config/perch/bots.toml`: an agent on another machine over ssh, any ACP
agent, or any CLI that takes a message and prints an answer.

```toml
[[bot]]
name = "House"
kind = "hermes"
host = "homelab"        # runs `hermes acp` there over ssh (key login)
color = "#6fcf97"

[[bot]]
name = "Helper"
kind = "acp"            # any ACP agent
command = ["my-agent", "acp"]

[[bot]]
name = "Llama"
kind = "command"
command = ["ollama", "run", "llama3.2", "{text}"]
speak = true            # read answers aloud on the Mac (the Car Thing has no speaker)
```

perch-hub runs from launchd, which doesn't read your shell profile, so the module reads your
login shell's environment once (API keys, PATH) and hands it to the agents, as Terminal would.
A bot that can't start says why on its face (not signed in, not installed, host unreachable);
press to try again.

## Video and camera

The Car Thing has a video decoder but no speaker, so Perch does video the other way round: the Mac
decodes and scales to 800×480 and sends JPEG frames over USB (15 a second costs perchd about 14%
CPU). Sound stays on the Mac.

![A video on the Car Thing](docs/img/video.png)
<sub>*Big Buck Bunny* © Blender Foundation, CC BY 3.0</sub>

**`perch play '<url>'`** (quote it in zsh, or let Perch for Mac add `alias perch='noglob perch'`;
with no link it plays the one on your clipboard) puts a video on the Car Thing: YouTube or anything else
[yt-dlp](https://github.com/yt-dlp/yt-dlp) knows, a file, or a stream URL. Press the knob to
pause; turning it skips 10 s. Back leaves the video running behind the other screens, and a second
`perch play` replaces the first. `--mute` is picture only. Needs `brew install ffmpeg yt-dlp`
(keep yt-dlp current: YouTube changes often). Videos are downloaded at up to 480p into
`~/Library/Caches/perch/video` (the last 8 are kept), so replays and skips are instant.

**Camera** (`modules/camera`, macOS) shows your webcam as a mirror. Press the knob for **Call**:
the person you're on a video call with (Zoom, FaceTime, Teams, Webex, Google Meet in a browser,
Slack huddles). Mount the Car Thing just under your webcam and their face sits next to the lens, so
looking at them reads as eye contact. Turn the knob to zoom.

The camera is only on while its screen is showing, and only after a moment, so scrolling past it
doesn't flash the light. The first time, macOS asks perch-hub for Camera, and for Screen Recording
for the call view. A small Swift capture helper is built on first run (needs Xcode's command line
tools: `xcode-select --install`).

```toml
[[module]]
name = "camera"
command = ["python3", "../modules/camera/camera.py"]
env = { PERCH_CAMERA_APPS = "" }   # e.g. "Discord" to count Discord windows as calls
```

Modules can show video too: a `w.video("v", "cam")` widget plays whatever you send with
`p.frame("cam", jpeg_bytes)`, and `iter_jpegs()` splits an MJPEG pipe (from ffmpeg, say) into
frames.

## Performance (Car Thing, full-screen redraw)

| | |
|---|---|
| render (tiny-skia + text) | ~3.6 ms |
| rotate + swizzle to scanout (tiled) | ~6.2 ms |
| frame pacing | DRM page flip, locked 60 fps |
| perchd RSS | ~6-8 MB (system: 151 MB used with the stock Chromium UI, ~80 MB with Perch) |
| idle / modern media / retro media | ~1% / ~25% / ~44% of one core |

## Roadmap

Next, in this order:

* **Second Impact, part three**: the quick menu and the other standby faces in its style;
  Japanese-style system labels (needs an OFL CJK font)
* **Gaming, part two**: perch-hub on Windows for frame rates (PresentMon), and live game data
  (Counter-Strike 2, Dota 2, League of Legends local APIs)

Later:

* Bots: show tool calls and plans as they run, images in answers, more than one conversation
  per bot
* Dirty-region rendering (most frames touch a few percent of the screen)
* Media: Spotify Connect and Sonos (local network) sources
* Homelab module: services, backups, Tailscale peers, remote hosts over SSH/HTTP
* Proximity wake (the light sensor has a proximity channel)
* Messaging modules, so you can talk to people and agents from the Car Thing:
  * **Telegram** (easiest): a bot via the Bot API for agents and the homelab (a bot can only
    message you after you've messaged it), or your own account via TDLib for real chats
  * **iMessage** (Mac only): read `~/Library/Messages/chat.db` with Full Disk Access, send through
    Messages with Automation permission
  * **WhatsApp** (hardest): the official Cloud API is for business numbers; personal-account
    libraries break WhatsApp's terms and can get the number banned
* Persistence on boot, then a minimal custom image: rebuilt kernel with CDC-NCM (native USB
  networking on macOS), HID gadget (the knob as a USB control) and TUN; GPU compositing via the 32-bit Mali driver

## Prior art and thanks

[DeskThing](https://github.com/ItsRiprod/DeskThing) (app platform, web client),
[Nocturne](https://github.com/usenocturne/nocturne) and [Mira](https://github.com/mira-thing)
(Spotify firmwares), [LlizardOS](https://github.com/pautown/llizardOS) (native raylib GUI),
[Car Thang](https://github.com/BounceU/car_thang) and [tt](https://github.com/null-dev/tt) (Rust UIs),
and the people who opened the device: [frederic](https://github.com/frederic/superbird-bulkcmd),
[bishopdynamics](https://github.com/bishopdynamics/superbird-debian-kiosk) and
[Thing Labs](https://github.com/thinglabsoss/superbird-tool). Perch's angle is the combination:
native rendering on the stock OS, host-side modules that describe UI as data, and agents as first-class citizens.

"Spotify" and "Car Thing" are trademarks of Spotify AB. Perch is not affiliated with or endorsed
by Spotify. MIT licensed; bundled DejaVu fonts under their own license, Archivo (condensed display type)
under the SIL Open Font License.
