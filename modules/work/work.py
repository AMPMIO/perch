#!/usr/bin/env python3
"""Work: one screen for doing one thing, and one for the day around it.

  Focus timer   the big ring. Turn the knob to set the length, press to start or pause, tap
                the ring to reset. Notifications drop to Important only during a block
                (PERCH_WORK_QUIET=0 keeps them), then a break (5 min, every fourth 15).
  One issue     your Linear issue (PERCH_LINEAR_KEY, a personal API key). Tap it for the list:
                pick another, mark it In Progress or Done, open it on the Mac.
  Builds        the latest GitHub Actions run per repo in PERCH_WORK_REPOS (owner/repo, comma
                separated), through the gh CLI; a banner when one breaks.
  Reviews       pull requests waiting for your review (gh).

Today (a second screen):
  Up next       your next meeting from Calendar, a countdown, and a tap to join it on the Mac
                (Zoom, Meet, Teams, Webex links are found wherever the invite put them)
  Today         how many meetings and how long, next to your focus minutes
  Reminders     open reminders, overdue first; tap for the list and tick them off
  Breaks        stand up (PERCH_WORK_STAND, 45 min), water (PERCH_WORK_WATER, 60) and look away
                (PERCH_WORK_EYES, 20) nudges that count only while you're at the Mac and hold
                while you're on a call or in a meeting; 0 turns one off
  Wrap-up       at PERCH_WORK_WRAPUP (17:30), what the day held and how tomorrow starts
Calendar and Reminders come through a small helper (day.swift); macOS asks once.
PERCH_WORK_CALENDAR=0 leaves them alone.
"""
import calendar
import json
import os
import subprocess
import sys
import threading
import time
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

LINEAR_KEY = os.environ.get("PERCH_LINEAR_KEY", "").strip()
REPOS = [r.strip() for r in os.environ.get("PERCH_WORK_REPOS", "").split(",") if r.strip()]
QUIET = os.environ.get("PERCH_WORK_QUIET", "1") != "0"

p = Perch("work")
lock = threading.RLock()
T = {"len": 25, "state": "idle", "end": 0.0, "left": 0.0, "blocks": 0, "minutes": 0, "break": False, "quieted": False}
L = {"issues": [], "cur": 0, "error": ""}
G = {"builds": [], "reviews": [], "last": {}}


# ------------------------------------------------------------------ timer
def fmt(secs):
    secs = max(0, int(round(secs)))
    return f"{secs // 60:02d}:{secs % 60:02d}"


def remaining():
    if T["state"] == "running":
        return max(0.0, T["end"] - time.time())
    if T["state"] == "paused":
        return T["left"]
    return T["len"] * 60.0


def quiet(on):
    if not QUIET:
        return
    if on and not T["quieted"]:
        p.send({"type": "settings", "important_only": True})
        T["quieted"] = True
    elif not on and T["quieted"]:
        p.send({"type": "settings", "important_only": False})
        T["quieted"] = False


def start(minutes, is_break=False):
    T.update(state="running", end=time.time() + minutes * 60, left=minutes * 60, brk=is_break, len_run=minutes)
    T["break"] = is_break
    quiet(not is_break)


def finish():
    if T["break"]:
        T.update(state="idle", brk=False)
        T["break"] = False
        p.notify("Break's over", f"Ready for block {T['blocks'] + 1}", tone="ok", ttl=8, keep=False, source="Work", chime=True)
        return
    T["blocks"] += 1
    T["minutes"] += T.get("len_run", T["len"])
    quiet(False)
    long_break = T["blocks"] % 4 == 0
    p.notify("Focus block done", f"{T['blocks']} today · {'15' if long_break else '5'}-minute break", tone="ok", ttl=8, keep=False, source="Work", chime=True)
    start(15 if long_break else 5, is_break=True)


def focus_widget():
    left = remaining()
    total = (T.get("len_run", T["len"]) if T["state"] != "idle" else T["len"]) * 60.0
    frac = 0.0 if T["state"] == "idle" else 1.0 - left / max(total, 1.0)
    tally = f"{T['blocks']} block{'s' if T['blocks'] != 1 else ''} today" if T["blocks"] else "No blocks yet today"
    if T["state"] == "idle":
        sub = f"Turn to set · press to start · {tally}"
        label = "Focus"
    elif T["state"] == "paused":
        sub = f"Paused · press to go on · tap to reset"
        label = "Break" if T["break"] else "Focus"
    else:
        sub = ("Press to skip the break" if T["break"] else "Press to pause") + f" · {tally}"
        label = "Break" if T["break"] else "Focus"
    return w.gauge("focus", label, value=frac, max=1.0, text=fmt(left), sub=sub, tone="ok" if T["break"] else None, at=[0, 0], span=[1, 2])


# ------------------------------------------------------------------ Linear
def linear(query, variables=None):
    req = urllib.request.Request("https://api.linear.app/graphql", data=json.dumps({"query": query, "variables": variables or {}}).encode(),
                                 headers={"Authorization": LINEAR_KEY, "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=15) as r:
        d = json.load(r)
    if d.get("errors"):
        raise RuntimeError(d["errors"][0].get("message", "Linear error"))
    return d["data"]


Q_ISSUES = """{ viewer { assignedIssues(first: 25, orderBy: updatedAt,
  filter: { state: { type: { in: ["started", "unstarted"] } } }) {
  nodes { id identifier title url priority state { name type } project { name }
          team { states { nodes { id name type position } } } } } } }"""


def load_issues():
    if not LINEAR_KEY:
        return
    try:
        nodes = linear(Q_ISSUES)["viewer"]["assignedIssues"]["nodes"]
        # in progress first, then the rest as Linear orders them
        nodes.sort(key=lambda n: 0 if n["state"]["type"] == "started" else 1)
        cur_id = L["issues"][L["cur"]]["id"] if L["issues"] and L["cur"] < len(L["issues"]) else None
        L["issues"] = nodes
        L["cur"] = next((i for i, n in enumerate(nodes) if n["id"] == cur_id), 0)
        L["error"] = ""
    except Exception as e:
        L["error"] = str(e)
        print(f"work: linear: {e}", file=sys.stderr)


def set_state(issue, kind):
    states = sorted([s for s in issue["team"]["states"]["nodes"] if s["type"] == kind], key=lambda s: s["position"])
    if not states:
        return
    linear("mutation($id: String!, $s: String!) { issueUpdate(id: $id, input: { stateId: $s }) { success } }", {"id": issue["id"], "s": states[0]["id"]})


def issue_widget():
    if not LINEAR_KEY:
        return w.stat("issue", "Linear", text="Connect Linear", sub="Add a personal API key in Perch for Mac › Modules › Work", at=[1, 0], span=[2, 1])
    if L["error"] and not L["issues"]:
        return w.stat("issue", "Linear", text="Can't reach Linear", sub=L["error"][:80], tone="warn", at=[1, 0], span=[2, 1])
    if not L["issues"]:
        return w.stat("issue", "Linear", text="Nothing assigned", sub="Enjoy it", at=[1, 0], span=[2, 1])
    n = L["issues"][L["cur"] % len(L["issues"])]
    sub = " · ".join(x for x in [n["state"]["name"], (n.get("project") or {}).get("name", ""), "tap for the list"] if x)
    return w.stat("issue", f"Linear · {n['identifier']}", text=n["title"], sub=sub, tone="accent" if n["state"]["type"] == "started" else None, at=[1, 0], span=[2, 1])


def issues_screen():
    items = []
    if L["issues"]:
        n = L["issues"][L["cur"] % len(L["issues"])]
        items += [{"label": f"Start {n['identifier']}", "sub": "Move it to In Progress"},
                  {"label": f"Done with {n['identifier']}", "sub": "Move it to Done"},
                  {"label": f"Open {n['identifier']} on the Mac", "sub": n["url"]}]
    for i, n in enumerate(L["issues"]):
        items.append({"label": f"{n['identifier']}  {n['title']}", "sub": n["state"]["name"], "value": "●" if i == L["cur"] else ""})
    p.screen("issues", [w.menu("m", items, empty="No issues assigned to you")], title="Your issues", cols=1, rows=1, hidden=True)


# ------------------------------------------------------------------ GitHub
def gh(*args):
    r = subprocess.run(["gh", *args], capture_output=True, text=True, timeout=30)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip().splitlines()[-1] if r.stderr.strip() else "gh failed")
    return json.loads(r.stdout or "null")


def ago(iso):
    try:
        t = calendar.timegm(time.strptime(iso[:19], "%Y-%m-%dT%H:%M:%S"))
        m = int((time.time() - t) / 60)
    except Exception:
        return ""
    return f"{m}m" if m < 60 else f"{m // 60}h" if m < 48 * 60 else f"{m // 1440}d"


def load_github():
    builds = []
    for repo in REPOS:
        try:
            runs = gh("run", "list", "-R", repo, "--limit", "1", "--json", "status,conclusion,workflowName,createdAt,displayTitle,url")
        except Exception as e:
            builds.append({"label": repo.split("/")[-1], "value": "can't read", "tone": "warn"})
            print(f"work: {repo}: {e}", file=sys.stderr)
            continue
        if not runs:
            continue
        r = runs[0]
        st = r["conclusion"] or r["status"]
        tone = {"success": "ok", "failure": "err", "cancelled": "warn", "timed_out": "err"}.get(st, "")
        word = {"success": "passed", "failure": "failed", "in_progress": "running", "queued": "queued"}.get(st, st)
        builds.append({"label": repo.split("/")[-1], "value": f"{word} {ago(r['createdAt'])}", "tone": tone})
        before = G["last"].get(repo)
        if before and before != "failure" and st == "failure":
            p.notify(f"Build failed: {repo.split('/')[-1]}", r.get("displayTitle", ""), tone="err", open=r.get("url"), source="Work")
        G["last"][repo] = st
    G["builds"] = builds
    try:
        prs = gh("search", "prs", "--review-requested=@me", "--state=open", "--limit", "6", "--json", "title,repository,number")
        G["reviews"] = [{"label": f"#{x['number']} {x['title']}", "value": x["repository"]["name"]} for x in (prs or [])]
    except Exception as e:
        print(f"work: reviews: {e}", file=sys.stderr)


# ------------------------------------------------------------------ today: calendar, reminders, breaks
DAY_SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "day.swift")
DAY_BIN = os.path.expanduser("~/Library/Caches/perch/bin/perch-day")
DAY_PLIST = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.ampm.perch-day</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>Perch shows what's next in your calendar on the Car Thing's Work screens.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>Perch shows your open reminders on the Car Thing's Work screens.</string>
</dict></plist>
"""
CALENDAR = os.environ.get("PERCH_WORK_CALENDAR", "1") != "0"
EVERY = {"stand": int(os.environ.get("PERCH_WORK_STAND", "45") or 0), "water": int(os.environ.get("PERCH_WORK_WATER", "60") or 0),
         "eyes": int(os.environ.get("PERCH_WORK_EYES", "20") or 0)}
WRAPUP = os.environ.get("PERCH_WORK_WRAPUP", "17:30").strip()
NUDGE = {"stand": ("Time to stand up", "{m} minutes sitting. Stand and stretch for a minute or two.", "Stand up"),
         "water": ("Drink some water", "It's been {m} minutes.", "Water"),
         "eyes": ("Look away", "Twenty seconds at something far away.", "Look away")}
D = {"events": [], "reminders": [], "error": "", "rem_error": "", "idle": 0.0, "on_call": False, "paused_until": 0.0,
     "active": {k: 0.0 for k in EVERY}, "held": set(), "wrapped": "", "done_reminders": 0, "last": time.time()}


def day_helper():
    """Build perch-day once (and again when day.swift changes), with its own Info.plist."""
    try:
        if os.path.getmtime(DAY_BIN) >= os.path.getmtime(DAY_SRC):
            return DAY_BIN
    except OSError:
        pass
    os.makedirs(os.path.dirname(DAY_BIN), exist_ok=True)
    plist = DAY_BIN + ".plist"
    with open(plist, "w") as f:
        f.write(DAY_PLIST)
    r = subprocess.run(["swiftc", "-O", "-o", DAY_BIN, DAY_SRC, "-Xlinker", "-sectcreate", "-Xlinker", "__TEXT",
                        "-Xlinker", "__info_plist", "-Xlinker", plist], capture_output=True, text=True, timeout=600)
    if r.returncode != 0:
        raise RuntimeError("Can't build the calendar helper (needs Xcode's command line tools).")
    return DAY_BIN


def day(*args, timeout=150):
    r = subprocess.run([day_helper(), *args], capture_output=True, text=True, timeout=timeout)
    d = json.loads((r.stdout.strip().splitlines() or ["{}"])[-1])
    if d.get("error"):
        raise RuntimeError(d["error"])
    return d


def load_day():
    if not CALENDAR:
        return
    try:
        D["events"] = [e for e in day("events", "40")["events"] if not e.get("declined")]
        D["error"] = ""
    except Exception as e:
        D["error"] = str(e)
        print(f"work: calendar: {e}", file=sys.stderr)
    try:
        D["reminders"] = day("reminders", "8")["reminders"]
        D["rem_error"] = ""
    except Exception as e:
        D["rem_error"] = str(e)
        print(f"work: reminders: {e}", file=sys.stderr)


def hm(t):
    return time.strftime("%H:%M", time.localtime(t))


def span(secs):
    m = int(secs // 60)
    return f"{m} min" if m < 60 else f"{m // 60} h {m % 60:02d}" if m % 60 else f"{m // 60} h"


def today_events():
    end = time.mktime(time.localtime()[:3] + (23, 59, 59, 0, 0, -1))
    return [e for e in D["events"] if e["start"] <= end and not e["all_day"]]


def in_meeting(now=None):
    now = now or time.time()
    return next((e for e in today_events() if e["start"] <= now < e["end"]), None)


def next_widget():
    if not CALENDAR:
        return w.stat("next", "Up next", text="Calendar is off", sub="Perch for Mac › Modules › Work", at=[0, 0], span=[2, 1])
    if D["error"] and not D["events"]:
        return w.stat("next", "Up next", text="No calendar access", sub=D["error"][:90], tone="warn", at=[0, 0], span=[2, 1])
    now = time.time()
    cur = in_meeting(now)
    upcoming = [e for e in today_events() if e["start"] > now]
    e = cur or (upcoming[0] if upcoming else None)
    if not e:
        return w.stat("next", "Up next", text="Nothing else today", sub="The rest of the day is yours", tone="ok", at=[0, 0], span=[2, 1])
    if cur:
        label = f"Now · until {hm(e['end'])}"
    else:
        m = int((e["start"] - now) // 60)
        label = f"Up next · in {m} min" if m < 90 else f"Up next · {hm(e['start'])}"
    app = next((n for k, n in [("zoom.us", "Zoom"), ("meet.google", "Meet"), ("teams.", "Teams"), ("webex", "Webex"),
                               ("whereby", "Whereby"), ("jit.si", "Jitsi")] if k in e["join"]), "the call")
    where = f"tap to join on {app}" if e["join"] else (e["location"] or e["calendar"])
    sub = " · ".join(x for x in [f"{hm(e['start'])}–{hm(e['end'])}", where] if x)
    soon = cur or e["start"] - now < 300
    return w.stat("next", label, text=e["title"] or "Busy", sub=sub, tone="accent" if soon else None, at=[0, 0], span=[2, 1])


def day_widget():
    evs = today_events()
    meet = sum(min(e["end"], time.time() + 86400) - e["start"] for e in evs)
    text = f"{len(evs)} meeting{'s' if len(evs) != 1 else ''}" if evs else "No meetings"
    focus = f"{T['minutes']} min focus" if T["minutes"] else "no focus yet"
    sub = f"{span(meet)} in meetings · {focus}" if evs else focus.capitalize()
    heavy = meet > 4 * 3600
    return w.stat("day", "Today", text=text, sub=sub, tone="warn" if heavy else None, at=[2, 0])


def due_word(r):
    if not r["due"]:
        return r["list"]
    lt, now = time.localtime(r["due"]), time.localtime()
    if r["due"] < time.time() - 60:
        return "overdue"
    if lt[:3] == now[:3]:
        return "today" if (lt.tm_hour, lt.tm_min) == (0, 0) else hm(r["due"])
    return time.strftime("%a", lt)


def reminders_widget():
    if D["rem_error"] and not D["reminders"]:
        items = [{"label": "No access to Reminders", "value": "", "tone": "warn"}]
    elif not D["reminders"]:
        items = [{"label": "Nothing to remember", "value": "", "tone": "ok"}]
    else:
        items = [{"label": r["title"], "value": due_word(r), "tone": "err" if due_word(r) == "overdue" else ""} for r in D["reminders"][:5]]
    return w.list("reminders", "Reminders", items, at=[0, 1], span=[2, 1])


def paused():
    """Why the break timers aren't counting, if they aren't."""
    if time.time() < D["paused_until"]:
        return f"paused until {hm(D['paused_until'])}"
    if D["idle"] > 300:
        return "away"
    if D["on_call"] or in_meeting():
        return "on a call"
    return ""


def breaks_widget():
    why = paused()
    items = []
    for k, every in EVERY.items():
        if not every:
            continue
        left = max(0, every * 60 - D["active"][k])
        val = why or ("now" if k in D["held"] else f"in {int(left // 60) + 1} min")
        items.append({"label": NUDGE[k][2], "value": val, "tone": "accent" if k in D["held"] else ""})
    if not items:
        items = [{"label": "Break timers are off", "value": ""}]
    return w.list("breaks", "Breaks" + (f" · {why}" if why else ""), items, at=[2, 1])


def draw_today():
    with lock:
        p.screen("today", [next_widget(), day_widget(), reminders_widget(), breaks_widget()], title="Today", cols=3, rows=2)


def today_menu(which):
    if which == "reminders":
        items = [{"label": r["title"], "sub": f"{r['list']} · {due_word(r)} · press to tick it off"} for r in D["reminders"]]
        items.append({"label": "Open Reminders on the Mac", "sub": ""})
        p.screen("reminders", [w.menu("m", items, empty="Nothing to remember")], title="Reminders", cols=1, rows=1, hidden=True)
        p.show("work/reminders")
    else:
        items = [{"label": f"Done: {NUDGE[k][2].lower()}", "sub": "Starts this timer again"} for k in EVERY if EVERY[k]]
        items.append({"label": "Resume the timers" if time.time() < D["paused_until"] else "Pause the timers for an hour", "sub": ""})
        p.screen("breaks", [w.menu("m", items)], title="Breaks", cols=1, rows=1, hidden=True)
        p.show("work/breaks")


def on_today(ev):
    scr, kind, wid, val = ev.get("screen"), ev.get("kind"), ev.get("widget", ""), ev.get("value", 0)
    if scr == "today" and kind in ("tap", "press"):
        if wid == "next":
            e = in_meeting() or next((e for e in today_events() if e["start"] > time.time()), None)
            if e and e["join"]:
                subprocess.Popen(["open", e["join"]])
                p.notify("Joining", e["title"], tone="ok", keep=False, ttl=4, source="Work")
            else:
                subprocess.Popen(["open", "-a", "Calendar"])
        elif wid == "reminders" and D["reminders"]:
            today_menu("reminders")
        elif wid == "breaks":
            today_menu("breaks")
        return True
    if scr == "reminders" and kind == "select":
        if val < len(D["reminders"]):
            r = D["reminders"].pop(val)
            try:
                day("complete", r["id"], timeout=30)
                D["done_reminders"] += 1
                p.notify("Ticked off", r["title"], tone="ok", keep=False, ttl=4, source="Work")
            except Exception as e:
                p.notify("Reminders didn't take that", str(e)[:120], tone="warn", keep=False, source="Work")
        else:
            subprocess.Popen(["open", "-a", "Reminders"])
        p.show("work/today")
        draw_today()
        return True
    if scr == "breaks" and kind == "select":
        keys = [k for k in EVERY if EVERY[k]]
        if val < len(keys):
            D["active"][keys[val]] = 0.0
            D["held"].discard(keys[val])
        else:
            D["paused_until"] = 0.0 if time.time() < D["paused_until"] else time.time() + 3600
        p.show("work/today")
        draw_today()
        return True
    return False


def wrapup():
    """Once a day at PERCH_WORK_WRAPUP: what the day held, and how tomorrow starts."""
    if not WRAPUP:
        return
    # only when the time comes while Perch runs (not on every start later in the evening)
    now_hm, before = time.strftime("%H:%M"), D.get("last_hm", "")
    D["last_hm"] = now_hm
    if not before or not (before < WRAPUP <= now_hm):
        return
    evs = today_events()
    parts = [f"{T['blocks']} focus block{'s' if T['blocks'] != 1 else ''} ({T['minutes']} min)",
             f"{len(evs)} meeting{'s' if len(evs) != 1 else ''} ({span(sum(e['end'] - e['start'] for e in evs))})"]
    if D["done_reminders"]:
        parts.append(f"{D['done_reminders']} reminder{'s' if D['done_reminders'] != 1 else ''} done")
    tomorrow = time.mktime(time.localtime()[:3] + (23, 59, 59, 0, 0, -1))
    first = next((e for e in D["events"] if e["start"] > tomorrow and not e["all_day"]), None)
    detail = ", ".join(parts) + "." + (f" Tomorrow starts with {first['title']} at {hm(first['start'])}." if first else "")
    p.notify("Day's wrap-up", detail, tone="ok", keep=True, source="Work", chime=True)
    D["done_reminders"] = 0


def presence_tick():
    """Every 30 s: count active time on the break timers, hold nudges while you're away or on a
    call, deliver them after."""
    try:
        pr = day("presence", timeout=10)
        D["idle"], D["on_call"] = pr.get("idle", 0.0), pr.get("on_call", False)
    except Exception as e:
        print(f"work: presence: {e}", file=sys.stderr)
    now = time.time()
    dt, D["last"] = min(now - D["last"], 120.0), now
    why = paused()
    if why == "away":
        # you got up: that counts as standing, and as looking away
        D["active"]["stand"] = D["active"]["eyes"] = 0.0
        D["held"] -= {"stand", "eyes"}
    elif not why:
        for k, every in EVERY.items():
            if not every:
                continue
            D["active"][k] += dt
            if D["active"][k] >= every * 60:
                D["held"].add(k)
        for k in sorted(D["held"]):
            title, sub, _ = NUDGE[k]
            p.notify(title, sub.format(m=EVERY[k]), tone="ok", keep=False, ttl=20, source="Work", chime=True)
            D["active"][k] = 0.0
        D["held"].clear()
    wrapup()


def today_loop():
    n = 0
    while not p.closed:
        if n % 10 == 0:
            load_day()
        presence_tick()
        draw_today()
        n += 1
        p._closed.wait(30)


def draw():
    with lock:
        builds = G["builds"] or [{"label": "Add repos", "value": "Perch for Mac › Modules › Work" if not REPOS else "…"}]
        reviews = G["reviews"] or [{"label": "Nothing waiting for you", "value": "", "tone": "ok"}]
        p.screen("focus", [
            focus_widget(),
            issue_widget(),
            w.list("builds", "Builds", builds, at=[1, 1]),
            w.list("reviews", f"Reviews · {len(G['reviews'])}" if G["reviews"] else "Reviews", reviews, at=[2, 1]),
        ], title="Work", cols=3, rows=2, knob="capture")


@p.on("input")
def on_input(ev):
    scr, kind, wid, val = ev.get("screen"), ev.get("kind"), ev.get("widget", ""), ev.get("value", 0)
    if scr in ("today", "reminders", "breaks"):
        threading.Thread(target=on_today, args=(ev,), daemon=True).start()
        return
    with lock:
        if scr == "focus":
            if kind == "knob" and T["state"] == "idle":
                T["len"] = max(5, min(120, T["len"] + (5 if val > 0 else -5)))
            elif kind == "press":
                if T["state"] == "idle":
                    start(T["len"])
                elif T["state"] == "running" and T["break"]:
                    T.update(state="idle")
                    T["break"] = False
                elif T["state"] == "running":
                    T.update(state="paused", left=remaining())
                    quiet(False)
                elif T["state"] == "paused":
                    start(T["left"] / 60.0, is_break=T["break"])
            elif kind == "tap" and wid == "focus":
                # works without the knob too (also on a screen of your own): start, pause, reset
                if T["state"] == "idle":
                    start(T["len"])
                elif T["state"] == "running" and not T["break"]:
                    T.update(state="paused", left=remaining())
                    quiet(False)
                else:
                    T.update(state="idle")
                    T["break"] = False
            elif kind == "tap" and wid == "issue" and L["issues"]:
                issues_screen()
                p.show("work/issues")
            draw()
        elif scr == "issues" and kind == "select":
            n = L["issues"][L["cur"] % len(L["issues"])] if L["issues"] else None
            try:
                if n and val == 0:
                    set_state(n, "started")
                elif n and val == 1:
                    set_state(n, "completed")
                elif n and val == 2:
                    subprocess.Popen(["open", n["url"]])
                elif val >= 3:
                    L["cur"] = val - 3
            except Exception as e:
                p.notify("Linear didn't take that", str(e)[:120], tone="warn", keep=False, source="Work")
            p.show("work/focus")
            threading.Thread(target=lambda: (load_issues(), draw()), daemon=True).start()


def tick():
    with lock:
        if T["state"] == "running" and remaining() <= 0:
            finish()
            draw()
        elif T["state"] == "running":
            p.patch("focus", focus_widget())


def slow():
    while not p.closed:
        load_issues()
        load_github()
        draw()
        p._closed.wait(120 if p.visible == "focus" else 300)


threading.Thread(target=slow, daemon=True).start()
threading.Thread(target=today_loop, daemon=True).start()
draw()
p.every(1, tick)
