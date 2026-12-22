use crate::compatible::normalize_base_url;
use anyhow::{Result, anyhow};

#[cfg(any(windows, target_os = "macos", test))]
fn target_name(base_url: &str) -> Result<String> {
    use std::fmt::Write;

    let mut target = String::from("PixelForge/OpenAI/");
    for byte in normalize_base_url(base_url)?.bytes() {
        write!(target, "{byte:02x}")?;
    }
    Ok(target)
}

#[cfg(target_os = "macos")]
fn entry(base_url: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(&target_name(base_url)?, "API key")
        .map_err(|_| anyhow!("Could not open macOS Keychain"))
}

#[cfg(windows)]
fn entry(base_url: &str) -> Result<keyring::Entry> {
    keyring::Entry::new_with_target(&target_name(base_url)?, "PixelForge", "API key")
        .map_err(|_| anyhow!("Could not open Windows Credential Manager"))
}

#[cfg(any(windows, target_os = "macos"))]
pub fn save(base_url: &str, key: &str) -> Result<()> {
    store_key(&entry(base_url)?, key)
}

#[cfg(any(windows, target_os = "macos"))]
fn store_key(entry: &keyring::Entry, key: &str) -> Result<()> {
    entry
        .set_password(crate::compatible::validate_key(key)?)
        .map_err(|_| anyhow!("Could not save the API key in the system credential store"))
}

#[cfg(any(windows, target_os = "macos"))]
pub fn load(base_url: &str) -> Result<Option<String>> {
    read_key(&entry(base_url)?)
}

#[cfg(any(windows, target_os = "macos"))]
fn read_key(entry: &keyring::Entry) -> Result<Option<String>> {
    match entry.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(anyhow!(
            "Could not read the API key from the system credential store"
        )),
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub fn delete(base_url: &str) -> Result<()> {
    remove_key(&entry(base_url)?)
}

#[cfg(any(windows, target_os = "macos"))]
fn remove_key(entry: &keyring::Entry) -> Result<()> {
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(anyhow!(
            "Could not remove the API key from the system credential store"
        )),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn save(_base_url: &str, _key: &str) -> Result<()> {
    Err(anyhow!("Saving API keys requires Windows or macOS"))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn load(base_url: &str) -> Result<Option<String>> {
    normalize_base_url(base_url)?;
    Ok(None)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn delete(_base_url: &str) -> Result<()> {
    Err(anyhow!("Removing saved API keys requires Windows or macOS"))
}

#[cfg(test)]
mod tests;
