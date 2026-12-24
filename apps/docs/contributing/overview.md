# Contributing

Codabra is a Rust workspace; target packs are data (TOML and MiniJinja
templates); the documentation is a VitePress site.

```text
codabra/
├── crates/
│   ├── codabra-ir/        # the canonical application model
│   ├── codabra-config/    # reading codabra.yml and the specification, JSON Schemas
│   ├── codabra-compiler/  # specification → model, with every diagnostic
│   ├── codabra-migrate/   # Codabra 0.2 projects → format 1
│   ├── codabra-engine/    # packs, rendering, the no-dead-files manifest
│   ├── codabra-cli/       # the codabra command
│   └── codabra-desktop/   # the desktop application (GPUI)
├── targets/<pack>/        # target.toml and templates/, embedded in the binary
├── conformance/           # one application and the HTTP tests every target passes
├── xtask/                 # cargo xtask targets update|locks|docs
├── packages/cli/          # the npm package: a launcher that downloads the binary
├── scripts/               # install.sh, install.ps1, uninstall.sh
├── packaging/             # release archives, the npm package, the Linux menu entry
└── apps/docs/             # this site
```

## Setup

You need [Rust](https://rustup.rs) (stable), Docker for the conformance suite,
and Node.js with pnpm for the documentation and the repository's checks.

```sh
pnpm install                       # formatting, lint and commit hooks
cargo build                        # target/debug/codabra
cargo test --workspace
conformance/run.sh go              # generate, check, build and test one target
pnpm docs:dev                      # this site, on localhost
```

The desktop application is built with [GPUI](https://www.gpui.rs) and needs a
newer Rust than the rest (its own `rust-version`). On Linux, building it needs
the development packages of `libxcb`, `libxkbcommon` (with its X11 part),
`libwayland`, `fontconfig` and `freetype`; `cargo run -p codabra-desktop` starts
it.

## Checks

Pull requests pass the **CI ok** check, which needs:

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` on Linux, macOS and Windows;
- the minimum Rust versions (the workspace's and the desktop's) and
  `cargo deny check`;
- the conformance suite on every pack;
- `cargo xtask targets docs --check`: the generated pages are current;
- `pnpm format:check`, `pnpm lint`, `pnpm spellcheck` and `pnpm docs:build`.

A pull request that changes only text (Markdown, this site), the Sponsor
button's file (`.github/FUNDING.yml`) or the spelling dictionaries builds and
tests nothing: only the last line runs, and its merge starts no CI run and no
image on `main`. The generated pages, the published schemas and every file under
`crates/`, `targets/`, `conformance/`, `examples/` and `xtask/` are code,
whatever their extension. The list is at the top of `.github/workflows/ci.yml`;
`.github/workflows/container.yml` has the same.

## Changing a target

A pack is `targets/<name>/target.toml` and its `templates/` (see
[Target packs](/format/packs)). Change the templates, bump `revision`, then run
`conformance/run.sh <name>`. A new capability needs a request in
`conformance/tests/` that every pack passes.

`cargo xtask targets update` moves the pinned versions to the latest releases
and regenerates the lock files; the weekly **Targets update** workflow does the
same and opens a pull request.

## Releasing

The version is in `Cargo.toml` and `packages/cli/package.json`, and
`CHANGELOG.md` has a section for it. Pushing the tag `vX.Y.Z` builds the
archives, publishes the GitHub release with the installers and checksums, then
the npm package; the container workflow publishes the image.
