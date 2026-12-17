#!/usr/bin/env python3
"""Now Playing for macOS: Spotify and Apple Music.

Reads and controls the desktop apps over AppleScript (no login needed). If you connect Spotify's
Web API (see spotify_api.py) you also get the library browser, repeat-one and voice search.

  knob          volume                       knob press   play / pause
  transport     prev / play-pause / next     progress bar tap to seek
  shuffle       on / off                     repeat       off -> one -> all -> off
  Library       playlists, albums, artists, recent (Apple Music: playlists)
  Retro/Modern  switch the player skin (remembered)
  hold Back     say "play <song>", "album <name>", "playlist <name>", "artist <name>",
                "pause", "next", "shuffle on", ...
  visualiser    the bars follow what the Mac is playing (visualiser.py; macOS asks once for
                Screen & System Audio Recording). PERCH_MEDIA_VISUALISER=off turns it off.

Only talks to an app that is already running (checked with pgrep), so it never launches one.
The first time, macOS asks once for permission (Privacy & Security -> Automation).
"""
import json
import os
import queue
import re
import subprocess
import sys
import threading
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "sdk", "python"))
sys.path.insert(0, HERE)
from perch_sdk import Perch, w  # noqa: E402
from spotify_api import Spotify, SpotifyError  # noqa: E402
from visualiser import Visualiser  # noqa: E402

D = "\x1f"
APPS = {
    "Spotify": """tell application "Spotify"
  set d to ASCII character 31
  set s to player state as string
  if s is "stopped" then return "stopped"
  set t to current track
  return s & d & (name of t) & d & (artist of t) & d & (album of t) & d & (player position as string) & d & ((duration of t) / 1000 as string) & d & (artwork url of t) & d & (sound volume as string) & d & (id of t) & d & (shuffling as string) & d & (repeating as string) & d & (track number of t as string)
end tell""",
    "Music": """tell application "Music"
  set d to ASCII character 31
  set s to player state as string
  if s is "stopped" then return "stopped"
  set t to current track
  return s & d & (name of t) & d & (artist of t) & d & (album of t) & d & (player position as string) & d & (duration of t as string) & d & "" & d & (sound volume as string) & d & (persistent ID of t) & d & (shuffle enabled as string) & d & (song repeat as string) & d & (track number of t as string) & d & (track count of t as string) & d & (year of t as string)
end tell""",
}
MUSIC_ART = """tell application "Music"
  try
    set raw to raw data of artwork 1 of current track
  on error
    return "none"
  end try
end tell
set f to open for access (POSIX file "%s") with write permission
set eof f to 0
write raw to f
close access f
return "ok\""""
CONTROLS = ["shuffle", "repeat", "library", "style"]
PREFS = os.path.expanduser("~/.config/perch/media.json")


def running(app):
    return subprocess.run(["pgrep", "-xq", app]).returncode == 0


def osa(script, timeout=5):
    try:
        r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None
    if r.returncode != 0:
        print(f"osascript: {r.stderr.strip()[:200]}", file=sys.stderr)
        return None
    return r.stdout.strip()


def q(s):
    """Quote a string for AppleScript."""
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def num(s):
    try:
        return float(s.replace(",", "."))
    except (ValueError, AttributeError):
        return 0.0


def poll(app):
    t0 = time.time()
    out = osa(APPS[app])
    if not out or out == "stopped":
        return None
    f = out.split(D)
    if len(f) < 11:
        return None
    shuffle = "on" if f[9] == "true" else "off"
    if app == "Spotify":
        repeat = "all" if f[10] == "true" else "off"
    else:
        repeat = {"one": "one", "all": "all"}.get(f[10], "off")
    more = f[11:] + ["", "", ""]
    whole = lambda v: int(num(v)) or None  # noqa: E731
    return {"app": app, "playing": f[0] == "playing", "title": f[1], "artist": f[2], "album": f[3],
            "pos": num(f[4]), "dur": num(f[5]), "art": f[6], "vol": num(f[7]) / 100.0, "id": f[8],
            "shuffle": shuffle, "repeat": repeat, "n": whole(more[0]), "of": whole(more[1]),
            "year": whole(more[2]), "t": (t0 + time.time()) / 2}


def pos_now(s):
    """Where the song is now: the polled position plus the time since (osascript takes ~0.25 s)."""
    pos = s["pos"] + (time.time() - s.get("t", time.time()) if s["playing"] else 0)
    return min(pos, s["dur"]) if s["dur"] > 0 else pos


def load_prefs():
    try:
        with open(PREFS) as fh:
            return json.load(fh)
    except (OSError, ValueError):
        return {}


def save_prefs(d):
    os.makedirs(os.path.dirname(PREFS), exist_ok=True)
    with open(PREFS, "w") as fh:
        json.dump(d, fh)
    cur["prefs_at"] = os.path.getmtime(PREFS)  # our own write isn't news


p = Perch("media")
sp = Spotify()
vis = Visualiser(p)
prefs = load_prefs()
style = prefs.get("style") or os.environ.get("PERCH_MEDIA_STYLE", "modern")
host = os.uname().nodename.split(".")[0].replace("-", " ")
cur = {"track": None, "app": None, "vol": 0.5, "sent_at": 0.0, "sent_pos": 0.0, "state": None, "s": None,
       "shuffle": "off", "repeat": "off", "api": None, "api_at": 0.0, "hold": 0.0}
lib = {"tab": 0, "tabs": [], "items": [], "cache": {}, "search": [], "stack": []}
jobs = queue.Queue()
wake = threading.Event()


def worker():
    while True:
        fn, args = jobs.get()
        try:
            fn(*args)
        except SpotifyError as e:
            p.notify("Spotify", str(e), tone="err")
        except Exception as e:  # keep the worker alive
            print(f"media: {fn.__name__} failed: {e!r}", file=sys.stderr)
        cur["sent_at"] = 0
        wake.set()  # look again now: the control has probably moved something


threading.Thread(target=worker, daemon=True).start()


def later(fn, *args):
    jobs.put((fn, args))


# ---------------------------------------------------------------------------- now playing
# ---------------------------------------------------------------------------- any audio
# Whatever macOS says is playing (a YouTube tab, a podcast app...), from system-np.js. Spotify
# and Music come through their own scripting, which knows more (shuffle, repeat, the library).
SYS_JS = os.path.join(HERE, "system-np.js")
ANY = os.environ.get("PERCH_MEDIA_ANY", "on") != "off"
OWN = {"com.spotify.client", "com.apple.Music"}
sysnp = {"s": None, "t": 0.0}


def sys_watch():
    while not p.closed:
        try:
            proc = subprocess.Popen(["osascript", "-l", "JavaScript", SYS_JS, "watch"], stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL, text=True)
            for line in proc.stdout:
                try:
                    sysnp["s"], sysnp["t"] = json.loads(line), time.time()
                except ValueError:
                    continue
                wake.set()
        except OSError as e:
            print(f"media: any audio: {e}", file=sys.stderr)
        time.sleep(5)


def sys_state():
    d = sysnp["s"]
    if not ANY or not d or not d.get("title"):
        return None
    bundle = d.get("parent") or d.get("bundle") or ""
    if bundle in OWN:
        return None
    # the knob turns the Mac's own volume for these
    if time.time() - sysnp.get("vol_at", 0) > 10:
        sysnp["vol_at"] = time.time()
        v = osa("output volume of (get volume settings)")
        if v and v.isdigit():
            cur["vol"] = int(v) / 100.0
    return {"app": d.get("app") or "Media", "sys": True, "bundle": bundle, "playing": bool(d.get("playing")),
            "title": d["title"], "artist": d.get("artist") or "", "album": d.get("album") or "",
            "pos": float(d.get("pos") or 0), "dur": float(d.get("dur") or 0),
            "art": d.get("art") or d.get("icon") or "", "vol": cur["vol"], "id": f"{bundle}:{d.get('id', '')}",
            "shuffle": "off", "repeat": "off", "t": sysnp["t"]}


def sys_do(*args):
    try:
        subprocess.run(["osascript", "-l", "JavaScript", SYS_JS, *map(str, args)], capture_output=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"media: any audio: {e}", file=sys.stderr)


def active():
    states = [s for s in (poll(a) for a in APPS if running(a)) if s]
    other = sys_state()
    playing = [s for s in states if s["playing"]]
    if playing:
        return playing[0]
    if other and other["playing"]:
        return other
    same = [s for s in states + ([other] if other else []) if s["app"] == cur["app"]]
    return (same or states or [other])[0]


def push_art(s):
    cur["art_data"] = None
    try:
        if s.get("sys"):
            # the media's own picture when the system has it, else the app's icon
            if s["art"] and os.path.exists(s["art"]):
                with open(s["art"], "rb") as fh:
                    cur["art_data"] = fh.read()
                p.image("art", data=cur["art_data"], max=640)
            else:
                p.drop_image("art")
        elif s["app"] == "Spotify" and s["art"].startswith("https://"):
            with urllib.request.urlopen(s["art"], timeout=5) as r:
                cur["art_data"] = r.read()
                p.image("art", data=cur["art_data"])
        elif s["app"] == "Music":
            path = os.path.join("/tmp", f"perch-music-art-{os.getuid()}")
            if osa(MUSIC_ART % path) == "ok":
                with open(path, "rb") as fh:
                    cur["art_data"] = fh.read()
                p.image("art", path=path)
    except Exception as e:  # art is best effort
        print(f"art: {e}", file=sys.stderr)


HISTORY = os.path.expanduser("~/.config/perch/media-history")


def save_history():
    """What just played, with its covers, so the Jukebox look has it after a restart too."""
    try:
        os.makedirs(HISTORY, exist_ok=True)
        rows = []
        for i, (t, data) in enumerate(zip(played, played_art)):
            name = f"cover-{i}.img"
            if data:
                with open(os.path.join(HISTORY, name), "wb") as fh:
                    fh.write(data)
            rows.append({"title": t[0], "artist": t[1], "cover": name if data else ""})
        with open(os.path.join(HISTORY, "played.json"), "w") as fh:
            json.dump(rows, fh)
    except OSError as e:
        print(f"history: {e}", file=sys.stderr)


def load_history():
    try:
        with open(os.path.join(HISTORY, "played.json")) as fh:
            rows = json.load(fh)
    except (OSError, ValueError):
        return
    for r in rows[:5]:
        data = None
        if r.get("cover"):
            try:
                with open(os.path.join(HISTORY, r["cover"]), "rb") as fh:
                    data = fh.read()
            except OSError:
                pass
        played.append((r.get("title", ""), r.get("artist", "")))
        played_art.append(data)


def seed_history(now_title):
    """Nothing remembered yet: what Spotify says you played last (with the Web API connected)."""
    if played or not sp.ready:
        return
    try:
        items = (sp.call("GET", "/me/player/recently-played", {"limit": 10}) or {}).get("items", [])
    except Exception as e:  # best effort
        print(f"history: {e}", file=sys.stderr)
        return
    for it in items:
        t = it.get("track") or {}
        row = (t.get("name") or "", ", ".join(a.get("name", "") for a in t.get("artists") or []))
        if not row[0] or row[0] == now_title or row in played:
            continue
        imgs = (t.get("album") or {}).get("images") or []
        data = None
        if imgs:
            try:
                with urllib.request.urlopen((imgs[1] if len(imgs) > 1 else imgs[0])["url"], timeout=5) as r:
                    data = r.read()
            except Exception:
                pass
        played.append(row)
        played_art.append(data)
        if len(played) >= 2:
            break
    if played:
        push_side("p", played_art)
        save_history()
        if cur["s"]:
            p.patch("now", widget(cur["s"]))


def push_side(prefix, covers):
    """The Jukebox look's neighbours: art-p1, art-p2 (just played), art-n1, art-n2 (next)."""
    for i in range(2):
        data = covers[i] if i < len(covers) else None
        if data:
            p.image(f"art-{prefix}{i + 1}", data=data, max=320)
        else:
            p.drop_image(f"art-{prefix}{i + 1}")


# year, track number of the album and what plays next, per track: Music says the first two over
# AppleScript; for Spotify they come from the Web API when it is connected (two calls a track)
extra = {}
played = []  # (title, artist), newest first
played_art = []  # their covers (bytes or None), the same order
next_art = {"urls": [], "data": []}  # covers of what's next (Spotify), by url


def fetch_extra(key, s):
    if s["app"] != "Spotify" or not sp.ready:
        return
    ex = extra.setdefault(key, {})
    try:
        if "year" not in ex and s["id"].startswith("spotify:episode:"):
            ex.update(year=None, n=None, of=None)  # an episode has no album to ask about
        if "year" not in ex:
            t = sp.call("GET", "/tracks/" + s["id"].split(":")[-1]) or {}
            al = t.get("album") or {}
            ex.update(year=(al.get("release_date") or "")[:4] or None, n=t.get("track_number"),
                      of=al.get("total_tracks"))
        q = (sp.call("GET", "/me/player/queue") or {}).get("queue") or []
        ex["next"] = [(t.get("name") or "", ", ".join(a.get("name", "") for a in t.get("artists") or [])) for t in q[:2]] or None
        urls = []
        for t in q[:2]:
            imgs = (t.get("album") or {}).get("images") or []
            urls.append((imgs[1] if len(imgs) > 1 else imgs[0])["url"] if imgs else None)
        if urls != next_art["urls"]:
            data = []
            for u in urls:
                try:
                    with urllib.request.urlopen(u, timeout=5) as r:
                        data.append(r.read())
                except Exception:
                    data.append(None)
            next_art.update(urls=urls, data=data)
            push_side("n", data)
        ex["at"] = time.time()
    except Exception as e:  # extras are best effort
        print(f"media: track details: {e}", file=sys.stderr)
        ex["at"] = time.time() + 60
    if cur["track"] == key and cur["s"]:
        p.patch("now", widget(cur["s"]))


# podcast apps that tell macOS what's playing
PODCAST_APPS = {"com.apple.podcasts", "fm.overcast.overcast", "au.com.shiftyjelly.podcasts", "co.supertop.Castro",
                "com.pocketcasts.mac", "com.shiftyjelly.pocketcasts"}


def is_podcast(s):
    """A podcast episode: Spotify's (its id says so) or one from a podcast app."""
    return bool(s) and ((s.get("id") or "").startswith("spotify:episode:") or s.get("bundle") in PODCAST_APPS)


def look_for(s):
    """The look for what's playing: episodes have their own (the Podcast look, unless you chose)."""
    if is_podcast(s):
        pod = prefs.get("podcast_style") or "podcast"
        return style if pod == "same" else pod
    return style


def widget(s):
    if s and s.get("sys"):
        # no shuffle, repeat or library for a browser tab
        return w.nowplaying("np", title=s["title"], artist=s["artist"], album=s["album"] or None,
                            source=f"{s['app']} · {host}", image="art", position=round(pos_now(s), 1),
                            duration=s["dur"] or None, playing=s["playing"], level=s["vol"], style=look_for(s),
                            controls=["style"], shuffle="off", repeat="off", looks=looks_on())
    if not s:
        return w.nowplaying("np", source=f"{host}", style=style, playing=False, controls=CONTROLS,
                            shuffle="off", repeat="off", looks=looks_on())
    ex = extra.get((s["app"], s["id"]), {})
    return w.nowplaying("np", title=s["title"], artist=s["artist"], album=s["album"],
                        source=f"{s['app']} · {host}", image="art", position=round(pos_now(s), 1),
                        duration=s["dur"], playing=s["playing"], level=s["vol"], style=look_for(s),
                        controls=CONTROLS, shuffle=cur["shuffle"], repeat=cur["repeat"],
                        year=ex.get("year") or s.get("year"), track=ex.get("n") or s.get("n"),
                        tracks=ex.get("of") or s.get("of"), next=ex.get("next"), played=played, looks=looks_on())


SYS_CMDS = {"playpause": 2, "play": 0, "pause": 1, "next track": 4, "previous track": 5}


def control(cmd):
    s = cur["s"]
    if s and s.get("sys"):
        # anything else playing: the system passes the command on to it
        if cmd in SYS_CMDS:
            sys_do("cmd", SYS_CMDS[cmd])
        elif cmd.startswith("set player position to "):
            sys_do("seek", cmd.rsplit(" ", 1)[-1])
        elif cmd.startswith("set sound volume to "):
            osa(f"set volume output volume {cmd.rsplit(' ', 1)[-1]}")
        return
    app = cur["app"]
    if app and running(app):
        osa(f'tell application "{app}" to {cmd}')


def api_state():
    """Spotify's own view of shuffle / Smart Shuffle / repeat-one (AppleScript can't see those)."""
    st = sp.player()
    if not st:
        return None
    sh = "smart" if st.get("smart_shuffle") else ("on" if st.get("shuffle_state") else "off")
    return sh, {"track": "one", "context": "all"}.get(st.get("repeat_state"), "off")


def remember_toggles():
    cur["hold"] = time.time() + 4  # don't let a stale poll flip the button back
    if cur["app"] == "Spotify" and sp.ready:
        cur["api"], cur["api_at"] = (cur["shuffle"], cur["repeat"]), time.time()
    p.patch("now", {"id": "np", "shuffle": cur["shuffle"], "repeat": cur["repeat"]})


def toggle_shuffle():
    on = cur["shuffle"] == "off"
    cur["shuffle"] = "on" if on else "off"
    remember_toggles()
    if cur["app"] == "Spotify" and sp.ready:
        sp.shuffle(on)
    elif cur["app"] == "Spotify":
        control(f"set shuffling to {'true' if on else 'false'}")
    else:
        control(f"set shuffle enabled to {'true' if on else 'false'}")


def cycle_repeat():
    nxt = {"off": "one", "one": "all", "all": "off"}[cur["repeat"]]
    if cur["app"] == "Spotify" and not sp.ready and nxt == "one":
        nxt = "all"  # AppleScript only knows repeat on/off
    cur["repeat"] = nxt
    remember_toggles()
    if cur["app"] == "Spotify" and sp.ready:
        sp.repeat({"off": "off", "one": "track", "all": "context"}[nxt])
    elif cur["app"] == "Spotify":
        control(f"set repeating to {'false' if nxt == 'off' else 'true'}")
    else:
        control(f"set song repeat to {nxt}")


def seek(frac):
    s = cur["s"]
    if s and s["dur"] > 0:
        to = s["dur"] * frac
        # show it at once; the next poll confirms
        cur["s"] = dict(s, pos=to, t=time.time())
        p.patch("now", {"id": "np", "value": round(to, 1)})
        cur["sent_at"], cur["sent_pos"] = time.time(), to
        control(f"set player position to {to:.1f}")


def skip(secs):
    """Back or ahead by `secs` (a podcast's 15 / 30)."""
    s = cur["s"]
    if s and s["dur"] > 0:
        seek(min(max(pos_now(s) + secs, 0.0), s["dur"] - 1) / s["dur"])


def set_volume(v):
    cur["vol"] = min(1.0, max(0.0, v))
    p.patch("now", {"id": "np", "level": cur["vol"]})
    control(f"set sound volume to {int(cur['vol'] * 100)}")


LOOKS = ["modern", "glass", "waveform", "jukebox", "podcast", "vinyl", "cassette", "reel", "cd", "minidisc", "retro"]


def looks_on():
    """The looks switched on for the Style key's picker (Perch for Mac's Music page)."""
    on = [x for x in (prefs.get("looks") or LOOKS) if x in LOOKS]
    return on or ["modern"]


def set_style(new):
    """Wear look `new`: for episodes while one plays (they keep their own), for music otherwise."""
    global style
    if is_podcast(cur["s"]):
        prefs["podcast_style"] = new
    else:
        style = new
        prefs["style"] = style
    save_prefs(prefs)
    p.patch("now", {"id": "np", "style": look_for(cur["s"]), "looks": looks_on()})


def reload_prefs():
    """The Mac app changed media.json (the look, or which ones the picker offers)."""
    global prefs, style
    try:
        at = os.path.getmtime(PREFS)
    except OSError:
        return
    if at == cur.get("prefs_at"):
        return
    first = cur.get("prefs_at") is None
    cur["prefs_at"] = at
    if first:
        return
    prefs = load_prefs()
    style = prefs.get("style") or style
    p.patch("now", {"id": "np", "style": look_for(cur["s"]), "looks": looks_on()})


# ---------------------------------------------------------------------------- library
def tabs_for(app):
    if app == "Music":
        return ["Playlists"]
    if sp.ready:
        return ["Playlists", "Albums", "Artists", "Recent"] + (["Results"] if lib["search"] else [])
    return ["Spotify"]


def fetch(app, tab):
    if tab == "Results":
        return lib["search"]
    key = (app, tab)
    hit = lib["cache"].get(key)
    if hit and time.time() - hit[0] < 120:
        return hit[1]
    if app == "Music":
        out = osa('tell application "Music" to get name of every user playlist whose special kind is none', timeout=10)
        items = [{"label": n, "kind": "music-playlist"} for n in (out or "").split(", ") if n]
    elif not sp.ready:
        return []
    else:
        items = {"Playlists": sp.playlists, "Albums": sp.albums, "Artists": sp.artists, "Recent": sp.recent}[tab]()
    lib["cache"][key] = (time.time(), items)
    return items


def radio_item():
    s = cur["s"]
    if s and s["app"] == "Spotify" and s["id"].startswith("spotify:track:"):
        return {"label": f"Radio: {s['title']}", "sub": "Start a station from this song", "kind": "radio", "uri": s["id"]}
    return None


def show_tab(i):
    app = cur["app"] or "Spotify"
    lib["tabs"] = tabs_for(app)
    lib["tab"] = max(0, min(i, len(lib["tabs"]) - 1))
    if lib["stack"]:
        lib["stack"] = []
        lib_screen(capture=False)
    name = lib["tabs"][lib["tab"]]
    p.patch("lib", w.menu("lib", [], tabs=lib["tabs"], tab=lib["tab"], empty="Loading…"))
    if name == "Spotify":
        items, empty = [], "Connect Spotify in Perch setup to browse your library"
    else:
        items, empty = fetch(app, name), "Nothing here"
        r = radio_item() if name == "Recent" else None
        if r:
            items = [r] + items
    lib["items"] = items
    p.patch("lib", w.menu("lib", rows_of(items), tabs=lib["tabs"], tab=lib["tab"], sel=0, empty=empty))


def rows_of(items):
    return [{k: v for k, v in it.items() if k in ("label", "sub", "value") and v} for it in items]


def lib_screen(capture):
    """The Library screen; inside an album or playlist it keeps Back, to go up a level."""
    p.screen("lib", [w.menu("lib", [], tabs=lib["tabs"] or tabs_for(cur["app"] or "Spotify"), tab=lib["tab"], empty="Loading…")],
             title="Library", cols=1, rows=1, hidden=True, back="capture" if capture else None)


def open_library(tab=None):
    if tab is not None:
        lib["tab"] = tab
    lib["stack"] = []
    lib["tabs"] = tabs_for(cur["app"] or "Spotify")
    lib_screen(capture=False)
    p.show("lib")
    later(show_tab, lib["tab"])


def kind_of(it):
    """album / playlist / artist / music-playlist / track / radio."""
    if it.get("kind"):
        return it["kind"]
    parts = (it.get("uri") or "").split(":")
    return parts[1] if len(parts) > 2 else ""


def mins(ms):
    m = round(ms / 60000)
    return f"{m // 60} h {m % 60} min" if m >= 60 else f"{m} min"


def clock(ms):
    s = int(ms // 1000)
    return f"{s // 60}:{s % 60:02d}"


def music_tracks(name):
    """A Music playlist's songs: name, artist, length."""
    script = ('tell application "Music"\n set d to ASCII character 30\n set AppleScript\'s text item delimiters to (ASCII character 31)\n'
              f' set p to user playlist {q(name)}\n'
              ' set n to (name of tracks of p) as text\n set a to (artist of tracks of p) as text\n'
              ' set t to (duration of tracks of p) as text\n return n & d & a & d & t\nend tell')
    out = osa(script, timeout=15) or ""
    parts = out.split("\x1e")
    if len(parts) != 3:
        return []
    names, artists, durs = (x.split(D) for x in parts)
    res = []
    for i, n in enumerate(names[:300]):
        if not n:
            continue
        res.append({"label": n, "artists": artists[i] if i < len(artists) else "", "ms": num(durs[i]) * 1000 if i < len(durs) else 0,
                    "n": i + 1})
    return res


def open_item(it):
    """Look inside an album, a playlist or an artist: play it all first, then its songs."""
    kind = kind_of(it)
    title = it.get("label", "")
    parent = lib["stack"][-1]["title"] if lib["stack"] else lib["tabs"][lib["tab"]]
    tabs = [f"‹ {parent}", title]
    if not lib["stack"]:
        lib_screen(capture=True)
    p.patch("lib", w.menu("lib", [], tabs=tabs, tab=1, empty="Loading…"))
    rows = []
    try:
        if kind == "music-playlist":
            tracks = music_tracks(title)
            what = "playlist"
        elif kind == "album":
            tracks, what = sp.album_tracks(it["uri"]), "album"
        elif kind == "playlist":
            tracks, what = sp.playlist_tracks(it["uri"]), "playlist"
        else:  # artist: play them (Spotify picks their best), then their albums
            tracks, what = [], "artist"
    except Exception as e:  # noqa: BLE001
        print(f"media: library: {e}", file=sys.stderr)
        tracks, what = None, kind
    if what == "artist":
        try:
            albums = sp.artist_albums(it["uri"])
        except Exception as e:  # noqa: BLE001
            print(f"media: library: {e}", file=sys.stderr)
            albums = []
        rows.append({"label": f"Play {title}", "sub": "Their most played songs", "act": "play"})
        rows += [dict(a, act="open") for a in albums]
    elif tracks is None:
        rows.append({"label": f"Play {what}", "sub": "Couldn't list its songs", "act": "play"})
    else:
        total = sum(t["ms"] for t in tracks)
        n = len(tracks)
        sub = f"{n} song{'s' if n != 1 else ''}" + (f" · {mins(total)}" if total else "")
        rows.append({"label": f"Play {what}", "sub": sub, "act": "play"})
        if n > 1:
            rows.append({"label": "Shuffle", "sub": f"The whole {what}, in any order", "act": "shuffle"})
        # an album's own artist needn't be on every song
        main_artist = it.get("sub", "") if what == "album" else ""
        for t in tracks:
            sub = t["artists"] if t["artists"] and t["artists"] != main_artist else ""
            rows.append({"label": f"{t['n']}.  {t['label']}" if what == "album" and t.get("n") else t["label"],
                         "sub": sub, "value": clock(t["ms"]) if t["ms"] else "", "act": "track", "track": t})
    lib["stack"].append({"title": title, "item": it, "kind": kind, "rows": rows, "tabs": tabs})
    lib["items"] = rows
    p.patch("lib", w.menu("lib", rows_of(rows), tabs=tabs, tab=1, sel=0, empty="Nothing in here"))


def lib_up():
    """Back (or the ‹ tab) inside the library: one level up."""
    if not lib["stack"]:
        return
    lib["stack"].pop()
    if lib["stack"]:
        top = lib["stack"][-1]
        lib["items"] = top["rows"]
        p.patch("lib", w.menu("lib", rows_of(top["rows"]), tabs=top["tabs"], tab=1, sel=0))
        return
    # back at the list: Back leaves the Library again
    lib_screen(capture=False)
    show_tab(lib["tab"])


def lib_select(i):
    if not 0 <= i < len(lib["items"]):
        return
    it = lib["items"][i]
    if lib["stack"] and "act" in it:
        top = lib["stack"][-1]
        if it["act"] == "open":
            return open_item(it)
        return play_from(top["item"], top["kind"], it)
    if kind_of(it) in ("album", "playlist", "artist", "music-playlist"):
        return open_item(it)
    play_item(it)


def play_from(box, kind, row):
    """Play album / playlist / artist `box`: all of it, shuffled, or from one song."""
    track = row.get("track")
    if kind == "music-playlist":
        cur["app"] = "Music"
        if row["act"] == "shuffle":
            control("set shuffle enabled to true")
        if track:
            osa(f'tell application "Music" to play track {track["n"]} of user playlist {q(box["label"])}')
        else:
            control(f"play user playlist {q(box['label'])}")
    elif sp.ready:
        if row["act"] == "shuffle":
            try:
                sp.shuffle(True)
            except Exception:  # no active device yet: after it starts
                pass
        elif cur["shuffle"] != "off":
            # "Play album" means in order
            try:
                sp.shuffle(False)
            except Exception:
                pass
        sp.play(context_uri=box["uri"], offset=track["uri"] if track else None)
        if row["act"] == "shuffle":
            try:
                sp.shuffle(True)
            except Exception:
                pass
    else:
        control(f"play track {q(box['uri'])}")
    p.notify(f"Playing {track['label'] if track else box.get('label', '')}", box.get("label", "") if track else box.get("sub", ""),
             ttl=3, keep=False)
    p.show("now")


def play_item(it):
    kind, uri = it.get("kind"), it.get("uri")
    if kind == "music-playlist":
        cur["app"] = "Music"
        control(f"play user playlist {q(it['label'])}")
    elif kind == "radio":
        # Spotify's API has no radio; the desktop app may still resolve station URIs.
        control(f"play track {q('spotify:station:track:' + uri.split(':')[-1])}")
    elif uri and sp.ready:
        if uri.startswith("spotify:track:"):
            sp.play(uris=[uri])
        else:
            sp.play(context_uri=uri)
    elif uri:
        control(f"play track {q(uri)}")
    p.notify(f"Playing {it.get('label', '')}", it.get("sub", ""), ttl=3, keep=False)
    p.show("now")


# ---------------------------------------------------------------------------- voice
WORDS = {
    "pause": "pause", "stop": "pause", "play": "play", "resume": "play", "next": "next track",
    "skip": "next track", "next song": "next track", "previous": "previous track", "back": "previous track",
    "go back": "previous track", "previous song": "previous track",
}


def on_voice_text(text):
    t = re.sub(r"[^\w\s'&-]", "", text.lower()).strip()
    t = re.sub(r"^(hey |ok |okay )?(perch|spotify)\s+", "", t)
    if t in WORDS:
        control(WORDS[t])
        return
    if t.startswith("shuffle"):
        if t.endswith("off") == (cur["shuffle"] != "off"):
            toggle_shuffle()
        return
    if t.startswith("repeat"):
        target = "one" if re.search(r"\b(one|song|track)\b", t) else ("off" if t.endswith("off") else "all")
        for _ in range(3):
            if cur["repeat"] == target:
                break
            cycle_repeat()
        return
    if t.startswith("volume"):
        m = re.search(r"\d+", t)
        if m:
            set_volume(int(m.group()) / 100)
        return
    m = re.match(r"^(?:play )?(?:the |my )?(playlist|album|artist|song|track)s? (.+)$", t)
    kind, query = (m.group(1), m.group(2)) if m else (None, re.sub(r"^play ", "", t))
    kind = {"song": "track"}.get(kind, kind)
    if cur["app"] == "Music" and not (sp.ready and running("Spotify")):
        res = osa('tell application "Music"\n set r to search library playlist 1 for ' + q(query) +
                  '\n if r is {} then return "none"\n play item 1 of r\n return name of item 1 of r\nend tell', timeout=10)
        if res and res != "none":
            p.notify(f"Playing {res}", "Apple Music", ttl=3, keep=False)
        else:
            p.notify("Nothing in your library for", query, tone="warn", keep=False)
        return
    if not sp.ready:
        p.notify("Voice search needs the Spotify Web API", "Connect Spotify in Perch setup", tone="warn", ttl=6)
        return
    if kind == "playlist":
        mine = [x for x in fetch("Spotify", "Playlists") if query in x["label"].lower()]
        if mine:
            play_item(dict(mine[0], kind="playlist"))
            return
    types = (kind,) if kind else ("track", "artist", "album", "playlist")
    results = sp.search(query, types=types, limit=10 if kind else 5)
    if not results:
        p.notify("No results for", query, tone="warn", keep=False)
        return
    lib["search"] = results
    play_item(results[0])


mic = {"paused": False}


@p.on("mic")
def on_mic(ev):
    """Pause while the microphone is live, pick up again afterwards."""
    if ev.get("on"):
        s = cur["s"]
        if s and s["playing"]:
            mic["paused"] = True
            later(control, "pause")
    elif mic["paused"]:
        mic["paused"] = False
        later(control, "play")


@p.on("voice")
def on_voice(ev):
    if ev.get("text"):
        later(on_voice_text, ev["text"])


# ---------------------------------------------------------------------------- input
@p.on("input")
def on_input(ev):
    screen, kind, wid, val = ev.get("screen"), ev["kind"], ev.get("widget", ""), ev.get("value", 0)
    if screen == "lib":
        if kind == "tab" and lib["stack"]:
            # inside an album: the first tab goes back up
            if val == 0:
                later(lib_up)
        elif kind == "tab":
            later(show_tab, val)
        elif kind == "back":
            later(lib_up)
        elif kind == "select":
            later(lib_select, val)
        return
    zone = wid.split("#", 1)[1] if "#" in wid else ""
    if kind == "knob" and cur["app"]:
        set_volume(cur["vol"] + 0.04 * val)
    elif kind == "press" or zone == "toggle":
        later(control, "playpause")
    elif zone in ("play", "pause"):
        later(control, zone)
    elif zone == "stop":
        later(control, "pause")
        later(control, "set player position to 0")
    elif zone == "next":
        later(control, "next track")
    elif zone == "prev":
        later(control, "previous track")
    elif zone == "shuffle":
        later(toggle_shuffle)
    elif zone == "repeat":
        later(cycle_repeat)
    elif zone == "seek":
        later(seek, val / 1000)
    elif zone in ("back15", "fwd30"):
        later(skip, -15 if zone == "back15" else 30)
    elif zone == "vol":
        later(set_volume, val / 1000)
    elif zone == "library":
        open_library()
    elif zone.startswith("look:"):
        # picked on the device's look picker
        if zone[5:] in LOOKS:
            set_style(zone[5:])
    elif zone == "style":
        # one look or none switched on: step through them all
        order = looks_on() if len(looks_on()) > 1 else LOOKS
        now = look_for(cur["s"])
        set_style(order[(order.index(now) + 1) % len(order)] if now in order else order[0])
    cur["sent_at"] = 0


p.screen("now", [widget(None)], title="Now Playing", cols=1, rows=1, knob="capture")
load_history()
if played:
    push_side("p", played_art)
threading.Thread(target=sys_watch, daemon=True).start()

while not p.closed:
    s = active()
    if s:
        cur["app"], cur["vol"], cur["s"] = s["app"], s["vol"], s
        if time.time() > cur["hold"]:
            sh, rp = s["shuffle"], s["repeat"]
            if s["app"] == "Spotify" and sp.ready:
                if p.is_visible("now") and time.time() - cur["api_at"] > 5:
                    cur["api_at"] = time.time()
                    try:
                        cur["api"] = api_state() or cur["api"]
                    except Exception as e:
                        print(f"media: player state: {e}", file=sys.stderr)
                        cur["api_at"] = time.time() + 30
                if cur["api"]:
                    # AppleScript sees on/off instantly; the API adds Smart Shuffle and repeat-one.
                    a_sh, a_rp = cur["api"]
                    sh = a_sh if (a_sh != "off") == (sh != "off") else sh
                    rp = a_rp if (a_rp != "off") == (rp != "off") else rp
            cur["shuffle"], cur["repeat"] = sh, rp
        key = (s["app"], s["id"])
        if key != cur["track"]:
            # what just played, for the Jukebox look
            last = cur.get("last")
            changed = False
            if last and last[0] and last[0] != s["title"]:
                if last in played:
                    i = played.index(last)
                    played.pop(i)
                    played_art.pop(i)
                played.insert(0, last)
                played_art.insert(0, cur.get("art_data"))
                changed = True
            # going back to a song takes it out of what played
            for i in reversed(range(len(played))):
                if played[i][0] == s["title"]:
                    played.pop(i)
                    played_art.pop(i)
                    changed = True
            del played[5:], played_art[5:]
            if changed:
                push_side("p", played_art)
                save_history()
            elif not played:
                later(seed_history, s["title"])
            cur["last"] = (s["title"], s["artist"])
            cur["track"] = key
            push_art(s)
            p.patch("now", widget(s))
            cur["sent_at"], cur["sent_pos"] = time.time(), pos_now(s)
            later(fetch_extra, key, s)
        elif p.is_visible("now") and time.time() - extra.get(key, {}).get("at", time.time()) > 60:
            extra[key]["at"] = time.time()
            later(fetch_extra, key, s)  # the queue can change under the same track
        # the device runs the clock on its own; resync on state changes, when the song jumps
        # (a seek or a restart, here or in the app) and every 10 s
        state = (s["playing"], s["title"], cur["shuffle"], cur["repeat"])
        since = time.time() - cur["sent_at"]
        expect = cur["sent_pos"] + (since if s["playing"] else 0)
        jumped = abs(pos_now(s) - expect) > 1.0
        if state != cur["state"] or jumped or since > 10:
            p.patch("now", widget(s))
            cur["state"], cur["sent_at"], cur["sent_pos"] = state, time.time(), pos_now(s)
    elif cur["track"] is not None:
        cur.update(track=None, state=None, s=None)
        p.patch("now", widget(None))
    vis.want(bool(cur["s"] and cur["s"]["playing"]) and p.is_visible("now"))
    reload_prefs()
    wake.wait(1.0 if p.is_visible("now") else 3.0)
    wake.clear()
vis.stop()
