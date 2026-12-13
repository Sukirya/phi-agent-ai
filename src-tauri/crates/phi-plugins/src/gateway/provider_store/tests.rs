use std::fs;

use super::file::backup_path;
use super::*;

struct SilentLog;

impl LogPort for SilentLog {
    fn info(&self, _msg: &str) {}
    fn warn(&self, _msg: &str) {}
    fn error(&self, _msg: &str) {}
}

fn silent_log() -> Arc<dyn LogPort> {
    Arc::new(SilentLog)
}

fn store(name: &str) -> ProviderStore {
    let dir = std::env::temp_dir().join(format!("phi-providers-{name}-{}", uuid::Uuid::new_v4()));
    ProviderStore::load(dir.join("providers.json"), silent_log())
}

fn input(name: &str) -> ProviderInput {
    ProviderInput {
        name: Some(name.to_string()),
        protocol: Some("openai_chat".to_string()),
        base_url: Some("https://example.com".to_string()),
        api_key: Some("env:PHI_TEST_KEY".to_string()),
        model: Some("test-model".to_string()),
        ..Default::default()
    }
}

#[test]
fn add_activate_and_persist() {
    let store = store("persist");
    let view = store.upsert(input("One")).unwrap();
    assert!(view.active);
    assert_eq!(view.protocol, "openai_chat");
    assert_eq!(view.key_hint.as_deref(), Some("env:PHI_TEST_KEY"));
    assert!(!view.key_hint.as_deref().unwrap().contains("sk-"));

    let reloaded = ProviderStore::load(store.path().to_path_buf(), silent_log());
    assert_eq!(reloaded.views().len(), 1);
    assert_eq!(reloaded.active_id(), Some(view.id));
}

#[test]
fn remove_active_moves_selection() {
    let store = store("remove");
    let first = store.upsert(input("One")).unwrap();
    let second = store.upsert(input("Two")).unwrap();
    assert!(first.active);
    assert!(store.remove(&first.id).unwrap());
    assert_eq!(store.active_id(), Some(second.id));
    assert!(!store.remove("missing").unwrap());
}

#[test]
fn update_keeps_secret_when_omitted_and_clears_on_empty() {
    let store = store("secret");
    let view = store.upsert(input("One")).unwrap();
    let updated = store
        .upsert(ProviderInput {
            id: Some(view.id.clone()),
            name: Some("Renamed".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(updated.name, "Renamed");
    assert_eq!(updated.key_hint.as_deref(), Some("env:PHI_TEST_KEY"));

    let cleared = store
        .upsert(ProviderInput {
            id: Some(view.id),
            api_key: Some(String::new()),
            ..Default::default()
        })
        .unwrap();
    assert!(cleared.key_hint.is_none());
}

#[test]
fn rejects_auth_headers_in_custom_headers() {
    let store = store("headers");
    let mut input = input("Bad");
    input.headers = Some(HashMap::from([(
        "Authorization".to_string(),
        "Bearer x".to_string(),
    )]));
    assert!(store.upsert(input).is_err());
}

#[test]
fn literal_secret_resolves_and_is_redacted() {
    let store = store("literal");
    let mut input = input("Literal");
    input.api_key = Some("sk-real-secret".to_string());
    let view = store.upsert(input).unwrap();
    assert_eq!(view.key_hint.as_deref(), Some("literal:***"));
    let resolved = store.resolve(&view.id).unwrap();
    assert_eq!(resolved.api_key.as_deref(), Some("sk-real-secret"));
}

#[test]
fn corrupt_primary_falls_back_to_the_backup() {
    let store = store("backup");
    let view = store.upsert(input("One")).unwrap();
    let path = store.path().to_path_buf();
    fs::copy(&path, backup_path(&path)).unwrap();
    fs::write(&path, b"{not json").unwrap();

    let reloaded = ProviderStore::load(path, silent_log());
    assert_eq!(reloaded.views().len(), 1);
    assert_eq!(reloaded.active_id(), Some(view.id));
}

#[test]
fn a_primary_model_is_kept_in_the_model_list() {
    let store = store("primary-list");
    let view = store.upsert(input("One")).unwrap();
    assert!(
        view.models.iter().any(|model| model.id == "test-model"),
        "the primary model must appear in the list: {:?}",
        view.models
            .iter()
            .map(|model| &model.id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn replacing_models_without_naming_a_primary_picks_the_first() {
    let store = store("primary-fallback");
    let view = store.upsert(input("One")).unwrap();
    let updated = store
        .upsert(ProviderInput {
            id: Some(view.id.clone()),
            models: Some(vec![
                ModelSpec::from_id("alpha"),
                ModelSpec::from_id("beta"),
            ]),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(updated.model, "alpha");
}

#[test]
fn fetched_models_merge_and_keep_existing_metadata() {
    let store = store("merge");
    let mut kept = ModelSpec::from_id("kept-model");
    kept.description = "do not lose".to_string();
    let view = store
        .upsert(ProviderInput {
            models: Some(vec![kept]),
            ..input("Merge")
        })
        .unwrap();

    store
        .mark_models(
            &view.id,
            vec!["new-model".to_string(), "kept-model".to_string()],
        )
        .unwrap();
    let after = store.view(&view.id).unwrap();
    let kept = after
        .models
        .iter()
        .find(|model| model.id == "kept-model")
        .unwrap();
    assert_eq!(kept.description, "do not lose");
    assert_eq!(
        after
            .models
            .iter()
            .filter(|model| model.id == "kept-model")
            .count(),
        1
    );
    let fetched = after
        .models
        .iter()
        .find(|model| model.id == "new-model")
        .unwrap();
    assert_eq!(fetched.source, "fetched");
}

#[test]
fn drafts_can_be_listed_but_not_used_for_calls() {
    let store = store("draft");
    let view = store
        .upsert(ProviderInput {
            model: Some(String::new()),
            api_key: Some("literal:test-key".to_string()),
            ..input("Draft")
        })
        .unwrap();
    assert!(view.model.is_empty());
    assert!(!view.active);
    assert!(store.resolve_for_listing(&view.id).is_ok());
    assert!(store.resolve(&view.id).is_err());
    assert!(store.set_active(&view.id).is_err());
}

#[test]
fn draft_provider_never_holds_the_active_slot() {
    let store = store("draft-active");
    let draft = store
        .upsert(ProviderInput {
            model: Some(String::new()),
            api_key: Some("literal:test-key".to_string()),
            ..input("Draft")
        })
        .unwrap();
    assert!(!draft.active);

    let valid = store.upsert(input("Valid")).unwrap();
    assert!(valid.active, "a usable provider must take the active slot");

    let reloaded = ProviderStore::load(store.path().to_path_buf(), silent_log());
    assert_eq!(reloaded.active_id(), Some(valid.id));
}
