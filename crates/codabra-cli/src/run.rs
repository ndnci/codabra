//! `codabra dev`, `codabra build`, `codabra upgrade` and `codabra ui`: the commands that hand
//! over to other programs (the target's own tools, Docker, the installer, the desktop).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, bail};
use codabra_config::Project;
use codabra_engine::Target;
use codabra_engine::sync::Manifest;

use crate::report;

/// Where `codabra dev` remembers which targets it installed, relative to the project root.
const DEV_STATE: &str = ".codabra/dev.json";

/// The target a command works on: the one named, or the only one.
pub fn pick_target(root: &Path, project: &Project, name: Option<&str>) -> anyhow::Result<Target> {
    let targets = &project.settings.targets;
    let names = || targets.iter().map(|(target, _)| target.as_str()).collect::<Vec<_>>().join(", ");
    let (name, spec) = match name {
        Some(name) => targets
            .iter()
            .find(|(target, _)| target == name)
            .with_context(|| format!("there is no target `{name}` (targets: {})", names()))?,
        None if targets.len() == 1 => &targets[0],
        None => bail!("the project has several targets: choose one with --target ({})", names()),
    };
    Ok(Target::resolve(root, name, spec)?)
}

/// Installs the dependencies of a generated target when they changed, then starts its
/// development server and waits for it.
pub fn dev(root: &Path, target: &Target, reinstall: bool) -> anyhow::Result<ExitCode> {
    let dir = root.join(&target.output);
    let Some(dev) = target.command("dev")? else {
        bail!("the {} pack has no development server", target.pack.name());
    };
    if let Some(install) = target.command("install")? {
        let mut state = read_state(root);
        let stamp = install_stamp(root, &target.name)?;
        if reinstall || state.get(&target.name) != Some(&stamp) {
            report::info(format!("installing the dependencies of {}: {install}", target.name));
            let status = shell(&install, &dir, target.port)?;
            if !status.success() {
                return Ok(failed(&install, status));
            }
            state.insert(target.name.clone(), stamp);
            write_state(root, &state)?;
        }
    }
    report::info(format!("starting {} on http://localhost:{}: {dev}", target.name, target.port));
    let status = shell(&dev, &dir, target.port)?;
    Ok(if status.success() { ExitCode::SUCCESS } else { failed(&dev, status) })
}

/// Builds the Docker image of a generated target.
pub fn build(root: &Path, project: &Project, target: &Target, tag: Option<&str>) -> anyhow::Result<ExitCode> {
    let dir = root.join(&target.output);
    if !dir.join("Dockerfile").is_file() {
        bail!("the {} pack does not write a Dockerfile", target.pack.name());
    }
    let tag =
        tag.map_or_else(|| format!("{}-{}:latest", codabra_ir::naming::kebab_case(&project.settings.name), target.name), str::to_owned);
    report::info(format!("building {tag} from {}", target.output));
    let status = Command::new("docker")
        .args(["build", "--tag", &tag, "."])
        .current_dir(&dir)
        .status()
        .context("cannot run docker: is Docker installed and on the PATH?")?;
    if !status.success() {
        return Ok(failed("docker build", status));
    }
    report::info(format!("run it with: docker run --rm -p {port}:{port} {tag}", port = target.port));
    Ok(ExitCode::SUCCESS)
}

/// How this binary was installed, and so how it is replaced.
#[derive(Debug)]
pub enum Installation {
    /// Through npm: npm replaces it.
    Npm { global: bool },
    /// By the release installer, below this prefix (the directory above `bin/`).
    Release { prefix: PathBuf },
}

impl Installation {
    /// `cwd` tells a project's own npm installation (in `node_modules` of `cwd` or of a
    /// directory above it) from a global one.
    pub fn detect(cwd: &Path) -> anyhow::Result<Installation> {
        // The npm launcher names its package: the binary it downloaded may be in the user cache.
        let exe = match std::env::var_os("CODABRA_NPM_PACKAGE") {
            Some(package) => {
                let package = PathBuf::from(package);
                fs::canonicalize(&package).unwrap_or(package).join("bin").join("codabra")
            }
            None => std::env::current_exe().context("cannot find the codabra binary")?,
        };
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        if let Some(modules) = exe.ancestors().find(|dir| dir.file_name().is_some_and(|name| name == "node_modules")) {
            let cwd = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
            let global = modules.parent().is_none_or(|owner| !cwd.starts_with(owner));
            return Ok(Installation::Npm { global });
        }
        let prefix = exe.parent().and_then(Path::parent).context("cannot find where codabra is installed")?;
        Ok(Installation::Release { prefix: prefix.to_path_buf() })
    }
}

/// Replaces the binary with the latest release, or with `version`.
pub fn upgrade(installation: &Installation, version: Option<&str>) -> anyhow::Result<bool> {
    let package = format!("@ndnci/codabra@{}", version.unwrap_or("latest"));
    let prefix = match installation {
        Installation::Npm { global } => {
            let flag = if *global { "--global" } else { "--save-dev" };
            report::info(format!("codabra was installed with npm: run `npm install {flag} {package}`"));
            return Ok(false);
        }
        Installation::Release { prefix } => prefix,
    };
    let base = "https://github.com/ndnci/codabra/releases";
    let release = version
        .map_or_else(|| format!("{base}/latest/download"), |version| format!("{base}/download/v{}", version.trim_start_matches('v')));
    let status = if cfg!(windows) {
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &format!("irm {release}/install.ps1 | iex")]);
        command.env("CODABRA_PREFIX", prefix);
        if let Some(version) = version {
            command.env("CODABRA_VERSION", version);
        }
        command.status().context("cannot run PowerShell")?
    } else {
        // Downloaded first: `curl | sh` would run an empty script, and succeed, when the
        // download fails.
        let mut script = String::from(
            "script=$(mktemp) && trap 'rm -f \"$script\"' EXIT && curl -fsSL \"$CODABRA_INSTALLER\" -o \"$script\" && sh \"$script\" --prefix \"$CODABRA_PREFIX\"",
        );
        if version.is_some() {
            script.push_str(" --version \"$CODABRA_VERSION\"");
        }
        let mut command = Command::new("sh");
        command.args(["-c", &script]).env("CODABRA_PREFIX", prefix).env("CODABRA_INSTALLER", format!("{release}/install.sh"));
        if let Some(version) = version {
            command.env("CODABRA_VERSION", version);
        }
        command.status().context("cannot run sh")?
    };
    if !status.success() {
        bail!("the installer failed ({status})");
    }
    Ok(true)
}

/// Runs `command` through the system shell in `dir`, with `PORT` set, and waits for it.
fn shell(command: &str, dir: &Path, port: u16) -> anyhow::Result<std::process::ExitStatus> {
    let mut process = if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    } else {
        let mut process = Command::new("sh");
        process.args(["-c", command]);
        process
    };
    process.current_dir(dir).env("PORT", port.to_string()).status().with_context(|| format!("cannot run `{command}`"))
}

fn failed(command: &str, status: std::process::ExitStatus) -> ExitCode {
    if status.code() == Some(127) {
        let program = command.split_whitespace().next().unwrap_or(command);
        report::error(format!("`{program}` was not found: install it, or run the target with Docker (`codabra build`)"));
    } else {
        report::error(format!("`{command}` failed ({status})"));
    }
    ExitCode::from(u8::try_from(status.code().unwrap_or(1)).ok().filter(|code| *code != 0).unwrap_or(1))
}

/// A fingerprint of the generated files at the top of a target's output directory: the
/// dependency manifests and lock files live there, and change rarely.
fn install_stamp(root: &Path, target: &str) -> anyhow::Result<String> {
    let manifest = Manifest::read(root)?;
    let record = manifest.targets.get(target).with_context(|| format!("the target `{target}` was not generated"))?;
    let prefix = format!("{}/", record.output);
    let mut stamp = format!("{}:{}\n", record.pack, record.revision);
    for (path, hash) in &record.files {
        if path.strip_prefix(&prefix).is_some_and(|rest| !rest.contains('/')) {
            stamp.push_str(&format!("{path} {hash}\n"));
        }
    }
    Ok(codabra_engine::sync::hash(&stamp))
}

fn read_state(root: &Path) -> BTreeMap<String, String> {
    fs::read_to_string(root.join(DEV_STATE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_state(root: &Path, state: &BTreeMap<String, String>) -> anyhow::Result<()> {
    let path = root.join(DEV_STATE);
    fs::write(&path, serde_json::to_string_pretty(state)? + "\n").with_context(|| format!("cannot write {}", path.display()))
}

/// The desktop application: installed next to this binary, or on `PATH`.
fn desktop_program() -> Option<PathBuf> {
    let file = format!("codabra-desktop{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(&file))).filter(|path| path.is_file());
    beside.or_else(|| {
        std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(&file)).find(|path| path.is_file()))
    })
}

/// Starts the desktop application on the project `root`, or on its list of projects, and
/// returns without waiting for it.
pub fn desktop(root: Option<&Path>) -> anyhow::Result<ExitCode> {
    let Some(program) = desktop_program() else {
        let install = if cfg!(windows) {
            "$env:CODABRA_DESKTOP=1; irm https://github.com/ndnci/codabra/releases/latest/download/install.ps1 | iex"
        } else {
            "curl -fsSL https://github.com/ndnci/codabra/releases/latest/download/install.sh | sh -s -- --desktop"
        };
        bail!("the desktop application is not installed: install it with `{install}`");
    };
    let mut command = Command::new(&program);
    if let Some(root) = root {
        command.arg(root);
    }
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    command.spawn().with_context(|| format!("cannot start {}", program.display()))?;
    Ok(ExitCode::SUCCESS)
}
