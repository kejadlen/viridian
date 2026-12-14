//! Metadata for a garden: one hand-friendly `viri.kdl` file.
//!
//! The file is a `garden "<name>"` line followed by one `node` block per
//! node, whose children [`crate::block`] maps to and from [`NodeMeta`].
//! Values are quoted strings, so the file is valid KDL and the `kdl` crate
//! parses it. Unknown components are preserved; a build that doesn't know
//! a schema can still round-trip it.

use std::collections::BTreeSet;

use camino::Utf8Path;
use camino::Utf8PathBuf;
use kdl::KdlDocument;
use kdl::KdlError;
use kdl::KdlNode;
use miette::Diagnostic;
use thiserror::Error;

use crate::block;
use crate::block::only_string_arg;
use crate::id::NodeId;
use crate::schema::NodeMeta;

/// The metadata store: a parsed `viri.kdl`, mutable in memory, written back
/// in a canonical hand-friendly style.
#[derive(Debug)]
pub struct Meta {
    path: Utf8PathBuf,
    name: String,
    nodes: Vec<NodeMeta>,
}

impl Meta {
    pub fn open(path: &Utf8Path) -> Result<Meta, MetaError> {
        let text = fs_err::read_to_string(path).map_err(|err| MetaError::Io {
            path: path.to_owned(),
            source: err,
        })?;
        Meta::parse(path.to_owned(), &text)
    }

    fn parse(path: Utf8PathBuf, text: &str) -> Result<Meta, MetaError> {
        let doc: KdlDocument = text.parse().map_err(|err| MetaError::Parse {
            path: path.clone(),
            source: err,
        })?;
        let invalid = |message: String| MetaError::Invalid {
            path: path.clone(),
            message,
        };

        let mut nodes = doc.nodes().iter();
        let name = match nodes.next() {
            Some(node) if node.name().value() == "garden" => {
                only_string_arg(node).map_err(invalid)?
            }
            _ => {
                return Err(invalid(
                    "expected the file to start with a `garden \"<name>\"` line".to_owned(),
                ));
            }
        };

        let mut metas = Vec::new();
        let mut ids = BTreeSet::new();
        for node in nodes {
            if node.name().value() != "node" {
                return Err(invalid(format!(
                    "unexpected top-level node `{}`, expected `node`",
                    node.name().value()
                )));
            }
            let raw = only_string_arg(node).map_err(invalid)?;
            let id: NodeId = raw
                .parse()
                .map_err(|_| invalid(format!("`{raw}` is not a node id")))?;
            if !ids.insert(id) {
                return Err(invalid(format!("node {id} appears twice")));
            }
            metas.push(parse_node(id, node, text).map_err(invalid)?);
        }
        Ok(Meta {
            path,
            name,
            nodes: metas,
        })
    }

    pub fn garden_name(&self) -> &str {
        &self.name
    }

    pub fn ids(&self) -> BTreeSet<NodeId> {
        self.nodes.iter().map(|m| m.id).collect()
    }

    pub fn get(&self, id: &NodeId) -> Option<&NodeMeta> {
        self.nodes.iter().find(|m| m.id == *id)
    }

    /// Inserts or replaces a node's metadata, appending new nodes at the end
    /// so file order stays creation order.
    pub fn upsert(&mut self, meta: NodeMeta) {
        match self.nodes.iter_mut().find(|m| m.id == meta.id) {
            Some(existing) => *existing = meta,
            None => self.nodes.push(meta),
        }
    }

    pub fn nodes(&self) -> impl Iterator<Item = &NodeMeta> {
        self.nodes.iter()
    }

    pub fn as_slice(&self) -> &[NodeMeta] {
        &self.nodes
    }

    /// Writes the file through a tempfile and rename, so a crash mid-write
    /// can't truncate the metadata.
    pub fn write(&self) -> Result<(), MetaError> {
        let text = self.to_text();
        let tmp = self.path.with_extension("kdl.tmp");
        fs_err::write(&tmp, text).map_err(|err| MetaError::Io {
            path: tmp.clone(),
            source: err,
        })?;
        fs_err::rename(&tmp, &self.path).map_err(|err| MetaError::Io {
            path: self.path.clone(),
            source: err,
        })?;
        Ok(())
    }

    fn to_text(&self) -> String {
        let mut out = format!("garden {}\n", block::quote(&self.name));
        for meta in &self.nodes {
            out.push_str(&format!(
                "\nnode {} {{\n",
                block::quote(&meta.id.to_string())
            ));
            block::write(&mut out, meta, 1);
            out.push_str("}\n");
        }
        out
    }
}

/// A `node` block's metadata, which in `viri.kdl` must have a slug and a
/// created time.
fn parse_node(id: NodeId, node: &KdlNode, text: &str) -> Result<NodeMeta, String> {
    let children = node
        .children()
        .ok_or_else(|| format!("node {id} has no `{{ }}` block"))?;
    let meta = block::parse(id, children.nodes(), text).map_err(|errors| {
        let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
        format!("node {id}: {}", errors.join("; "))
    })?;
    if meta.slug.is_none() {
        return Err(format!("node {id} has no `slug` line"));
    }
    if meta.created.is_none() {
        return Err(format!("node {id} has no `created` line"));
    }
    Ok(meta)
}

#[derive(Error, Diagnostic, Debug)]
pub enum MetaError {
    #[error("failed to read {}", .path)]
    #[diagnostic(code(viri_core::meta::io))]
    Io {
        path: Utf8PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse {}", .path)]
    #[diagnostic(code(viri_core::meta::parse))]
    Parse {
        path: Utf8PathBuf,
        #[source]
        source: KdlError,
    },

    #[error("{}: {message}", .path)]
    #[diagnostic(code(viri_core::meta::invalid))]
    Invalid { path: Utf8PathBuf, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const SAMPLE: &str = r#"garden "ai"

node "qmplyuym" {
    slug "viridian"
    created "2026-11-20T14:46:41Z"
    tags "project"
}

node "wopxuwkn" {
    slug "first-slice"
    created "2026-11-20T05:12:49Z"
    parent "qmplyuym"
    restaurant {
        url "https://example.com"
    }
}
"#;

    #[test]
    fn round_trips_the_canonical_format() {
        let meta = Meta::parse("viri.kdl".into(), SAMPLE).unwrap();
        assert_eq!(meta.garden_name(), "ai");
        assert_eq!(meta.to_text(), SAMPLE);
    }

    #[test]
    fn preserves_unknown_components() {
        let mut meta = Meta::parse("viri.kdl".into(), SAMPLE).unwrap();
        let node = meta
            .nodes
            .iter_mut()
            .find(|m| m.slug.as_deref() == Some("first-slice"))
            .unwrap();
        node.slug = Some("renamed".to_owned());
        let text = meta.to_text();
        assert!(text.contains("slug \"renamed\""));
        assert!(text.contains("    restaurant {\n        url \"https://example.com\"\n    }"));
    }

    #[test]
    fn ids_and_get() {
        let meta = Meta::parse("viri.kdl".into(), SAMPLE).unwrap();
        let id: NodeId = "qmplyuym".parse().unwrap();
        assert_eq!(
            meta.ids(),
            BTreeSet::from([id, "wopxuwkn".parse().unwrap()])
        );
        assert_eq!(meta.get(&id).unwrap().slug.as_deref(), Some("viridian"));
        assert_eq!(meta.get(&"zzzzzzzk".parse().unwrap()), None);
    }

    #[test]
    fn rejects_malformed_files() {
        for bad in [
            "node \"qmplyuym\" {\n}",
            "garden \"ai\"\nnode \"nope!\" {\n}\n",
            "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n    created \"2026-11-20T14:46:41Z\"\n}\nnode \"qmplyuym\" {\n    slug \"b\"\n}\n",
            "garden \"ai\"\ngarden \"ai\"\n",
            "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n}\n",
        ] {
            assert!(Meta::parse("viri.kdl".into(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_each_malformed_piece() {
        let cases = [
            ("garden \"ai\"\nnode \"qmplyuym\"\n", "has no `{ }` block"),
            (
                "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n    created \"2026-11-20T14:46:41Z\"\n    created \"2026-11-21T10:00:00Z\"\n}\n",
                "`created` appears twice",
            ),
            (
                "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n    created \"2026-11-20T14:46:41Z\"\n    parent \"nope\"\n}\n",
                "is not a node id",
            ),
            (
                "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n    created \"2026-11-20T14:46:41Z\"\n    tags \"a\" \"b\"\n}\n",
                "exactly one argument",
            ),
            (
                "garden \"ai\"\nnode \"qmplyuym\" {\n    slug 42\n    created \"2026-11-20T14:46:41Z\"\n}\n",
                "expects a string",
            ),
            (
                "garden \"ai\"\nnode \"qmplyuym\" {\n    slug \"a\"\n    created \"2026-11-20T14:46:41Z\"\n}\nnode \"qmplyuym\" {\n    slug \"b\"\n    created \"2026-11-20T14:46:41Z\"\n}\n",
                "appears twice",
            ),
        ];
        for (text, expected) in cases {
            let err = Meta::parse("viri.kdl".into(), text).expect_err("rejected");
            let MetaError::Invalid { message, .. } = err else {
                unreachable!();
            };
            assert!(
                message.contains(expected),
                "{message} should mention {expected}"
            );
        }
    }

    #[test]
    fn open_reports_missing_and_unparsable_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = Utf8PathBuf::try_from(dir.path().join("viri.kdl")).unwrap();
        assert!(matches!(Meta::open(&path), Err(MetaError::Io { .. })));
        fs_err::write(&path, "garden \"unterminated").unwrap();
        assert!(matches!(Meta::open(&path), Err(MetaError::Parse { .. })));
    }

    #[test]
    fn write_fails_when_the_filesystem_rejects_it() {
        let dir = tempfile::TempDir::new().unwrap();
        // A directory squatting on the tempfile path makes the write fail.
        let path = Utf8PathBuf::try_from(dir.path().join("viri.kdl")).unwrap();
        fs_err::create_dir(dir.path().join("viri.kdl.tmp")).unwrap();
        let meta = Meta::parse(path.clone(), SAMPLE).unwrap();
        assert!(matches!(meta.write(), Err(MetaError::Io { .. })));

        // A directory on the final path makes the rename fail.
        let dir = tempfile::TempDir::new().unwrap();
        let path = Utf8PathBuf::try_from(dir.path().join("viri.kdl")).unwrap();
        fs_err::create_dir(&path).unwrap();
        let meta = Meta::parse(path.clone(), SAMPLE).unwrap();
        assert!(matches!(meta.write(), Err(MetaError::Io { .. })));
    }

    #[test]
    fn renders_property_entries_and_nested_children_of_extras() {
        let text = concat!(
            "garden \"ai\"\n\n",
            "node \"qmplyuym\" {\n",
            "    slug \"x\"\n",
            "    created \"2026-11-20T14:46:41Z\"\n",
            "    restaurant \"mama\" url=\"https://example.com\"\n",
            "}\n",
        );
        let meta = Meta::parse("viri.kdl".into(), text).unwrap();
        let out = meta.to_text();
        assert!(
            out.contains("restaurant \"mama\" url=\"https://example.com\""),
            "{out}"
        );
    }
}

#[cfg(test)]
mod coverage {
    use super::tests::SAMPLE;
    use super::*;

    #[test]
    fn upserted_nodes_without_slug_or_created_render_without_them() {
        let mut meta = Meta::parse("viri.kdl".into(), SAMPLE).unwrap();
        let id: NodeId = "zzzzzzzk".parse().unwrap();
        meta.upsert(NodeMeta {
            id,
            slug: None,
            created: None,
            tags: vec![],
            parents: vec![],
            extra: vec![],
        });
        let out = meta.to_text();
        let block = out.split("node \"zzzzzzzk\"").nth(1).unwrap();
        assert!(
            !block.contains("slug") && !block.contains("created"),
            "{out}"
        );
    }

    #[test]
    fn non_string_extra_values_render_as_literals() {
        let text = concat!(
            "garden \"ai\"\n\n",
            "node \"qmplyuym\" {\n",
            "    slug \"x\"\n",
            "    created \"2026-11-20T14:46:41Z\"\n",
            "    seating 4\n",
            "}\n",
        );
        let meta = Meta::parse("viri.kdl".into(), text).unwrap();
        assert!(meta.to_text().contains("seating 4"), "{}", meta.to_text());
    }
}
