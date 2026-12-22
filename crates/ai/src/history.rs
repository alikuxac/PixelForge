use crate::protocol::Turn;
use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 512 * 1024;
const MAX_TURNS: usize = 200;
const MAX_TEXT: usize = 8192;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub turns: Vec<Turn>,
}

impl Session {
    pub fn push(&mut self, turn: Turn) {
        let mut turn = turn;
        turn.text = turn.text.chars().take(MAX_TEXT).collect();
        self.turns.push(turn);
        if self.turns.len() > MAX_TURNS {
            let drop = self.turns.len() - MAX_TURNS;
            self.turns.drain(..drop);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    pub fn clear(&mut self) {
        self.turns.clear();
    }
}

pub fn directory(home: &Path) -> PathBuf {
    home.join("history")
}

fn file(home: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        !id.is_empty()
            && id.len() <= 64
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Invalid conversation id"
    );
    Ok(directory(home).join(format!("{id}.json")))
}

pub fn load(home: &Path, id: &str) -> Result<Session> {
    let path = file(home, id)?;
    let metadata = path
        .symlink_metadata()
        .map_err(|_| anyhow!("No saved conversation"))?;
    ensure!(
        metadata.is_file() && metadata.len() <= MAX_FILE,
        "Invalid conversation file"
    );
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|_| anyhow!("Could not read the conversation"))?;
    let mut session: Session =
        serde_json::from_slice(&bytes).map_err(|_| anyhow!("Invalid conversation file"))?;
    session.turns.truncate(MAX_TURNS);
    Ok(session)
}

pub fn save(home: &Path, id: &str, session: &Session) -> Result<()> {
    let path = file(home, id)?;
    let dir = directory(home);
    fs::create_dir_all(&dir).map_err(|_| anyhow!("Could not create the history folder"))?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)
        .map_err(|_| anyhow!("Could not write the history folder"))?;
    serde_json::to_writer(&mut temp, session)?;
    temp.flush()?;
    temp.persist(&path)
        .map_err(|_| anyhow!("Could not save the conversation"))?;
    Ok(())
}

pub fn delete(home: &Path, id: &str) -> Result<()> {
    let path = file(home, id)?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(anyhow!("Could not remove the conversation")),
    }
}

pub fn list(home: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory(home)) else {
        return Vec::new();
    };
    let mut ids: Vec<_> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| entry.path().file_stem()?.to_str().map(str::to_owned))
        .collect();
    ids.sort();
    ids
}

#[cfg(test)]
mod tests;
