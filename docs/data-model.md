# Data model

This page describes how this build of viri stores a garden: what a node
is made of, which file holds each part, and how nodes point at each
other. [Components](components.md) has each component's fields and
rules. [Concepts](concepts.md) explains why the model looks this way,
including the planned sync storage that will replace `viri.kdl`.

## A node

| Part | Stored in | Required | Repeats |
|---|---|---|---|
| id | The `node` line in `viri.kdl`, and the start of the body's filename | Yes | No |
| `slug` | `viri.kdl`, and cosmetically the body's filename | Yes | No |
| `created` | `viri.kdl` | Yes | No |
| Components, such as `tags`, `parents`, `sources`, `url`, `recipe`, and `quote` | `viri.kdl` | No | Some |
| Body | `<id> <slug>.viri`, in markdown | No | No |

A node belongs to the garden whose `viri.kdl` holds it. The garden
isn't a field. Everything except the body is the node's **metadata**.

An id is 8 letters from `k` to `z`, random, and never changes. No two
nodes share one, across every known garden. A slug can change at any
time, so everything that points at a node uses its id.

## Garden layout

A garden is a directory that holds the following:

| Path | Contents |
|---|---|
| `viri.kdl` | The garden's name and every node's metadata |
| `.jj/` | The jj repo that versions the bodies |
| `<id> <slug>.viri` | A node's body, in markdown |

viri finds a body by the id before the first space in its filename. The
slug in a filename is cosmetic. A node without a body has no body file.

viri commits bodies to the jj repo itself. It writes `viri.kdl` but
never commits it.

## viri.kdl

`viri.kdl` is a `garden` line followed by one `node` block per node, in
creation order:

```kdl
garden "personal"

node "yzuqzpqu" {
    slug "woks-of-life-sesame-noodles"
    created "2026-12-15T04:10:02Z"
    url {
        href "https://thewoksoflife.com/sesame-noodles/"
    }
}

node "psmstrks" {
    slug "cold-sesame-noodles"
    created "2026-12-15T04:11:46Z"
    tags "dinner"
    sources "yzuqzpqu"
    recipe {
        yield "4 servings"
        time "active" "20 mins"
    }
}

node "kwtnrolm" {
    slug "cooked-for-friends"
    created "2026-12-15T05:30:00Z"
    parents "psmstrks"
}
```

The garden's name is the `garden` line. Inside a `node` block, `slug`
and `created` are required, and every other child is a component. viri
writes every string value quoted, and writes a block's children in this
order: `slug`, `created`, `tags`, `parents`, `sources`, then every other
component in the order the node has them.

The edit buffer uses the same form: an `id` line, then the node's block.

## How nodes point at each other

Three things in a node can name another node:

| Pointer | Written as | Target | Checked |
|---|---|---|---|
| `parents` | `parents "<id>" ...` | Any node in the same garden | On save |
| `sources` | `sources "<id>" ...` | Any node in the same garden | On save |
| Body link | `[text](viri:<id>)` | Any node | Not yet |

The garden above, drawn as a graph:

```
cooked-for-friends ──parents──▶ cold-sesame-noodles ──sources──▶ woks-of-life-sesame-noodles
                                (recipe)                           (url)
```

Parents make the garden a directed acyclic graph: a node can have
several, and a node with parents is an entry under each one. Sources
make a URL a node of its own, so every node from one page cites the
same url node, and an `href` appears at most once in a garden. A
source doesn't have to be a url node: a quote cites the node for the
person who said it.

## What viri keeps that it doesn't know

A node can carry a component this build doesn't know, written by a
newer build. viri keeps it in `viri.kdl` and in the edit buffer, and
writes it back unchanged on every save, though it can't validate it.
Adding a new unknown component in the buffer is an error, because it's
most likely a typo.
