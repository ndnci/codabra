# Commands

Every command works on the project of the current directory: the nearest
directory, from there upwards, that contains a `codabra.yml`. `--dir <DIR>`
names another one.

| Command                     | Description                                                        |
| --------------------------- | ------------------------------------------------------------------ |
| `codabra create <DIR>`      | Starts a new project in `DIR`, then generates it                   |
| `codabra add-target <PACK>` | Adds a target to `codabra.yml`, then generates it                  |
| `codabra validate`          | Checks the project and reports every problem                       |
| `codabra generate`          | Generates every target (see [Generating](/format/generate))        |
| `codabra dev`               | Generates a target, installs its dependencies and starts it        |
| `codabra build`             | Generates a target and builds its Docker image                     |
| `codabra targets`           | Lists the target packs                                             |
| `codabra inspect`           | Prints the compiled application model, as JSON                     |
| `codabra migrate`           | Converts a Codabra 0.2 project (see [Migrating](/format/migrate))  |
| `codabra schema --out DIR`  | Writes the JSON Schemas of `codabra.yml` and the specification     |
| `codabra upgrade [VERSION]` | Installs the latest Codabra, or `VERSION`, and regenerates the app |
| `codabra ui`                | Opens the project, or the list of projects, in the desktop app     |

## Starting a project

```sh
codabra create my-app --target go --target nextjs
```

`create` writes `codabra.yml`, a starter specification in `codabra/tasks.yml` (a
`Task` model with its policy and endpoints, behind the `auth` feature) and a
`.gitignore`, then generates every target. Without `--target`, it lists the
packs and asks which ones to use. `--no-generate` stops after writing the files.

`add-target` adds a target to an existing project without touching the rest of
`codabra.yml`, comments included:

```sh
codabra add-target symfony --name api --port 8000
```

| Option          | Description                                                    |
| --------------- | -------------------------------------------------------------- |
| `--name <NAME>` | Name of the target; defaults to the pack                       |
| `--output <D>`  | Output directory; defaults to `apps/<name>`                    |
| `--port <PORT>` | Development port; defaults to the pack's, or the next free one |
| `--no-generate` | Adds the target without generating it                          |

Both commands give each target its own port, so they can all run at once.

## Running a target

```sh
codabra dev --target api
```

`dev` generates the target, installs its dependencies with the pack's `install`
command (`npm ci`, `go mod download`, `composer install`), and starts its
development server with the pack's `dev` command, in the target's output
directory and with `PORT` set. The dependencies are installed again only when a
file at the top of the output directory changes, such as `package.json` or
`go.mod`; `--install` forces it. Codabra remembers what it installed in
`.codabra/dev.json`, a local file to keep out of version control. The language's
own tools must be installed: when one is missing, `codabra build` runs the
target in Docker instead.

`build` generates the target and builds the image of its `Dockerfile`, tagged
`<app>-<target>:latest` unless `--tag` is given:

```sh
codabra build --target api
docker run --rm -p 8080:8080 my-app-api:latest
```

Both commands need `--target` when the project has more than one.

## Desktop application

`codabra ui` starts the [desktop application](/getting-started/desktop) on the
project of the current directory, or on its list of projects outside one, and
returns at once. It looks for `codabra-desktop` next to `codabra`, then on the
`PATH`, and says how to install it when it is missing.

## Upgrading

`codabra upgrade` replaces the binary with the latest release, or with the
version given, through the release installer, then regenerates the project with
the new target packs, deleting the files they no longer produce. When Codabra
was installed with npm, it prints the npm command to run instead.
