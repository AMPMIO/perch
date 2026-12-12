# Write a module

*Anything that prints JSON lines can put a screen on the Car Thing.*

[← Perch](../README.md) · [All docs](README.md)

## Writing a module

```python
from perch_sdk import Perch, w           # sdk/python/perch_sdk.py, stdlib only

p = Perch("backups")
p.screen("main", [
    w.list("jobs", "Jobs", [("Photos", "3h ago", "ok"), ("Offsite", "failed", "err")]),
    w.gauge("disk", "Disk", 0.71, "71%", sub="of 27 TB"),
], title="Backups", cols=2, rows=1)

if p.ask("Retry offsite sync?", "Last error: timeout", ["Retry", "Later"]) == "Retry":
    ...
```

Run it by hand (it connects to the hub on `127.0.0.1:7780`) or let the hub supervise it via
`hub.toml` ([example](../examples/hub.toml)). The built-in `sysmon` module is the Rust reference.

## The `perch` command

`perch ask`, `perch notify`, `perch show`, `perch settings`, `perch say` and `perch play` reach the
Car Thing from any script or shell. See [Agents](agents.md#anything-else) and
[Notifications](notifications.md).

## Preview without hardware

`perch-sim` runs the device's own renderer on your computer and writes PNGs, from a script of
protocol messages plus a few directives (show a screen, turn the knob, wait, render):

```sh
python3 examples/make-art.py      # the demo album art and photo
cargo run -p perch-ui --bin perch-sim -- examples/showcase.jsonl
```

`python3 scripts/gallery.py` renders every screenshot in these docs: each screen in Daylight
into `docs/img/screens/`, and the built-in themes into `docs/img/themes.png`.

## Further reading

* [Protocol](PROTOCOL.md): every message, widget kind and input event
* [Architecture](ARCHITECTURE.md): how the hub, the device and the renderer fit together
* [Hardware notes](HARDWARE.md): the Car Thing's quirks, and how to recover it

