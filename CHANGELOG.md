# Changelog

All notable changes to this project will be documented in this file.

Each release has a section, named after its version, which becomes the notes of
its GitHub release.

## 0.3.1

- `codabra migrate` turns a form without a route that asks for a password into a
  sign-in form even when no route required authentication: it adds the `auth`
  feature and submits the form to `POST /api/auth/login`, so the migrated
  project compiles.
- A form without an endpoint is reported once: its inputs are no longer also
  reported as outside a form. Messages use "an" before a vowel ("an email").

## 0.3.0

Codabra is rewritten in Rust: one static binary, no Node.js needed.

- Add a Rust workspace (`crates/`) with the canonical application model, the
  reader of the new project format, the compiler and the `codabra` command.
- Introduce format 1: `codabra.yml` and YAML or JSON specification files with
  typed fields, validation rules, policies, events, views, `resources` for CRUD
  endpoints, and functions written as typed steps and expressions instead of
  JavaScript conditions. JSON Schemas are published for editors.
- `codabra validate` and `codabra inspect` report every problem at once with its
  file and path, and suggestions for misspelled names.
- `codabra migrate` converts Codabra 0.2 projects, including every project below
  a directory with `--all`, and removes the old files; `validate` and `inspect`
  migrate an old project on their own in a terminal.
- Add `codabra generate`, which renders each target with a target pack: a
  `target.toml` manifest and MiniJinja templates, embedded in the binary or
  provided by the project in `.codabra/targets/`. A pack declares what it
  supports, and generation stops with the list of anything missing.
  `codabra targets` lists the packs.
- Keep generated code free of dead files: `.codabra/manifest.json` records what
  was written, so a regeneration deletes files that are no longer produced and
  refuses to overwrite files edited by hand unless `--force` is given.
- Add the `go` target: a complete `net/http` API on SQLite (pure Go driver) with
  validation, Argon2id authentication, policies, functions, events and a
  `Dockerfile`, formatted as `gofmt` does.
- Add the `node` target: an Express 5 API in TypeScript run directly by Node.js
  26, on `node:sqlite`, checked with `tsc`.
- Add the `php` target: a PHP 8.6 API served by FrankenPHP, on PDO SQLite,
  without dependencies, checked with PHPStan at level 8.
- Error bodies list `code`, `message` and `fields` in that order, with the
  fields sorted by name, in every target.
- Add the `squote` template filter.
- Add the `nextjs` target: the node pack's API served by Next.js 16 route
  handlers, one route file per path, built as a standalone server.
- Add the `symfony` target: the php pack's API served by Symfony 8.2
  (HttpKernel, attribute routes, a console command for migrations) on
  FrankenPHP, with Composer and PHPStan.
- A pack can extend another with `[pack] extends`, merging its manifest and
  templates over the base pack's; `each = "routes"` writes one file per path.
- The node and php runtimes no longer write responses themselves, so frameworks
  can share them.
- Keep the target packs current: `cargo xtask targets update` moves the versions
  a pack pins to the latest releases of their `[sources]`, bumps its revision
  and regenerates its `[[locks]]`; the weekly **Targets update** workflow opens
  a pull request with the result.
- Generate the table of targets and the new **Capabilities** page from the packs
  (`cargo xtask targets docs`, checked by CI). A pack that lists an unknown
  capability is invalid, and `[check]` may use `{{ versions.x }}`.
- Add the conformance suite (`conformance/`): one application and HTTP tests
  that every target must pass in Docker, run by CI.
- Narrow optional values through `and`, `or` and `not` in conditions.
- Add `codabra create`, which starts a project with a starter specification and
  generates it, and `codabra add-target`, which adds a target to `codabra.yml`
  while keeping the rest of the file.
- Add `codabra dev`, which installs a target's dependencies when they change and
  starts its development server, and `codabra build`, which builds its Docker
  image.
- Add `codabra upgrade`, which installs the latest release and regenerates the
  project.
- Generated applications add the columns of new fields to existing tables when
  they start, with the field's default for the rows already there, and refuse to
  start when a new required field has no value to give them.
- Ship Codabra as release archives for Linux (static, x64 and arm64), macOS and
  Windows, with `install.sh` and `install.ps1` that check the download and
  remove the files of an earlier version on update, as the npm package
  `@ndnci/codabra` (a launcher that downloads the binary for the system from the
  release on its first run and checks it against `SHA256SUMS`) and as the image
  `ghcr.io/ndnci/codabra`.
- Add the desktop application, `codabra-desktop`, built with GPUI: recent
  projects and a new project form, an overview that draws the APIs, models and
  functions and how they connect on a canvas, an editor of the specification
  checked as you type, and the targets with generation, the development server
  and the image build. `codabra ui` opens it; `install.sh --desktop` and
  `install.ps1` (`CODABRA_DESKTOP=1`) install it from the release archives for
  Linux, macOS and Windows.
- Diagnostics give the line and column of the problem in its file.
- Remove the TypeScript implementation (`packages/core`, `packages/providers`,
  the TypeScript CLI and `create-codabra`), the 0.2 example app and the 0.2
  documentation; `codabra create` replaces `create-codabra`.
- Target names in `codabra.yml` are checked against the available packs instead
  of a fixed list.

## 0.2.0

### Minor Changes

- Add a framework-neutral application model and generation pipeline with
  validated output paths and provider adapters.
- Add Node.js/Express, framework-free PHP, Go `net/http`, and Symfony 7.4 LTS
  targets alongside Next.js.
- Add reusable `auth`, `admin`, and `comments` feature kits that expand once and
  render through every configured provider.
- Integrate multi-provider create, generate, dev, build, database, and Docker
  workflows into the CLI.

### Patch Changes

- Read the CLI version from package metadata so `codabra --version` matches the
  published package.
- Honor each provider's development port and forward explicit `--port` values.
- Generate Next.js dynamic route parameters with the asynchronous contract and
  perform inferred delete operations instead of returning a false success.
- Add formatting, linting, commit validation, tests, CI checks, release tooling,
  and multi-language architecture documentation.
