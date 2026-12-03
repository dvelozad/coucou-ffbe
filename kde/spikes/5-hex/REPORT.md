# Spike 5 report: Hex to a herdr pane

Run by the coordinating session on 2026-12-03. Verdict: **pass**, except the
one step that needs a human voice.

## What was run

| Step | Command | Result |
|---|---|---|
| Hex present | `hex status --json` | Hex 3.5.2, service running, model Parakeet Unified English on the GPU (Vulkan) |
| Transcription from the CLI | `espeak-ng -w sample.wav "<sentence>"`, then `hex transcribe sample.wav --json` | Exact text back in **0.62 s** |
| Live control | `hex dictation start --json` | `capture.state` became `recording` |
| Live stop, text returned | `hex dictation stop --print --json` | Exit 4, `no-speech` (nobody spoke): the path works, and says so clearly |
| Text into a pane | `herdr pane send-text <pane> "<text>"` | Arrived at the pane's prompt in **2 ms**, focus unchanged, nothing executed (the line was cleared) |

## Findings for the design

- "Dictate to a session" is: `hex dictation start`, the user speaks, `hex
  dictation stop --print --json` returns `{text}`, then herdr `send-text` to
  the chosen pane (and Enter only if the user asks for it).
- `hex transcribe` works with Hex stopped, so meeting audio or voice notes can
  be transcribed in the background.
- Hex's dictation shortcut is Ctrl+Alt+Space, the same as Coucou's chat
  shortcut today: Coucou's moves.
- Not tested: a human speaking (needs the user), and how `stop --print`
  interacts with Hex's own Output steps (`--raw` skips them).
