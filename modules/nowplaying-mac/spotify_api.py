#!/usr/bin/env python3
"""Spotify Web API for Perch: PKCE login (no client secret), token refresh, and the handful of
calls the media module needs (library, play a context, shuffle, repeat, search).

Spotify only allows this through a developer app you create yourself (needs Premium):
  1. developer.spotify.com/dashboard -> Create app -> tick "Web API"
  2. Redirect URI: http://127.0.0.1:7781/callback
  3. python3 spotify_api.py login <CLIENT_ID>

Tokens live in ~/.config/perch/spotify.json (mode 600). Standard library only.
"""
import base64
import hashlib
import json
import os
import secrets
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import webbrowser
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = 7781
REDIRECT = f"http://127.0.0.1:{PORT}/callback"
SCOPES = " ".join([
    "user-read-playback-state", "user-modify-playback-state", "user-read-currently-playing",
    "playlist-read-private", "playlist-read-collaborative", "user-library-read",
    "user-follow-read", "user-top-read", "user-read-recently-played",
])
PATH = os.path.expanduser(os.environ.get("PERCH_SPOTIFY", "~/.config/perch/spotify.json"))
API = "https://api.spotify.com/v1"
TOKEN_URL = "https://accounts.spotify.com/api/token"


class SpotifyError(Exception):
    pass


def load():
    try:
        with open(PATH) as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def save(cfg):
    os.makedirs(os.path.dirname(PATH), exist_ok=True)
    fd = os.open(PATH + ".tmp", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as f:
        json.dump(cfg, f, indent=2)
    os.replace(PATH + ".tmp", PATH)


def _post_form(url, fields):
    req = urllib.request.Request(url, data=urllib.parse.urlencode(fields).encode(),
                                 headers={"Content-Type": "application/x-www-form-urlencoded"})
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return json.loads(r.read())
    except urllib.error.HTTPError as e:
        raise SpotifyError(f"token endpoint {e.code}: {e.read()[:200]!r}") from None


class Spotify:
    def __init__(self):
        self.cfg = load()
        self._mtime = self._stat()
        self._lock = threading.Lock()
        self._device = None

    def _stat(self):
        try:
            return os.stat(PATH).st_mtime
        except OSError:
            return 0

    @property
    def ready(self):
        m = self._stat()
        if m != self._mtime:  # picked up a fresh login without restarting
            self.cfg, self._mtime = load(), m
        return bool(self.cfg.get("client_id") and self.cfg.get("refresh_token"))

    def _token(self, force=False):
        with self._lock:
            if not force and time.time() < self.cfg.get("expires_at", 0) - 60:
                return self.cfg["access_token"]
            r = _post_form(TOKEN_URL, {"grant_type": "refresh_token", "client_id": self.cfg["client_id"],
                                       "refresh_token": self.cfg["refresh_token"]})
            self.cfg["access_token"] = r["access_token"]
            self.cfg["expires_at"] = time.time() + r.get("expires_in", 3600)
            if r.get("refresh_token"):
                self.cfg["refresh_token"] = r["refresh_token"]
            save(self.cfg)
            self._mtime = self._stat()
            return self.cfg["access_token"]

    def call(self, method, path, params=None, body=None, _retry=True):
        url = API + path + ("?" + urllib.parse.urlencode(params) if params else "")
        data = json.dumps(body).encode() if body is not None else (b"" if method in ("PUT", "POST") else None)
        req = urllib.request.Request(url, method=method, data=data, headers={
            "Authorization": "Bearer " + self._token(), "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=10) as r:
                raw = r.read()
                return json.loads(raw) if raw else None
        except urllib.error.HTTPError as e:
            if e.code == 401 and _retry:
                self._token(force=True)
                return self.call(method, path, params, body, _retry=False)
            if e.code == 429:
                raise SpotifyError(f"rate limited, retry in {e.headers.get('Retry-After', '?')}s") from None
            try:
                msg = json.loads(e.read()).get("error", {}).get("message", "")
            except ValueError:
                msg = ""
            raise SpotifyError(f"{e.code} {msg}".strip()) from None

    # ------------------------------------------------------------------ playback
    def player(self):
        return self.call("GET", "/me/player") or {}

    def device_id(self):
        """The active device, else this computer's Spotify app, else anything."""
        devs = (self.call("GET", "/me/player/devices") or {}).get("devices", [])
        for d in devs:
            if d.get("is_active"):
                return d["id"]
        host = os.uname().nodename.split(".")[0].lower().replace("-", " ")
        computers = [d for d in devs if d.get("type") == "Computer"]
        for d in computers:
            if host and host.split()[0] in d.get("name", "").lower():
                return d["id"]
        return (computers or devs or [{}])[0].get("id")

    def _dev(self):
        d = self.device_id()
        return {"device_id": d} if d else None

    def play(self, context_uri=None, uris=None, offset=None):
        """Play an album / playlist / artist (`context_uri`) or tracks (`uris`); `offset`: the
        track's uri (or its position) to start at."""
        body = {}
        if context_uri:
            body["context_uri"] = context_uri
        if uris:
            body["uris"] = list(uris)
        if offset is not None:
            body["offset"] = {"position": offset} if isinstance(offset, int) else {"uri": offset}
        self.call("PUT", "/me/player/play", self._dev(), body)

    def shuffle(self, on):
        self.call("PUT", "/me/player/shuffle", dict(self._dev() or {}, state="true" if on else "false"))

    def repeat(self, mode):  # off | context | track
        self.call("PUT", "/me/player/repeat", dict(self._dev() or {}, state=mode))

    # ------------------------------------------------------------------ library
    def playlists(self):
        items = (self.call("GET", "/me/playlists", {"limit": 50}) or {}).get("items", [])
        out = []
        for p in items:
            if not p:
                continue
            n = (p.get("tracks") or p.get("items") or {}).get("total")
            out.append({"label": p.get("name", "?"), "sub": f"by {(p.get('owner') or {}).get('display_name', '')}",
                        "value": f"{n}" if n is not None else "", "uri": p.get("uri")})
        return out

    def albums(self):
        items = (self.call("GET", "/me/albums", {"limit": 50}) or {}).get("items", [])
        out = []
        for it in items:
            a = it.get("album") or {}
            out.append({"label": a.get("name", "?"), "sub": ", ".join(x.get("name", "") for x in a.get("artists", [])[:2]),
                        "value": str(a.get("total_tracks", "")), "uri": a.get("uri")})
        return out

    def artists(self):
        got = (self.call("GET", "/me/following", {"type": "artist", "limit": 50}) or {}).get("artists", {}).get("items", [])
        if not got:
            got = (self.call("GET", "/me/top/artists", {"limit": 50}) or {}).get("items", [])
        return [{"label": a.get("name", "?"), "sub": ", ".join((a.get("genres") or [])[:2]), "uri": a.get("uri")} for a in got]

    def recent(self):
        items = (self.call("GET", "/me/player/recently-played", {"limit": 50}) or {}).get("items", [])
        out, seen = [], set()
        for it in items:
            t = it.get("track") or {}
            if t.get("uri") in seen:
                continue
            seen.add(t.get("uri"))
            out.append({"label": t.get("name", "?"), "sub": ", ".join(a.get("name", "") for a in t.get("artists", [])[:2]),
                        "uri": t.get("uri"), "kind": "track"})
        return out

    # ------------------------------------------------------------------ inside one
    @staticmethod
    def _track(t, n=None):
        return {"label": t.get("name") or "?", "artists": ", ".join(a.get("name") or "" for a in (t.get("artists") or [])[:3] if a),
                "ms": t.get("duration_ms") or 0, "uri": t.get("uri"), "n": n or t.get("track_number")}

    def album_tracks(self, uri):
        aid = uri.split(":")[-1]
        r = self.call("GET", f"/albums/{aid}/tracks", {"limit": 50}) or {}
        return [self._track(t) for t in r.get("items", []) if t and t.get("uri")]

    def playlist_tracks(self, uri):
        pid = uri.split(":")[-1]
        try:
            r = self.call("GET", f"/playlists/{pid}/items", {"limit": 100}) or {}
        except SpotifyError:
            # apps that still have the endpoint from before February 2026
            r = self.call("GET", f"/playlists/{pid}/tracks", {"limit": 100}) or {}
        out = []
        for i, it in enumerate(r.get("items", []) or []):
            t = (it or {}).get("item") or (it or {}).get("track") or {}
            # local files and removed songs can't be played from here
            if t.get("uri") and not t["uri"].startswith("spotify:local:"):
                out.append(self._track(t, i + 1))
        return out

    def artist_albums(self, uri):
        aid = uri.split(":")[-1]
        got = []
        # ten at a time is all the API hands out now
        for page in range(3):
            r = self.call("GET", f"/artists/{aid}/albums", {"include_groups": "album,single", "limit": 10, "offset": page * 10}) or {}
            got += r.get("items", []) or []
            if not r.get("next"):
                break
        out, seen = [], set()
        for a in got:
            if not a or a.get("name") in seen:
                continue
            seen.add(a.get("name"))
            kind = {"single": "Single", "compilation": "Compilation"}.get(a.get("album_type"), "Album")
            year = (a.get("release_date") or "")[:4]
            out.append({"label": a.get("name", "?"), "sub": " · ".join(x for x in (year, kind) if x),
                        "value": str(a.get("total_tracks", "")), "uri": a.get("uri"), "kind": "album"})
        return out

    def search(self, q, types=("track", "artist", "album", "playlist"), limit=5):
        r = self.call("GET", "/search", {"q": q, "type": ",".join(types), "limit": limit}) or {}
        out = []
        for kind in types:
            for it in (r.get(kind + "s") or {}).get("items", []) or []:
                if not it:
                    continue
                if kind == "track":
                    sub = "Song · " + ", ".join(a.get("name", "") for a in it.get("artists", [])[:2])
                elif kind == "album":
                    sub = "Album · " + ", ".join(a.get("name", "") for a in it.get("artists", [])[:2])
                elif kind == "artist":
                    sub = "Artist"
                else:
                    sub = "Playlist · " + (it.get("owner") or {}).get("display_name", "")
                out.append({"label": it.get("name", "?"), "sub": sub, "uri": it.get("uri"), "kind": kind})
        return out


# ---------------------------------------------------------------------- login (PKCE)
def login(client_id, open_browser=True):
    verifier = secrets.token_urlsafe(72)[:96]
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
    state = secrets.token_urlsafe(16)
    url = "https://accounts.spotify.com/authorize?" + urllib.parse.urlencode({
        "client_id": client_id, "response_type": "code", "redirect_uri": REDIRECT, "scope": SCOPES,
        "code_challenge_method": "S256", "code_challenge": challenge, "state": state})
    got = {}

    class H(BaseHTTPRequestHandler):
        def do_GET(self):
            q = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
            if q.get("state", [""])[0] == state:
                got["code"] = q.get("code", [""])[0]
                got["error"] = q.get("error", [""])[0]
            ok = bool(got.get("code"))
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            msg = "Perch is connected to Spotify. You can close this tab." if ok else f"Spotify login failed: {got.get('error') or 'unknown'}"
            self.wfile.write(f"<html><body style='font:20px -apple-system;padding:48px'>{msg}</body></html>".encode())

        def log_message(self, *a):
            pass

    srv = HTTPServer(("127.0.0.1", PORT), H)
    srv.timeout = 1
    print("Open this URL to connect Spotify:\n" + url, flush=True)
    if open_browser:
        webbrowser.open(url)
    deadline = time.time() + 300
    while "code" not in got and time.time() < deadline:
        srv.handle_request()
    srv.server_close()
    if not got.get("code"):
        raise SpotifyError(got.get("error") or "timed out waiting for the Spotify redirect")
    r = _post_form(TOKEN_URL, {"grant_type": "authorization_code", "code": got["code"], "redirect_uri": REDIRECT,
                               "client_id": client_id, "code_verifier": verifier})
    cfg = {"client_id": client_id, "access_token": r["access_token"], "refresh_token": r["refresh_token"],
           "expires_at": time.time() + r.get("expires_in", 3600), "scope": r.get("scope", "")}
    save(cfg)
    return cfg


def main(argv):
    if len(argv) >= 2 and argv[0] == "login":
        login(argv[1], open_browser="--no-browser" not in argv)
        me = Spotify().call("GET", "/me") or {}
        print(f"Connected as {me.get('display_name') or me.get('id')}. Saved to {PATH}")
    elif argv[:1] == ["status"]:
        s = Spotify()
        if not s.ready:
            print("not connected")
            return 1
        me = s.call("GET", "/me") or {}
        p = s.player()
        print(f"connected as {me.get('display_name') or me.get('id')}; device: {(p.get('device') or {}).get('name')}; "
              f"shuffle={p.get('shuffle_state')} smart={p.get('smart_shuffle')} repeat={p.get('repeat_state')}")
    elif argv[:1] == ["logout"]:
        try:
            os.remove(PATH)
        except OSError:
            pass
        print("removed", PATH)
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
