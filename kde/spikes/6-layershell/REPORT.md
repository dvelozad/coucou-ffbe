# Spike 6 report: a desktop companion window from QML

Run by the coordinating session on 2026-12-03. Verdict: **pass.**

`companion.qml` is a 96 × 96 window using `org.kde.layershell` (layer
`Overlay`, anchored bottom-right, no keyboard, no exclusive zone), run with the
Qt `qml` runtime on Wayland.

| Check | Result |
|---|---|
| Shows above normal windows at the requested place | Yes: found in a full-screen capture at the position the margins give |
| Takes no keyboard focus | `KeyboardInteractivityNone`, `activateOnShow: false` |
| Click-through outside its body | Yes by construction: the surface is only as large as the character |
| Walks | Changing `margins` 30 times a second moved it smoothly (about 490 px in 4 s) |
| Cost while walking | about **5 % of one core**; idle when not moving |
| Memory | about **158 MB** for a separate `qml` process |

Pitfalls found:
- Set the attached `LayerShell.Window.margins` from a function of the window:
  inside a `Timer`, the attached object is the Timer's and is undefined.
- The `qml` runtime hides `console.log` unless `QT_LOGGING_RULES` enables
  `qml.debug`.

Design consequence: the companion must not be its own process (158 MB). It is
a window of the process that already hosts the Coucou window, or created from
the widget itself.
