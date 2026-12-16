# How-to guides

These guides assume you have a garden and know `viri new` and `viri
edit`. If you don't, start with the [tutorial](tutorial.md). The
[reference](reference.md) and [components](components.md) have every
command, field, and rule these guides use.

- [Use several gardens](#use-several-gardens)
- [Record a recipe with its source](#record-a-recipe-with-its-source)
- [Save a quote and credit who said it](#save-a-quote-and-credit-who-said-it)
- [Fix a save that failed](#fix-a-save-that-failed)
- [Drive viri from a script](#drive-viri-from-a-script)
- [Edit a body by hand](#edit-a-body-by-hand)

## Use several gardens

To work with several gardens from any directory, list them in
`~/.config/viri/config.kdl`, or `$XDG_CONFIG_HOME/viri/config.kdl` if
you set that variable:

```kdl
garden "~/notes/personal"
garden "~/notes/public"
default "personal"
```

Now `viri ls`, `viri show`, and `viri edit` cover both gardens from
anywhere, and id prefixes are unique across them. Inside a garden,
`viri new` uses that garden. Outside one, it uses `personal`.

To put one node somewhere else, name the garden:

```sh
viri new --garden public
```

To narrow a listing to one garden, pass the same option to `ls`:

```sh
viri ls --garden public
```

A garden that isn't in the config can still be reached by path. Write
paths with a `/`, such as `./scratch`, since a bare `scratch` is read as
a garden name.

## Record a recipe with its source

A recipe's `sources` name the url nodes that hold its URLs, so start
with the url node. Any node can cite sources this way; a recipe is the
common case. Run `viri new`, and give it a slug and a `url` component.
Leave the body empty:

```
---
id "yzuqzpqu"
slug "woks-of-life-sesame-noodles"
created "2026-12-15T04:11:55Z"
url {
    href "https://thewoksoflife.com/sesame-noodles/"
}
---
```

Note the id, then create the recipe with `viri new` or add to one with
`viri edit`. List the url node's full id in `sources`:

```
---
id "psmstrks"
slug "cold-sesame-noodles"
created "2026-12-15T04:11:46Z"
sources "yzuqzpqu"
recipe {
    yield "4 servings"
    time "active" "20 mins"
    time "total" "30 mins"
}
---
# Cold sesame noodles

## Ingredients

## Directions
```

Both nodes have to be in the same garden. A recipe adapted from two
pages lists both: `sources "yzuqzpqu" "kxwtlmzr"`. Every field in
`recipe` is optional, so leave out the ones you don't know.

To record a time you cooked it, create an entry under the recipe with
`viri new <recipe-prefix>`.

## Save a quote and credit who said it

A quote credits its speaker the way a recipe credits its page: through
`sources`. Start with a node for the person. It needs only a slug:

```
---
id "rxwknvpm"
slug "robert-heinlein"
created "2026-12-16T09:00:00Z"
---
```

Note the id, then create the quote with `viri new`. Add a bare `quote`
line, list the person's full id in `sources`, and write the quoted
words as the body:

```
---
id "tnzlwqyo"
slug "specialisation-is-for-insects"
created "2026-12-16T09:01:30Z"
sources "rxwknvpm"
quote
---
Specialisation is for insects.
```

Every later quote from the same person cites the same node. For an
excerpt from a book, make a node for the book and cite that, or cite
both the book and its author. If you found the quote online, cite the
url node too.

## Fix a save that failed

When a buffer has errors, viri saves nothing, lists the errors, and
keeps the buffer:

```
× saved nothing: the buffer has 2 error(s)
│   slug (line 6): expected kebab-case: lowercase letters, digits, and hyphens
│   tags[0] (line 8): tags must be single words without whitespace
help: the buffer is kept in ~/.local/state/viri/recovery/home%2Fyou%2Fnotes/
      psmstrks.viri; run `viri recover psmstrks` to fix it
```

To pick the edit back up, run the command it names:

```sh
viri recover psmstrks
```

Any unique prefix of the id works. The editor opens on the kept buffer
with the errors at the top. Fix them and save. viri saves the node,
whether it was new or an edit, and deletes the kept buffer. If errors
remain, viri keeps the buffer again with the new errors, and you can
run `viri recover` as many times as you need.

`viri recover` saves the buffer as you left it. If you changed the same
node some other way since the failed save, the recovered buffer
replaces that change.

To give up on a failed save instead, delete the file the error named.
To see which saves are waiting, list `~/.local/state/viri/recovery/`,
or `$XDG_STATE_HOME/viri/recovery/` if you set that variable. It holds
a directory for each garden with failed saves.

## Drive viri from a script

viri always opens an editor, so a script supplies one: a program that
rewrites the buffer file viri passes it. Set both `VISUAL` and `EDITOR`.
`VISUAL` wins, so setting only `EDITOR` hangs on whatever editor
`VISUAL` names.

Pass `--garden` too. Without a terminal, `viri new` fails if it has to
ask which garden to use.

For example, to record a node whose body is in `body.md`:

```sh
cat > fill.sh <<'EOF'
#!/bin/sh
set -eu
sed "s/^slug \"\"\$/slug \"$SLUG\"/" "$1" > "$1.tmp"
cat "$BODY" >> "$1.tmp"
mv "$1.tmp" "$1"
EOF
chmod +x fill.sh
VISUAL=./fill.sh EDITOR=./fill.sh SLUG=my-slug BODY=body.md \
    viri new --garden personal
```

`viri new` prints the new node's short id and slug on standard output.

To change an existing node, write the whole buffer. Start from `viri
show <prefix>`, change that text, and have the script copy it over the
file viri passes:

```sh
viri show psmstrks | sed 's/^tags "dinner"$/tags "lunch"/' > buffer.viri
cat > put.sh <<'EOF'
#!/bin/sh
cp "$BUFFER" "$1"
EOF
chmod +x put.sh
VISUAL=./put.sh EDITOR=./put.sh BUFFER=buffer.viri viri edit psmstrks
```

viri runs the script once per command. If the buffer doesn't validate,
viri exits nonzero, prints the errors on standard error, and keeps the
buffer, as in [Fix a save that failed](#fix-a-save-that-failed). To
fix it from a script, pass a script that repairs the kept buffer to
`viri recover <prefix>` the same way.

## Edit a body by hand

Bodies are plain files, so you can edit them in place and commit with
jj:

```sh
$EDITOR "psmstrks cold-sesame-noodles.viri"
jj commit -m "Add the dressing to cold-sesame-noodles"
```

Hand edits skip validation, which only checks metadata today.

Don't rename a body file by hand. Change the slug with `viri edit`,
which renames the file in a commit of its own.

If you save a node with viri while a hand edit is uncommitted, viri
commits below your working copy and leaves the hand edit in `@`. When
both touch the same body, jj marks `@` as conflicted, and you resolve
it the usual jj way.
