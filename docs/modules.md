# Modules

*The screens that come with Perch, beyond the player and the agents.*

[← Perch](../README.md) · [All docs](README.md)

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

![Tiiny Pocket: NPU, SoC and memory load, loaded models](img/screens/tiiny.png)

## Work

![Work: a focus timer, a Linear issue, builds and reviews](img/screens/work.png)

One screen for doing one thing (`modules/work`). A focus timer: turn the knob to set it, press to
start or pause. Tapping the ring works without the knob (start, pause, then reset), so it also
works on a screen of your own; notifications drop to Important only during a block, then
a break starts (5 minutes, every fourth 15). Your Linear issue next to it (in progress first):
tap it for the list, to mark one In Progress or Done, or to open it on the Mac. Under them the
latest GitHub Actions run of each repo you list (a banner when one breaks) and the pull requests
waiting for your review, both through the `gh` CLI. Its options (a Linear API key, the repos) are
on the Modules page of Perch for Mac.

![Today: up next, meetings, reminders, breaks](img/screens/today.png)

Next to it, **Today**: your next meeting from Calendar with a countdown (tap it to join on the
Mac: Zoom, Meet, Teams and Webex links are found wherever the invite put them), how much of the
day is meetings next to your focus minutes, your open Reminders (overdue first; tap for the
list and tick them off), and break nudges: stand up every 45 minutes, water every hour, look
away every 20. They count only while you're at the Mac, start again when you've been away, and
hold while you're on a call or in a meeting (a call app or a browser using the microphone;
dictation apps don't count). At 17:30 a wrap-up: focus blocks, meetings, reminders done, and
how tomorrow starts. macOS asks once for Calendar and Reminders (it shows as perch-hub); the
times and the wrap-up are options on the Modules page, and 0 turns a nudge off.

## Gaming

![Gaming: load, ping, play time, batteries, Discord](img/screens/gaming.png)

A screen for playing on the Mac (`modules/gaming`): CPU and GPU load, ping with jitter and packet
loss to your game's server, how long you've been playing with a "stop at" reminder, controller
and headset batteries, and Discord mute / deafen buttons. Frame rates need the game's own data or
Windows tools, so they wait for perch-hub on Windows.

## Deck

![The Deck: buttons for mic, media, a screenshot, the bots](img/screens/deck.png)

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

| | | |
|---|---|---|
| ![Big clock](img/screens/standby-clock.png) | ![Album art](img/screens/standby-album.png) | ![Weather](img/screens/standby-weather.png) |
| ![Photo frame](img/screens/standby-photos.png) | ![Analog clock](img/screens/standby-analog.png) | ![Word clock](img/screens/standby-words.png) |

Calm full-screen faces for when nothing is going on: a big clock, the album art of what's
playing, the weather, a photo frame (slow pan and zoom), an analog clock and a word clock
("It's twenty past nine"). It starts after the idle time you pick, while the Mac is locked
(and ends when you unlock it), or from the quick menu. The knob flips faces; any other button
or a touch brings Perch back; agent questions still pop up.

Set it up on the **Standby** page of Perch for Mac: when it starts, which faces in which order
(with a preview of each), how often it changes face, your city for the weather (Open-Meteo, no
account), and photos (drop them in; they live in `~/Pictures/Perch Standby`; portraits come up the right way
round and fill the screen, cropped around the upper middle). Perch for Mac's Standby page shows
them all: click one to take it out of the frame, use the arrows to put them in order; the frame
starts with the first. The weather and
photos come from the `standby` module.

## Video and camera

The Car Thing has a video decoder but no speaker, so Perch does video the other way round: the Mac
decodes and scales to 800×480 and sends JPEG frames over USB (15 a second costs perchd about 14%
CPU). Sound stays on the Mac.

![A video on the Car Thing](img/video.png)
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
