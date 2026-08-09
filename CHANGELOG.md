# Changelog

All notable changes to this project will be documented in this file.

This file is managed with
[Changesets](https://github.com/changesets/changesets).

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
