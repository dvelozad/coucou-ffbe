# Coucou Lab — the island's dashboard as a Plasma widget

**In the panel:** the FFBE party leader, acting out the most urgent state, a dot,
and the number of agent sessions (red: how many are waiting on you).

**In the popup** (click, or the shortcut you give it; on nrodia Meta+Alt+C):

- **Companion:** Rhus (whoever Mission Control marks active) greets you, cheers
  when a session finishes, jumps when one gets blocked, gulps on new mail and
  sleeps after ten quiet minutes. Click to poke it (three quick pokes: dizzy);
  rest the pointer on it for hearts. The original Coucou's squash, spin, gulp and
  particles, playing the unit's own sheets.
- **Projects:** herdr workspaces with the project note from the app's register.
  Pick a session to see its screen, **Open in herdr**, reply, or, when it is
  blocked, answer with Enter / Esc / y / n.
- **Mail:** priority senders (Mission Control's highlight list) first, everyone
  else, newsletters folded away; account chips, unread filter, preview cards.
- **Coucou:** every feature of the app: island actions (open, chat, alert,
  terminal, wardrobe, send to desktop, mute) and every page of its window.
  Needs `coucou` installed in `~/.local/bin` (a release build:
  `cd windows && npx tauri build --no-bundle`, then copy
  `target/release/coucou`).

Nothing acts without a click. Replies are shell-quoted; mail and terminal text
are rendered as plain text.

**Not in the widget:** approval cards raised through agent hooks are answered in
the app's island; the widget answers what herdr reports as blocked.

## KDE

The widget paints no panel of its own: Plasma draws the popup, so the Plasma
style supplies the colours and KWin the blur (verified over a striped backdrop).

## Developing

- `contents/code/lab.js` is the logic, tested by `windows/tests/plasmoid.test.mjs`.
- plasmashell's PATH has no `~/.local/bin`; commands add it.
- Battle sheets such as `atk` and `win_before` move the unit across the screen,
  so looping states use poses that stay put.
- After editing: `kpackagetool6 --type Plasma/Applet --upgrade linux/plasma/org.coucou.lab`
  then `systemctl --user restart plasma-plasmashell.service`.

Install: `kpackagetool6 --type Plasma/Applet --install linux/plasma/org.coucou.lab`,
then add **Coucou Lab** to a panel. Remove: right-click it → Remove, then
`kpackagetool6 --type Plasma/Applet --remove org.coucou.lab`.
