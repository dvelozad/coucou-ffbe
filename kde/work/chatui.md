# Work package: chatui (the chat page: models, regenerate, persona, recap page)

Rules: `kde/work/README.md` (read it first; it binds you). Main checkout, only
the files under "You own". English only.

## Goal

Two daemon packages have no screen yet: `kde/work/chatx.REPORT.md` (models
within a provider, Regenerate, persona) and `kde/work/recap.REPORT.md`
(history, statistics, weekly recap). Read both reports and CONTRACT.md "Added
in 1.8".

1. **Chat page** (`contents/ui/ChatPage.qml`, read it whole first; it is the
   page the user likes, keep its look):
   - the model picker (the `modelMenu` popup) shows, under the chosen
     provider, that provider's models from `Chat1.ModelsOf` (a second level:
     pick a provider, its models unfold under it; the chosen one is marked);
     choosing one calls the existing `chatSetModel` with `<provider>:<model>`;
   - a "Regenerate" tool button on the last assistant turn (beside "Copy
     answer"), disabled while streaming;
   - a "Persona…" entry at the bottom of the model picker that opens a small
     sheet with a text area (2000 chars), Save and Clear.
   The D-Bus calls belong in `ui/Daemon.qml`, which you do not own: write them
   as a new file `contents/ui/ChatExtras.qml` (an object taking `daemon` and
   using `daemon.call(...)`, see how `Daemon.qml` `call` is used) that the page
   instantiates itself, so no change to `Daemon.qml` is needed. Keep the
   hidden-harness rule: `Chat.shownModels` in `contents/code/chat.js`.
2. **Recap page** `contents/ui/RecapPage.qml`: statistics for today / week /
   month / all (a segmented choice), totals as large numbers, a per-day bar
   chart drawn with plain Rectangles, per harness / machine / project lists
   with small bars, and the weekly recap's facts as lines in an `FFWindow`
   with previous/next week. `wantedHeight` like the other pages. Its own
   `RecapBus` calls through the same `daemon.call`. Pure helpers in
   `contents/code/recap.js` with `kde/widget/tests/recap.test.mjs`. Where it
   is opened from (a header mark `"recap"` you add to `NavButton.qml`: a small
   bar chart; the loader in `main.qml`) is not yours except the mark: exact
   diff for `main.qml` in your report.

Lint every QML file (`/usr/lib64/qt6/bin/qmllint -I /usr/lib64/qt6/qml
<file>`, no warnings), run `node --test kde/widget/tests/*.test.mjs` and
`/usr/bin/python3 kde/widget/tests/card-click.py`. Check the pages in a
`qml-qt6` window with a stub daemon as earlier packages did.

## You own

`contents/ui/ChatPage.qml`, `contents/ui/ChatExtras.qml`,
`contents/ui/RecapPage.qml`, `contents/code/recap.js`, additions to
`contents/code/chat.js` (new functions only), `kde/widget/tests/recap.test.mjs`,
additions to `kde/widget/tests/chat.test.mjs`, and the one new mark in
`contents/ui/NavButton.qml`.

## Report

`kde/work/chatui.REPORT.md`, as README rule 9 says.
