use anyhow::{Result, ensure};
use pixelforge_engine::{EditSnapshot, PreparedBatch};

#[cfg(feature = "providers")]
pub mod agents;
#[cfg(feature = "providers")]
pub mod codex;
mod commands;
mod context;
#[cfg(feature = "providers")]
pub mod credentials;
#[cfg(feature = "providers")]
pub mod history;
#[cfg(feature = "providers")]
pub mod models;
#[cfg(feature = "providers")]
pub mod profiles;
#[cfg(feature = "providers")]
pub mod protocol;
#[cfg(feature = "providers")]
pub mod providers;
#[cfg(feature = "providers")]
mod request;
#[cfg(feature = "providers")]
pub mod store;
#[cfg(test)]
mod tests;

pub use commands::edit_schema;
pub use context::{MAX_STRUCTURED_CONTEXT_BYTES, layer_kind, structured_context};
#[cfg(feature = "providers")]
pub use request::{MAX_PROMPT_CHARS, Provider, Request};

#[derive(Debug)]
pub struct Proposal {
    pub summary: String,
    pub command_count: usize,
    pub batch: PreparedBatch,
}

impl Proposal {
    pub fn prepare(snapshot: EditSnapshot, text: &str) -> Result<Self> {
        let edits = commands::parse(text, snapshot.canvas_size())?;
        let batch = snapshot.prepare_batch(&edits.commands)?;
        ensure!(batch.has_changes(), "The proposal would make no changes.");
        Ok(Proposal {
            summary: edits.summary,
            command_count: edits.count,
            batch,
        })
    }
}
