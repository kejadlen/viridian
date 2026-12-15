//! Buffers kept when a save fails, for `viri recover` to reopen.
//!
//! They live outside the gardens, under the user's XDG state directory,
//! in one directory per garden named after the garden's root:
//! `$XDG_STATE_HOME/viri/recovery/<encoded root>/<id>.viri`, with
//! `~/.local/state` standing in for an unset `$XDG_STATE_HOME` on every
//! platform.

use camino::Utf8Path;
use camino::Utf8PathBuf;
use miette::Diagnostic;
use thiserror::Error;
use viri_core::id::NodeId;

/// The kept buffers of every garden.
pub struct Store {
    /// `<state dir>/recovery`, or `None` when there's no state directory.
    base: Option<Utf8PathBuf>,
}

impl Store {
    /// The store in viri's XDG state directory. A home directory the
    /// `xdg` crate can't find leaves no state directory, so reads and
    /// writes fail, but nothing else does.
    pub fn from_env() -> Result<Store, NonUtf8StateHome> {
        let state_home = xdg::BaseDirectories::with_prefix("viri").get_state_home();
        let state_home = state_home
            .map(Utf8PathBuf::try_from)
            .transpose()
            .map_err(|err| NonUtf8StateHome {
                path: err.into_path_buf().to_string_lossy().into_owned(),
            })?;
        Ok(Store::new(state_home))
    }

    /// A store under `state_dir`, viri's own state directory.
    pub fn new(state_dir: Option<Utf8PathBuf>) -> Store {
        Store {
            base: state_dir.map(|dir| dir.join("recovery")),
        }
    }

    /// The directory holding the kept buffers of the garden at `root`.
    fn dir(&self, root: &Utf8Path) -> std::io::Result<Utf8PathBuf> {
        let base = self.base.as_ref().ok_or_else(|| {
            std::io::Error::other("no state directory: $XDG_STATE_HOME and $HOME are unset")
        })?;
        Ok(base.join(encode(root)))
    }

    /// Keeps `text` as node `id`'s buffer, replacing any earlier one.
    pub fn save(&self, root: &Utf8Path, id: &NodeId, text: &str) -> std::io::Result<Utf8PathBuf> {
        let dir = self.dir(root)?;
        fs_err::create_dir_all(&dir)?;
        let path = dir.join(format!("{id}.viri"));
        fs_err::write(&path, text)?;
        Ok(path)
    }

    /// The kept buffers of the garden at `root`: each node's id and the
    /// buffer's path. Files not named `<id>.viri` are someone else's and
    /// are skipped.
    pub fn list(&self, root: &Utf8Path) -> std::io::Result<Vec<(NodeId, Utf8PathBuf)>> {
        let dir = self.dir(root)?;
        let entries = match fs_err::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let mut kept = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            if let Some(name) = name.to_str()
                && let Some(id) = name.strip_suffix(".viri").and_then(|s| s.parse().ok())
            {
                kept.push((id, dir.join(name)));
            }
        }
        Ok(kept)
    }
}

/// A garden root as one directory name: the path without its leading `/`,
/// with `%` and `/` percent-encoded, so distinct roots never share a name.
fn encode(root: &Utf8Path) -> String {
    let path = root.as_str();
    path.strip_prefix('/')
        .unwrap_or(path)
        .replace('%', "%25")
        .replace('/', "%2F")
}

#[derive(Error, Diagnostic, Debug)]
#[error("viri's state directory, {path}, is not valid UTF-8")]
#[diagnostic(
    code(viri::recovery::non_utf8_state_home),
    help("set $XDG_STATE_HOME to a UTF-8 path")
)]
pub struct NonUtf8StateHome {
    path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_keeps_distinct_roots_apart() {
        assert_eq!(encode("/home/me/notes".into()), "home%2Fme%2Fnotes");
        assert_ne!(encode("/a%2Fb".into()), encode("/a/b".into()));
    }

    #[test]
    fn without_a_state_directory_reads_and_writes_fail() {
        let store = Store::new(None);
        let id: NodeId = "zkqpmzxy".parse().unwrap();
        let root = Utf8Path::new("/notes");
        for err in [
            store.save(root, &id, "").unwrap_err(),
            store.list(root).unwrap_err(),
        ] {
            assert!(err.to_string().contains("no state directory"), "{err}");
        }
    }
}
