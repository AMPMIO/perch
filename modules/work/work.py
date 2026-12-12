#!/usr/bin/env python3
"""Work: one screen for doing one thing.

  Focus timer   the big ring. Turn the knob to set the length, press to start or pause, tap
                the ring to reset. Notifications drop to Important only during a block
                (PERCH_WORK_QUIET=0 keeps them), then a break (5 min, every fourth 15).
  One issue     your Linear issue (PERCH_LINEAR_KEY, a personal API key). Tap it for the list:
                pick another, mark it In Progress or Done, open it on the Mac.
  Builds        the latest GitHub Actions run per repo in PERCH_WORK_REPOS (owner/repo, comma
                separated), through the gh CLI; a banner when one breaks.
  Reviews       pull requests waiting for your review (gh).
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
        p.notify("Break's over", f"Ready for block {T['blocks'] + 1}", tone="ok", ttl=8, keep=False, source="Work")
        return
    T["blocks"] += 1
    T["minutes"] += T.get("len_run", T["len"])
    quiet(False)
    long_break = T["blocks"] % 4 == 0
    p.notify("Focus block done", f"{T['blocks']} today · {'15' if long_break else '5'}-minute break", tone="ok", ttl=8, keep=False, source="Work")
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
draw()
p.every(1, tick)
