# Generating

`codabra generate` renders every target of `codabra.yml` and writes the result
into each target's output directory.

```yaml
targets:
  api:
    target: go # the target pack; defaults to the target's name
    output: apps/api # defaults to apps/<name>
    database: sqlite # defaults to the pack's first database
    port: 8080 # defaults to the pack's port
```

| Option            | Description                                                      |
| ----------------- | ---------------------------------------------------------------- |
| `--target <NAME>` | Generates only this target; repeat it for several                |
| `--dry-run`       | Lists the changes without writing anything                       |
| `--force`         | Overwrites files edited by hand or not written by Codabra        |
| `--dir <DIR>`     | The project; by default the nearest directory with `codabra.yml` |

`codabra targets` lists the target packs: the built-in ones and the project's
own (see [Target packs](./packs)). With `--format json` it prints their
manifests.

## Available targets

| Pack      | Runtime                                | Database                |
| --------- | -------------------------------------- | ----------------------- |
| `go`      | Go 1.27, `net/http`                    | SQLite (pure Go driver) |
| `node`    | Node.js 26, Express 5 (TypeScript)     | SQLite (`node:sqlite`)  |
| `php`     | PHP 8.6, FrankenPHP 1.14               | SQLite (PDO)            |
| `nextjs`  | Next.js 16 route handlers (TypeScript) | SQLite (`node:sqlite`)  |
| `symfony` | Symfony 8.2 on FrankenPHP              | SQLite (PDO)            |

The generated application is complete: storage with a schema created at start,
validation, authentication with Argon2id passwords and bearer sessions,
policies, functions, events and a `Dockerfile`. Every target passes the same
[conformance suite](https://github.com/ndnci/codabra/tree/main/conformance), so
they answer the same requests in the same way (see
[HTTP behaviour](./reference#http-behaviour)).

Before rendering, Codabra checks that the pack supports everything the
specification uses. A type, a rule or a step a pack lacks stops the generation
with the list of what is missing and where:

```text
error: target api: the go pack cannot generate:
  - type json (in model Article)
```

## No dead files

`.codabra/manifest.json` records every file Codabra wrote, with a hash of its
content. On each generation:

- a file that is no longer produced (a removed model, target or feature) is
  deleted, along with the directories it leaves empty;
- a generated file edited by hand stops the generation, and so does an existing
  file Codabra did not write: `--force` overwrites them;
- a file that is no longer produced but was edited by hand is kept and reported,
  and Codabra forgets it.

Commit `.codabra/manifest.json` with the generated code: it is what lets the
next generation clean up after the previous one.
