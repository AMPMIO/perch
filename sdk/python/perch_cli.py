#!/usr/bin/env python3
"""perch: put a question or a note on the Car Thing from any script or agent.

  perch ask "Deploy to production?" -d "3 services, migrations included" -o Deploy -o Wait
  perch ask "What should I name it?" --voice-only          # answer by holding Back and talking
  perch notify "Build finished" -d "perch 0.3.0" --tone ok
  perch settings --dnd on                                  # quiet hours from cron
  perch settings --level important                         # banners only for what matters
  perch show inbox                                         # inbox | settings | menu | <module>/<screen>
  perch play https://youtu.be/...                          # video on the Car Thing, sound here
  perch say "what's on tomorrow?"                          # type to the bot on screen

ask prints the answer (the option, or the transcribed spoken reply) and exits
  0  answered            (--json prints {"choice", "index", "via", "text"})
  2  dismissed / opened / questions switched off  (answer at the computer)
  3  no answer in time, or perch-hub isn't running
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from perch_sdk import HubUnavailable, Perch  # noqa: E402


def main(argv=None):
    ap = argparse.ArgumentParser(prog="perch", description="Questions and notes on the Car Thing.")
    sub = ap.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("ask", help="show a popup and wait for the answer")
    a.add_argument("title")
    a.add_argument("-d", "--detail", default="")
    a.add_argument("-o", "--option", action="append", default=[], help="a button (up to 4)")
    a.add_argument("--voice-only", action="store_true", help="no buttons beyond OK: answer by voice")
    a.add_argument("--source", default=os.environ.get("PERCH_SOURCE", ""), help="who's asking (shown on top)")
    a.add_argument("--open", default="", help="URL, app bundle id or app name for the Open button")
    a.add_argument("--timeout", type=float, default=600.0)
    a.add_argument("--tone", default="")
    a.add_argument("--json", action="store_true")
    n = sub.add_parser("notify", help="show a toast")
    n.add_argument("title")
    n.add_argument("-d", "--detail", default="")
    n.add_argument("--tone", default="")
    n.add_argument("--ttl", type=float, default=None)
    n.add_argument("--open", default="", help="URL, app bundle id or app name for the Open button")
    n.add_argument("--source", default=os.environ.get("PERCH_SOURCE", ""))
    n.add_argument("--banner-only", action="store_true", help="don't keep it in the Notification Center")
    st = sub.add_parser("settings", help="change Car Thing settings")
    onoff = {"on": True, "off": False}
    st.add_argument("--dnd", choices=onoff, help="do not disturb")
    st.add_argument("--level", choices=["all", "important", "off"], help="which notifications get a banner")
    st.add_argument("--brightness", type=int, help="5-100 (turns automatic brightness off)")
    st.add_argument("--auto-brightness", choices=onoff)
    st.add_argument("--warm", choices=onoff, help="the warm filter: less blue, softer contrast")
    st.add_argument("--mini", choices=onoff, help="the mini player along the bottom of other screens")
    st.add_argument("--dim-after", type=int, metavar="MIN", help="dim after MIN idle minutes (0 = never)")
    st.add_argument("--off-after", type=int, metavar="MIN", help="screen off after MIN idle minutes (0 = never)")
    st.add_argument("--center", choices=onoff, help="Notification Center screen")
    sy = sub.add_parser("say", help="send words to the screen that's showing, as if spoken (e.g. to a bot)")
    sy.add_argument("text", nargs="+")
    sy.add_argument("--screen", default="", help="full screen id, e.g. bots/main (default: the one showing)")
    pl = sub.add_parser("play", help="play a video on the Car Thing (sound on this Mac)")
    pl.add_argument("url", nargs="?", default="", help="YouTube or any yt-dlp site, a file, or a stream URL (default: the link on the clipboard)")
    pl.add_argument("--mute", action="store_true", help="picture only")
    sh = sub.add_parser("show", help="bring a screen to the front")
    sh.add_argument("screen", help="inbox, settings, menu, or module/screen")
    args = ap.parse_args(argv)
    if args.cmd == "play":
        import perch_play
        url = args.url
        if not url:
            import subprocess
            clip = subprocess.run(["pbpaste"], capture_output=True, text=True).stdout.strip() if sys.platform == "darwin" else ""
            if not clip.startswith(("http://", "https://")):
                print("perch play: give a link (in quotes in zsh: perch play 'https://…'), or copy one first", file=sys.stderr)
                return 2
            url = clip
            print(f"perch play: {url}")
        return perch_play.main([url] + (["--mute"] if args.mute else []))

    try:
        p = Perch(os.environ.get("PERCH_NAME", "cli"), timeout=1.5)
    except HubUnavailable as e:
        print(f"perch: {e}", file=sys.stderr)
        return 3
    if args.cmd == "notify":
        p.notify(args.title, args.detail, tone=args.tone, ttl=args.ttl, keep=not args.banner_only,
                 open=args.open or None, source=args.source)
        p.close()
        return 0
    if args.cmd == "settings":
        prefs = {}
        if args.dnd:
            prefs["dnd"] = onoff[args.dnd]
        if args.level:
            prefs.update(dnd=args.level == "off", important_only=args.level == "important")
        if args.brightness is not None:
            prefs.update(brightness=max(5, min(100, args.brightness)), auto_brightness=False)
        if args.auto_brightness:
            prefs["auto_brightness"] = onoff[args.auto_brightness]
        if args.warm:
            prefs["warm"] = onoff[args.warm]
        if args.mini:
            prefs["mini"] = onoff[args.mini]
        if args.dim_after is not None:
            prefs["dim_after_min"] = max(0, args.dim_after)
        if args.off_after is not None:
            prefs["off_after_min"] = max(0, args.off_after)
        if args.center:
            prefs["center"] = onoff[args.center]
        if not prefs:
            print("perch: nothing to change (see perch settings -h)", file=sys.stderr)
            return 1
        p.settings(**prefs)
        p.close()
        return 0
    if args.cmd == "say":
        p.send({"type": "voice", "stream": "", "screen": args.screen, "text": " ".join(args.text)})
        time.sleep(0.3)
        p.close()
        return 0
    if args.cmd == "show":
        p.show({"inbox": "device/inbox", "settings": "device/settings", "menu": "device/menu"}.get(args.screen, args.screen))
        p.close()
        return 0
    options = ["OK"] if args.voice_only else (args.option[:4] or ["Yes", "No"])
    d = p.ask(args.title, args.detail, options, args.source, timeout=args.timeout, tone=args.tone,
              open=args.open or None, full=True)
    p.close()
    if d is None:
        print("perch: no answer", file=sys.stderr)
        return 3
    if args.json:
        print(json.dumps(d))
    elif d["via"] == "voice":
        print(d["text"])
    elif d["via"] in ("dismiss", "open", "off"):
        print(d["via"])
    else:
        print(d["choice"])
    return 2 if d["via"] in ("dismiss", "open", "off") else 0


if __name__ == "__main__":
    sys.exit(main())
