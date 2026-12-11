//! Compiles whole projects: the examples of the repository, the feature kits, and projects with
//! mistakes, whose diagnostics are part of the user interface.

// cspell:ignore strng Acount titel tabel

// Test helpers fail loudly.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use codabra_compiler::Compilation;

/// The built-in target packs.
fn packs() -> Vec<String> {
    ["go", "nextjs", "node", "php", "symfony"].map(String::from).to_vec()
}

fn compile_dir(root: &Path) -> Compilation {
    codabra_compiler::compile_dir(root, &packs()).unwrap_or_else(|error| panic!("{}: {error}", root.display()))
}

/// Compiles a project made of `codabra.yml` and the given spec documents.
fn compile_files(settings: &str, files: &[(&str, &str)]) -> Compilation {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("codabra.yml"), format!("version: 1\nname: test\n{settings}")).unwrap();
    for (name, text) in files {
        let path = dir.path().join("codabra").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    compile_dir(dir.path())
}

fn diagnostics(compilation: &Compilation) -> String {
    compilation.diagnostics.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

fn errors(settings: &str, spec: &str) -> String {
    let compilation = compile_files(settings, &[("spec.yml", spec)]);
    assert!(compilation.has_errors(), "expected errors, got an application");
    assert!(compilation.application.is_none());
    diagnostics(&compilation)
}

#[test]
fn blog_example() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blog");
    let compilation = compile_dir(&root);
    assert_eq!(diagnostics(&compilation), "");
    insta::assert_json_snapshot!(compilation.application);
}

#[test]
fn feature_kits() {
    let compilation = compile_files("features: [admin, comments]\n", &[]);
    assert_eq!(diagnostics(&compilation), "");
    let application = compilation.application.unwrap();
    assert_eq!(application.features, ["auth", "admin", "comments"]);
    insta::assert_json_snapshot!(application);
}

#[test]
fn a_project_overrides_a_kit() {
    let spec = "
models:
  Account:
    fields:
      email:
        type: string
        unique: true
      password: password
      displayName: string
";
    let compilation = compile_files("features: [auth]\n", &[("accounts.yml", spec)]);
    assert_eq!(diagnostics(&compilation), "");
    let application = compilation.application.unwrap();
    let account = application.model("Account").unwrap();
    let fields: Vec<&str> = account.fields.iter().map(|field| field.name.as_str()).collect();
    assert_eq!(fields, ["id", "email", "password", "displayName"]);
}

#[test]
fn unknown_names() {
    insta::assert_snapshot!(errors(
        "features: [comment]\ntargets:\n  api:\n    target: golang\n",
        "
models:
  Post:
    fields:
      title: strng
      author: Acount
resources:
  Posts: {}
"
    ));
}

#[test]
fn function_mistakes() {
    insta::assert_snapshot!(errors(
        "",
        "
models:
  Task:
    fields:
      title: string
      done:
        type: bool
        default: false
functions:
  Complete:
    params:
      id: uuid
    returns: Task
    steps:
      - find: Task
        where: { id: id }
        as: task
      - if: task == null
        then:
          - fail: { status: 404, message: No such task }
      - if: task.done and maybe
        then:
          - fail: { status: 200, message: Already done }
      - update: Task
        id: id
        data: { done: 'yes', title: 42 }
  Create:
    steps:
      - create: Task
        data: { done: true }
      - list: Task
        order_by: [-titel]
        as: tasks
        then: []
"
    ));
}

#[test]
fn endpoint_mistakes() {
    insta::assert_snapshot!(errors(
        "features: [auth]\n",
        "
models:
  Note:
    owner: author
    fields:
      author: Account
      text: string
functions:
  Archive:
    params:
      noteId: uuid
    steps:
      - delete: Note
        id: noteId
endpoints:
  get /notes: list Note
  GET /api/notes: list Note
  POST /notes:
    create: Note
  DELETE /notes/:id/archive: run Archive
  GET /home: redirect home
  GET /notes/:id: { get: Note, update: Note }
  PUT /notes/:id: get Note
  GET /notes/search:
    list: Note
    query: { txt: string, author: int }
  GET /Notes/: list Note
resources:
  Note:
    only: [list, show]
"
    ));
}

#[test]
fn policy_and_view_mistakes() {
    insta::assert_snapshot!(errors(
        "features: [auth]\n",
        "
models:
  Page:
    fields:
      title: string
      public: bool
policies:
  PagePolicy:
    model: Page
    rules:
      - allow: [read, write]
        when: resource.public or user.role == 'admin'
      - allow: create
        when: resource.public
      - allow: update
        when: owner
resources:
  Page:
    policy: PagePolicy
views:
  PageList:
    root:
      type: tabel
  NewPage:
    root:
      type: form
      endpoint: POST /api/pages
      children:
        - { type: input, field: titel }
        - { type: text, field: title }
  SignIn:
    root:
      type: form
      children:
        - { type: email, field: email }
  Loose:
    root:
      type: container
      children:
        - { type: email, field: email }
"
    ));
}

#[test]
fn duplicate_definitions() {
    let compilation = compile_files(
        "",
        &[("a.yml", "models:\n  User:\n    fields: { name: string }\n"), ("b.yml", "models:\n  User:\n    fields: { email: string }\n")],
    );
    insta::assert_snapshot!(diagnostics(&compilation));
}
