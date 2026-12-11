//! The `codabra` command.

use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Parser, Subcommand, ValueEnum};
use codabra_cli::{report, run, scaffold};
use codabra_compiler::Compilation;

/// Describe an application once, in YAML, and generate it in the language you choose.
#[derive(Debug, Parser)]
#[command(name = "codabra", version, propagate_version = true)]
struct Cli {
    /// Project directory; defaults to the nearest directory with a codabra.yml.
    #[arg(long, global = true, value_name = "DIR")]
    dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Checks the project and reports every problem.
    Validate {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Generates the application of every target, or of the targets named with --target.
    Generate {
        /// A target to generate, by name (repeat the option for several).
        #[arg(long = "target", value_name = "NAME")]
        targets: Vec<String>,
        /// Overwrites generated files edited by hand and files Codabra did not write.
        #[arg(long)]
        force: bool,
        /// Shows what would change without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Starts a new project in DIR, then generates it.
    Create {
        /// Directory of the new project; it must not exist or be empty.
        #[arg(value_name = "DIR")]
        path: PathBuf,
        /// A target pack to generate (repeat the option for several); asked when not given.
        #[arg(long = "target", value_name = "PACK")]
        targets: Vec<String>,
        /// Writes the project without generating it.
        #[arg(long)]
        no_generate: bool,
    },
    /// Adds a target to codabra.yml, then generates it.
    AddTarget {
        /// The target pack (`codabra targets` lists them).
        #[arg(value_name = "PACK")]
        pack: String,
        /// Name of the target; defaults to the pack.
        #[arg(long)]
        name: Option<String>,
        /// Output directory, relative to the project; defaults to apps/<name>.
        #[arg(long, value_name = "DIR")]
        output: Option<String>,
        /// Port of the development server; defaults to the pack's, or the next free one.
        #[arg(long)]
        port: Option<u16>,
        /// Adds the target without generating it.
        #[arg(long)]
        no_generate: bool,
    },
    /// Generates a target, installs its dependencies when they changed, and starts it.
    Dev {
        /// The target to start; required when the project has several.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,
        /// Installs the dependencies even when they did not change.
        #[arg(long)]
        install: bool,
    },
    /// Generates a target and builds its Docker image.
    Build {
        /// The target to build; required when the project has several.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,
        /// Image tag; defaults to <app>-<target>:latest.
        #[arg(long)]
        tag: Option<String>,
    },
    /// Installs the latest Codabra, or VERSION, then regenerates the project.
    Upgrade {
        /// The version to install, such as 0.3.1; defaults to the latest.
        #[arg(value_name = "VERSION")]
        release: Option<String>,
    },
    /// Opens the project in the desktop application, or its list of projects outside one.
    Ui,
    /// Lists the target packs: the built-in ones and the project's own.
    Targets {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Prints the compiled application model, as JSON.
    Inspect,
    /// Converts a Codabra 0.2 project (codabra.json and config/) to the current format.
    Migrate {
        /// Shows what would change without writing anything.
        #[arg(long)]
        dry_run: bool,
        /// Migrates every Codabra 0.2 project below this directory.
        #[arg(long, value_name = "DIR")]
        all: Option<PathBuf>,
    },
    /// Writes the JSON Schemas of codabra.yml and of the specification files.
    Schema {
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Text,
    Json,
}

/// The project has errors.
const INVALID: u8 = 1;
/// The command could not run (bad arguments, missing project, unreadable files).
const FAILURE: u8 = 2;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(error) => {
            report::error(format!("{error:#}"));
            ExitCode::from(FAILURE)
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.command {
        Command::Validate { format } => {
            let (_, compilation) = compile(cli.dir.as_deref())?;
            if format == Format::Json {
                let output = serde_json::json!({ "valid": !compilation.has_errors(), "diagnostics": compilation.diagnostics });
                println!("{}", serde_json::to_string_pretty(&output)?);
            } else {
                report::diagnostics(&compilation.diagnostics);
                match &compilation.application {
                    Some(application) => report::success(application, &compilation.diagnostics),
                    None => report::failure(&compilation.diagnostics),
                }
            }
            Ok(exit(&compilation))
        }
        Command::Generate { targets, force, dry_run } => {
            Ok(generate(cli.dir.as_deref(), &targets, force, dry_run)?.err().unwrap_or(ExitCode::SUCCESS))
        }
        Command::Create { path, targets, no_generate } => {
            let base = start_dir(cli.dir.as_deref())?;
            let dir = base.join(&path);
            let targets = scaffold::create(&dir, &targets)?;
            report::info(format!(
                "created {} with the target{} {}",
                path.display(),
                if targets.len() > 1 { "s" } else { "" },
                targets.join(", ")
            ));
            if no_generate {
                return Ok(ExitCode::SUCCESS);
            }
            if let Err(code) = generate(Some(&dir), &[], false, false)? {
                return Ok(code);
            }
            report::info(format!(
                "next: cd {} && codabra dev{}",
                path.display(),
                if targets.len() > 1 { format!(" --target {}", targets[0]) } else { String::new() }
            ));
            Ok(ExitCode::SUCCESS)
        }
        Command::AddTarget { pack, name, output, port, no_generate } => {
            let start = start_dir(cli.dir.as_deref())?;
            let root = codabra_config::find_root(&start)
                .with_context(|| format!("no codabra.yml in {} or its parent directories", start.display()))?;
            let new = scaffold::NewTarget { pack: &pack, name: name.as_deref(), output: output.as_deref(), port };
            let name = scaffold::add_target(&root, &new)?;
            report::info(format!("added the target {name} ({pack})"));
            if no_generate {
                return Ok(ExitCode::SUCCESS);
            }
            Ok(generate(Some(&root), &[name], false, false)?.err().unwrap_or(ExitCode::SUCCESS))
        }
        Command::Dev { target, install } => {
            let start = start_dir(cli.dir.as_deref())?;
            let (root, project) = match project_of(&start)? {
                Some(found) => found,
                None => bail!("no codabra.yml in {} or its parent directories", start.display()),
            };
            let target = run::pick_target(&root, &project, target.as_deref())?;
            if let Err(code) = generate(Some(&root), std::slice::from_ref(&target.name), false, false)? {
                return Ok(code);
            }
            run::dev(&root, &target, install)
        }
        Command::Build { target, tag } => {
            let start = start_dir(cli.dir.as_deref())?;
            let (root, project) = match project_of(&start)? {
                Some(found) => found,
                None => bail!("no codabra.yml in {} or its parent directories", start.display()),
            };
            let target = run::pick_target(&root, &project, target.as_deref())?;
            if let Err(code) = generate(Some(&root), std::slice::from_ref(&target.name), false, false)? {
                return Ok(code);
            }
            run::build(&root, &project, &target, tag.as_deref())
        }
        Command::Upgrade { release } => {
            let start = start_dir(cli.dir.as_deref())?;
            let root = codabra_config::find_root(&start);
            let installation = run::Installation::detect(&start)?;
            if !run::upgrade(&installation, release.as_deref())? {
                return Ok(ExitCode::SUCCESS);
            }
            let Some(root) = root else {
                return Ok(ExitCode::SUCCESS);
            };
            // The new binary carries the new packs: it regenerates the project.
            report::info(format!("regenerating {}", root.display()));
            let exe = std::env::current_exe().context("cannot find the codabra binary")?;
            let status =
                std::process::Command::new(exe).arg("--dir").arg(&root).arg("generate").status().context("cannot run the new codabra")?;
            Ok(if status.success() { ExitCode::SUCCESS } else { ExitCode::from(FAILURE) })
        }
        Command::Ui => {
            let start = start_dir(cli.dir.as_deref())?;
            run::desktop(codabra_config::find_root(&start).as_deref())
        }
        Command::Targets { format } => {
            let start = start_dir(cli.dir.as_deref())?;
            let root = codabra_config::find_root(&start).unwrap_or(start);
            let mut packs = Vec::new();
            for name in codabra_engine::Pack::names(&root) {
                packs.push(codabra_engine::Pack::find(&root, &name)?);
            }
            if format == Format::Json {
                let manifests: Vec<_> = packs.iter().map(|pack| &pack.manifest).collect();
                println!("{}", serde_json::to_string_pretty(&manifests)?);
            } else {
                packs.iter().for_each(report::pack);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Inspect => {
            let (_, compilation) = compile(cli.dir.as_deref())?;
            report::diagnostics(&compilation.diagnostics);
            match &compilation.application {
                Some(application) => println!("{}", serde_json::to_string_pretty(application)?),
                None => report::failure(&compilation.diagnostics),
            }
            Ok(exit(&compilation))
        }
        Command::Migrate { dry_run, all: Some(dir) } => migrate_all(&dir, dry_run),
        Command::Migrate { dry_run, all: None } => {
            let start = start_dir(cli.dir.as_deref())?;
            let root = start
                .ancestors()
                .find(|dir| codabra_migrate::is_legacy(dir) || codabra_config::project_file(dir).is_some())
                .unwrap_or(&start);
            if codabra_config::project_file(root).is_some() {
                report::info(format!("{} already uses the current format: nothing to migrate", root.display()));
                return Ok(ExitCode::SUCCESS);
            }
            migrate(root, dry_run)
        }
        Command::Schema { out } => {
            fs::create_dir_all(&out).with_context(|| format!("cannot create {}", out.display()))?;
            for (name, content) in codabra_config::schema::files() {
                let path = out.join(name);
                fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))?;
                println!("{}", path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn exit(compilation: &Compilation) -> ExitCode {
    if compilation.has_errors() { ExitCode::from(INVALID) } else { ExitCode::SUCCESS }
}

fn start_dir(dir: Option<&Path>) -> anyhow::Result<PathBuf> {
    let start = match dir {
        Some(dir) => dir.to_path_buf(),
        None => std::env::current_dir().context("cannot read the current directory")?,
    };
    if !start.is_dir() {
        bail!("{} is not a directory", start.display());
    }
    std::path::absolute(&start).with_context(|| format!("cannot read {}", start.display()))
}

/// Compiles the project, migrating it first when it uses the old format and a person is at the
/// terminal to read what changed.
fn compile(dir: Option<&Path>) -> anyhow::Result<(PathBuf, Compilation)> {
    let start = start_dir(dir)?;
    let root = match codabra_config::find_root(&start) {
        Some(root) => root,
        None => {
            let Some(legacy) = start.ancestors().find(|dir| codabra_migrate::is_legacy(dir)) else {
                bail!("no codabra.yml in {} or its parent directories", start.display());
            };
            if !(std::io::stdin().is_terminal() && std::io::stderr().is_terminal()) {
                bail!("{} is a Codabra 0.2 project: run `codabra migrate` to convert it to the current format", legacy.display());
            }
            report::info(format!("{} uses the format of Codabra 0.2: migrating it first", legacy.display()));
            let migration = codabra_migrate::plan(legacy)?;
            migration.apply()?;
            report::migration(&migration, true);
            legacy.to_path_buf()
        }
    };
    let compilation = codabra_compiler::compile_dir(&root, &codabra_engine::Pack::names(&root))?;
    Ok((root, compilation))
}

/// The project around `start`, if there is one.
fn project_of(start: &Path) -> anyhow::Result<Option<(PathBuf, codabra_config::Project)>> {
    let Some(root) = codabra_config::find_root(start) else {
        return Ok(None);
    };
    let project = codabra_config::load(&root)?;
    Ok(Some((root, project)))
}

/// Generates the project; `Err` carries the exit code when it could not.
fn generate(dir: Option<&Path>, only: &[String], force: bool, dry_run: bool) -> anyhow::Result<Result<(), ExitCode>> {
    let (root, compilation) = compile(dir)?;
    report::diagnostics(&compilation.diagnostics);
    let Some(application) = &compilation.application else {
        report::failure(&compilation.diagnostics);
        return Ok(Err(ExitCode::from(INVALID)));
    };
    let project = codabra_config::load(&root)?;
    let targets = &project.settings.targets;
    if targets.is_empty() {
        bail!("{} declares no target: add one under `targets:`", codabra_config::portable(&project.file));
    }
    for name in only {
        if !targets.iter().any(|(target, _)| target == name) {
            let names: Vec<&str> = targets.iter().map(|(target, _)| target.as_str()).collect();
            bail!("there is no target `{name}` (targets: {})", names.join(", "));
        }
    }
    let plan = codabra_engine::generate(codabra_engine::Request { root: &root, application, targets, only, force })?;
    if !plan.conflicts.is_empty() {
        report::conflicts(&plan.conflicts);
        return Ok(Err(ExitCode::from(FAILURE)));
    }
    report::plan(&plan, dry_run);
    if dry_run {
        report::info("dry run: nothing was written");
    } else {
        plan.apply(&root)?;
    }
    Ok(Ok(()))
}

fn migrate(root: &Path, dry_run: bool) -> anyhow::Result<ExitCode> {
    let migration = codabra_migrate::plan(root)?;
    if dry_run {
        report::migration(&migration, false);
        report::info("dry run: nothing was written");
        return Ok(ExitCode::SUCCESS);
    }
    migration.apply()?;
    report::migration(&migration, true);
    let compilation = codabra_compiler::compile_dir(root, &codabra_engine::Pack::names(root))?;
    report::diagnostics(&compilation.diagnostics);
    if compilation.has_errors() {
        report::error(format!("the migrated project has {}: fix them before generating", report::counts(&compilation.diagnostics)));
    }
    Ok(exit(&compilation))
}

fn migrate_all(dir: &Path, dry_run: bool) -> anyhow::Result<ExitCode> {
    let projects = codabra_migrate::find_legacy_projects(dir);
    if projects.is_empty() {
        report::info(format!("no Codabra 0.2 project below {}", dir.display()));
        return Ok(ExitCode::SUCCESS);
    }
    let mut worst = ExitCode::SUCCESS;
    for project in projects {
        match migrate(&project, dry_run) {
            Ok(code) if code != ExitCode::SUCCESS => worst = code,
            Ok(_) => {}
            Err(error) => {
                report::error(format!("{}: {error:#}", project.display()));
                worst = ExitCode::from(FAILURE);
            }
        }
        println!();
    }
    Ok(worst)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_command_line_is_well_formed() {
        <super::Cli as clap::CommandFactory>::command().debug_assert();
    }
}
