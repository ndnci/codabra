//! Runs the `codabra` binary as a user would.

// Test helpers fail loudly.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn codabra(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codabra")).args(args).current_dir(dir).env("NO_COLOR", "1").output().unwrap()
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn validates_the_example() {
    let output = codabra(&["validate"], &repository().join("examples/blog/codabra"));
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "✔ blog is valid: 3 models, 15 endpoints, 2 functions, 2 policies, 1 event handler, 2 views\n");
}

#[test]
fn reports_problems_with_their_location() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("codabra.yml"), "version: 1\nname: shop\nmodels:\n  Order:\n    fields:\n      total: money\n").unwrap();
    let output = codabra(&["validate"], dir.path());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "error: unknown type `money`\n  --> codabra.yml:6:7 at models.Order.fields.total.type\n  = help: types: string, text, int, float, bool, uuid, date, datetime, json, password\n\n✖ 1 error\n"
    );

    let output = codabra(&["validate", "--format", "json"], dir.path());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], false);
    assert_eq!(report["diagnostics"][0]["path"], "models.Order.fields.total.type");
    assert_eq!(report["diagnostics"][0]["line"], 6, "found from the path");
}

#[test]
fn inspects_the_application() {
    let output = codabra(&["inspect", "--dir", "examples/blog"], &repository());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let application: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(application["name"], "blog");
    assert_eq!(application["ir_version"], 1);
}

#[test]
fn asks_to_migrate_an_old_project_outside_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("codabra.json"), "{\"providers\": []}").unwrap();
    let output = codabra(&["validate"], dir.path());
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("is a Codabra 0.2 project: run `codabra migrate`"), "{}", stderr(&output));
    assert!(dir.path().join("codabra.json").exists());
}

#[test]
fn migrates_an_old_project() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("codabra.json"), "{\"providers\": [{\"provider\": \"go\", \"database\": \"sqlite\"}]}").unwrap();
    fs::create_dir_all(dir.path().join("config/models")).unwrap();
    fs::write(
        dir.path().join("config/models/Task.json"),
        "{\"name\": \"Task\", \"fields\": {\"title\": \"string\", \"done\": \"boolean\"}}",
    )
    .unwrap();

    let output = codabra(&["migrate", "--dry-run"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(dir.path().join("codabra.json").exists());

    let output = codabra(&["migrate"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("+ codabra/models/Task.yml"), "{stdout}");
    assert!(stdout.contains("- config/models/Task.json"), "{stdout}");
    assert!(!dir.path().join("config").exists());
    assert_eq!(codabra(&["validate"], dir.path()).status.code(), Some(0));

    let output = codabra(&["migrate"], dir.path());
    assert!(stderr(&output).contains("nothing to migrate"));
}

#[test]
fn writes_the_schemas() {
    let dir = tempfile::tempdir().unwrap();
    let output = codabra(&["schema", "--out", "schemas"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let published = repository().join("apps/docs/public/schemas/spec.schema.json");
    assert_eq!(fs::read_to_string(dir.path().join("schemas/spec.schema.json")).unwrap(), fs::read_to_string(published).unwrap());
}

#[test]
fn creates_a_project_and_adds_targets() {
    let dir = tempfile::tempdir().unwrap();
    let output = codabra(&["create", "shop", "--target", "go", "--target", "node"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let root = dir.path().join("shop");
    assert_eq!(
        fs::read_to_string(root.join("codabra.yml")).unwrap(),
        "# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/codabra.schema.json\n\
         version: 1\nname: shop\nfeatures: [auth]\n\ntargets:\n  go:\n    port: 8080\n  node:\n    port: 3000\n"
    );
    assert!(root.join("apps/go/main.go").is_file());
    assert!(root.join("apps/node/package.json").is_file());

    let output = codabra(&["add-target", "nextjs", "--name", "web"], &root);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(fs::read_to_string(root.join("codabra.yml")).unwrap().ends_with("  web:\n    target: nextjs\n    port: 3001\n"));
    assert!(root.join("apps/web/package.json").is_file());

    let output = codabra(&["add-target", "php", "--port", "8080"], &root);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stderr(&output), "error: another target already uses port 8080\n");

    let output = codabra(&["add-target", "cobol"], &root);
    assert_eq!(output.status.code(), Some(2));
    assert!(!fs::read_to_string(root.join("codabra.yml")).unwrap().contains("cobol"));
}

#[test]
fn create_asks_for_a_target_outside_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let output = codabra(&["create", "shop"], dir.path());
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).starts_with("error: choose a target with --target (go, "), "{}", stderr(&output));
    assert!(!dir.path().join("shop/codabra.yml").exists());
}

#[test]
fn create_refuses_a_directory_in_use() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("notes.txt"), "mine").unwrap();
    let output = codabra(&["create", ".", "--target", "go"], dir.path());
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("is not empty"), "{}", stderr(&output));
}

#[test]
fn dev_needs_a_target_when_there_are_several() {
    let dir = tempfile::tempdir().unwrap();
    let output = codabra(&["create", ".", "--target", "go", "--target", "php", "--no-generate"], dir.path());
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let output = codabra(&["dev"], dir.path());
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stderr(&output), "error: the project has several targets: choose one with --target (go, php)\n");
}
