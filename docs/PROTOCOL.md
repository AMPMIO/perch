# Perch protocol (v1)

[← Perch](../README.md) · [All docs](README.md)

Newline-delimited JSON. One object per line, tagged by `"type"`. Unknown fields are ignored;
unknown types are logged and skipped. The Rust definitions in
[`crates/perch-proto`](../crates/perch-proto/src/lib.rs) are the reference.

```
module (stdio) ─┐
client (TCP)  ──┼──> perch-hub ──(TCP 7777, usually via adb forward)──> perchd
module (stdio) ─┘      ^ 127.0.0.1:7780
```

Modules and clients speak the same messages to the hub. The hub namespaces every screen and
image under the source's name (`screen.set {"id":"main"}` from module `sysmon` becomes
`sysmon/main`), and translates ids back when routing input and visibility to the owner.

## Messages

| type | direction | fields |
|---|---|---|
| `hello` | any | `v`, `role` (hub/device/module/client), `name`, `epoch` (s), `tz_offset_min` |
| `theme` | → device | any of `bg surface raised line text dim faint accent ok warn err` (`#rrggbb`), `radius`, `keepout` `[cx, cy, r]`, and style: `panel` (`card` `frame` `flat`), `deco` (`` `scanlines` `grid` `hex` `dots`), `gauge` (`ring` `segments`), `alert` (`card` `alarm`), `display` (`bold` `condensed` `narrow` `mono`), `codes`, `caps` (bools), `motion` (`slide` `fade` `wipe` `glitch` `none`), `font` (`manrope` `archivo` `figtree` `vt323` `inter`), `layout` (`object` `sleeve` `tiles` `radio` `swiss`: how Now Playing is laid out), `mode` (`overhaul`: the
fully designed Second Impact console; only the built-in `secondimpact` theme sets it, and the hub
ignores every other key for it but `keepout`). With `name`, the device first resets to its defaults, so switching themes leaves nothing behind; without it, the keys merge onto the current look. Hubs send the full built-in theme (`perch_proto::themes`) with the user's overrides applied. |
| `screen.set` | → device | `id`, `title`, `cols` (3), `rows` (2), `knob` (`nav`/`capture`), `swipe` (`capture`: left/right swipes come to you as `input` kind `swipe`, +1 = next), `voice` (push-to-talk words on this screen come to you), `back` (`capture`: Back stays on the screen and comes to you as `input` kind `back`, to go up a level; send the screen again without it to let Back leave), `hidden`, `widgets[]` |
| `screen.patch` | → device | `screen`, optional `title`, `widgets[]` (partial objects, matched by `id`) |
| `screen.remove` | → device | `id` |
| `screen.order` | hub → device | `order[]`, `presets[]` (what buttons 1-4 do: a screen id, or `prev` / `next` to page like the knob) |
| `screen.show` | → device | `id`: a bare id is the sender's own screen, a full one (`media/now`, `device/inbox`) any screen |
| `image.put` | → hub → device | `id`, and one of `png` (base64, what the device accepts), `data` (base64 any format, hub converts), `path` (file on the hub machine); `max` edge px (320); `cover`: a photo for the whole screen (turned upright from its EXIF orientation, scaled to cover 800 x 480, cropped around the upper middle); `drop`: forget the image instead (hub and device) |
| `frame` | → hub → device | `id` (image id), `jpg` (base64 JPEG, ideally 800×480): one video frame for the `video` widgets showing that image. Not cached; the device decodes only the newest per image |
| `request` | → device | `id`, `source`, `title`, `detail`, `options[]` (≤4, default Approve/Deny), `tone`, `open` (URL, bundle id or app name for the Open button), `no_voice` |
| `cancel` | → device | `id` |
| `notify` | → device | `title`, `detail`, `tone`, `ttl_s` (5), `source`, `open`, `transient` (banner only), `quiet` (center only), `chime` (a reminder: the Mac may play its alert sound); the hub sets `id` and `at` |
| `settings` | device ↔ hub ↔ clients | any of `brightness` (5-100), `auto_brightness`, `dim_after_min`, `off_after_min`, `dnd`, `important_only`, `center`, `knob_reverse`, `warm` (the warm filter), `menu` (quick-menu item ids in order: `brightness` `warm` `notifications` `quiet` `inbox` `dictate` `note` `nowplaying` `screenoff` `standby` `settings`), `menu_button` (top button held for the quick menu: 1-4, or 5 above the knob, the default; 0 = none), `holds` (what holding each top button does, 1-5: an action, `talk:<agent>` or a screen id; wins over `menu_button`), `back_press` (`back`), `back_hold` (`talk`), `banner_size` (`compact`/`standard`/`large`), `banner_text` (80-180 %), `banner_secs` (0 = as sent), `banner_opacity` (40-100), `banner_font` (`theme`/`rounded`/`inter`/`manrope`/`condensed`/`serif`/`mono`/`pixel`), `banner_colors` (`theme`/`dark`/`light`/`tone`); the device sends the full set on connect and on every change. Actions: `menu` `back` `talk` `note` `dictate` `warm` `quiet` `dnd` `inbox` `standby` `nowplaying` `playpause` `nexttrack` `prevtrack` `screenoff` `settings` `prev` `next` |
| `decision` | device → requester | `id`, `choice`, `index`, `via` (`knob`/`touch`/`voice`/`dismiss`/`open`), `text` (voice reply) |
| `input` | device → screen owner | `screen`, `kind` (knob/press/back/preset/tap/select/tab/swipe), `widget`, `value` |
| `audio` | device → hub | push-to-talk: `stream`, `seq` (0 = mic opened), `rate` (16000), `pcm` (base64 mono S16LE, 100 ms), `end`, `screen`, `request` (popup being answered), `mode`, `to` (an agent's name: a button held for it; the words go to the Bots screen whatever showed) |
| `voice` | hub → device, hub → module; client → hub | `stream`, `screen`, `text` or `error`, `request`, `via` (`reply`/`module`/`paste`/`hotkey`), `to` (the agent it was said to). From a client: typed `text` for `screen` (default: the one showing), delivered as if spoken (`perch say`) |
| `mic` | hub → modules | `on`: the mic opened or closed (the media module pauses and resumes) |
| `listen` | module → device | open the Car Thing's mic for `screen` (bare: yours), as if TALK were tapped; `auto`: a call's turn, which ends by itself when you stop talking (or after 12 s of nothing), with the music kept paused between turns; `stop`: the call is over (closes its mic, lets the music play) |
| `visible` | device → all | `screen` |
| `ping` / `pong` | any | `pong.pending` |
| `screenshot` | → device | saves `/tmp/perch-shot.png` on the device |
| `log` | any | `level`, `msg` |

## Widgets

Common: `id` (required), `kind`, `label` (small caps heading), `tone`
(`ok`/`warn`/`err`/`accent`/`dim`), `at` `[col,row]`, `span` `[cols,rows]`, `style`.

| kind | uses |
|---|---|
| `stat` (default) | `text` big value, `sub` |
| `gauge` | `value` / `max` (1.0) as a 270° ring, `text` in the middle, `sub` |
| `bar` | `value` / `max`, `text`, `sub` |
| `spark` | `values[]` sparkline (scaled to `max` or the series max), `text`, `sub` |
| `bars` | `values[]` vertical bars 0..`max` (per-core CPU etc.), `text`, `sub` |
| `list` | `items[]` of `{label, value, tone}`; a tone draws a status dot |
| `menu` | touch/knob list: `items[]` of `{label, sub, value, tone}`, `tabs[]` + `tab`, `sel`; `text` is the empty-state message |
| `text` | `text` wrapped paragraph |
| `clock` | local time from the hub's clock; `sub` overrides the date |
| `image` | `image` id, cover-fit with rounded corners |
| `bot` | an agent's face: `label` name, `state` (`idle`/`starting`/`listening`/`thinking`/`talking`/`error`, animated by the device), `tone` colour (`#rrggbb`), `text` latest answer, `sub` what you said or what it's doing, `items[]` the roster (`label`, `sub` kind/model, `tone`) drawn as dots, `sel` this bot, `controls` `mute` when it reads answers aloud (plus `muted` while that's off), `call` when it takes voice calls (plus `calling` during one and `mic-muted` while your mic is off in it). The themes' agent screens report their keys as taps on `<id>#new`, `#stop`, `#log`, `#mute`, `#call` and `#cancel` (in a call: hang up). TALK starts the device's mic itself, and CANCEL while it's on throws the recording away (`audio` with `mode: "cancel"` on the last chunk) |
| `video` | `image` id fed by `frame` messages, cover-fit; `label` in a pill (red dot while frames arrive, "paused" after 2 s without); `text` while waiting for the first frame; `style: "full"` fills the screen, no header |
| `nowplaying` | `text` title, `sub` artist, `items[0].label` album (its `sub` the year, its `value` the track number, `"3/9"`), then `items[]` with `value` `"next"` (what plays next, `sub` the artist) and `"played"` (what just played, newest first), `label` source, `image` art (the Jukebox look also shows `art-p1`/`art-p2`/`art-n1`/`art-n2` from the same namespace beside it), `value` position s, `max` duration s, `playing`, `level` volume 0..1; `style`: `modern` (the theme's own), `glass`, `waveform`, `jukebox` or `retro`; `looks[]` the looks the Style key's picker offers (taps come back as `<id>#look:<name>`); `controls[]` (`shuffle` `repeat` `library` `style`), `shuffle` (`off`/`on`/`smart`), `repeat` (`off`/`one`/`all`) |

Animation is the device's job: gauge/bar values ease to new targets, media position advances on
its own while `playing`, and a changed `level` shows a volume ring. Send state, not frames.

## Input

The knob pages between screens unless the visible screen has `"knob": "capture"`, in which case
turns and presses go to its owner as `input`. Back returns to the first screen; presets 1-4 jump
to `screen.order.presets` (or arrive as `input kind=preset` when unassigned). Taps report the
widget id; `nowplaying` reports `<id>#prev`, `<id>#toggle`, `<id>#next` for its transport, and a `bot` on a theme's agent screen `<id>#new`, `#stop`, `#log`, `#mute`, `#prev`, `#next`.
While a `request` is open it owns every control: the knob scrolls its text and then moves
through the options, press/tap picks, Back or preset 1 dismisses, 2 opens `open` on the Mac, 3
snoozes it for 10 minutes and 4 shows the next one.

**Taps.** Taps report the widget id. `nowplaying` reports zones as `<id>#<zone>`: `prev`,
`toggle`, `next`, `shuffle`, `repeat`, `library`, `style` (retro adds `play`, `pause`, `stop`), and
`seek` / `vol` with `value` = tapped fraction × 1000.

**Menus.** On a screen with a `menu` widget the knob moves the highlight (on the device, no round
trip), vertical swipes page, and a press or tap sends `kind=select` with the row index; tapping a
tab sends `kind=tab`. Sending `items`, `tab` or `sel` resets the highlight.

**The device's own screens.** `device/stats`, `device/inbox` (Notification Center) and
`device/settings` belong to perchd; `screen.show` with `device/menu` opens the quick menu
(holding button 5, above the knob, does the same on the device). `screen.show` with a `device/...` id passes through the hub
unchanged. Opening a notification there is a local popup: its `Open` and `Clear` come back as
`decision` with `id: "note:<id>"` and `via: "open"` / `"clear"` (`note:*` = clear all), which the
hub uses to open the notification's target and to stop replaying it.

**Hidden screens** (`"hidden": true`) stay out of the pager and swipe rotation. Open one with
`screen.show`; Back returns to the screen the user came from.

**Push-to-talk.** Holding Back for ~0.5 s records from the Car Thing's microphones until release;
a double-press records until the next press; a single short press is still Back. The device
streams `audio` to the hub. With a popup open the transcript comes back as `voice` with `request`
set, the device shows it for 3 s and then sends a `decision` with `via: "voice"` and `text`.
Otherwise the hub routes it by `[voice] target`: to the screen's module, pasted into the front
app, or (with `hotkey`) the hub holds the dictation app's shortcut for as long as the mic is on.

## Keep-out zone

The Car Thing's knob overlaps the top-right of the panel. The device treats a circle (measured:
centre `912,148`, radius `176`, plus an 8 px gap) as off-limits: grid cells that would reach under
it are narrowed, lists and menus stop each row short of it, and the header and dialogs avoid it.
Override with `theme.keepout` if your unit or viewing angle differs; `[0,0,0]` disables it.
