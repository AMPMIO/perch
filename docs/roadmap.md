# Roadmap

*What comes next.*

[← Perch](../README.md) · [All docs](README.md)

## Roadmap

Next, in this order:

* **Day and night**: Daylight and Nightfall follow the Mac's light/dark setting; a night theme
  and a warm, low-contrast filter for any theme (less blue, dimmer, easier on the eyes late)
* **Agent screens to design**: the question pop-up and the Bots screen drawn to each theme's design
* **Mini player**: an optional strip along the bottom of every screen with the track, time and
  controls, so music stays at hand on Work, Deck or Stats
* **Work, part two**: Up Next from your calendar (with a join button), stand/sit, water and
  look-away timers that pause when you're away or on a call, an end-of-day wrap-up; posture
  tracking later
* **Now Playing skins**, chosen apart from the theme: Glass (blurred cover, frosted panels),
  Jukebox (flip cards with what just played and what's next), Waveform (the sound first), and
  physical formats (vinyl, cassette, reel-to-reel, CD, MiniDisc) with your cover on the label and
  the disc in its colours
* **Second Impact, part three**: the quick menu and the other standby faces in its style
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
