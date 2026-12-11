# Reference

A specification file holds any of these sections: `enums`, `models`, `auth`,
`functions`, `endpoints`, `resources`, `policies`, `events` and `views`.

## Types

| Type       | Values                                   |
| ---------- | ---------------------------------------- |
| `string`   | Short text                               |
| `text`     | Long text                                |
| `int`      | 64-bit integer                           |
| `float`    | 64-bit floating point number             |
| `bool`     | `true` or `false`                        |
| `uuid`     | UUID                                     |
| `date`     | Calendar date, `YYYY-MM-DD`              |
| `datetime` | Date and time, RFC 3339                  |
| `json`     | Any JSON value                           |
| `password` | Stored hashed (Argon2id), never returned |

An enum or a model name is a type too. `?` makes a value optional (`string?`)
and `[]` makes a list (`Tag[]`).

## Enums

```yaml
enums:
  PostStatus: [draft, published]
```

A field can also list its values inline: `status: { enum: [draft, published] }`
creates the enum `PostStatus` for the model `Post`.

## Models

```yaml
models:
  Post:
    owner: author
    timestamps: true
    fields:
      author: Account
      title:
        type: string
        rules: [not_blank, { max_length: 200 }]
      body: text
      status:
        type: PostStatus
        default: draft
      publishedAt: datetime?
```

Every model has a UUID `id`. `timestamps: true` adds `createdAt` and
`updatedAt`, set by the server. `table` overrides the table name (snake_case
plural by default).

A field is a type, or a mapping with these keys:

| Key           | Description                                                           |
| ------------- | --------------------------------------------------------------------- |
| `type`        | The type                                                              |
| `enum`        | Inline enum values, instead of `type`                                 |
| `optional`    | Same as `?` after the type                                            |
| `unique`      | No two records share the value (409 `conflict` otherwise)             |
| `default`     | A literal value; `now` for `datetime`, `today` for `date`             |
| `rules`       | Validation rules, see below                                           |
| `readonly`    | Returned but never written by clients                                 |
| `private`     | Neither returned nor written by clients                               |
| `via`         | The field of the other model that points back, for has-many relations |
| `description` | Free text                                                             |

A `password` field is write-only: clients send it, the server never returns it.

### Changing models

The generated application keeps its SQLite database in step with the
specification when it starts: it creates the tables of new models and adds the
columns of new fields to existing tables. Rows already there get the field's
`default`, or `null` when the field is optional. A new required field with no
literal default (or with `now`/`today`) cannot be filled in for them: the
application then refuses to start while the table has rows, and says so; make
the field optional or give it a default. A field you remove keeps its column and
its data, and a new `unique` field gets a unique index.

### Relations

| Written                                | Meaning                                                    |
| -------------------------------------- | ---------------------------------------------------------- |
| `author: Account`                      | Belongs to: stores the id of an `Account`                  |
| `posts: { type: Post[], via: author }` | Has many: the `Post` records whose `author` is this record |
| `tags: Tag[]`                          | Many to many, through a join table                         |

In JSON, a belongs-to field holds the id of the related record. Lists of related
records are not part of the record.

### Owner

`owner` names a required belongs-to field pointing at the account model of
[`auth`](#auth). Creating a record sets it to the signed-in account, so clients
cannot choose it; the create endpoint must require authentication. Policies use
it with `when: owner`.

### Rules

| Rule                       | Applies to       |
| -------------------------- | ---------------- |
| `not_blank`                | texts            |
| `email`, `url`             | texts            |
| `{ min_length: 8 }`        | texts, passwords |
| `{ max_length: 200 }`      | texts, passwords |
| `{ min: 0 }`, `{ max: 9 }` | numbers          |
| `{ pattern: "^[a-z]+$" }`  | texts            |

Any rule takes a `message`: `{ min_length: 8, message: Too short }`. Patterns
must work in every target language: no look-around, named groups,
back-references, possessive quantifiers or atomic groups.

## Auth

```yaml
auth:
  model: Account
  identifier: email # a required, unique string field
  password: password # a password field
  session_days: 30
```

Sessions use opaque bearer tokens, stored hashed. The `auth` feature declares
the `Account` model, this section and the account endpoints; declare `Account`
yourself to change its fields.

## Expressions

Conditions and values in functions and policies are expressions. Text literals
are quoted, so a value that is a text is written `"'published'"` in YAML.

| Kind       | Written                                                                                                               |
| ---------- | --------------------------------------------------------------------------------------------------------------------- |
| Literals   | `42`, `3.5`, `true`, `null`, `'text'`, `[1, 2]`                                                                       |
| Names      | parameters, step results, `user`, `resource`                                                                          |
| Fields     | `post.title`, `user.id`                                                                                               |
| Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=`, `in`                                                                                |
| Logic      | `and` / `&&`, `or` / `\|\|`, `not` / `!`                                                                              |
| Arithmetic | `+`, `-`, `*`, `/`, `%`                                                                                               |
| Fallback   | `value ?? 'default'`                                                                                                  |
| Functions  | `len`, `lower`, `upper`, `trim`, `contains`, `starts_with`, `ends_with`, `now`, `today`, `abs`, `min`, `max`, `round` |

Every expression has a type, checked against where it is used. Reading a field
of an optional record gives `null` when the record is `null`, so the result is
optional too: write `task.done ?? false`, or check first. After
`if: task == null` whose steps end with `fail` or `return`, `task` is known not
to be `null`.

## Functions

```yaml
functions:
  PublishPost:
    description: Publishes a draft of the signed-in author.
    params:
      id: uuid
    returns: Post
    steps:
      - find: Post
        where: { id: id }
        as: post
      - if: post == null
        then:
          - fail: { status: 404, message: Post not found }
      - update: Post
        id: id
        data: { status: "'published'" }
        as: published
      - return: published
```

A step does one thing:

| Step     | Keys                                      | Does                                                  |
| -------- | ----------------------------------------- | ----------------------------------------------------- |
| `let`    | `{ name: expression }`                    | Names a value                                         |
| `find`   | `where`, `as`                             | The first matching record, or `null`                  |
| `list`   | `where`, `order_by`, `limit`, `as`        | Matching records; `order_by: [-createdAt]` sorts down |
| `create` | `data`, `as`                              | Validates and inserts a record                        |
| `update` | `id`, `data`, `as`                        | Updates the record with this id; 404 if there is none |
| `delete` | `id`                                      | Deletes the record with this id; 404 if there is none |
| `if`     | `then`, `else`                            | Runs steps when the condition holds                   |
| `call`   | `args`, `as`                              | Calls another function                                |
| `fail`   | a message, or `status`, `code`, `message` | Stops with an error response (400 by default)         |
| `return` | an expression                             | Ends the function                                     |

A function runs in one transaction: when it fails, its writes are rolled back. A
function with `returns` must end every path with `return` or `fail`.

## Endpoints

```yaml
endpoints:
  GET /api/posts: list Post
  POST /api/posts/:id/publish:
    run: PublishPost
    auth: true
```

Endpoints are keyed by `METHOD /path`; path parameters are `:camelCase`. The
value is `<action> <argument>`, or a mapping with one action and options:

| Action     | Method         | Does                                                                |
| ---------- | -------------- | ------------------------------------------------------------------- |
| `list`     | GET            | Records; path and `query` parameters named after fields filter them |
| `get`      | GET            | The record whose id is the path parameter                           |
| `create`   | POST           | Creates a record from the body (201)                                |
| `update`   | PATCH or PUT   | Changes the fields sent in the body                                 |
| `delete`   | DELETE         | Deletes the record (204)                                            |
| `run`      | any            | Calls a function, see below                                         |
| `redirect` | any            | Redirects (302 by default) to a path or URL                         |
| `account`  | POST, GET `me` | `register`, `login`, `logout` or `me`                               |

Options: `auth` (requires a signed-in account), `policy` (for CRUD actions),
`query` (filters of a `list`), `status` (of `run` and `redirect`) and
`description`.

`run` takes the function's parameters from the path parameters of the same name,
then from the query string for GET and DELETE, or from the JSON body. It answers
200 with the returned value, or 204 when the function returns nothing.

### Resources

`resources` declares the five CRUD endpoints of a model at once:

```yaml
resources:
  Post:
    path: /api/posts # the default: /api/<kebab-case plural>
    only: [list, get, create, update, delete]
    auth: [create, update, delete] # or true for all
    policy: PostPolicy
    filters: [status, author]
```

Two endpoints that match the same requests are an error.

## Policies

```yaml
policies:
  PostPolicy:
    model: Post
    rules:
      - allow: read
        when: resource.status == 'published' or resource.author == user.id
      - allow: create
        when: user != null
      - allow: [update, delete]
        when: owner
```

Anything no rule allows is denied with 403. Conditions see `user` (`null` for
anonymous requests) and, except in rules that allow `create`, `resource`. On a
list, the `read` rules filter the records returned.

## Events

```yaml
events:
  Post.updated: StampPublication
```

After a record is created, updated or deleted, in the same transaction, each
listed function is called with the record as its only argument.

## Views

```yaml
views:
  SignIn:
    path: /sign-in
    root:
      type: form
      endpoint: POST /api/auth/login
      children:
        - { type: email, field: email, label: Email }
        - { type: password, field: password, label: Password }
        - { type: button, label: Sign in }
```

Component types: `container`, `flex`, `heading`, `text`, `card`, `list`,
`table`, `form`, `input`, `email`, `password`, `select` and `button`. A form
submits to an endpoint, and its inputs name fields of that endpoint's body;
`card`, `list` and `table` show a `model`, loaded from a list or get endpoint.

## HTTP behaviour

Every target answers the same way. Records are JSON objects with their readable
fields; a belongs-to field holds the id of the related record, and has-many
relations are left out. An optional field without a value is `null`. A
`datetime` is written in UTC with milliseconds (`2025-01-31T12:00:00.000Z`), a
`date` as `YYYY-MM-DD`, and ids in lowercase. Lists return records in the order
they were created.

| Action   | Success               | Missing record |
| -------- | --------------------- | -------------- |
| `list`   | 200, array of records |                |
| `get`    | 200, record           | 404            |
| `create` | 201, record           |                |
| `update` | 200, record           | 404            |
| `delete` | 204, empty body       | 404            |

Paths match exactly: a trailing slash, another letter case or a method the path
does not have answers 404, like any unknown path. In a request body, `null` is
accepted only for an optional field, and an unknown field is an error. Deleting
a record deletes the records whose required belongs-to field points at it and
clears the optional ones.

Errors share one body, its keys always in this order and the fields sorted by
name:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "The request is invalid.",
    "fields": { "email": ["is required"] }
  }
}
```

| Status | Code                  | When                                    |
| ------ | --------------------- | --------------------------------------- |
| 400    | `invalid_json`        | The body is not JSON                    |
| 401    | `unauthorized`        | Authentication required, no valid token |
| 401    | `invalid_credentials` | Wrong identifier or password on login   |
| 403    | `forbidden`           | A policy denies the action              |
| 404    | `not_found`           | No such record                          |
| 409    | `conflict`            | A unique value is taken                 |
| 422    | `validation_failed`   | Every failing field, with its messages  |
| 500    | `internal_error`      | Anything unexpected, without details    |

Checks run in this order and the first failure answers: malformed JSON (400),
authentication (401), a path id that is not a UUID or a missing record (404),
policies (403), validation (422), then unique values (409, with
`is already taken` for each field).
