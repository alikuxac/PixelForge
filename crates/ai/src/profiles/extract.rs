use super::{Kind, Profile};
use crate::providers::normalize_base_url;
use serde_json::Value;
use std::collections::HashSet;

const MAX_PROFILES: usize = 128;
const NATIVE: &str = "This provider uses an API PixelForge cannot call directly.";
const NO_URL: &str = "This provider needs an explicit API base URL.";

fn field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|name| value.get(name))
        .map(|value| value.as_str().unwrap_or_default())
}

fn endpoint(value: &Value) -> Option<&str> {
    [value, &value["settings"], &value["options"]]
        .into_iter()
        .find_map(|obj| {
            field(
                obj,
                &[
                    "baseURL",
                    "baseUrl",
                    "base_url",
                    "apiBase",
                    "api_base",
                    "openAiBaseUrl",
                ],
            )
        })
}

fn protocol(value: &Value) -> Option<&str> {
    field(value, &["wire_api", "protocol", "api", "package", "npm"])
}

fn valid_id(id: &str) -> bool {
    (1..=192).contains(&id.len())
        && id.bytes().any(|ch| ch.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b".-_:/@+~".contains(&ch))
        && !id.contains("//")
        && !id.starts_with("sk-")
}

fn base_url(raw: &str) -> Option<(String, Option<Kind>)> {
    if raw.len() > 2048
        || raw.contains(['$', '{', '}', '%', '@', '!', '\\'])
        || raw.chars().any(char::is_whitespace)
        || raw.split('/').any(|s| s.starts_with("sk-"))
    {
        return None;
    }
    let url = normalize_base_url(raw).ok()?;
    for (suffix, kind) in [
        ("/chat/completions", Kind::ChatCompletions),
        ("/responses", Kind::Responses),
        ("/messages", Kind::AnthropicMessages),
    ] {
        if let Some(root) = url.strip_suffix(suffix) {
            return Some((root.to_owned(), Some(kind)));
        }
    }
    Some((url, None))
}

fn default_endpoint(id: &str) -> Option<&'static str> {
    match id {
        "openai" => Some("https://api.openai.com/v1"),
        "openrouter" => Some("https://openrouter.ai/api/v1"),
        "kilo" | "kilocode" => Some("https://ai-gateway.kilo.ai/api/v1"),
        "ollama" => Some("http://127.0.0.1:11434/v1"),
        "lmstudio" => Some("http://127.0.0.1:1234/v1"),
        "vllm" => Some("http://127.0.0.1:8000/v1"),
        "anthropic" | "claude" => Some("https://api.anthropic.com/v1"),
        _ => None,
    }
}

fn classify(id: &str, api: Option<&str>) -> Kind {
    match api {
        Some(
            "openai-completions"
            | "openai-compatible"
            | "chat"
            | "chat-completions"
            | "@ai-sdk/openai-compatible"
            | "@openrouter/ai-sdk-provider"
            | "@opencode/ai/providers/openai-compatible"
            | "@opencode/ai/providers/openai/chat"
            | "@opencode/ai/providers/openrouter",
        ) => Kind::ChatCompletions,
        Some(
            "openai-responses"
            | "responses"
            | "@ai-sdk/openai"
            | "@opencode/ai/providers/openai/responses",
        ) => Kind::Responses,
        Some(
            "anthropic-messages"
            | "anthropic"
            | "messages"
            | "@ai-sdk/anthropic"
            | "@opencode/ai/providers/anthropic",
        ) => Kind::AnthropicMessages,
        Some(_) => Kind::Unsupported(NATIVE),
        None => match id {
            "anthropic" | "claude" => Kind::AnthropicMessages,
            "openai-responses" => Kind::Responses,
            "gemini" | "google" | "google-vertex" | "azure" | "bedrock" | "amazon-bedrock"
            | "github-copilot" => Kind::Unsupported(NATIVE),
            _ => Kind::ChatCompletions,
        },
    }
}

#[derive(Default)]
struct Profiles(Vec<Profile>);

impl Profiles {
    fn add(&mut self, provider: &str, model: Option<&str>, raw: Option<&str>, mut kind: Kind) {
        if self.0.len() == MAX_PROFILES
            || !valid_id(provider)
            || model.is_some_and(|id| !valid_id(id))
        {
            return;
        }
        let base_url = match raw {
            Some(raw) => match base_url(raw) {
                Some((url, hint)) => {
                    if kind == Kind::ChatCompletions
                        && let Some(hint) = hint
                    {
                        kind = hint;
                    }
                    url
                }
                None => return,
            },
            None => {
                if kind == Kind::ChatCompletions {
                    kind = Kind::Unsupported(NO_URL);
                }
                String::new()
            }
        };
        if model.is_none() && kind.protocol().is_none() {
            return;
        }
        let p = Profile {
            provider: provider.into(),
            model: model.unwrap_or_default().into(),
            base_url,
            kind,
        };
        if !self.0.contains(&p) {
            self.0.push(p);
        }
    }

    fn model(&mut self, id: &str, key: Option<&str>, provider: &Value, item: &Value) {
        if provider["disabled"] == true
            || item["disabled"] == true
            || provider["enabled"] == false
            || item["enabled"] == false
        {
            return;
        }
        let model = field(item, &["modelID", "id", "model"]).or(key);
        let overrides = &item["provider"];
        let api = field(overrides, &["npm"])
            .or_else(|| protocol(item))
            .or_else(|| protocol(provider));
        let canonical = provider["canonical"].as_str().unwrap_or(id);
        let url = field(overrides, &["api"])
            .or_else(|| endpoint(item))
            .or_else(|| endpoint(provider))
            .or_else(|| model.and_then(|_| default_endpoint(id)));
        let native_ollama = canonical == "ollama"
            && api.is_none()
            && !url.is_some_and(|url| url.trim_end_matches('/').ends_with("/v1"));
        let kind = if native_ollama {
            Kind::Unsupported(NATIVE)
        } else {
            classify(&canonical.to_ascii_lowercase(), api)
        };
        self.add(id, model, url, kind);
    }

    fn reference(&mut self, root: &Value, selector: &Value, allowed: &impl Fn(&str) -> bool) {
        let reference = match selector.as_str() {
            Some(key) => key.split('#').next().and_then(|s| s.split_once('/')),
            None => selector["providerID"]
                .as_str()
                .zip(field(selector, &["modelID", "model"])),
        };
        let Some((id, model)) = reference else {
            return;
        };
        if !allowed(id) || self.0.len() == MAX_PROFILES {
            return;
        }
        let provider = root["providers"].get(id).unwrap_or(&root["provider"][id]);
        let models = &provider["models"];
        let item = if let Some(items) = models.as_array() {
            items
                .iter()
                .find(|item| field(item, &["modelID", "id", "model"]) == Some(model))
                .unwrap_or(&Value::Null)
        } else {
            &models[model]
        };
        self.model(id, Some(model), provider, item);
    }

    fn record(&mut self, id: &str, value: &Value) {
        let model = field(
            value,
            &[
                "model",
                "modelID",
                "modelId",
                "model_id",
                "openAiModelId",
                "apiModelId",
            ],
        );
        if model.is_none()
            && (endpoint(value).is_none()
                || !match value.get("models") {
                    None => true,
                    Some(Value::Array(items)) => items.is_empty(),
                    Some(Value::Object(items)) => items.is_empty(),
                    _ => false,
                })
        {
            return;
        }
        self.model(id, model, value, &Value::Null);
    }

    fn generic(&mut self, value: &Value) {
        let id = field(value, &["provider", "apiProvider"]).unwrap_or("custom");
        self.record(id, value);
    }

    fn codex(&mut self, root: &Value) {
        let selected = root["profile"]
            .as_str()
            .map(|p| &root["profiles"][p])
            .unwrap_or(&Value::Null);
        let setting = |key: &str| {
            selected
                .get(key)
                .or_else(|| root.get(key))
                .and_then(Value::as_str)
        };
        let provider = setting("model_provider").unwrap_or("openai");
        let model = setting("model").unwrap_or("default");
        let url = endpoint(&root["model_providers"][provider]).or_else(|| {
            if provider == "openai" {
                setting("openai_base_url")
            } else {
                None
            }
        });
        self.add(provider, Some(model), url, Kind::CodexCli);
    }
}

pub(super) fn profiles(root: &Value, name: &str, directory: &str) -> Vec<Profile> {
    let mut result = Profiles::default();
    if name.ends_with(".toml")
        && (root.get("model_provider").is_some()
            || root.get("model_providers").is_some()
            || (name == "config.toml"
                && (directory == ".codex"
                    || (endpoint(root).is_none() && root.get("model").is_some()))))
    {
        result.codex(root);
        return result.0;
    }
    if matches!(directory, ".claude" | ".gemini") && name == "settings.json" {
        if directory == ".claude" {
            let url = root["env"]["ANTHROPIC_BASE_URL"]
                .as_str()
                .or(Some("https://api.anthropic.com/v1"));
            result.add(
                "anthropic",
                Some(root["model"].as_str().unwrap_or("default")),
                url,
                Kind::AnthropicMessages,
            );
        } else {
            result.add(
                "gemini",
                Some(root["model"]["name"].as_str().unwrap_or("default")),
                None,
                Kind::Unsupported(NATIVE),
            );
        }
        return result.0;
    }
    let map = root["providers"]
        .as_object()
        .or_else(|| root["provider"].as_object());
    let names = |key: &str| {
        root[key].as_array().map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .collect::<HashSet<_>>()
        })
    };
    let enabled = names("enabled_providers");
    let disabled = names("disabled_providers").unwrap_or_default();
    let allowed =
        |id: &str| !disabled.contains(id) && enabled.as_ref().is_none_or(|ids| ids.contains(id));
    if map.is_some() || (endpoint(root).is_none() && root["provider"].is_null()) {
        for key in ["model", "small_model"] {
            result.reference(root, &root[key], &allowed);
        }
        for key in ["agent", "agents", "command", "commands"] {
            if let Some(entries) = root[key].as_object() {
                for entry in entries.values() {
                    if entry["disable"] != true
                        && entry["disabled"] != true
                        && entry["enabled"] != false
                    {
                        result.reference(root, &entry["model"], &allowed);
                    }
                }
            }
        }
    } else {
        result.generic(root);
    }
    if let Some(providers) = map {
        for (id, provider) in providers {
            if !allowed(id) {
                continue;
            }
            match &provider["models"] {
                Value::Object(models) if !models.is_empty() => {
                    for (key, item) in models {
                        result.model(id, Some(key), provider, item);
                    }
                }
                Value::Array(models) if !models.is_empty() => {
                    for item in models {
                        result.model(id, Some(item.as_str().unwrap_or_default()), provider, item);
                    }
                }
                _ if !result.0.iter().any(|p| p.provider == *id) => result.record(id, provider),
                _ => (),
            }
        }
    }
    if let Some(configs) = root["apiConfigs"].as_object() {
        for record in configs.values() {
            result.generic(record);
        }
    }
    if let Some(models) = root["models"].as_array().or_else(|| root.as_array()) {
        for item in models {
            result.generic(item);
        }
    }
    result.0
}
