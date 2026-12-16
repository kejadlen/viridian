# viri reference

This page describes the `viri` command line, its files, and the
components it validates. It covers the build in this checkout. Run
`viri --help` or `viri <command> --help` for the build you have.

## Commands

| Command | Effect |
|---|---|
| `viri new [<prefix>...]` | Opens the editor on a new node, with a `parent` component for each id prefix given, and prints the new node's short id and slug |
| `viri edit <prefix>` | Opens the editor on an existing node |
| `viri ls` | Lists each node's short id, slug, and tags |
| `viri show <prefix>` | Prints a node in the edit buffer's format |
| `viri recover <prefix>` | Opens the editor on the buffer a failed `new` or `edit` kept, and saves it; for a new node, prints its short id and slug |
| `viri --version` | Prints the version |

`viri ls` prints one line per node, in garden order and then creation
order, as `<short id>  <slug>  #<tag> #<tag>`. A slug that more than one
garden uses prints as `<garden>/<slug>`.

Parent prefixes given to `viri new` must name nodes in the garden the
new node goes in. The prefix given to `viri recover` resolves among the
ids of kept buffers, not among nodes.

## Options

| Option | Effect |
|---|---|
| `-g`, `--garden <name\|path>` | For `new`, the garden the node goes in. For the other commands, the only garden they read. |

A value that contains a `/`, or is `.` or `..`, is a path. Anything else
is a garden name from the [config file](#config-file). `notes` is a
name and `./notes` is a path.

## Garden selection

`ls`, `show`, `edit`, and `recover` read every known garden: each
garden in the config file, plus the enclosing garden. The enclosing
garden is the nearest ancestor of the working directory, itself
included, that holds a `viri.kdl`.

`new` puts the node in the first garden from this list:

1. The garden `--garden` names
2. The enclosing garden
3. The config's `default` garden
4. The only known garden

With several known gardens and none of these to go on, `new` asks which
garden on the terminal. Without a terminal, it fails with
`viri::cli::which_garden`.

## Ids and prefixes

A node id is 8 lowercase letters, drawn from jj's change-id alphabet
`k` through `z`. Any prefix that matches exactly one node names that
node. Prefixes are unique across every known garden, and no two gardens
can share an id.

A node's short id is its shortest unique prefix. It can grow as nodes
are added.

## Config file

The config file is `$XDG_CONFIG_HOME/viri/config.kdl`, or
`~/.config/viri/config.kdl` when `XDG_CONFIG_HOME` is unset or
relative. macOS uses the same paths. A missing file is an empty config.

```kdl
garden "~/notes/personal"
garden "/srv/gardens/public"
default "personal"
```

| Node | Meaning |
|---|---|
| `garden "<path>"` | A garden's directory, absolute or starting with `~/`. Repeatable; each path at most once. |
| `default "<name>"` | The garden `new` uses outside any garden. At most once. |

Each line takes exactly one string argument, with no properties and
no `{ }` block. Any other node is an error.

## Garden layout

A garden is a directory that holds the following:

| Path | Contents |
|---|---|
| `viri.kdl` | The garden's name and every node's metadata |
| `.jj/` | The jj repo that versions the bodies |
| `<id> <slug>.viri` | A node's body, in markdown |

viri finds a body by the id before the first space in its filename. The
slug in a filename is cosmetic. A node without a body has no body file.

## State directory

viri keeps the buffers of failed saves in its state directory,
`$XDG_STATE_HOME/viri`, or `~/.local/state/viri` when `XDG_STATE_HOME`
is unset or relative. macOS uses the same paths. A garden's kept
buffers share one directory, named after the garden's root with the
leading `/` dropped and each `/` and `%` percent-encoded:

```
~/.local/state/viri/recovery/home%2Fyou%2Fnotes/psmstrks.viri
```

Each file is `<id>.viri`, holding one node's buffer with its errors as
comments. Other files in the directory are ignored.

## viri.kdl

`viri.kdl` is a `garden` line followed by one `node` block per node, in
creation order:

```kdl
garden "personal"

node "psmstrks" {
    slug "cold-sesame-noodles"
    created "2026-12-15T04:11:46Z"
    tags "dinner"
    source "yzuqzpqu"
    recipe {
        yield "4 servings"
        time "active" "20 mins"
    }
}
```

The garden's name is the `garden` line. Inside a `node` block, `slug`
and `created` are required, and every other child is a component. viri
writes every string value quoted.

## Edit buffer

`viri new`, `viri edit`, `viri recover`, and `viri show` use one
format: KDL frontmatter between `---` lines, then the body.

```
---
id "psmstrks"
slug "cold-sesame-noodles"
created "2026-12-15T04:11:46Z"
tags "dinner"
---
# Cold sesame noodles
```

The frontmatter is an `id` line followed by the node's block from
`viri.kdl`. The buffer accepts bare strings, so `tags dinner` reads the
same as `tags "dinner"`. The `id` line is optional, but when present it
must match the node being edited. `viri new` writes `slug ""` to be
filled in.

Everything after the closing `---` line is the body. An empty body
saves as no body, and deletes an existing body file.

### Saving

When the buffer parses and validates, viri does the following:

1. Commits a rename of the body file, if the slug changed, as `viri:
   rename <old> to <new>`
2. Commits the body, if it changed, as `viri: new <slug>` or `viri: edit
   <slug>`
3. Writes the `node` block to `viri.kdl`

Each commit goes directly below the working-copy commit `@`, as `jj new
-B @` would. Uncommitted changes in `@` stay there. `viri.kdl` is never
committed by viri.

### Errors

viri runs the editor once per command. When the buffer fails to parse
or validate, viri does the following:

1. Keeps the buffer in the [state directory](#state-directory),
   replacing any earlier one for the node, with every error as a
   comment just below the opening `---`
2. Exits with `viri::editor::invalid`, listing the errors and naming
   the `viri recover` command

It changes nothing else, in the garden or anywhere. A kept buffer's
comments look like this:

```
// viri: 2 error(s), fix them and save again
// viri: slug (line 6): expected kebab-case: lowercase letters, digits, and hyphens
// viri: recipe.yeild (line 11): unknown field
```

Each error names a field path and, where it has one, its line in the
kept buffer. The errors on standard error carry the same lines.

`viri recover` strips the comments before parsing, so they don't need
deleting. A recovered buffer saves as an edit when its node's garden
holds the node, and as a new node otherwise. A successful save deletes
the kept buffer.

## Core fields

| Field | Required | Rule |
|---|---|---|
| `slug` | Yes | Kebab-case: lowercase ASCII letters, digits, and single hyphens, not starting or ending with a hyphen |
| `created` | Yes | An RFC 3339 timestamp |

## Components

A component this build doesn't know is an error when it's added in the
buffer. A component the stored node already carries is kept and
written back unchanged, even when this build doesn't know it. Each
component below appears at most once unless the table says it repeats.

### tags

```kdl
tags "dinner"
tags "weeknight"
```

Repeats. Each value is one word with no whitespace.

### parent

```kdl
parent "qmplyuym"
```

Repeats. Each value is the full id of a node in the same garden. A
node can't list the same parent twice.

### source

```kdl
source "yzuqzpqu"
```

Repeats. Each value is the full id of a node in the same garden that
has a [`url`](#url) component: where this node came from. Any node can
cite sources. A node can't list the same source twice.

### url

```kdl
url {
    href "https://thewoksoflife.com/sesame-noodles/"
}
```

| Field | Required | Rule |
|---|---|---|
| `href` | Yes | An absolute `http` or `https` URL with a host, used by no other node in the garden. URLs are compared after parsing, so a host's case doesn't make two URLs differ. |

Unknown fields are errors.

### recipe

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
earlier builds accepted, is an error that says so. By convention, ingredients and directions go
in the body under `## Ingredients` and `## Directions`; viri doesn't
check them.

## Links

A body links to another node with `[text](viri:<id>)`. viri doesn't
check links yet.

## Environment

| Variable | Use |
|---|---|
| `VISUAL` | The editor, split on whitespace, with the buffer's path appended |
| `EDITOR` | The editor when `VISUAL` is unset |
| `XDG_CONFIG_HOME` | The base directory of the config file |
| `XDG_STATE_HOME` | The base directory of the [state directory](#state-directory) |
| `HOME` | The home directory, which `~/` in the config expands to and which holds the config and state directories when their `XDG_` variables are unset. When it's unset, viri uses the home directory from the user database. |

With neither `VISUAL` nor `EDITOR` set, viri runs `vi`. viri commits
with the name and email from jj's user config.
