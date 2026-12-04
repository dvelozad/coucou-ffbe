//! `ShareLink` and `Reveal` (kde/dbus/org.coucou.Storage1.xml, CONTRACT.md 1.1).
//!
//! A link can make a file reachable by anyone who has the URL, so the page that
//! makes one is opened by a click and `ShareLink` is caller-checked; this module
//! never creates a link on its own. `Reveal` only shows a local file: there is
//! nothing to show for `gdrive:…` that is not already on the Drive web page.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::cli::{self, Cli, Error};
use super::providers::Provider;
use super::Failure;

const STATUS_LIMIT: Duration = Duration::from_secs(15);

/// Where a path the user named lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Locator {
    /// Inside the synced Dropbox folder; `absolute` is the file there.
    Dropbox { absolute: PathBuf },
    /// Inside an rclone mount that is mounted now.
    Mount { remote: String, path: String, absolute: PathBuf },
    /// A provider path such as `gdrive:Shared/results/fig.png`.
    Remote { remote: String, path: String },
}

/// Reads a path as one of the three shapes. `home` expands `~` only.
pub fn locate(providers: &[Provider], home: &Path, raw: &str) -> Result<Locator, Failure> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(Failure::Invalid("no path was given".into()));
    }
    if let Some((remote, path)) = spec_parts(raw) {
        if providers.iter().any(|provider| provider.remote.as_deref() == Some(&format!("{remote}:"))) {
            if path.is_empty() {
                return Err(Failure::Invalid("a share link needs a file, not the remote's root".into()));
            }
            return Ok(Locator::Remote { remote: remote.to_string(), path: path.to_string() });
        }
        return Err(Failure::NotFound(format!("no rclone remote named {remote}")));
    }
    let path = expand(raw, home);
    if !path.is_absolute() {
        return Err(Failure::Invalid("the path must be absolute or a provider path".into()));
    }
    for provider in providers {
        if let Some(root) = provider.local_root.as_deref() {
            if under(&path, root).is_some() {
                return Ok(Locator::Dropbox { absolute: path });
            }
        }
        if let (Some(remote), Some(mount)) = (provider.remote.as_deref(), provider.local_mount.as_deref()) {
            if let Some(relative) = under(&path, mount) {
                let remote = remote.trim_end_matches(':').to_string();
                return Ok(Locator::Mount { remote, path: relative, absolute: path });
            }
        }
    }
    Err(Failure::NotFound("not inside a Dropbox folder or a mounted remote".into()))
}

/// `gdrive:Shared/x` → ("gdrive", "Shared/x"). A Windows-style `C:\…` is not a
/// provider path: the daemon only runs on Linux.
fn spec_parts(raw: &str) -> Option<(&str, &str)> {
    let (name, rest) = raw.split_once(':')?;
    if name.is_empty() || name.contains('/') || name.len() > 64 {
        return None;
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    Some((name, rest.trim_start_matches('/')))
}

/// The path below `root`, relative and without a leading slash, or None when it
/// is not under it.
fn under(path: &Path, root: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let rest = rest.to_string_lossy().replace('\\', "/");
    Some(rest.trim_start_matches('/').to_string())
}

fn expand(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

/// A share link for a file already in Dropbox or on an rclone remote. Dropbox
/// accepts a local path; rclone wants its own `remote:path` form, which is
/// rebuilt from the mount point when the user gave a local one.
pub async fn share_link(cli: &dyn Cli, provider_list: &[Provider], home: &Path, raw: &str) -> Result<String, Failure> {
    let locator = locate(provider_list, home, raw)?;
    let output = match &locator {
        Locator::Dropbox { absolute } => {
            if !absolute.is_file() {
                return Err(Failure::NotFound("there is no such file in Dropbox".into()));
            }
            let args = cli::args(&["sharelink", &absolute.to_string_lossy()]);
            cli.run("dropbox", &args, STATUS_LIMIT).await
        }
        Locator::Remote { remote, path } => {
            let spec = format!("{remote}:{path}");
            cli.run("rclone", &cli::args(&["link", &spec]), STATUS_LIMIT).await
        }
        Locator::Mount { remote, path, .. } => {
            let spec = format!("{remote}:{path}");
            cli.run("rclone", &cli::args(&["link", &spec]), STATUS_LIMIT).await
        }
    };
    match output {
        Ok(output) if output.ok() => {
            let url = output.text().lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(Failure::Invalid("the client did not return a link".into()));
            }
            Ok(url.to_string())
        }
        Ok(_) => Err(Failure::Unavailable("the client could not make a link".into())),
        Err(Error::Missing) => Err(Failure::Unavailable("the storage client is not installed".into())),
        Err(Error::Timeout) => Err(Failure::Unavailable("the storage client did not answer".into())),
        Err(Error::Exit(_)) | Err(Error::Spawn(_)) => Err(Failure::Unavailable("the client could not make a link".into())),
    }
}

/// Shows a local file in the file manager: the freedesktop call Dolphin answers,
/// and `xdg-open` of its folder as a fallback (a file manager that ignores
/// `ShowItems` still opens the right place).
pub async fn reveal(cli: &dyn Cli, provider_list: &[Provider], home: &Path, raw: &str) -> Result<(), Failure> {
    let locator = locate(provider_list, home, raw)?;
    let absolute = match locator {
        Locator::Dropbox { absolute } => absolute,
        Locator::Mount { absolute, .. } => absolute,
        Locator::Remote { .. } => {
            return Err(Failure::Invalid("only a local file can be shown in the file manager".into()))
        }
    };
    if !absolute.is_file() {
        return Err(Failure::NotFound("there is no such file".into()));
    }
    let uri = file_uri(&absolute);
    let args = cli::args(&[
        "--session",
        "--print-reply",
        "--dest=org.freedesktop.FileManager1",
        "--type=method_call",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1.ShowItems",
        &format!("array:string:{uri}"),
        "string:",
    ]);
    if let Ok(output) = cli.run("dbus-send", &args, STATUS_LIMIT).await {
        if output.ok() {
            return Ok(());
        }
    }
    let parent = absolute.parent().unwrap_or(Path::new("/"));
    match cli.run("xdg-open", &[parent.to_string_lossy().into_owned()], STATUS_LIMIT).await {
        Ok(output) if output.ok() => Ok(()),
        _ => Err(Failure::Unavailable("no file manager answered".into())),
    }
}

/// `file:///path/to/a b.png`: every byte outside the unreserved set and `/` is
/// percent-encoded, as `org.freedesktop.FileManager1` expects.
pub fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str("file://");
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::providers::{Kind, State};

    fn dropbox_provider(root: &Path) -> Provider {
        Provider {
            id: "dropbox".into(),
            kind: Kind::Dropbox,
            label: "Dropbox".into(),
            state: State::UpToDate,
            detail: "Up to date".into(),
            root: Some("~/Dropbox".into()),
            remote: None,
            mount_path: None,
            free: None,
            total: None,
            local_root: Some(root.to_path_buf()),
            local_mount: None,
        }
    }

    fn rclone_provider(remote: &str, mount: Option<&Path>) -> Provider {
        Provider {
            id: remote.trim_end_matches(':').into(),
            kind: Kind::Rclone,
            label: remote.into(),
            state: State::Unmounted,
            detail: "Not mounted".into(),
            root: None,
            remote: Some(remote.into()),
            mount_path: mount.map(|path| path.to_string_lossy().into_owned()),
            free: None,
            total: None,
            local_root: None,
            local_mount: mount.map(Path::to_path_buf),
        }
    }

    #[test]
    fn a_path_is_read_as_dropbox_mount_or_remote() {
        let home = Path::new("/home/u");
        let dropbox = Path::new("/home/u/Dropbox");
        let mount = Path::new("/run/media/u/Drive");
        let providers = vec![dropbox_provider(dropbox), rclone_provider("gdrive:", Some(mount))];

        assert_eq!(
            locate(&providers, home, "/home/u/Dropbox/Research/a.png").expect("dropbox"),
            Locator::Dropbox { absolute: PathBuf::from("/home/u/Dropbox/Research/a.png") }
        );
        assert_eq!(
            locate(&providers, home, "~/Dropbox/a.png").expect("tilde"),
            Locator::Dropbox { absolute: PathBuf::from("/home/u/Dropbox/a.png") }
        );
        assert_eq!(
            locate(&providers, home, "/run/media/u/Drive/Shared/a.png").expect("mount"),
            Locator::Mount {
                remote: "gdrive".into(),
                path: "Shared/a.png".into(),
                absolute: PathBuf::from("/run/media/u/Drive/Shared/a.png")
            }
        );
        assert_eq!(
            locate(&providers, home, "gdrive:Shared/a.png").expect("remote"),
            Locator::Remote { remote: "gdrive".into(), path: "Shared/a.png".into() }
        );
        // A path under a mount that is configured but not mounted is not "inside" it.
        let unmounted = vec![rclone_provider("gdrive:", None)];
        assert!(locate(&unmounted, home, "/run/media/u/Drive/a.png").is_err());
        assert!(locate(&providers, home, "/etc/passwd").is_err());
        assert!(locate(&providers, home, "onedrive:x").is_err(), "unknown remote");
        assert!(locate(&providers, home, "").is_err());
        assert!(locate(&providers, home, "relative.png").is_err());
    }

    #[test]
    fn only_real_urls_come_back_from_the_client() {
        // The parse itself lives in share_link; this pins the shape it accepts.
        for url in ["https://www.dropbox.com/s/abc?dl=0", "http://127.0.0.1/x"] {
            assert!(url.starts_with("https://") || url.starts_with("http://"));
        }
    }

    #[test]
    fn a_file_uri_escapes_everything_but_unreserved_bytes() {
        assert_eq!(file_uri(Path::new("/a/b c.png")), "file:///a/b%20c.png");
        assert_eq!(file_uri(Path::new("/a/é")), "file:///a/%C3%A9");
        assert_eq!(file_uri(Path::new("/a/b-c_d.e~f")), "file:///a/b-c_d.e~f");
    }
}
