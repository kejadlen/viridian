use std::collections::BTreeSet;

use jiff::Timestamp;
use kdl::KdlNode;
use url::Url;

use crate::block;
use crate::id::NodeId;

/// A validation error, located by the field or component it concerns, such
/// as `slug` or `parents[1]`, and by its 1-based line when it has one.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error, miette::Diagnostic)]
#[error("{path}{}: {message}", .line.map(|n| format!(" (line {n})")).unwrap_or_default())]
pub struct ValidationError {
    pub path: String,
    pub message: String,
    pub line: Option<usize>,
}

impl ValidationError {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
            line: None,
        }
    }

    pub fn at_line(self, line: usize) -> Self {
        Self {
            line: Some(line),
            ..self
        }
    }
}

/// A node's metadata: its core fields plus its components. The body is not
/// metadata; it lives in the garden's jj repo.
///
/// `slug` and `created` are required by validation but optional here, because
/// a node being edited can drop them from its frontmatter.
#[derive(Clone, PartialEq, Debug)]
pub struct NodeMeta {
    pub id: NodeId,
    pub slug: Option<String>,
    pub created: Option<Timestamp>,
    pub tags: Vec<String>,
    pub parents: Vec<NodeId>,
    /// Nodes this node came from or credits, such as a url node or the
    /// person a quote is by.
    pub sources: Vec<NodeId>,
    /// Components this build doesn't know, kept so they round-trip.
    pub extra: Vec<KdlNode>,
}

impl NodeMeta {
    /// A new node's starting metadata: no slug yet, created now.
    pub fn new(id: NodeId) -> Self {
        Self {
            id,
            slug: None,
            created: Some(now()),
            tags: Vec::new(),
            parents: Vec::new(),
            sources: Vec::new(),
            extra: Vec::new(),
        }
    }

    /// Validates this metadata against the garden's nodes, which may
    /// include this node's stored version. Returns every violation, not
    /// just the first.
    pub fn validate(&self, garden: &[NodeMeta]) -> Vec<ValidationError> {
        let known: BTreeSet<NodeId> = garden.iter().map(|m| m.id).collect();
        let mut errors = Vec::new();
        let slug = self.slug.as_deref().unwrap_or_default();
        if slug.is_empty() {
            errors.push(ValidationError::new("slug", "required"));
        } else if slug.len() > MAX_SLUG_LEN {
            errors.push(ValidationError::new(
                "slug",
                format!("at most {MAX_SLUG_LEN} characters"),
            ));
        } else if !is_kebab(slug) {
            errors.push(ValidationError::new(
                "slug",
                "expected kebab-case: lowercase letters, digits, and hyphens",
            ));
        }
        if self.created.is_none() {
            errors.push(ValidationError::new("created", "required"));
        }
        for (i, tag) in self.tags.iter().enumerate() {
            if tag.is_empty() || tag.chars().any(char::is_whitespace) {
                errors.push(ValidationError::new(
                    format!("tags[{i}]"),
                    "tags must be single words without whitespace",
                ));
            }
        }
        for (i, parent) in self.parents.iter().enumerate() {
            if !known.contains(parent) {
                errors.push(ValidationError::new(
                    format!("parents[{i}]"),
                    format!("unknown node id {parent}"),
                ));
            }
            if self.parents.iter().filter(|p| *p == parent).count() > 1 {
                errors.push(ValidationError::new(
                    format!("parents[{i}]"),
                    "duplicate parent",
                ));
            }
        }
        for (i, source) in self.sources.iter().enumerate() {
            let path = format!("sources[{i}]");
            if !known.contains(source) {
                errors.push(ValidationError::new(
                    path.clone(),
                    format!("unknown node id {source}"),
                ));
            }
            if self.sources.iter().filter(|s| *s == source).count() > 1 {
                errors.push(ValidationError::new(path, "duplicate source"));
            }
        }
        self.validate_unknown(garden, &mut errors);
        self.validate_url(garden, &mut errors);
        self.validate_recipe(&mut errors);
        self.validate_quote(&mut errors);
        errors
    }

    /// Rejects components this build doesn't know unless the stored version
    /// of this node already carries one of that name, which a newer build
    /// may have written. Anything else is most likely a typo.
    fn validate_unknown(&self, garden: &[NodeMeta], errors: &mut Vec<ValidationError>) {
        let stored = garden.iter().find(|m| m.id == self.id);
        for node in &self.extra {
            let name = node.name().value();
            if matches!(name, URL | RECIPE | QUOTE)
                || stored.is_some_and(|m| m.extra.iter().any(|n| n.name().value() == name))
            {
                continue;
            }
            errors.push(ValidationError::new(name, "unknown component"));
        }
    }

    /// Checks the `recipe` component, if any: an optional non-empty `yield`
    /// and any number of `time <name> <value>` entries with distinct,
    /// non-empty names and values. A recipe cites its source with the
    /// node's own `source`, which earlier builds kept inside `recipe`.
    fn validate_recipe(&self, errors: &mut Vec<ValidationError>) {
        let mut components = self.extra.iter().filter(|n| n.name().value() == RECIPE);
        let Some(component) = components.next() else {
            return;
        };
        if components.next().is_some() {
            errors.push(ValidationError::new(RECIPE, "`recipe` appears twice"));
        }
        let mut seen_yield = false;
        let mut names: Vec<String> = Vec::new();
        let mut times = 0_usize;
        for field in component
            .children()
            .into_iter()
            .flat_map(|children| children.nodes())
        {
            match field.name().value() {
                "source" => errors.push(ValidationError::new(
                    "recipe.source",
                    "moved out of `recipe`: cite the url node with a `source` line beside `slug`",
                )),
                "yield" => {
                    let path = "recipe.yield";
                    if std::mem::replace(&mut seen_yield, true) {
                        errors.push(ValidationError::new(path, "`yield` appears twice"));
                    } else {
                        match block::field_value(field) {
                            Err(message) => errors.push(ValidationError::new(path, message)),
                            Ok(value) if value.trim().is_empty() => {
                                errors.push(ValidationError::new(path, "must not be empty"));
                            }
                            Ok(_) => {}
                        }
                    }
                }
                "time" => {
                    let path = format!("recipe.time[{times}]");
                    times = times.saturating_add(1);
                    match time_entry(field) {
                        Err(message) => errors.push(ValidationError::new(path, message)),
                        Ok((name, _)) if names.contains(&name) => errors.push(
                            ValidationError::new(path, format!("duplicate time name `{name}`")),
                        ),
                        Ok((name, _)) => names.push(name),
                    }
                }
                other => errors.push(ValidationError::new(
                    format!("recipe.{other}"),
                    "unknown field",
                )),
            }
        }
    }

    /// Checks the `quote` component, if any. It has no fields: the quoted
    /// words are the body, and who said them is a source.
    fn validate_quote(&self, errors: &mut Vec<ValidationError>) {
        let mut components = self.extra.iter().filter(|n| n.name().value() == QUOTE);
        let Some(component) = components.next() else {
            return;
        };
        if components.next().is_some() {
            errors.push(ValidationError::new(QUOTE, "`quote` appears twice"));
        }
        for field in component
            .children()
            .into_iter()
            .flat_map(|children| children.nodes())
        {
            errors.push(ValidationError::new(
                format!("{QUOTE}.{}", field.name().value()),
                "unknown field: `quote` has none; cite who said it in `sources`",
            ));
        }
    }

    /// Checks the `url` component, if any: one required `href` that is an
    /// absolute http or https URL no other node in the garden uses.
    fn validate_url(&self, garden: &[NodeMeta], errors: &mut Vec<ValidationError>) {
        let mut components = self.extra.iter().filter(|n| n.name().value() == URL);
        let Some(component) = components.next() else {
            return;
        };
        if components.next().is_some() {
            errors.push(ValidationError::new(URL, "`url` appears twice"));
        }
        let path = format!("{URL}.{HREF}");
        let mut hrefs = component
            .children()
            .into_iter()
            .flat_map(|children| children.nodes())
            .filter(|n| n.name().value() == HREF);
        let Some(href) = hrefs.next() else {
            errors.push(ValidationError::new(path, "required"));
            return;
        };
        if hrefs.next().is_some() {
            errors.push(ValidationError::new(path, "`href` appears twice"));
            return;
        }
        match block::field_value(href).and_then(|raw| parse_href(&raw)) {
            Ok(url) => {
                if garden
                    .iter()
                    .filter(|other| other.id != self.id)
                    .any(|other| other.href().is_some_and(|theirs| theirs == url))
                {
                    errors.push(ValidationError::new(
                        path,
                        format!("another node already has the url {url}"),
                    ));
                }
            }
            Err(message) => errors.push(ValidationError::new(path, message)),
        }
    }

    /// The `url` component's href, when it has a valid one.
    fn href(&self) -> Option<Url> {
        let component = self.extra.iter().find(|n| n.name().value() == URL)?;
        let href = component
            .children()?
            .nodes()
            .iter()
            .find(|n| n.name().value() == HREF)?;
        block::field_value(href)
            .and_then(|raw| parse_href(&raw))
            .ok()
    }
}

const URL: &str = "url";
const RECIPE: &str = "recipe";
const QUOTE: &str = "quote";
const HREF: &str = "href";

/// A `time` entry's name and value, both non-empty strings.
fn time_entry(node: &KdlNode) -> Result<(String, String), String> {
    if node.children().is_some() {
        return Err("`time` takes no `{ }` block".to_owned());
    }
    let mut args = node.entries().iter();
    let (Some(name), Some(value), None) = (args.next(), args.next(), args.next()) else {
        return Err("`time` expects a name and a value".to_owned());
    };
    let (Some(name), Some(value)) = (
        name.name()
            .is_none()
            .then(|| name.value().as_string())
            .flatten(),
        value
            .name()
            .is_none()
            .then(|| value.value().as_string())
            .flatten(),
    ) else {
        return Err("`time` expects a name and a value, both strings".to_owned());
    };
    if name.trim().is_empty() {
        return Err("time name must not be empty".to_owned());
    }
    if value.trim().is_empty() {
        return Err("time value must not be empty".to_owned());
    }
    Ok((name.to_owned(), value.to_owned()))
}

fn parse_href(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw)
        .map_err(|err| format!("`{raw}` is not an absolute http or https URL ({err})"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(format!("`{raw}` is not an absolute http or https URL"));
    }
    Ok(url)
}

/// The current time, truncated to whole seconds to match the timestamps
/// already in the garden.
pub fn now() -> Timestamp {
    Timestamp::from_second(Timestamp::now().as_second()).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// Longest allowed slug; keeps `<id> <slug>.viri` well under the 255-byte
/// file name limit.
pub const MAX_SLUG_LEN: usize = 128;

fn is_kebab(s: &str) -> bool {
    !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(id: &str, slug: Option<&str>, parents: Vec<&str>) -> NodeMeta {
        NodeMeta {
            id: id.parse().unwrap(),
            slug: slug.map(str::to_owned),
            created: Some(now()),
            tags: vec![],
            parents: parents.iter().map(|p| p.parse().unwrap()).collect(),
            sources: vec![],
            extra: vec![],
        }
    }

    #[test]
    fn new_nodes_start_without_a_slug_at_a_truncated_now() {
        let meta = NodeMeta::new("zkqpmzxy".parse().unwrap());
        assert_eq!(meta.slug, None);
        let created = meta.created.unwrap();
        assert_eq!(created.subsec_nanosecond(), 0);
        assert_eq!(now().subsec_nanosecond(), 0);
        let before = Timestamp::now().as_second();
        assert!(now().as_second() >= before, "now() reads the clock");
    }

    #[test]
    fn valid_meta_has_no_errors() {
        let known = [meta("qmplyuym", Some("viridian"), vec![])];
        assert!(
            meta("zkqpmzxy", Some("harissa"), vec!["qmplyuym"])
                .validate(&known)
                .is_empty()
        );
    }

    #[test]
    fn collects_every_violation() {
        let known = [meta("qmplyuym", Some("viridian"), vec![])];
        let mut m = meta("zkqpmzxy", None, vec!["zzzzzzzz"]);
        m.created = None;
        m.tags = vec!["two words".to_owned()];
        let errors = m.validate(&known);
        let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            vec![
                "slug: required",
                "created: required",
                "tags[0]: tags must be single words without whitespace",
                "parents[0]: unknown node id zzzzzzzz",
            ]
        );
    }

    #[test]
    fn unknown_components_are_rejected_unless_already_stored() {
        let mut stored = meta("zkqpmzxy", Some("harissa"), vec![]);
        stored.extra.push("restaurant \"mama\"".parse().unwrap());
        let mut edited = stored.clone();
        edited.extra.push("recpie".parse().unwrap());
        assert_eq!(
            edited
                .validate(&[stored.clone()])
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            vec!["recpie: unknown component"]
        );
        edited.extra.pop();
        assert!(edited.validate(&[stored]).is_empty());
        assert_eq!(edited.validate(&[]).len(), 1);
    }

    #[test]
    fn located_errors_name_their_line() {
        let error = ValidationError::new("slug", "required").at_line(3);
        assert_eq!(error.to_string(), "slug (line 3): required");
    }

    #[test]
    fn slugs_must_be_kebab_case() {
        let known: [NodeMeta; 0] = [];
        for bad in ["Harissa", "hot sauce", "-harissa", "harissa-", "a--b"] {
            assert!(
                !meta("zkqpmzxy", Some(bad), vec![])
                    .validate(&known)
                    .is_empty(),
                "{bad} should fail validation"
            );
        }
    }

    #[test]
    fn slugs_are_capped_at_the_maximum_length() {
        let known: [NodeMeta; 0] = [];
        let at_cap = "a".repeat(MAX_SLUG_LEN);
        assert!(
            meta("zkqpmzxy", Some(&at_cap), vec![])
                .validate(&known)
                .is_empty()
        );
        let over = "a".repeat(MAX_SLUG_LEN + 1);
        let errors = meta("zkqpmzxy", Some(&over), vec![]).validate(&known);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].path, "slug");
        assert!(errors[0].to_string().contains("128"), "{}", errors[0]);
    }

    fn with_url(mut m: NodeMeta, kdl: &str) -> NodeMeta {
        m.extra.push(kdl.parse().unwrap());
        m
    }

    fn url_errors(m: &NodeMeta, garden: &[NodeMeta]) -> Vec<String> {
        m.validate(garden).iter().map(ToString::to_string).collect()
    }

    const GOOD: &str = "url { href \"https://example.com/a\" }";

    #[test]
    fn a_good_url_component_is_valid() {
        let m = with_url(meta("zkqpmzxy", Some("a"), vec![]), GOOD);
        assert!(url_errors(&m, &[]).is_empty());
        // Its own stored version is not a duplicate of itself.
        assert!(url_errors(&m, std::slice::from_ref(&m)).is_empty());
    }

    #[test]
    fn hrefs_must_be_absolute_http_or_https() {
        for bad in [
            "/a/b",
            "ftp://example.com",
            "mailto:a@b.c",
            "http://",
            "not a url",
            "",
        ] {
            let m = with_url(
                meta("zkqpmzxy", Some("a"), vec![]),
                &format!("url {{ href \"{bad}\" }}"),
            );
            let errors = url_errors(&m, &[]);
            assert_eq!(errors.len(), 1, "{bad}: {errors:?}");
            assert!(errors[0].starts_with("url.href: "), "{errors:?}");
            assert!(errors[0].contains("absolute http or https"), "{errors:?}");
        }
    }

    #[test]
    fn href_is_required_and_single() {
        for (kdl, expected) in [
            ("url", "url.href: required"),
            (
                "url { href 1 }",
                "url.href: `href` expects a string, got `1`",
            ),
            (
                "url { href \"https://a.b\"; href \"https://c.d\" }",
                "url.href: `href` appears twice",
            ),
        ] {
            let m = with_url(meta("zkqpmzxy", Some("a"), vec![]), kdl);
            assert_eq!(url_errors(&m, &[]), [expected], "{kdl}");
        }
    }

    #[test]
    fn a_second_url_component_is_rejected() {
        let mut m = with_url(meta("zkqpmzxy", Some("a"), vec![]), GOOD);
        m.extra.push(GOOD.parse().unwrap());
        assert_eq!(url_errors(&m, &[]), ["url: `url` appears twice"]);
    }

    #[test]
    fn another_nodes_href_is_a_duplicate_however_it_is_spelled() {
        let other = with_url(meta("qmplyuym", Some("b"), vec![]), GOOD);
        let mut nodeless = meta("wopxuwkn", Some("c"), vec![]);
        nodeless.extra.push("url { href 5 }".parse().unwrap());
        nodeless.extra.push("url".parse().unwrap());
        let m = with_url(
            meta("zkqpmzxy", Some("a"), vec![]),
            "url { href \"HTTPS://Example.com/a\" }",
        );
        let errors = url_errors(&m, &[other, nodeless]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].starts_with("url.href: another node already has the url"));
    }

    const SOURCE: &str = "url { href \"https://example.com/a\" }";

    fn recipe_errors(recipe: &str, garden: &[NodeMeta]) -> Vec<String> {
        let m = with_url(meta("zkqpmzxy", Some("a"), vec![]), recipe);
        url_errors(&m, garden)
    }

    #[test]
    fn a_full_recipe_is_valid() {
        let recipe =
            "recipe { yield \"8 servings\"; time active \"20 mins\"; time cook \"65 mins\" }";
        assert!(recipe_errors(recipe, &[]).is_empty());
        assert!(recipe_errors("recipe", &[]).is_empty());
    }

    #[test]
    fn a_source_inside_recipe_points_to_the_top_level_one() {
        assert_eq!(
            recipe_errors("recipe { source qmplyuym }", &[]),
            [
                "recipe.source: moved out of `recipe`: cite the url node with a `source` line beside `slug`"
            ]
        );
    }

    fn citing(sources: &[&str]) -> NodeMeta {
        NodeMeta {
            sources: sources.iter().map(|s| s.parse().unwrap()).collect(),
            ..meta("zkqpmzxy", Some("a"), vec![])
        }
    }

    #[test]
    fn any_node_can_cite_several_url_nodes() {
        let a = with_url(meta("qmplyuym", Some("b"), vec![]), SOURCE);
        let b = with_url(
            meta("wopxuwkn", Some("c"), vec![]),
            "url { href \"https://example.com/b\" }",
        );
        assert!(
            citing(&["qmplyuym", "wopxuwkn"])
                .validate(&[a, b])
                .is_empty()
        );
    }

    #[test]
    fn any_known_node_can_be_a_source() {
        let person = meta("qmplyuym", Some("robert-heinlein"), vec![]);
        assert!(citing(&["qmplyuym"]).validate(&[person]).is_empty());
    }

    #[test]
    fn a_source_must_be_a_known_node_cited_once() {
        let plain = meta("qmplyuym", Some("b"), vec![]);
        let url = with_url(meta("wopxuwkn", Some("c"), vec![]), SOURCE);
        let garden = [plain, url];
        for (sources, expected) in [
            (
                vec!["zzzzzzzz"],
                vec!["sources[0]: unknown node id zzzzzzzz"],
            ),
            (
                vec!["wopxuwkn", "wopxuwkn"],
                vec![
                    "sources[0]: duplicate source",
                    "sources[1]: duplicate source",
                ],
            ),
        ] {
            assert_eq!(
                url_errors(&citing(&sources), &garden),
                expected,
                "{sources:?}"
            );
        }
    }

    #[test]
    fn yield_and_times_must_be_non_empty_strings() {
        for (body, expected) in [
            ("yield \"\"", "recipe.yield: must not be empty"),
            ("yield 3", "recipe.yield: `yield` expects a string, got `3`"),
            (
                "yield \"a\"; yield \"b\"",
                "recipe.yield: `yield` appears twice",
            ),
            (
                "time \"\" \"5 mins\"",
                "recipe.time[0]: time name must not be empty",
            ),
            (
                "time cook \"\"",
                "recipe.time[0]: time value must not be empty",
            ),
            (
                "time cook",
                "recipe.time[0]: `time` expects a name and a value",
            ),
            (
                "time cook 5",
                "recipe.time[0]: `time` expects a name and a value, both strings",
            ),
            (
                "time cook \"a\" \"b\"",
                "recipe.time[0]: `time` expects a name and a value",
            ),
            (
                "time cook \"a\" { x }",
                "recipe.time[0]: `time` takes no `{ }` block",
            ),
            (
                "time cook \"a\"; time prep \"b\"; time cook \"c\"",
                "recipe.time[2]: duplicate time name `cook`",
            ),
            ("servings 4", "recipe.servings: unknown field"),
        ] {
            assert_eq!(
                recipe_errors(&format!("recipe {{ {body} }}"), &[]),
                [expected],
                "{body}"
            );
        }
    }

    #[test]
    fn a_second_recipe_component_is_rejected() {
        let mut m = with_url(meta("zkqpmzxy", Some("a"), vec![]), "recipe");
        m.extra.push("recipe".parse().unwrap());
        assert_eq!(url_errors(&m, &[]), ["recipe: `recipe` appears twice"]);
    }

    #[test]
    fn a_bare_quote_is_valid() {
        let m = with_url(meta("zkqpmzxy", Some("a"), vec![]), "quote");
        assert!(url_errors(&m, &[]).is_empty());
        let m = with_url(meta("zkqpmzxy", Some("a"), vec![]), "quote {}");
        assert!(url_errors(&m, &[]).is_empty());
    }

    #[test]
    fn quote_fields_are_rejected_and_point_at_sources() {
        let m = with_url(
            meta("zkqpmzxy", Some("a"), vec![]),
            "quote { by \"Heinlein\"; text \"x\" }",
        );
        assert_eq!(
            url_errors(&m, &[]),
            [
                "quote.by: unknown field: `quote` has none; cite who said it in `sources`",
                "quote.text: unknown field: `quote` has none; cite who said it in `sources`",
            ]
        );
    }

    #[test]
    fn a_second_quote_component_is_rejected() {
        let mut m = with_url(meta("zkqpmzxy", Some("a"), vec![]), "quote");
        m.extra.push("quote".parse().unwrap());
        assert_eq!(url_errors(&m, &[]), ["quote: `quote` appears twice"]);
    }
}
