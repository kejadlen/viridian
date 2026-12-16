# Concepts

This page explains the ideas behind viridian's model and why it stores
things the way it does. It describes the build in this checkout. Where
the long-term design differs, this page says so.

## Why structure

Viridian exists to give notes structure you can query. A plain notes
folder already holds structured data by hand: a restaurant note with an
address in its frontmatter, a recipe with a yield line. A separate
"Seattle restaurants" note lists them by hand and drifts out of step
with the notes it lists. Viridian aims to replace a list like that with
a query. Queries aren't built yet, but the model is shaped for them.

## Nodes and components

Everything is a **node**. Every node has a fixed core: an id, a slug, a
creation time, and the garden that holds it. Everything else is a
**component** attached to the node.

The **body** is the one unstructured component: the node's markdown. A
node has at most one body, and it may have none. A url node, which only
records a link, usually doesn't need one.

Every other component is a small group of typed fields, such as
`recipe`, with its `yield` and `time`s. Each component has a
schema compiled into viri, and viri validates components on every save.
Schemas apply to components, not to whole nodes, so a node can carry
any mix of them. A node that's both a recipe and a url is fine.

Long text belongs in the body, not in a field. That's why a recipe's
ingredients and directions are body sections, while its yield is a
field.

The model borrows from the entity component system pattern used in
games, with nodes as the entities. The future indexer, site build, and
leak check are the systems that act on components.

## Parents and entries

A node's `parents` component lists the nodes it sits under. A node can
have several parents, so the garden is a directed acyclic graph rather
than a tree.

An **entry** is a node with parents, and nothing more. Entries record
what happened to their parents' subjects over time, ordered by
creation: each time you cook a recipe, each visit to a restaurant, each
decision on a project. Because an entry is an ordinary node, it can
carry its own components and have entries of its own.

## Sources

Much of what goes in a garden comes from somewhere on the web: a
recipe from a food blog, a video to watch, a restaurant's site. The URL
lives on a **url node** of its own, and any node that came from it
cites it in its `sources` component. Because the url node is shared, two
nodes from the same page point at one node instead of copying the URL,
and a URL is in a garden at most once. A node can cite several sources.

Not every source is a web page. A quote comes from a person, and an
excerpt from a book, so a source can be any node. The person or book
gets a node of its own, and every quote from them cites it, the same
way pages from one site share a url node. That's why `quote` has no
`by` field: who said it is a source, not text on the quote.

## Ids and slugs

A node's id is random, in the style of jj's change ids, and never
changes. The slug is a human name that can change whenever you like.
Links and parents always use the id, so renaming a node never breaks
anything that points at it.

Body files carry both, as `<id> <slug>.viri`. viri finds a file by the
id before the first space, so the slug in the filename is only there to
make a directory listing readable. When a slug changes, viri renames
the file in a commit of its own, keeping the rename apart from any
content change.

## Bodies and metadata live apart

Bodies are files in a jj repo. Metadata, meaning the core fields and
the other components, lives in `viri.kdl`. The two are stored apart on
purpose.

Bodies are text you want to edit in your own editor, diff, and version.
A jj repo gives you all of that, and lets you edit a body without viri
at all. Metadata is structured data that has to stay valid, so it
changes only through viri, which validates every save.

The split also decides what's real. Metadata owns a node's existence: a
node exists when `viri.kdl` lists it. A save commits the body first and
writes metadata second, so a crash between the two leaves a body file
nothing lists, which viri ignores, rather than a listed node with a
missing body.

`viri.kdl` is a stand-in. The design moves metadata to Automerge, one
document per node, so devices can sync it without merge conflicts. Plain
KDL came first because it's easy to read, edit, and diff while the
model settles.

## Why viri commits below your working copy

viri commits each body change directly below jj's working-copy commit
`@`, the way `jj new -B @` does, rather than committing `@` itself. If
you're halfway through a hand edit to one body when you save another
through viri, your hand edit stays uncommitted in `@` and doesn't get
swept into viri's commit.

viri leaves `viri.kdl` in `@` for you to commit. That way the metadata
change can land in the same commit as related work, such as the
viridian commit an ai garden entry records.

## Gardens

A **garden** is a set of nodes with one scope. Scope decides which
devices hold the garden and who can see it. The design plans three: a
personal garden on your own devices, a public garden published as a
static site, and a work garden that never leaves the work laptop. Links
may point only toward more public gardens, and a planned leak check
will enforce that.

None of that enforcement exists yet. Today a garden is a directory, and
viri can read several at once. Ids are unique across all of them, so a
prefix names one node no matter how many gardens you have configured.
Parents and sources must stay within one garden.

## Components viri doesn't know

Every device will run some build of viri, and they won't always match.
An iOS app might be a release behind the laptop. A build that meets a
component it doesn't know keeps it untouched and writes it back on
every save, so data from a newer build survives an older one.

Adding a component this build doesn't know is different. That's almost
always a typo, such as `recpie`, so the buffer rejects it instead of
saving data nothing will ever read.

## Further reading

The full design, including sync, publishing, and open questions, is
the `viridian-design` node in the ai garden. See the
[README](../README.md#design) for where that lives.
