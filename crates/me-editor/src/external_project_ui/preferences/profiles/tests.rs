use super::*;
use std::sync::mpsc::{self, Sender};

fn draft(prefs: &mut Preferences, endpoint: &str, model: &str, key: &str) {
    prefs.field("PrefEndpoint").unwrap().0.push_str(endpoint);
    prefs.field("PrefModel").unwrap().0.push_str(model);
    prefs.field("PrefApiKey").unwrap().0.push_str(key);
}

fn pending(prefs: &mut Preferences) -> Sender<Result<String, String>> {
    let (send, receive) = mpsc::channel();
    prefs.start_probe(|_| Ok(Box::new(move || receive.try_recv().ok()))).unwrap();
    send
}

#[test]
fn legacy_profile_migrates_and_serializes_without_legacy_field() {
    let mut saved: Saved = ron::from_str(r#"(slate:true,autosave:120,shortcuts:[Some('M'),None,None],copilot:Some((endpoint:"https://api.example/v1",model:"legacy")))"#).unwrap();
    migrate(&mut saved);
    assert_eq!(saved.copilot_active, Some(1));
    assert_eq!(saved.copilot_profiles[0].model, "legacy");
    assert!(saved.slate && saved.autosave == 120 && saved.shortcuts[0] == Some('M'));
    let text = ron::to_string(&saved).unwrap();
    assert!(!text.contains("copilot:"));
    let mut loaded: Saved = ron::from_str(&text).unwrap();
    migrate(&mut loaded);
    assert_eq!(loaded.copilot_profiles.len(), 1);
    assert_eq!(loaded.copilot_active, Some(1));
}

#[test]
fn connection_test_waits_for_completion_and_discards_response_body() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "ephemeral");
    let send = pending(&mut prefs);
    assert!(prefs.copilot_probe_status().1);
    assert!(!prefs.tick_probe());
    send.send(Ok("untrusted response".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection succeeded.", false));
    assert!(!prefs.tick_probe());

    let send = pending(&mut prefs);
    send.send(Err("private response data".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection failed. Check API settings.", false));
    assert!(prefs.saved.copilot_profiles.is_empty());
    assert_eq!(prefs.key_draft, "ephemeral");
}

#[test]
fn connection_test_shows_fixed_http_and_timeout_hints() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "");
    for (code, expected) in [
        (401, "Enter an API key and test again."), (403, "Access denied. Check model permissions."),
        (404, "Check the API endpoint and model ID."), (429, "Rate limited. Try again later."),
        (503, "Model service failed. Try again later."), (418, "Connection failed. Check API settings."),
    ] {
        let send = pending(&mut prefs);
        send.send(Err(format!("The model API returned HTTP {code}. Upstream private body."))).unwrap();
        assert!(prefs.tick_probe());
        assert_eq!(prefs.copilot_probe_status(), (expected, false));
    }
    prefs.field("PrefApiKey").unwrap().0.push_str("session-fixture");
    let send = pending(&mut prefs);
    send.send(Err("The model API returned HTTP 401. Upstream private body.".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("API key rejected. Replace it and retry.", false));
    let send = pending(&mut prefs);
    send.send(Err("The model request timed out.".into())).unwrap();
    assert!(prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("Connection test timed out.", false));
}

#[test]
fn connection_test_discards_cancelled_and_edited_draft_replies() {
    let mut prefs = Preferences::default();
    draft(&mut prefs, "https://api.example/v1", "model", "ephemeral");
    let old = pending(&mut prefs);
    prefs.field("PrefModel").unwrap().0.push('2');
    assert!(old.send(Ok("stale".into())).is_err());
    assert!(!prefs.tick_probe());
    assert_eq!(prefs.copilot_probe_status(), ("", false));

    let cancelled = pending(&mut prefs);
    prefs.cancel_copilot_probe();
    assert!(cancelled.send(Ok("cancelled".into())).is_err());
    let closed = pending(&mut prefs);
    prefs.end();
    assert!(closed.send(Err("closed".into())).is_err());
    assert!(!prefs.tick_probe());
    assert!(prefs.key_draft.is_empty());
}
