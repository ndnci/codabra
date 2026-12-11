# Quick start

## 1. Create a project

```sh
codabra create my-app --target node
cd my-app
```

Without `--target`, `create` lists the target packs and asks which ones you
want. It writes:

```text
my-app/
├── codabra.yml          # settings: name, features, targets
├── codabra/tasks.yml    # the specification: a Task model, its policy, its endpoints
├── .gitignore
├── .codabra/manifest.json
└── apps/node/           # the generated application
```

## 2. Run it

```sh
codabra dev
```

`dev` installs the application's dependencies the first time (here with
`npm ci`) and starts it on its port, 3000 for `node`. The `auth` feature adds
sign-up and sign-in:

```sh
curl -s localhost:3000/api/auth/register -H 'content-type: application/json' \
  -d '{"email":"ada@example.com","password":"correct horse battery"}'
```

The answer carries a token; send it as `Authorization: Bearer <token>` to create
and list tasks at `/api/tasks`.

## 3. Change the specification

Add a field to `codabra/tasks.yml`:

```yaml
models:
  Task:
    fields:
      dueOn: date?
```

`codabra validate` checks the change; `codabra dev` (or `codabra generate`)
rewrites the application. The database schema follows at the next start.

## 4. Add a language

```sh
codabra add-target go
codabra dev --target go
```

The same application, in Go, on port 8080. Both targets answer the same requests
in the same way.

## 5. Ship it

```sh
codabra build --target go
docker run --rm -p 8080:8080 my-app-go:latest
```

## Next steps

- [The specification](/format/overview) and its [reference](/format/reference)
- [Commands](/cli/commands)
- [Target packs](/format/packs), to change what a target generates
