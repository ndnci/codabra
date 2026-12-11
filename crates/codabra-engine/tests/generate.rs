//! Generates whole projects on disk: what the built-in packs render, and how regenerating keeps
//! the files in step with the specification (no dead file, no lost edit).

// cspell:ignore strnig

// Test helpers fail loudly.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use codabra_engine::{ChangeKind, ConflictReason, EngineError, Plan, Request};

const SETTINGS: &str = "version: 1\nname: shop\nfeatures: [auth]\ntargets:\n  api:\n    target: go\n    output: out\n";

const CATALOG: &str = "
models:
  Product:
    fields:
      name: string
      price: float
  Order:
    fields:
      product: Product
      quantity: int
";

/// Writes `codabra.yml` and the spec documents of a project.
fn write_project(root: &Path, settings: &str, files: &[(&str, &str)]) {
    fs::write(root.join("codabra.yml"), settings).unwrap();
    let specs = root.join("codabra");
    if specs.exists() {
        fs::remove_dir_all(&specs).unwrap();
    }
    for (name, text) in files {
        let path = specs.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// Compiles the project at `root` and plans its generation.
fn plan(root: &Path, force: bool) -> Result<Plan, EngineError> {
    let compilation = codabra_compiler::compile_dir(root, &codabra_engine::Pack::names(root)).unwrap();
    let diagnostics: Vec<String> = compilation.diagnostics.iter().map(ToString::to_string).collect();
    let application = compilation.application.unwrap_or_else(|| panic!("{}", diagnostics.join("\n")));
    let project = codabra_config::load(root).unwrap();
    codabra_engine::generate(Request { root, application: &application, targets: &project.settings.targets, only: &[], force })
}

fn generate(root: &Path) -> Plan {
    let plan = plan(root, false).unwrap();
    assert!(plan.conflicts.is_empty(), "unexpected conflicts: {:?}", plan.conflicts);
    plan.apply(root).unwrap();
    plan
}

fn paths(plan: &Plan, kind: ChangeKind) -> Vec<&str> {
    plan.changes.iter().filter(|change| change.kind == kind).map(|change| change.path.as_str()).collect()
}

#[test]
fn the_blog_example_renders_with_the_go_pack() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blog");
    let compilation = codabra_compiler::compile_dir(&root, &codabra_engine::Pack::names(&root)).unwrap();
    let application = compilation.application.unwrap();
    let project = codabra_config::load(&root).unwrap();
    let (name, spec) = &project.settings.targets[0];
    let output = codabra_engine::render_target(&root, &application, name, spec).unwrap();
    assert_eq!(output.pack, "go");
    let files: Vec<&str> = output.files.iter().map(|file| file.path.as_str()).collect();
    insta::assert_json_snapshot!(files);
    let post = output.files.iter().find(|file| file.path.ends_with("internal/app/post.go")).unwrap();
    assert!(post.content.contains("type Post struct"));
    for file in &output.files {
        assert!(file.content.ends_with('\n') && !file.content.ends_with("\n\n"), "{} does not end with one newline", file.path);
        assert!(!file.content.lines().any(|line| line.ends_with([' ', '\t'])), "{} has trailing whitespace", file.path);
    }
}

#[test]
fn generating_twice_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    let first = generate(dir.path());
    assert!(paths(&first, ChangeKind::Create).contains(&"out/internal/app/product.go"));
    assert!(dir.path().join(".codabra/manifest.json").is_file());

    let second = generate(dir.path());
    assert_eq!(second.count(ChangeKind::Unchanged), second.changes.len());
}

#[test]
fn a_removed_model_loses_its_files() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    generate(dir.path());
    assert!(dir.path().join("out/internal/app/order.go").is_file());

    let product_only = "
models:
  Product:
    fields:
      name: string
";
    write_project(dir.path(), SETTINGS, &[("catalog.yml", product_only)]);
    let plan = generate(dir.path());
    assert_eq!(paths(&plan, ChangeKind::Delete), ["out/internal/app/order.go"]);
    assert!(!dir.path().join("out/internal/app/order.go").exists());
    assert!(plan.kept.is_empty());
}

#[test]
fn a_removed_target_loses_its_directory_and_the_manifest() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    generate(dir.path());

    write_project(dir.path(), "version: 1\nname: shop\nfeatures: [auth]\ntargets: {}\n", &[("catalog.yml", CATALOG)]);
    let plan = generate(dir.path());
    assert_eq!(plan.count(ChangeKind::Delete), plan.changes.len());
    assert!(!dir.path().join("out").exists());
    assert!(!dir.path().join(".codabra").exists());
}

#[test]
fn an_edited_file_is_a_conflict_until_forced() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    generate(dir.path());
    let main = dir.path().join("out/main.go");
    fs::write(&main, "package main\n").unwrap();

    let plan = plan(dir.path(), false).unwrap();
    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(plan.conflicts[0].path, "out/main.go");
    assert_eq!(plan.conflicts[0].reason, ConflictReason::Edited);

    let forced = plan_forced(dir.path());
    assert_eq!(paths(&forced, ChangeKind::Update), ["out/main.go"]);
    forced.apply(dir.path()).unwrap();
    assert_ne!(fs::read_to_string(&main).unwrap(), "package main\n");
}

fn plan_forced(root: &Path) -> Plan {
    let plan = plan(root, true).unwrap();
    assert!(plan.conflicts.is_empty());
    plan
}

#[test]
fn a_file_codabra_did_not_write_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    fs::create_dir_all(dir.path().join("out")).unwrap();
    fs::write(dir.path().join("out/main.go"), "// mine\n").unwrap();

    let plan = plan(dir.path(), false).unwrap();
    assert_eq!(plan.conflicts.len(), 1);
    assert_eq!(plan.conflicts[0].reason, ConflictReason::NotGenerated);
}

#[test]
fn an_edited_file_that_is_no_longer_generated_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), SETTINGS, &[("catalog.yml", CATALOG)]);
    generate(dir.path());
    let order = dir.path().join("out/internal/app/order.go");
    fs::write(&order, "package app\n\n// kept\n").unwrap();

    write_project(dir.path(), SETTINGS, &[("catalog.yml", "models:\n  Product:\n    fields:\n      name: string\n")]);
    let plan = generate(dir.path());
    assert_eq!(plan.kept, ["out/internal/app/order.go"]);
    assert!(order.is_file());

    // Out of the manifest: the next generation leaves it alone and does not mention it.
    let next = generate(dir.path());
    assert!(next.kept.is_empty());
    assert!(order.is_file());
}

#[test]
fn a_feature_the_pack_lacks_stops_the_generation() {
    let dir = tempfile::tempdir().unwrap();
    let spec = "
models:
  Tag:
    fields:
      name: string
  Article:
    fields:
      meta: json
";
    write_project(dir.path(), SETTINGS, &[("spec.yml", spec)]);
    let error = plan(dir.path(), false).unwrap_err();
    let EngineError::Unsupported { target, pack, items } = &error else { panic!("unexpected error: {error}") };
    assert_eq!((target.as_str(), pack.as_str()), ("api", "go"));
    assert!(!items.is_empty());
    insta::assert_snapshot!(error.to_string());
}

#[test]
fn an_unknown_pack_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    write_project(dir.path(), "version: 1\nname: shop\ntargets:\n  api:\n    target: cobol\n", &[("catalog.yml", CATALOG)]);
    let compilation = codabra_compiler::compile_dir(dir.path(), &codabra_engine::Pack::names(dir.path())).unwrap();
    assert!(compilation.application.is_none());
    assert!(compilation.diagnostics[0].message.contains("unknown target pack `cobol`"), "{:?}", compilation.diagnostics);

    let project = codabra_config::load(dir.path()).unwrap();
    let application = codabra_compiler::compile(&project, &["cobol".to_owned()]).application.unwrap();
    let (name, spec) = &project.settings.targets[0];
    let error = codabra_engine::render_target(dir.path(), &application, name, spec).unwrap_err();
    assert!(matches!(error, EngineError::UnknownPack { ref name, .. } if name == "cobol"), "{error}");
}

#[test]
fn a_project_pack_replaces_a_builtin_one() {
    let dir = tempfile::tempdir().unwrap();
    let settings = "version: 1\nname: shop\ntargets:\n  api:\n    target: go\n    output: out\n";
    write_project(dir.path(), settings, &[("catalog.yml", CATALOG)]);
    let pack = dir.path().join(".codabra/targets/go");
    fs::create_dir_all(pack.join("templates")).unwrap();
    fs::write(
        pack.join("target.toml"),
        r#"
[pack]
name = "go"
title = "Go (local)"
description = "One file per model"
revision = 1
ir_version = 1
default_port = 8080
databases = ["sqlite"]

[capabilities]
types = ["string", "int", "float", "uuid"]
relations = ["belongs_to"]
actions = ["list", "get", "create", "update", "delete"]

[[files]]
source = "model.txt.j2"
path = "{{ model.name | kebab }}.txt"
each = "models"
"#,
    )
    .unwrap();
    fs::write(pack.join("templates/model.txt.j2"), "{{ model.name }}: {{ model.fields | map(attribute='name') | join(', ') }}\n").unwrap();

    let plan = generate(dir.path());
    let mut created = paths(&plan, ChangeKind::Create);
    created.sort_unstable();
    assert!(created.contains(&"out/product.txt"), "{created:?}");
    assert_eq!(fs::read_to_string(dir.path().join("out/order.txt")).unwrap().trim_end(), "Order: id, product, quantity");
}

#[test]
fn a_project_pack_extends_a_builtin_one() {
    let dir = tempfile::tempdir().unwrap();
    let settings = "version: 1\nname: shop\ntargets:\n  api:\n    target: routes\n    output: out\n";
    let endpoints = "
functions:
  CountOrders:
    params:
      product: uuid
    returns: int
    steps:
      - list: Order
        where: { product: product }
        as: orders
      - return: len(orders)
endpoints:
  GET /api/products/:product/order-count: run CountOrders
resources:
  Product: {}
";
    write_project(dir.path(), settings, &[("catalog.yml", CATALOG), ("endpoints.yml", endpoints)]);
    let pack = dir.path().join(".codabra/targets/routes");
    fs::create_dir_all(pack.join("templates")).unwrap();
    // The go pack's manifest and templates, with this pack's files and one new template.
    fs::write(
        pack.join("target.toml"),
        r#"
[pack]
name = "routes"
extends = "go"
title = "Routes"
description = "The go pack's go.mod and a list of routes"

[versions]
go = "1.0"

[[files]]
source = "go.mod.j2"
path = "go.mod"

[[files]]
source = "route.txt.j2"
path = "routes{% for segment in route.segments %}/{{ segment.param or segment.literal }}{% endfor %}.txt"
each = "routes"
"#,
    )
    .unwrap();
    fs::write(
        pack.join("templates/route.txt.j2"),
        "{% for e in app.endpoints if e.name in route.endpoints %}{{ e.method }} {{ e.path }}:{% for s in e.segments if s.param %} {{ s.param }}={{ s.slot }}{% endfor %}{{ \"\\n\" }}{% endfor %}",
    )
    .unwrap();

    generate(dir.path());
    let go_mod = fs::read_to_string(dir.path().join("out/go.mod")).unwrap();
    assert!(go_mod.contains("\ngo 1.0\n"), "{go_mod}");
    // `:product` after /api/products takes the slot `id` of GET /api/products/:id.
    let count = fs::read_to_string(dir.path().join("out/routes/api/products/id/order-count.txt")).unwrap();
    assert_eq!(count, "GET /api/products/:product/order-count: product=id\n");
    let item = fs::read_to_string(dir.path().join("out/routes/api/products/id.txt")).unwrap();
    assert!(item.starts_with("GET /api/products/:id: id=id\n"), "{item}");
}

#[test]
fn a_pack_that_extends_itself_in_a_loop_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let settings = "version: 1\nname: shop\ntargets:\n  api:\n    target: a\n    output: out\n";
    write_project(dir.path(), settings, &[("catalog.yml", CATALOG)]);
    for (name, base) in [("a", "b"), ("b", "a")] {
        let pack = dir.path().join(".codabra/targets").join(name);
        fs::create_dir_all(&pack).unwrap();
        fs::write(pack.join("target.toml"), format!("[pack]\nname = \"{name}\"\nextends = \"{base}\"\n")).unwrap();
    }
    let error = plan(dir.path(), false).unwrap_err();
    assert!(error.to_string().contains("pack.extends"), "{error}");
}

#[test]
fn a_pack_with_an_unknown_capability_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let settings = "version: 1\nname: shop\ntargets:\n  api:\n    target: typo\n    output: out\n";
    write_project(dir.path(), settings, &[("catalog.yml", CATALOG)]);
    let pack = dir.path().join(".codabra/targets/typo");
    fs::create_dir_all(&pack).unwrap();
    fs::write(
        pack.join("target.toml"),
        "files = []\n\n[pack]\nname = \"typo\"\ntitle = \"Typo\"\ndescription = \"\"\nrevision = 1\nir_version = 1\ndefault_port = 8080\ndatabases = [\"sqlite\"]\n\n[capabilities]\ntypes = [\"string\", \"strnig\"]\n",
    )
    .unwrap();
    let error = plan(dir.path(), false).unwrap_err();
    assert!(error.to_string().contains("capabilities.types: unknown `strnig`"), "{error}");
}
