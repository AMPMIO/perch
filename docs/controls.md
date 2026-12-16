# Controls

*The buttons, the quick menu, settings on the Car Thing, and designing round the knob.*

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

**Perch for Mac → Buttons** draws the Car Thing: click a button to choose what it does. On the
right, switch quick-menu items on or off and put them in order; the little screen shows the
wheel as the Car Thing will.

![Buttons page in Perch for Mac](img/app-buttons.png)

## Buttons

Each of the five top buttons and Back does one thing when pressed and another when held (half
a second). Out of the box: buttons 1-4 open the screens you picked, holding 5 opens the quick
menu, Back goes back and holding it is push-to-talk to the screen you're on. Any of them can be
set to:

* **open a screen**, or page to the previous or next one like the knob
* **the quick menu**
* **talk to an agent**: hold it on any screen, say what you want, let go. The words go to that
  agent on the Bots screen, and its answer comes back as a banner unless you're looking at it
* **a quick note**: held, it records while you hold and saves when you let go, to the note
  destination on the Voice page; pressed, it records until the next press
* **dictate** to the screen you're on, **play / pause**, **next** or **previous track**, **Now
  Playing**, the **warm filter**, **Quiet for an hour**, **Do not disturb**, the **Notification
  Center**, **Standby**, **Screen off**, **Settings**, or **nothing**

A button with a hold acts as you let go (so it can tell a press from a hold); one without acts
at once. Things that record start at half a second and send when you let go. When Back's hold
records, a double-press keeps the mic on until the next press. In the quick menu, a question,
standby or a game, Back is always Back, and buttons 1-4 still pick a question's answers.

The **Agents** page sets the same thing the other way round: pick, per agent, the button you
hold to talk to it.

The setting lives on the device with the rest (`holds` for the five buttons, `back_press`,
`back_hold`; presses of the top buttons are the hub's `presets`, a fifth for button 5).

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
