//! The stdio bridge and optional loopback HTTP server share one editor queue.
//! There is intentionally no request for applying or accepting an edit.
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod bridge;
pub mod pipe;
pub use bridge::serve_stdio;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    ListDocuments {},
    InspectDocument {
        document_id: String,
    },
    RenderPreview {
        document_id: String,
        frame: Option<usize>,
    },
    GetSelection {
        document_id: String,
        offset: Option<usize>,
    },
    ProposeEdits {
        document_id: String,
        revision: u64,
        summary: String,
        commands: Vec<Value>,
    },
    ProposalStatus {
        proposal_id: String,
    },
    ExportCustom {
        document_id: String,
        kind: String,
        scale_percent: Option<u32>,
        custom_width: Option<u32>,
        custom_height: Option<u32>,
        background: Option<[u8; 4]>,
        frame_from: Option<usize>,
        frame_to: Option<usize>,
        columns: Option<usize>,
        naming: Option<String>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Response {
    Json(Value),
    Preview { metadata: Value, png_base64: String },
    Error(String),
}
