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
        "error: unknown type `money`\n  --> codabra.yml at models.Order.fields.total.type\n  = help: types: string, text, int, float, bool, uuid, date, datetime, json, password\n\n✖ 1 error\n"
    );

    let output = codabra(&["validate", "--format", "json"], dir.path());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["valid"], false);
    assert_eq!(report["diagnostics"][0]["path"], "models.Order.fields.total.type");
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
