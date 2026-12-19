//! One stdio session per MCP client. The editor retains document and review state.
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    pixelforge_mcp::serve_stdio().await
}
