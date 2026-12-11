#!/usr/bin/env python3
"""Claude Code hook -> Perch. Register it for these hook events (see README.md):

  PermissionRequest  the request appears on the Car Thing; knob / touch decide, a spoken reply
                     denies it and tells Claude what you said instead, Dismiss / Open
                     leave it to the normal prompt.
                     Hub not running, device unplugged, or no answer within PERCH_HOOK_TIMEOUT
                     (default 90 s) => no output => Claude Code shows its normal prompt.
  Notification       toast on the device ("Claude is waiting for your input" etc.)
  Stop               toast "Claude finished · <project>"

A hook must never wedge Claude Code: every failure path exits 0 silently.
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch  # noqa: E402

TIMEOUT = float(os.environ.get("PERCH_HOOK_TIMEOUT", "90"))


def terminal_app():
    """What the Open button should bring forward."""
    tp = os.environ.get("TERM_PROGRAM", "")
    if os.environ.get("HC_TERMINAL_ID"):
        return "dev.herdr.app"
    return {"ghostty": "com.mitchellh.ghostty", "Apple_Terminal": "com.apple.Terminal", "iTerm.app": "com.googlecode.iterm2",
            "vscode": "com.microsoft.VSCode", "WarpTerminal": "dev.warp.Warp-Stable"}.get(tp)


def describe(tool, inp):
    inp = inp or {}
    if tool == "Bash":
        cmd, desc = inp.get("command", ""), inp.get("description", "")
        return "Run Bash command?", cmd + (f"\n# {desc}" if desc else "")
    if tool in ("Edit", "MultiEdit", "Write", "NotebookEdit"):
        return ("Create file?" if tool == "Write" else "Edit file?"), inp.get("file_path") or inp.get("notebook_path", "")
    if tool == "WebFetch":
        return "Fetch web page?", inp.get("url", "")
    if tool == "WebSearch":
        return "Search the web?", inp.get("query", "")
    if tool.startswith("mcp__"):
        parts = tool.split("__")
        server, name = (parts[1], "__".join(parts[2:])) if len(parts) > 2 else (tool, "")
        return f"Use {server}: {name}?", json.dumps(inp, ensure_ascii=False)[:400]
    return f"Use {tool}?", json.dumps(inp, ensure_ascii=False)[:400]


def main():
    data = json.load(sys.stdin)
    event = data.get("hook_event_name", "")
    project = os.path.basename(data.get("cwd") or "") or "claude"
    source = f"Claude Code · {project}"
    p = Perch("claude-code", timeout=1.0)

    if event == "PermissionRequest":
        title, detail = describe(data.get("tool_name", ""), data.get("tool_input"))
        suggestions = data.get("permission_suggestions") or []
        options = ["Approve", "Deny"] + (["Always"] if suggestions else [])
        d = p.ask(title, detail, options, source, timeout=TIMEOUT, open=terminal_app(), full=True)
        if d is None or d["via"] in ("dismiss", "open", "off"):
            return  # answer it at the computer
        choice = d["choice"]
        if d["via"] == "voice":
            decision = {"behavior": "deny", "message": f"Not approved. The user said (on the Car Thing, by voice): {d['text']}"}
        elif choice == "Deny":
            decision = {"behavior": "deny", "message": "Denied on the Car Thing (Perch)."}
        else:
            decision = {"behavior": "allow"}
            if choice == "Always" and suggestions:
                decision["updatedPermissions"] = suggestions
        print(json.dumps({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}))
    elif event == "Notification":
        p.notify(data.get("message") or "Claude needs your attention", source, tone="accent")
    elif event == "Stop":
        last = (data.get("last_assistant_message") or "").strip().splitlines()
        p.notify(f"Claude finished · {project}", last[0][:120] if last else "", tone="ok")
    p.close()


if __name__ == "__main__":
    try:
        main()
    except BaseException:
        pass
    sys.exit(0)
