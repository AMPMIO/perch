"""perch_sdk — write Perch modules in Python. Stdlib only, Python 3.8+.

Run by perch-hub (listed under [[module]] in hub.toml) the module speaks over stdin/stdout.
Run by hand (a cron job, a hook, another agent) it connects to the hub's local API
(127.0.0.1:7780). Same code either way:

    from perch_sdk import Perch, w
    p = Perch("hello")
    p.screen("main", [w.stat("n", "Count", "0")], title="Hello", cols=1, rows=1)
    count = 0
    @p.on("input")
    def _(ev):
        global count
        if ev["kind"] == "press":
            count += 1
            p.patch("main", {"id": "n", "text": str(count)})
    p.run_forever()

In stdio mode, print() goes to stderr so it can't corrupt the protocol.
"""
import base64
import json
import os
import socket
import sys
import threading
import time
import uuid

__all__ = ["Perch", "w", "HubUnavailable"]

HUB_HOST = os.environ.get("PERCH_HUB_HOST", "127.0.0.1")
HUB_PORT = int(os.environ.get("PERCH_HUB_PORT", "7780"))


class HubUnavailable(ConnectionError):
    pass


def iter_jpegs(stream, chunk=65536):
    """Yield whole JPEG images from a byte stream of concatenated JPEGs (an MJPEG pipe)."""
    buf = b""
    while True:
        data = stream.read1(chunk) if hasattr(stream, "read1") else stream.read(chunk)
        if not data:
            return
        buf += data
        while True:
            start = buf.find(b"\xff\xd8")
            if start < 0:
                buf = b""
                break
            end = buf.find(b"\xff\xd9", start + 2)
            if end < 0:
                buf = buf[start:]
                break
            yield buf[start:end + 2]
            buf = buf[end + 2:]


class w:
    """Widget constructors. Every field of the protocol can also be passed as a keyword."""

    @staticmethod
    def _mk(kind, id, label="", **kw):
        d = {"id": id, "kind": kind}
        if label:
            d["label"] = label
        d.update({k: v for k, v in kw.items() if v is not None})
        return d

    @staticmethod
    def stat(id, label="", text="", sub=None, tone=None, **kw):
        return w._mk("stat", id, label, text=text, sub=sub, tone=tone, **kw)

    @staticmethod
    def gauge(id, label="", value=0.0, text=None, sub=None, max=None, tone=None, **kw):
        return w._mk("gauge", id, label, value=value, text=text, sub=sub, max=max, tone=tone, **kw)

    @staticmethod
    def bar(id, label="", value=0.0, text=None, sub=None, max=None, tone=None, **kw):
        return w._mk("bar", id, label, value=value, text=text, sub=sub, max=max, tone=tone, **kw)

    @staticmethod
    def spark(id, label="", values=(), text=None, sub=None, max=None, tone=None, **kw):
        return w._mk("spark", id, label, values=list(values), text=text, sub=sub, max=max, tone=tone, **kw)

    @staticmethod
    def bars(id, label="", values=(), text=None, sub=None, max=None, tone=None, **kw):
        return w._mk("bars", id, label, values=list(values), text=text, sub=sub, max=max, tone=tone, **kw)

    @staticmethod
    def list(id, label="", items=(), **kw):
        rows = [it if isinstance(it, dict) else {"label": it[0], "value": it[1] if len(it) > 1 else "",
                                                  "tone": it[2] if len(it) > 2 else ""} for it in items]
        return w._mk("list", id, label, items=rows, **kw)

    @staticmethod
    def text(id, label="", text="", tone=None, **kw):
        return w._mk("text", id, label, text=text, tone=tone, **kw)

    @staticmethod
    def clock(id, label="", **kw):
        return w._mk("clock", id, label, **kw)

    @staticmethod
    def image(id, image, **kw):
        return w._mk("image", id, "", image=image, **kw)

    @staticmethod
    def video(id, image, label="", waiting=None, full=False, **kw):
        """Live video: the latest p.frame(image, jpeg) shows here. full=True fills the whole
        screen (no header), e.g. a call under the webcam."""
        return w._mk("video", id, label, image=image, text=waiting, style="full" if full else None, **kw)

    @staticmethod
    def bot(id, name, state="idle", reply="", said="", color=None, roster=(), sel=0, **kw):
        """An agent's face: state idle | starting | listening | thinking | talking | error (the
        device animates it), its latest reply, and what you said (or what it's doing). roster:
        dicts {label, sub, tone: "#rrggbb"} for every bot, drawn as dots; sel = which is this."""
        return w._mk("bot", id, name, text=reply, sub=said, tone=color, state=state, items=list(roster), sel=sel, **kw)

    @staticmethod
    def menu(id, items=(), tabs=None, tab=None, sel=None, empty=None, **kw):
        """A touch/knob list. Items: dicts or (label, sub, value) tuples. The device keeps the
        highlight; turning the knob moves it, pressing or tapping sends
        `input` kind="select" value=<row>; tapping a tab sends kind="tab" value=<index>."""
        rows = [it if isinstance(it, dict) else {k: v for k, v in zip(("label", "sub", "value"), it) if v}
                for it in items]
        return w._mk("menu", id, "", items=rows, tabs=list(tabs) if tabs else None, tab=tab, sel=sel,
                     text=empty, **kw)

    @staticmethod
    def nowplaying(id, title="", artist="", album=None, source="", image=None, position=None,
                   duration=None, playing=None, level=None, year=None, track=None, tracks=None,
                   next=None, played=None, **kw):
        """`year`, `track` (number) of `tracks`, `next` (the title that plays next, or
        (title, artist) pairs) and `played` ((title, artist) pairs, newest first) are optional; looks that have room show them. They
        travel in items: [album, up next, played...]."""
        items = []
        if album or year or track or next or played:
            it = {"label": album or ""}
            if year:
                it["sub"] = str(year)
            if track:
                it["value"] = f"{track}/{tracks}" if tracks else str(track)
            items.append(it)
        for n in ([next] if isinstance(next, str) else list(next or []))[:3]:
            t_, a_ = (n, "") if isinstance(n, str) else (n[0], n[1] if len(n) > 1 else "")
            items.append({"label": t_, "sub": a_ or "", "value": "next"} if a_ else {"label": t_, "value": "next"})
        for title_, artist_ in (played or [])[:5]:
            items.append({"label": title_, "sub": artist_ or "", "value": "played"})
        items = items or None
        return w._mk("nowplaying", id, source, text=title, sub=artist, items=items, image=image,
                     value=position, max=duration, playing=playing, level=level, **kw)


class Perch:
    def __init__(self, name=None, timeout=2.0):
        self.name = name or os.environ.get("PERCH_MODULE") or "script"
        self.stdio = os.environ.get("PERCH_STDIO") == "1"
        self.visible = None
        self._lock = threading.Lock()
        self._handlers = {}
        self._waiters = {}
        self._closed = threading.Event()
        if self.stdio:
            self._out, self._in = sys.stdout, sys.stdin
            sys.stdout = sys.stderr
        else:
            try:
                s = socket.create_connection((HUB_HOST, HUB_PORT), timeout=timeout)
            except OSError as e:
                raise HubUnavailable(f"perch-hub not reachable on {HUB_HOST}:{HUB_PORT}: {e}") from e
            s.settimeout(None)
            self._sock = s
            self._out = s.makefile("w", encoding="utf-8")
            self._in = s.makefile("r", encoding="utf-8")
        self.send({"type": "hello", "v": 1, "role": "module" if self.stdio else "client", "name": self.name})
        threading.Thread(target=self._reader, daemon=True).start()

    # ------------------------------------------------------------- plumbing
    def send(self, msg):
        line = json.dumps(msg, separators=(",", ":"), ensure_ascii=False) + "\n"
        with self._lock:
            self._out.write(line)
            self._out.flush()

    def _reader(self):
        try:
            for line in self._in:
                line = line.strip()
                if not line:
                    continue
                try:
                    msg = json.loads(line)
                except ValueError:
                    continue
                t = msg.get("type")
                if t == "visible":
                    self.visible = msg.get("screen")
                elif t == "decision":
                    waiter = self._waiters.pop(msg.get("id"), None)
                    if waiter:
                        waiter[1].append(msg)
                        waiter[0].set()
                elif t == "log":
                    print(f"perch: {msg.get('level', '')} {msg.get('msg', '')}", file=sys.stderr)
                for fn in self._handlers.get(t, []) + self._handlers.get("*", []):
                    try:
                        fn(msg)
                    except Exception as e:  # a bad handler must not kill the module
                        print(f"perch_sdk: handler for {t} failed: {e!r}", file=sys.stderr)
        finally:
            self._closed.set()
            for ev, _ in list(self._waiters.values()):
                ev.set()

    def on(self, type_, fn=None):
        """Register a handler: input | visible | decision | voice | mic | hello | * . Usable as a decorator."""
        def deco(f):
            self._handlers.setdefault(type_, []).append(f)
            return f
        return deco(fn) if fn else deco

    @property
    def closed(self):
        return self._closed.is_set()

    def is_visible(self, screen_id):
        return self.visible == screen_id

    # ------------------------------------------------------------- screens
    def screen(self, id, widgets, title="", cols=3, rows=2, knob=None, hidden=False, swipe=None, voice=False, back=None):
        """Create/replace a screen. `hidden=True` keeps it out of the pager: open it with
        show(), and Back returns to where the user came from. knob="capture" / swipe="capture"
        send turns / left-right swipes here as `input` (value +1 = next) instead of paging;
        voice=True sends push-to-talk words on this screen here as a `voice` message;
        back="capture" keeps Back on the screen and sends it here (kind "back"), to go up a
        level inside it."""
        msg = {"type": "screen.set", "id": id, "title": title, "cols": cols, "rows": rows, "widgets": list(widgets)}
        if knob:
            msg["knob"] = knob
        if hidden:
            msg["hidden"] = True
        if swipe:
            msg["swipe"] = swipe
        if voice:
            msg["voice"] = True
        if back:
            msg["back"] = back
        self.send(msg)

    def patch(self, id, *widgets, title=None):
        msg = {"type": "screen.patch", "screen": id, "widgets": list(widgets)}
        if title is not None:
            msg["title"] = title
        self.send(msg)

    def remove(self, id):
        self.send({"type": "screen.remove", "id": id})

    def show(self, id):
        """Bring a screen to the front: one of ours, or "device/inbox", "device/settings",
        "device/menu"."""
        self.send({"type": "screen.show", "id": id})

    def image(self, id, path=None, data=None, max=None, cover=False):
        """Upload an image by file path (on the hub machine) or raw bytes (any common format).
        cover=True: a photo for the whole screen (turned upright, scaled to cover it, cropped)."""
        msg = {"type": "image.put", "id": id}
        if cover:
            msg["cover"] = True
        if path:
            msg["path"] = os.path.abspath(path)
        if data is not None:
            msg["data"] = base64.b64encode(data).decode()
        if max:
            msg["max"] = max
        self.send(msg)

    def listen(self, screen="main", auto=False, stop=False):
        """Open the Car Thing's mic for `screen`, as if TALK were tapped (a voice call asking
        for the next turn). The words come back as a `voice` message. `auto`: the recording
        ends by itself when the person stops talking (or after twelve quiet seconds), and the
        music stays paused between turns. `stop`: the call is over (closes the mic if it's
        open for it, and lets the music play again)."""
        msg = {"type": "listen", "screen": screen, "auto": bool(auto)}
        if stop:
            msg["stop"] = True
        self.send(msg)

    def drop_image(self, id):
        """Forget an image on the hub and the device."""
        self.send({"type": "image.put", "id": id, "drop": True})

    # ------------------------------------------------------------- humans
    def notify(self, title, detail="", tone="", ttl=None, keep=True, open=None, source="", chime=False):
        """A banner on the device, kept in its Notification Center.

        keep:   False = banner only ("Playing Strobe"), not worth keeping.
        open:   what "Open" brings forward on the computer (URL, bundle id or app name).
        source: who it's from (defaults to this module's name).
        chime:  a reminder worth a sound: the Mac plays its alert sound, if the user turned that
                on in Perch for Mac (Notifications). The Car Thing has no speaker.
        """
        msg = {"type": "notify", "title": title, "detail": detail, "tone": tone}
        if ttl:
            msg["ttl_s"] = ttl
        if not keep:
            msg["transient"] = True
        if open:
            msg["open"] = open
        if source:
            msg["source"] = source
        if chime:
            msg["chime"] = True
        self.send(msg)

    def frame(self, image_id, jpeg):
        """Send one video frame (JPEG bytes) to the video widgets showing image_id."""
        self.send({"type": "frame", "id": image_id, "jpg": base64.b64encode(jpeg).decode()})

    def settings(self, **prefs):
        """Change device preferences: brightness (5-100), auto_brightness, dim_after_min,
        off_after_min, dnd, important_only, center, knob_reverse. e.g. p.settings(dnd=True)"""
        self.send(dict(type="settings", **prefs))

    def request(self, title, detail="", options=None, source="", tone="", id=None, open=None, voice=True):
        """Show a popup without waiting. Returns its id; the answer arrives as a 'decision'.

        open:  what the "Open" button brings forward on the computer: a URL, an app bundle id
               ("com.anthropic.claudefordesktop") or an app name.
        voice: offer a spoken reply (hold or double-press Back on the device).
        """
        rid = id or uuid.uuid4().hex[:12]
        msg = {"type": "request", "id": rid, "title": title, "detail": detail,
               "options": list(options or ["Approve", "Deny"]), "source": source, "tone": tone}
        if open:
            msg["open"] = open
        if not voice:
            msg["no_voice"] = True
        self.send(msg)
        return rid

    def cancel(self, rid):
        """Take a popup off the device (e.g. it was answered somewhere else)."""
        waiter = self._waiters.pop(rid, None)
        if waiter:
            waiter[0].set()
        if not self.closed:
            self.send({"type": "cancel", "id": rid})

    def pending(self, timeout=2.0):
        """The questions waiting on the device right now, from every module and hook, oldest first:
        [{"id", "source", "title", "options", ...}]. Empty if the hub doesn't answer in time."""
        ev, slot = threading.Event(), []

        def got(msg):
            slot.append(msg)
            ev.set()

        self._handlers.setdefault("status", []).append(got)
        try:
            self.send({"type": "status"})
            ev.wait(timeout)
        finally:
            self._handlers["status"].remove(got)
        return (slot[0].get("requests") if slot else None) or []

    def ask(self, title, detail="", options=None, source="", timeout=120.0, tone="", open=None,
            voice=True, full=False, id=None):
        """Show a popup and block until answered.

        Returns the chosen label (None on timeout, dismissal or a spoken reply), or with
        full=True the whole decision: {"choice", "index", "via", "text"} where via is
        knob / touch / voice / dismiss / open (or off: questions are switched off in the hub),
        and text is the transcribed spoken reply.
        """
        rid = id or uuid.uuid4().hex[:12]
        ev, slot = threading.Event(), []
        self._waiters[rid] = (ev, slot)
        self.request(title, detail, options, source, tone, id=rid, open=open, voice=voice)
        if not ev.wait(timeout) or not slot:
            self._waiters.pop(rid, None)
            if not self.closed:
                self.send({"type": "cancel", "id": rid})
            return None
        d = slot[0]
        if full:
            return {k: d.get(k, "") for k in ("choice", "index", "via", "text")}
        return d.get("choice") if d.get("via") not in ("voice", "dismiss", "open", "off") else None

    # ------------------------------------------------------------- loops
    def every(self, seconds, fn, hidden_seconds=None):
        """Call fn() every `seconds` (or `hidden_seconds` while none of our screens is visible)."""
        while not self.closed:
            fn()
            mine = self.visible is not None and "/" not in self.visible
            self._closed.wait(seconds if mine or hidden_seconds is None else hidden_seconds)

    def run_forever(self):
        self._closed.wait()

    def close(self):
        try:
            if not self.stdio:
                self._sock.close()
        except OSError:
            pass
