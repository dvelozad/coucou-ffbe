# Merging the original Coucou into `kde`

The original is the `upstream` remote (github.com/Louis-CFM/coucou). `main`
mirrors it untouched; `kde` is this fork's integration branch.

## Steps

```sh
git fetch upstream
git checkout main && git merge --ff-only upstream/main && git push origin main
git checkout kde && git checkout -b merge-upstream-<version>
git merge upstream/main
```

Read these by hand even when git merges them cleanly; both sides change them:
`windows/src/core/bridge.ts`, `windows/src/mochi/engine.ts`,
`windows/src/settings/main.ts`, `windows/src-tauri/src/herdr.rs`,
`windows/src-tauri/src/lib.rs`, `windows/src-tauri/src/pipe.rs`,
`windows/src-tauri/tauri.conf.json`.

Also check after every merge:

- New commands the island calls: `windows/src-tauri/src/bridge.rs` `ALLOWED`
  lets the KDE widget use them. Add one only after reading what it does.
- New island events: `EVENTS` in the same file.
- A new release card: the update card must never install (it would replace
  this build with the original's).

## Tests

```sh
cd windows
npx tsc --noEmit
node --import ./tests/setup.mjs --test "tests/**/*.test.mjs"
cargo test -p coucou && cargo test -p coucou-hook
/usr/lib64/qt6/bin/qmllint ../linux/plasma/org.coucou.lab/contents/ui/*.qml
```

Known: "strings.json is what the generator makes of the Mac's catalog" fails on
the original as of 0.6.0, not because of this fork.

## Install

```sh
../linux/kde/build.sh   # system compiler only, see the script
cp ~/.local/bin/coucou ~/.local/bin/coucou-hook ~/.local/share/coucou-backup/   # keep the old one
pkill -x coucou; install -m755 target/release/coucou target/release/coucou-hook ~/.local/bin/
../linux/plasma/install-widget.sh && systemctl --user restart plasma-plasmashell.service
systemd-run --user --collect --quiet ~/.local/bin/coucou --bridge --autostart
```

Then open the widget (Meta+Alt+C) and check it connects.

## Rollback

Reinstall the two saved binaries and check out the previous `kde` commit.
