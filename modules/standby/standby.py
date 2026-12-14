#!/usr/bin/env python3
"""Standby: the weather and your photos for the Car Thing's standby faces.

Weather from Open-Meteo (no key, no account) for PERCH_WEATHER_CITY (a place name, e.g.
"Zürich"), every 15 minutes: a hidden screen standby/weather that the Weather face reads.

Photos from PERCH_PHOTOS_DIR (default ~/Pictures/Perch Standby): up to 12 at a time, sent as
images photo/0..11 and swapped for others every hour; the Photo frame face pans over them.
Perch for Mac's Standby page sets both and lets you drop photos in.
"""
import json
import os
import random
import shlex
import sys
import threading
import time
import urllib.parse
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

CITY = os.environ.get("PERCH_WEATHER_CITY", "").strip()
PHOTOS = os.path.expanduser(os.environ.get("PERCH_PHOTOS_DIR", "") or "~/Pictures/Perch Standby")
MAX_PHOTOS = 12
EXT = (".jpg", ".jpeg", ".png", ".heic", ".webp", ".tif", ".tiff")

# WMO weather codes (Open-Meteo) in plain words
CODES = {
    0: "Clear", 1: "Mostly clear", 2: "Partly cloudy", 3: "Cloudy", 45: "Fog", 48: "Freezing fog",
    51: "Light drizzle", 53: "Drizzle", 55: "Heavy drizzle", 56: "Freezing drizzle", 57: "Freezing drizzle",
    61: "Light rain", 63: "Rain", 65: "Heavy rain", 66: "Freezing rain", 67: "Freezing rain",
    71: "Light snow", 73: "Snow", 75: "Heavy snow", 77: "Snow grains", 80: "Showers", 81: "Showers",
    82: "Heavy showers", 85: "Snow showers", 86: "Snow showers", 95: "Thunderstorm", 96: "Thunderstorm, hail",
    99: "Thunderstorm, hail",
}

p = Perch("standby")
_place = None


def get(url, timeout=12):
    req = urllib.request.Request(url, headers={"User-Agent": "Perch (github.com/AMPMIO/perch)"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.load(r)


def place():
    """(latitude, longitude, name) for the configured city, looked up once."""
    global _place
    if _place is None and CITY:
        try:
            q = urllib.parse.urlencode({"name": CITY, "count": 1, "language": "en", "format": "json"})
            res = get(f"https://geocoding-api.open-meteo.com/v1/search?{q}").get("results") or []
        except Exception as e:
            print(f"standby: looking up {CITY!r}: {e}", file=sys.stderr)
            return None
        if res:
            r = res[0]
            _place = (r["latitude"], r["longitude"], r.get("name", CITY))
        else:
            print(f"standby: no place called {CITY!r}", file=sys.stderr)
            _place = False
    return _place or None


def weather():
    loc = place()
    if not loc:
        return
    lat, lon, name = loc
    q = urllib.parse.urlencode({
        "latitude": lat, "longitude": lon, "timezone": "auto", "forecast_days": 2,
        "current": "temperature_2m,weather_code,apparent_temperature",
        "hourly": "temperature_2m", "daily": "temperature_2m_max,temperature_2m_min",
    })
    try:
        d = get(f"https://api.open-meteo.com/v1/forecast?{q}")
    except Exception as e:  # offline, rate-limited: keep the last one
        print(f"standby: weather: {e}", file=sys.stderr)
        return
    cur = d.get("current", {})
    temp = round(cur.get("temperature_2m", 0))
    feels = round(cur.get("apparent_temperature", temp))
    what = CODES.get(cur.get("weather_code"), "")
    hi = round(d["daily"]["temperature_2m_max"][0])
    lo = round(d["daily"]["temperature_2m_min"][0])
    # the next 12 hours from now
    times = d["hourly"]["time"]
    now = cur.get("time", times[0])[:13]
    start = next((i for i, t in enumerate(times) if t[:13] >= now), 0)
    nxt = d["hourly"]["temperature_2m"][start:start + 13]
    sub = f"{what} · feels {feels}° · H {hi}° L {lo}°"
    p.screen("weather", [
        w.stat("now", name, text=f"{temp}°", sub=sub),
        w.spark("next", "Next 12 hours", values=nxt, sub=f"{round(min(nxt))}° – {round(max(nxt))}°" if nxt else ""),
    ], title="Weather", cols=1, rows=2, hidden=True)


# Perch for Mac's Standby page keeps your choice next to the photos: which are on, in what order.
ARRANGE = os.path.join(PHOTOS, ".perch-photos.json")


def photo_list():
    """The photos that are on, in your order (new ones at the end)."""
    try:
        names = [f for f in os.listdir(PHOTOS) if f.lower().endswith(EXT) and not f.startswith(".")]
    except FileNotFoundError:
        os.makedirs(PHOTOS, exist_ok=True)
        return []
    try:
        with open(ARRANGE) as fh:
            arr = json.load(fh)
    except (OSError, ValueError):
        arr = {}
    order, off = arr.get("order") or [], set(arr.get("off") or [])
    rank = {n: i for i, n in enumerate(order)}
    names.sort(key=lambda n: (rank.get(n, len(order)), n.lower()))
    return [os.path.join(PHOTOS, n) for n in names if n not in off]


_sent = []
_round = 0


def photos(next_set=False):
    """Send up to 12 in your order; with more than 12, the next 12 each hour."""
    global _sent, _round
    files = photo_list()
    if next_set and len(files) > MAX_PHOTOS:
        _round += 1
    start = (_round * MAX_PHOTOS) % len(files) if len(files) > MAX_PHOTOS else 0
    pick = (files[start:] + files[:start])[:MAX_PHOTOS]
    if pick == _sent:
        return
    for i in range(len(pick), len(_sent)):
        p.drop_image(f"photo/{i}")  # fewer than before: take the rest out of the frame
    for i, f in enumerate(pick):
        if f.lower().endswith((".heic", ".tif", ".tiff")):
            # the hub reads jpeg/png/webp; let macOS convert the rest
            out = os.path.join(os.environ.get("TMPDIR", "/tmp"), f"perch-photo-{i}.jpg")
            if os.system(f"sips -s format jpeg -Z 1600 {shlex.quote(f)} --out {shlex.quote(out)} >/dev/null 2>&1") != 0:
                continue
            f = out
        p.image(f"photo/{i}", path=f, cover=True)  # upright, covering the screen
        time.sleep(0.3)  # don't flood the device
    _sent = pick


def photo_loop():
    last_dir, last_round = None, 0.0
    while not p.closed:
        try:
            mtime = os.stat(PHOTOS).st_mtime
        except FileNotFoundError:
            mtime = None
        hourly = time.time() - last_round > 3600
        if mtime != last_dir or hourly:
            photos(next_set=hourly and last_dir is not None)
            last_dir, last_round = mtime, time.time()
        p._closed.wait(30)


threading.Thread(target=photo_loop, daemon=True).start()
if CITY:
    p.every(15 * 60, weather)
else:
    print("standby: no PERCH_WEATHER_CITY set, so no weather face", file=sys.stderr)
    p.run_forever()
