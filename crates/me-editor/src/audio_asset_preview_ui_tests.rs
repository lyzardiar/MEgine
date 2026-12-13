use super::*;
use crate::{
    asset_db::file_actions::FILE_MANAGER_COMMANDS,
    controls::{EditorInputController, hover_name},
    keyboard::EditorKeyInput,
    workspace::{find_rect, layout_published_workspace},
};
use me_ui::{UiTree, WidgetKind, dock::{DockNode, DockTab, SplitAxis}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

struct PreviewUi {
    state: EditorState,
    app: App,
    controls: EditorInputController,
    project: Project,
}

impl PreviewUi {
    fn new() -> Self {
        let (project, mut state, mut app, _) = setup();
        let tabs = |id, name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, name, true)], active: 0 });
        state.dock.main = DockNode::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.68,
            first: Box::new(DockNode::Split {
                axis: SplitAxis::Vertical, ratio: 0.42,
                first: tabs("project", "Project"), second: tabs("audio_mixer", "Audio Mixer"),
            }),
            second: tabs("inspector", "Inspector"),
        };
        state.show_activity_bar = false;
        state.game_maximize_on_play = false;
        state.project_zoom = crate::project_panel::ZOOM_MIN;
        state.open_folder(project.0.join("assets"));
        // Use the native Inspector's loader and the test app's deterministic audio backend.
        production::install(&mut app, false);
        Self { state, app, controls: EditorInputController::default(), project }
    }

    fn tree(&mut self) -> UiTree {
        layout_published_workspace(&mut self.app, &self.state, 1280.0, 850.0)
    }

    fn point(tree: &UiTree, id: &str) -> [f32; 2] {
        let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(tree, point[0], point[1]), id, "covered {id}");
        point
    }

    fn pointer(&mut self, tree: &UiTree, [x, y]: [f32; 2], phase: ElementState) {
        self.controls.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        self.controls.handle_mouse_button(MouseButton::Left, phase, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let point = Self::point(&tree, id);
        self.pointer(&tree, point, ElementState::Pressed);
        self.pointer(&tree, point, ElementState::Released);
    }

    fn select(&mut self, path: &Path) {
        let index = self.state.project_items().iter().position(|entry| entry.path == path).unwrap();
        self.click(&format!("ProjItem_{index}"));
        assert_eq!(self.state.selected_asset.as_deref(), Some(path));
        finish_native_inspection(&mut self.state, &mut self.app);
    }

    fn key(&mut self, code: KeyCode) {
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state, &mut self.app, None);
        }
    }

    fn wav(&self) -> PathBuf {
        let path = self.project.0.join("assets/audition.wav");
        wav(&path, 24_000);
        let mut meta = me_asset::AssetMeta::for_path("assets/audition.wav", me_asset::ImporterKind::Audio);
        meta.audio.load_type = me_asset::AudioLoadType::Streaming;
        meta.write(&path).unwrap();
        path
    }
}

fn is_button(tree: &UiTree, id: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == id && matches!(&node.kind, WidgetKind::Button { .. }))
}

#[path = "audio_asset_preview_ui_tests/clip_rebind.rs"]
mod clip_rebind;

#[test]
fn audio_inspector_unsupported_formats_from_project_clicks_expose_reveal_only() {
    let mut ui = PreviewUi::new();
    let valid = ui.wav();
    // Names and case follow the formats exposed by Project; choosing one should not attempt import.
    let fixtures = [("MP3", b"ID3".as_slice()), ("flac", b"fLaC"), ("aac", b"\xff\xf1"), ("m4a", b"\0\0\0\x20ftypM4A ")];
    for (ext, bytes) in fixtures {
        fs::write(valid.with_extension(ext), bytes).unwrap();
    }
    ui.state.refresh_assets();

    for (ext, bytes) in fixtures {
        ui.select(&valid);
        ui.click("AudioAssetPreviewPlayPauseBtn");
        assert_eq!(audio(&ui.app).stats().open_stream_files, 1);
        let path = valid.with_extension(ext);
        ui.select(&path);
        assert_eq!(ui.state.focus_panel, FocusPanel::Project);
        assert!(ui.state.audio.draft.is_none() && ui.state.audio.keyboard.is_none());
        assert!(audio(&ui.app).preview_slot().is_none());
        assert_eq!(audio(&ui.app).stats().open_stream_files, 0);
        let tree = ui.tree();
        let diagnostic = tree.iter().filter_map(|(_, node)| {
            if !node.name.starts_with("AudioUnsupportedBanner::Message::line") { return None; }
            if let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
        }).collect::<Vec<_>>().join(" ");
        assert!(diagnostic.contains(&format!("'.{ext}'")) && diagnostic.contains("PCM/Float WAV")
            && diagnostic.contains("Vorbis"), "{ext}: {diagnostic}");
        assert!(is_button(&tree, "AssetRevealBtn"));
        assert_eq!(ui.state.audio.focus_order.borrow().as_slice(), ["AssetRevealBtn"]);
        for unavailable in ["AudioImportApplyBtn", "AudioImportReimportBtn", "AudioAssetPreviewPlayPauseBtn", "AudioAssetWaveBar"] {
            assert!(find_rect(&tree, unavailable).is_none(), "{ext}: {unavailable} is visible");
        }

        FILE_MANAGER_COMMANDS.take();
        ui.key(KeyCode::Tab);
        assert_eq!(ui.state.audio.keyboard.as_deref(), Some("AssetRevealBtn"));
        ui.key(KeyCode::NumpadEnter);
        ui.click("AssetRevealBtn");
        let requests = FILE_MANAGER_COMMANDS.take();
        assert_eq!(requests.len(), 2, "{ext}: keyboard and pointer should both reach Reveal");
        assert!(requests.iter().all(|command| command.get_args().last().is_some()));
        #[cfg(windows)]
        for command in requests {
            let display = me_project::cache_paths::to_display_path(&path);
            assert_eq!(command.get_args().last(), Some(display.as_os_str()));
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(!me_asset::AssetMeta::sidecar_path(&path).exists());
        assert_eq!(ui.state.selected_asset.as_deref(), Some(path.as_path()));
        assert_eq!(history(&ui.app), 0);
    }
}

#[test]
fn audio_inspector_preview_pointer_and_keyboard_keep_auditions_exclusive() {
    let mut ui = PreviewUi::new();
    let path = ui.wav();
    let owner = Owner::Asset(path.clone());
    ui.state.refresh_assets();
    ui.select(&path);
    assert!(!is_button(&ui.tree(), "AudioAssetPreviewStopBtn"));

    ui.click("MixerAuditionClipPick");
    assert_eq!(ui.state.mixer.audition, 1);
    ui.click("MixerAuditionPlayBtn");
    let mixer = audio(&ui.app).preview_slot().unwrap();
    assert!(is_button(&ui.tree(), "MixerAuditionStopBtn"));
    ui.select(&path);
    ui.click("AudioAssetWaveBar");
    assert_eq!(ui.state.audio.keyboard.as_deref(), Some("AudioAssetWaveBar"));
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 12_000);
    ui.key(KeyCode::ArrowRight);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 16_800);
    assert_eq!(audio(&ui.app).preview_slot(), Some(mixer), "cueing a stopped clip cut the mixer audition");
    ui.click("AudioAssetPreviewPlayPauseBtn");
    let inspector = audio(&ui.app).preview_slot().unwrap();
    assert_ne!(inspector, mixer);
    assert_eq!(audio(&ui.app).stats().open_stream_files, 1);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 16_800);
    assert_eq!(ui.state.audio.keyboard.as_deref(), Some("AudioAssetPreviewPlayPauseBtn"));

    ui.key(KeyCode::Space);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).playback, Playback::Paused);
    ui.key(KeyCode::NumpadEnter);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).playback, Playback::Playing);
    assert!(!is_button(&ui.tree(), "MixerAuditionStopBtn"));
    ui.click("MixerAuditionStopBtn");
    assert_eq!(audio(&ui.app).preview_slot(), Some(inspector));
    assert_eq!(ui.state.focus_panel, FocusPanel::Project);

    let tree = ui.tree();
    let start = PreviewUi::point(&tree, "AudioAssetWaveBar");
    let wave = find_rect(&tree, "AudioAssetWaveBar").unwrap();
    ui.pointer(&tree, start, ElementState::Pressed);
    ui.pointer(&tree, [wave.x + wave.width + 2.0, start[1]], ElementState::Released);
    let at_end = importer::voice(&ui.state, &ui.app, &owner);
    assert_eq!((at_end.playback, at_end.frame), (Playback::Playing, 23_999));
    ui.key(KeyCode::Home);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 0);
    ui.key(KeyCode::End);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 23_999);

    ui.click("AudioAssetPreviewStopBtn");
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 0);
    assert_eq!(audio(&ui.app).stats().open_stream_files, 0);
    assert_eq!(ui.state.audio.keyboard.as_deref(), Some("AudioAssetPreviewPlayPauseBtn"));
    assert!(!is_button(&ui.tree(), "AudioAssetPreviewStopBtn"));
    ui.key(KeyCode::Space);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).playback, Playback::Playing);
    assert_eq!(importer::voice(&ui.state, &ui.app, &owner).frame, 0);

    ui.click("MixerAuditionPlayBtn");
    assert_eq!(audio(&ui.app).stats().open_stream_files, 0);
    assert_eq!(audio(&ui.app).active_voice_count(), 1);
    ui.click("MixerAuditionStopBtn");
    assert_eq!(ui.state.mixer.focus.as_deref(), Some("MixerAuditionPlayBtn"));
    assert!(audio(&ui.app).preview_slot().is_none());
    assert!(!is_button(&ui.tree(), "MixerAuditionStopBtn"));
    assert_eq!(history(&ui.app), 0);
    assert!(!ui.state.scene_dirty && !ui.state.mixer.dirty());
}
