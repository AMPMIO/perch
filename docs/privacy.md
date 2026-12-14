# Privacy

[← Docs](README.md)

Perch runs on your Mac and the Car Thing. There's no Perch server and no account, and Perch
collects nothing: no analytics, no crash reports, no tracking. The Mac app's **Privacy** page
shows all of this live, from what's actually set up.

![The Privacy page](img/app-privacy.png)

## What stays on your Mac

* **The Car Thing talks only to your Mac**, over the USB cable. It has no Wi-Fi, and `perchd`
  makes no connections of its own.
* **The hub only listens on your Mac** (`127.0.0.1:7780`). The app, the modules and your agents
  reach it there; nothing else on your network can. If you change `[api] bind` in `hub.toml`, the
  Privacy page says so.
* **Speech is turned into text on your Mac** with whisper.cpp. Each recording is written to a
  temporary file, transcribed and deleted.
* **Settings and keys stay in `~/.config/perch`**, which the hub keeps readable only by you
  (`chmod 700`). It also holds what agents asked you on the Car Thing and how you answered
  (`requests.jsonl`, for each agent's Log) and the last few songs with their covers
  (`media-history/`, for the Jukebox look).
* **What other apps play is read from macOS.** Now Playing for a browser tab or a podcast app
  asks the system, the same as Control Center does, not the site or the app.

## Outside services

Each is off until you set it up. This is the complete list of what Perch itself can reach:

| Service | When | What it sends |
|---|---|---|
| Open-Meteo | You set a city for the Weather face | The city's name (once, to look it up), then its coordinates every 15 minutes. No key, no account |
| Spotify | You connect Spotify on the Music page | Your Spotify sign-in, to see and control playback and open your library. The Music app needs nothing outside |
| Spotify's image server | The Spotify app plays while the Now Playing module is on | A request for the cover it's showing (and, with Spotify connected, the next two songs' covers, for the Jukebox look) |
| Linear | You give the Work module a Linear key | The key, to read your issues |
| Slack | You add bots through Slack | What you say to those bots |
| Your agents | You talk to one | What you say goes to that agent's own service, as if you'd typed it there |
| Hugging Face | You press **Download** on the Voice page | Nothing about you: one download of the Whisper model |
| YouTube (yt-dlp) | You run `perch play <link>` | The link |

## Permissions

macOS permissions belong to `perch-hub`, the part that runs in the background. macOS asks the
first time a feature needs one, and Perch never needs them all. The Privacy page shows each one's
state and opens the right pane of System Settings. Reading the state never makes macOS ask.

| Permission | Used for |
|---|---|
| Accessibility | Pressing your dictation app's shortcut, pasting what you said, Deck shortcuts, Grok Bot |
| Screen & System Audio Recording | The Now Playing bars following the music (sound only), the Camera screen's screen share |
| Camera | The Camera screen, while it's open |
| Microphone | Nothing by default; the Car Thing has its own mics |
| Calendars, Reminders | The Work screens |
| Automation | Music, Spotify, Notes, and Deck keystrokes through System Events |

Some permissions only take effect after the hub restarts; the page has a button for that.
