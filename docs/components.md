# Components

This page lists the core fields and every component this build of viri
validates, with their fields and rules. A node's metadata, in
`viri.kdl` and in the edit buffer, is made of these.
[Data model](data-model.md) shows how they fit together.

| Name | Form | Repeats | Points at |
|---|---|---|---|
| [`slug`](#core-fields) | `slug "<kebab-case>"` | No | |
| [`created`](#core-fields) | `created "<RFC 3339>"` | No | |
| [`tags`](#tags) | `tags "<word>"` | Yes | |
| [`parent`](#parent) | `parent "<id>"` | Yes | Any node |
| [`source`](#source) | `source "<id>"` | Yes | A node with a `url` |
| [`url`](#url) | `url { href "<url>" }` | No | |
| [`recipe`](#recipe) | `recipe { ... }` | No | |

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
component appears at most once unless its section says it repeats.

A component that points at another node takes the node's full id, not
a prefix, and the node must be in the same garden.

## tags

```kdl
tags "dinner"
tags "weeknight"
```

Repeats. Each value is one word with no whitespace.

## parent

```kdl
parent "qmplyuym"
```

Repeats. Each value is the id of another node. A node can't list the
same parent twice. A node with parents is an entry under each of them.

## source

```kdl
source "yzuqzpqu"
```

Repeats. Each value is the id of a node with a [`url`](#url)
component: where this node came from. Any node can cite sources. A
node can't list the same source twice.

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
other nodes cite with [`source`](#source). It usually has no body.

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
node's own [`source`](#source); a `source` inside `recipe`, which
earlier builds accepted, is an error that says so. By convention,
ingredients and directions go in the body under `## Ingredients` and
`## Directions`; viri doesn't check them.
