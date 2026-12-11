//! The latest release of a version, by source: `npm:<package>`, `packagist:<package>`,
//! `go:<module>`, `endoflife:<product>` or `github:<owner>/<repo>`. Requests go through `curl`.

use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The latest stable release the source names.
pub fn latest(source: &str) -> Result<String> {
    let (kind, name) = source.split_once(':').with_context(|| format!("source `{source}`: expected `<kind>:<name>`"))?;
    let version = match kind {
        "npm" => text(&get(&format!("https://registry.npmjs.org/{}/latest", name.replace('/', "%2F")))?["version"]),
        "packagist" => {
            let document = get(&format!("https://repo.packagist.org/p2/{name}.json"))?;
            let releases = document["packages"][name].as_array().cloned().unwrap_or_default();
            releases
                .iter()
                .map(|release| text(&release["version"]))
                .find(|version| !version.contains('-') && !version.starts_with("dev"))
                .unwrap_or_default()
        }
        "go" => text(&get(&format!("https://proxy.golang.org/{name}/@latest"))?["Version"]),
        "endoflife" => text(&get(&format!("https://endoflife.date/api/{name}.json"))?[0]["cycle"]),
        "github" => text(&get(&format!("https://api.github.com/repos/{name}/releases/latest"))?["tag_name"]),
        _ => bail!("source `{source}`: unknown kind `{kind}`"),
    };
    if version.is_empty() {
        bail!("source `{source}`: no release found");
    }
    Ok(version)
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn get(url: &str) -> Result<Value> {
    let mut command = Command::new("curl");
    command.args(["--silent", "--show-error", "--fail", "--location", "--max-time", "60", "--header", "User-Agent: codabra-xtask"]);
    // GitHub limits anonymous requests; CI passes its token.
    if url.starts_with("https://api.github.com/")
        && let Ok(token) = std::env::var("GITHUB_TOKEN")
    {
        command.args(["--header", &format!("Authorization: Bearer {token}")]);
    }
    let output = command.arg(url).output().context("cannot run curl")?;
    if !output.status.success() {
        bail!("GET {url}: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    serde_json::from_slice(&output.stdout).with_context(|| format!("GET {url}: not JSON"))
}

/// The latest version written like the current one: as many components, and a leading `v`
/// when the current one has it (`1.14.1` for `1.14` gives `1.14`).
pub fn fit(latest: &str, current: &str) -> String {
    let prefix = if current.starts_with('v') { "v" } else { "" };
    let count = current.trim_start_matches('v').split('.').count();
    let parts: Vec<&str> = latest.trim_start_matches('v').split('.').collect();
    let mut kept: Vec<&str> = parts.iter().take(count).copied().collect();
    while kept.len() < count {
        kept.push("0");
    }
    format!("{prefix}{}", kept.join("."))
}

/// Whether `candidate` is a later version than `current`, comparing numeric components.
pub fn newer(candidate: &str, current: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0))
            .collect()
    };
    numbers(candidate) > numbers(current)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{fit, newer};

    #[test]
    fn fits_the_precision_of_the_current_version() {
        assert_eq!(fit("v1.14.1", "1.14"), "1.14");
        assert_eq!(fit("26", "26"), "26");
        assert_eq!(fit("v0.62.0", "v0.61.0"), "v0.62.0");
        assert_eq!(fit("8.6", "8.6.0"), "8.6.0");
        assert_eq!(fit("v8.2.1", "8.2"), "8.2");
    }

    #[test]
    fn compares_numerically() {
        assert!(newer("1.10", "1.9"));
        assert!(newer("v0.62.0", "v0.61.0"));
        assert!(!newer("26", "26"));
        assert!(!newer("25", "26"));
    }
}
