<!-- cspell:ignore strng -->

# Format 1 (preview)

Codabra 0.3 replaces the JSON files of `config/` with a typed specification
written in YAML (JSON works too), and its core with a native Rust compiler that
needs no Node.js. This section describes the new format.

::: warning Preview The compiler and the Go target are ready; the other targets
arrive in the next releases, one language at a time. Until then, the published
`@ndnci/codabra` package keeps the format described in
[Config System](/config/overview). Build the new CLI from the repository with
`cargo build --release -p codabra-cli`. :::

## A project

```text
my-app/
├── codabra.yml        # project settings
└── codabra/           # the specification, in as many files as you like
    ├── posts.yml
    └── views.yml
```

```yaml
# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/codabra.schema.json
version: 1
name: blog
features: [auth, comments]

targets:
  api:
    target: go
    database: sqlite
    port: 8080
```

| Key        | Description                                                                         |
| ---------- | ----------------------------------------------------------------------------------- |
| `version`  | Format version, `1`. Required.                                                      |
| `name`     | Application name; defaults to the directory name.                                   |
| `include`  | Directories of specification files, inside the project; defaults to `[codabra]`.    |
| `features` | Built-in kits: `auth`, `admin`, `comments`.                                         |
| `targets`  | Outputs keyed by name: `target`, `output`, `database`, `port` and target `options`. |

`codabra.yml` may also hold specification sections itself, which suits small
projects. Every file of the included directories is read, in path order; a name
may be defined only once across all of them.

The first line of each file names its JSON Schema, so editors with the YAML
language server complete keys and flag mistakes as you type.

## What is checked

`codabra validate` compiles the whole project into one canonical model and
reports every problem at once, with the file and the path of the value:

```text
error: unknown type `strng`
  --> codabra/posts.yml at models.Post.fields.title.type
  = help: did you mean `string`?
```

Names are resolved, expressions are typed, conflicting endpoints are detected,
and every implicit behaviour (identifiers, timestamps, request bodies, status
codes, error responses) is spelled out in the model that targets render.
`codabra inspect` prints that model as JSON.

| Command                      | Description                                                     |
| ---------------------------- | --------------------------------------------------------------- |
| `codabra validate`           | Checks the project; `--format json` for tools. Exits 1 on error |
| `codabra inspect`            | Prints the compiled application model                           |
| `codabra generate`           | Writes the targets' code, see [Generating](./generate)          |
| `codabra targets`            | Lists the target packs, see [Target packs](./packs)             |
| `codabra migrate`            | Converts a Codabra 0.2 project, see [Migration](./migrate)      |
| `codabra schema --out <DIR>` | Writes the JSON Schemas of the files                            |

Every command accepts `--dir <DIR>`; by default it uses the nearest directory
with a `codabra.yml`.

The [reference](./reference) describes each section. The
[blog example](https://github.com/ndnci/codabra/tree/main/examples/blog) uses
most of them.
