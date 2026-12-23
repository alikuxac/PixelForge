use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    #[default]
    ChatCompletions,
    Responses,
    AnthropicMessages,
}

impl Protocol {
    pub const ALL: [Self; 3] = [
        Self::ChatCompletions,
        Self::Responses,
        Self::AnthropicMessages,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ChatCompletions => "Chat Completions",
            Self::Responses => "Responses",
            Self::AnthropicMessages => "Anthropic Messages",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::ChatCompletions | Self::Responses => "https://api.openai.com/v1",
            Self::AnthropicMessages => "https://api.anthropic.com/v1",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::ChatCompletions => "/chat/completions",
            Self::Responses => "/responses",
            Self::AnthropicMessages => "/messages",
        }
    }

    pub fn endpoint(self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        let suffix = self.suffix();
        let root = base.strip_suffix(suffix).unwrap_or(base);
        format!("{root}{suffix}")
    }

    pub fn models_endpoint(self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        let root = base
            .strip_suffix(self.suffix())
            .unwrap_or(base)
            .trim_end_matches('/');
        format!("{root}/models")
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "chat" | "chat-completions" | "chat_completions" => Ok(Self::ChatCompletions),
            "responses" | "response" => Ok(Self::Responses),
            "messages" | "anthropic" | "anthropic-messages" | "anthropic_messages" => {
                Ok(Self::AnthropicMessages)
            }
            _ => bail!("Unknown API protocol"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Off,
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 8] = [
        Self::Off,
        Self::None,
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "default",
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "default" => Ok(Self::Off),
            "none" => Ok(Self::None),
            "minimal" => Ok(Self::Minimal),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "xhigh" => Ok(Self::XHigh),
            "max" => Ok(Self::Max),
            _ => bail!("Unknown effort level"),
        }
    }

    pub fn wire(self, protocol: Protocol) -> Option<&'static str> {
        match (protocol, self) {
            (_, Self::Off) => None,
            (Protocol::AnthropicMessages, Self::Minimal) => Some("low"),
            (_, effort) => Some(effort.label()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub role: Role,
    pub text: String,
}

impl Turn {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            text: text.into(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            text: text.into(),
        }
    }
}

#[cfg(test)]
mod tests;
