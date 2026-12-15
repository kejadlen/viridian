# How-to guides

These guides assume you have a garden and know `viri new` and `viri
edit`. If you don't, start with the [tutorial](tutorial.md). The
[reference](reference.md) has every field and rule these guides use.

- [Use several gardens](#use-several-gardens)
- [Record a recipe with its source](#record-a-recipe-with-its-source)
- [Recover a buffer you quit with errors](#recover-a-buffer-you-quit-with-errors)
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

A recipe's `source` names a node that holds the recipe's URL, so start
with that node. Run `viri new`, and give it a slug and a `url`
component. Leave the body empty:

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
`viri edit`. Point `source` at the url node's full id:

```
---
id "psmstrks"
slug "cold-sesame-noodles"
created "2026-12-15T04:11:46Z"
recipe {
    source "yzuqzpqu"
    yield "4 servings"
    time "active" "20 mins"
    time "total" "30 mins"
}
---
# Cold sesame noodles

## Ingredients

## Directions
```

Both nodes have to be in the same garden. Every field in `recipe` is
optional, so leave out the ones you don't know.

To record a time you cooked it, create an entry under the recipe with
`viri new <recipe-prefix>`.

## Recover a buffer you quit with errors

When you quit the editor without fixing its errors, viri keeps the
buffer and prints its path:

```
× quit with 2 error(s); the buffer is in ~/notes/.viri/recovery/psmstrks.viri
```

To get the edit back for an existing node:

1. Run `viri edit <prefix>` on the node.
2. Replace the whole buffer with the recovery file's contents.
3. Fix the errors, and save.
4. Delete the recovery file. viri leaves it in place.

For a new node, there's no node to edit yet. Run `viri new` instead,
and paste everything from the recovery file except its `id` line. The
new node gets a new id, and an `id` line from the old buffer won't
match it.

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
grep -q '^// viri:' "$1" && exit 0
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
set -eu
grep -q '^// viri:' "$1" && exit 0
cp "$BUFFER" "$1"
EOF
chmod +x put.sh
VISUAL=./put.sh EDITOR=./put.sh BUFFER=buffer.viri viri edit psmstrks
```

Both scripts start with the same `grep` line, and both need it. If the
buffer doesn't validate, viri runs the script again on the buffer with
its errors added. viri only quits when that buffer comes back
unchanged. Without the guard, `put.sh` writes the same invalid text
every round and `fill.sh` appends the body again every round, and viri
never stops.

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
