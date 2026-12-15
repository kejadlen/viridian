//! Buffers kept when a save fails: one `.viri/recovery/<id>.viri` file per
//! node in its garden, for `viri recover` to reopen.

use camino::Utf8Path;
use camino::Utf8PathBuf;
use viri_core::id::NodeId;

/// The recovery file for node `id` in the garden at `root`.
pub fn path(root: &Utf8Path, id: &NodeId) -> Utf8PathBuf {
    dir(root).join(format!("{id}.viri"))
}

fn dir(root: &Utf8Path) -> Utf8PathBuf {
    root.join(".viri").join("recovery")
}

/// Writes `text` as node `id`'s recovery file, replacing any earlier one,
/// and makes sure the garden's `.gitignore` ignores `.viri/`.
pub fn save(root: &Utf8Path, id: &NodeId, text: &str) -> std::io::Result<Utf8PathBuf> {
    let recovery = path(root, id);
    fs_err::create_dir_all(dir(root))?;
    fs_err::write(&recovery, text)?;
    let gitignore = root.join(".gitignore");
    let existing = fs_err::read_to_string(&gitignore).unwrap_or_default();
    if !existing.lines().any(|line| line.trim() == ".viri/") {
        let mut updated = existing;
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(".viri/\n");
        fs_err::write(&gitignore, updated)?;
    }
    Ok(recovery)
}

/// The ids of the nodes with a recovery file in the garden at `root`.
/// Files not named `<id>.viri` are someone else's and are skipped.
pub fn ids(root: &Utf8Path) -> std::io::Result<Vec<NodeId>> {
    let entries = match fs_err::read_dir(dir(root)) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        if let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_suffix(".viri"))
            .and_then(|stem| stem.parse().ok())
        {
            ids.push(id);
        }
    }
    Ok(ids)
}
