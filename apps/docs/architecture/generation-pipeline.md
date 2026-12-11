# Generation Architecture

Codabra compiles meaning, not source code:

<Pipeline :stages="[
  { label: 'JSON config', via: 'load, feature expansion and validation' },
  { label: 'canonical ApplicationDefinition', via: 'TargetRenderer port' },
  { label: 'relative GeneratedFile plan', via: 'checked filesystem adapter' },
  { label: 'Next.js / Node / PHP / Go / Symfony files' },
]" />

## Why an intermediate model

Translating a Next.js handler into PHP or Go would copy framework accidents and
produce fragile code. The canonical model instead stores stable concepts: models
and fields, normalized endpoint parameters, CRUD/custom/redirect operations,
authentication requirements, voters, events and views.

Business inference happens once. For example, `DELETE /api/users/:id` resolves
to the `delete User` operation even when the route omits `response`. Every
renderer receives that same operation.

## Clean and hexagonal boundaries

- `core/domain` contains the framework-neutral application definition.
- `core/application` owns compilation and generation use cases.
- `core/ports` defines the target renderer output port.
- `providers` implements language/framework adapters.
- `cli` is the driving adapter for files, processes, Docker and prompts.
- Generated Node, PHP, Go and Symfony projects separate domain, application
  ports and infrastructure adapters.

The pipeline rejects absolute paths, `..` escapes and duplicate output paths
before any renderer output is written.

## The Rust core

Codabra 0.3 moves the core to Rust, in `crates/`, for three reasons that the
TypeScript core could not meet:

- **No Node.js requirement.** Generating a Go or PHP backend should not require
  installing Node. The CLI becomes one native binary, distributed through npm,
  GitHub Releases and a container image.
- **A typed logic language.** Function conditions were raw JavaScript copied
  into every target, which only worked for JavaScript targets. Expressions are
  now parsed and typed once, then rendered by each target.
- **One behaviour everywhere.** The canonical model documents the HTTP semantics
  (status codes, error bodies, validation, sessions) that every target must
  implement, and a shared conformance suite will check them.

| Crate              | Role                                                               |
| ------------------ | ------------------------------------------------------------------ |
| `codabra-ir`       | The canonical application model and its semantics                  |
| `codabra-config`   | Reading `codabra.yml` and the specification files; JSON Schemas    |
| `codabra-compiler` | Name resolution, type checking and implicit behaviour; diagnostics |
| `codabra-migrate`  | Conversion of Codabra 0.2 projects                                 |
| `codabra-cli`      | The `codabra` command                                              |

Targets will be data, not code: a target pack per language or framework, made of
pinned versions, type and operator tables and templates. Keeping packs on the
latest stable versions is then a matter of updating data and running the
conformance suite. The TypeScript packages remain the published CLI until the
Rust targets replace them.

## Adding a target

1. Implement `TargetRenderer` as a pure function from `ApplicationDefinition` to
   `RenderResult` transformation.
2. Implement `Provider` for initialization, dev, build and Docker lifecycle.
3. Register it in `providerRegistry` with persistence capability and port.
4. Test paths and representative CRUD/auth output.
5. Run lint, typecheck, tests and the generated target's native compiler.
