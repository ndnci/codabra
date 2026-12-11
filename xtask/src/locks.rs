//! Regenerates the lock files of a pack: generates the conformance application with the pack,
//! runs the pack's `[[locks]]` commands in Docker and copies what they write back into its
//! templates.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use codabra_config::TargetSpec;
use codabra_engine::pack::LockFile;
use codabra_engine::{Pack, Request};

use crate::packs;

/// The application's name while locking, replaced by `{{ app.name | kebab }}` in templates.
const PLACEHOLDER: &str = "codabra-lock-app";

pub fn regenerate(root: &Path, name: &str) -> Result<()> {
    let dir = packs::workspace(root)?;
    let pack = Pack::find(dir.path(), name)?;
    if pack.manifest.locks.is_empty() {
        return Ok(());
    }
    println!("regenerating the lock files of {name}");
    packs::copy(&root.join("conformance/app"), dir.path())?;
    let compilation = codabra_compiler::compile_dir(dir.path(), &Pack::names(dir.path()))?;
    let mut application = compilation.application.context("the conformance application does not compile")?;
    application.name = PLACEHOLDER.into();
    let targets =
        vec![(name.to_owned(), TargetSpec { target: Some(name.to_owned()), output: Some("out".into()), ..TargetSpec::default() })];
    let plan =
        codabra_engine::generate(Request { root: dir.path(), application: &application, targets: &targets, only: &[], force: true })?;
    plan.apply(dir.path())?;
    let out = dir.path().join("out");
    for lock in &pack.manifest.locks {
        docker(&out, &lock.image, &lock.command)?;
        for file in &lock.files {
            copy_back(root, &pack, &out, file)?;
        }
    }
    Ok(())
}

/// Runs a shell command in a container, in `dir`, as the current user.
fn docker(dir: &Path, image: &str, command: &str) -> Result<()> {
    let mut docker = Command::new("docker");
    docker.args(["run", "--rm", "--env", "HOME=/tmp"]);
    if let (Some(user), Some(group)) = (id("-u"), id("-g")) {
        docker.args(["--user", &format!("{user}:{group}")]);
    }
    docker.arg("--volume").arg(format!("{}:/src", dir.display()));
    docker.args(["--workdir", "/src", "--entrypoint", "sh", image, "-c", command]);
    let status = docker.status().context("cannot run docker")?;
    if !status.success() {
        bail!("`{command}` failed in {image}");
    }
    Ok(())
}

fn id(flag: &str) -> Option<String> {
    let output = Command::new("id").arg(flag).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn copy_back(root: &Path, pack: &Pack, out: &Path, file: &LockFile) -> Result<()> {
    let generated = fs::read_to_string(out.join(&file.output)).with_context(|| format!("the lock command wrote no {}", file.output))?;
    let mut text = match &file.from {
        Some(from) => {
            let template = pack.templates.get(&file.template).with_context(|| format!("templates/{} is missing", file.template))?;
            let head = template
                .split_at(start(template, from).with_context(|| format!("templates/{} has no line starting with `{from}`", file.template))?)
                .0;
            let tail =
                &generated[start(&generated, from).with_context(|| format!("{} has no line starting with `{from}`", file.output))?..];
            format!("{head}{tail}")
        }
        None => generated,
    };
    if file.template.ends_with(".j2") {
        text = text.replace(PLACEHOLDER, "{{ app.name | kebab }}");
    }
    let target = root.join("targets").join(pack.name()).join("templates").join(&file.template);
    fs::write(&target, text).with_context(|| target.display().to_string())?;
    Ok(())
}

/// The offset of the first line that starts with `prefix`.
fn start(text: &str, prefix: &str) -> Option<usize> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with(prefix) {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}
