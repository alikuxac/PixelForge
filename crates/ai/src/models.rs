use crate::protocol::Effort;

/// A provider-advertised model. `efforts` is authoritative when present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub description: String,
    pub efforts: Option<Vec<Effort>>,
}

impl Model {
    pub fn supports(&self, effort: Effort) -> bool {
        effort == Effort::Off
            || self
                .efforts
                .as_ref()
                .is_none_or(|levels| levels.contains(&effort))
    }
}

impl From<String> for Model {
    fn from(id: String) -> Self {
        Self {
            name: id.clone(),
            id,
            description: String::new(),
            efforts: None,
        }
    }
}

impl From<&str> for Model {
    fn from(id: &str) -> Self {
        id.to_owned().into()
    }
}
