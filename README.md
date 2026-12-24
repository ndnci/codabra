<div align="center">
  <img src="https://raw.githubusercontent.com/ndnci/codabra/main/assets/logo.png" alt="Codabra logo" width="120" />

  <h1>Codabra</h1>
  <p><strong>Describe an application once, in YAML. Generate it in the language you choose.</strong></p>
  <p>Codabra compiles a typed specification into a complete backend in Go, Node.js, Next.js, PHP or Symfony, and every target answers the same requests in the same way.</p>

  <a href="https://ndnci.github.io/codabra/">
    <img alt="Documentation" src="https://img.shields.io/badge/docs-ndnci.github.io%2Fcodabra-0070f3?style=flat-square" />
  </a>
  <a href="https://github.com/ndnci/codabra/releases">
    <img alt="Release" src="https://img.shields.io/github/v/release/ndnci/codabra?style=flat-square&color=0070f3&include_prereleases" />
  </a>
  <a href="https://www.npmjs.com/package/@ndnci/codabra">
    <img alt="npm version" src="https://img.shields.io/npm/v/@ndnci/codabra?style=flat-square&color=0070f3" />
  </a>
  <a href="https://github.com/ndnci/codabra/blob/main/LICENSE">
    <img alt="License" src="https://img.shields.io/github/license/ndnci/codabra?style=flat-square&color=0070f3" />
  </a>
  <a href="https://github.com/ndnci/codabra/actions">
    <img alt="CI" src="https://img.shields.io/github/actions/workflow/status/ndnci/codabra/ci.yml?style=flat-square&label=CI&color=0070f3" />
  </a>
</div>

---

## Install

```sh
curl -fsSL https://github.com/ndnci/codabra/releases/latest/download/install.sh | sh
```

On Windows:
`irm https://github.com/ndnci/codabra/releases/latest/download/install.ps1 | iex`.
With npm: `npm install --global @ndnci/codabra`. With Docker:
`ghcr.io/ndnci/codabra`. Codabra is one static binary: generating code needs
nothing else.

Add `-s -- --desktop` after `sh` to install the
[desktop application](https://ndnci.github.io/codabra/getting-started/desktop)
too: create projects, see the whole application on a canvas and edit its
specification with live checking. `codabra ui` opens it.

## Quick start

```sh
codabra create my-app --target node   # a project with a starter specification
cd my-app
codabra dev                           # installs the dependencies and starts the app
codabra add-target go                 # the same application, in Go
codabra build --target go             # its Docker image
```

A specification describes models, policies, endpoints, functions, events and
views:

```yaml
models:
  Task:
    owner: author
    timestamps: true
    fields:
      author: Account
      title:
        type: string
        rules: [not_blank, { max_length: 200 }]
      done:
        type: bool
        default: false

policies:
  TaskPolicy:
    model: Task
    rules:
      - allow: [read, update, delete]
        when: owner

resources:
  Task:
    auth: true
    policy: TaskPolicy
```

`codabra validate` reports every problem at once, with its file and path.
`codabra generate` writes each target and removes the files it no longer
produces.

## How it works

The specification compiles into one canonical model. Each target **pack**
(`targets/<name>/`: a manifest and MiniJinja templates) renders that model as
idiomatic code: SQLite storage whose schema follows the specification,
validation, Argon2id authentication, policies, functions, events and a
`Dockerfile`. One [conformance suite](conformance/) runs against every target,
and the packs track the latest releases of their languages and frameworks
through a weekly update.

## Repository

```text
crates/      the Rust workspace: model, reader, compiler, engine, CLI, desktop
targets/     the target packs
conformance/ the HTTP tests every target passes
packages/cli the npm package (a launcher that downloads the binary)
apps/docs    the documentation
```

See the [documentation](https://ndnci.github.io/codabra/) and
[Contributing](https://ndnci.github.io/codabra/contributing/overview).

## Sponsor

[GitHub Sponsors](https://github.com/sponsors/ndnci): give once or every month
to NDNCI, the organization that makes Codabra.

## License

Codabra is source-available under the [Elastic License 2.0](LICENSE).
