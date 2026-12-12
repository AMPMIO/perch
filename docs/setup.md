# Get started

*Set Perch up with the Mac app, or by hand from a terminal.*

[← Perch](../README.md) · [All docs](README.md)

## Perch for Mac

The easiest way in. `apps/perch-app` is a small Mac app (Tauri) that sets everything up and lets
you arrange things without touching a file:

* **Device setup**: finds the Car Thing over adb, makes a verified backup, installs Perch as the
  boot screen (or restores the stock UI), and starts the hub at login
* **Screens**: show or hide each screen with a switch, and a drag-and-drop builder over a
  pixel-exact preview (the same renderer the device
  runs): move tiles (drop one on another to swap them), resize, hide and rename them, add hidden
  ones back from the tile list, change the grid, pick the pager order. **New screen** makes one of
  your own from any screens' tiles (CPU next to your focus timer and ping, say). The player and the
  Bots screen are made for the whole screen, so their layout is fixed. It writes `layouts.json`;
  the device updates within two seconds
* **Modules**: each module's screens, on/off, whether it's running (with its log) and what it needs
* **Agents**: the agent CLIs on this Mac (Claude Code, Hermes, Grok, Gemini CLI, Codex): sign in or
  install them in Terminal with one click, choose which get a face on the Bots screen, connect
  Claude's questions and permission prompts, Herdr, and install the `perch` command
* **Music**: connect Spotify, and classic `.wsz` skins for the retro player; **Voice**:
  push-to-talk, where your words go, speech recognition; **Notifications**: hub-wide switches, do
  not disturb, the Notification Center; **Appearance**: theme, accent colour, brightness and idle
  behaviour
* A live view of what the Car Thing is showing, and a menu-bar icon

```sh
apps/perch-app/build-app.sh      # -> apps/perch-app/src-tauri/target/release/bundle/macos/Perch.app
```

`build-app.sh` signs perch-hub with your Developer ID or Apple Development certificate if you
have one (`scripts/sign-mac.sh`), so the Accessibility permission push-to-talk needs survives
rebuilds. macOS only notices a new grant when the hub restarts.

Everything it changes is a plain file in `~/.config/perch/` that perch-hub hot-reloads, so the hub
keeps working with or without the app, and on a homelab box with no app at all.

## Quick start (by hand)

You need a Car Thing with ADB access (for example one flashed with the ThingLabs image via
[superbird-tool](https://github.com/thinglabsoss/superbird-tool), as DeskThing does) and Rust.

```sh
rustup target add aarch64-unknown-linux-musl
git clone https://github.com/AMPMIO/perch && cd perch

scripts/device.sh up --build       # build perchd, push it to /tmp, take over the screen
cargo run --release -p perch-hub   # on your computer: device link + system monitor
python3 modules/examples/hello.py  # a module in 30 lines (in another terminal)
```

`scripts/device.sh down` (or a reboot) gives the screen back to the stock UI.
`scripts/device.sh shot out.png` captures the panel.

### Make it permanent

```sh
scripts/device.sh install        # perchd becomes the boot UI (stock Chromium/Weston switched off, originals kept on the device)
scripts/device.sh uninstall      # back to the stock boot UI
scripts/macos/install-hub.sh     # perch-hub as a login item (LaunchAgent); '... uninstall' removes it
```

Take a full backup first: `scripts/device-backup.sh` reads every partition over adb, verifies each against the
device and saves them to `~/Perch Backups/`. The install only edits a few files on the system partition and never
touches the bootloader or kernel.
