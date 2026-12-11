//! `codabra create` and `codabra add-target`: the files a person would otherwise write by hand.

use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use anyhow::{Context, bail};
use codabra_engine::{Pack, Target};

const PROJECT_SCHEMA: &str = "# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/codabra.schema.json";

/// The specification a new project starts from: one model, its access rules and its endpoints.
const STARTER: &str = r#"# yaml-language-server: $schema=https://ndnci.github.io/codabra/schemas/spec.schema.json
enums:
  Priority: [low, normal, high]

models:
  Task:
    owner: author
    timestamps: true
    fields:
      author: Account
      title:
        type: string
        rules: [not_blank, { max_length: 200 }]
      priority:
        type: Priority
        default: normal
      done:
        type: bool
        default: false

policies:
  TaskPolicy:
    model: Task
    rules:
      - allow: create
        when: user != null
      - allow: [read, update, delete]
        when: owner

resources:
  Task:
    auth: true
    policy: TaskPolicy
    filters: [priority, done]
"#;

/// Files of the project that are not meant for version control.
const GITIGNORE: &str = "# Local state of `codabra dev`.\n/.codabra/dev.json\n";

/// Writes a new project in `dir`: `codabra.yml`, a starter specification and a `.gitignore`.
/// Returns the targets it declares.
pub fn create(dir: &Path, packs: &[String]) -> anyhow::Result<Vec<String>> {
    create_with(dir, packs, &[])
}

/// [`create`], with built-in features besides `auth` (which the starter specification needs).
pub fn create_with(dir: &Path, packs: &[String], features: &[String]) -> anyhow::Result<Vec<String>> {
    let mut enabled = vec!["auth".to_owned()];
    for feature in features {
        if !codabra_config::KNOWN_FEATURES.contains(&feature.as_str()) {
            bail!("there is no feature `{feature}` (features: {})", codabra_config::KNOWN_FEATURES.join(", "));
        }
        if !enabled.contains(feature) {
            enabled.push(feature.clone());
        }
    }
    if dir.exists() && fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))?.next().is_some() {
        bail!("{} is not empty: choose a new directory", dir.display());
    }
    let packs = if packs.is_empty() { ask_packs(dir)? } else { packs.to_vec() };
    let mut seen = Vec::new();
    for pack in &packs {
        Pack::find(dir, pack)?;
        if seen.contains(pack) {
            bail!("the target `{pack}` is given twice");
        }
        seen.push(pack.clone());
    }

    let name = dir.file_name().map(|name| codabra_ir::naming::kebab_case(&name.to_string_lossy())).unwrap_or_default();
    let name = if name.is_empty() { "app".to_owned() } else { name };
    let mut text = format!("{PROJECT_SCHEMA}\nversion: 1\nname: {name}\nfeatures: [{}]\n\ntargets:\n", enabled.join(", "));
    let mut ports = Vec::new();
    for pack in &packs {
        let port = free_port(Pack::find(dir, pack)?.manifest.pack.default_port, &ports);
        ports.push(port);
        text.push_str(&format!("  {pack}:\n    port: {port}\n"));
    }

    fs::create_dir_all(dir.join(codabra_config::DEFAULT_INCLUDE)).with_context(|| format!("cannot create {}", dir.display()))?;
    for (path, content) in [("codabra.yml", text.as_str()), ("codabra/tasks.yml", STARTER), (".gitignore", GITIGNORE)] {
        let path = dir.join(path);
        fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(packs)
}

/// Asks which targets to generate, when a person is at the terminal.
fn ask_packs(dir: &Path) -> anyhow::Result<Vec<String>> {
    let names = Pack::names(dir);
    if !(std::io::stdin().is_terminal() && std::io::stderr().is_terminal()) {
        bail!("choose a target with --target ({})", names.join(", "));
    }
    let mut stderr = std::io::stderr();
    writeln!(stderr, "Targets:")?;
    for name in &names {
        let pack = Pack::find(dir, name)?;
        writeln!(stderr, "  {name:<10} {}", pack.manifest.pack.description)?;
    }
    loop {
        write!(stderr, "Which targets? Separate several with commas [{}]: ", names[0])?;
        stderr.flush()?;
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line)? == 0 {
            bail!("no target chosen");
        }
        let chosen: Vec<String> = line.split([',', ' ']).map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
        if chosen.is_empty() {
            return Ok(vec![names[0].clone()]);
        }
        match chosen.iter().find(|name| !names.contains(name)) {
            Some(unknown) => writeln!(stderr, "There is no target `{unknown}`.")?,
            None => return Ok(chosen),
        }
    }
}

/// `port`, or the next one that no other target uses.
fn free_port(port: u16, used: &[u16]) -> u16 {
    (port..=u16::MAX).find(|port| !used.contains(port)).unwrap_or(port)
}

/// What `add-target` adds.
#[derive(Debug)]
pub struct NewTarget<'a> {
    pub pack: &'a str,
    pub name: Option<&'a str>,
    pub output: Option<&'a str>,
    pub port: Option<u16>,
}

/// Adds a target to the project's `codabra.yml`, keeping the rest of the file as it is.
/// Returns the target's name.
pub fn add_target(root: &Path, new: &NewTarget<'_>) -> anyhow::Result<String> {
    let project = codabra_config::load(root)?;
    let pack = Pack::find(root, new.pack)?;
    let name = new.name.unwrap_or(new.pack).to_owned();
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || name.is_empty() {
        bail!("`{name}` cannot name a target: use letters, digits, `-` and `_`");
    }
    if project.settings.targets.iter().any(|(target, _)| *target == name) {
        bail!("the project already has a target `{name}`: choose another name with --name");
    }
    let mut used = Vec::new();
    for (target, spec) in &project.settings.targets {
        used.push(Target::resolve(root, target, spec)?.port);
    }
    let port = match new.port {
        Some(port) if used.contains(&port) => bail!("another target already uses port {port}"),
        Some(port) => port,
        None => free_port(pack.manifest.pack.default_port, &used),
    };

    let mut lines = vec![format!("{name}:")];
    if name != new.pack {
        lines.push(format!("  target: {}", new.pack));
    }
    if let Some(output) = new.output {
        lines.push(format!("  output: {output}"));
    }
    lines.push(format!("  port: {port}"));

    let path = root.join(&project.file);
    let original = fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let updated = insert_target(&original, &lines).with_context(|| codabra_config::portable(&project.file))?;
    fs::write(&path, &updated).with_context(|| format!("cannot write {}", path.display()))?;
    if let Err(error) = codabra_config::load(root) {
        fs::write(&path, &original).with_context(|| format!("cannot restore {}", path.display()))?;
        return Err(anyhow::Error::new(error).context(format!("cannot add the target to {}", codabra_config::portable(&project.file))));
    }
    Ok(name)
}

/// Inserts `lines`, an entry of the `targets` map written at indentation zero, at the end of the
/// file's `targets:` block, with the block's own indentation.
fn insert_target(text: &str, lines: &[String]) -> anyhow::Result<String> {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut rows: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = rows.iter().position(|row| row.starts_with("targets:"));
    let Some(header) = header else {
        while rows.last().is_some_and(|row| row.trim().is_empty()) {
            rows.pop();
        }
        rows.push(String::new());
        rows.push("targets:".into());
        rows.extend(lines.iter().map(|line| format!("  {line}")));
        return Ok(rows.join(newline) + newline);
    };
    let rest = rows[header]["targets:".len()..].trim();
    match rest {
        "" => {}
        _ if rest.starts_with('#') => {}
        "{}" | "null" | "~" => rows[header] = "targets:".into(),
        _ => bail!("`targets:` is written on one line: write it as a block to add a target"),
    }
    let mut end = header + 1;
    let mut last = header;
    let mut indent = None;
    while end < rows.len() {
        let row = &rows[end];
        if row.trim().is_empty() || row.trim_start().starts_with('#') && !row.starts_with('#') {
            end += 1;
            continue;
        }
        if !row.starts_with([' ', '\t']) {
            break;
        }
        indent.get_or_insert_with(|| row.len() - row.trim_start().len());
        last = end;
        end += 1;
    }
    let indent = " ".repeat(indent.unwrap_or(2));
    let entry = lines.iter().map(|line| {
        let depth = line.len() - line.trim_start().len();
        format!("{indent}{}{}", indent.repeat(depth / 2), line.trim_start())
    });
    rows.splice(last + 1..last + 1, entry);
    Ok(rows.join(newline) + newline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Vec<String> {
        vec!["web:".into(), "  target: nextjs".into(), "  port: 3001".into()]
    }

    #[test]
    fn creates_a_project_with_more_features() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let project = dir.join("Shop Front");
        create_with(&project, &["go".to_owned()], &["comments".to_owned(), "auth".to_owned()]).unwrap();
        let text = fs::read_to_string(project.join("codabra.yml")).unwrap();
        assert!(text.contains("name: shop-front\nfeatures: [auth, comments]\n"), "{text}");
        assert!(create_with(&dir.join("other"), &["go".to_owned()], &["chat".to_owned()]).is_err());
        assert!(create(&project, &["go".to_owned()]).is_err(), "the directory is not empty");
    }

    #[test]
    fn appends_to_the_end_of_the_targets_block() {
        let text = "version: 1\ntargets:\n    api:\n        target: go\n\n# Models\nmodels: {}\n";
        let expected = "version: 1\ntargets:\n    api:\n        target: go\n    web:\n        target: nextjs\n        port: 3001\n\n# Models\nmodels: {}\n";
        assert_eq!(insert_target(text, &entry()).unwrap(), expected);
    }

    #[test]
    fn adds_a_targets_block_when_there_is_none() {
        let expected = "version: 1\n\ntargets:\n  web:\n    target: nextjs\n    port: 3001\n";
        assert_eq!(insert_target("version: 1\n\n", &entry()).unwrap(), expected);
    }

    #[test]
    fn opens_an_empty_inline_map() {
        let expected = "version: 1\ntargets:\n  web:\n    target: nextjs\n    port: 3001\n";
        assert_eq!(insert_target("version: 1\ntargets: {}\n", &entry()).unwrap(), expected);
    }

    #[test]
    fn refuses_a_one_line_map() {
        assert!(insert_target("targets: { api: { target: go } }\n", &entry()).is_err());
    }

    #[test]
    fn picks_the_next_free_port() {
        assert_eq!(free_port(3000, &[3000, 3001, 8080]), 3002);
        assert_eq!(free_port(8080, &[3000]), 8080);
    }
}
