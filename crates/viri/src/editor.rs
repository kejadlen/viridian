//! The editor round: tempfile, `$EDITOR`, and the recovery file.

use std::process::Command;

use camino::Utf8Path;
use camino::Utf8PathBuf;
use miette::Diagnostic;
use tempfile::NamedTempFile;
use thiserror::Error;
use viri_core::id::NodeId;
use viri_core::schema::NodeMeta;
use viri_core::schema::ValidationError;

use crate::buffer;
use crate::recovery;

/// Runs the editor once on `text`, a node's edit buffer, and parses and
/// validates what comes back against the garden's nodes (`garden`).
///
/// An invalid buffer is kept in `store`, with its errors as comments, for
/// `viri recover` to reopen, and nothing else changes. viri never reopens
/// the editor itself, so a script standing in for an editor runs exactly
/// once.
pub fn run(
    store: &recovery::Store,
    garden_root: &Utf8Path,
    garden: &[NodeMeta],
    text: &str,
    expected_id: &NodeId,
) -> Result<buffer::Buffer, EditorError> {
    let file = NamedTempFile::with_suffix(".viri")?;
    fs_err::write(file.path(), text)?;

    run_editor(file.path())?;
    let edited = fs_err::read_to_string(file.path())?;

    let clean = buffer::strip_annotations(&edited);
    let errors = match buffer::check(&clean, expected_id, garden) {
        Ok(parsed) => return Ok(parsed),
        Err(errors) => errors,
    };
    let annotated = buffer::annotate(&clean, &errors);
    match store.save(garden_root, expected_id, &annotated) {
        Ok(recovery) => Err(EditorError::Invalid {
            recovery,
            id: *expected_id,
            errors: buffer::annotated_errors(&errors),
        }),
        Err(source) => Err(EditorError::Recovery {
            source,
            text: annotated,
        }),
    }
}

fn run_editor(path: &std::path::Path) -> Result<(), EditorError> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".to_owned());
    let mut words = editor.split_whitespace();
    let Some(program) = words.next() else {
        return Err(EditorError::NoEditor);
    };
    let status = Command::new(program)
        .args(words)
        .arg(path)
        .status()
        .map_err(|err| EditorError::Spawn {
            program: program.to_owned(),
            source: err,
        })?;
    if !status.success() {
        return Err(EditorError::Exited(status));
    }
    Ok(())
}

#[derive(Error, Diagnostic, Debug)]
pub enum EditorError {
    #[error("no editor to run: $VISUAL and $EDITOR are empty")]
    #[diagnostic(code(viri::editor::no_editor))]
    NoEditor,

    #[error("failed to start the editor `{program}`")]
    #[diagnostic(
        code(viri::editor::spawn),
        help("set $VISUAL or $EDITOR to an installed editor")
    )]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("the editor exited with {0}")]
    #[diagnostic(code(viri::editor::exited))]
    Exited(std::process::ExitStatus),

    #[error(
        "saved nothing: the buffer has {} error(s){}",
        errors.len(),
        errors.iter().map(|error| format!("\n  {error}")).collect::<String>()
    )]
    #[diagnostic(
        code(viri::editor::invalid),
        help("the buffer is kept in {recovery}; run `viri recover {id}` to fix it")
    )]
    Invalid {
        recovery: Utf8PathBuf,
        id: NodeId,
        errors: Vec<ValidationError>,
    },

    #[error("saved nothing, and could not write the recovery file")]
    #[diagnostic(
        code(viri::editor::recovery),
        help("so the buffer isn't lost, here it is:\n{text}")
    )]
    Recovery {
        #[source]
        source: std::io::Error,
        text: String,
    },

    #[error(transparent)]
    #[diagnostic(code(viri::editor::io))]
    Io(#[from] std::io::Error),
}
