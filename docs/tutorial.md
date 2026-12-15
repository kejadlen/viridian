# Start a garden

In this tutorial, we'll build `viri`, start a garden, write a recipe
note, record a first attempt at cooking it, and rename the recipe. It
takes about ten minutes.

You'll need a stable Rust toolchain, [jj][jj], and a terminal editor
set in `$VISUAL` or `$EDITOR`. jj should already know your name and
email, because viri signs its commits with them.

[jj]: https://jj-vcs.github.io/jj/

## Build viri

From the root of the viridian checkout, build the CLI:

```sh
cargo build -p viri
```

Put the binary on your `PATH` for this shell so the rest of the
tutorial can call it as `viri`:

```sh
export PATH="$PWD/target/debug:$PATH"
viri --version
```

You should see `viri` followed by a version.

## Make a garden

A garden is a directory with a jj repo and a `viri.kdl` file. Make one
in your home directory:

```sh
mkdir ~/notes && cd ~/notes
jj git init
printf 'garden "personal"\n' > viri.kdl
```

The garden is named `personal`. It has no nodes yet, so `viri ls`
prints nothing.

## Write your first node

Create a node:

```sh
viri new
```

Your editor opens on a buffer like this one. Your id and timestamp will
differ:

```
---
id "psmstrks"
slug ""
created "2026-12-15T04:11:46Z"
---
```

The lines between the `---` fences are the node's metadata. Below the
closing fence goes its body, in markdown.

Fill in the slug, and write a title below the fences:

```
---
id "psmstrks"
slug "sesame-noodles"
created "2026-12-15T04:11:46Z"
---
# Sesame noodles
```

Save and quit. viri prints the node's short id and slug:

```
p  sesame-noodles
```

The short id is the shortest prefix of the node's id that names no
other node. With one node in the garden, a single letter is enough.

Run `ls` in the garden. It holds two files. The body is in `psmstrks sesame-noodles.viri`, and the metadata is a
`node` block in `viri.kdl`.

## Record an entry

Suppose you cooked the noodles and want to note how it went. Record an
entry: a node whose parent is the recipe. Pass the recipe's short id,
using whatever letter `viri new` printed for you:

```sh
viri new p
```

The buffer already names the parent:

```
---
id "wklnzrsz"
slug ""
created "2026-12-15T04:11:55Z"
parent "psmstrks"
---
```

Fill in the slug and write a note:

```
---
id "wklnzrsz"
slug "first-try"
created "2026-12-15T04:11:55Z"
parent "psmstrks"
---
Too much chili oil.
```

Save and quit, then list the garden:

```sh
viri ls
```

```
p  sesame-noodles
w  first-try
```

## Fix a mistake

Open the recipe again, using its short id from `viri ls`. A short id
can grow as the garden does, so check it instead of reusing the old
one:

```sh
viri edit p
```

Change the slug to `Cold Sesame`, with a capital and a space, then save
and quit. Slugs have to be kebab-case, so viri saves nothing and tells
you why:

```
Error: viri::editor::invalid

  × saved nothing: the buffer has 1 error(s)
  │   slug (line 5): expected kebab-case: lowercase letters, digits, and hyphens
  help: the buffer is kept in ~/notes/.viri/recovery/psmstrks.viri; run
        `viri recover psmstrks` to fix it
```

Your edit isn't lost. Pick it back up:

```sh
viri recover p
```

The editor opens on your buffer, with the error at the top:

```
---
// viri: 1 error(s), fix them and save again
// viri: slug (line 5): expected kebab-case: lowercase letters, digits, and hyphens
id "psmstrks"
slug "Cold Sesame"
created "2026-12-15T04:11:46Z"
---
# Sesame noodles
```

Change the slug to `cold-sesame-noodles`, then save and quit. You don't
need to delete the `// viri:` lines; viri strips them itself.

Run `ls` again. Notice that the body file has a new name,
`psmstrks cold-sesame-noodles.viri`.

## See what viri committed

Look at the jj log:

```sh
jj log
```

```
@  wnuxrvwq you@example.com 2026-12-15 04:12:04 5ca820ea
│  (no description set)
○  oqssxxxs you@example.com 2026-12-15 04:12:04 79afadb3
│  viri: rename sesame-noodles to cold-sesame-noodles
○  wovztkvn you@example.com 2026-12-15 04:11:55 a14cef66
│  viri: new first-try
○  llxwszzw you@example.com 2026-12-15 04:11:46 c4a89bf4
│  viri: new sesame-noodles
◆  zzzzzzzz root() 00000000
```

viri committed every body change itself. Two files are left in the
working copy: `viri.kdl`, and a `.gitignore` that keeps `.viri/`, where
failed saves wait, out of the repo. Commit them both:

```sh
jj commit -m "Start the personal garden"
```

## Next steps

You now have a garden with a recipe and an entry under it. From here:

- [How-to guides](how-to.md) cover several gardens, recipes with
  sources, and scripting viri.
- The [reference](reference.md) lists every command, field, and
  component.
- [Concepts](concepts.md) explains how nodes, components, and storage
  fit together.
