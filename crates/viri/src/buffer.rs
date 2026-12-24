//! The edit buffer: a node's metadata as KDL frontmatter between `---`
//! fences, then its body.
//!
//! The frontmatter is an `id` line followed by the node's block as
//! `viri.kdl` writes it, through [`viri_core::block`]. Errors go back to the
//! user as `// viri:` comments just inside the opening fence.

use kdl::KdlDocument;
use kdl::KdlError;
use kdl::KdlNode;
use viri_core::block;
use viri_core::id::NodeId;
use viri_core::schema::NodeMeta;
use viri_core::schema::ValidationError;

const FENCE: &str = "---\n";

/// Starts every error comment, so the next round can strip them.
const MARK: &str = "// viri: ";

/// A parsed or rendered edit buffer.
#[derive(Clone, Debug)]
pub struct Buffer {
    pub meta: NodeMeta,
    pub body: Option<String>,
}

impl Buffer {
    pub fn new(meta: NodeMeta, body: Option<String>) -> Self {
        Self { meta, body }
    }
}

/// Renders a buffer as frontmatter plus body. A node without a slug gets
/// `slug ""`, a line for the user to fill in.
pub fn render(buffer: &Buffer) -> String {
    let mut out = String::from(FENCE);
    block::write_field(&mut out, 0, "id", &buffer.meta.id.to_string());
    let meta = NodeMeta {
        slug: Some(buffer.meta.slug.clone().unwrap_or_default()),
        ..buffer.meta.clone()
    };
    block::write(&mut out, &meta, 0);
    out.push_str(FENCE);
    if let Some(body) = &buffer.body {
        out.push_str(body);
    }
    out
}

/// Parses an edited buffer back into a node. `expected_id` pins the buffer to
/// the node being edited. Every problem is reported with a field path and,
/// where it has one, its line in the buffer.
pub fn parse(text: &str, expected_id: &NodeId) -> Result<Buffer, Vec<ValidationError>> {
    parse_frontmatter(text, expected_id).map(|(buffer, _)| buffer)
}

/// Parses an edited buffer and validates its node against the garden's
/// nodes (`garden`), locating each validation error at its buffer line.
pub fn check(
    text: &str,
    expected_id: &NodeId,
    garden: &[NodeMeta],
) -> Result<Buffer, Vec<ValidationError>> {
    let (buffer, frontmatter) = parse_frontmatter(text, expected_id)?;
    let errors = buffer.meta.validate(garden);
    if errors.is_empty() {
        return Ok(buffer);
    }
    Err(errors
        .into_iter()
        .map(|error| match frontmatter.line_for(&error.path) {
            Some(line) => error.at_line(line),
            None => error,
        })
        .collect())
}

/// The parsed frontmatter, kept to locate validation errors.
struct Frontmatter {
    /// The frontmatter with the opening fence's line left empty, so KDL
    /// line numbers are buffer line numbers.
    source: String,
    doc: KdlDocument,
}

impl Frontmatter {
    /// The line of the node a validation path such as `slug`,
    /// `parents[1]`, or `url.href` names.
    fn line_for(&self, path: &str) -> Option<usize> {
        if let Some((component, field)) = path.split_once('.') {
            let component = find(self.doc.nodes(), component, 0)?;
            let (field, index) = split_index(field)?;
            let field = find(component.children()?.nodes(), field, index)?;
            return Some(block::line_of(&self.source, field));
        }
        let (field, index) = split_index(path)?;
        let node = match field {
            "tags" | "parents" | "sources" => find_value(self.doc.nodes(), field, index),
            other => find(self.doc.nodes(), other, index),
        }?;
        Some(block::line_of(&self.source, node))
    }
}

/// The line of list field `name` that holds its `index`th value. A line
/// counts one per value, and a line with none counts one, as
/// `block::parse` numbers them.
fn find_value<'a>(nodes: &'a [KdlNode], name: &str, index: usize) -> Option<&'a KdlNode> {
    let mut seen = 0_usize;
    nodes
        .iter()
        .filter(|node| node.name().value() == name)
        .find(|node| {
            seen = seen.saturating_add(node.entries().len().max(1));
            index < seen
        })
}

/// Splits `parents[1]` into `("parents", 1)`; a bare name has index 0.
fn split_index(path: &str) -> Option<(&str, usize)> {
    match path.strip_suffix(']').and_then(|p| p.split_once('[')) {
        Some((field, index)) => Some((field, index.parse().ok()?)),
        None => Some((path, 0)),
    }
}

fn find<'a>(nodes: &'a [KdlNode], name: &str, index: usize) -> Option<&'a KdlNode> {
    nodes
        .iter()
        .filter(|node| node.name().value() == name)
        .nth(index)
}

fn parse_frontmatter(
    text: &str,
    expected_id: &NodeId,
) -> Result<(Buffer, Frontmatter), Vec<ValidationError>> {
    let Some(rest) = text.strip_prefix(FENCE) else {
        return Err(vec![ValidationError::new(
            "(buffer)",
            "the buffer must start with a `---` line",
        )]);
    };
    let Some((frontmatter, body)) = rest.split_once("\n---\n") else {
        return Err(vec![ValidationError::new(
            "(buffer)",
            "the frontmatter has no closing `---` line",
        )]);
    };
    let source = format!("\n{frontmatter}");
    let doc: KdlDocument = source.parse().map_err(|err| syntax_errors(&err, &source))?;

    let mut errors = check_ids(&doc, &source, expected_id);
    let fields = doc
        .nodes()
        .iter()
        .filter(|node| node.name().value() != "id");
    let meta = match block::parse(*expected_id, fields, &source) {
        Ok(meta) => meta,
        Err(block_errors) => {
            errors.extend(block_errors);
            return Err(errors);
        }
    };
    if !errors.is_empty() {
        return Err(errors);
    }

    let buffer = Buffer {
        meta: NodeMeta {
            slug: meta.slug.filter(|slug| !slug.is_empty()),
            ..meta
        },
        body: Some(body.to_owned()).filter(|body| !body.is_empty()),
    };
    Ok((buffer, Frontmatter { source, doc }))
}

/// Problems with the `id` lines. The id is optional, since `expected_id`
/// pins the node, but one that's there must be that id.
fn check_ids(doc: &KdlDocument, source: &str, expected_id: &NodeId) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    let ids = doc
        .nodes()
        .iter()
        .filter(|node| node.name().value() == "id");
    for (i, node) in ids.enumerate() {
        let error = |message: String| {
            ValidationError::new("id", message).at_line(block::line_of(source, node))
        };
        if i > 0 {
            errors.push(error("`id` appears twice".to_owned()));
            continue;
        }
        let id = block::field_value(node).and_then(|raw| {
            raw.parse::<NodeId>()
                .map_err(|err| format!("`{raw}`: {err}"))
        });
        match id {
            Ok(id) if id == *expected_id => {}
            Ok(id) => errors.push(error(format!(
                "cannot change a node's id from {expected_id} to {id}"
            ))),
            Err(message) => errors.push(error(message)),
        }
    }
    errors
}

/// KDL syntax errors, at their buffer lines.
fn syntax_errors(err: &KdlError, source: &str) -> Vec<ValidationError> {
    err.diagnostics
        .iter()
        .map(|diagnostic| {
            let line = source
                .bytes()
                .take(diagnostic.span.offset())
                .filter(|&b| b == b'\n')
                .count()
                .saturating_add(1);
            ValidationError::new("(buffer)", diagnostic.to_string()).at_line(line)
        })
        .collect()
}

/// Puts errors in `text` as comments just inside the opening fence, where
/// KDL skips them, shifting their line numbers past the comments. A buffer
/// that lost its opening fence gets it back.
pub fn annotate(text: &str, errors: &[ValidationError]) -> String {
    let mut out = String::from(FENCE);
    out.push_str(&format!(
        "{MARK}{} error(s), fix them and save again\n",
        errors.len()
    ));
    for error in annotated_errors(errors) {
        out.push_str(&format!("{MARK}{error}\n"));
    }
    out.push_str(text.strip_prefix(FENCE).unwrap_or(text));
    out
}

/// `errors` with their lines moved to where [`annotate`]'s output puts
/// them, past the comments it adds.
pub fn annotated_errors(errors: &[ValidationError]) -> Vec<ValidationError> {
    let shift = errors.len().saturating_add(1);
    errors
        .iter()
        .map(|error| ValidationError {
            line: error.line.map(|line| line.saturating_add(shift)),
            ..error.clone()
        })
        .collect()
}

/// Removes the comments [`annotate`] added, so a buffer's line numbers are
/// its own again.
pub fn strip_annotations(text: &str) -> String {
    let Some(mut rest) = text.strip_prefix(FENCE) else {
        return text.to_owned();
    };
    while rest.starts_with(MARK) {
        rest = rest.split_once('\n').map_or("", |(_, after)| after);
    }
    format!("{FENCE}{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn id() -> NodeId {
        "zkqpmzxy".parse().unwrap()
    }

    pub(super) fn errors_of(text: &str) -> Vec<String> {
        parse(text, &id())
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn stub(id: &str) -> NodeMeta {
        NodeMeta::new(id.parse().unwrap())
    }

    fn meta() -> NodeMeta {
        NodeMeta {
            id: id(),
            slug: Some("harissa".to_owned()),
            created: Some("2026-11-21T10:00:00Z".parse().unwrap()),
            tags: vec!["recipe".to_owned()],
            parents: vec!["qmplyuym".parse().unwrap()],
            sources: vec![],
            extra: vec![],
        }
    }

    #[test]
    fn renders_the_viri_kdl_block_after_the_id() {
        let text = render(&Buffer::new(meta(), Some("Blend.\n".to_owned())));
        assert_eq!(
            text,
            concat!(
                "---\n",
                "id \"zkqpmzxy\"\n",
                "slug \"harissa\"\n",
                "created \"2026-11-21T10:00:00Z\"\n",
                "tags \"recipe\"\n",
                "parents \"qmplyuym\"\n",
                "---\n",
                "Blend.\n",
            )
        );
    }

    #[test]
    fn a_node_without_a_slug_gets_an_empty_one_to_fill() {
        let meta = NodeMeta {
            slug: None,
            created: None,
            ..meta()
        };
        let text = render(&Buffer::new(meta, None));
        assert!(text.contains("\nslug \"\"\n"), "{text}");
        assert!(!text.contains("created"), "{text}");
        assert_eq!(parse(&text, &id()).unwrap().meta.slug, None);
    }

    #[test]
    fn nothing_after_the_closing_fence_is_no_body() {
        let parsed = parse("---\nslug x\n---\n", &id()).unwrap();
        assert_eq!(parsed.body, None);
        assert_eq!(parsed.meta.slug.as_deref(), Some("x"));
    }

    #[test]
    fn rejects_buffers_without_both_fences() {
        assert_eq!(
            errors_of("slug x\n---\n"),
            ["(buffer): the buffer must start with a `---` line"]
        );
        assert_eq!(
            errors_of("---\nslug x\n"),
            ["(buffer): the frontmatter has no closing `---` line"]
        );
    }

    #[test]
    fn syntax_errors_name_their_buffer_line() {
        let errors = errors_of("---\nslug x\nslug \"unterminated\n---\n");
        assert!(!errors.is_empty());
        assert!(
            errors.iter().all(|e| e.starts_with("(buffer) (line 3): ")),
            "{errors:?}"
        );
    }

    #[test]
    fn the_id_is_pinned() {
        assert_eq!(
            errors_of("---\nid \"nope!\"\nid \"zkqpmzxy\"\nslug x\nid qmplyuym\n---\n"),
            [
                "id (line 2): `nope!`: invalid node id: expected eight characters from the alphabet k-z",
                "id (line 3): `id` appears twice",
                "id (line 5): `id` appears twice",
            ]
        );
        assert_eq!(
            errors_of("---\nid qmplyuym\n---\n"),
            ["id (line 2): cannot change a node's id from zkqpmzxy to qmplyuym"]
        );
    }

    #[test]
    fn id_and_field_errors_are_reported_together() {
        assert_eq!(
            errors_of("---\nid qmplyuym\nslug 42\n---\n"),
            [
                "id (line 2): cannot change a node's id from zkqpmzxy to qmplyuym",
                "slug (line 3): `slug` expects a string, got `42`",
            ]
        );
    }

    #[test]
    fn check_locates_validation_errors() {
        let text = concat!(
            "---\n",
            "id zkqpmzxy\n",
            "slug Not-Kebab\n",
            "tags ok \"two words\"\n",
            // The first value of a later line, where an off-by-one would
            // land on the line before.
            "tags \"three more words\" fine\n",
            "parents qmplyuym\n",
            "---\n",
        );
        let errors: Vec<String> = check(text, &id(), &[])
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            errors,
            [
                "slug (line 3): expected kebab-case: lowercase letters, digits, and hyphens",
                "created: required",
                "tags[1] (line 4): tags must be single words without whitespace",
                "tags[2] (line 5): tags must be single words without whitespace",
                "parents[0] (line 6): unknown node id qmplyuym",
            ]
        );
        assert!(
            check(
                &render(&Buffer::new(meta(), None)),
                &id(),
                &[stub("qmplyuym")]
            )
            .is_ok()
        );
    }

    #[test]
    fn check_locates_url_errors_at_the_href_line() {
        let text = "---\nid zkqpmzxy\nslug a\ncreated \"2026-11-21T10:00:00Z\"\nurl {\n    href \"/relative\"\n}\n---\n";
        let errors = check(text, &id(), &[]).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].path, "url.href");
        assert_eq!(errors[0].line, Some(6));
        let missing = text.replace("    href \"/relative\"\n", "");
        let errors = check(&missing, &id(), &[]).unwrap_err();
        assert_eq!(errors[0].to_string(), "url.href: required");
    }

    #[test]
    fn annotations_shift_lines_and_strip_back_out() {
        let text = "---\nid zkqpmzxy\nslug Bad\n---\nbody\n";
        let errors = check(text, &id(), &[]).unwrap_err();
        let annotated = annotate(text, &errors);
        assert_eq!(
            annotated,
            concat!(
                "---\n",
                "// viri: 2 error(s), fix them and save again\n",
                "// viri: slug (line 6): expected kebab-case: lowercase letters, digits, and hyphens\n",
                "// viri: created: required\n",
                "id zkqpmzxy\n",
                "slug Bad\n",
                "---\n",
                "body\n",
            )
        );
        assert_eq!(strip_annotations(&annotated), text);
        assert_eq!(
            check(&annotated, &id(), &[]).unwrap_err().len(),
            2,
            "an annotated buffer still parses"
        );
    }

    #[test]
    fn annotating_a_fenceless_buffer_restores_the_fence() {
        let text = "id zkqpmzxy\n---\n";
        let annotated = annotate(text, &parse(text, &id()).unwrap_err());
        assert!(
            annotated.starts_with("---\n// viri: 1 error(s)"),
            "{annotated}"
        );
        assert!(annotated.ends_with("\nid zkqpmzxy\n---\n"), "{annotated}");
        assert_eq!(strip_annotations(text), text);
    }
}
