# Notifications

*Banners, the Notification Center, and how to quiet them.*

[← Perch](../README.md) · [All docs](README.md)

## Notification Center

![The header badge: two waiting, one a question](img/screens/header-badge.png)

Notifications show as a banner and wait on the **Notifications** screen, next to questions you
put off with **Later** (or that arrived during do not disturb). A badge in the header counts
them: accent when a question is waiting. Tap the badge, or page to the screen with the knob.
Press a notification to read it all, clear it or open it on the Mac; **Clear all** is at the
bottom. The hub keeps the last 50 and refills the screen if perchd restarts.

| | |
|---|---|
| ![Notification Center](img/screens/inbox.png) | ![Settings on the Car Thing](img/screens/settings.png) |

```sh
perch notify "Backup finished" -d "412 GB in 3h 12m" --tone ok --source homelab
perch notify "Disk 4 is warm" --tone warn --open https://nas.local    # Open button on the device
perch notify "Playing Strobe" --banner-only                            # banner, not kept
```

From Python: `p.notify(title, detail, tone="ok", keep=True, open=None, source="", chime=False)`.

## How banners look

**Perch for Mac → Notifications → How banners look** changes the banners on the Car Thing:
text size (80-180% of the theme's), size (compact, one line; standard; large, the whole message
over up to three lines), how long they stay (or as long as each sender asks), how see-through
they are, the typeface (the theme's, rounded, Inter, Manrope, condensed, serif, monospace or
pixel) and the colours (the theme's, always dark, always light, or the notification's own
colour). **Show a test banner** sends one to look at. Every theme starts from its own look.

![Banners: standard, large at 140%, compact and dark, in the notification's colour, light and see-through, pixel](img/screens/banners.png)

## Sound

The Car Thing has no speaker, so **Sound** on the same page has the Mac play one of its alert
sounds when a banner comes up: off (the default), for Perch's own reminders (stand up, water,
look away, focus blocks and the day's wrap-up), or for every banner. Nothing plays in Do not
disturb, or for a banner Important only keeps quiet. A module marks a reminder with
`chime=True`; hub.toml has it as `[notifications] sound = "reminders"` and `sound_name = "Glass"`.

Switches, from most to least drastic:

| | where | effect |
|---|---|---|
| `[notifications] enabled = false` | hub.toml / Mac app | the hub drops notifications |
| `[notifications] requests = false` | hub.toml / Mac app | agent questions are answered `off` at once, so agents ask on the computer |
| Notification Center off | Car Thing Settings / Mac app | no Notifications screen or badge; banners still show |
| Important only | quick menu / Car Thing Settings / Mac app / `perch settings --level important` | banners only for agent questions, warnings and errors |
| Do not disturb | quick menu / Car Thing Settings / Mac app / `perch settings --dnd on` | no banners; questions wait in the center (moon in the header); "Quiet for 1 hour" turns itself off |
