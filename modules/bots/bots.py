#!/usr/bin/env python3
"""Bots on the Car Thing: your agents side by side, each with a face that shows whether it's
idle, listening, thinking or talking.

  hold Back      talk to the bot on screen (push-to-talk)
  knob / swipe   the next or previous bot
  press          stop it while it works; otherwise its log: what it asked you, then the conversation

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

  [[bot]]
  kind = "herdr"               # every Claude Code and Codex session in Herdr, by its title
  apps = ["claude-code", "codex"]

  [[bot]]
  kind = "grokbot"             # your Bots in the Grok Bot app (it has no public API)
  via = "app"                  # app: through its window (Accessibility) | slack: through Slack
  bots = ["TARS"]              # or "all"; names as in the app's Bot list

  [[bot]]
  name = "TARS"
  kind = "slack"                    # any bot that answers in Slack: Grok Bot, Hermes, Claude...
  about = "Grok Bot"
  token_env = "PERCH_SLACK_TOKEN"   # a Slack user token (xoxp-...) that can post and read there
  channel = "C0123456789"           # where the Bot is: a channel or your DM with it
  bot_user = "U0123456789"          # the Bot's Slack user id: mentioned, and read back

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
    "grok": {"transport": "acp", "command": ["grok", "agent", "stdio"], "about": "Grok Build"},
    "claude": {"transport": "claude", "command": ["claude"], "about": "Claude Code"},
    "acp": {"transport": "acp", "command": [], "about": "ACP agent"},
    "command": {"transport": "command", "command": [], "about": "Command"},
    "herdr": {"transport": "herdr", "command": [], "about": "Herdr"},
    "grokbot": {"transport": "grokbot", "command": [], "about": "Grok Bot"},
    "slack": {"transport": "slack", "command": [], "about": "In Slack"},
    "ando": {"transport": "ando", "command": [], "about": "In Ando"},
}
FIXES = {
    "grok": "Grok Build isn't signed in. Run grok login in Terminal on the Mac, then press to try again.",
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
            # a plain ssh session doesn't read your profile: add the usual install folders
            remote = 'export PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"; exec ' + shlex.join(cmd)
            return ["ssh", "-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", "-o", "ServerAliveInterval=30",
                    self.bot["host"], remote]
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

    def session_cwd(self):
        """Where the agent works: on another machine its own home folder (or remote_cwd), since
        this Mac's folders don't exist there."""
        host = self.bot.get("host")
        if not host:
            return self.bot["cwd"]
        if self.bot.get("remote_cwd"):
            return self.bot["remote_cwd"]
        if not getattr(self, "remote_home", None):
            try:
                r = subprocess.run(["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", host, 'printf %s "$HOME"'],
                                   capture_output=True, text=True, timeout=20)
                self.remote_home = r.stdout.strip()
            except (OSError, subprocess.TimeoutExpired):
                self.remote_home = ""
        return self.remote_home or "/tmp"

    def open_session(self, new=False):
        params = {"cwd": self.session_cwd(), "mcpServers": []}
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


# ------------------------------------------------------------------ Herdr sessions

HC = os.environ.get("PERCH_HERDR_BIN") or shutil.which("herdr-core") or os.path.expanduser("~/.local/bin/herdr-core")
HERDR_APPS = {"claude-code": "Claude Code", "codex": "Codex"}
HERDR_COLORS = {"claude-code": "#e07a5f", "codex": "#c9ced6"}


def hc(*args, timeout=12):
    try:
        r = subprocess.run([HC, *args], capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return r.stdout if r.returncode == 0 else None


def hc_json(*args):
    try:
        return json.loads(hc(*args, "--json") or "{}")
    except ValueError:
        return {}


def herdr_sessions(apps):
    """Live agent sessions in Herdr: address, app, a name (its title, else where it runs)."""
    if not os.path.exists(HC):
        return []
    res = []
    for t in hc_json("ls").get("terminals", []):
        if t.get("agent") not in apps:
            continue
        info = hc_json("get", t["address"])
        where = (info.get("labels") or {}).get("where") or t.get("where") or ""
        folder = os.path.basename((t.get("cwd") or info.get("cwd") or "").rstrip("/"))
        # Codex titles read like "Complete console task | v3-console": keep the first part
        name = (info.get("title") or "").split(" | ")[0].strip()[:28] or (where.split(" / ")[-1] if where else folder) or t["address"]
        res.append({"addr": t["address"], "app": t["agent"], "name": name, "where": where or folder,
                    "status": (t.get("status") or "").lower(), "helper": bool(t.get("parent"))})
    return res


QUIET = ("done", "idle", "")


def herdr_rank(s):
    """Waiting for you first, then working, then the rest."""
    st = s.get("status", "")
    if st in QUIET:
        return 2
    return 0 if any(w in st for w in ("block", "wait", "ask", "input", "permission")) else 1


SPIN = re.compile(r"^\s*[✻✶✳✢✽✺*·]\s+\S.*(?:\bfor \d+[smh]|\bdone\b|\d+s\b)", re.I)
CHROME = re.compile(r"^\s*(?:[╭╰│┃▐▌⏵]|esc to interrupt|\? for shortcuts|new task\?|context left|auto mode)", re.I)


NOTICE = re.compile(r"^(?:[A-Z]\w*\(|Background command|Remote Control|Interrupted|Compacting|Conversation compacted)")


def herdr_answer(screen, sent):
    """The agent's answer on its screen: its last message after yours (the last ⏺ block in
    Claude Code, • in Codex), without tool calls, notices, spinners and the input box."""
    lines = screen.split("\n")
    key = re.sub(r"\s+", " ", sent.strip()).lower()[:24]
    start = None
    for i in range(len(lines) - 1, -1, -1):
        raw = lines[i].strip()
        if raw and raw[0] in "❯>›▌" and re.sub(r"\s+", " ", raw[1:].strip()).lower().startswith(key):
            start = i
            break
    if start is None:
        return ""
    # the turn ends at the "✻ … done" line or the input box's rule
    end = next((k for k in range(start + 1, len(lines)) if SPIN.match(lines[k]) or re.match(r"^\s*[─━]{6,}", lines[k])), len(lines))
    blocks, cur = [], None
    for line in lines[start + 1:end]:
        st = line.lstrip()
        if st.startswith(("⏺", "•")):
            cur = [st[1:].strip()]
            blocks.append(cur)
        elif cur is not None and not CHROME.match(line) and not st.startswith("⎿"):
            cur.append(line.rstrip())
    said = [b for b in blocks if b and b[0] and not NOTICE.match(b[0])]
    if not said:
        return ""
    text = "\n".join(said[-1])
    return re.sub(r"\n{3,}", "\n\n", text).strip()[:2400]


class Herdr(Backend):
    """A Claude Code or Codex session running in Herdr: your words are typed into it, and its
    answer is read off its screen once the turn is done. "New conversation" never clears it."""

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.addr = bot["addr"]
        self.stopped = False

    def status(self):
        st = hc_json("get", self.addr).get("status") or {}
        if not isinstance(st, dict):
            return str(st), ""
        return st.get("state") or "", st.get("msg") or ""

    def alive(self):
        return True

    def start(self, authenticate=False):
        if not os.path.exists(HC):
            raise RuntimeError("Herdr isn't installed on this Mac.")
        if hc_json("get", self.addr).get("state") != "live":
            raise RuntimeError("That Herdr session has ended.")

    def open_session(self, new=False):
        pass

    def prompt(self, text):
        self.stopped = False
        state, msg = self.status()
        if state == "working":
            self.events(("error", "It's in the middle of something. Wait for it, or press to stop it first."))
            return self.events(("done", None))
        if state == "blocked":
            self.events(("error", "It's waiting on a question: answer the popup, or in Herdr."))
            return self.events(("done", None))
        if hc("send", self.addr, text) is None:
            self.events(("error", "Herdr didn't take the message."))
            return self.events(("done", None))
        self.events(("think", "Working in Herdr"))
        t0, seen, last = time.time(), False, ""
        while not self.stopped and time.time() - t0 < 3600:
            time.sleep(1.5)
            state, msg = self.status()
            seen = seen or state == "working"
            if msg and msg != last:
                last = msg
                self.events(("think", msg[:200]))
            if state == "blocked":
                self.events(("say", "It stopped at a question: answer the popup on the Car Thing, or in Herdr."))
                return self.events(("done", None))
            if state in ("done", "idle", "error") and (seen or time.time() - t0 > 10):
                break
        screen = (hc_json("read", self.addr, "--lines", "300").get("text") or "")
        self.events(("say", herdr_answer(screen, text) or last or "Done."))
        self.events(("done", None))

    def cancel(self):
        self.stopped = True
        hc("interrupt", self.addr)

    def stop(self):
        self.stopped = True


# ------------------------------------------------------------------ Grok Bot

GROK_SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "grokbot.swift")
GROK_BIN = os.path.expanduser("~/Library/Caches/perch/bin/perch-grokbot")
GROK_CACHE = os.path.expanduser("~/.config/perch/grokbot-bots.json")


def grok_helper():
    """Build perch-grokbot once (and again when grokbot.swift changes)."""
    try:
        if os.path.getmtime(GROK_BIN) >= os.path.getmtime(GROK_SRC):
            return GROK_BIN
    except OSError:
        pass
    os.makedirs(os.path.dirname(GROK_BIN), exist_ok=True)
    r = subprocess.run(["swiftc", "-O", "-o", GROK_BIN, GROK_SRC], capture_output=True, text=True, timeout=600)
    if r.returncode != 0:
        raise RuntimeError("Can't build the Grok Bot helper (needs Xcode's command line tools).")
    return GROK_BIN


def grok_bots():
    """Your Bots, from the app's Bot list (cached, so the list survives the app being closed)."""
    try:
        r = subprocess.run([grok_helper(), "list"], capture_output=True, text=True, timeout=20)
        found = json.loads(r.stdout.strip().splitlines()[-1]) if r.stdout.strip() else None
        if isinstance(found, list):
            os.makedirs(os.path.dirname(GROK_CACHE), exist_ok=True)
            json.dump(found, open(GROK_CACHE, "w"))
            return found
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired):
        pass
    try:
        return json.load(open(GROK_CACHE))
    except (OSError, ValueError):
        return []


class GrokApp(Backend):
    """A Bot in the Grok Bot desktop app, through its window (Accessibility): picks the Bot,
    types your message into its Prompt box, and reads its reply from the conversation."""

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.proc = None

    def alive(self):
        return True

    def start(self, authenticate=False):
        grok_helper()

    def open_session(self, new=False):
        pass

    def prompt(self, text):
        self.proc = subprocess.Popen([grok_helper(), "send", self.bot["grok_name"], text], stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, text=True)
        threading.Thread(target=self.drain_stderr, args=(self.proc,), daemon=True).start()
        shown = ""
        for line in self.proc.stdout:
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("error"):
                self.events(("error", msg["error"]))
            elif msg.get("sent"):
                self.events(("think", "Sent: waiting for its reply"))
            elif "text" in msg:
                new = msg["text"]
                # the reply can be rewritten as it streams: send what's new, or start over
                self.events(("say", new[len(shown):] if new.startswith(shown) else "\n" + new))
                shown = new
        self.proc.wait()
        self.events(("done", None))

    def cancel(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()

    def stop(self):
        self.cancel()

    def voice(self, on):
        """Start or end a voice chat with this Bot in Grok Bot (its own button): you talk to it
        through the Mac's microphone and speakers. Returns what to show, or raises."""
        args = ["call", self.bot["grok_name"]] if on else ["hangup"]
        r = subprocess.run([grok_helper()] + args, capture_output=True, text=True, timeout=30)
        for line in r.stdout.splitlines():
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("error"):
                raise RuntimeError(msg["error"])
        if r.returncode:
            raise RuntimeError((r.stderr or "Grok Bot didn't answer").strip().splitlines()[-1])

    def mute(self):
        """Your mic in the voice chat, on or off. Returns whether it's muted now."""
        r = subprocess.run([grok_helper(), "mute"], capture_output=True, text=True, timeout=15)
        for line in r.stdout.splitlines():
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("error"):
                raise RuntimeError(msg["error"])
            if "muted" in msg:
                if msg.get("via") == "mac":
                    # Grok Bot's own control wasn't there: the Mac's mic level did it
                    self.events(("note", "Mic muted on the Mac" if msg["muted"] else ""))
                return bool(msg["muted"])
        raise RuntimeError("Grok Bot didn't say whether the mic is muted")


class GrokSlack(Backend):
    """A Bot (Grok Bot, or any app that answers in Slack): your message is posted where it is,
    mentioning it, and its replies in the thread (or the channel) come back."""

    API = "https://slack.com/api/"

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.token = bot.get("token") or agent_env().get(bot.get("token_env") or "PERCH_SLACK_TOKEN", "")
        self.stopped = False
        self.me = ""

    def call(self, method, **params):
        import urllib.parse
        import urllib.request
        data = urllib.parse.urlencode({k: v for k, v in params.items() if v is not None}).encode()
        req = urllib.request.Request(self.API + method, data=data, headers={"Authorization": f"Bearer {self.token}"})
        with urllib.request.urlopen(req, timeout=20) as r:
            res = json.loads(r.read())
        if not res.get("ok"):
            raise RuntimeError(f"Slack: {res.get('error', 'failed')}")
        return res

    def alive(self):
        return True

    def start(self, authenticate=False):
        if not self.token:
            raise RuntimeError("No Slack token: set token_env (or token) for this bot in bots.toml.")
        if not self.bot.get("channel"):
            raise RuntimeError("Set channel (where the Bot is) for this bot in bots.toml.")
        self.me = self.call("auth.test").get("user_id", "")

    def open_session(self, new=False):
        pass

    def theirs(self, m):
        if self.bot.get("bot_user"):
            return m.get("user") == self.bot["bot_user"]
        return m.get("user") != self.me and (m.get("bot_id") or m.get("subtype") == "bot_message")

    def prompt(self, text):
        self.stopped = False
        ch, who = self.bot["channel"], self.bot.get("bot_user")
        body = (f"<@{who}> " if who and self.bot.get("mention", True) else "") + text
        ts = self.call("chat.postMessage", channel=ch, text=body)["ts"]
        self.events(("think", "Posted in Slack: waiting for its reply"))
        t0, last, quiet = time.time(), "", time.time()
        while not self.stopped and time.time() - t0 < 1800:
            time.sleep(2.5)
            got = []
            try:
                got += self.call("conversations.replies", channel=ch, ts=ts, limit=50).get("messages", [])[1:]
                got += self.call("conversations.history", channel=ch, oldest=ts, limit=20).get("messages", [])
            except RuntimeError as e:
                self.events(("error", str(e)))
                break
            seen, parts = set(), []
            for m in sorted(got, key=lambda m: float(m.get("ts", 0))):
                if m.get("ts") in seen or m.get("ts") == ts or not self.theirs(m):
                    continue
                seen.add(m.get("ts"))
                parts.append(re.sub(r"<@[A-Z0-9]+>\s*", "", m.get("text", "")))
            reply = "\n\n".join(p for p in parts if p.strip())
            if reply != last:
                self.events(("say", reply[len(last):] if reply.startswith(last) else "\n" + reply))
                last, quiet = reply, time.time()
            elif last and time.time() - quiet > 15:
                break
        self.events(("done", None))

    def cancel(self):
        self.stopped = True

    def stop(self):
        self.stopped = True


class AndoAgent(Backend):
    """An agent in your Ando workspace (ando.so), wherever it runs: a direct message to it, and
    its answer there (in the DM or in a thread on your message)."""

    API = "https://api.ando.so/v1"

    def __init__(self, bot, events, ask, saved):
        super().__init__(bot, events, ask)
        self.key = bot.get("token") or agent_env().get(bot.get("token_env") or "PERCH_ANDO_KEY", "")
        self.stopped = False
        # the DM with the agent (kept like a session, so it's opened once)
        self.sid = saved.get("session")

    def call(self, method, path, body=None, params=None):
        import urllib.error
        import urllib.parse
        import urllib.request
        import uuid
        url = self.API + path + ("?" + urllib.parse.urlencode(params) if params else "")
        headers = {"x-api-key": self.key, "Accept": "application/json"}
        data = None
        if body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode()
        if method == "POST":
            headers["Idempotency-Key"] = uuid.uuid4().hex
        req = urllib.request.Request(url, data=data, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                raw = r.read()
            return json.loads(raw) if raw else {}
        except urllib.error.HTTPError as e:
            try:
                err = json.loads(e.read() or b"{}")
                msg = (err.get("error") or {}).get("message") if isinstance(err.get("error"), dict) else err.get("message") or err.get("error")
            except ValueError:
                msg = ""
            raise RuntimeError(f"Ando: {e.code} {msg or e.reason}".strip()) from None
        except urllib.error.URLError as e:
            raise RuntimeError(f"Ando: can't reach it ({e.reason})") from None

    @staticmethod
    def items(r):
        d = r.get("data") if isinstance(r.get("data"), dict) else {}
        return d.get("items") or r.get("items") or []

    @staticmethod
    def author(m):
        return m.get("author_workspace_membership_id") or m.get("authorWorkspaceMembershipId") or m.get("author_id") or ""

    def alive(self):
        return True

    def start(self, authenticate=False):
        if not self.key:
            raise RuntimeError("No Ando key: add one on Perch for Mac's Agents page (Through Ando).")
        if not self.bot.get("agent"):
            raise RuntimeError("Which Ando agent? Set agent (its id) for this bot in bots.toml.")

    def open_session(self, new=False):
        if new:
            self.sid = None

    def conversation(self):
        if not self.sid:
            r = self.call("POST", "/direct-conversations", {"member_ids": [self.bot["agent"]]})
            d = r.get("data") if isinstance(r.get("data"), dict) else r
            self.sid = d.get("conversation_id") or d.get("id")
            if not self.sid:
                raise RuntimeError("Ando didn't open a conversation with that agent")
        return self.sid

    def prompt(self, text):
        self.stopped = False
        try:
            cid = self.conversation()
            r = self.call("POST", f"/conversations/{cid}/messages", {"markdown_content": text})
        except RuntimeError as e:
            if self.sid and "404" in str(e):
                self.sid = None  # the DM went away: open a new one next time
            self.events(("error", str(e)))
            return self.events(("done", None))
        d = r.get("data") if isinstance(r.get("data"), dict) else {}
        mine, my_at = d.get("id", ""), d.get("created_at", "")
        self.events(("think", "Sent in Ando: waiting for its answer"))
        agent = self.bot["agent"]
        t0, last, quiet = time.time(), "", time.time()
        while not self.stopped and time.time() - t0 < 1800:
            time.sleep(2.5)
            try:
                got = self.items(self.call("GET", f"/conversations/{cid}/messages", params={"limit": 20}))
                if mine:
                    got += self.items(self.call("GET", f"/conversation-messages/{mine}/replies", params={"limit": 50}))
            except RuntimeError as e:
                self.events(("error", str(e)))
                break
            if not my_at:
                my_at = next((m.get("created_at", "") for m in got if m.get("id") == mine), "")
            seen, parts = set(), []
            for m in sorted(got, key=lambda m: m.get("created_at") or ""):
                if m.get("id") in seen or m.get("id") == mine or self.author(m) != agent:
                    continue
                if my_at and (m.get("created_at") or "") <= my_at:
                    continue
                seen.add(m.get("id"))
                parts.append(m.get("content") or "")
            reply = "\n\n".join(p for p in parts if p.strip())
            if reply != last:
                self.events(("say", reply[len(last):] if reply.startswith(last) else "\n" + reply))
                last, quiet = reply, time.time()
            elif last and time.time() - quiet > 15:
                break
        self.events(("done", None))

    def cancel(self):
        self.stopped = True

    def stop(self):
        self.stopped = True


TRANSPORTS = {"acp": Acp, "claude": Claude, "command": Command, "herdr": Herdr, "grokbot": GrokApp, "slack": GrokSlack, "ando": AndoAgent}


def expand(raw, keep=()):
    """[[bot]] entries that stand for several units (Herdr sessions, Grok Bots) become one
    entry per unit; the rest pass through. Herdr shows only the sessions that are working or
    waiting for you (`show = "all"` for every one), plus those in `keep` (keys of units you're
    talking to), and never its helpers unless `helpers = true`."""
    out = []
    for b in raw:
        kind = b.get("kind", "command")
        if kind == "herdr":
            apps = b.get("apps") or list(HERDR_APPS)
            show = b.get("show", "busy")
            found = [s for s in herdr_sessions(apps) if b.get("helpers") or not s.get("helper")]
            if show != "all":
                found = [s for s in found if s.get("status") not in QUIET or f"herdr:{s['addr']}" in keep]
            for s in sorted(found, key=herdr_rank):
                out.append({**b, "name": s["name"], "addr": s["addr"], "color": b.get("color") or HERDR_COLORS.get(s["app"]),
                            "about": f"{HERDR_APPS.get(s['app'], s['app'])} in Herdr · {s['where']}", "brief": False,
                            "key": f"herdr:{s['addr']}"})
        elif kind == "grokbot" and b.get("via", "app") == "app" and not b.get("name"):
            want = b.get("bots", "pinned")
            found = grok_bots()
            if want == "all":
                names = [x["name"] for x in found]
            elif want == "pinned":
                names = [x["name"] for x in found if x.get("pinned")]
            else:
                names = list(want)
            for n in names:
                out.append({**b, "name": n, "grok_name": n, "about": "Grok Bot", "key": f"grokbot:{n}"})
        elif kind == "grokbot":
            transport = "slack" if b.get("via") == "slack" else "grokbot"
            out.append({**b, "grok_name": b.get("grok_name") or b.get("name") or "", "transport": transport,
                        "about": b.get("about") or ("Grok Bot in Slack" if transport == "slack" else "Grok Bot")})
        else:
            out.append(b)
    # two units with one name would share a conversation: make them unique
    seen = {}
    for b in out:
        n = b.get("name") or ""
        if n and n in seen:
            seen[n] += 1
            b["name"] = f"{n} {seen[n]}"
        else:
            seen[n] = 1
    return out


# ------------------------------------------------------------------ the bots

def load_bots(keep=()):
    raw = []
    if tomllib and os.path.exists(CONFIG):
        try:
            with open(CONFIG, "rb") as f:
                raw = tomllib.load(f).get("bot", [])
        except (OSError, ValueError) as e:
            print(f"bots: {CONFIG}: {e}", file=sys.stderr)
    if not raw:
        raw = [{"name": "Hermes", "kind": "hermes"}, {"name": "Claude", "kind": "claude"}, {"name": "Grok Build", "kind": "grok"}]
        raw = [b for b in raw if which(KINDS[b["kind"]]["command"][0])]
        if os.path.exists(HC):
            raw.append({"kind": "herdr"})
    raw = expand(raw, keep)
    bots = []
    for i, b in enumerate(raw):
        kind = b.get("kind", "command")
        spec = KINDS.get(kind, KINDS["command"])
        bot = dict(b)
        bot["kind"] = kind
        bot["name"] = b.get("name") or spec["about"]
        bot["transport"] = b.get("transport") or spec["transport"]
        bot["command"] = list(b.get("command") or spec["command"])
        bot["about"] = b.get("about") or spec["about"] + (f" on {b['host']}" if b.get("host") else "")
        bot["color"] = b.get("color") or COLORS[i % len(COLORS)]
        cwd = os.path.expanduser(b.get("cwd") or (HOME if bot["transport"] != "claude"
                                                    else f"~/.config/perch/bots/{re.sub(r'[^a-z0-9]+', '-', bot['name'].lower())}"))
        os.makedirs(cwd, exist_ok=True)
        bot["cwd"] = cwd
        bots.append(bot)
    return bots


VOICE = object()  # the log menu's voice chat row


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
        # MUTE on the agent screen: don't read answers aloud for now (the bot's `speak` stays set)
        self.muted = False
        # a voice chat in the bot's own app (Grok Bot), through the Mac's mic and speakers
        self.calling = False
        self.mic_muted = False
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
    def ask(self, text, away=False):
        """Say `text` to it. `away`: said from another screen (a button held for this bot), so
        its answer comes back as a banner too."""
        text = text.strip()
        if not text:
            return
        if away:
            self.reply_away = True
        if self.busy:
            self.app.flash(f"{self.cfg['name']} is still busy: press to stop it")
            return
        if not self.backend or self.state in ("error", "starting"):
            if self.state != "starting":
                self.ensure()
            threading.Thread(target=self.ask_when_ready, args=(text, away), daemon=True).start()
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

    def ask_when_ready(self, text, away=False):
        for _ in range(240):
            if self.state == "idle" and self.backend:
                return self.ask(text, away)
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
            if getattr(self, "reply_away", False):
                # asked from another screen: the answer as a banner, unless you're looking at it
                self.reply_away = False
                if not (self.app.visible and self.app.cur() is self) and self.reply.strip():
                    self.app.p.notify(self.cfg["name"], plain(self.reply).strip()[:300], tone="" if self.state != "error" else "warn",
                                      source=self.cfg["name"])
            if self.calling and self.own_call():
                # on a call: the answer out loud, then your turn
                if self.state != "error" and self.reply.strip():
                    self.state = "idle"
                    self.speak(plain(self.reply), then=self.your_turn)
                else:
                    self.your_turn()
            elif self.state != "error":
                self.state = "idle"
                if self.cfg.get("speak") and not self.muted and self.reply.strip():
                    self.speak(plain(self.reply))
            self.remember()
        self.app.dirty()

    def speak(self, text, then=None):
        """Read `text` aloud on the Mac (the Car Thing has no speaker); `then` runs after."""
        cmd = ["say"] + (["-v", self.cfg["voice"]] if self.cfg.get("voice") else []) + [text[:1500]]
        try:
            self.speaker = subprocess.Popen(cmd, env=agent_env())
        except OSError:
            if then:
                then()
            return
        self.state = "talking"

        def wait(proc):
            proc.wait()
            if self.speaker is proc and self.state == "talking":
                self.state = "idle"
                self.app.dirty()
            if then and self.speaker is proc:
                then()
        threading.Thread(target=wait, args=(self.speaker,), daemon=True).start()

    # -- a call: hands free, your turn, its answer out loud, your turn again
    def own_call(self):
        """Perch's own call (the Grok Bot app has its own voice chat)."""
        return self.cfg.get("transport") != "grokbot"

    def your_turn(self):
        if self.calling and self.own_call() and not self.mic_muted and not self.busy:
            self.app.listen()

    def stop_talking(self):
        """Press while it works: stop the turn (and any speech)."""
        if self.speaker and self.speaker.poll() is None:
            self.speaker.terminate()
        if self.busy and self.backend:
            self.backend.cancel()
        if self.state == "talking" and not self.busy:
            self.state = "idle"
        self.app.dirty()

    def can_call(self):
        return True

    def voice_chat(self, on):
        """Start or end a call: the bot's own voice chat (Grok Bot's app), or Perch's: the Car
        Thing listens, the answer is read out on the Mac, and it listens again."""
        if self.own_call():
            self.calling, self.mic_muted = on, False
            if on:
                self.detail = "On a call: talk, and the answer comes out of the Mac"
                self.ensure()
                self.your_turn()
            else:
                self.detail = ""
                if self.speaker and self.speaker.poll() is None:
                    self.speaker.terminate()
                self.app.p.listen("main", stop=True)
            self.app.dirty()
            return
        def run():
            try:
                if not self.backend:
                    self.backend = TRANSPORTS[self.cfg["transport"]](self.cfg, self.event, self.app.ask_on_device, {})
                self.backend.voice(on)
                self.calling = on
                self.mic_muted = False
                self.detail = "Voice chat on the Mac: talk to it there" if on else ""
            except Exception as e:  # noqa: BLE001
                self.calling = False
                self.app.flash(str(e)[:120])
            self.app.dirty()
        threading.Thread(target=run, daemon=True).start()

    def toggle_mic(self):
        """In a voice chat: your mic off, or on again."""
        if self.calling and self.own_call():
            self.mic_muted = not self.mic_muted
            if not self.mic_muted and self.state in ("idle", "error"):
                self.your_turn()
            self.app.dirty()
            return
        def run():
            try:
                self.mic_muted = self.backend.mute()
            except Exception as e:  # noqa: BLE001
                self.app.flash(str(e)[:120])
            self.app.dirty()
        if self.calling and self.backend and hasattr(self.backend, "mute"):
            threading.Thread(target=run, daemon=True).start()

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

    def refresh(self):
        """Herdr sessions and Grok Bots come and go: keep units that are still there (and the one
        on screen while it works), add new ones."""
        # Herdr sessions you're talking to stay on the roster after they go quiet (half an hour)
        keep = {b.cfg.get("key") for b in self.bots if b.cfg.get("key") and (b.busy or (b.history and time.time() - b.used < 1800))}
        cur = self.cur()
        if cur and cur.cfg.get("key"):
            keep.add(cur.cfg["key"])
        try:
            fresh = load_bots(keep)
        except Exception as e:  # noqa: BLE001
            print(f"bots: refresh: {e}", file=sys.stderr)
            return
        cur = self.cur()
        have = {b.cfg["name"]: b for b in self.bots}
        names = [c["name"] for c in fresh]
        if names == list(have):
            return
        keep = []
        for c in fresh:
            keep.append(have.get(c["name"]) or Bot(c, self))
        if cur and cur.cfg["name"] not in names and cur.busy:
            keep.append(cur)
        for b in self.bots:
            if b not in keep:
                b.stop()
        self.bots = keep
        self.sel = self.bots.index(cur) if cur in self.bots else min(self.sel, max(0, len(self.bots) - 1))
        self.dirty()

    def dirty(self):
        self._dirty.set()

    def flash(self, text):
        self.p.notify(text, tone="warn", keep=False)

    def listen(self):
        """A call wants your next turn: the Car Thing's mic, ending when you stop talking."""
        self.listening, self.listen_at = True, time.time()
        self.p.listen("main", auto=True)
        self.dirty()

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
        sub = b.detail if (state == "thinking" or b.calling) and b.detail else (f"You: {b.said}" if b.said else "")
        reply = plain(b.reply)
        roster = [{"label": x.cfg["name"], "sub": x.cfg["about"] + (f" · {x.model}" if x.model else ""), "tone": x.cfg["color"]}
                  for x in self.bots]
        # the agent screens' MUTE key, for bots that read their answers aloud
        controls = (["mute"] + (["muted"] if b.muted else [])) if b.cfg.get("speak") else []
        # CALL for bots with a voice chat; in one, CANCEL ends it and the middle key is your mic
        if b.can_call():
            controls += ["call"] + (["calling"] if b.calling else []) + (["mic-muted"] if b.calling and b.mic_muted else [])
        d = {"id": "bot", "kind": "bot", "label": b.cfg["name"], "tone": b.cfg["color"], "state": state,
             "sub": sub[:200], "text": reply[-1200:] if state == "talking" else reply[:1200],
             "items": roster, "sel": self.sel, "controls": controls}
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
    def requests_of(self, b, n=30):
        """What this agent asked on the Car Thing and how it ended, newest first (the hub keeps
        the record in ~/.config/perch/requests.jsonl)."""
        name = b.cfg["name"].lower()
        coding = b.cfg.get("transport") in ("claude", "herdr") or b.cfg.get("kind") in ("claude", "grok", "herdr")
        out = []
        try:
            with open(os.path.expanduser("~/.config/perch/requests.jsonl")) as f:
                lines = f.readlines()[-400:]
        except OSError:
            return out
        for line in reversed(lines):
            try:
                r = json.loads(line)
            except ValueError:
                continue
            src = (r.get("source") or "").lower()
            if name in src or (coding and b.cfg.get("transport") == "claude" and src.startswith("claude code")):
                out.append(r)
                if len(out) >= n:
                    break
        return out

    def open_log(self):
        b = self.cur()
        items, self.log_items = [], []
        ended = {"withdrawn": "Answered at the computer", "dismiss": "Dismissed", "open": "Opened on the Mac",
                 "mac": "Answered on the Mac", "off": "Questions were off", "voice": "Answered by voice"}
        for r in self.requests_of(b):
            how = r.get("choice") or ended.get(r.get("via"), "No answer")
            items.append({"label": (r.get("title") or "A question")[:90],
                          "sub": how + time.strftime("  ·  %a %H:%M", time.localtime(r.get("at") or 0)),
                          "tone": "accent" if r.get("choice") else ""})
            body = (r.get("title") or "") + "\n\n" + (r.get("detail") or "") + f"\n\n→ {how}" + (f": {r['said']}" if r.get("said") else "")
            self.log_items.append(body)
        # its last word first, then the conversation
        for who, text, at in reversed(b.history[-30:]):
            items.append({"label": text.replace("\n", " ")[:90], "sub": ("You" if who == "you" else b.cfg["name"])
                          + time.strftime("  ·  %H:%M", time.localtime(at))})
            self.log_items.append(text)
        if b.can_call():
            items.append({"label": "End the voice chat" if b.calling else "Voice chat",
                          "sub": "In Grok Bot, through the Mac's microphone and speakers", "tone": "accent"})
            self.log_items.append(VOICE)
        empty = "No requests or messages yet" if b.cfg.get("transport") in ("claude", "herdr") else "Nothing said yet"
        self.p.screen("log", [w.menu("m", items, empty=empty)], title=f"{b.cfg['name']} · Log", cols=1, rows=1, hidden=True)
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
            elif kind == "tap" and "#" in (ev.get("widget") or ""):
                # the keys on a theme's own agent screen
                key = ev["widget"].split("#", 1)[1]
                if key in ("prev", "next"):
                    self.switch(-1 if key == "prev" else 1)
                elif key == "call":
                    if b.calling:
                        b.toggle_mic()
                    else:
                        b.voice_chat(True)
                elif key == "cancel" and b.calling:
                    b.voice_chat(False)
                elif key == "new":
                    b.new_conversation()
                elif key == "stop" and (b.busy or b.state == "talking"):
                    b.stop_talking()
                elif key == "log":
                    self.open_log()
                elif key == "mute":
                    b.muted = not b.muted
                    if b.muted and b.speaker and b.speaker.poll() is None:
                        b.speaker.terminate()
                    self.dirty()
            elif kind in ("press", "tap"):
                if b.busy or b.state == "talking":
                    b.stop_talking()
                elif b.state == "error":
                    b.ensure(authenticate=True)
                else:
                    self.open_log()
        elif scr == "log" and kind == "select" and b:
            i = ev.get("value", 0)
            if 0 <= i < len(self.log_items) and self.log_items[i] is VOICE:
                b.voice_chat(not b.calling)
                self.p.show("main")
            elif 0 <= i < len(self.log_items):
                self.open_message(self.log_items[i])

    def on_voice(self, msg):
        self.listening = False
        to = msg.get("to") or ""
        if to:
            # a button held for this bot, from any screen
            b = next((x for x in self.bots if x.cfg["name"] == to), None) or \
                next((x for x in self.bots if x.cfg["name"].lower() == to.lower()), None)
            if not b:
                self.flash(f"No bot called {to} on the Bots screen")
                return
        else:
            b = self.cur()
        if not b:
            return
        if b.calling and b.own_call() and not to and not (msg.get("text") or "").strip():
            # a call's turn with nothing said: the call is over
            b.voice_chat(False)
            self.flash(f"Call with {b.cfg['name']} ended: nothing heard")
        elif msg.get("error"):
            b.detail = msg["error"]
        elif msg.get("text"):
            b.ask(msg["text"], away=bool(to))
        self.dirty()

    def on_mic(self, msg):
        if self.visible:
            self.listening = bool(msg.get("on"))
            self.listen_at = time.time()
            self.dirty()

    # -- loop
    def watch_grok(self):
        """Keep the list of Grok Bots fresh for Perch for Mac's Agents page (it can't read the app's
        window itself without its own Accessibility permission)."""
        while not self.p.closed:
            grok_bots()
            self.p._closed.wait(300)

    def run(self):
        self.render(full=True)
        if os.path.exists("/Applications/Grok Bot.app"):
            threading.Thread(target=self.watch_grok, daemon=True).start()
        last = 0.0
        refreshed = time.time()
        while not self.p.closed:
            if time.time() - refreshed > 15 and any(b.cfg["kind"] in ("herdr", "grokbot") for b in self.bots) or \
                    (time.time() - refreshed > 60):
                refreshed = time.time()
                threading.Thread(target=self.refresh, daemon=True).start()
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
