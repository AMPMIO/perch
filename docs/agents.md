# Agents

*Your agents ask; the knob answers.*

[← Perch](../README.md) · [All docs](README.md)

| | |
|---|---|
| ![An agent asks](img/screens/request.png) | ![Bots](img/screens/bots-idle.png) |

## Agents on the Car Thing

When an agent needs you, its question pops up on the Car Thing, so you can answer it without
leaving what's on your monitor.

| control | in a popup |
|---|---|
| knob | scrolls long text, then moves through the options |
| knob press / tap | picks the highlighted option |
| hold Back, or double-press it | answer by voice: you see the transcript for 3 s (press Back to cancel), then it goes to the agent |
| Back (short) or preset **1** | dismiss; the agent falls back to asking on the Mac |
| preset **2** | open the app that's asking |
| preset **3** | later: hide it for 10 minutes |
| preset **4** | next, when several are waiting |

### Claude (desktop app and Claude Code)

`modules/mcp/perch_mcp.py` is a small MCP server with two tools, `ask_user` (title, detail, up to
four options; returns the choice or your spoken reply) and `notify_user`. Connect it from the Mac
app's **Modules** page (it backs up the config it edits), or by hand:

```sh
claude mcp add --scope user perch -- python3 /path/to/perch/modules/mcp/perch_mcp.py
```

For the Claude desktop app, add it under `mcpServers` in
`~/Library/Application Support/Claude/claude_desktop_config.json` and restart Claude.

### Claude Code permission prompts

`modules/claude-code/perch-hook.py` handles `PermissionRequest` (Approve / Deny / Always on the
device, or a spoken reply that goes back to Claude as the reason for the denial),
`Notification` and `Stop`. If the hub isn't running, the device is unplugged or nobody answers in
90 s, it stays silent and Claude Code shows its usual prompt. **Agents → Claude → Claude Code: permission prompts →
Connect** adds it to `~/.claude/settings.json`, or by hand:

```json
{
  "hooks": {
    "PermissionRequest": [{ "hooks": [{ "type": "command", "timeout": 130,
      "command": "python3 /path/to/perch/modules/claude-code/perch-hook.py" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "timeout": 10,
      "command": "python3 /path/to/perch/modules/claude-code/perch-hook.py" }] }]
  }
}
```

### Herdr

`modules/herdr/herdr.py` watches the agents in [Herdr](https://herdr.dev) through its
`herdr-core` CLI. When one is blocked, its question and numbered choices pop up; a tap presses
that number in the agent's terminal, and a voice reply is typed into it, all in the background.
Put agent names in `PERCH_HERDR_DONE` (e.g. `"front desk,orchestrator"`) to also hear when they
finish a turn.

### Anything else

```sh
perch ask "Deploy to prod?" -o Deploy -o Wait --source CI --open https://ci.example.com
perch notify "Backup finished" --tone ok
```

`perch` (Perch for Mac installs it from the Agents page, as a link in `~/.local/bin` to
`sdk/python/perch_cli.py`) prints the answer; exit code 0 = answered,
2 = dismissed, opened on the Mac or questions switched off, 3 = timed out. `--json` gives
`{choice, index, via, text}`. From Python, `p.ask(..., full=True)` returns the same.

## Bots

![Hermes on the Car Thing](img/screens/bots-idle.png)

`modules/bots` puts your agents on the Car Thing, one face each. It smiles when it's ready,
its eyes go wide while you talk, dots circle while it thinks or uses a tool, and its mouth moves
as the answer streams in. Tap TALK (or hold Back) to talk to the one on screen, turn the knob or
swipe for the next, press to stop it mid-answer (or, when it's idle, to open its log).
`perch say "…"` types to it from the Mac.

| Thinking | Talking | Can't connect |
|---|---|---|
| ![](img/screens/bots-thinking.png) | ![](img/screens/bots-talking.png) | ![](img/screens/bots-error.png) |

Every theme draws the Bots screen its own way, in the places its Now Playing uses: the face
where the cover goes, the agent's name as the title, what it says under it, and the same keys
in the same slots. The knob picks the agent (the roster turns the same way the knob does). The
big middle key is TALK: tap it, speak, tap it again to send (Back works too: hold it while you
speak, or double-press it to keep listening). While you dictate, CANCEL (where Previous sits on
Now Playing) throws it away so you can start over. The rest are LOG, NEW, STOP and, for a bot
with `speak = true`, MUTE.

* **CALL** starts a call. With Grok Bot it's the app's own voice chat, through the Mac's
  microphone and speakers. With any other agent it's Perch's: the Car Thing listens, and your
  turn ends by itself when you stop talking; the answer is read out on the Mac (the Car Thing
  has no speaker, and a bot's `voice` picks macOS's voice), then the Car Thing listens again.
  Music stays paused for the whole call. In a call the middle key mutes your mic (Perch's calls
  wait for you to unmute before the next turn) and CANCEL (in red) hangs up; twelve seconds of
  saying nothing hangs up too.
* **LOG** lists what that agent asked you on the Car Thing and how each ended (approved, denied,
  answered at the computer), then the conversation, newest first. Tap one to read it whole. The
  hub keeps the record in `~/.config/perch/requests.jsonl`, on your Mac only.

In Phosphor it's a call on the field radio: the agents are stations round the knob and the
answer runs as subtitles; CANCEL takes NEW's place while you dictate and CALL takes STOP's when
there's nothing to stop.

With no config it finds Hermes, Claude Code and Grok on the Mac:

* **Hermes** and **Grok** speak ACP (the [Agent Client Protocol](https://agentclientprotocol.com)):
  each keeps one live session that survives restarts, and when the agent asks to use a tool the
  request pops up on the Car Thing with what it's about to do (the file, the command) to allow
  or deny. Hermes asks before it edits files or runs a command it thinks is risky; reading,
  searching and harmless commands go ahead.
* **Claude Code** runs once per message (`claude -p`) and resumes the same conversation. Its
  permission prompts come to the Car Thing too, through Perch's MCP server (`approve_tool`).
* Dismissing an approval (button 1), or no answer within five minutes, denies it.
* The first message of a conversation asks for short answers, since the screen is small
  (`brief = false` turns that off).

Perch for Mac's Agents page sets most of this up for you:

* **On other machines**: *Add a machine…* puts a Hermes or Claude Code that lives on another
  computer of yours (a VPS, a homelab) on the Bots screen, reached over ssh. Pick the machine
  from the ones ssh already knows (your `~/.ssh/config` and your Tailscale machines), or choose
  *A new machine…* and give its address, your user there and the port (*How to turn on SSH on
  that machine* walks you through it on a Mac or on Linux): Perch adds it to
  `~/.ssh/config` (backed up first) under a short name. *Let this Mac in…* then opens Terminal
  to copy this Mac's key to it (`ssh-copy-id`; it asks for that machine's password once, and
  makes a key first if this Mac has none). *Check the connection* says whether ssh gets in and
  the agent is there.
* **Grok Bot**: pick which of your Bots get a face from the dropdown; Perch talks to them
  through the Grok Bot app's window. CALL presses the app's own Start voice chat button, so you
  talk to the Bot through the Mac's microphone and speakers (the middle key mutes the app's mic,
  CANCEL ends the call; *Voice chat* in its log does the same).
* **Through Slack**: any bot that's a member of your Slack and answers when mentioned (a Grok
  Bot, a Hermes or Claude Slack app, your own). Perch posts your message where it is and reads
  its reply. One Slack user token (`chat:write` and the `history` scopes) serves them all.
* **Through Ando**: [Ando](https://ando.so) is a team chat where agents are members, each with
  its own inbox, whatever platform they run on. Save a personal API key from Ando (Studio,
  Developer, API keys) and switch on the agents in your workspace that should get a face. Perch
  talks to each in a direct message and reads its answer there, or in a thread on your message.
* **Herdr sessions**: only the sessions working or waiting for you are on the roster, so the
  knob stays short; one you've talked to stays half an hour after it goes quiet, and Herdr's
  helper sessions stay off. *Which sessions* switches to all of them.

Or list your own in `~/.config/perch/bots.toml`: an agent on another machine over ssh, a bot
in Slack, any ACP agent, or any CLI that takes a message and prints an answer.

```toml
[[bot]]
name = "House"
kind = "hermes"
host = "homelab"        # runs `hermes acp` there over ssh (key login)
color = "#6fcf97"

[[bot]]
name = "Scout"
kind = "slack"          # any bot that answers in Slack
about = "Grok Bot"
channel = "D0123ABCD"   # where it is: a channel, or your DM with it
bot_user = "U0123ABCD"  # its member id: mentioned, and read back
token_env = "PERCH_SLACK_TOKEN"

[[bot]]
name = "Atlas"
kind = "ando"           # an agent in your Ando workspace
agent = "wm_0123…"      # its workspace membership id (Perch for Mac fills it in)
token_env = "PERCH_ANDO_KEY"

[[bot]]
kind = "herdr"
show = "all"            # every session, not only working or waiting ones

[[bot]]
name = "Helper"
kind = "acp"            # any ACP agent
command = ["my-agent", "acp"]

[[bot]]
name = "Llama"
kind = "command"
command = ["ollama", "run", "llama3.2", "{text}"]
speak = true            # read answers aloud on the Mac (the Car Thing has no speaker)
```

perch-hub runs from launchd, which doesn't read your shell profile, so the module reads your
login shell's environment once (API keys, PATH) and hands it to the agents, as Terminal would.
A bot that can't start says why on its face (not signed in, not installed, host unreachable);
press to try again.
