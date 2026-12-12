#!/usr/bin/env python3
"""Bots on the Car Thing: your agents side by side, each with a face that shows whether it's
idle, listening, thinking or talking.

  hold Back      talk to the bot on screen (push-to-talk)
  knob / swipe   the next or previous bot
  press          stop it while it works; otherwise the conversation (and "New conversation")

Bots that speak ACP (the Agent Client Protocol: Hermes, Grok, Gemini…) keep one live session
each, resumed across restarts, and their tool-permission requests pop up on the Car Thing.
Claude Code runs once per message and resumes the same conversation. Anything else can be a
plain command that takes the message and prints the answer.

Configure in ~/.config/perch/bots.toml (without one: Hermes, Claude and Grok if installed):

  [[bot]]
  name = "House"
  kind = "hermes"              # hermes | grok | claude | acp | command
  host = "homelab"             # optional: run it on another machine over ssh
  color = "#6fcf97"

  [[bot]]
  name = "Gemini"
  kind = "acp"
  command = ["gemini", "--experimental-acp"]

  [[bot]]
  name = "Llama"
  kind = "command"
  command = ["ollama", "run", "llama3.2", "{text}"]

Other keys: cwd (where the agent works, default your home folder), speak = true (read answers
aloud on the Mac with `say`; voice = "Samantha"), brief = false (don't ask for short answers).
"""
import json
import os
import pwd
import re
import shlex
import shutil
import subprocess
import sys
import threading
import time
from collections import deque

try:
    import tomllib
except ImportError:  # Python < 3.11
    tomllib = None

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

HOME = os.path.expanduser("~")
CONFIG = os.path.expanduser(os.environ.get("PERCH_BOTS_CONFIG", "~/.config/perch/bots.toml"))
# "split": the face beside the live conversation (default); "face": the face and the last answer
LAYOUT = os.environ.get("PERCH_BOTS_LAYOUT", "split").strip() or "split"
STATE_FILE = os.path.expanduser("~/.config/perch/bots-state.json")
COLORS = ["#7c9cff", "#e07a5f", "#c9ced6", "#6fcf97", "#f2c94c", "#bb6bd9", "#56ccf2"]
BRIEF = ("(Sent from Perch: a small 800x480 screen on the user's desk, usually spoken aloud. "
         "Keep the answer short, one to three sentences unless asked for more, no markdown.)")
KINDS = {
    "hermes": {"transport": "acp", "command": ["hermes", "acp"], "about": "Hermes"},
    "grok": {"transport": "acp", "command": ["grok", "agent", "stdio"], "about": "Grok"},
    "claude": {"transport": "claude", "command": ["claude"], "about": "Claude Code"},
    "acp": {"transport": "acp", "command": [], "about": "ACP agent"},
    "command": {"transport": "command", "command": [], "about": "Command"},
}
FIXES = {
    "grok": "Grok isn't signed in. Run grok login in Terminal on the Mac, then press to try again.",
    "claude": "Claude Code isn't signed in. Run claude in Terminal on the Mac and /login, then try again.",
}
IDLE_STOP_S = 30 * 60  # stop a bot's process after this long unused


_ENV = None


def agent_env():
    """The environment your Terminal has. perch-hub runs from launchd, which doesn't read your
    shell profile, so API keys and PATH set there (OPENROUTER_API_KEY, ~/.local/bin…) would be
    missing. Read them once from a login shell, the way editors do."""
    global _ENV
    if _ENV is not None:
        return _ENV
    env = dict(os.environ)
    shell = os.environ.get("SHELL") or pwd.getpwuid(os.getuid()).pw_shell or "/bin/zsh"
    marker = "__PERCH_ENV__"
    try:
        out = subprocess.run([shell, "-ilc", f"printf '\\0{marker}\\0'; env -0"], capture_output=True,
                             timeout=15, stdin=subprocess.DEVNULL, cwd=HOME).stdout
        tail = out.split(f"\0{marker}\0".encode(), 1)
        if len(tail) == 2:
            for item in tail[1].split(b"\0"):
                k, sep, v = item.decode(errors="replace").partition("=")
                if sep and k and k not in ("PWD", "OLDPWD", "SHLVL", "_"):
                    env[k] = v
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"bots: couldn't read the shell environment: {e}", file=sys.stderr)
    _ENV = env
    return env


def which(cmd):
    return shutil.which(cmd, path=agent_env().get("PATH"))


def load_state():
    try:
        return json.load(open(STATE_FILE))
    except (OSError, ValueError):
        return {}


def save_state(st):
    try:
        os.makedirs(os.path.dirname(STATE_FILE), exist_ok=True)
        with open(STATE_FILE + ".tmp", "w") as f:
            json.dump(st, f, indent=1)
        os.replace(STATE_FILE + ".tmp", STATE_FILE)
    except OSError:
        pass


def describe(name, raw, extra=()):
    """What a tool is about to do, in a few lines: the command, the file, the start of what it
    writes. For the approval popup."""
    lines = []
    if isinstance(raw, dict):
        for k in ("command", "cmd"):
            if raw.get(k):
                lines.append(f"$ {raw[k]}")
        for k in ("file_path", "path", "filename", "url", "pattern", "query"):
            if raw.get(k) and str(raw[k]) not in lines:
                lines.append(str(raw[k]))
        for k in ("content", "new_string", "new_text", "text"):
            if isinstance(raw.get(k), str) and raw[k].strip():
                lines.append(raw[k].strip()[:300])
                break
    lines += [x for x in extra if x]
    if not lines and raw:
        lines.append(json.dumps(raw, ensure_ascii=False)[:300])
    return ("\n".join(lines))[:700]


def plain(text):
    """Markdown off for a small screen: no **, #, backticks or list bullets."""
    text = re.sub(r"```[a-zA-Z0-9]*\n?", "", text)
    text = re.sub(r"\*\*(.+?)\*\*|__(.+?)__", lambda m: m.group(1) or m.group(2), text)
    text = re.sub(r"(?m)^#{1,6}\s*", "", text)
    text = re.sub(r"(?m)^\s*[-*•]\s+", "· ", text)
    text = text.replace("`", "")
    return re.sub(r"\n{3,}", "\n\n", text)


def short_model(m):
    m = (m or "").split(":")[-1].split("/")[-1]
    return m[:28]


# ------------------------------------------------------------------ backends

class Backend:
    """One bot's connection. `events` gets ("think", detail) / ("say", chunk) / ("done", None)
    / ("error", message) / ("model", name)."""

    def __init__(self, bot, events, ask):
        self.bot, self.events, self.ask = bot, events, ask
        self.stderr = deque(maxlen=12)

    def argv(self, cmd):
        if self.bot.get("host"):
            return ["ssh", "-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", self.bot["host"], shlex.join(cmd)]
        return cmd

    def drain_stderr(self, proc):
        for raw in proc.stderr:
            line = raw.decode(errors="replace") if isinstance(raw, bytes) else raw
            if line.strip():
                self.stderr.append(line.strip())

    def why(self, fallback):
        text = " ".join(self.stderr)
        if "ermission denied" in text or "Could not resolve" in text or "timed out" in text.lower():
            return f"Can't reach {self.bot.get('host')} over ssh."
        return (self.stderr[-1] if self.stderr else fallback)[:160]


class Acp(Backend):
    """Agent Client Protocol over stdio: one long-lived session."""

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.proc = None
        self.sid = saved.get("session")
        self.fresh = False
        self.nid = 0
        self.waiting = {}
        self.lock = threading.Lock()
        self.caps = {}
        self.auth = []
        self.ready = threading.Event()
        self.error = ""

    def send(self, obj):
        data = json.dumps(obj) + "\n"
        with self.lock:
            self.proc.stdin.write(data.encode())
            self.proc.stdin.flush()

    def call(self, method, params, timeout=90):
        self.nid += 1
        i = self.nid
        ev = threading.Event()
        self.waiting[i] = [ev, None]
        self.send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
        if not ev.wait(timeout):
            self.waiting.pop(i, None)
            raise TimeoutError(f"{method} took too long")
        msg = self.waiting.pop(i)[1] or {}
        if "error" in msg:
            e = msg["error"]
            raise RuntimeError(f"{e.get('message', 'error')}{': ' + str(e['data']) if e.get('data') else ''}")
        return msg.get("result") or {}

    def alive(self):
        return self.proc is not None and self.proc.poll() is None

    def start(self, authenticate=False):
        """Start the agent and open (or resume) the session. Raises with a readable reason."""
        cmd = self.bot["command"]
        if not self.bot.get("host") and not which(cmd[0]):
            raise RuntimeError(f"{cmd[0]} isn't installed on this Mac.")
        self.proc = subprocess.Popen(self.argv(cmd), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, cwd=self.bot["cwd"], env=agent_env())
        threading.Thread(target=self.reader, daemon=True).start()
        threading.Thread(target=self.drain_stderr, args=(self.proc,), daemon=True).start()
        try:
            init = self.call("initialize", {
                "protocolVersion": 1,
                "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False},
                "clientInfo": {"name": "perch", "version": "0.1"}}, 60)
        except (TimeoutError, RuntimeError, OSError) as e:
            raise RuntimeError(self.why(str(e)))
        self.caps = init.get("agentCapabilities") or {}
        self.auth = init.get("authMethods") or []
        if authenticate and self.auth:
            try:
                self.call("authenticate", {"methodId": self.auth[0]["id"]}, 30)
            except (RuntimeError, TimeoutError) as e:
                raise RuntimeError(FIXES.get(self.bot["kind"], f"Couldn't sign in: {e}"))
        self.open_session()

    def open_session(self, new=False):
        params = {"cwd": self.bot["cwd"], "mcpServers": []}
        res = None
        if self.sid and not new:
            sess = self.caps.get("sessionCapabilities") or {}
            for method in (["session/resume"] if "resume" in sess else []) + (["session/load"] if self.caps.get("loadSession") else []):
                try:
                    res = self.call(method, dict(params, sessionId=self.sid), 120)
                    self.fresh = False
                    break
                except (RuntimeError, TimeoutError):
                    res = None
        if res is None:
            try:
                res = self.call("session/new", params, 120)
            except RuntimeError as e:
                if "uth" in str(e) and self.bot["kind"] in FIXES:
                    raise RuntimeError(FIXES[self.bot["kind"]])
                raise
            self.sid = res.get("sessionId")
            self.fresh = True
        model = ((res.get("models") or {}).get("currentModelId")) or ""
        if model:
            self.events(("model", short_model(model)))

    def reader(self):
        for raw in self.proc.stdout:
            try:
                m = json.loads(raw)
            except ValueError:
                continue
            if "id" in m and "method" not in m:
                slot = self.waiting.get(m["id"])
                if slot:
                    slot[1] = m
                    slot[0].set()
            elif m.get("method") == "session/request_permission":
                threading.Thread(target=self.permission, args=(m,), daemon=True).start()
            elif "id" in m:
                self.send({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "not supported by Perch"}})
            elif m.get("method") == "session/update" and self.busy:
                self.update((m.get("params") or {}).get("update") or {})
        self.events(("exit", None))

    busy = False

    def update(self, u):
        kind = u.get("sessionUpdate")
        text = (u.get("content") or {}).get("text", "") if isinstance(u.get("content"), dict) else ""
        if kind == "agent_message_chunk" and text:
            self.events(("say", text))
        elif kind == "agent_thought_chunk":
            self.events(("think", "Thinking…"))
        elif kind == "tool_call":
            self.events(("think", u.get("title") or "Using a tool…"))
        elif kind == "plan":
            self.events(("think", "Planning…"))

    def permission(self, m):
        p = m.get("params") or {}
        opts = p.get("options") or []
        call = p.get("toolCall") or {}
        title = call.get("title") or "Use a tool?"
        extra = []
        for c in call.get("content") or []:
            if c.get("type") == "diff":
                extra += [c.get("path") or "", (c.get("newText") or "").strip()[:300]]
            elif c.get("type") == "content":
                extra.append(((c.get("content") or {}).get("text") or "").strip()[:300])
        extra += [loc.get("path", "") for loc in call.get("locations") or [] if loc.get("path") not in extra]
        labels = [o.get("name") or o.get("optionId") for o in opts][:4] or ["Allow", "Deny"]
        choice = self.ask(title[:90], describe(call.get("kind", ""), call.get("rawInput"), extra), labels)
        picked = next((o for o in opts if (o.get("name") or o.get("optionId")) == choice), None)
        if picked is None:  # dismissed or no answer: refuse, but keep the turn going
            picked = next((o for o in opts if str(o.get("kind", "")).startswith("reject")), None)
        outcome = {"outcome": "selected", "optionId": picked["optionId"]} if picked else {"outcome": "cancelled"}
        self.send({"jsonrpc": "2.0", "id": m["id"], "result": {"outcome": outcome}})

    def prompt(self, text):
        blocks = [{"type": "text", "text": text}]
        if self.fresh and self.bot.get("brief", True):
            blocks.insert(0, {"type": "text", "text": BRIEF})
        self.fresh = False
        self.busy = True
        try:
            res = self.call("session/prompt", {"sessionId": self.sid, "prompt": blocks}, 900)
            if res.get("stopReason") not in (None, "end_turn", "cancelled"):
                self.events(("note", f"Stopped: {res.get('stopReason')}"))
        finally:
            self.busy = False
        self.events(("done", None))

    def cancel(self):
        if self.alive() and self.sid:
            try:
                self.send({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": self.sid}})
            except OSError:
                pass

    def stop(self):
        if self.alive():
            self.proc.terminate()
        self.proc = None


class Claude(Backend):
    """Claude Code CLI: one run per message, resumed by session id."""

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.sid = saved.get("session")
        self.proc = None

    def alive(self):
        return which("claude") is not None or bool(self.bot.get("host"))

    def start(self, authenticate=False):
        if not self.alive():
            raise RuntimeError("claude isn't installed on this Mac.")

    def open_session(self, new=False):
        if new:
            self.sid = None

    def approvals(self):
        """An MCP config that gives Claude Code Perch's approval tool, so its permission prompts
        pop up on the Car Thing instead of being refused (claude -p can't ask otherwise)."""
        path = os.path.join(self.bot["cwd"], "perch-approvals.json")
        server = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mcp", "perch_mcp.py")
        cfg = {"mcpServers": {"perch": {"command": sys.executable, "args": [os.path.abspath(server)],
                                        "env": {"PERCH_MCP_APPROVE": "1", "PERCH_MCP_LABEL": self.bot["name"]}}}}
        try:
            with open(path, "w") as f:
                json.dump(cfg, f, indent=1)
        except OSError:
            return []
        return ["--mcp-config", path, "--permission-prompt-tool", "mcp__perch__approve_tool"]

    def prompt(self, text):
        cmd = ["claude", "-p", text, "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
        if self.sid:
            cmd += ["--resume", self.sid]
        if not self.bot.get("host"):
            cmd += self.approvals()
        if self.bot.get("brief", True):
            cmd += ["--append-system-prompt", BRIEF.strip("()")]
        self.proc = subprocess.Popen(self.argv(cmd), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, cwd=self.bot["cwd"], env=agent_env())
        threading.Thread(target=self.drain_stderr, args=(self.proc,), daemon=True).start()
        failed = ""
        for raw in self.proc.stdout:
            try:
                m = json.loads(raw)
            except ValueError:
                continue
            t = m.get("type")
            if m.get("session_id"):
                self.sid = m["session_id"]
            if t == "stream_event":
                e = m.get("event") or {}
                d = e.get("delta") or {}
                if d.get("type") == "text_delta":
                    self.events(("say", d.get("text", "")))
                elif d.get("type") == "thinking_delta":
                    self.events(("think", "Thinking…"))
                elif e.get("type") == "content_block_start" and (e.get("content_block") or {}).get("type") == "tool_use":
                    self.events(("think", f"Using {e['content_block'].get('name', 'a tool')}…"))
            elif t == "result" and (m.get("is_error") or m.get("subtype") != "success"):
                failed = str(m.get("result") or m.get("subtype"))
            elif t == "result" and "Failed to authenticate" in str(m.get("result", "")):
                failed = str(m["result"])
        self.proc.wait()
        if "authenticate" in failed.lower() or "login" in failed.lower():
            self.events(("error", FIXES["claude"]))
        elif failed or (self.proc.returncode and self.proc.returncode > 0 and self.proc.returncode != 143):
            self.events(("error", (failed or self.why("Claude Code stopped"))[:160]))
        self.events(("done", None))

    def cancel(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()

    def stop(self):
        self.cancel()


class Command(Backend):
    """Any CLI: the message goes in as {text} (or on stdin), the answer comes out on stdout."""

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.proc = None

    def alive(self):
        return True

    def start(self, authenticate=False):
        cmd = self.bot["command"]
        if not cmd:
            raise RuntimeError("Set command = [...] for this bot in bots.toml.")
        if not self.bot.get("host") and not which(cmd[0]):
            raise RuntimeError(f"{cmd[0]} isn't installed on this Mac.")

    def open_session(self, new=False):
        pass

    def prompt(self, text):
        cmd = [a.replace("{text}", text) for a in self.bot["command"]]
        stdin = None if any("{text}" in a for a in self.bot["command"]) else subprocess.PIPE
        self.proc = subprocess.Popen(self.argv(cmd), stdin=stdin, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     cwd=self.bot["cwd"], env=agent_env())
        threading.Thread(target=self.drain_stderr, args=(self.proc,), daemon=True).start()
        if stdin:
            self.proc.stdin.write(text.encode())
            self.proc.stdin.close()
        while True:
            chunk = self.proc.stdout.read1(512) if hasattr(self.proc.stdout, "read1") else self.proc.stdout.read(512)
            if not chunk:
                break
            self.events(("say", chunk.decode(errors="replace")))
        self.proc.wait()
        if self.proc.returncode not in (0, -15, 143):
            self.events(("error", self.why(f"exited with {self.proc.returncode}")))
        self.events(("done", None))

    def cancel(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()

    def stop(self):
        self.cancel()


TRANSPORTS = {"acp": Acp, "claude": Claude, "command": Command}


# ------------------------------------------------------------------ the bots

def load_bots():
    raw = []
    if tomllib and os.path.exists(CONFIG):
        try:
            with open(CONFIG, "rb") as f:
                raw = tomllib.load(f).get("bot", [])
        except (OSError, ValueError) as e:
            print(f"bots: {CONFIG}: {e}", file=sys.stderr)
    if not raw:
        raw = [{"name": "Hermes", "kind": "hermes"}, {"name": "Claude", "kind": "claude"}, {"name": "Grok", "kind": "grok"}]
        raw = [b for b in raw if which(KINDS[b["kind"]]["command"][0])]
    bots = []
    for i, b in enumerate(raw):
        kind = b.get("kind", "command")
        spec = KINDS.get(kind, KINDS["command"])
        bot = dict(b)
        bot["kind"] = kind
        bot["name"] = b.get("name") or spec["about"]
        bot["transport"] = spec["transport"]
        bot["command"] = list(b.get("command") or spec["command"])
        bot["about"] = b.get("about") or spec["about"] + (f" on {b['host']}" if b.get("host") else "")
        bot["color"] = b.get("color") or COLORS[i % len(COLORS)]
        cwd = os.path.expanduser(b.get("cwd") or (HOME if spec["transport"] != "claude"
                                                    else f"~/.config/perch/bots/{re.sub(r'[^a-z0-9]+', '-', bot['name'].lower())}"))
        os.makedirs(cwd, exist_ok=True)
        bot["cwd"] = cwd
        bots.append(bot)
    return bots


class Bot:
    def __init__(self, cfg, app):
        self.cfg, self.app = cfg, app
        self.state = "idle"
        self.said = ""
        self.reply = ""
        self.detail = ""
        self.model = ""
        self.history = []  # (who, text, epoch)
        self.backend = None
        self.busy = False
        self.used = time.time()
        self.starting = False
        self.speaker = None
        saved = app.saved.get(cfg["name"], {})
        self.history = [tuple(h) for h in saved.get("history", [])][-40:]
        if self.history and self.history[-1][0] != "you":
            self.reply = self.history[-1][1]
            prev = next((h for h in reversed(self.history[:-1]) if h[0] == "you"), None)
            self.said = prev[1] if prev else ""

    # -- lifecycle
    def ensure(self, authenticate=False):
        """Start the backend in the background (the face shows "Waking up…")."""
        if self.starting or (self.backend and self.backend.alive() and self.state != "error"):
            return
        self.starting = True
        self.state, self.detail = "starting", ""
        self.app.dirty()

        def run():
            saved = self.app.saved.get(self.cfg["name"], {})
            cls = TRANSPORTS[self.cfg["transport"]]
            be = cls(self.cfg, self.event, self.app.ask_on_device, saved)
            try:
                be.start(authenticate)
                self.backend = be
                self.state = "idle"
                self.remember()
            except Exception as e:  # noqa: BLE001 - any failure is shown on the face
                be.stop() if hasattr(be, "stop") else None
                self.backend = None
                self.state, self.reply, self.detail = "error", str(e)[:200], ""
            self.starting = False
            self.app.dirty()
        threading.Thread(target=run, daemon=True).start()

    def remember(self):
        entry = self.app.saved.setdefault(self.cfg["name"], {})
        sid = getattr(self.backend, "sid", None)
        if sid:
            entry["session"] = sid
        entry["history"] = [list(h) for h in self.history[-40:]]
        save_state(self.app.saved)

    def stop(self):
        if self.backend:
            self.backend.stop()
        self.backend = None
        if self.state != "error":
            self.state = "idle"

    # -- talking to it
    def ask(self, text):
        text = text.strip()
        if not text:
            return
        if self.busy:
            self.app.flash(f"{self.cfg['name']} is still busy: press to stop it")
            return
        if not self.backend or self.state in ("error", "starting"):
            if self.state != "starting":
                self.ensure()
            threading.Thread(target=self.ask_when_ready, args=(text,), daemon=True).start()
            return
        self.busy, self.used = True, time.time()
        self.said, self.reply, self.detail = text, "", ""
        self.state = "thinking"
        self.history.append(("you", text, time.time()))
        self.app.dirty()

        def run():
            try:
                self.backend.prompt(text)
            except Exception as e:  # noqa: BLE001
                self.event(("error", str(e)[:200]))
                self.event(("done", None))
        threading.Thread(target=run, daemon=True).start()

    def ask_when_ready(self, text):
        for _ in range(240):
            if self.state == "idle" and self.backend:
                return self.ask(text)
            if self.state == "error" and not self.starting:
                return
            time.sleep(0.5)

    def event(self, ev):
        kind, val = ev
        if kind == "think":
            if self.state != "talking":
                self.state, self.detail = "thinking", val
        elif kind == "say":
            self.state, self.detail = "talking", ""
            self.reply += val
        elif kind == "model":
            self.model = val
        elif kind == "note":
            self.detail = val
        elif kind == "error":
            self.state, self.reply = "error", val
        elif kind == "exit":
            if self.busy:
                self.state, self.reply = "error", (self.backend.why("It stopped.") if self.backend else "It stopped.")
            self.backend = None
            self.busy = False
        elif kind == "done":
            self.busy = False
            self.used = time.time()
            if self.reply.strip() and self.state != "error":
                self.history.append(("bot", plain(self.reply).strip(), time.time()))
            if self.state != "error":
                self.state = "idle"
                if self.cfg.get("speak") and self.reply.strip():
                    self.speak(plain(self.reply))
            self.remember()
        self.app.dirty()

    def speak(self, text):
        cmd = ["say"] + (["-v", self.cfg["voice"]] if self.cfg.get("voice") else []) + [text[:1500]]
        try:
            self.speaker = subprocess.Popen(cmd, env=agent_env())
        except OSError:
            return
        self.state = "talking"

        def wait(proc):
            proc.wait()
            if self.speaker is proc and self.state == "talking":
                self.state = "idle"
                self.app.dirty()
        threading.Thread(target=wait, args=(self.speaker,), daemon=True).start()

    def stop_talking(self):
        """Press while it works: stop the turn (and any speech)."""
        if self.speaker and self.speaker.poll() is None:
            self.speaker.terminate()
        if self.busy and self.backend:
            self.backend.cancel()
        if self.state == "talking" and not self.busy:
            self.state = "idle"
        self.app.dirty()

    def new_conversation(self):
        self.stop_talking()
        self.said = self.reply = self.detail = ""
        self.history = []
        entry = self.app.saved.setdefault(self.cfg["name"], {})
        entry.pop("session", None)
        entry["history"] = []
        save_state(self.app.saved)
        if self.backend:
            be = self.backend

            def run():
                try:
                    be.open_session(new=True)
                    self.remember()
                except Exception as e:  # noqa: BLE001
                    self.state, self.reply = "error", str(e)[:200]
                self.app.dirty()
            threading.Thread(target=run, daemon=True).start()
        self.app.dirty()


class App:
    def __init__(self):
        self.p = Perch("bots")
        self.saved = load_state()
        self.bots = [Bot(c, self) for c in load_bots()]
        self.sel = min(self.saved.get("_sel", 0), max(0, len(self.bots) - 1))
        self.visible = False
        self.listening = False
        self.listen_at = 0.0
        self._dirty = threading.Event()
        self.log_items = []
        self.p.on("input", self.on_input)
        self.p.on("visible", self.on_visible)
        self.p.on("voice", self.on_voice)
        self.p.on("mic", self.on_mic)

    def cur(self):
        return self.bots[self.sel] if self.bots else None

    def dirty(self):
        self._dirty.set()

    def flash(self, text):
        self.p.notify(text, tone="warn", keep=False)

    def ask_on_device(self, title, detail, options):
        """A tool approval from the bot on screen (or any bot): the answer, or None."""
        b = self.cur()
        d = self.p.ask(title, detail, options, source=b.cfg["name"] if b else "Bots", timeout=300)
        return d

    def widget(self):
        b = self.cur()
        if not b:
            return w.text("bot", "Bots", "No bots found. Install Hermes, Claude Code or Grok, or list yours in ~/.config/perch/bots.toml.")
        state = "listening" if (self.listening and not b.busy and b.state in ("idle", "error")) else b.state
        sub = b.detail if state == "thinking" and b.detail else (f"You: {b.said}" if b.said else "")
        reply = plain(b.reply)
        roster = [{"label": x.cfg["name"], "sub": x.cfg["about"] + (f" · {x.model}" if x.model else ""), "tone": x.cfg["color"]}
                  for x in self.bots]
        d = {"id": "bot", "kind": "bot", "label": b.cfg["name"], "tone": b.cfg["color"], "state": state,
             "sub": sub[:200], "text": reply[-1200:] if state == "talking" else reply[:1200],
             "items": roster, "sel": self.sel}
        if LAYOUT == "split":
            # the conversation beside the face: the last exchanges, and what it's doing right now
            lines = [{"label": "you" if who == "you" else "bot", "sub": plain(text)[:500]} for who, text, _ in b.history[-10:]]
            if state == "thinking" and b.detail:
                lines.append({"label": "tool", "sub": b.detail[:200]})
            d["lines"] = lines or [{"label": "tool", "sub": f"{b.cfg['name']} is ready. Hold Back and talk."}]
        return d

    def render(self, full=False):
        if full:
            self.p.screen("main", [self.widget()], title="Bots", cols=1, rows=1, knob="capture", swipe="capture", voice=True)
        else:
            self.p.patch("main", self.widget())

    def switch(self, d):
        if len(self.bots) < 2:
            return
        self.sel = (self.sel + d) % len(self.bots)
        self.saved["_sel"] = self.sel
        save_state(self.saved)
        if self.visible:
            self.cur().ensure()
        self.dirty()

    # -- the conversation screen
    def open_log(self):
        b = self.cur()
        items = [{"label": "New conversation", "sub": f"Start fresh with {b.cfg['name']}", "tone": "accent"}]
        self.log_items = [None]
        for who, text, at in reversed(b.history[-30:]):
            items.append({"label": text.replace("\n", " ")[:90], "sub": ("You" if who == "you" else b.cfg["name"])
                          + time.strftime("  ·  %H:%M", time.localtime(at))})
            self.log_items.append(text)
        self.p.screen("log", [w.menu("m", items, empty="Nothing yet")], title=b.cfg["name"], cols=1, rows=1, hidden=True)
        self.p.show("log")

    def open_message(self, text):
        import textwrap
        lines = []
        for para in text.split("\n"):
            lines += textwrap.wrap(para, 52) or [""]
        items = [{"label": line or " "} for line in lines[:120]]
        self.p.screen("read", [w.menu("m", items)], title=self.cur().cfg["name"], cols=1, rows=1, hidden=True)
        self.p.show("read")

    # -- events from the device
    def on_visible(self, msg):
        self.visible = msg.get("screen") == "main"
        if self.visible and self.cur():
            self.cur().ensure()

    def on_input(self, ev):
        scr, kind = ev.get("screen"), ev.get("kind")
        b = self.cur()
        if scr == "main" and b:
            if kind in ("knob", "swipe"):
                self.switch(1 if ev.get("value", 0) > 0 else -1)
            elif kind in ("press", "tap"):
                if b.busy or b.state == "talking":
                    b.stop_talking()
                elif b.state == "error":
                    b.ensure(authenticate=True)
                else:
                    self.open_log()
        elif scr == "log" and kind == "select" and b:
            i = ev.get("value", 0)
            if i == 0:
                b.new_conversation()
                self.p.show("main")
            elif 0 < i < len(self.log_items):
                self.open_message(self.log_items[i])

    def on_voice(self, msg):
        self.listening = False
        b = self.cur()
        if not b:
            return
        if msg.get("error"):
            b.detail = msg["error"]
        elif msg.get("text"):
            b.ask(msg["text"])
        self.dirty()

    def on_mic(self, msg):
        if self.visible:
            self.listening = bool(msg.get("on"))
            self.listen_at = time.time()
            self.dirty()

    # -- loop
    def run(self):
        self.render(full=True)
        last = 0.0
        while not self.p.closed:
            if self._dirty.wait(1.0):
                # coalesce streaming chunks into a few updates a second
                wait = 0.12 - (time.time() - last)
                if wait > 0:
                    time.sleep(wait)
                self._dirty.clear()
                self.render()
                last = time.time()
            if self.listening and time.time() - self.listen_at > 20:
                self.listening = False
                self.dirty()
            for b in self.bots:
                if b.backend and not b.busy and not self.visible and time.time() - b.used > IDLE_STOP_S:
                    b.stop()
        for b in self.bots:
            b.stop()


if __name__ == "__main__":
    App().run()
