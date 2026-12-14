# Themes

*Seven looks for the Car Thing and Perch for Mac, each with its own Now Playing, and a filter for late hours.*

[← Perch](../README.md) · [All docs](README.md)

## Themes

![Now Playing in each built-in theme](img/themes.png)

![The system monitor, the Bots screen and an agent question in each theme](img/themes-screens.png)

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
- **Nocturnal**: for late nights. A near-black ground, dim warm type, one low red, and the
  cover turned down, so the little screen gives off as little light (and as little blue) as it
  can.
- **Phosphor**: a late-90s field radio on a green CRT. Scan lines, a dithered picture window,
  blocky readouts, the knob as a tuning dial, and the track as a subtitle. Its Bots screen is a
  call on the radio: your agents are the stations round the knob, and HOLD TO TALK is the big key.
- **Swiss**: white paper, black ink, one red. A huge flush-left title on a six-column grid and
  seven equal squares to press.

Pick one on the Appearance page of Perch for Mac (each tile is the screen your Car Thing is
showing, drawn in that theme), or in hub.toml:

```toml
[theme]
name = "sleeve"
accent = "#ff3b8d"   # optional: any key here overrides the theme's own
```

### Day and night

**Follow the Mac**: with Daylight or Nightfall picked, switch this on (Appearance page) and the
Car Thing and Perch for Mac use Daylight while macOS is light and Nightfall when it turns dark.
With the Mac's appearance on Auto, that's sunset.

**Warm filter**: less blue, whites a little lower and blacks a little lifted, over any theme
(like a monitor's eye-saver mode). Switch it from the quick menu, the Settings screen on the Car
Thing, the Car Thing display card in Perch for Mac or `perch settings --warm on`. It can also come
on when the Mac turns dark and go off when it's light again; switching it by hand in between
sticks until the next change. It costs about 3 ms a frame on the Car Thing.

```toml
[appearance]
follow_mac = true       # Daylight by day, Nightfall by night
warm_with_dark = true   # the warm filter with the Mac's dark mode
```

### Your own

Make your own on the Appearance page: start from any theme, change every colour, the panels,
type, gauges, alerts and motion, and watch it on the current screen as you go. Or by hand: copy
[`examples/themes/mine.toml`](../examples/themes/mine.toml) to `~/.config/perch/themes/<name>.toml`,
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

![Second Impact: the launch sequence, Now Playing, and a question](img/second-impact.png)

There's one more theme, and it isn't in the list. Find it at the bottom of the Appearance page.

It isn't a palette: it's a fully designed emergency console, the same for everyone and not
editable. Starting it takes over Perch for Mac and the Car Thing together: an alarm, a title card,
a countdown and a sync rate filling, then the launch, a white flash and everything in its colours.
On the Car Thing every screen gets a slanted tab with its sector code, status cells, a crawling
hazard band, a seconds-ticking clock and a ruler that never stops; a scan sweeps the hex field; a
ticker along the bottom streams codes and the system state; a gauge running hot gets a CAUTION or
a blinking DANGER flag. Now Playing becomes a title card: the song in tall type, the cover in
duotone under a crosshair, time remaining to the hundredth, a segmented progress bar with a marker
riding the ring round the knob, and hexagonal keys. A question strobes in as a full-screen ALERT,
then settles into an approval console: three vote panels (the agent asking, the link to the hub,
and you, which reads 審議中 until the knob points at an answer, then 可決 or 否決), how long it
has waited (nothing is ever denied on its own), and the answers as big chamfered keys. The Bots
screen is a consensus console and lists a numbered index with a blinking cursor. It's always
moving, so it draws 30 frames a second (Now Playing and questions take about 6 ms a frame on the
Car Thing).
Stand down from the same place to get your own theme back as it was. Inspired by 90s anime mecha
interfaces; every name, code and letter in it is Perch's own.
