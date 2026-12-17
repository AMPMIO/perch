# Changelog

What changed, newest first. Perch has no tagged releases yet; entries are grouped by the
commits that shipped them.

## Unreleased

### Added
- Call any agent: CALL on the Bots screen starts a hands-free call with Claude Code, Hermes, a Herdr session, an Ando agent or anything else on it. The Car Thing listens and your turn ends when you stop talking, the answer is read out on the Mac, and it listens again; music stays paused for the call. The middle key mutes your mic, CANCEL hangs up. Grok Bot keeps its own voice chat. Modules can open the mic themselves (`listen`).
- Ando on the Bots screen: save an Ando API key on the Agents page and switch on the agents in your workspace; Perch talks to each in a direct message and reads the answer (or a thread reply). One place for agents from any platform.
- A shorter Bots roster: Herdr sessions are on it only while they're working or waiting for you (or you've talked to one in the last half hour), sorted waiting first, and Herdr's helper sessions stay off. *Which sessions* on the Agents page brings back all of them. On a Mac with a dozen Herdr sessions the roster went from 18 to 6.
- Library: press an album, a playlist or an artist to look inside. Play album (or playlist) and Shuffle come first, then the songs with their lengths; press one to play from there. Artists open to Play and their albums. Back goes up a level. Works with Music's playlists too. Screens can keep Back for themselves (`back: "capture"`).
- Every top button and Back can do one thing when pressed and another when held: open a screen, the quick menu, a quick note, dictation, play/pause or the next track, the warm filter, Do not disturb, Standby and more, or nothing. Button 5 gets a press of its own, buttons 1-4 a hold, Back both. Perch for Mac → Buttons.
- Talk to an agent from any screen: set a button's hold to one of your agents (on the Buttons page, or per agent on the Agents page), hold it, speak, let go. The words go to that agent and its answer comes back as a banner unless you're on the Bots screen.
- Quick note on a hold: records while you hold the button, saves to your note destination when you let go.
- How banners look, on Perch for Mac's Notifications page: text size, compact / standard / large (the whole message), how long they stay, see-through, typeface and colours, with a test banner. Every theme starts from its own.
- A sound on the Mac for banners, off by default: for Perch's own reminders (stand up, water, look away, focus blocks, wrap-up) or for every banner, in an alert sound you pick. The Car Thing has no speaker. Modules mark reminders with `chime=True`.
- Podcast look for Now Playing: the show's cover large, the whole episode title, minutes left, back 15 and ahead 30. Episodes wear it on their own (Spotify episodes; Podcasts, Overcast, Pocket Casts), and keep their own look if you pick another.
- Five more Now Playing looks, the music as the thing it might once have come on, drawn in code to look like the object: **Vinyl** (the record pressed in the cover's colours, a new pressing every song, your cover as the label, the arm riding in across the grooves), **Cassette** (your cover as the label with the window cut out of it, the song typed on the write-on strip, the tape winding from hub to hub, piano keys), **Reel to reel** (metal reels with the cover on their hubs, VU meters on the music, milled keys and bat-handle switches), **CD** (a clear player with its board showing, the cover printed across the whole disc, a blur at speed and readable when paused, a wide grey LCD stepping the title past) and **MiniDisc** (the cartridge tinted with the cover, a paper sticker of the cover, the song on label-maker strips). They behave like the objects: no progress bar and no scrubbing (where you are is where the arm, the tape or the display's clock is), and the keys are the machine's own and go down under your finger. Original designs, no makers or logos. 12 to 28 ms a frame on the Car Thing once a song's scene is drawn (0.1 to 0.4 s, once per song). In the picker and on the Music page.
- Now Playing for anything else playing on the Mac: a YouTube tab, a podcast app, whatever Control Center shows. Play, pause, next, previous and seeking go to it, and the knob turns the Mac's volume. Read from macOS (MediaRemote, through osascript), nothing from the site. `PERCH_MEDIA_ANY=off` keeps to Spotify and Music.
- The look picker: Style on Now Playing opens a wheel of the looks you switched on, round the knob. Turn and press, or tap one. The Mac app's Music page now opens with every look and a live preview: click one to wear it, switch on the ones the picker offers.
- Jukebox: swipe (or tap a side card) and the row slides along to the next or previous song, following your finger; it remembers what played across restarts (or asks Spotify what you played last).
- Waveform: in the cover's colours, shimmering while it plays, with a glowing playhead; drag along it to scrub (the song goes where your finger lifts) instead of changing screens.
- Agent screens: CANCEL while you dictate (throws it away), CALL for agents with a voice chat (Grok Bot: in a call the middle key mutes your mic and CANCEL hangs up), and LOG now lists what that agent asked you and how each ended, then the conversation. The hub keeps that record in `~/.config/perch/requests.jsonl`.
- Privacy page in Perch for Mac: what stays on the Mac, every outside service Perch can reach with whether it's on, and every macOS permission with its live state and a button to its pane in System Settings. The hub answers for its own permissions (`status` with `perms`) without making macOS ask. Also in `docs/privacy.md`.
- The hub keeps `~/.config/perch` readable only by you (`chmod 700`): it holds your Spotify, Slack and Linear keys.
- Jukebox look for Now Playing: a row of covers, the two that just played, the one playing (it slides in when the song changes) and the next two from Spotify's queue, in a room the colour of the cover, with quiet keys. Tap a side card to go back or on. The module keeps what played; the SDK's `nowplaying` takes `played`, and `next` can be (title, artist) pairs. About 10 ms a frame on the Car Thing.
- Now Playing looks: the Style key now steps Modern → Glass → Waveform → Jukebox → Retro, whatever the theme. Glass blurs the cover behind the player (made once per cover; ~14 ms a frame on the Car Thing after that). Waveform draws the track as a waveform you tap to seek, with live levels at the playhead.
- **Today**, a second Work screen: your next meeting with a countdown and a tap to join it on the
  Mac, meeting load next to your focus minutes, open Reminders to tick off, and stand, water and
  look-away nudges that count only while you're at the Mac and hold during calls and meetings.
  A wrap-up at 17:30 says what the day held and how tomorrow starts. Calendar and Reminders come
  through a small EventKit helper; macOS asks once.
- **Mini player.** While music plays, every other screen shows a strip along the bottom: the
  cover, the track and its time, shuffle, previous, play (in a ring that fills with the track),
  next, repeat, and a key up to the full player. The screen above lays itself out in what's left.
  On by default; Settings on the Car Thing, Perch for Mac's display card, or `perch settings
  --mini off`.
- **A question screen in every theme.** When an agent asks, Object, Sleeve, Daylight, Nightfall,
  Nocturnal, Phosphor and Swiss give the question the whole screen, to new Pen designs: the four
  buttons above the screen labelled along the top, who's asking, the question, the detail in a
  well you scroll with the knob, and the answers where the theme puts its biggest keys (round
  keys in Object, the spine in Sleeve, tiles, radio keys, plain boxes in Swiss).
- **An agent screen in every theme.** Object, Sleeve, Daylight, Nightfall, Nocturnal and Swiss
  draw the Bots screen to their own Pen designs, in Now Playing's places: the face where the
  cover goes, the name as the title, the answer under it, and the keys in the same slots (TALK
  where play is, the arrows step through your agents, LOG, NEW, STOP, MUTE). 4 to 12 ms a
  frame on the Car Thing.
- **Phosphor's agent screen**: the Bots screen as a call on the field radio. The agent's face in
  the dithered window, a transmit meter (your voice while you talk, its voice while it answers),
  the call time as the big readout (the local time while it stands by), the answer as subtitles,
  and the roster as stations round the knob with the needle on the one on air. Its keys: HOLD TO
  TALK (hold it and speak, or tap it to talk until you tap it again), NEW CALL, STOP, LOG, and
  MUTE for bots that read their answers aloud.
- **Agents page: bots in Slack from any platform.** *Through Slack* is its own card: add any
  bot that answers in Slack (a Grok Bot, a Hermes or Claude Slack app, your own), each with
  its channel and member id, all on one token. New `kind = "slack"` in bots.toml (the old
  Grok Bot `via = "slack"` still works).
- **Agents page: add a machine that ssh doesn't know yet.** *Add a machine…* opens a pop-up:
  pick a machine, or give a new one's address, user and port (added to `~/.ssh/config`, backed
  up first); *Let this Mac in…* copies this Mac's key to it in Terminal.
- **Voice chat with a Grok Bot.** In a Grok Bot's conversation list on the Car Thing (press
  the knob), *Voice chat* starts the Grok Bot app's own voice chat with that Bot, through the
  Mac's microphone and speakers.
- **How to turn on SSH**, step by step, in *Add a machine…* (a Mac's Remote Login, or
  openssh-server on Linux, with commands to copy).
- **Nocturnal**, a seventh theme for late nights: near-black, dim warm type, one low red, and the
  cover turned down.
- **Follow the Mac**: Daylight and Nightfall switch with macOS light and dark mode (Appearance
  page, or `[appearance] follow_mac`), on the Car Thing and in Perch for Mac.
- **Photo frame: your pick and your order.** The Standby page in Perch for Mac shows every photo in
  the folder; click one to take it out of the frame, arrows to reorder. The frame starts with the
  first (as does the page's preview); with more than 12, the next 12 come in each hour.
- **Warm filter** over any theme: less blue, softer contrast. In the quick menu (new item, next to
  Brightness), on the Settings screen, in Perch for Mac's display card and `perch settings
  --warm`; it can come on with the Mac's dark mode (`[appearance] warm_with_dark`).

### Changed
- Agent screens: the knob picks the agent (the arrow keys are gone), and the roster round the knob turns the same way the knob does. Tapping TALK starts the mic and tapping it again sends; Back is still hold-to-talk, double-press to keep listening.
- The retro player's Style button says STYLE.
- Each README section shows its screens, in Object (the default look): Perch for Mac's overview and
  device setup, an agent's question and the Bots screen, Now Playing and the library, the
  Notification Center and the quick menu, Work, Deck and Standby, custom screens and the system
  monitor. `scripts/gallery.py` renders them into `docs/img/object/`.
- The README is a short front page: the logo and badges, what Perch is, a few screens, and one short section per area
  linking to a page in `docs/` (setup, screens, agents, notifications, controls, music, voice,
  modules, themes, layouts, modules of your own, roadmap). Everything that was in it, code blocks
  included, moved there. New [Screens](docs/screens.md) page with every screen in Daylight; the
  theme gallery shows the six built-in themes. `scripts/gallery.py` renders all of them from the
  demo data in `examples/` (new: `examples/screens.jsonl`, and a sample photo from `make-art.py`).
- Now Playing in every theme is now drawn to its Pen design, number for number: it takes the
  whole screen as designed (no header), uses the designs' icons (Lucide: Library is a row of
  leaning books, Retro a record), real blurred drop shadows and the 1 px lit edge on raised
  controls, the designs' weights (600 and 700 cuts added) and letter spacing, mip-mapped album
  art, and Phosphor's full CRT glass (bloom, scanlines, vignette, a slight curve) with the
  design's dither. Side by side with the Pen exports the difference is about one level in 255.
- Long titles fit: smaller, then two lines (three on Sleeve), then an ellipsis, and nothing runs
  under the knob or its ring.
- Second Impact's Now Playing and questions are drawn to their Pen designs too, full screen: a
  title card with the song in tall Oswald, a duotone cover under a crosshair, time remaining to the
  hundredth, a 36-segment progress bar and a marker on the ring round the knob, hexagonal keys; a
  question is an approval console with three vote panels (the agent, the hub link, and you: 審議中
  until the knob points at an answer), a waiting timer and big chamfered answer keys. About 6 ms a
  frame on the Car Thing. Oswald Medium and Bold added; `text::FILE` draws a given font file
  whatever the theme's family.

### Fixed
- Perch for Mac: cards on the Music, Privacy, Screens and Agents pages sat flush against each other; the Buttons page and the screen editor no longer run off the side of a small window.
- Perch for Mac: picking Back on the Buttons page said "Button NaN".
- Grok Bot calls: the mute key looks for Grok Bot's own mute control next to the End button, and if there isn't one it turns the Mac's microphone down instead (and back up when you unmute or hang up).
- Theme previews on the Appearance page show each theme's own Now Playing again when the player wears another look.
- The Knob zone switch on the Appearance page draws as a switch.
- Herdr: a Claude Code permission prompt no longer pops up twice. The Claude Code hook already asks it, so Herdr leaves it alone (the second one, with the terminal's own Yes / No, flashed up for a moment after you'd answered).
- Standby page: every face card is the same height, with its Earlier / Later buttons on one row at
  the foot of the card.
- Agents page: the Claude rows' *connected* pills and Connect / Disconnect buttons line up, as do the
  Check / Remove buttons of your other machines; Grok Bot's Bots are picked from a dropdown.
- Phosphor draws faster on the Car Thing: the CRT glass redoes only the patches of the screen that
  changed (not whole rows), with shifts instead of divisions, and the dither's tone curve is a
  table. The agent screen runs at about 25 to 40 frames a second while it moves.
- Perch for Mac: Buttons opens on Button 1, and picking Button 5 no longer resizes the page. The
  Overview's Modules card lists the same modules as the Modules page; Claude's three connections
  (Claude Code's permission prompts, Claude Code and the desktop app asking questions) show on the
  Agents card as on or off, and lead the Agents page. Screens: the order sits beside the tiles, and
  the top buttons are set only on the Buttons page. Appearance: the sections no longer touch.
- Portrait photos in the photo frame came up sideways: the hub ignored the EXIF orientation phones
  write. Photos are now turned upright and sent to cover the screen (cropped around the upper
  middle, with room to pan) instead of squeezed into 800 x 800.
- Now Playing caught up late after a seek or a restart: the Mac module only re-sent the position on
  play/pause or every 10 s. It now notices when the song jumps (within about a second, wherever you
  seek), a seek from the Car Thing shows at once, and after any control it looks again straight away.
- Second Impact's launch on the Car Thing ran up to 2 s behind the one on the Mac (the hub reads
  `hub.toml` every 2 s). Perch for Mac now hands the theme to the hub the moment you press it.
- Type on the device was about a quarter smaller than designed: ab_glyph sizes text by line
  height, CSS and Pen by the em. Design-faithful screens now size by the em (`text::EXACT`).
- Now Playing is fast on the Car Thing: the still part of each layout is drawn once per track
  and the moving parts on top (Object 37 to 4 ms a frame, Daylight 29 to 2, Phosphor 100 to 27,
  its CRT glass recomputing only the rows that changed).
- Perch for Mac: the Agents page cards and the Device setup steps were squeezed by styles meant
  for the new Overview and Buttons pages; both are back to clean cards. Album art and Photo frame
  previews under Standby showed the big clock when nothing was playing or no photos were set;
  they now show a sample (your current track's cover, or a drawn landscape).

### Added
- Now Playing can show the year, the track number and what plays next (`year`, `track`, `tracks`,
  `next` in the Python SDK). The Mac module reads them from Music, and from Spotify's Web API
  when it is connected (two calls per track).
- Themes redesigned in Pen and rebuilt for the Car Thing and Perch for Mac: **Object** (the
  default), **Sleeve**, **Daylight**, **Nightfall**, **Phosphor** and **Swiss**. Each has its own
  type family and its own Now Playing: a progress ring around the knob (Object), the cover flush
  with a full-width control strip (Sleeve), soft tiles (Daylight, Nightfall), a CRT field radio
  with a dithered picture and the knob as a dial (Phosphor), a Swiss poster on a six-column grid.
  Every control is at least 64 px.
- Perch for Mac wears the Car Thing's theme: its colours, type and touches (scan lines on
  Phosphor, hairline rules on Sleeve and Swiss, raised cards on Object).
- A new Overview: the live Car Thing with a strip to switch screens, brightness, Do Not Disturb
  and dimming, the question waiting for you (answer it from the Mac), recent agent conversations
  and Herdr's busy sessions, and which modules are running. The hub lists waiting questions in
  its status and accepts an answer from Perch for Mac.
- **Second Impact**, hidden: Overhaul under a new name, started from the bottom of the Appearance
  page. A launch sequence plays on the Mac and the Car Thing together (alarm, title card,
  countdown, sync rate, launch, white flash, a synthesised klaxon and boom), and Stand down puts
  your theme back.
- Fonts bundled under the SIL Open Font License, rebuilt by `scripts/fonts.py`: Manrope, Archivo,
  Archivo Narrow, Figtree, Inter Tight, VT323, Oswald, IBM Plex Mono, JetBrains Mono and a Japanese
  cut of Shippori Mincho B1. Glyphs a family lacks fall back to DejaVu, then Japanese.
- Bots: Herdr sessions (every Claude Code and Codex session, by its Herdr title; what you say
  is typed in, the answer read off its screen), Grok Bot through its Mac app (Accessibility) or
  through Slack, and agents on other machines that work there (their own home folder, the usual
  install folders on the PATH). The Agents page sets all of these up, with an ssh check.
- Screens page: a switch on every screen shows or hides it on the Car Thing (its module keeps
  running), including screens a module keeps hidden. Stored as `hidden` in `layouts.json`.
- Deck page: drag a button onto another to swap them, or onto an empty spot to move it.

### Changed
- Perch, Hexfield, Relay, Paper and High contrast are retired; their names map to Object, and
  `overhaul` to `secondimpact`, so existing configs keep working. Theme files gain `font` and
  `layout`.
- The Grok CLI is called Grok Build on the Bots screen and Agents page, so it isn't mistaken
  for Grok Bot.
- Classic skins fill more of the screen: the window grows until something you read or tap would
  reach the knob (only the title-bar buttons and the mono/stereo lights may sit under it), and
  the touch bar takes the rest of the height.
- Skins moved to the Music page; the Appearance page no longer has a skins box.

### Fixed
- Skins with dots in their name (like the original `base-2.91.wsz`) couldn't be used or removed.
- **Overhaul mode**: a built-in, not editable command-centre look. Boot sequence, tabbed
  header with status cells and a crawling ruler, a scan over the hex field, live marks and
  CAUTION / DANGER flags on every panel, a ticker along the bottom, the player as a signal
  console, the Bots screen as a three-unit consensus console with a comms log, lists as a
  numbered index, an overhaul standby clock, and questions that arrive as a full-screen alert.
- Screens of your own: **New screen** in the builder borrows tiles from any screens (stored as
  `mix/…` in `layouts.json`). Tiles stay live, taps reach their module, and the module is told its
  screen is showing.
- Now Playing: a visualiser that follows the music. The Mac listens to its own audio output
  (ScreenCaptureKit, 24 FFT bands, ~20 a second) while Now Playing shows; bars rise behind the
  controls, the art glow pulses with the bass, and the retro spectrum is real.
- Themes: each has its own screen change (`motion`: slide, fade, wipe, glitch, none), and Perch
  for Mac has a theme editor with a live preview that saves to `~/.config/perch/themes/`.
- Bots: a split view (the default): the face on the left, the live conversation on the right
  (your words, its answers as they stream, what it is doing). `PERCH_BOTS_LAYOUT=face` for the
  old look. Widgets can carry `lines`, a transcript.
- **Gaming** module: CPU / GPU load, ping, jitter and loss, session time with a stop-at
  reminder, controller batteries, Discord mute and deafen.
- A hidden game: a tube shooter for the knob. It's somewhere in Settings.
- **Work** module: focus timer with breaks and quiet notifications, your Linear issue (Start /
  Done / open), GitHub Actions runs and review requests via `gh`.
- Perch for Mac: modules with options (a city, an API key, repos) can be set on the Modules page.
- `stat` tiles wrap a sentence over a few lines instead of shrinking it to nothing.
- **Deck**: a `button` widget and a `deck` module. Pages of buttons from `deck.toml` (shortcuts,
  text, apps, links, shell, Shortcuts, AppleScript, media, mic mute, pages, screens, bot
  prompts), and pages for ten popular apps that follow the app in front. The knob picks a button
  on any screen of buttons; a press fires it. Perch for Mac has a Deck page to build them.
- Protocol: `keys` (module → hub) presses a shortcut or types text with the hub's Accessibility
  permission. More key names: delete, arrows, home/end, page up/down, backtick, backslash.
- **Standby**: six full-screen faces (big clock, album art, weather, photo frame, analog clock,
  word clock). Starts after idle minutes, while the Mac is locked, or from the quick menu (a new
  Standby item); the knob flips faces, anything else wakes. A `standby` module brings the weather
  (Open-Meteo) and your photos; Perch for Mac has a Standby page with previews of every face.
  Protocol: `standby {on}` (hub → device, the Mac's lock state) and `standby_*` settings.
- **Quick note**: a quick-menu item. Say it, and it's saved as a timestamped line in today's
  Obsidian daily note (the vault's own Daily notes folder and date format), a Markdown file per
  day, or Apple Notes, picked on Perch for Mac's Voice page (`[notes]` in hub.toml). "todo …"
  becomes a checkbox; Back on the saved card takes it out again. Existing quick menus that had
  every item get it after Dictate.
- `perch play` with no link plays the one on the clipboard. Installing the `perch` command
  from Perch for Mac also adds `alias perch='noglob perch'` to ~/.zshrc, so links with `?` work
  unquoted.
- Perch for Mac: an **Agents** page. Finds Claude Code, Hermes, Grok, Gemini CLI and Codex on
  this Mac, signs them in or installs them in a Terminal window with one click, chooses which get a
  face on the Bots screen (writes `~/.config/perch/bots.toml`, keeping your own entries), and holds
  the Claude connections, Herdr, and an installer for the `perch` command (`~/.local/bin/perch`).
- Notification banners span the screen up to the knob, and tapping one opens it in full (Open /
  Clear / Keep).
- Now Playing: a glow in the album's colour behind the artwork, ordered-dithered in 2-pixel dots.
- Screens builder: a tile list (on screen, doesn't fit, hidden with Add), and the drag shows
  what happens ("Swap with CPU", "Move here", the new size).
- `perchd bench [frames] [theme]`.

### Changed
- Perch for Mac: Accounts is now **Music**; **Modules** shows each module's screens, whether it's
  running (with its recent log) and its setup steps; agent modules moved to Agents; the **Voice**
  page is redone (choice cards, a speech-recognition status list).
- Framed themes (Hexfield, Relay, High contrast) draw almost as fast as the default on the Car
  Thing: 17-18 ms a frame instead of 40 (background pattern copied, not blended; outlines and
  corner brackets as plain rectangles; segmented gauges as one dashed stroke; alarms pulse the
  screen edge instead of washing all of it).

### Fixed
- The player and bot screens can't be squeezed into a grid cell any more (they broke); layouts
  saved that way are ignored.
- **Themes**: a theme now sets the whole look, not just colours: panels (card, frame with
  corner brackets, flat), a background layer (hex grid, grid, dots, scanlines), segmented or
  ring gauges, a display font (bold, two condensed widths of Archivo, mono), system codes on
  panel labels, capital titles, and agent questions as a card or a full-screen alarm. Seven
  built in: Perch, Hexfield (an original anime mecha-terminal look), Relay, Phosphor, Paper,
  Swiss, High contrast. Pick by name in `[theme]` (other keys override it) or on Perch for
  Mac's Appearance page, which previews each one on the screen the Car Thing is showing. Your
  own go in `~/.config/perch/themes/<name>.toml` (`examples/themes/mine.toml` lists every key).
- `perch-sim`: `{"type":"sim.theme","name":"…"}` applies a built-in theme;
  `examples/themes.jsonl` renders the same screens in each.
- The quick menu's brightness dial has **Off** below 5%: the screen goes dark while the dial
  sits there, turning back up brings it back, pressing turns the screen off until the next
  touch (at the brightness from before), Back undoes.
- Top buttons can page: a preset of `prev` or `next` goes to the previous or next screen,
  like turning the knob. The example config (and Perch for Mac's pickers) put previous on
  button 1 and next on button 4.
- **Bots** module (`modules/bots`): your agents on the Car Thing, one animated face each
  (idle, listening, thinking, talking, can't connect). Hold Back to talk, knob or swipe to
  switch, press to stop or to see the conversation. Hermes and Grok over ACP (one live session
  each, resumed after restarts; tool permission requests pop up on the device), Claude Code via
  `claude -p` with resume, or any command; agents on other machines over ssh. Configured in
  `~/.config/perch/bots.toml`; reads your login shell's environment so API keys set there work.
- Bots: tool approvals show what the tool is about to do (command, file, start of the new
  text) under the bot's name. Claude Code's permission prompts reach the Car Thing through a
  new `approve_tool` in Perch's MCP server (only listed with `PERCH_MCP_APPROVE=1`).
- `perch say "…"`: typed words to the screen that's showing, as if spoken (`voice` from clients).
- Protocol: `bot` widget with a device-animated `state`; screens can take `swipe: "capture"` and
  `voice: true` (push-to-talk words go to the screen's owner); `input` kind `swipe`; widget and
  item `tone` accept `#rrggbb`.
- **`perch play <url>`**: a video on the Car Thing (YouTube or anything yt-dlp knows, a file,
  a stream), sound on the Mac. Knob press pauses, turning skips 10 s; a second `perch play`
  replaces the first. Downloads up to 480p into a small cache.
- **Camera** module (`modules/camera`, macOS): webcam mirror, or press for the person on your
  video call, for mounting the Car Thing under the webcam. Knob zooms. The camera is only on
  while the screen is showing. A Swift helper (AVFoundation + ScreenCaptureKit) is built on
  first run.
- Protocol: `frame` message (one JPEG video frame, not cached) and `video` widget; SDK
  `w.video()`, `p.frame()`, `iter_jpegs()`.
- perch-hub carries an Info.plist (`io.ampm.perch-hub`, camera usage text), so macOS can ask
  it for the camera on behalf of modules.
- **Quick menu**: hold preset 4 (above the knob) for a radial menu; the knob moves, a press
  chooses. Brightness opens a dial (past 100% = automatic, Back undoes), Notifications a smaller
  ring (All / Important only / Quiet for 1 hour / Do not disturb); Inbox, Dictate, Now Playing,
  Screen off and Settings act at once. `perch show menu` opens it.
- **Important only** notification level (`important_only` setting, `perch settings --level`):
  banners just for agent questions, warnings and errors.
- **Notification Center** on the Car Thing: notifications plus questions put off with Later or
  held by do not disturb, a badge in the header (tap it to open), read / clear / open on the Mac.
  The hub keeps the last 50 and refills it after a perchd restart.
- **Settings** screen on the Car Thing: brightness (manual or the stock light sensor), dim and
  screen off when idle (the waking touch is swallowed), do not disturb, Notification Center,
  knob direction, About, Restart Perch. Saved on the device.
- `[notifications] enabled / requests` in hub.toml to switch notifications or agent questions off
  for the whole hub (questions are answered `via: "off"` so agents fall back to the computer).
- `perch settings`, `perch show`, `perch notify --open / --source / --banner-only`; SDK
  `notify(keep=, open=, source=)`, `settings()`, `show()`.
- Perch for Mac: Notifications page and Car Thing display settings on Appearance.
- `scripts/sign-mac.sh` signs perch-hub with your Developer ID or Apple Development
  certificate under the fixed identity `io.ampm.perch-hub`, so macOS keeps its Accessibility
  permission across rebuilds. `build-app.sh` runs it.
- perch-hub asks for Accessibility at startup when push-to-talk is set to press a dictation
  shortcut or paste, instead of during the first push-to-talk.
- Protocol: `notify` gains `id`, `source`, `at`, `open`, `transient` and `quiet`; new `settings`
  message for device preferences; `device/inbox` and `device/settings` screens.

### Changed
- Perch for Mac: a **Buttons** page drawn like the Car Thing. Click a control to set what it
  does (the screen a button opens, which button holds for the quick menu, knob direction, Back
  for push-to-talk) and pick the quick menu's items and their order, with a live preview.
- The quick menu's items and the button that opens it are device settings (`menu`,
  `menu_button`), saved on the Car Thing.
- The quick menu is a wheel round the knob (option C of the mockups): it turns with the knob so
  the pick sits next to it. Brightness and Notifications slide the pick in beside the knob and
  open their dial or ring one layer further out.
- Short-lived notices ("Playing …", "Sent to …", Tiiny model loaded) are banner-only and don't
  fill the Notification Center.

### Fixed
- Brightness ran backwards: the Car Thing's panel takes 1 as full brightness and 255 as nearly
  dark (0 switches the backlight off), so 95% looked dark, 5% brightest, and dim-when-idle and
  screen-off made it brighter. The scale is flipped, 100% is 1, and Off is 0.
- Automatic brightness turned the screen almost off in a dim room (the stock light-sensor
  service on this panel). Automatic is now Perch's own, from the same sensor: 30% in the dark,
  full brightness in daylight, gliding between readings. perchd keeps the stock service stopped.
- The Car Thing has five top buttons, not four: the one above the knob (`mute` in the device
  tree, key 50) was ignored. It's now button 5 and opens the quick menu when held (the
  default `menu_button`); preset 4 is a plain preset again and reacts on press.
- After a hub restart the Car Thing went to whichever module's screen arrived first (which could
  switch the camera on). It now goes back to the screen you were on, or else the first in
  `order`, until you pick one.
- `perch show <module>/<screen>` from scripts did nothing: full screen ids now pass through.
- Perch for Mac: the Voice page's "Open Accessibility settings" button did nothing. It now also
  offers to restart the hub, since macOS only applies a new Accessibility grant on restart.

## 2026-12-11 · Agents on the Car Thing (`0b5c447`)

### Added
- Agent popups own the controls: the knob scrolls long text and then picks an option, and the
  four top buttons are Dismiss / Open / Later (10 min) / Next.
- Answer a popup by voice: hold Back (or double-press it to keep listening). The transcript
  shows for 3 s, so you can cancel, then goes to the agent.
- Push-to-talk outside popups: Back holds your dictation app's shortcut (Hex, Wispr Flow,
  superwhisper), or Perch transcribes with whisper.cpp and pastes. Music pauses while the mic is on.
- `modules/mcp`: MCP server with `ask_user` / `notify_user`, so the Claude desktop app and Claude
  Code can ask you things on the Car Thing.
- `modules/herdr`: blocked Herdr agents pop up with their numbered choices; a tap presses the
  number, a voice reply is typed into the agent's terminal.
- `perch ask` / `perch notify` CLI (`sdk/python/perch_cli.py`).
- Claude Code hook: a spoken reply to a permission prompt goes back to Claude as the reason.
- Perch for Mac: Voice page (dictation app, shortcut, paste, music commands, Accessibility
  status) and one-click Claude connections on the Modules page, each backing up the file it edits.

## 2026-12-11 · Skins (`703ad6f`)

### Added
- Classic Winamp 2.x `.wsz` skins for the retro player (`perch-skin` crate), hot-reloaded from
  `hub.toml` or dropped onto the Mac app. Perch ships an original demo skin only.

## 2026-12-11 · Perch for Mac (`0409c4b`)

### Added
- Tauri app: overview, drag-and-drop screen builder (move, resize, hide widgets), modules,
  Spotify login, voice setup, appearance, guided device setup with verified backups, and the hub
  as a login item.

## 2026-12-11 · Media and the knob (`b27b681`)

### Added
- Keep-out zone so nothing hides under the knob.
- Finger-sized media controls, shuffle (shows Smart Shuffle), repeat off → one → all, modern and
  retro players with a toggle, and a library browser (playlists, albums, artists, recent).
- Push-to-talk music commands via the Car Thing's microphones and whisper.cpp.

## 2026-12-11 · Install and layouts (`fccc3a2`)

### Added
- `scripts/device.sh install` makes Perch the boot screen (reversible), layout overrides in
  `layouts.json`, Tiiny Pocket module.

## 2026-12-11 · First release (`2a4a66c`)

### Added
- perchd (native Rust renderer on the Car Thing), perch-hub (router on the Mac), JSON-lines
  protocol, Python SDK, system monitor, Now Playing, Claude Code permission hook.
