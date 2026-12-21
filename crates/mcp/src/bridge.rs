//! A single tool contract for the stdio process and the editor's HTTP listener.
use std::io::ErrorKind;

use crate::{Request, Response, pipe};
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        Tool, ToolAnnotations,
    },
    service::RequestContext,
    transport::stdio,
};
use serde_json::{Value, json};

#[derive(Clone)]
pub(crate) enum Bridge {
    Stdio,
    Local(pipe::Editor),
}

fn tool(
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &[&str],
) -> Tool {
    let schema = JsonObject::from_iter([
        ("type".into(), json!("object")),
        ("properties".into(), properties),
        ("required".into(), json!(required)),
        ("additionalProperties".into(), json!(false)),
    ]);
    Tool::new(name, description, schema).with_annotations(
        ToolAnnotations::new()
            .read_only(name != "propose_edits")
            .destructive(false)
            .open_world(false),
    )
}

fn tools() -> Vec<Tool> {
    let id = json!({"type":"string"});
    let index = json!({"type":"integer", "minimum":0});
    let edit = pixelforge_ai::edit_schema();
    vec![
        tool(
            "list_documents",
            "List documents the artist has explicitly shared in PixelForge.",
            json!({}),
            &[],
        ),
        tool(
            "inspect_document",
            "Read the canvas, layers, frames, palette and current revision of a shared document.",
            json!({"document_id":id}),
            &["document_id"],
        ),
        tool(
            "render_preview",
            "Get a PNG of the composite for a zero-based frame. Omit frame for the current frame.",
            json!({"document_id":id, "frame":index}),
            &["document_id"],
        ),
        tool(
            "get_selection",
            "Read selected pixels. Omit offset for the first page, then pass next_offset as offset.",
            json!({"document_id":id, "offset":index}),
            &["document_id"],
        ),
        tool(
            "propose_edits",
            "Submit commands for in-editor approval using the revision from inspect_document. \
             Use #RRGGBB or #RRGGBBAA colors. Returns a proposal ID. Only the artist can apply edits.",
            json!({
                "document_id":id, "revision":index,
                "summary":edit["properties"]["summary"], "commands":edit["properties"]["commands"]
            }),
            &["document_id", "revision", "summary", "commands"],
        ),
        tool(
            "proposal_status",
            "Check whether a proposal is pending, accepted, rejected or outdated.",
            json!({"proposal_id":id}),
            &["proposal_id"],
        ),
        tool(
            "export_custom",
            "Render the shared document to PNG, GIF or a sprite sheet with optional scale, \
             background, frame range and sheet columns. Returns base64 image data.",
            json!({
                "document_id":id,
                "kind":{"type":"string","enum":["png","gif","sheet"]},
                "scale_percent":{"type":"integer","minimum":1},
                "custom_width":{"type":"integer","minimum":1},
                "custom_height":{"type":"integer","minimum":1},
                "background":{"type":"array","items":{"type":"integer"},"minItems":4,"maxItems":4},
                "frame_from":index,
                "frame_to":index,
                "columns":{"type":"integer","minimum":1},
                "naming":{"type":"string"}
            }),
            &["document_id", "kind"],
        ),
    ]
}

fn parse_request(params: CallToolRequestParams) -> Result<Request, ErrorData> {
    let mut args = params.arguments.unwrap_or_default();
    // Only the MCP tool name may select the IPC variant. Optional integers can be
    // omitted, but null is outside their advertised schema.
    if args.contains_key("tool") || args.values().any(Value::is_null) {
        return Err(ErrorData::invalid_params(
            "Unexpected tool argument or null value.",
            None,
        ));
    }
    args.insert("tool".into(), Value::String(params.name.into_owned()));
    serde_json::from_value(Value::Object(args)).map_err(|_| {
        ErrorData::invalid_params(
            "Unknown PixelForge tool or invalid arguments. Check tools/list.",
            None,
        )
    })
}

async fn forward(bridge: &Bridge, request: Request) -> CallToolResult {
    let listing = matches!(request, Request::ListDocuments {});
    let result = match bridge {
        Bridge::Stdio => pipe::call(request).await,
        Bridge::Local(editor) => editor.call(request).await,
    };
    let response = match result {
        Ok(response) => response,
        Err(error) if error.kind() == ErrorKind::NotFound && listing => {
            Response::Json(json!({"documents":[]}))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Response::Error(
            "Open PixelForge, enable MCP sharing for the document and call list_documents again."
                .into(),
        ),
        Err(error) => Response::Error(format!("Could not contact the PixelForge editor. {error}")),
    };
    match response {
        Response::Json(value) => CallToolResult::structured(value),
        Response::Preview {
            metadata,
            png_base64,
        } => {
            let mut result = CallToolResult::structured(metadata);
            result
                .content
                .push(ContentBlock::image(png_base64, "image/png"));
            result
        }
        Response::Error(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        )
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        params: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // The SDK runs handlers in independent tasks. Drop our reply channel
        // when the peer goes away, so an abandoned proposal cannot linger.
        let request = parse_request(params)?;
        tokio::select! {
            _ = context.ct.cancelled() => Err(ErrorData::internal_error("Request cancelled", None)),
            result = forward(self, request) => Ok(result.into()),
        }
    }
}

pub async fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    Bridge::Stdio.serve(stdio()).await?.waiting().await?;
    Ok(())
}
