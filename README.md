# viridian

Viridian is a personal knowledge system that gives notes structure you
can query. Every note is a node: an optional markdown body plus typed
components, such as tags, parents, or a recipe's yield. Bodies live as
files in a jj repo, so they're versioned and editable by hand. `viri` is
the command-line tool for working with a garden of nodes.

Viridian is early. It runs on one laptop with no sync. It can create,
edit, list, and show nodes, and it validates the `tags`, `parents`,
`sources`, `url`, `recipe`, and `quote` components. Queries, imports, sync, the
static site, and the iOS app come later.

## Documentation

- [Start a garden](docs/tutorial.md): a ten-minute tutorial, from
  building `viri` to your first entry
- [How-to guides](docs/how-to.md): several gardens, recipes with
  sources, fixing a failed save, and scripting viri
- [Reference](docs/reference.md): commands, the config file, and the
  edit buffer
- [Data model](docs/data-model.md): what a node is made of, which file
  holds each part, and how nodes point at each other
- [Components](docs/components.md): every component's fields and rules
- [Concepts](docs/concepts.md): nodes, components, entries, and why
  bodies and metadata are stored apart

## Build

Building needs a stable Rust toolchain. From the repository root:

```sh
cargo build -p viri
```

The binary lands at `target/debug/viri`; put it on your `PATH`. Using it
also needs [jj][jj], which viri reads its commit identity from.

[jj]: https://jj-vcs.github.io/jj/

## Quick start

A garden is a directory that holds a `viri.kdl` file and a jj repo:

```sh
mkdir notes && cd notes
jj git init
printf 'garden "personal"\n' > viri.kdl
viri new
```

`viri new` opens `$VISUAL` or `$EDITOR` on a buffer with the node's
metadata as KDL frontmatter. Fill in the slug, write a body below the
closing `---`, and save:

```
---
id "kxrvwzpm"
slug "sesame-noodles"
created "2026-11-21T16:02:11Z"
---
# Sesame noodles
```

viri validates the buffer, commits the body below jj's working-copy
commit, and writes the metadata to `viri.kdl`, which you commit
yourself. The [tutorial](docs/tutorial.md) walks through the rest.

## Develop

[`flake.nix`][flake] provides a dev shell with the toolchain and every
tool the recipes use. Enter it with `nix develop`. The `justfile` has
the following recipes:

[flake]: flake.nix

| Recipe | Effect |
|---|---|
| `just fmt` | Formats the workspace |
| `just clippy` | Lints with warnings as errors |
| `just test` | Runs the unit, property, and CLI tests |
| `just coverage` | Fails if library line coverage is below 100% |
| `just mutants` | Runs cargo-mutants |
| `just all` | Runs fmt, clippy, test, and coverage |

The workspace has two crates. `viri-core` is the library every client
shares: ids, schemas, metadata, bodies, and the garden that joins them.
`viri` is the CLI, plus the edit buffer and the editor loop.

`archive/` holds the notes and journal pages that predate viridian,
waiting to be imported.

## Design

The design and the record of work on viridian are nodes in the ai
garden, a separate jj repo at `gardens/ai`. That directory is ignored
here and has no remote yet, so it exists only on the author's laptop.
Start from the `viridian` node, `qmplyuym`.
