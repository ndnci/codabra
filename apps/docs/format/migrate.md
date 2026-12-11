# Migrating from Codabra 0.2

`codabra migrate` converts a project written for Codabra 0.2 (`codabra.json` and
the JSON files of `config/`) to [format 1](./overview), then checks the result.

```sh
codabra migrate --dry-run   # shows the files it would write and remove
codabra migrate             # converts the project in the current directory
codabra migrate --all ~/dev # converts every 0.2 project below a directory
```

`--all` skips `node_modules`, `target`, `vendor`, build output and hidden
directories. In a terminal, `validate` and `inspect` migrate an old project on
their own and show what they did; elsewhere (CI, scripts) they stop and ask you
to run `codabra migrate`.

## What it does

The new files are written first, then every file of the old format is removed:
`codabra.json`, the JSON files of `config/`, the `config/README.md` that
`codabra create` wrote (if unchanged), the schemas copied into
`.codabra/schemas/`, and the directories left empty. Entries for those schemas
are removed from `.vscode/settings.json`. Nothing of the old format stays
behind.

| Codabra 0.2                               | Format 1                                                               |
| ----------------------------------------- | ---------------------------------------------------------------------- |
| `providers`                               | `targets`; `orm` becomes a target option                               |
| `database: memory`                        | `database: sqlite`: data now persists                                  |
| `number`, `boolean`, `date`, `date_now`   | `int`, `bool`, `datetime`, `datetime` with `default: now`, read-only   |
| `required: false`                         | `?` after the type                                                     |
| `one-to-many` relation                    | `Model[]` with `via`, and the field pointing back on the other side    |
| Route `validation`                        | `rules` of the model fields                                            |
| Routes                                    | `endpoints`, as `list`, `get`, `create`, `update`, `delete`, `run`     |
| A `DELETE` route without `response`       | Deletes the record of the other routes on its path                     |
| `voters`, `self` conditions               | `policies`, `resource.userId == user.id`                               |
| Steps with `$name` and the `result` value | Typed steps; `$name` becomes `name`, texts are quoted                  |
| `condition` in JavaScript                 | An expression: `===` becomes `==`                                      |
| `onUserCreated` events                    | `User.created`, through a handler that receives the record             |
| A form without a route, with a password   | A form that submits to `POST /api/auth/login`, with the `auth` feature |
| `auth: true` routes or voters             | The `auth` feature, with real sessions                                 |

The command lists the changes of meaning worth reading, then compiles the
migrated project and reports anything left to fix: an expression that relied on
JavaScript, for instance.
