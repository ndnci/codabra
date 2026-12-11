# Target packs

What Codabra writes for a language is data, not code: a **target pack** is a
directory with a manifest, `target.toml`, and the
[MiniJinja](https://docs.rs/minijinja) templates of the files to write. The
built-in packs live in
[`targets/`](https://github.com/ndnci/codabra/tree/main/targets) and ship inside
the `codabra` binary.

A project can add its own packs, or replace a built-in one, in
`.codabra/targets/<name>/`. A target then names it like any other pack:

```text
my-app/
├── codabra.yml
├── codabra/
└── .codabra/targets/
    └── docs/
        ├── target.toml
        └── templates/
            └── model.md.j2
```

## The manifest

```toml
[pack]
name = "docs"
title = "Docs"
description = "One Markdown page per model"
revision = 1          # bump when the output changes
ir_version = 1        # the version of the application model the templates read
default_port = 8080
databases = ["sqlite"]

[versions]            # pinned versions, available to templates as `versions`
go = "1.27"

[sources]             # where `cargo xtask targets update` finds the latest releases
go = "endoflife:go"   # also npm:, packagist:, go: (modules), github:<owner>/<repo>

[naming]
initialisms = ["id", "url"]   # userId → UserID
reserved = ["type", "func"]   # a local named `type` becomes `type_`

[types.go]            # type tables, used by the `type` filter
string = "string"
"?" = "*{inner}"      # optional values; {name}, {item} and {inner} are replaced

[capabilities]        # what the templates can render
types = ["string", "int"]
relations = ["belongs_to"]
actions = ["list", "get", "create", "update", "delete"]
auth = false

[commands]            # run in the output directory by `codabra dev` (optional)
install = "go mod download"
dev = "go run ."      # may use {{ target.port }} and {{ versions.x }}; PORT is set too

[check]               # how the conformance suite checks the code (optional)
image = "golang:{{ versions.go }}-alpine"
command = 'test -z "$(gofmt -l .)" && go vet ./...'

[[locks]]             # lock files regenerated when versions move (optional)
image = "golang:{{ versions.go }}-alpine"
command = "go mod tidy"
files = [{ output = "go.sum", template = "go.sum" }]

[[files]]
source = "model.md.j2"                 # in templates/
path = "{{ model.name | kebab }}.md"   # in the output directory
each = "models"                        # once per model; also enums, functions, policies, routes
when = "app.models"                    # an expression; the file is skipped when false
owner = "codabra"                      # or "user": written once, then never touched
```

Capabilities list types, relations (`belongs_to`, `has_many`, `many_to_many`),
actions, account operations, function steps, operators, built-in functions and
validation rules, and switch auth, policies, events and views on or off. The
generation stops when the specification uses something the pack does not list,
and a pack that lists an unknown name is invalid. [Capabilities](./capabilities)
compares the built-in packs.

A file whose `owner` is `user` is a place for code of your own: Codabra writes
it when it is missing and never overwrites or deletes it.

### Extending a pack

A pack can start from another one and change only what differs:

```toml
[pack]
name = "nextjs"
extends = "node"
title = "Next.js"
description = "HTTP API in TypeScript with Next.js route handlers and SQLite"
revision = 1
```

The manifest is the base pack's, with this pack's values in place of the base's
ones: tables merge key by key, any other value (such as the `files` list)
replaces the base's whole. The templates are the base pack's plus this pack's,
which replace the base's at the same path. The built-in `nextjs` and `symfony`
packs extend `node` and `php` this way. A project pack that extends its own name
refines the built-in pack of that name.

## Templates

Templates receive one context:

| Key        | Content                                                                                                                           |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `app`      | The application: `name`, `features`, `enums`, `models`, `auth`, `functions`, `endpoints`, `routes`, `policies`, `events`, `views` |
| `target`   | `name`, `pack`, `output`, `database`, `port` and the target's `options`                                                           |
| `versions` | The pack's `[versions]`                                                                                                           |
| `http`     | Error codes and messages, validation patterns, the `datetime` format, Argon2id parameters, the sessions table                     |
| `codabra`  | `version` of the generator                                                                                                        |

With `each`, the current item is also available under its own name (`model`,
`enum`, `function`, `policy`, `route`) and as `item`. A route is a distinct path
of the endpoints, for frameworks that route by files: its `path`, its `segments`
and the names of its `endpoints`. Its parameters are named by slot: paths that
share a prefix use the same name at the same position, the parameter name of the
first path in order, as each endpoint's `segments` record in `slot`
(`/projects/:id` and `/projects/:project/tasks` give `/projects/[id]` and
`/projects/[id]/tasks`). `codabra inspect` prints the compiled application; the
context adds what templates need on top of it, such as column names, the
endpoints' parameters in order and the type of every expression.

Filters: `pascal`, `camel`, `snake`, `kebab`, `plural`, `local` (a variable name
that avoids reserved words), `quote` (a double-quoted string literal), `squote`
(a single-quoted one, as PHP writes it), `pad(width)`, `prefix_lines(prefix)`,
`type(table)` (spells a type with a type table) and `nonnull` (the type without
its `?`). Functions: `type_message(type)` and `code_for_status(status)`.

Output is tidied: trailing spaces and leading blank lines are removed, runs of
blank lines collapse into one (`[output] collapse_blank_lines = false` keeps
them), and every file ends with one newline.

## Keeping packs current

The built-in packs pin the latest stable release of their language, framework
and libraries. `cargo xtask targets update`, run every week by the **Targets
update** workflow, looks each `[versions]` entry up in its `[sources]`, keeps
the precision it is written with (`1.14` stays a minor version), bumps the
revision of every pack that changes, regenerates the lock files of these packs
and of the packs that extend them, and opens a pull request. Its conformance run
shows whether the templates still fit the new versions.

`cargo xtask targets locks` regenerates the lock files without moving a version,
and `cargo xtask targets docs` rewrites the pages generated from the packs (the
table of targets and [Capabilities](./capabilities)), which CI checks.

## Conformance

A pack is finished when the generated application passes the conformance suite:
one application
([`conformance/app`](https://github.com/ndnci/codabra/tree/main/conformance/app))
and HTTP tests written with [Hurl](https://hurl.dev) that run against every
target in Docker.

```sh
conformance/run.sh go
```

The script generates the application, runs the pack's `[check]` command, builds
and starts the image, then runs the tests. CI runs it for every built-in pack.
