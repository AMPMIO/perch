# Voice

*Hold Back and talk: answer agents, control music, dictate, take notes.*

[← Perch](../README.md) · [All docs](README.md)

## Push-to-talk

**Back** is the small round button below the knob. Hold it and talk until you let go, or
double-press it to keep listening until you press it once more. Music pauses while the mic is
on. Where your words go:

1. A popup is open: they answer that agent (see [Agents](agents.md#agents-on-the-car-thing)).
2. You're on Now Playing: they're music commands (below).
3. Anywhere else, with `[voice] target = "auto"`: if you set `hotkey`, Back holds your dictation
   app's shortcut (Hex, Wispr Flow, superwhisper...) so it listens with the Mac's mic and types for
   you; without one, Perch transcribes and pastes into the app in front. Both need Accessibility
   permission for perch-hub, which macOS asks for once.

```toml
[voice]
target = "auto"          # auto | hotkey | paste | perch
hotkey = "option+command"
hotkey_app = "Hex"
```

On Now Playing, talk to the music: "play Strobe by deadmau5", "playlist chill vibes", "album Random Access
Memories", "artist Porter Robinson", "pause", "next", "shuffle on", "repeat one", "volume 40".
The Car Thing's four microphones stream to the hub, which transcribes locally with whisper.cpp:

```sh
brew install whisper-cpp
mkdir -p ~/.local/share/perch/whisper
curl -L -o ~/.local/share/perch/whisper/ggml-small.en-q5_1.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin
```

With `target = "perch"`, transcripts go to the module that owns the screen you were looking
at, so any module can take voice (`@p.on("voice")`).

## Quick note

Hold button 5, pick **Quick note**, say it, press Back. The words show on the Car Thing and
land as a timestamped line (`- 14:05 call the landlord`; "todo …" becomes `- [ ] …`) in one of:

* **Obsidian**: today's daily note in a vault you pick, named and placed the way the vault's
  Daily notes setting says (or a folder you set), optionally under a heading
* **Markdown files**: one `.md` per day in a folder (`~/Perch Notes` by default)
* **Apple Notes**: a note per day in a Notes folder

Pick on the Voice page of Perch for Mac, or in hub.toml:

```toml
[notes]
target = "obsidian"            # obsidian | markdown | apple
vault = "~/Obsidian/My Vault"
heading = "Captures"           # optional
```

Back on the "saved" card (6 seconds) takes the note out again. Quick notes always use the Car
Thing's mics and Whisper on the Mac, whatever push-to-talk is set to.
