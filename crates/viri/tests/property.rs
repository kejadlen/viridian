//! Property tests for node ids and the edit buffer.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::collections::BTreeSet;

use hegel::Generator;
use hegel::TestCase;
use hegel::generators as gs;
use hegel::test;
use viri::buffer;
use viri_core::id::NodeId;
use viri_core::id::resolve_prefix;
use viri_core::id::shortest_prefix;
use viri_core::schema::NodeMeta;

/// Draws a node id from a random u32.
fn node_id(tc: &TestCase) -> NodeId {
    let n = tc.draw(gs::integers::<u32>());
    let mut bytes = [0u8; 4];
    bytes.copy_from_slice(&n.to_be_bytes());
    NodeId::from_bytes(bytes)
}

#[test]
fn ids_round_trip_through_their_display_form(tc: TestCase) {
    let id = node_id(&tc);
    let text = id.to_string();
    assert_eq!(text.len(), 8);
    assert!(text.bytes().all(|b| (b'k'..=b'z').contains(&b)), "{text}");
    assert_eq!(text.parse::<NodeId>().unwrap(), id);
}

#[test]
fn shortest_prefixes_resolve_back_to_their_id(tc: TestCase) {
    let ids: BTreeSet<NodeId> = tc
        .draw(gs::vecs(id_gen()).max_size(50).unique(true))
        .into_iter()
        .collect();
    if ids.is_empty() {
        return;
    }
    for id in &ids {
        let prefix = shortest_prefix(id, &ids);
        assert!(prefix.as_str().len() <= 8);
        assert_eq!(resolve_prefix(&prefix, &ids).unwrap(), *id);
    }
}

/// Draws an unknown component: a name no field uses, with a string
/// argument, a numeric property, and sometimes a child.
fn component(tc: &TestCase) -> kdl::KdlNode {
    let name = tc.draw(gs::from_regex("[a-z]{1,8}").filter(|name: &String| {
        ![
            "id", "slug", "created", "tags", "parent", "parents", "source", "sources",
        ]
        .contains(&name.as_str())
    }));
    let value = tc.draw(gs::from_regex("[ -~\t\n]{0,20}"));
    let count = tc.draw(gs::integers::<i64>());
    let text = format!(
        "{name} {} count={count}{}",
        viri_core::block::quote(&value),
        if tc.draw(gs::booleans()) {
            " { child #true }"
        } else {
            ""
        }
    );
    let doc: kdl::KdlDocument = text.parse().unwrap();
    let mut node = doc.nodes()[0].clone();
    node.clear_format_recursive();
    node
}

#[test]
fn buffers_round_trip_through_render_and_parse(tc: TestCase) {
    let id = node_id(&tc);
    let tags: Vec<String> = tc
        .draw(
            gs::vecs(gs::from_regex("[a-z0-9-]{1,8}"))
                .max_size(4)
                .unique(true),
        )
        .into_iter()
        .collect();
    let parents: Vec<NodeId> = tc
        .draw(gs::vecs(id_gen()).max_size(3).unique(true))
        .into_iter()
        .collect();
    let sources: Vec<NodeId> = tc
        .draw(gs::vecs(id_gen()).max_size(3).unique(true))
        .into_iter()
        .collect();
    let extra: Vec<kdl::KdlNode> = (0..tc.draw(gs::integers::<usize>().max_value(3)))
        .map(|_| component(&tc))
        .collect();
    let body = tc.draw(gs::from_regex("[ -~\n\t]{1,60}"));

    let meta = NodeMeta {
        id,
        slug: Some("round-trip".to_owned()),
        created: Some(viri_core::schema::now()),
        tags,
        parents,
        sources,
        extra,
    };
    let rendered = buffer::render(&buffer::Buffer::new(meta.clone(), Some(body.clone())));
    let parsed = buffer::parse(&rendered, &id).unwrap();
    assert_eq!(parsed.meta, meta);
    assert_eq!(parsed.body.as_deref(), Some(body.as_str()));
    assert_eq!(
        buffer::render(&parsed),
        rendered,
        "rendering is a fixed point"
    );
}

#[test]
fn a_changed_id_is_always_rejected(tc: TestCase) {
    let id = node_id(&tc);
    let other = node_id(&tc);
    if id == other {
        return;
    }
    let rendered = buffer::render(&buffer::Buffer::new(meta(id), None));
    let tampered = rendered.replace(&id.to_string(), &other.to_string());
    let errors = buffer::parse(&tampered, &id).unwrap_err();
    assert!(
        errors.iter().any(|e| e.path == "id" && e.line == Some(2)),
        "{errors:?}"
    );
}

#[test]
fn bodies_containing_frontmatter_fences_round_trip_verbatim(tc: TestCase) {
    let id = node_id(&tc);
    let pre = tc.draw(gs::from_regex("[a-zA-Z ,.!]{0,20}"));
    let post = tc.draw(gs::from_regex("[a-zA-Z ,.!\n]{0,20}"));
    let body = format!("{pre}\n---\n{post}");

    let rendered = buffer::render(&buffer::Buffer::new(meta(id), Some(body.clone())));
    let parsed = buffer::parse(&rendered, &id).unwrap();
    assert_eq!(
        parsed.body.as_deref(),
        Some(body.as_str()),
        "the first fence closes the frontmatter"
    );
}

#[test]
fn timestamps_round_trip_exactly(tc: TestCase) {
    let id = node_id(&tc);
    let second = tc.draw(gs::integers::<i64>().min_value(0).max_value(4_102_444_800));
    let nanosecond = tc.draw(gs::integers::<i32>().min_value(0).max_value(999_999_999));
    let created = jiff::Timestamp::new(second, nanosecond).unwrap();

    let meta = NodeMeta {
        created: Some(created),
        ..meta(id)
    };
    let rendered = buffer::render(&buffer::Buffer::new(meta, None));
    let parsed = buffer::parse(&rendered, &id).unwrap();
    assert_eq!(parsed.meta.created, Some(created));
}

#[test]
fn bare_and_quoted_strings_parse_identically(tc: TestCase) {
    let id = node_id(&tc);
    let slug = tc.draw(gs::from_regex("[a-z][a-z0-9-]{0,8}"));
    let tags: Vec<String> = tc
        .draw(
            gs::vecs(gs::from_regex("[a-z][a-z0-9-]{0,7}"))
                .max_size(4)
                .unique(true),
        )
        .into_iter()
        .collect();
    let parents: Vec<NodeId> = tc
        .draw(gs::vecs(id_gen()).max_size(3).unique(true))
        .into_iter()
        .collect();
    let sources: Vec<NodeId> = tc
        .draw(gs::vecs(id_gen()).max_size(3).unique(true))
        .into_iter()
        .collect();

    let frontmatter = |quote: fn(&str) -> String| {
        let mut text = format!(
            "---\nid {}\nslug {}\n",
            quote(&id.to_string()),
            quote(&slug)
        );
        for tag in &tags {
            text.push_str(&format!("tags {}\n", quote(tag)));
        }
        for parent in &parents {
            text.push_str(&format!("parents {}\n", quote(&parent.to_string())));
        }
        for source in &sources {
            text.push_str(&format!("sources {}\n", quote(&source.to_string())));
        }
        text.push_str("---\n");
        text
    };
    let bare = buffer::parse(&frontmatter(str::to_owned), &id).unwrap();
    let quoted = buffer::parse(&frontmatter(viri_core::block::quote), &id).unwrap();
    assert_eq!(bare.meta, quoted.meta);
}

#[test]
fn tampered_frontmatter_is_rejected_at_the_offending_line(tc: TestCase) {
    let id = node_id(&tc);
    let mut text = buffer::render(&buffer::Buffer::new(meta(id), None));
    let corruption = tc.draw(gs::integers::<usize>().max_value(3));
    match corruption {
        0 => text = text.replacen("slug \"x\"", "slug \"x", 1),
        1 => text = text.replacen("slug \"x\"", "slug \"x\"\nslug \"y\"", 1),
        2 => text = text.replacen("---\n", "", 1),
        _ => text = text.replacen("slug \"x\"", "slug \"x\"\ntags 42", 1),
    }
    let errors = buffer::parse(&text, &id).unwrap_err();
    let (path, line) = match corruption {
        0 => ("(buffer)", Some(3)),
        1 => ("slug", Some(4)),
        2 => ("(buffer)", None),
        _ => ("tags[0]", Some(4)),
    };
    assert!(
        errors.iter().any(|e| e.path == path && e.line == line),
        "corruption {corruption} should flag `{path}` at {line:?}, got {errors:?}"
    );
}

fn meta(id: NodeId) -> NodeMeta {
    NodeMeta {
        id,
        slug: Some("x".to_owned()),
        created: Some(viri_core::schema::now()),
        tags: vec![],
        parents: vec![],
        sources: vec![],
        extra: vec![],
    }
}

fn id_gen() -> impl hegel::PrintableGenerator<NodeId> {
    gs::integers::<u32>().map(|n| {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&n.to_be_bytes());
        NodeId::from_bytes(bytes)
    })
}
