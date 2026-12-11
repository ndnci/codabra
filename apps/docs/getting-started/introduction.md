# Introduction

**Codabra** turns a description of an application, written once in YAML, into a
complete backend in the language you choose: Go, Node.js, Next.js, PHP or
Symfony.

## How it works

<Flow :steps="['codabra.yml + codabra/', 'canonical model', 'target packs', 'apps/<target>']" />

1. You describe models, access rules, endpoints, functions, events and views in
   a typed [specification](/format/overview).
2. `codabra validate` compiles it into one canonical model and reports every
   problem at once, with its file and path.
3. Each target **pack** renders that model as idiomatic code for its language:
   storage on SQLite, validation, authentication, policies, functions, events
   and a `Dockerfile`.

Every target passes the same
[conformance suite](https://github.com/ndnci/codabra/tree/main/conformance), so
the same request gets the same answer whichever language you generate.

## Core concepts

| Concept       | What it is                                                     |
| ------------- | -------------------------------------------------------------- |
| **Models**    | Typed data with validation rules and relations                 |
| **Resources** | The CRUD endpoints of a model, with filters and authentication |
| **Policies**  | Who may read, create, update or delete what                    |
| **Functions** | Application logic written as typed steps and expressions       |
| **Events**    | Steps run when something happens, such as a model created      |
| **Views**     | Declarative pages, for the targets that render them            |
| **Features**  | Built-in kits: `auth`, `admin` and `comments`                  |
| **Targets**   | Where and in which language the application is generated       |

## Design principles

- The specification is the **single source of truth**; generated code is
  rewritten, and files Codabra no longer produces are removed.
- Generated code is **plain code** of its language, using its usual tools: you
  can read it, run it and deploy it without Codabra.
- Codabra is **one static binary**: no Node.js, PHP or Go is needed to generate
  code, only to run the target you chose.
- Packs are **data**, templates and a manifest: a project can add its own.

## Next steps

Continue with the [Installation](/getting-started/installation) guide.
