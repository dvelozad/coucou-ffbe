//! `coucouctl`: the command line, its argument parsing, and the exit codes.
//!
//! Read-only calls plus `focus`. `drop` is specified (see the report) but the
//! daemon method it needs does not exist, so it fails with a sentence instead
//! of pretending.

use crate::client::Daemon;
use crate::format;

/// Printed by `coucouctl help` and after a usage error.
pub const USAGE: &str = "coucouctl — Coucou's command line

  coucouctl status
  coucouctl sessions [--json]
  coucouctl focus <session>
  coucouctl usage
  coucouctl lab
  coucouctl rules
  coucouctl transcript <session> [--limit N]
  coucouctl drop <files…>

Everything is read-only except `focus`; nothing here answers a permission
request or types into a session.";

/// One invocation, after parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Sessions { json: bool },
    Focus(String),
    Usage,
    Lab,
    Rules,
    Transcript { session: String, limit: u32 },
    Drop(Vec<String>),
    Help,
}

impl Command {
    /// Parse the arguments after the program name. The error is a sentence for
    /// stderr; it never echoes a path or a session's text.
    pub fn parse(args: &[String]) -> Result<Command, String> {
        let mut rest = args.iter().map(String::as_str);
        let Some(name) = rest.next() else { return Ok(Command::Help) };
        match name {
            "status" => {
                no_more(rest, "status")?;
                Ok(Command::Status)
            }
            "sessions" => {
                let mut json = false;
                for arg in rest {
                    match arg {
                        "--json" => json = true,
                        other => return Err(format!("sessions does not take {other:?}.")),
                    }
                }
                Ok(Command::Sessions { json })
            }
            "focus" => {
                let session = rest.next().ok_or_else(|| "focus needs a session id.".to_string())?;
                if rest.next().is_some() {
                    return Err("focus takes exactly one session id.".to_string());
                }
                Ok(Command::Focus(session.to_string()))
            }
            "usage" => {
                no_more(rest, "usage")?;
                Ok(Command::Usage)
            }
            "lab" => {
                no_more(rest, "lab")?;
                Ok(Command::Lab)
            }
            "rules" => {
                no_more(rest, "rules")?;
                Ok(Command::Rules)
            }
            "transcript" => {
                let session = rest.next().ok_or_else(|| "transcript needs a session id.".to_string())?;
                let mut limit = 40u32;
                while let Some(arg) = rest.next() {
                    match arg {
                        "--limit" => {
                            let value = rest.next().ok_or_else(|| "--limit needs a number.".to_string())?;
                            limit = value
                                .parse::<u32>()
                                .ok()
                                .filter(|n| (1..=400).contains(n))
                                .ok_or_else(|| "--limit must be between 1 and 400.".to_string())?;
                        }
                        other => return Err(format!("transcript does not take {other:?}.")),
                    }
                }
                Ok(Command::Transcript { session: session.to_string(), limit })
            }
            "drop" => {
                let files: Vec<String> = rest.map(str::to_string).collect();
                if files.is_empty() {
                    return Err("drop needs at least one file.".to_string());
                }
                Ok(Command::Drop(files))
            }
            "help" | "--help" | "-h" => Ok(Command::Help),
            other => Err(format!("Unknown command: {other}.\n\n{USAGE}")),
        }
    }
}

fn no_more<'a>(rest: impl Iterator<Item = &'a str>, command: &str) -> Result<(), String> {
    match rest.last() {
        Some(arg) => Err(format!("{command} does not take {arg:?}.")),
        None => Ok(()),
    }
}

/// Run the program from its real arguments; the process exit code.
pub async fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match Command::parse(&args) {
        Ok(command) => execute(command).await,
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}

/// Perform one parsed command: 0 worked, 1 the daemon or bus refused, 2 the
/// command needs a method this daemon does not have yet.
pub async fn execute(command: Command) -> i32 {
    match command {
        Command::Help => {
            println!("{USAGE}");
            0
        }
        Command::Drop(files) => {
            // The count is the part that works; the transfer is not in the
            // contract yet (kde/work/desktop.REPORT.md, request 1). The call is
            // made anyway, so the day the daemon serves OfferFiles this starts
            // working without a change here.
            println!("{}", format::selected_text(files.len()));
            let daemon = match Daemon::connect().await {
                Ok(daemon) => daemon,
                Err(failure) => {
                    eprintln!("{}", failure.sentence());
                    return 1;
                }
            };
            match daemon.offer_files(&files).await {
                Ok(offer) => {
                    let count = offer.get("files").and_then(serde_json::Value::as_array).map_or(0, Vec::len);
                    if count == 0 {
                        eprintln!("The daemon accepted no files (they must exist and be readable).");
                        return 2;
                    }
                    let id = offer.get("id").and_then(serde_json::Value::as_str).unwrap_or("");
                    println!(
                        "Offered {count} file{} to Coucou's Drop page ({id}). Nothing is copied or uploaded until a destination is chosen.",
                        if count == 1 { "" } else { "s" }
                    );
                    0
                }
                Err(failure) => {
                    let unsupported = matches!(failure, crate::client::Failure::Missing(_, _));
                    eprintln!("{}", failure.sentence());
                    eprintln!("Nothing was sent.");
                    if unsupported { 2 } else { 1 }
                }
            }
        }
        command => {
            let daemon = match Daemon::connect().await {
                Ok(daemon) => daemon,
                Err(failure) => {
                    eprintln!("{}", failure.sentence());
                    return 1;
                }
            };
            match command {
                Command::Status => print(daemon.status().await, format::status_text),
                Command::Sessions { json: true } => print(daemon.snapshot().await, format::sessions_json),
                Command::Sessions { json: false } => print(daemon.snapshot().await, format::sessions_text),
                Command::Usage => print(daemon.usage().await, format::usage_text),
                Command::Lab => print(daemon.lab().await, format::lab_text),
                Command::Rules => print(daemon.rules().await, format::rules_text),
                Command::Transcript { session, limit } => {
                    print(daemon.transcript(&session, limit).await, format::transcript_text)
                }
                Command::Focus(session) => match daemon.focus(&session).await {
                    Ok(()) => {
                        println!("Focused {session}.");
                        0
                    }
                    Err(failure) => {
                        eprintln!("{}", failure.sentence());
                        1
                    }
                },
                Command::Help | Command::Drop(_) => 0,
            }
        }
    }
}

fn print(value: Result<serde_json::Value, crate::client::Failure>, render: fn(&serde_json::Value) -> String) -> i32 {
    match value {
        Ok(value) => {
            println!("{}", render(&value));
            0
        }
        Err(failure) => {
            eprintln!("{}", failure.sentence());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn every_command_parses_and_extra_words_are_refused() {
        assert_eq!(Command::parse(&args(&[])), Ok(Command::Help));
        assert_eq!(Command::parse(&args(&["status"])), Ok(Command::Status));
        assert_eq!(Command::parse(&args(&["sessions"])), Ok(Command::Sessions { json: false }));
        assert_eq!(Command::parse(&args(&["sessions", "--json"])), Ok(Command::Sessions { json: true }));
        assert_eq!(Command::parse(&args(&["focus", "local/claude/a"])), Ok(Command::Focus("local/claude/a".into())));
        assert_eq!(Command::parse(&args(&["usage"])), Ok(Command::Usage));
        assert_eq!(Command::parse(&args(&["lab"])), Ok(Command::Lab));
        assert_eq!(Command::parse(&args(&["rules"])), Ok(Command::Rules));
        assert_eq!(
            Command::parse(&args(&["transcript", "s1", "--limit", "5"])),
            Ok(Command::Transcript { session: "s1".into(), limit: 5 })
        );
        assert_eq!(
            Command::parse(&args(&["drop", "a.txt", "b.txt"])),
            Ok(Command::Drop(vec!["a.txt".into(), "b.txt".into()]))
        );
        assert_eq!(Command::parse(&args(&["help"])), Ok(Command::Help));

        assert!(Command::parse(&args(&["status", "now"])).is_err());
        assert!(Command::parse(&args(&["focus"])).is_err());
        assert!(Command::parse(&args(&["focus", "a", "b"])).is_err());
        assert!(Command::parse(&args(&["transcript"])).is_err());
        assert!(Command::parse(&args(&["transcript", "s", "--limit"])).is_err());
        assert!(Command::parse(&args(&["transcript", "s", "--limit", "0"])).is_err());
        assert!(Command::parse(&args(&["transcript", "s", "--limit", "401"])).is_err());
        assert!(Command::parse(&args(&["transcript", "s", "--json"])).is_err());
        assert!(Command::parse(&args(&["drop"])).is_err());
        assert!(Command::parse(&args(&["fly"])).is_err());
        assert!(Command::parse(&args(&["sessions", "all"])).is_err());
    }

    #[tokio::test]
    async fn help_does_not_need_a_daemon() {
        assert_eq!(execute(Command::Help).await, 0);
    }
}
