# Customise layouts

*Move, resize and hide tiles, or build a screen of your own.*

[← Perch](../README.md) · [All docs](README.md)

## Customising layouts

Modules send their default layout; yours lives in `~/.config/perch/layouts.json` and wins. It is hot-reloaded,
so changes appear on the device within a couple of seconds:

```json
{
  "sysmon/main": {
    "widgets": {
      "mem":   { "at": [1, 0] },
      "cores": { "hidden": true },
      "top":   { "at": [3, 0], "span": [1, 2] }
    }
  }
}
```

Per screen: `cols`, `rows`, `title`, `hidden` (true keeps it off the Car Thing while its module
keeps running; false shows one its module hides). Per widget: `at`, `span`, `hidden`, `style` (e.g. `"retro"`), `label`.
This is the file the Mac app's screen builder edits.

A key under `mix/` is a screen of your own, made of other screens' tiles:

```json
{
  "mix/desk": {
    "title": "Desk",
    "tiles": [
      { "from": "sysmon/main", "widget": "cpu" },
      { "from": "work/focus", "widget": "focus" },
      { "from": "gaming/main", "widget": "ping" }
    ],
    "widgets": { "work/focus#focus": { "span": [1, 2] } }
  }
}
```

Each tile keeps working: the hub copies its module's updates over (on the mix its id is
`<screen>#<widget>`), sends taps on it back to that module, and tells the module its screen is
showing so it keeps the tile fresh. A tile hidden on its own screen can still go on yours. The
player, bot faces and video can't be borrowed (they need the whole screen); a tile whose module
isn't running says so.
