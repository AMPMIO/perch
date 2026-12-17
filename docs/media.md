# Music

*Spotify and Apple Music on the Car Thing: a modern player, a retro one, and skins.*

[← Perch](../README.md) · [All docs](README.md)

| | | |
|---|---|---|
| ![Now Playing](img/screens/nowplaying.png) | ![Library](img/screens/library.png) | ![Volume](img/screens/volume.png) |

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

In the Library, press an album or a playlist to look inside: **Play album** (or playlist) and
**Shuffle** come first, then its songs with their lengths; press one to play the album from
there. An artist opens to **Play** (Spotify picks their most played) and their albums, which
open the same way. Back, or the ‹ tab, goes up a level. Music's playlists open too.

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

### Anything else playing

When neither Spotify nor Music is playing, Now Playing shows whatever macOS says is playing: a
YouTube video in a browser tab, a podcast app, anything that tells the system (it's what Control
Center shows). Play, pause, next, previous and seeking go to it; the knob turns the Mac's volume.
Shuffle, repeat and the library are for Spotify and Music. It asks the system on this Mac, not
the site or the app. `PERCH_MEDIA_ANY=off` keeps Now Playing to Spotify and Music.

### Looks

Now Playing has eleven looks, whatever the theme:

| Look | What it is |
|---|---|
| Modern | The theme's own player |
| Glass | The cover blurred behind everything, a small sharp cover, the keys on one frosted pill |
| Waveform | The track as a waveform you tap to seek, the playhead moving through it, live levels where it plays |
| Podcast | For an episode: the show's cover large, the whole title, how many minutes are left, and back 15 / ahead 30 either side of play (tap the bar to jump). Episodes keep a look of their own: the Podcast look unless you pick another while one plays, or choose "the same look as music" on the Music page. Spotify episodes, and Podcasts, Overcast or Pocket Casts |
| Jukebox | The covers in a row: the two songs that just played on the left, the one playing in the middle (it slides in when the song changes), the next two on the right (with Spotify connected). The room takes the cover's colour; the keys stay quiet. Tap a side card to go back or on |
| Vinyl | A turntable from above. The record is pressed in the cover's colours (marbled, splattered, colour-in-colour or sunburst, a new pressing every song) with your cover as its label. The arm rides in across the grooves as the song plays; the song and artist are on embossed label tape |
| Cassette | A cassette in a recorder's well. Your cover is the label, with the window cut out of it so the hubs and the tape show; the song, artist and album are typed on the write-on strip. The tape winds from the left hub to the right as the song plays. Piano keys along the front: PLAY stays down while it plays |
| Reel to reel | The face of an open-reel deck: two metal reels with your cover on their hubs, the tape running past the heads, the pack on each reel showing how far the song has got. Two VU meters on the music, milled transport keys, bat-handle switches for shuffle and repeat |
| CD | A clear portable player with its board and mechanism showing. Your cover is printed across the whole disc: a blur of its colours at speed, readable when you pause. Keys down the left; along the bottom a wide grey LCD with the track number, the clock, and the title, album and artist stepping past a character at a time |
| MiniDisc | The cartridge, large, on a brushed deck: a clear shell tinted with the cover's colour, the disc catching light inside it, a paper sticker of your cover in the label area, and the song, artist, album and year on label-maker strips. Deck keys and a small clock display beside it |
| Retro | The Winamp-style player (wear your own `.wsz` skin, below) |

The formats are drawn in code to look like the objects, and they behave like them. There's no
progress bar and no scrubbing: where you are in the song is where the arm is on the record, how
much tape has wound across, or the clock on the display. The keys are the machine's own (play,
pause, back, next, shuffle, repeat, your library, and one to change format), and they go down
under your finger. Everything turns at the speed the real thing would, coasts to a stop when
you pause, and takes its colours from the cover. They're original designs: no makers, no logos.

Perch remembers the one you picked. On the Mac app's Music page you see them all: click one to
wear it, and switch on the ones you want close at hand. Then **Style** on the Car Thing opens a
wheel of them round the knob: turn it and press, or tap one.

![Glass, Waveform, Jukebox and Retro](img/screens/looks.png)

![The Podcast look](img/screens/podcast.png)

![Vinyl, Cassette, Reel to reel, MiniDisc, and CD playing and paused](img/screens/formats.png)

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
| ![Built-in retro player](img/screens/retro.png) | ![A classic skin](img/skin.png) |

## The mini player

While music plays, the other screens keep a strip along the bottom with the cover, the track and
its time, and the keys: shuffle, previous, play (its ring fills as the track plays), next, repeat,
and the arrow up to the full player (or tap the cover). The screen above gets the rest of the
height. Turn it off in Settings on the Car Thing, on Perch for Mac's Display card, or with
`perch settings --mini off`.
