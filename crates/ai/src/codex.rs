use std::{collections::BTreeMap, path::Path, process::Stdio, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use serde::{
    Deserialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

const MAX_MESSAGE: u64 = 4 * 1024 * 1024;
const MAX_MODELS: usize = 4096;
const MAX_MODEL_PAGES: usize = 32;

pub async fn generate(
    prompt: &str,
    schema: &Value,
    model: Option<&str>,
    effort: crate::protocol::Effort,
) -> Result<String> {
    let (dir, mut child) = start_server()?;
    let mut rpc = Rpc {
        reader: BufReader::new(child.stdout.take().context("Missing Codex output pipe")?)
            .take(16 * MAX_MESSAGE),
        writer: child.stdin.take().context("Missing Codex input pipe")?,
    };
    let result = timeout(
        Duration::from_secs(180),
        rpc.propose_with_options(dir.path(), prompt, schema, model, effort),
    )
    .await;
    drop(rpc);
    stop_server(&mut child).await;
    result.context("Codex timed out after three minutes")?
}

/// Read the active Codex provider's model catalog without sending a prompt.
pub async fn list_models() -> Result<Vec<crate::models::Model>> {
    let (_dir, mut child) = start_server()?;
    let mut rpc = Rpc {
        reader: BufReader::new(child.stdout.take().context("Missing Codex output pipe")?)
            .take(16 * MAX_MESSAGE),
        writer: child.stdin.take().context("Missing Codex input pipe")?,
    };
    let result = timeout(Duration::from_secs(30), rpc.models()).await;
    drop(rpc);
    stop_server(&mut child).await;
    result.context("Codex model discovery timed out")?
}

async fn stop_server(child: &mut Child) {
    if timeout(Duration::from_secs(1), child.wait()).await.is_err() {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
}

fn start_server() -> Result<(tempfile::TempDir, Child)> {
    let dir = tempfile::Builder::new().prefix("pixelforge-").tempdir()?;
    let mut command = Command::new(codex_program());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command.arg("app-server").current_dir(dir.path());
    for setting in [
        "features.shell_tool=false",
        "features.unified_exec=false",
        "features.hooks=false",
        "features.apps=false",
        "features.plugins=false",
        "features.multi_agent=false",
        "features.memories=false",
        "features.image_generation=false",
        "features.browser_use=false",
        "features.computer_use=false",
        "project_doc_max_bytes=0",
        "web_search=\"disabled\"",
    ] {
        command.args(["-c", setting]);
    }
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("Could not start Codex. Check that the Codex CLI is on PATH.")?;
    Ok((dir, child))
}

fn codex_program() -> std::path::PathBuf {
    #[cfg(windows)]
    for bin in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
    {
        let exe = bin.join("codex.exe");
        if exe.is_file() {
            return exe;
        }
        if bin.join("codex.cmd").is_file() {
            let package = bin.join("node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc");
            for executable in ["bin/codex.exe", "codex/codex.exe"] {
                let exe = package.join(executable);
                if exe.is_file() {
                    return exe;
                }
            }
        }
    }
    "codex".into()
}

#[derive(Deserialize)]
struct Message<T> {
    #[serde(default)]
    id: Value,
    method: Option<String>,
    #[serde(default)]
    params: Value,
    result: Option<T>,
    error: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct ConfigRead {
    config: CodexConfig,
}

#[derive(Deserialize)]
struct CodexConfig {
    model_provider: Option<String>,
    #[serde(default)]
    mcp_servers: BTreeMap<String, IgnoredAny>,
}

struct Rpc<R, W> {
    reader: R,
    writer: W,
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> Rpc<R, W> {
    async fn initialize(&mut self) -> Result<()> {
        self.call::<IgnoredAny>(
            1,
            "initialize",
            json!({
                "clientInfo":{"name":"pixelforge", "version":env!("CARGO_PKG_VERSION")},
                "capabilities":{"experimentalApi":true}
            }),
        )
        .await?;
        self.send(json!({"method":"initialized"})).await
    }

    async fn models(&mut self) -> Result<Vec<crate::models::Model>> {
        self.initialize().await?;
        let mut models = Vec::new();
        let mut cursors = std::collections::BTreeSet::new();
        let mut cursor = Value::Null;
        for page in 0..MAX_MODEL_PAGES {
            let result: Value = self
                .call(
                    page as u32 + 2,
                    "model/list",
                    json!({"cursor":cursor, "limit":100, "includeHidden":false}),
                )
                .await?;
            let entries = result["data"]
                .as_array()
                .context("Invalid Codex model catalog")?;
            for entry in entries {
                if entry["hidden"] == true {
                    continue;
                }
                let id = entry["model"]
                    .as_str()
                    .or_else(|| entry["id"].as_str())
                    .filter(|id| {
                        !id.is_empty() && id.len() <= 256 && !id.contains(char::is_control)
                    })
                    .context("Invalid Codex model name")?;
                let efforts = entry["supportedReasoningEfforts"].as_array().map(|levels| {
                    levels
                        .iter()
                        .filter_map(|level| level["reasoningEffort"].as_str())
                        .filter_map(|level| crate::protocol::Effort::parse(level).ok())
                        .collect()
                });
                models.push(crate::models::Model {
                    id: id.to_owned(),
                    name: entry["displayName"].as_str().unwrap_or(id).to_owned(),
                    description: entry["description"].as_str().unwrap_or_default().to_owned(),
                    efforts,
                });
                ensure!(models.len() <= MAX_MODELS, "Codex returned too many models");
            }
            match &result["nextCursor"] {
                Value::Null => {
                    let mut ids = std::collections::BTreeSet::new();
                    models.retain(|model| ids.insert(model.id.clone()));
                    return Ok(models);
                }
                Value::String(next) if !next.is_empty() && cursors.insert(next.clone()) => {
                    cursor = json!(next)
                }
                _ => bail!("Invalid or repeated Codex model cursor"),
            }
        }
        bail!("Codex model catalog exceeds the page limit")
    }
    async fn send(&mut self, message: Value) -> Result<()> {
        let mut line = serde_json::to_vec(&message)?;
        line.push(b'\n');
        self.writer
            .write_all(&line)
            .await
            .context("Codex closed its input pipe")?;
        self.writer.flush().await?;
        Ok(())
    }

    async fn next<T: DeserializeOwned>(&mut self) -> Result<Message<T>> {
        loop {
            let mut line = Vec::new();
            let size = (&mut self.reader)
                .take(MAX_MESSAGE + 1)
                .read_until(b'\n', &mut line)
                .await?;
            ensure!(
                size != 0,
                "Codex closed the stream early. Check the CLI version and config.toml."
            );
            ensure!(
                size as u64 <= MAX_MESSAGE,
                "Codex message exceeds the size limit"
            );
            let msg: Message<T> = serde_json::from_slice(&line)
                .map_err(|_| anyhow::anyhow!("Invalid Codex response"))?;
            let Some(method) = msg.method.as_deref().filter(|_| !msg.id.is_null()) else {
                return Ok(msg);
            };
            let reply = match method {
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    json!({"id":msg.id, "result":{"decision":"decline"}})
                }
                "item/permissions/requestApproval" => {
                    json!({"id":msg.id, "result":{"permissions":{}, "scope":"turn"}})
                }
                _ => json!({"id":msg.id, "error":{"code":-32601, "message":"Unsupported request"}}),
            };
            self.send(reply).await?;
        }
    }

    async fn call<T: DeserializeOwned>(
        &mut self,
        id: u32,
        method: &str,
        params: Value,
    ) -> Result<T> {
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        loop {
            let msg = self.next::<T>().await?;
            if msg.method.is_some() {
                continue;
            }
            ensure!(msg.id == id, "Unexpected Codex reply ID");
            ensure!(
                msg.error.is_none(),
                "Codex rejected {method}. Check your CLI version, config.toml and provider credentials."
            );
            return msg.result.context("Missing Codex result");
        }
    }

    #[cfg(test)]
    async fn propose(&mut self, cwd: &Path, prompt: &str, schema: &Value) -> Result<String> {
        self.propose_with_options(cwd, prompt, schema, None, crate::protocol::Effort::Off)
            .await
    }

    async fn propose_with_options(
        &mut self,
        cwd: &Path,
        prompt: &str,
        schema: &Value,
        model: Option<&str>,
        effort: crate::protocol::Effort,
    ) -> Result<String> {
        self.initialize().await?;
        let settings: ConfigRead = self
            .call(2, "config/read", json!({"includeLayers":false}))
            .await?;
        let disabled: BTreeMap<_, _> = settings
            .config
            .mcp_servers
            .into_keys()
            .map(|name| (name, json!({"enabled":false})))
            .collect();
        let mut thread_params = json!({
            "cwd":cwd, "ephemeral":true, "sandbox":"read-only", "approvalPolicy":"never",
            "environments":[], "config":{"mcp_servers":disabled},
            "baseInstructions":"Return only pixel art editing commands matching the output schema. Use only the supplied text. Never call tools."
        });
        if let Some(model) = model.filter(|model| !model.trim().is_empty()) {
            ensure!(
                model.len() <= 256 && !model.contains(char::is_control),
                "Invalid Codex model"
            );
            thread_params["model"] = json!(model);
        }
        let thread: Value = self.call(3, "thread/start", thread_params).await?;
        let thread_id = thread["thread"]["id"]
            .as_str()
            .context("Missing Codex thread ID")?;
        if let Some(provider) = settings.config.model_provider.as_deref() {
            let started = thread["modelProvider"].as_str();
            let nested = thread["thread"]["modelProvider"].as_str();
            ensure!(
                started.or(nested) == Some(provider) && nested.is_none_or(|id| id == provider),
                "Codex started with a different provider. Check model_provider in config.toml. No prompt was sent."
            );
        }
        ensure!(
            thread["thread"]["ephemeral"] == true
                && thread["thread"]["environments"] == json!([])
                && thread["sandbox"]["type"] == "readOnly"
                && thread["sandbox"]["networkAccess"] == false
                && thread["approvalPolicy"] == "never",
            "Codex could not isolate this request. Update the Codex CLI."
        );
        let mut id = 4;
        let mut params = json!({"threadId":thread_id,"detail":"toolsAndAuthOnly"});
        let mut cursors = std::collections::BTreeSet::new();
        loop {
            let status: Value = self
                .call(id, "mcpServerStatus/list", params.clone())
                .await?;
            id += 1;
            ensure!(
                status["data"].as_array().is_some_and(|servers| servers
                    .iter()
                    .all(|s| s["runtimeStatus"] == "disabled")),
                "Codex could not disable every MCP server"
            );
            match &status["nextCursor"] {
                Value::Null => break,
                Value::String(cursor) if !cursor.is_empty() && cursors.insert(cursor.clone()) => {
                    params["cursor"] = json!(cursor);
                }
                _ => bail!("Invalid or repeated Codex MCP server cursor"),
            }
        }
        let mut turn_params = json!({
            "threadId":thread_id, "input":[{"type":"text", "text":prompt}], "outputSchema":schema
        });
        if effort != crate::protocol::Effort::Off {
            turn_params["effort"] = json!(effort.label());
        }
        let start: Value = self.call(id, "turn/start", turn_params).await?;
        let turn_id = start["turn"]["id"]
            .as_str()
            .context("Missing Codex turn ID")?;
        self.answer(thread_id, turn_id).await
    }

    async fn answer(&mut self, thread: &str, turn: &str) -> Result<String> {
        let mut answer = None;
        loop {
            let msg = self.next::<IgnoredAny>().await?;
            let p = msg.params;
            if p["threadId"] != thread {
                continue;
            }
            match msg.method.as_deref() {
                Some("item/completed") if p["turnId"] == turn => {
                    let item = &p["item"];
                    if item["type"] == "agentMessage"
                        && (item["phase"].is_null() || item["phase"] == "final_answer")
                    {
                        answer = item["text"].as_str().map(str::to_owned);
                    }
                }
                Some("error") if p["turnId"] == turn && p["willRetry"] != true => {
                    bail!(
                        "Codex generation failed. Check the model, provider credentials and connection in Codex."
                    )
                }
                Some("turn/completed") if p["turn"]["id"] == turn => {
                    ensure!(
                        p["turn"]["status"] == "completed" && p["turn"]["error"].is_null(),
                        "Codex did not complete the turn"
                    );
                    return answer
                        .filter(|s| !s.trim().is_empty())
                        .context("Codex returned no final answer");
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
