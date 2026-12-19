use pixelforge_mcp::pipe::call_named;
use pixelforge_mcp::Request;
use serde_json::json;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = std::env::var("PIXELFORGE_MCP_INSTANCE").unwrap_or_else(|_| "default".to_string());
    println!("Connecting to instance: {}", instance);

    let response = call_named(&instance, Request::ListDocuments {}).await?;
    let documents = match response {
        pixelforge_mcp::Response::Json(value) => value,
        pixelforge_mcp::Response::Error(msg) => {
            eprintln!("Error listing documents: {msg}");
            return Ok(());
        }
        other => {
            eprintln!("Unexpected: {other:?}");
            return Ok(());
        }
    };

    let doc_list = documents["documents"].as_array()
        .ok_or("No documents array")?;
    if doc_list.is_empty() {
        println!("No documents shared.");
        return Ok(());
    }
    let doc = &doc_list[0];
    let document_id = doc["document_id"].as_str().ok_or("No document_id")?.to_string();
    println!("Document ID: {document_id}");

    let response = call_named(&instance, Request::InspectDocument { document_id: document_id.clone() }).await?;
    let info = match response {
        pixelforge_mcp::Response::Json(value) => value,
        pixelforge_mcp::Response::Error(msg) => {
            eprintln!("Error inspecting document: {msg}");
            return Ok(());
        }
        other => {
            eprintln!("Unexpected: {other:?}");
            return Ok(());
        }
    };
    let revision = info["revision"].as_u64().ok_or("No revision")?;
    println!("Revision: {revision}");
    println!("Canvas: {}x{}", info["width"], info["height"]);

    let commands = json!([
        {"op": "rectangle", "x": 10, "y": 16, "x2": 22, "y2": 26, "color": "#8B4513", "filled": true},
        {"op": "line", "x": 10, "y": 16, "x2": 16, "y2": 10, "color": "#FF0000"},
        {"op": "line", "x": 16, "y": 10, "x2": 22, "y2": 16, "color": "#FF0000"},
        {"op": "rectangle", "x": 15, "y": 21, "x2": 18, "y2": 26, "color": "#5C4033", "filled": true},
        {"op": "rectangle", "x": 12, "y": 18, "x2": 15, "y2": 21, "color": "#87CEEB", "filled": true},
        {"op": "rectangle", "x": 18, "y": 18, "x2": 21, "y2": 21, "color": "#87CEEB", "filled": true},
    ]);

    let response = call_named(&instance, Request::ProposeEdits {
        document_id,
        revision,
        summary: "Draw a small house".to_string(),
        commands: commands.as_array().unwrap().clone(),
    }).await?;

    match response {
        pixelforge_mcp::Response::Json(value) => {
            let proposal_id = value["proposal_id"].as_str().unwrap_or("unknown");
            println!("Proposal created: {proposal_id}");
            println!("Use the MCP panel in PixelForge to Accept or Reject the proposal.");
        }
        pixelforge_mcp::Response::Error(msg) => {
            eprintln!("Error proposing edits: {msg}");
        }
        other => eprintln!("Unexpected: {other:?}"),
    }

    Ok(())
}
