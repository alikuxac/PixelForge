use crate::providers::normalize_base_url;
use crate::{
    agents::AgentConfig,
    protocol::{Effort, Protocol},
};
use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 64 * 1024;
const MAX_URL: usize = 2048;
const MAX_MODEL: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Codex,
    Api,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
    pub effort: Effort,
    #[serde(default)]
    pub agent: Option<AgentConfig>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Codex,
            protocol: Protocol::ChatCompletions,
            base_url: "http://localhost:11434/v1".into(),
            model: String::new(),
            effort: Effort::Off,
            agent: None,
        }
    }
}

pub fn home() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("PIXELFORGE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Ok(dir);
    }
    let base = if cfg!(windows) {
        env::var_os("USERPROFILE").map(PathBuf::from)
    } else {
        env::var_os("HOME").map(PathBuf::from)
    };
    base.filter(|path| path.is_absolute())
        .map(|path| path.join(".pixelforge"))
        .ok_or_else(|| anyhow!("Could not locate the home folder"))
}

pub fn path(home: &Path) -> PathBuf {
    home.join("ai.json")
}

fn validate(settings: &Settings) -> Result<Settings> {
    let mut settings = settings.clone();
    if settings.mode == Mode::Api {
        settings.base_url = normalize_base_url(&settings.base_url)?;
        ensure!(
            settings.base_url.len() <= MAX_URL,
            "The API base URL is too long"
        );
    }
    let model = settings.model.trim();
    ensure!(
        model.chars().count() <= MAX_MODEL && !model.contains(char::is_control),
        "Invalid model name"
    );
    settings.model = model.to_owned();
    if let Some(agent) = &settings.agent {
        agent.validate()?;
    }
    if settings.mode == Mode::Agent {
        ensure!(
            settings.agent.is_some(),
            "Select an agent executable before saving agent settings"
        );
    }
    Ok(settings)
}

pub fn load(home: &Path) -> Result<Settings> {
    let path = path(home);
    let metadata = path
        .symlink_metadata()
        .map_err(|_| anyhow!("No saved AI settings"))?;
    ensure!(
        metadata.is_file() && metadata.len() <= MAX_FILE,
        "Invalid AI settings file"
    );
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|_| anyhow!("Could not read the AI settings file"))?;
    let settings: Settings =
        serde_json::from_slice(&bytes).map_err(|_| anyhow!("Invalid AI settings file"))?;
    validate(&settings)
}

pub fn save(home: &Path, settings: &Settings) -> Result<()> {
    let settings = validate(settings)?;
    fs::create_dir_all(home).map_err(|_| anyhow!("Could not create the settings folder"))?;
    let mut temp = tempfile::NamedTempFile::new_in(home)
        .map_err(|_| anyhow!("Could not write the settings folder"))?;
    serde_json::to_writer(&mut temp, &settings)?;
    temp.flush()?;
    temp.persist(path(home))
        .map_err(|_| anyhow!("Could not save the AI settings"))?;
    Ok(())
}

#[cfg(test)]
mod tests;
