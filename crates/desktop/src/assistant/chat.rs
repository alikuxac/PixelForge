use pixelforge_ai::history::{self, Session};
use pixelforge_ai::protocol::Turn;
use pixelforge_ai::store;
use std::path::PathBuf;

const KEEP_ON_COMPACT: usize = 8;

pub(super) struct Chat {
    id: String,
    session: Session,
    home: Option<PathBuf>,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            id: new_id(),
            session: Session::default(),
            home: store::home().ok(),
        }
    }
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("chat-{nanos:x}-{sequence:x}")
}

impl Chat {
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn turns(&self) -> &[Turn] {
        &self.session.turns
    }

    pub(super) fn push_user(&mut self, text: &str) {
        self.session.push(Turn::user(text));
        self.persist();
    }

    pub(super) fn push_assistant(&mut self, text: &str) {
        self.session.push(Turn::assistant(text));
        self.persist();
    }

    pub(super) fn reset(&mut self) {
        self.id = new_id();
        self.session.clear();
    }

    pub(super) fn compact(&mut self) -> usize {
        let len = self.session.turns.len();
        if len <= KEEP_ON_COMPACT {
            return 0;
        }
        let drop = len - KEEP_ON_COMPACT;
        self.session.turns.drain(..drop);
        self.persist();
        drop
    }

    pub(super) fn list(&self) -> Vec<String> {
        self.home.as_deref().map(history::list).unwrap_or_default()
    }

    pub(super) fn resume(&mut self, id: &str) -> Result<Vec<Turn>, String> {
        let home = self.home.as_deref().ok_or("No local history folder.")?;
        let session = history::load(home, id).map_err(|e| e.to_string())?;
        self.id = id.to_owned();
        self.session = session;
        Ok(self.session.turns.clone())
    }

    fn persist(&self) {
        if let Some(home) = self.home.as_deref() {
            let _ = history::save(home, &self.id, &self.session);
        }
    }
}

#[cfg(test)]
mod tests;
