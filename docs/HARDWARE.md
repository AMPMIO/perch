# Car Thing (superbird) notes

[← Perch](../README.md) · [All docs](README.md)

Probed over ADB on a unit running Spotify's stock OS v8.9.2 with ADB enabled
(ThingLabs/DeskThing-flashed). Perch runs on top of that stock system, no reflashing.

| | |
|---|---|
| SoC | Amlogic S905D2-class, 4x Cortex-A53, `interactive` governor, up to 1.8 GHz |
| RAM / storage | 512 MB, no swap; 4 GB eMMC. A/B system slots (512 MB, read-only ext4), `data` 2 GB rw on `/var`, `settings` on `/var/lib` |
| GPU | Mali-G31 MP1, vendor `mali_kbase` + **32-bit** `libMali.so` (EGL/GLES2) |
| Display | 480x800 portrait LVDS panel, used landscape. DRM/KMS `card0` only, no `/dev/fb0`. Primary + cursor plane, atomic props, no hardware rotation |
| Input | `gpio-keys`: back = KEY_ESC (1), presets = KEY_1..KEY_4 (2..5), knob press = KEY_ENTER (28). `rotary@0`: REL_HWHEEL ±1. `tlsc6x`: multitouch 0..480 x 0..800 |
| Sensors | TMD2772 ambient light + proximity (`iio:device0`), SAR ADC, 5 thermal zones |
| Audio | PDM microphone array, capture only. No speaker |
| Radio | Bluetooth (UART). No Wi-Fi |
| OS | Buildroot 2019.02, kernel 4.9.113 (aarch64) with a 32-bit armhf userland (glibc 2.30) |
| Stock UI | supervisord → Weston (DRM) → Chromium 69 kiosk with remote debugging on :2222 |
| USB gadget | `ffs.adb` + `rndis.usb0` only. No NCM/ECM/ACM/HID/mass-storage functions and no TUN in the kernel, so macOS gets no network interface; Perch uses `adb forward` |

## Things that bit us

* **Rotation.** Weston's `transform=90` means the landscape image's top edge sits on the panel's
  right side: physical `(px, py)` shows logical `(py, 479 - px)`.
* **Reading the screen back.** Scanout capture via GETFB + PRIME + mmap returns stale cache lines
  unless bracketed with `DMA_BUF_IOCTL_SYNC` (START/END | READ). The panel itself was fine.
* **DRM master handoff.** After stopping Weston, retry `set_crtc` for a few seconds; Weston can
  still hold master while it exits.
* **Fonts.** Eagerly parsed fonts cost ~50 MB RSS and ~2 s startup on this CPU; the lazy
  `ab_glyph` cache brought perchd to ~6 MB.

## Recovery

Perch runs from `/tmp`, so a reboot returns the device to its previous UI. Before experimenting
with firmware, dump both units with [superbird-tool](https://github.com/thinglabsoss/superbird-tool).
Amlogic USB burn mode (hold buttons 1 + 4 while plugging in) can restore a bad flash.
