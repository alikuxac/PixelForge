use super::*;
use serde_json::json;

fn fixture(path: &str, content: &str) -> Result<Vec<Profile>> {
    let temp = tempfile::tempdir()?;
    let file = temp.path().join(path);
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(&file, content)?;
    load(&file)
}

#[test]
fn discover_checks_known_names_only_even_if_contents_are_invalid() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    for name in [
        "configs/kilo/kilo.jsonc",
        "configs/opencode/opencode.json",
        "cli/config.toml",
        "cli/auth.json",
        ".pi/agent/models.json",
        ".continue/config.json",
        ".claude/settings.json",
        ".gemini/settings.json",
        "other/config.json",
    ] {
        let file = home.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "malformed").unwrap();
    }
    let entries = sources(home, Some(home.join("configs")), Some(home.join("cli")));
    assert_eq!(
        entries.iter().map(|s| s.agent).collect::<Vec<_>>(),
        [
            "Kilo Code",
            "OpenCode",
            "Codex",
            "Pi",
            "Continue",
            "Claude Code",
            "Gemini CLI"
        ]
    );
}

#[test]
fn kilo_jsonc_prefers_the_active_model_and_never_exports_keys() {
    let profiles = fixture(
        "kilo.jsonc",
        r#"{
        // provider-level URL with an embedded double slash
        "provider": {"studio": {
            "npm": "@ai-sdk/openai-compatible",
            "options": { "baseURL": "https://example.org/v1/", "apiKey": "secret-fixture" },
            "models": { "another": {}, "upstream/active": {}, }, /* trailing comma */
        }},
        "model": "studio/upstream/active",
        "agent": { "draw": {"model":"kilo/vendor/coder:free"} },
    }"#,
    )
    .unwrap();
    assert_eq!(profiles.len(), 3);
    assert_eq!(profiles[0].model, "upstream/active");
    assert_eq!(profiles[0].base_url, "https://example.org/v1");
    assert_eq!(profiles[1].model, "vendor/coder:free");
    assert_eq!(profiles[1].base_url, "https://ai-gateway.kilo.ai/api/v1");
    assert!(profiles.iter().all(|p| p.kind == Kind::ChatCompletions));
    assert!(!format!("{profiles:?}").contains("secret-fixture"));
}

#[test]
fn opencode_resolves_model_aliases_and_flags_native_packages() {
    let profiles = fixture(
        "opencode.json",
        r#"{
        "model":"studio/paint",
        "providers": {
            "studio": {
                "package":"@opencode/ai/providers/openai-compatible",
                "settings":{"baseURL":"http://localhost:1234/v1"},
                "models":{
                    "paint":{"modelID":"studio-v1"},
                    "native":{"package":"@opencode/ai/providers/openai/responses"}
                }
            },
            "anthropic": {"models":{"claude":{}}}
        }
    }"#,
    )
    .unwrap();
    assert_eq!(profiles.len(), 3);
    assert_eq!(profiles[0].model, "studio-v1");
    assert_eq!(profiles[0].kind, Kind::ChatCompletions);
    assert_eq!(profiles[1].kind, Kind::Responses);
    assert_eq!(profiles[2].kind, Kind::AnthropicMessages);
}

#[test]
fn codex_uses_the_cli_for_responses_and_ignores_auth_commands() {
    let profiles = fixture(
        "config.toml",
        r#"
        model = "base"
        profile = "selected"
        [profiles.selected]
        model = "chosen"
        model_provider = "gateway"
        [model_providers.gateway]
        base_url = "https://example.org/v1"
        wire_api = "responses"
        [model_providers.gateway.auth]
        command = "unused-fixture"
    "#,
    )
    .unwrap();
    assert_eq!(
        profiles,
        [Profile {
            provider: "gateway".into(),
            model: "chosen".into(),
            base_url: "https://example.org/v1".into(),
            kind: Kind::CodexCli
        }]
    );
}

#[test]
fn pi_model_api_overrides_and_continue_arrays() {
    let profiles = fixture(
        "models.json",
        r#"{"providers":{"local":{
        "baseUrl":"http://127.0.0.1:11434/v1", "api":"openai-completions", "apiKey":"!unused",
        "models":[{"id":"test:7b"},{"id":"other","api":"anthropic-messages"}]
    }}}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].kind, Kind::ChatCompletions);
    assert_eq!(profiles[1].kind, Kind::AnthropicMessages);
    let profiles = fixture(".continue/config.json",r#"{"models":[{"provider":"openai","model":"sample","apiBase":"http://localhost:10000/v1"}]}"#).unwrap();
    assert_eq!(profiles[0].base_url, "http://localhost:10000/v1");
    assert_eq!(profiles[0].model, "sample");
}

#[test]
fn claude_settings_use_messages_and_gemini_stays_unavailable() {
    let profiles = fixture(".claude/settings.json", r#"{"model":"opus"}"#).unwrap();
    assert_eq!(profiles[0].kind, Kind::AnthropicMessages);
    assert_eq!(profiles[0].base_url, "https://api.anthropic.com/v1");
    let profiles = fixture(
        ".claude/settings.json",
        r#"{"model":"opus","env":{"ANTHROPIC_BASE_URL":"https://example.org/v1"}}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].base_url, "https://example.org/v1");
    let profiles = fixture(".gemini/settings.json", r#"{"model":{"name":"gemini"}}"#).unwrap();
    assert!(matches!(profiles[0].kind, Kind::Unsupported(_)));
    assert!(profiles[0].base_url.is_empty());
}

#[test]
fn manual_toml_and_json_normalize_literal_api_roots() {
    let toml = fixture(
        "provider.toml",
        "provider='test'\nmodel='fast'\nbase_url='https://example.org/v1/chat/completions'",
    )
    .unwrap();
    let json = fixture("foo.JSON", "\u{feff}{\"provider\":\"test\",\"model\":\"fast\",\"baseUrl\":\"https://example.org/v1/\"}").unwrap();
    assert_eq!(toml, json);
    assert_eq!(toml[0].kind, Kind::ChatCompletions);
    assert_eq!(toml[0].base_url, "https://example.org/v1");
}

#[test]
fn ignores_interpolation_and_refuses_unsafe_urls_without_echoing_source() {
    for url in [
        "http://example.org",
        "https://user:fixture@example.org",
        "https://example.org/?key=fixture",
        "https://example.org/#fixture",
        "{env:INPUT}",
        "https://example.org/$INPUT",
        "https://example.org/{file:test}",
        "https://example.org/sk-fixture",
    ] {
        let input = json!({"provider":"openai", "model":"test", "baseURL":url});
        let err = fixture("data.json", &input.to_string()).unwrap_err();
        assert!(!format!("{err:?}").contains("fixture"));
    }
    for model in [
        "",
        "untrusted\nline",
        "{file:model}",
        "$(command)",
        "sk-fixture",
    ] {
        let input = json!({"provider":"openai", "model":model});
        assert!(fixture("data.json", &input.to_string()).is_err());
    }
}

#[test]
fn skips_disabled_entries_and_blocks_native_urls_and_inherited_protocols() {
    let profiles = fixture("opencode.jsonc", r#"{
        "providers": {
            "disabled": {"disabled":true, "models":{"hidden":{}}},
            "native": {"canonical":"anthropic", "settings":{"baseURL":"https://example.org/v1"}, "models":{"opus":{}}},
            "other": {"settings":{"baseURL":"https://example.org/v1/responses"}, "models":{"answer":{}, "skip":{"enabled":false}}}
        }
    }"#).unwrap();
    assert_eq!(profiles.len(), 2);
    assert_eq!(profiles[0].kind, Kind::AnthropicMessages);
    assert_eq!(profiles[1].kind, Kind::Responses);
}

#[test]
fn agent_and_command_selectors_keep_model_ids_and_strip_variants() {
    let profiles = fixture(
        "opencode.json",
        r#"{
        "model":{"providerID":"ollama","model":"llama3:8b"},
        "agents":{"one":{"model":"lmstudio/local/paint#fast"}},
        "commands":{"test":{"model":"vllm/upstream/test"}}
    }"#,
    )
    .unwrap();
    assert_eq!(profiles[0].base_url, "http://127.0.0.1:11434/v1");
    assert_eq!(profiles[1].model, "local/paint");
    assert_eq!(profiles[2].model, "upstream/test");
    assert!(profiles.iter().all(|p| p.kind == Kind::ChatCompletions));
}

#[test]
fn referenced_array_models_respect_overrides_and_disabled_entries() {
    let profiles = fixture(
        "models.json",
        r#"{
        "model":{"providerID":"studio","modelID":"native"},
        "small_model":"studio/hidden",
        "providers":{"studio":{
            "baseURL":"https://example.org/v1",
            "models":[{"id":"regular"},{"id":"hidden","disabled":true},
                      {"id":"native","api":"anthropic-messages"}]
        }}
    }"#,
    )
    .unwrap();
    assert_eq!(profiles.len(), 2);
    assert_eq!(profiles[0].model, "native");
    assert_eq!(profiles[0].kind, Kind::AnthropicMessages);
    assert_eq!(profiles[1].model, "regular");
}

#[test]
fn provider_filters_apply_to_both_references_and_declared_models() {
    let profiles = fixture(
        "opencode.json",
        r#"{
        "model": "openai/hidden",
        "small_model": "openrouter/hidden",
        "disabled_providers": ["openai"],
        "enabled_providers": ["openai", "lmstudio"],
        "provider": {
            "lmstudio": {"models":{"active":{}}},
            "openai": {"models":{"hidden":{}}},
            "openrouter": {"models":{"hidden":{}}}
        }
    }"#,
    )
    .unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].model, "active");
}

#[test]
fn literal_endpoints_can_be_imported_before_choosing_a_model() {
    for (file, input, provider) in [
        (
            "settings.json",
            r#"{"baseURL":"https://example.org/v1/"}"#,
            "custom",
        ),
        (
            "provider.toml",
            "provider='studio'\nbase_url='https://example.org/v1'",
            "studio",
        ),
        (
            "kilo.jsonc",
            r#"{"provider":{"studio":{"options":{"baseURL":"https://example.org/v1"}}}}"#,
            "studio",
        ),
        (
            "pi.json",
            r#"{"providers":{"studio":{"baseUrl":"https://example.org/v1","models":[]}}}"#,
            "studio",
        ),
    ] {
        let profiles = fixture(file, input).unwrap();
        assert_eq!(
            profiles,
            [Profile {
                provider: provider.into(),
                model: String::new(),
                base_url: "https://example.org/v1".into(),
                kind: Kind::ChatCompletions,
            }]
        );
    }
    let referenced = fixture(
        "kilo.json",
        r#"{"model":"studio/active","provider":{"studio":{"baseURL":"https://example.org/v1"}}}"#,
    )
    .unwrap();
    assert_eq!(referenced.len(), 1);
    assert_eq!(referenced[0].model, "active");
}

#[test]
fn model_discovery_never_substitutes_for_invalid_or_disabled_entries() {
    for value in [
        json!({"model":""}),
        json!({"modelId":null}),
        json!({"model":"{env:MODEL}"}),
        json!({"model":"sk-private"}),
        json!({"enabled":false}),
        json!({"disabled":true}),
        json!({"models":[{"id":"hidden","disabled":true}]}),
        json!({"models":[{"id":""}]}),
        json!({"models":null}),
        json!({"api":"bedrock-converse"}),
    ] {
        let mut entry = value;
        entry["baseURL"] = json!("https://example.org/v1");
        assert!(
            fixture("settings.json", &entry.to_string()).is_err(),
            "{entry}"
        );
        let map = json!({"providers":{"studio":entry}});
        assert!(fixture("settings.json", &map.to_string()).is_err(), "{map}");
    }
    for entry in [
        json!({"provider":"openai"}),
        json!({"baseURL":"https://example.org/sk-private"}),
        json!({"baseURL":"https://example.org/{env:INPUT}"}),
        json!({"baseURL":"https://example.org/?token=private"}),
    ] {
        assert!(
            fixture("settings.json", &entry.to_string()).is_err(),
            "{entry}"
        );
    }
}

#[test]
fn native_endpoints_are_classified_by_suffix_and_protocol() {
    let profiles = fixture(
        "settings.json",
        r#"{"baseURL":"https://example.org/v1/messages"}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].kind, Kind::AnthropicMessages);
    let profiles = fixture(
        "settings.json",
        r#"{"baseURL":"https://example.org/v1/responses"}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].kind, Kind::Responses);
    let profiles = fixture(
        "settings.json",
        r#"{"provider":"anthropic","baseURL":"https://example.org/v1","model":"claude"}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].kind, Kind::AnthropicMessages);
    let profiles = fixture(
        "settings.json",
        r#"{"api":"openai-responses","baseURL":"https://example.org/v1","model":"gpt"}"#,
    )
    .unwrap();
    assert_eq!(profiles[0].kind, Kind::Responses);
    let profiles = fixture("settings.json", r#"{"provider":"openai","model":"gpt"}"#).unwrap();
    assert_eq!(profiles[0].kind, Kind::ChatCompletions);
}

#[test]
fn legacy_kilo_exports_import_only_model_and_endpoint_metadata() {
    let profiles = fixture("kilo.json", r#"{"apiConfigs":{
        "Work":{"apiProvider":"openai","openAiBaseUrl":"https://example.org/v1", "openAiModelId":"vendor/pixel", "openAiApiKey":"private-fixture"},
        "Local":{"apiProvider":"openai","openAiBaseUrl":"http://localhost:8080/v1"},
        "Invalid":{"apiProvider":"openai","openAiBaseUrl":"https://example.org/v1", "openAiModelId":""}
    }}"#).unwrap();
    assert_eq!(profiles.len(), 2);
    assert_eq!(profiles[0].model, "vendor/pixel");
    assert_eq!(profiles[1].base_url, "http://localhost:8080/v1");
    assert!(profiles[1].model.is_empty());
    assert!(!format!("{profiles:?}").contains("private-fixture"));
}

#[test]
fn malformed_large_and_credential_files_are_rejected_safely() {
    for (name, text) in [
        ("config.toml", "apiKey = secret-fixture"),
        ("config.jsonc", "{secret-fixture"),
        ("SECRETS.toml", "provider='openai'\nmodel='secret-fixture'"),
        (
            "tokens.jsonc",
            r#"{"provider":"openai", "model":"secret-fixture"}"#,
        ),
        (
            "auth.json",
            r#"{"provider":"openai", "model":"secret-fixture"}"#,
        ),
    ] {
        let err = fixture(name, text).unwrap_err();
        assert!(!format!("{err:?}").contains("secret-fixture"));
    }
    assert!(
        fixture("data.json", &" ".repeat(MAX_BYTES as usize + 1))
            .unwrap_err()
            .to_string()
            .contains("1 MiB")
    );
}
