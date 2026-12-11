//! Migrates a project in the old format and checks that the result compiles and that no old
//! file remains.

// Test helpers fail loudly.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use codabra_migrate::{Error, Migration, find_legacy_projects, plan};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy-blog")
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from).into_iter().map(Result::unwrap) {
        let target = to.join(entry.path().strip_prefix(from).unwrap());
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).unwrap();
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn files(root: &Path) -> Vec<String> {
    let mut files: Vec<String> = walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| codabra_config::portable(entry.path().strip_prefix(root).unwrap()))
        .collect();
    files.sort();
    files
}

fn render(migration: &Migration) -> String {
    let mut out = String::new();
    for (path, content) in &migration.writes {
        out.push_str(&format!("=== {}\n{content}\n", codabra_config::portable(path)));
    }
    out.push_str("=== removed\n");
    for path in &migration.removals {
        out.push_str(&format!("{}\n", codabra_config::portable(path)));
    }
    out.push_str("\n=== notes\n");
    for note in &migration.notes {
        out.push_str(&format!("- {note}\n"));
    }
    out
}

#[test]
fn migrates_a_legacy_project() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture(), dir.path());
    let before = files(dir.path());

    let migration = plan(dir.path()).unwrap();
    assert_eq!(files(dir.path()), before, "planning writes nothing");
    insta::assert_snapshot!(render(&migration));

    migration.apply().unwrap();
    insta::assert_snapshot!(files(dir.path()).join("\n"), @r"
    .vscode/settings.json
    apps/web/.gitkeep
    codabra.yml
    codabra/endpoints/Articles.yml
    codabra/endpoints/Users.yml
    codabra/events/UserEvents.yml
    codabra/functions/PublishArticle.yml
    codabra/functions/WelcomeUser.yml
    codabra/models/Article.yml
    codabra/models/User.yml
    codabra/policies/ArticleVoter.yml
    codabra/views/LoginPage.yml
    codabra/views/UserListPage.yml
    ");
    assert!(!dir.path().join("config").exists());
    assert!(!dir.path().join(".codabra").exists());

    let compilation = codabra_compiler::compile_dir(dir.path(), &["go", "nextjs", "node", "php", "symfony"].map(String::from)).unwrap();
    let diagnostics: Vec<String> = compilation.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(diagnostics, Vec::<String>::new());

    assert!(matches!(plan(dir.path()), Err(Error::AlreadyMigrated(_))));
}

/// A sign-in form in a project without authenticated routes: the auth feature is added and the
/// form signs in through it, so the migrated project compiles.
#[test]
fn migrates_a_sign_in_form() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy-sign-in"), dir.path());
    plan(dir.path()).unwrap().apply().unwrap();

    let project = fs::read_to_string(dir.path().join("codabra.yml")).unwrap();
    assert!(project.contains("features: [auth]"), "{project}");
    let view = fs::read_to_string(dir.path().join("codabra/views/LoginPage.yml")).unwrap();
    assert!(view.contains("endpoint: POST /api/auth/login"), "{view}");
    let compilation = codabra_compiler::compile_dir(dir.path(), &["nextjs"].map(String::from)).unwrap();
    let diagnostics: Vec<String> = compilation.diagnostics.iter().map(ToString::to_string).collect();
    assert_eq!(diagnostics, Vec::<String>::new());
}

#[test]
fn refuses_a_directory_without_a_project() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(plan(dir.path()), Err(Error::NotLegacy(_))));
    // A `config/` directory alone is not a Codabra project (Symfony, Rails and others have one).
    fs::create_dir_all(dir.path().join("config/routes")).unwrap();
    fs::write(dir.path().join("config/routes/app.json"), "{}").unwrap();
    assert!(matches!(plan(dir.path()), Err(Error::NotLegacy(_))));
}

#[test]
fn reports_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("codabra.json"), "{\"providers\": []}").unwrap();
    fs::create_dir_all(dir.path().join("config/models")).unwrap();
    fs::write(dir.path().join("config/models/User.json"), "{\"fields\": {}}").unwrap();
    let error = plan(dir.path()).unwrap_err().to_string();
    assert_eq!(error, "config/models/User.json: missing field `name`");
}

#[test]
fn finds_projects_below_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    for project in ["work/shop", "work/node_modules/pkg", "old/.cache/app", "done"] {
        fs::create_dir_all(dir.path().join(project)).unwrap();
        fs::write(dir.path().join(project).join("codabra.json"), "{}").unwrap();
    }
    fs::write(dir.path().join("done/codabra.yml"), "version: 1\n").unwrap();
    let found: Vec<PathBuf> =
        find_legacy_projects(dir.path()).into_iter().map(|path| path.strip_prefix(dir.path()).unwrap().to_path_buf()).collect();
    assert_eq!(found, [PathBuf::from("work/shop")]);
}
