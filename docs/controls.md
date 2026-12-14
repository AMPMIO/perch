# Controls

*The quick menu, settings on the Car Thing, and designing round the knob.*

[← Perch](../README.md) · [All docs](README.md)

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
| ![Quick menu](img/screens/radial.png) | ![Notification level](img/screens/radial-notify.png) | ![Brightness dial](img/screens/radial-brightness.png) |

* **Brightness** opens a dial up the arc: turn to change it live, past 100% for automatic,
  below 5% for Off (the screen goes dark while you're there; press to turn it off until the
  next touch), press to keep, Back to undo
* **Notifications** opens a second ring: All, Important only (banners just for agent
  questions, warnings and errors), Quiet for 1 hour, Do not disturb
* **Warm filter** (less blue, softer contrast), **Quiet 1 h**, **Inbox**, **Dictate** (mic on
  until you press Back), **Now Playing**, **Screen off** (any touch wakes it) and **Settings**
  act at once

`perch show menu` opens it from a script, which is handy for testing.

**Perch for Mac → Buttons** draws the Car Thing: click a button to choose the screen it opens,
which top button opens the quick menu when held (or none), the knob's direction and whether
holding Back is push-to-talk. On the right, switch quick-menu items on or off and put them in
order; the little screen shows the wheel as the Car Thing will.

![Buttons page in Perch for Mac](img/app-buttons.png)

## Settings on the Car Thing

The last screen in the pager (turn the knob left from the first one) is **Settings**:

* **Brightness**: press, then turn the knob (5-100%). Choosing a level switches off
  **Automatic brightness** until you switch it back on. Automatic is Perch's own: it follows
  the light sensor from 30% in a dark room up to full brightness in daylight (the stock
  light-sensor service, which perchd stops, turned a dim room nearly black on this panel)
* **Warm filter**: less blue and softer contrast over everything, for late hours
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
perch settings --warm on
perch settings --mini off
perch show settings
```

## Designing for the knob

The knob overlaps the top-right of the screen. Perch treats it as a keep-out zone (see
[docs/PROTOCOL.md](PROTOCOL.md#keep-out-zone)): layouts, lists, headers and dialogs all stop
short of it, and the media players keep their controls along the bottom.
