#!/usr/bin/env python3
"""Perch as an MCP server: lets Claude (the desktop app, Claude Code, any MCP client) ask you
something on the Car Thing and get your answer back, by button or by voice, while you're
doing something else.

Claude Desktop (claude_desktop_config.json):
    "mcpServers": { "perch": { "command": "python3", "args": ["/path/to/perch/modules/mcp/perch_mcp.py"] } }
Claude Code:
    claude mcp add perch -- python3 /path/to/perch/modules/mcp/perch_mcp.py

Speaks MCP over stdio (newline-delimited JSON-RPC). Standard library only.
"""
import json
import os
import sys
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import HubUnavailable, Perch  # noqa: E402

VERSION = "0.3.0"
INSTRUCTIONS = (
    "Perch is the person's desk display (a Spotify Car Thing with a touchscreen, knob and microphone). "
    "Use ask_user when you need a decision or an answer from them and they may not be watching this "
    "window: it shows your question there and waits. Offer 2-4 short options when the answer is a "
    "choice; they can also reply by voice, which you get as text. Use notify_user for a heads-up "
    "that needs no answer (finished, blocked, something to look at later)."
)
TOOLS = [
    {
        "name": "ask_user",
        "description": "Ask the person a question on their Car Thing (Perch) and wait for the answer. "
                       "Returns the option they chose or their spoken reply as text. If they dismiss it "
                       "they'll answer here instead.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {"type": "string", "description": "The question, short (fits one line)."},
                "detail": {"type": "string", "description": "Context they need to decide; scrollable, keep it tight."},
                "options": {"type": "array", "items": {"type": "string"}, "maxItems": 4,
                            "description": "Up to 4 short button labels. Omit for a voice-only answer."},
                "timeout_s": {"type": "number", "description": "How long to wait (default 110)."},
            },
            "required": ["title"],
        },
    },
    {
        "name": "notify_user",
        "description": "Show a short note on the person's Car Thing (Perch). Doesn't wait.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": {"type": "string"},
                "detail": {"type": "string"},
                "tone": {"type": "string", "enum": ["", "ok", "warn", "err"]},
            },
            "required": ["title"],
        },
    },
]

# Claude Code's permission prompts, when it runs with --permission-prompt-tool mcp__perch__approve_tool
# (the Bots module does that). Only listed when PERCH_MCP_APPROVE=1, so other clients don't see it.
APPROVE = {
    "name": "approve_tool",
    "description": "Ask the person on their Car Thing whether a tool may run. Used as Claude Code's permission prompt tool.",
    "inputSchema": {
        "type": "object",
        "properties": {"tool_name": {"type": "string"}, "input": {"type": "object"}, "tool_use_id": {"type": "string"}},
        "required": ["tool_name", "input"],
    },
}
if os.environ.get("PERCH_MCP_APPROVE") == "1":
    TOOLS.append(APPROVE)

client = {"name": "", "label": os.environ.get("PERCH_MCP_LABEL") or "Claude", "open": "com.anthropic.claudefordesktop"}
out_lock = threading.Lock()


def send(obj):
    with out_lock:
        sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
        sys.stdout.flush()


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


def text_result(rid, text, error=False):
    send({"jsonrpc": "2.0", "id": rid, "result": {"content": [{"type": "text", "text": text}], "isError": error}})


def terminal_app():
    tp = os.environ.get("TERM_PROGRAM", "")
    return {"ghostty": "com.mitchellh.ghostty", "Apple_Terminal": "com.apple.Terminal", "iTerm.app": "com.googlecode.iterm2",
            "vscode": "com.microsoft.VSCode", "WarpTerminal": "dev.warp.Warp-Stable"}.get(tp, "")


def call(rid, name, args):
    try:
        p = Perch("claude", timeout=1.5)
    except HubUnavailable:
        if name == "approve_tool":
            text_result(rid, json.dumps({"behavior": "deny", "message": "Perch isn't running, so nobody could approve this."}))
            return
        text_result(rid, "Perch isn't running (perch-hub not reachable), so the question couldn't be shown. Ask here instead.", True)
        return
    try:
        if name == "approve_tool":
            tool, raw = args.get("tool_name", "a tool"), args.get("input") or {}
            d = p.ask(f"Use {tool}?", describe(tool, raw), ["Allow", "Deny"], client["label"], timeout=300)
            if d and d.get("choice") == "Allow":
                verdict = {"behavior": "allow", "updatedInput": raw}
            elif d and d.get("via") == "voice":
                verdict = {"behavior": "deny", "message": f"Denied on the Car Thing. They said: {d.get('text', '')}"}
            else:
                verdict = {"behavior": "deny", "message": "Denied on the Car Thing."}
            text_result(rid, json.dumps(verdict))
            return
        if name == "notify_user":
            p.notify(args.get("title", ""), args.get("detail", ""), tone=args.get("tone", ""))
            text_result(rid, "Shown on the Car Thing.")
            return
        opts = [str(o) for o in (args.get("options") or [])][:4] or ["OK"]
        timeout = float(args.get("timeout_s") or 110)
        d = p.ask(args.get("title", ""), args.get("detail", ""), opts, client["label"], timeout=timeout,
                  open=client["open"] or None, full=True)
        if d is None:
            text_result(rid, f"No answer on the Car Thing within {int(timeout)} s.")
        elif d["via"] == "voice":
            text_result(rid, f"They answered by voice (transcribed, may contain small errors): {d['text']}")
        elif d["via"] == "dismiss":
            text_result(rid, "They dismissed it on the Car Thing; they'll answer here.")
        elif d["via"] == "open":
            text_result(rid, "They're switching to this window to answer.")
        else:
            text_result(rid, f"They chose: {d['choice']}")
    finally:
        p.close()


def handle(msg):
    method, rid = msg.get("method"), msg.get("id")
    if method == "initialize":
        info = (msg.get("params") or {}).get("clientInfo") or {}
        client["name"] = info.get("name", "")
        if "code" in client["name"].lower():
            client["label"], client["open"] = "Claude Code", terminal_app()
        send({"jsonrpc": "2.0", "id": rid, "result": {
            "protocolVersion": (msg.get("params") or {}).get("protocolVersion", "2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "perch", "version": VERSION},
            "instructions": INSTRUCTIONS}})
    elif method == "tools/list":
        send({"jsonrpc": "2.0", "id": rid, "result": {"tools": TOOLS}})
    elif method == "tools/call":
        params = msg.get("params") or {}
        name, args = params.get("name"), params.get("arguments") or {}
        if name not in [t["name"] for t in TOOLS]:
            send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32602, "message": f"unknown tool {name}"}})
            return
        # questions can take minutes; keep answering other messages meanwhile
        threading.Thread(target=call, args=(rid, name, args), daemon=True).start()
    elif method == "ping":
        send({"jsonrpc": "2.0", "id": rid, "result": {}})
    elif rid is not None:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": f"no method {method}"}})


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            handle(json.loads(line))
        except Exception as e:  # never die on a bad message
            print(f"perch-mcp: {e!r}", file=sys.stderr)


if __name__ == "__main__":
    main()
