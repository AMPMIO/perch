#!/usr/bin/env python3
"""perch: put a question or a note on the Car Thing from any script or agent.

  perch ask "Deploy to production?" -d "3 services, migrations included" -o Deploy -o Wait
  perch ask "What should I name it?" --voice-only          # answer by holding Back and talking
  perch notify "Build finished" -d "perch 0.3.0" --tone ok

ask prints the answer (the option, or the transcribed spoken reply) and exits
  0  answered            (--json prints {"choice", "index", "via", "text"})
  2  dismissed / opened  (the person will answer at the computer)
  3  no answer in time, or perch-hub isn't running
"""
import argparse
import json
import os
import sys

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
    args = ap.parse_args(argv)

    try:
        p = Perch(os.environ.get("PERCH_NAME", "cli"), timeout=1.5)
    except HubUnavailable as e:
        print(f"perch: {e}", file=sys.stderr)
        return 3
    if args.cmd == "notify":
        p.notify(args.title, args.detail, tone=args.tone, ttl=args.ttl)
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
    elif d["via"] in ("dismiss", "open"):
        print(d["via"])
    else:
        print(d["choice"])
    return 2 if d["via"] in ("dismiss", "open") else 0


if __name__ == "__main__":
    sys.exit(main())
