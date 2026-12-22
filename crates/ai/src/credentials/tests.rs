use super::*;

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn keys_can_be_replaced_and_forgotten_in_a_mock_store() -> Result<()> {
    let entry =
        keyring::Entry::new_with_credential(Box::<keyring::mock::MockCredential>::default());
    assert_eq!(read_key(&entry)?, None);
    store_key(&entry, "first")?;
    assert_eq!(read_key(&entry)?.as_deref(), Some("first"));
    store_key(&entry, " second ")?;
    assert!(store_key(&entry, "invalid\nkey").is_err());
    assert_eq!(read_key(&entry)?.as_deref(), Some("second"));
    remove_key(&entry)?;
    remove_key(&entry)?;
    assert_eq!(read_key(&entry)?, None);
    Ok(())
}

#[test]
fn credentials_are_scoped_to_the_normalized_api_root() -> Result<()> {
    let target = target_name("https://Example.com:443/Team/")?;
    assert_eq!(target, target_name("https://example.com/Team")?);
    for other in [
        "https://example.com/team",
        "https://example.com:8080/Team",
        "https://other.com/Team",
    ] {
        assert!(!target.eq_ignore_ascii_case(&target_name(other)?));
    }
    assert!(target_name("http://example.com/v1").is_err());
    Ok(())
}
