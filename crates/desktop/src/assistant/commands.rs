use super::Assistant;
use pixelforge_ai::protocol::{Effort, Protocol};

pub(super) enum Command {
    New,
    Compact,
    Model(String),
    Effort(Effort),
    Protocol(Protocol),
    History,
    Resume(String),
    Help,
    Unknown(String),
}

pub(super) fn parse(input: &str) -> Option<Command> {
    let text = input.trim();
    let rest = text.strip_prefix('/')?;
    let (name, argument) = match rest.split_once(char::is_whitespace) {
        Some((name, argument)) => (name, argument.trim()),
        None => (rest, ""),
    };
    let command = match name.to_ascii_lowercase().as_str() {
        "new" | "reset" => Command::New,
        "compact" => Command::Compact,
        "model" => Command::Model(argument.to_owned()),
        "effort" => match Effort::parse(argument) {
            Ok(effort) => Command::Effort(effort),
            Err(_) => Command::Unknown(format!(
                "Unknown effort level. Use one of: {}.",
                Effort::ALL
                    .iter()
                    .map(|effort| effort.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        },
        "protocol" => match Protocol::parse(argument) {
            Ok(protocol) => Command::Protocol(protocol),
            Err(_) => Command::Unknown(format!(
                "Unknown protocol. Use one of: {}.",
                Protocol::ALL
                    .iter()
                    .map(|protocol| protocol.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        },
        "history" | "chats" => Command::History,
        "resume" | "open" => Command::Resume(argument.to_owned()),
        "help" | "?" => Command::Help,
        other => Command::Unknown(format!("Unknown command /{other}. Try /help.")),
    };
    Some(command)
}

const HELP: &str = "/new start a new conversation\n/compact keep only the latest turns\n/model <name> set the model\n/effort <level> set reasoning effort\n/protocol <chat|responses|messages> set the API protocol\n/history list saved conversations\n/resume <id> reopen a saved conversation\n/help show this list";

impl Assistant {
    pub(super) fn run_command(&mut self, command: Command) -> Option<String> {
        match command {
            Command::New => {
                self.chat.reset();
                self.log.clear();
                self.review = None;
                Some("Started a new conversation.".into())
            }
            Command::Compact => {
                let dropped = self.chat.compact();
                if dropped == 0 {
                    Some("Nothing to compact yet.".into())
                } else {
                    Some(format!(
                        "Kept the latest turns and dropped {dropped} older ones."
                    ))
                }
            }
            Command::Model(model) => {
                let model = model.trim();
                if model.is_empty() {
                    return Some(format!("Current model: {}", self.settings.model));
                }
                if model.chars().count() > 256 || model.contains(char::is_whitespace) {
                    return Some("Enter a single model name without spaces.".into());
                }
                self.settings.choose_model(model.to_owned());
                Some(format!("Model set to {model}."))
            }
            Command::Effort(effort) => {
                if !self.settings.available_efforts().contains(&effort) {
                    return Some("That effort is unavailable for this model. Load models and choose an available effort.".into());
                }
                self.settings.effort = effort;
                Some(format!("Effort set to {}.", effort.label()))
            }
            Command::Protocol(protocol) => {
                self.settings.protocol = protocol;
                self.settings.reset_connection();
                Some(format!("Protocol set to {}.", protocol.label()))
            }
            Command::History => {
                let ids = self.chat.list();
                if ids.is_empty() {
                    Some("No saved conversations yet.".into())
                } else {
                    let current = self.chat.id();
                    let listed: Vec<_> = ids
                        .iter()
                        .map(|id| {
                            if id == current {
                                format!("{id} (current)")
                            } else {
                                id.clone()
                            }
                        })
                        .collect();
                    Some(format!("Saved conversations: {}", listed.join(", ")))
                }
            }
            Command::Resume(id) => {
                let id = id.trim();
                if id.is_empty() {
                    return Some("Usage: /resume <id>. Use /history to list ids.".into());
                }
                match self.chat.resume(id) {
                    Ok(turns) => {
                        self.log.clear();
                        for turn in &turns {
                            let label = match turn.role {
                                pixelforge_ai::protocol::Role::User => "You",
                                pixelforge_ai::protocol::Role::Assistant => "Assistant",
                            };
                            self.message(label, turn.text.clone());
                        }
                        Some(format!("Resumed {id} with {} turns.", turns.len()))
                    }
                    Err(error) => Some(error),
                }
            }
            Command::Help => Some(HELP.into()),
            Command::Unknown(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests;
