# Components

This page lists the core fields and every component this build of viri
validates, with their fields and rules. A node's metadata, in
`viri.kdl` and in the edit buffer, is made of these.
[Data model](data-model.md) shows how they fit together.

| Name | Form | Values | Points at |
|---|---|---|---|
| [`slug`](#core-fields) | `slug "<kebab-case>"` | One | |
| [`created`](#core-fields) | `created "<RFC 3339>"` | One | |
| [`tags`](#tags) | `tags "<word>" ...` | One or more | |
| [`parents`](#parents) | `parents "<id>" ...` | One or more | Any node |
| [`sources`](#sources) | `sources "<id>" ...` | One or more | Any node |
| [`url`](#url) | `url { href "<url>" }` | A block | |
| [`recipe`](#recipe) | `recipe { ... }` | A block | |
| [`quote`](#quote) | `quote` | A marker | |

## Core fields

| Field | Required | Rule |
|---|---|---|
| `slug` | Yes | Kebab-case: lowercase ASCII letters, digits, and single hyphens, not starting or ending with a hyphen, at most 128 characters |
| `created` | Yes | An RFC 3339 timestamp |

A node's id isn't a field. `viri.kdl` puts it on the `node` line, and
the edit buffer gives it an `id` line of its own; `id` anywhere else is
an error.

## Rules for every component

A component this build doesn't know is an error when it's added in the
buffer. A component the stored node already carries is kept and
written back unchanged, even when this build doesn't know it. Each
component appears at most once.

A component that points at another node takes the node's full id, not
a prefix, and the node must be in the same garden.

## Lists

`tags`, `parents`, and `sources` are lists. Each takes one or more
values on one line, such as `tags "dinner" "weeknight"`. A list may
also be split across several lines of the same name, which read as one
list; viri writes it back as one line. Errors name a value by its
position in the whole list, such as `tags[2]`.

Earlier builds wrote `parent` and `source`, one id per line. Those
names are now errors that name their replacement, so rename them
before editing an old garden:

```sh
sed -E 's/^( *)(parent|source) /\1\2s /' viri.kdl > viri.kdl.new &&
    mv viri.kdl.new viri.kdl
```

A node with several old lines ends up with several `parents` lines,
which is valid; its next save folds them into one.

## tags

```kdl
tags "dinner" "weeknight"
```

Each value is one word with no whitespace.

## parents

```kdl
parents "qmplyuym" "wopxuwkn"
```

Each value is the id of another node, listed at most once. A node with
parents is an entry under each of them.

## sources

```kdl
sources "yzuqzpqu"
```

Each value is the id of another node, listed at most once: where this
node came from, or who it credits. Any node can cite sources, and a
source can be any node: a [`url`](#url) node for a web page, or a node
for a person or a book.

## url

```kdl
url {
    href "https://thewoksoflife.com/sesame-noodles/"
}
```

| Field | Required | Rule |
|---|---|---|
| `href` | Yes | An absolute `http` or `https` URL with a host, used by no other node in the garden. URLs are compared after parsing, so a host's case doesn't make two URLs differ. |

Unknown fields are errors. A node with a `url` is a url node, which
other nodes cite with [`sources`](#sources). It usually has no body.

## recipe

```kdl
recipe {
    yield "4 servings"
    time "active" "20 mins"
    time "total" "30 mins"
}
```

| Field | Required | Rule |
|---|---|---|
| `yield` | No | Non-empty text |
| `time` | No, repeats | A name and a value, both non-empty text. Names are distinct. |

Unknown fields are errors. A recipe cites where it came from with the
node's own [`sources`](#sources); a `source` inside `recipe`, which
earlier builds accepted, is an error that says so. By convention,
ingredients and directions go in the body under `## Ingredients` and
`## Directions`; viri doesn't check them.

## quote

```kdl
sources "rxwknvpm"
quote
```

`quote` marks the node as a quote and has no fields. The quoted words
are the body, so an excerpt can run to several paragraphs. Credit who
said it, or the book it's from, with the node's own
[`sources`](#sources). Any field inside `quote` is an error that says
so.
