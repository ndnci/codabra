# Installation

Codabra is a single binary for Linux (x64, arm64), macOS (Intel, Apple silicon)
and Windows (x64). It needs nothing else to generate code.

## Linux and macOS

```sh
curl -fsSL https://github.com/ndnci/codabra/releases/latest/download/install.sh | sh
```

The script installs `codabra` into `~/.local/bin` for the current user, after
checking the download against the release's `SHA256SUMS`. It accepts
`--version X.Y.Z` and `--prefix DIR`, and records what it installed, so an
update removes what the new version no longer ships and
`sh ~/.local/lib/codabra/uninstall.sh` removes everything.

## Windows

In PowerShell:

```powershell
irm https://github.com/ndnci/codabra/releases/latest/download/install.ps1 | iex
```

`codabra.exe` goes to `%LOCALAPPDATA%\Programs\codabra\bin`, which is added to
your `PATH`.

## npm

```sh
npm install --global @ndnci/codabra
```

or, in a JavaScript project, as a development dependency:

```sh
npm install --save-dev @ndnci/codabra
```

The package is a small launcher. On its first run, it downloads the binary for
your system from the GitHub release of the same version, checks it against the
release's `SHA256SUMS` and keeps it in the package (or in your user cache when
the package is read-only); Node.js then only starts it, and npm removes it with
the package. The first run therefore needs access to `github.com`:

- `CODABRA_DOWNLOAD_URL` downloads from a mirror of
  `https://github.com/ndnci/codabra/releases/download` instead;
- `CODABRA_BINARY=/path/to/codabra` runs a binary you installed yourself,
  without downloading anything;
- behind a proxy, set `NODE_USE_ENV_PROXY=1` so that Node.js uses `HTTPS_PROXY`.

## Docker

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/ndnci/codabra generate
```

The image holds only the static binary. It generates and validates projects;
`codabra dev` and `codabra build` need the target's tools or Docker on your
machine.

## Desktop application

The [desktop application](/getting-started/desktop) is installed on request: add
`--desktop` to the script (`... install.sh | sh -s -- --desktop`), or set
`$env:CODABRA_DESKTOP=1` before running `install.ps1` on Windows. `codabra ui`
then opens it.

## Upgrading

```sh
codabra upgrade
```

`upgrade` installs the latest release where Codabra already is, the desktop
application included when it is installed, then regenerates the project of the
current directory with the new target packs. When Codabra came from npm, it
prints the npm command to run instead.

## From source

With [Rust](https://rustup.rs) installed:

```sh
cargo install --locked --git https://github.com/ndnci/codabra codabra-cli
```

## Next steps

Continue with the [Quick start](/getting-started/quick-start).
