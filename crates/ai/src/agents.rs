use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use crate::{models::Model, protocol::Effort};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};

const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_ARGUMENTS: usize = 64;
const MAX_COMMAND_CHARS: usize = 512;
const MAX_ARGUMENT_CHARS: usize = 2048;
const MAX_CWD_CHARS: usize = 4096;
const PROCESS_TIMEOUT: Duration = Duration::from_secs(180);
const KNOWN_COMMANDS: [&str; 6] = ["codex", "claude", "gemini", "opencode", "kilo", "pi"];

/// The wire protocol used to communicate with an installed agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentTransport {
    /// Agent Client Protocol v1 over newline-delimited JSON-RPC.
    #[default]
    Acp,
    /// A prompt is written to stdin and the response is read from stdout.
    Cli,
}

impl AgentTransport {
    #[allow(non_upper_case_globals)]
    pub const ACP: Self = Self::Acp;
    #[allow(non_upper_case_globals)]
    pub const CLI: Self = Self::Cli;

    pub fn label(self) -> &'static str {
        match self {
            Self::Acp => "ACP",
            Self::Cli => "CLI",
        }
    }
}

/// Settings for an agent executable. The executable and arguments are passed
/// directly to `Command`; no shell is involved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfig {
    pub transport: AgentTransport,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
}

impl AgentConfig {
    pub fn new(command: impl Into<String>, transport: AgentTransport) -> Self {
        Self {
            transport,
            command: command.into(),
            args: Vec::new(),
            cwd: None,
        }
    }

    /// Validate user-controlled process settings before spawning a child.
    pub fn validate(&self) -> Result<()> {
        let command = self.command.trim();
        ensure!(!command.is_empty(), "Enter an agent executable.");
        ensure!(
            command.chars().count() <= MAX_COMMAND_CHARS,
            "The agent executable path is too long."
        );
        ensure!(
            valid_argument(command),
            "The agent executable contains an invalid character."
        );
        ensure!(
            self.args.len() <= MAX_ARGUMENTS,
            "The agent has too many arguments."
        );
        for argument in &self.args {
            ensure!(
                argument.chars().count() <= MAX_ARGUMENT_CHARS,
                "An agent argument is too long."
            );
            ensure!(
                valid_argument(argument),
                "An agent argument contains an invalid character."
            );
        }
        if let Some(cwd) = &self.cwd {
            let text = cwd.to_string_lossy();
            ensure!(!text.is_empty(), "The agent working directory is empty.");
            ensure!(
                text.chars().count() <= MAX_CWD_CHARS,
                "The agent working directory path is too long."
            );
            ensure!(
                valid_argument(&text),
                "The agent working directory contains an invalid character."
            );
        }
        Ok(())
    }
}

fn valid_argument(value: &str) -> bool {
    !value
        .chars()
        .any(|character| character == '\0' || character == '\r' || character == '\n')
}

/// Return known ACP-capable commands found on PATH.
///
/// Only executable names are returned. No configuration files, credentials or
/// arguments are read during discovery.
pub fn discover() -> Vec<AgentConfig> {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let paths = std::env::split_paths(&path_var);
    discover_in(paths)
}

fn discover_in<I>(paths: I) -> Vec<AgentConfig>
where
    I: IntoIterator<Item = PathBuf>,
{
    let paths = paths.into_iter().collect::<Vec<_>>();
    KNOWN_COMMANDS
        .iter()
        .filter(|command| paths.iter().any(|path| is_executable(&path.join(command))))
        .map(|command| AgentConfig::new(*command, AgentTransport::Acp))
        .collect()
}

fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        #[cfg(windows)]
        {
            for extension in [".exe", ".cmd", ".bat"] {
                if path
                    .with_extension(extension.trim_start_matches('.'))
                    .is_file()
                {
                    return true;
                }
            }
        }
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return path
            .metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
    }
    #[cfg(not(unix))]
    true
}

/// Run an agent and return its single JSON proposal text.
pub async fn generate(config: &AgentConfig, prompt: &str, schema: &Value) -> Result<String> {
    generate_with_options(config, prompt, schema, None, Effort::Off).await
}

pub async fn generate_with_options(
    config: &AgentConfig,
    prompt: &str,
    schema: &Value,
    model: Option<&str>,
    effort: Effort,
) -> Result<String> {
    config.validate()?;
    let prompt = prompt_with_schema(prompt, schema);
    match config.transport {
        AgentTransport::Cli => generate_cli(&cli_options(config, model, effort)?, &prompt).await,
        AgentTransport::Acp => generate_acp(config, &prompt, model, effort).await,
    }
}

fn cli_options(config: &AgentConfig, model: Option<&str>, effort: Effort) -> Result<AgentConfig> {
    let mut config = config.clone();
    let model = model.filter(|model| !model.is_empty());
    ensure!(
        model.is_none() || config.args.iter().any(|arg| arg.contains("{model}")),
        "This CLI needs a {{model}} placeholder in its arguments to select a model."
    );
    ensure!(
        effort == Effort::Off || config.args.iter().any(|arg| arg.contains("{effort}")),
        "This CLI needs an {{effort}} placeholder in its arguments to select effort."
    );
    for arg in &mut config.args {
        if arg.contains("{model}") {
            *arg = arg.replace(
                "{model}",
                model.context("Select a model for the CLI argument placeholder.")?,
            );
        }
        if arg.contains("{effort}") {
            ensure!(
                effort != Effort::Off,
                "Select effort for the CLI argument placeholder."
            );
            *arg = arg.replace("{effort}", effort.label());
        }
    }
    config.validate()?;
    Ok(config)
}

/// Discover models advertised by an ACP session, without sending artwork.
pub async fn list_models(config: &AgentConfig, model: Option<&str>) -> Result<Vec<Model>> {
    config.validate()?;
    ensure!(
        config.transport == AgentTransport::Acp,
        "Generic CLI agents do not expose a model catalog. Use the CLI's documented model argument."
    );
    let mut child = spawn(config).await?;
    let mut rpc = AcpRpc {
        reader: BufReader::new(
            child
                .stdout
                .take()
                .context("Agent output pipe is unavailable.")?,
        ),
        writer: child
            .stdin
            .take()
            .context("Agent input pipe is unavailable.")?,
        bytes: 0,
    };
    let cwd = absolute_cwd(config)?;
    let result = timeout(Duration::from_secs(30), async {
        let mut session = rpc.new_session(&cwd).await?;
        rpc.configure(&mut session, model, Effort::Off).await?;
        Ok::<_, anyhow::Error>(session_models(&session))
    })
    .await;
    drop(rpc);
    let _ = child.kill().await;
    let _ = child.wait().await;
    result.context("Agent model discovery timed out.")?
}

fn absolute_cwd(config: &AgentConfig) -> Result<PathBuf> {
    let cwd = config.cwd.clone().unwrap_or(std::env::current_dir()?);
    std::fs::canonicalize(cwd).context("The agent working directory does not exist.")
}

fn config_option<'a>(session: &'a Value, category: &str) -> Option<&'a Value> {
    session["configOptions"].as_array()?.iter().find(|option| {
        option["type"] == "select" && (option["category"] == category || option["id"] == category)
    })
}

fn option_values(option: &Value) -> Vec<&Value> {
    let Some(options) = option["options"].as_array() else {
        return Vec::new();
    };
    options
        .iter()
        .flat_map(|value| {
            value["options"]
                .as_array()
                .map_or_else(|| vec![value], |group| group.iter().collect())
        })
        .collect()
}

fn session_models(session: &Value) -> Vec<Model> {
    let effort = config_option(session, "thought_level");
    let levels: Vec<_> = effort
        .map(option_values)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| value["value"].as_str())
        .filter_map(|value| Effort::parse(value).ok())
        .collect();
    let selected = config_option(session, "model")
        .and_then(|option| option["currentValue"].as_str())
        .or_else(|| session["models"]["currentModelId"].as_str());
    let entries = config_option(session, "model")
        .map(option_values)
        .or_else(|| {
            session["models"]["availableModels"]
                .as_array()
                .map(|entries| entries.iter().collect())
        })
        .unwrap_or_default();
    entries
        .into_iter()
        .take(4096)
        .filter_map(|entry| {
            let id = entry["value"]
                .as_str()
                .or_else(|| entry["modelId"].as_str())?;
            if id.is_empty() || id.len() > 256 || id.contains(char::is_control) {
                return None;
            }
            Some(Model {
                id: id.into(),
                name: entry["name"].as_str().unwrap_or(id).into(),
                description: entry["description"].as_str().unwrap_or_default().into(),
                efforts: (selected == Some(id)).then(|| levels.clone()),
            })
        })
        .collect()
}

fn prompt_with_schema(prompt: &str, schema: &Value) -> String {
    format!("{prompt}\n\nReturn only one JSON object matching this schema (no Markdown):\n{schema}")
}

async fn spawn(config: &AgentConfig) -> Result<Child> {
    let mut command = Command::new(config.command.trim());
    command
        .args(&config.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(cwd) = &config.cwd {
        command.current_dir(cwd);
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
        .spawn()
        .with_context(|| format!("Could not start agent executable `{}`.", config.command))
}

async fn write_prompt(child: &mut Child, prompt: &str) -> Result<()> {
    let mut stdin = child
        .stdin
        .take()
        .context("Agent input pipe is unavailable.")?;
    stdin
        .write_all(prompt.as_bytes())
        .await
        .context("Could not write the prompt to the agent.")?;
    stdin
        .shutdown()
        .await
        .context("Could not close the agent input pipe.")?;
    Ok(())
}

async fn read_bounded(child: &mut Child) -> Result<Vec<u8>> {
    let stdout = child
        .stdout
        .take()
        .context("Agent output pipe is unavailable.")?;
    let mut output = Vec::new();
    let result = timeout(PROCESS_TIMEOUT, async {
        let mut reader = stdout.take((MAX_OUTPUT_BYTES + 1) as u64);
        reader.read_to_end(&mut output).await
    })
    .await
    .context("Agent timed out after three minutes.")?;
    result.context("Could not read the agent response.")?;
    ensure!(
        output.len() <= MAX_OUTPUT_BYTES,
        "The agent response exceeds the size limit."
    );
    Ok(output)
}

async fn finish_child(child: &mut Child) -> Result<()> {
    let status = timeout(Duration::from_secs(5), child.wait())
        .await
        .context("Agent did not exit after writing its response.")?
        .context("Could not wait for the agent process.")?;
    ensure!(status.success(), "The agent exited with status {}.", status);
    Ok(())
}

async fn generate_cli(config: &AgentConfig, prompt: &str) -> Result<String> {
    let mut child = spawn(config).await?;
    let result = timeout(PROCESS_TIMEOUT, async {
        write_prompt(&mut child, prompt).await?;
        let output = read_bounded(&mut child).await?;
        finish_child(&mut child).await?;
        Ok::<_, anyhow::Error>(output)
    })
    .await;
    let output = match result {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => {
            let _ = child.kill().await;
            return Err(error);
        }
        Err(_) => {
            let _ = child.kill().await;
            bail!("Agent timed out after three minutes.");
        }
    };
    extract_json(&output)
}

async fn generate_acp(
    config: &AgentConfig,
    prompt: &str,
    model: Option<&str>,
    effort: Effort,
) -> Result<String> {
    let mut child = spawn(config).await?;
    let stdin = child
        .stdin
        .take()
        .context("Agent input pipe is unavailable.")?;
    let stdout = child
        .stdout
        .take()
        .context("Agent output pipe is unavailable.")?;
    let mut rpc = AcpRpc {
        reader: BufReader::new(stdout),
        writer: stdin,
        bytes: 0,
    };
    let cwd = absolute_cwd(config)?;
    let text = match timeout(PROCESS_TIMEOUT, rpc.propose(&cwd, prompt, model, effort)).await {
        Ok(Ok(text)) => text,
        Ok(Err(error)) => {
            drop(rpc);
            let _ = child.kill().await;
            return Err(error);
        }
        Err(_) => {
            drop(rpc);
            let _ = child.kill().await;
            bail!("Agent timed out after three minutes.");
        }
    };
    drop(rpc);
    let _ = child.kill().await;
    let _ = child.wait().await;
    extract_json(text.as_bytes())
}

struct AcpRpc<R, W> {
    reader: R,
    writer: W,
    bytes: usize,
}

impl<R, W> AcpRpc<R, W>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    async fn send(&mut self, message: Value) -> Result<()> {
        let mut line = serde_json::to_vec(&message)?;
        line.push(b'\n');
        self.writer
            .write_all(&line)
            .await
            .context("The agent closed its input pipe.")?;
        self.writer.flush().await?;
        Ok(())
    }

    async fn next(&mut self) -> Result<Value> {
        let mut line = Vec::new();
        let remaining = MAX_OUTPUT_BYTES.saturating_sub(self.bytes);
        let size = (&mut self.reader)
            .take((remaining + 1) as u64)
            .read_until(b'\n', &mut line)
            .await?;
        ensure!(size != 0, "The agent closed the ACP stream early.");
        self.bytes = self.bytes.saturating_add(size);
        ensure!(
            self.bytes <= MAX_OUTPUT_BYTES,
            "The agent response exceeds the size limit."
        );
        serde_json::from_slice(&line).map_err(|_| anyhow::anyhow!("Invalid ACP response."))
    }

    async fn call(&mut self, id: u64, method: &str, params: Value) -> Result<Value> {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        loop {
            let message = self.next().await?;
            if message.get("id") == Some(&json!(id)) {
                ensure!(message.get("error").is_none(), "ACP rejected {method}.");
                return Ok(message.get("result").cloned().unwrap_or(Value::Null));
            }
            if let Some(request_id) = message
                .get("id")
                .filter(|_| message.get("method").is_some())
            {
                self.send(json!({
                    "jsonrpc":"2.0",
                    "id":request_id,
                    "result":{"outcome":"cancelled"}
                }))
                .await?;
            }
        }
    }

    async fn new_session(&mut self, cwd: &Path) -> Result<Value> {
        self.call(
            1,
            "initialize",
            json!({
                "protocolVersion":1,
                "clientInfo":{"name":"pixelforge","version":env!("CARGO_PKG_VERSION")},
                "clientCapabilities":{}
            }),
        )
        .await?;
        self.call(2, "session/new", json!({"cwd":cwd,"mcpServers":[]}))
            .await
    }

    async fn configure(
        &mut self,
        session: &mut Value,
        model: Option<&str>,
        effort: Effort,
    ) -> Result<()> {
        let session_id = session["sessionId"]
            .as_str()
            .or_else(|| session["session"]["id"].as_str())
            .context("ACP did not return a session ID.")?
            .to_owned();
        for (id, category, value) in [
            (10, "model", model.filter(|model| !model.is_empty())),
            (
                11,
                "thought_level",
                (effort != Effort::Off).then(|| effort.label()),
            ),
        ] {
            let Some(value) = value else { continue };
            if let Some(option) = config_option(session, category) {
                ensure!(
                    option_values(option)
                        .iter()
                        .any(|option| option["value"] == value),
                    "The agent does not support the selected {category}: {value}."
                );
                let config_id = option["id"]
                    .as_str()
                    .context("Invalid ACP config option.")?
                    .to_owned();
                let result = self
                    .call(
                        id,
                        "session/set_config_option",
                        json!({"sessionId":session_id, "configId":config_id, "value":value}),
                    )
                    .await?;
                ensure!(
                    result["configOptions"].is_array(),
                    "The agent did not confirm its selected options."
                );
                session["configOptions"] = result["configOptions"].clone();
                ensure!(
                    config_option(session, category)
                        .is_some_and(|option| option["currentValue"] == value),
                    "The agent did not apply the selected {category}."
                );
            } else if category == "model" && session["models"]["availableModels"].is_array() {
                ensure!(
                    session_models(session)
                        .iter()
                        .any(|model| model.id == value),
                    "The agent does not offer that model."
                );
                self.call(
                    id,
                    "session/set_model",
                    json!({"sessionId":session_id, "modelId":value}),
                )
                .await?;
                session["models"]["currentModelId"] = json!(value);
            } else {
                bail!(
                    "The agent does not expose a {category} selector. Use default or configure the agent itself."
                );
            }
        }
        Ok(())
    }

    async fn propose(
        &mut self,
        cwd: &Path,
        prompt: &str,
        model: Option<&str>,
        effort: Effort,
    ) -> Result<String> {
        let mut session = self.new_session(cwd).await?;
        self.configure(&mut session, model, effort).await?;
        let session_id = session["sessionId"]
            .as_str()
            .or_else(|| session["session"]["id"].as_str())
            .context("ACP did not return a session ID.")?
            .to_owned();
        self.send(json!({
            "jsonrpc":"2.0",
            "id":3,
            "method":"session/prompt",
            "params":{"sessionId":session_id,"prompt":[{"type":"text","text":prompt}]}
        }))
        .await?;
        let mut text = String::new();
        loop {
            let message = self.next().await?;
            if message.get("method") == Some(&Value::String("session/update".into())) {
                if let Some(chunk) = extract_acp_text(&message) {
                    text.push_str(&chunk);
                }
                continue;
            }
            if message.get("id") == Some(&json!(3)) {
                ensure!(message.get("error").is_none(), "ACP prompt failed.");
                if let Some(chunk) = message.get("result").and_then(extract_text_value) {
                    text.push_str(&chunk);
                }
                return ensure_nonempty(text, "ACP returned no text.");
            }
            if let Some(request_id) = message
                .get("id")
                .filter(|_| message.get("method").is_some())
            {
                self.send(json!({
                    "jsonrpc":"2.0",
                    "id":request_id,
                    "result":{"outcome":"cancelled"}
                }))
                .await?;
            }
        }
    }
}

fn ensure_nonempty(text: String, message: &'static str) -> Result<String> {
    ensure!(!text.trim().is_empty(), message);
    Ok(text)
}

/// Extract text from an ACP `session/update` notification.
pub fn extract_acp_text(message: &Value) -> Option<String> {
    let candidate = message
        .get("params")
        .and_then(|params| params.get("update").or_else(|| params.get("content")))
        .or_else(|| message.get("update").or_else(|| message.get("content")))
        .unwrap_or(message);
    extract_text_value(candidate)
}

/// Alias kept explicit for callers that deal in individual ACP chunks.
pub fn extract_acp_text_chunk(message: &Value) -> Option<String> {
    extract_acp_text(message)
}

fn extract_text_value(value: &Value) -> Option<String> {
    if let Some(text) = value.get("text").and_then(Value::as_str) {
        return Some(text.to_owned());
    }
    if let Some(content) = value.get("content") {
        return extract_text_value(content);
    }
    value.as_array().map(|items| {
        items
            .iter()
            .filter_map(extract_text_value)
            .collect::<String>()
    })
}

/// Extract one JSON proposal from plain, fenced or prose-wrapped output.
pub fn extract_json(output: &[u8]) -> Result<String> {
    ensure!(
        output.len() <= MAX_OUTPUT_BYTES,
        "The agent response exceeds the size limit."
    );
    let text = std::str::from_utf8(output).context("The agent response is not UTF-8.")?;
    let trimmed = text.trim();
    if let Some(value) = fenced_body(trimmed).and_then(parse_json_value) {
        return proposal_json(value);
    }
    if let Some(value) = parse_json_value(trimmed) {
        return proposal_json(value);
    }
    for (index, _) in text
        .char_indices()
        .filter(|(_, character)| *character == '{')
    {
        if let Some(value) = parse_json_value(&text[index..]) {
            return proposal_json(value);
        }
    }
    bail!("The agent response did not contain a JSON proposal.")
}

fn fenced_body(text: &str) -> Option<&str> {
    let body = text.strip_prefix("```")?;
    let body = body.strip_prefix("json").unwrap_or(body);
    let body = body
        .strip_prefix('\r')
        .or_else(|| body.strip_prefix('\n'))
        .unwrap_or(body);
    body.strip_suffix("```").map(str::trim)
}

fn parse_json_value(text: &str) -> Option<Value> {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    stream.next().and_then(Result::ok)
}

fn proposal_json(value: Value) -> Result<String> {
    ensure!(
        value.is_object(),
        "The agent JSON proposal must be an object."
    );
    Ok(value.to_string())
}

#[cfg(test)]
mod tests;
