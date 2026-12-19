//! Edit proposals for MCP and optional text-to-edit providers.
use anyhow::{Result, ensure};
use pixelforge_engine::{EditSnapshot, PreparedBatch};

#[cfg(feature = "providers")]
pub mod codex;
mod commands;
#[cfg(feature = "providers")]
pub mod compatible;
#[cfg(feature = "providers")]
pub mod credentials;
#[cfg(feature = "providers")]
pub mod profiles;
#[cfg(feature = "providers")]
mod request;
#[cfg(test)]
mod tests;

pub use commands::edit_schema;
#[cfg(feature = "providers")]
pub use request::{MAX_PROMPT_CHARS, Provider, Request};

#[derive(Debug)]
pub struct Proposal {
    pub summary: String,
    pub command_count: usize,
    pub batch: PreparedBatch,
}

impl Proposal {
    /// AI providers and external MCP clients submit the same closed command language.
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
