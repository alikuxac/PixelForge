use super::*;

#[test]
fn remembered_metadata_is_validated_and_excludes_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("PixelForge/connection.json");
    let settings = Settings {
        base_url: "https://example.org/v1/".into(),
        model: "pixel".into(),
        key_input: "example-only".into(),
        ..Settings::default()
    };
    save(&path, &settings.base_url, &settings.model).unwrap();
    let contents: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        contents,
        json!({"base_url":"https://example.org/v1", "model":"pixel"})
    );
    assert!(save(&path, "https://example.org/v1?token=example-only", "other").is_err());
    let mut restored = Settings::default();
    restored.restore_from(&path);
    assert!(restored.compatible && restored.connection.saved);
    assert!(restored.key_input.is_empty() && restored.listing.is_none());
    assert_eq!(restored.model, "pixel");
    fs::write(
        &path,
        r#"{"base_url":"http://remote.invalid", "model":"remote"}"#,
    )
    .unwrap();
    let mut rejected = Settings::default();
    rejected.restore_from(&path);
    assert!(!rejected.compatible && !rejected.connection.status.is_empty());
}
