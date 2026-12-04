//! The two small programs that put Coucou on the rest of the Plasma desktop:
//! `coucouctl` (a command line) and `coucou-krunner` (a KRunner runner).
//!
//! Neither decides anything for the user. `coucouctl` reads what the daemon
//! serves and can focus a session; it never answers a card, never types into a
//! prompt and never installs anything. The runner only focuses a session the
//! user picked from KRunner.
//!
//! Both talk D-Bus to `org.coucou.Daemon` (kde/dbus/CONTRACT.md); the pure
//! halves at the bottom of this module tree (formatting, matching) are testable
//! without a bus, and the one bus test runs on a private `dbus-run-session`
//! against the mock daemon.

pub mod cli;
pub mod client;
pub mod format;
pub mod krunner;
pub mod matching;
