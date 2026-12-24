//! The KDL form of a node's metadata: the children of its `node` block in
//! `viri.kdl`. The edit buffer's frontmatter uses the same form, so this one
//! mapping serves both.
//!
//! The writer quotes every string, so its output is the canonical form. The
//! parser accepts any valid KDL v2, bare strings included.

use std::str::FromStr;

use jiff::Timestamp;
use kdl::KdlNode;
use kdl::KdlValue;

use crate::id::NodeId;
use crate::schema::NodeMeta;
use crate::schema::ValidationError;

const INDENT: &str = "    ";

/// Writes `meta`'s fields and components, one KDL node per line, indented
/// `depth` levels. The id is the caller's: `viri.kdl` puts it on the `node`
/// line and the buffer gives it a line of its own.
pub fn write(out: &mut String, meta: &NodeMeta, depth: usize) {
    if let Some(slug) = &meta.slug {
        write_field(out, depth, "slug", slug);
    }
    if let Some(created) = meta.created {
        write_field(out, depth, "created", &created.to_string());
    }
    write_list(out, depth, "tags", meta.tags.iter().cloned());
    write_list(
        out,
        depth,
        "parents",
        meta.parents.iter().map(ToString::to_string),
    );
    write_list(
        out,
        depth,
        "sources",
        meta.sources.iter().map(ToString::to_string),
    );
    for node in &meta.extra {
        write_node(out, node, depth);
    }
}

/// Writes a `name "a" "b"` line, or nothing when there are no values.
fn write_list(out: &mut String, depth: usize, name: &str, values: impl Iterator<Item = String>) {
    let mut values = values.peekable();
    if values.peek().is_none() {
        return;
    }
    out.push_str(&INDENT.repeat(depth));
    out.push_str(name);
    for value in values {
        out.push(' ');
        out.push_str(&quote(&value));
    }
    out.push('\n');
}

/// Writes a `name "value"` line.
pub fn write_field(out: &mut String, depth: usize, name: &str, value: &str) {
    out.push_str(&INDENT.repeat(depth));
    out.push_str(name);
    out.push(' ');
    out.push_str(&quote(value));
    out.push('\n');
}

/// Writes a component in the canonical style, normalizing whatever
/// formatting it was parsed with. Comments inside it are lost; its data,
/// type annotations included, is not.
fn write_node(out: &mut String, node: &KdlNode, depth: usize) {
    let indent = INDENT.repeat(depth);
    out.push_str(&indent);
    if let Some(ty) = node.ty() {
        out.push_str(&format!("({ty})"));
    }
    out.push_str(&node.name().to_string());
    for entry in node.entries() {
        out.push(' ');
        if let Some(name) = entry.name() {
            out.push_str(&format!("{name}="));
        }
        if let Some(ty) = entry.ty() {
            out.push_str(&format!("({ty})"));
        }
        out.push_str(&literal(entry.value()));
    }
    if let Some(children) = node.children() {
        out.push_str(" {\n");
        for child in children.nodes() {
            write_node(out, child, depth.saturating_add(1));
        }
        out.push_str(&indent);
        out.push_str("}\n");
    } else {
        out.push('\n');
    }
}

/// A KDL literal for a value, with strings always quoted; `KdlValue`'s own
/// `Display` writes plain strings bare, which isn't the canonical form.
fn literal(value: &KdlValue) -> String {
    match value {
        KdlValue::String(s) => quote(s),
        other => other.to_string(),
    }
}

/// A quoted KDL string.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len().saturating_add(2));
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reads a node's fields and components from KDL nodes parsed out of
/// `source`. Returns every problem, each at its field path and its line in
/// `source`. `slug` and `created` may be missing; requiring them is the
/// caller's call.
pub fn parse<'a>(
    id: NodeId,
    nodes: impl IntoIterator<Item = &'a KdlNode>,
    source: &str,
) -> Result<NodeMeta, Vec<ValidationError>> {
    let mut meta = NodeMeta {
        id,
        slug: None,
        created: None,
        tags: Vec::new(),
        parents: Vec::new(),
        sources: Vec::new(),
        extra: Vec::new(),
    };
    let mut errors = Vec::new();
    let mut seen_slug = false;
    let mut seen_created = false;
    let mut tag_count = 0usize;
    let mut parent_count = 0usize;
    let mut source_count = 0usize;

    for node in nodes {
        let line = line_of(source, node);
        let mut fail = |path: String, message: String| {
            errors.push(ValidationError::new(path, message).at_line(line))
        };
        match node.name().value() {
            "slug" => {
                if seen_slug {
                    fail("slug".to_owned(), "`slug` appears twice".to_owned());
                    continue;
                }
                seen_slug = true;
                match field_value(node) {
                    Ok(slug) => meta.slug = Some(slug),
                    Err(message) => fail("slug".to_owned(), message),
                }
            }
            "created" => {
                if seen_created {
                    fail("created".to_owned(), "`created` appears twice".to_owned());
                    continue;
                }
                seen_created = true;
                match field_value(node).and_then(|raw| {
                    Timestamp::from_str(&raw)
                        .map_err(|err| format!("`{raw}` is not an RFC 3339 timestamp: {err}"))
                }) {
                    Ok(created) => meta.created = Some(created),
                    Err(message) => fail("created".to_owned(), message),
                }
            }
            "tags" => {
                for (path, value) in list_values(node, &mut tag_count) {
                    match value {
                        Ok(tag) => meta.tags.push(tag),
                        Err(message) => fail(path, message),
                    }
                }
            }
            "parents" => {
                for (path, value) in list_values(node, &mut parent_count) {
                    match value.and_then(|raw| parse_id(&raw)) {
                        Ok(parent) => meta.parents.push(parent),
                        Err(message) => fail(path, message),
                    }
                }
            }
            "sources" => {
                for (path, value) in list_values(node, &mut source_count) {
                    match value.and_then(|raw| parse_id(&raw)) {
                        Ok(source) => meta.sources.push(source),
                        Err(message) => fail(path, message),
                    }
                }
            }
            // Renamed when they became lists. Without this, an old line would
            // load as an unknown component and silently stop linking.
            old @ ("parent" | "source") => fail(
                old.to_owned(),
                format!("`{old}` is now `{old}s`, which takes one or more ids"),
            ),
            "id" => fail(
                "id".to_owned(),
                "`id` is reserved for the node's own id".to_owned(),
            ),
            _ => {
                let mut component = node.clone();
                component.clear_format_recursive();
                meta.extra.push(component);
            }
        }
    }

    if errors.is_empty() {
        Ok(meta)
    } else {
        Err(errors)
    }
}

/// The 1-based line in `source` where `node`'s name starts.
pub fn line_of(source: &str, node: &KdlNode) -> usize {
    let offset = node.name().span().offset();
    source
        .bytes()
        .take(offset)
        .filter(|&b| b == b'\n')
        .count()
        .saturating_add(1)
}

/// A field's value: one string argument and nothing else.
pub fn field_value(node: &KdlNode) -> Result<String, String> {
    if node.children().is_some() {
        return Err(format!("`{}` takes no `{{ }}` block", node.name().value()));
    }
    only_string_arg(node)
}

/// Each value of a list field such as `tags "a" "b"`, with its path, such
/// as `tags[3]`. `count` numbers values across every line of the field, so
/// paths count values, not lines; a line with no usable values takes one
/// number for its error.
fn list_values(node: &KdlNode, count: &mut usize) -> Vec<(String, Result<String, String>)> {
    let name = node.name().value();
    let mut next = || {
        let path = format!("{name}[{count}]");
        *count = count.saturating_add(1);
        path
    };
    if node.children().is_some() {
        return vec![(next(), Err(format!("`{name}` takes no `{{ }}` block")))];
    }
    if node.entries().is_empty() {
        return vec![(next(), Err(format!("`{name}` expects at least one value")))];
    }
    node.entries()
        .iter()
        .map(|entry| {
            let value = match (entry.name(), entry.value().as_string()) {
                (Some(property), _) => Err(format!(
                    "`{name}` takes values, not a property like `{property}=`"
                )),
                (None, None) => Err(format!("`{name}` expects strings, got `{}`", entry.value())),
                (None, Some(value)) => Ok(value.to_owned()),
            };
            (next(), value)
        })
        .collect()
}

fn parse_id(raw: &str) -> Result<NodeId, String> {
    NodeId::from_str(raw).map_err(|err| format!("`{raw}`: {err}"))
}

/// A node's single string argument; properties count as extra arguments.
pub(crate) fn only_string_arg(node: &KdlNode) -> Result<String, String> {
    match node.entries() {
        [entry] if entry.name().is_none() => {
            entry.value().as_string().map(str::to_owned).ok_or_else(|| {
                format!(
                    "`{}` expects a string, got `{}`",
                    node.name().value(),
                    entry.value()
                )
            })
        }
        _ => Err(format!(
            "`{}` expects exactly one argument",
            node.name().value()
        )),
    }
}

#[cfg(test)]
mod tests {
    use kdl::KdlDocument;

    use super::*;

    fn id() -> NodeId {
        "zkqpmzxy".parse().unwrap()
    }

    fn parse_text(text: &str) -> Result<NodeMeta, Vec<ValidationError>> {
        let doc: KdlDocument = text.parse().unwrap();
        parse(id(), doc.nodes(), text)
    }

    fn written(meta: &NodeMeta) -> String {
        let mut out = String::new();
        write(&mut out, meta, 0);
        out
    }

    #[test]
    fn bare_and_quoted_strings_read_the_same() {
        let bare = parse_text(
            "slug harissa\ntags recipe dinner\ntags spicy\nparents qmplyuym wopxuwkn\nsources wopxuwkn\n",
        )
        .unwrap();
        let quoted = parse_text(
            "slug \"harissa\"\ntags \"recipe\" \"dinner\"\ntags \"spicy\"\nparents \"qmplyuym\" \"wopxuwkn\"\nsources \"wopxuwkn\"\n",
        )
        .unwrap();
        assert_eq!(bare, quoted);
        assert_eq!(bare.tags, ["recipe", "dinner", "spicy"]);
        // Values split across lines are written back on one.
        assert_eq!(
            written(&bare),
            "slug \"harissa\"\ntags \"recipe\" \"dinner\" \"spicy\"\nparents \"qmplyuym\" \"wopxuwkn\"\nsources \"wopxuwkn\"\n"
        );
    }

    #[test]
    fn components_round_trip_with_types_properties_and_children() {
        let text = concat!(
            "(recipe)restaurant \"mama\" url=\"https://example.com\" seats=(u8)4 open=#true {\n",
            "    \"two words\" \"a\\tb\\\\c\\\"d\\re\\u{1}\\b\\f\\n\"\n",
            "}\n",
        );
        let meta = parse_text(text).unwrap();
        assert_eq!(written(&meta), text);
        assert_eq!(parse_text(&written(&meta)).unwrap(), meta);
    }

    #[test]
    fn a_lone_property_is_not_a_field_value() {
        let errors: Vec<String> = parse_text("slug x=\"harissa\"\n")
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            errors,
            ["slug (line 1): `slug` expects exactly one argument"]
        );
    }

    #[test]
    fn names_each_problem_at_its_path_and_line() {
        let text = concat!(
            "slug 42\n",
            "slug \"again\"\n",
            "created \"yesterday\"\n",
            "created \"2026-11-20T14:46:41Z\"\n",
            "tags \"a\" \"b\"\n",
            "tags x=\"y\"\n",
            "parents \"nope\"\n",
            "parents \"qmplyuym\" {\n}\n",
            "id \"zkqpmzxy\"\n",
            "sources \"qmplyuym\" 7\n",
            "tags 3 ok\n",
            "tags\n",
            "tags \"c\" {\n}\n",
            "parent \"qmplyuym\"\n",
            "source \"qmplyuym\"\n",
        );
        let errors: Vec<String> = parse_text(text)
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            errors,
            [
                "slug (line 1): `slug` expects a string, got `42`",
                "slug (line 2): `slug` appears twice",
                "created (line 3): `yesterday` is not an RFC 3339 timestamp: failed to parse four digit integer as year: invalid digit, expected 0-9 but got y",
                "created (line 4): `created` appears twice",
                "tags[2] (line 6): `tags` takes values, not a property like `x=`",
                "parents[0] (line 7): `nope`: invalid node id: expected eight characters from the alphabet k-z",
                "parents[1] (line 8): `parents` takes no `{ }` block",
                "id (line 10): `id` is reserved for the node's own id",
                "sources[1] (line 11): `sources` expects strings, got `7`",
                "tags[3] (line 12): `tags` expects strings, got `3`",
                "tags[5] (line 13): `tags` expects at least one value",
                "tags[6] (line 14): `tags` takes no `{ }` block",
                "parent (line 16): `parent` is now `parents`, which takes one or more ids",
                "source (line 17): `source` is now `sources`, which takes one or more ids",
            ]
        );
    }
}
