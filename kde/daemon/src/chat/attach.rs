//! Attachments: the files a dropped file names, checked and turned into the
//! text upstream's providers expect.
//!
//! A path comes from a UI over the bus, so it is treated as untrusted: absolute,
//! a regular file, readable, no more than 20 and 25 MB each. Upstream's
//! `ChatContext::File` carries one file per turn and represents images and PDFs
//! as native blocks where the provider takes them; further files are named in
//! the prompt, exactly as upstream names a file it cannot inline.

use std::path::{Path, PathBuf};

use coucou_core::chat::ChatContext;
use serde_json::Value;

pub const MAX_ATTACHMENTS: usize = 20;
pub const MAX_BYTES: u64 = 25 * 1024 * 1024;

/// One accepted file. `name` is the file name only, safe for a prompt line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub path: String,
    pub name: String,
    pub len: u64,
}

/// A file name without a directory and without control characters, for a
/// prompt line or an error a UI shows.
fn name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.chars().filter(|c| !c.is_control()).take(80).collect::<String>())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "file".to_string())
}

/// Checks every path, or refuses the whole turn: a half-attached message is
/// worse than a clear error.
pub fn validate(paths: &[String]) -> Result<Vec<Attachment>, String> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(format!("at most {MAX_ATTACHMENTS} files can be attached"));
    }
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let name = name_of(path);
        if path.is_empty() || path.contains('\0') {
            return Err("an attachment path is empty".to_string());
        }
        let file = Path::new(path);
        if !file.is_absolute() {
            return Err(format!("{name} is not an absolute path"));
        }
        let meta = std::fs::metadata(file)
            .map_err(|_| format!("{name} does not exist or cannot be read"))?;
        if !meta.is_file() {
            return Err(format!("{name} is not a regular file"));
        }
        if meta.len() > MAX_BYTES {
            return Err(format!("{name} is larger than 25 MB"));
        }
        // The permission check: open is exactly what a provider will need.
        std::fs::File::open(file).map_err(|_| format!("{name} cannot be read"))?;
        out.push(Attachment { path: path.clone(), name, len: meta.len() });
    }
    Ok(out)
}

/// The user's question with a name line for every file that will not travel as
/// a native block.
fn noted(text: &str, attachments: &[Attachment]) -> String {
    if attachments.is_empty() {
        return text.to_string();
    }
    let notes: Vec<String> = attachments
        .iter()
        .map(|attachment| format!("file attached: {}", attachment.name))
        .collect();
    if text.trim().is_empty() {
        notes.join("\n")
    } else {
        format!("{}\n\n{text}", notes.join("\n"))
    }
}

/// What an upstream provider receives: the question with the files it must be
/// told about, and the one file `ChatContext` can carry.
///
/// `first` is upstream's own rule: a context rides along only on the first turn
/// of a provider's conversation. On later turns every attachment is named. The
/// file that travels as a block is the first image or PDF, because those are
/// what a provider can take natively; a text file is upstream's own fallback
/// when there is neither.
pub fn for_upstream(first: bool, text: &str, attachments: &[Attachment]) -> (String, Option<ChatContext>) {
    if attachments.is_empty() {
        return (text.to_string(), None);
    }
    if !first {
        return (noted(text, attachments), None);
    }
    let chosen = attachments
        .iter()
        .position(|attachment| is_media(&attachment.path))
        .unwrap_or(0);
    let rest: Vec<Attachment> = attachments
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != chosen)
        .map(|(_, attachment)| attachment.clone())
        .collect();
    let first = &attachments[chosen];
    let context = ChatContext::File { name: first.name.clone(), path: first.path.clone() };
    (noted(text, &rest), Some(context))
}

/// The types a provider can represent as a native block rather than a name.
fn is_media(path: &str) -> bool {
    matches!(
        Path::new(path).extension().and_then(|extension| extension.to_str()).unwrap_or("").to_lowercase().as_str(),
        "pdf" | "jpg" | "jpeg" | "png" | "gif" | "webp"
    )
}

/// The user's question as the conversation records it: names, never contents.
pub fn plain(text: &str, attachments: &[Attachment]) -> String {
    noted(text, attachments)
}

/// The prompt one harness print-mode run receives: the earlier turns as plain
/// text, then every file by path (Claude Code reads them itself), then the
/// question.
pub fn harness_prompt(history: &[Value], text: &str, attachments: &[Attachment]) -> String {
    let mut out = String::new();
    if !history.is_empty() {
        out.push_str("The conversation so far:\n<conversation>\n");
        for turn in history {
            let role = turn.get("role").and_then(Value::as_str).unwrap_or("user");
            let content = turn.get("content").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("<{role}>\n{content}\n</{role}>\n"));
        }
        out.push_str("</conversation>\n\nThe user's new message:\n");
    }
    for attachment in attachments {
        out.push_str(&format!(
            "File: {} (read it at {})\n",
            attachment.name, attachment.path
        ));
    }
    if !attachments.is_empty() {
        out.push('\n');
    }
    out.push_str(text);
    out
}

/// The directories a harness run must be allowed to read, one per attachment.
pub fn add_dirs(attachments: &[Attachment]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = attachments
        .iter()
        .filter_map(|attachment| Path::new(&attachment.path).parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}
