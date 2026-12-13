use super::*;
use crate::state::OpenMenu;
use me_asset::{AssetMeta, ImporterKind};

fn rendered_asset(ui: &mut PreviewUi) -> String {
    let tree = ui.tree();
    tree.iter()
        .find(|(_, node)| node.name.starts_with("AudioClip_Asset_")
            && matches!(node.kind, WidgetKind::Button { .. }))
        .expect("an indexed audio asset on this page").1.name.clone()
}

#[test]
fn audit_route_audio_rebind_pages_reject_stale_rows_and_undo_missing_clip() {
    let mut ui = PreviewUi::new();
    let target = ui.state.inspected_entity().unwrap();
    let missing = AudioClipRef::Asset {
        guid: AssetGuid::from_hash(b"lost"),
        path: "assets/lost.wav".into(),
    };
    ui.app.world.get_mut::<AudioSource>(target).unwrap().clip = missing;
    let source = |ui: &PreviewUi| me_scene::SerializedAudioSource::from(
        ui.app.world.get::<AudioSource>(target).unwrap()
    );
    let before = source(&ui);
    let path = ui.wav();
    let imported = host(&ui.app).unwrap().import(&mut ui.app, &ui.project.0, &path, None).unwrap();
    for index in 0..16 {
        let rel = format!("assets/00-{index:02}.wav");
        let file = ui.project.0.join(&rel);
        wav(&file, 512);
        AssetMeta::for_path(&rel, ImporterKind::Audio).write(&file).unwrap();
    }
    ui.state.request_asset_refresh(&mut ui.app);
    let history_before = history(&ui.app);
    ui.click("AudioRebindClipBtn");
    assert_eq!(ui.state.open_menu, OpenMenu::AudioClipPick);
    let first = rendered_asset(&mut ui);
    ui.click("AudioClipPageNextBtn");
    assert_eq!(ui.state.audio.page, 1);
    let last = rendered_asset(&mut ui);
    action(&first, &mut ui.state, &mut ui.app);
    ui.click("AudioClipPagePrevBtn");
    assert_eq!(ui.state.audio.page, 0);
    ui.click("AudioClipPageNextBtn");
    let current = rendered_asset(&mut ui);
    assert_ne!(current, last);
    action(&last, &mut ui.state, &mut ui.app);
    ui.state.request_asset_refresh(&mut ui.app);
    action(&current, &mut ui.state, &mut ui.app);
    assert_eq!(source(&ui), before);
    assert_eq!(history(&ui.app), history_before);

    let fresh = rendered_asset(&mut ui);
    assert_ne!(fresh, current);
    ui.click(&fresh);
    let mut after = before.clone();
    after.clip = AudioClipRef::Asset { guid: imported.guid, path: "assets/audition.wav".into() };
    assert_eq!(source(&ui), after);
    assert!(!is_button(&ui.tree(), "AudioRebindClipBtn"));
    assert_eq!(history(&ui.app), history_before + 1);
    ui.state.undo(&mut ui.app).unwrap();
    assert_eq!(source(&ui), before);
    assert!(is_button(&ui.tree(), "AudioRebindClipBtn"));
    ui.state.redo(&mut ui.app).unwrap();
    assert_eq!(source(&ui), after);

    ui.click("AudioClipPickBtn");
    let old_row = rendered_asset(&mut ui);
    let other = ui.app.world.spawn(AudioSource::default()).id();
    ui.state.select_entity(Some(other), &ui.app);
    action(&old_row, &mut ui.state, &mut ui.app);
    assert_eq!(ui.app.world.get::<AudioSource>(other).unwrap().clip, AudioClipRef::None);
    assert_eq!(source(&ui), after);
    assert_eq!(history(&ui.app), history_before + 1);
}
