mod extract;
#[cfg(test)]
mod tests;

use crate::agents::AgentConfig;
use anyhow::{Result, anyhow, ensure};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub agent: &'static str,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ChatCompletions,
    Responses,
    AnthropicMessages,
    CodexCli,
    Unsupported(&'static str),
}

impl Kind {
    pub fn protocol(self) -> Option<crate::protocol::Protocol> {
        match self {
            Self::ChatCompletions => Some(crate::protocol::Protocol::ChatCompletions),
            Self::Responses => Some(crate::protocol::Protocol::Responses),
            Self::AnthropicMessages => Some(crate::protocol::Protocol::AnthropicMessages),
            Self::CodexCli | Self::Unsupported(_) => None,
        }
    }
}

pub fn discover() -> Vec<Source> {
    let Some(home) = env::home_dir() else {
        return vec![];
    };
    let directory = |key: &str| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    sources(&home, directory("XDG_CONFIG_HOME"), directory("CODEX_HOME"))
}

/// Discover known agent executables available on `PATH`.
///
/// This is kept separate from settings-file discovery so callers can present
/// executable candidates without treating them as provider configuration
/// files. No credentials, prompts or arbitrary configuration are read.
pub fn discover_agents() -> Vec<AgentConfig> {
    crate::agents::discover()
}

fn sources(home: &Path, xdg: Option<PathBuf>, codex: Option<PathBuf>) -> Vec<Source> {
    let mut result = Vec::new();
    let mut add = |agent, path: PathBuf| {
        if regular(&path) {
            result.push(Source { agent, path });
        }
    };
    let config = xdg.unwrap_or_else(|| home.join(".config"));
    for name in [
        "kilo.jsonc",
        "kilo.json",
        "opencode.jsonc",
        "opencode.json",
        "config.json",
    ] {
        add("Kilo Code", config.join("kilo").join(name));
    }
    for name in ["opencode.jsonc", "opencode.json", "config.json"] {
        add("OpenCode", config.join("opencode").join(name));
    }
    add(
        "Codex",
        codex
            .unwrap_or_else(|| home.join(".codex"))
            .join("config.toml"),
    );
    add("Pi", home.join(".pi/agent/models.json"));
    add("Continue", home.join(".continue/config.json"));
    add("Claude Code", home.join(".claude/settings.json"));
    add("Gemini CLI", home.join(".gemini/settings.json"));
    result
}

fn regular(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file())
}

pub fn load(path: &Path) -> Result<Vec<Profile>> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    ensure!(
        matches!(extension.as_str(), "json" | "jsonc" | "toml"),
        "Select a JSON, JSONC or TOML configuration file."
    );
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    ensure!(
        !matches!(
            name.rsplit_once('.').map(|(stem, _)| stem),
            Some("auth" | "credentials" | "secrets" | "tokens")
        ),
        "Select settings instead of a credential file."
    );
    ensure!(regular(path), "Choose a regular settings file.");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| anyhow!("Cannot read this configuration file."))?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Configuration exceeds 1 MiB."
    );
    let data: Value = if extension == "toml" {
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| anyhow!("Choose a UTF-8 configuration file."))?;
        toml::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| anyhow!("Invalid TOML configuration."))?
    } else {
        json_strip_comments::strip_slice(&mut bytes)
            .map_err(|_| anyhow!("Invalid JSON comments."))?;
        let json = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        serde_json::from_slice(json).map_err(|_| anyhow!("Invalid JSON or JSONC configuration."))?
    };
    let directory = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let profiles = extract::profiles(&data, &name, directory);
    ensure!(
        !profiles.is_empty(),
        "No valid provider settings found. Use a literal API base URL (HTTPS or local HTTP)."
    );
    Ok(profiles)
}
