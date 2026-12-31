//! AMX-11 coverage through the dock, Inspector, input router and audio renderer.

use super::{Editor, MUSIC, Result, SFX, require, window_frames::WindowFrames};
use crate::{audio_mixer_input as input, controls_ctx::{find_named_rect, hover_name}, keyboard::EditorKeyInput, state::FocusPanel};
use me_audio::AudioSource;
use me_project::audio_mixer::{MixerGroupDef, MixerGroupId};
use me_ui::{TextAlign, UiNode, UiRect, UiTree, WidgetKind, dock::{DockNode, DockTab, SplitAxis}};
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

impl Editor {
    pub(super) fn layout(&mut self) -> Result<Value> {
        self.check_layout(None)
    }

    pub(super) fn layout_with_frames(&mut self) -> Result<Value> {
        let mut frames = WindowFrames::new(&self.output)?;
        let mut evidence = self.check_layout(Some(&mut frames))?;
        evidence["window_frames"] = frames.publish(&self.output)?;
        Ok(evidence)
    }

    fn check_layout(&mut self, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        self.state.focus_panel = FocusPanel::AudioMixer;
        let weapons = self.group("Weapons")?;
        let add_group = "Btn_MixerAddGroup";
        let mut tiers = Vec::new();
        for width in [560.0, 300.0, 200.0] {
            self.state.mixer_scroll = 0.0;
            self.state.mixer.reveal_focus = false;
            let overview = self.docked("audio_mixer", width, 1400.0);
            let initial_pane = rect(&overview, "AudioMixerPane")?;
            let body = rect(&overview, "AudioMixerPane::Body")?;
            let initial_add = rect(&overview, add_group)?;
            let overview_height = 1400.0 + (body.height - initial_pane.height).max(0.0).ceil();
            let tree = if overview_height > 1400.0 { self.docked("audio_mixer", width, overview_height) } else { overview };
            let pane = rect(&tree, "AudioMixerPane")?;
            require(pane.width == width, format!("expected Mixer width {width}, got {}", pane.width))?;
            let (buttons, mut decorations) = geometry(&tree, pane, |node| belongs(&tree, node, "AudioMixerPane"))?;
            let glyphs = verify_mixer_glyphs(&tree, pane)?;
            let groups = self.state.mixer.asset.groups.len();
            require(glyphs[0] == groups && glyphs[1] == groups && glyphs[2] > 0, "missing Mixer M/S or snapshot audition glyphs")?;
            if let Some(frames) = frames.as_deref_mut() {
                frames.save(self, &tree, &format!("mixer-{width:.0}.png"))?;
            }
            let stops = self.state.mixer.focus_order.borrow().clone();
            require(stops.len() == buttons && stops.iter().all(|id| find(&tree, id).is_ok_and(is_button)), "Mixer focus order does not cover every button")?;
            self.focus_cycle(&stops, false)?;
            let out = format!("Btn_MixerRouteOut_{}", weapons.0);
            if width >= 300.0 {
                for group in &self.state.mixer.asset.groups {
                    let route = find(&tree, &format!("Btn_MixerRouteOut_{}", group.id.0))?;
                    require(is_button(route) == group.output.is_some(), "Master output or child Out has incorrect interaction")?;
                }
                self.click(&tree, &out, "::lbl")?;
                let menu = self.docked("audio_mixer", width, overview_height);
                require(labels(&menu, "MixerPathPreview").contains("Weapons (0.50) → Sfx (1.00) → Master (1.00) · Path Gain 0.500 (-6.02 dB)"), "strip path does not show the chained gain")?;
                verify_text(&menu, "MixerPathPreview")?;
                decorations += geometry(&menu, pane, |node| node.name.starts_with("MixerParent_"))?.1;
                if let Some(frames) = frames.as_deref_mut() {
                    frames.save(self, &menu, &format!("mixer-{width:.0}-out.png"))?;
                }
                let options = self.mixer_stops("MixerParent_");
                self.menu_cycle(&options, false)?;
                require(!is_button(find(&menu, &format!("MixerParent_{}", weapons.0))?), "cycle candidate is interactive")?;
                self.key(KeyCode::Escape, false, None)?;
                require(self.state.mixer.menu.is_none() && self.focus(false) == Some(out.clone()), "Out Escape did not restore focus")?;
            }
            decorations += self.snapshot_menu(&tree, width, overview_height)?;
            tiers.push(json!({"width": width, "initial_viewport_height": initial_pane.height, "content_height": body.height,
                "initial_add_bottom": initial_add.y + initial_add.height - initial_pane.y,
                "overview_height": overview_height, "buttons": buttons, "decoration_samples": decorations, "tab_order": stops,
                "full_glyph_labels": {"M": glyphs[0], "S": glyphs[1], "▶": glyphs[2]}}));
        }

        self.state.mixer_scroll = 0.0;
        self.state.mixer.reveal_focus = false;
        let clipped = self.docked("audio_mixer", 200.0, 290.0);
        let add = rect(&clipped, add_group)?;
        let pane = rect(&clipped, "AudioMixerPane")?;
        require(add.y >= pane.y + pane.height && hover_name(&clipped, add.x + 4.0, add.y + 4.0) != add_group, "clipped Mixer button was hit")?;
        self.state.mixer.focus = None;
        self.key(KeyCode::Tab, true, None)?;
        require(self.focus(false).as_deref() == Some(add_group), "reverse Tab did not focus Add Group")?;
        let scrolled = self.docked("audio_mixer", 200.0, 290.0);
        let pane = rect(&scrolled, "AudioMixerPane")?;
        let (buttons, _) = geometry(&scrolled, pane, |node| node.name == add_group)?;
        require(buttons == 1, "Add Group is not interactive")?;
        verify_text(&scrolled, add_group)?;
        let scroll = self.state.mixer_scroll;
        require(scroll > 0.0, "Tab did not scroll Add Group into view")?;
        if let Some(frames) = frames.as_deref_mut() {
            frames.save(self, &scrolled, "mixer-200-add-group-focused.png")?;
        }
        let original = self.state.mixer.asset.clone();
        let parent = self.state.mixer.group;
        self.key(KeyCode::Space, false, None)?;
        require(self.state.mixer.asset.groups.len() == original.groups.len() + 1
            && self.state.mixer.group(self.state.mixer.group).is_some_and(|group| group.output == Some(parent)), "Add Group did not create a child")?;
        self.command("MixerUndo")?;
        require(self.state.mixer.asset == original && !self.state.mixer.can_undo(), "Add Group was not one undoable edit")?;
        self.state.mixer_scroll = 0.0;

        self.route_edit(weapons)?;
        let inspector = self.inspector_picker(weapons, frames.as_deref_mut())?;
        let live = self.runtime_ui(weapons, frames)?;
        Ok(json!({"tiers": tiers, "inspector": inspector, "runtime": live, "clipped_focus_revealed": true, "route_undo": 1,
            "add_group": {"width": pane.width, "viewport_height": pane.height, "scroll_px": scroll, "keyboard_created_child": true, "undo": 1}}))
    }

    pub(super) fn docked(&mut self, panel: &str, width: f32, height: f32) -> UiTree {
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        self.state.show_activity_bar = false;
        self.state.dock.maximized = None;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (width + 0.25) / (1000.0 - crate::dock_host::DOCK_SPLIT_PX),
            first: tabs(panel), second: tabs("hierarchy") };
        let theme = crate::theme_ext::build_ide_theme();
        crate::workspace::layout_inspector_focus(&mut self.app, &mut self.state, |app, state| {
            crate::workspace::build_editor_ui_tree(&theme, app, state, 1000.0, height)
        })
    }

    fn focus(&self, inspector: bool) -> Option<String> {
        if inspector { self.state.audio.keyboard.clone() } else { self.state.mixer.focus.clone() }
    }

    pub(super) fn key(&mut self, code: KeyCode, shift: bool, text: Option<&str>) -> Result {
        let key = EditorKeyInput { code: Some(code), pressed: true, repeat: false, text };
        require(input::key(key, false, shift, &mut self.state, &mut self.app), format!("{code:?} was not routed"))
    }

    fn focus_cycle(&mut self, order: &[String], inspector: bool) -> Result {
        require(!order.is_empty(), "empty focus sequence")?;
        let mut unique = std::collections::BTreeSet::new();
        require(order.iter().all(|id| unique.insert(id)), "duplicate focus stop")?;
        for reverse in [false, true] {
            if inspector { self.state.audio.keyboard = None; } else { self.state.mixer.focus = None; }
            let walk: Vec<_> = if reverse { order.iter().rev().collect() } else { order.iter().collect() };
            for id in walk.iter().copied().chain(std::iter::once(walk[0])) {
                self.key(KeyCode::Tab, reverse, None)?;
                require(self.focus(inspector).as_ref() == Some(id), format!("Tab reverse={reverse} expected {id}, got {:?}", self.focus(inspector)))?;
            }
        }
        Ok(())
    }

    fn menu_cycle(&mut self, order: &[String], inspector: bool) -> Result {
        let first = order.first().ok_or("empty menu controls")?;
        let last = order.last().unwrap();
        self.focus_cycle(order, inspector)?;
        require(self.focus(inspector).as_ref() == Some(last), "reverse cycle did not wrap")?;
        self.key(KeyCode::ArrowDown, false, None)?;
        require(self.focus(inspector).as_ref() == Some(first), "Down did not wrap to first option")?;
        self.key(KeyCode::ArrowUp, false, None)?;
        require(self.focus(inspector).as_ref() == Some(last), "Up did not wrap to last option")
    }

    fn mixer_stops(&self, prefix: &str) -> Vec<String> {
        self.state.mixer.focus_order.borrow().iter().filter(|id| id.starts_with(prefix)).cloned().collect()
    }

    fn snapshot_menu(&mut self, tree: &UiTree, width: f32, height: f32) -> Result<usize> {
        self.click(tree, "MixerSnapshotPick", "::lbl")?;
        let menu = self.docked("audio_mixer", width, height);
        let options = self.state.mixer.focus_order.borrow().iter()
            .filter(|id| id.starts_with("MixerSelectSnap_") || id.starts_with("Btn_MixerPreviewSnap_")
                || matches!(id.as_str(), "MixerSnapshotTools" | "Btn_MixerAddSnapshot")).cloned().collect::<Vec<_>>();
        require(options.iter().any(|id| id == "MixerSnapshotTools")
            && options.last().is_some_and(|id| id == "Btn_MixerAddSnapshot"), "snapshot actions missing from keyboard order")?;
        self.menu_cycle(&options, false)?;
        let pane = rect(&menu, "AudioMixerPane")?;
        let (_, decorations) = geometry(&menu, pane, |node| options.contains(&node.name))?;
        require(verify_mixer_glyphs(&menu, pane)?[2] >= self.state.mixer.asset.snapshots.len(), "missing snapshot menu audition glyphs")?;
        self.key(KeyCode::Escape, false, None)?;
        require(self.state.mixer.menu.is_none() && self.focus(false).as_deref() == Some("MixerSnapshotPick"), "snapshot Escape did not restore focus")?;
        self.key(KeyCode::Space, false, None)?;
        self.docked("audio_mixer", width, height);
        self.key(KeyCode::ArrowDown, false, None)?;
        self.key(KeyCode::Space, false, None)?;
        require(self.state.mixer.menu.is_none() && self.focus(false).as_deref() == Some("MixerSnapshotPick"), "snapshot Go did not restore focus")?;
        Ok(decorations)
    }

    fn route_edit(&mut self, weapons: MixerGroupId) -> Result {
        let original = self.state.mixer.asset.clone();
        let mut deep = MixerGroupId::UI;
        for depth in 3..=8 {
            let id = MixerGroupId::new_v4().map_err(super::err)?;
            self.state.mixer.asset.groups.push(MixerGroupDef { id, name: format!("Depth {depth}"), output: Some(deep), volume: 1.0, muted: false, low_pass: None, reverb: None, compressor: None, echo: None, processing: Default::default(), insert_order: None, sends: Vec::new() });
            deep = id;
        }
        let before = self.state.mixer.asset.clone();
        let out = format!("Btn_MixerRouteOut_{}", SFX.0);
        let tree = self.docked("audio_mixer", 300.0, 1600.0);
        self.click(&tree, &out, "::lbl")?;
        let tree = self.docked("audio_mixer", 300.0, 1600.0);
        for (candidate, reason) in [(SFX, "(Cycle)"), (weapons, "(Cycle)"), (deep, "(Exceeds Depth 8)")] {
            let id = format!("MixerParent_{}", candidate.0);
            require(!is_button(find(&tree, &id)?) && labels(&tree, &id).contains(reason), format!("{id} did not show disabled reason {reason}"))?;
        }
        let new_parent = format!("MixerParent_{}", MUSIC.0);
        self.state.mixer.focus = Some(out.clone());
        for id in self.mixer_stops("MixerParent_") {
            self.key(KeyCode::ArrowDown, false, None)?;
            if id == new_parent { break; }
        }
        let scene_depth = self.app.world.resource::<me_scene::TransactionLog>().undo_len();
        self.key(KeyCode::Space, false, None)?;
        require(self.focus(false) == Some(out) && self.state.mixer.group(SFX).unwrap().output == Some(MUSIC) && self.state.mixer.can_undo(), "Out Space did not apply and restore focus")?;
        self.command("MixerUndo")?;
        require(self.state.mixer.asset == before && !self.state.mixer.can_undo() && self.app.world.resource::<me_scene::TransactionLog>().undo_len() == scene_depth,
            "reparent was not one mixer-only undo")?;
        self.state.mixer.asset = original;
        self.state.mixer.sync(&mut self.app)
    }

    fn inspector_picker(&mut self, weapons: MixerGroupId, mut frames: Option<&mut WindowFrames>) -> Result<Value> {
        let entity = self.source("MissingGroup")?;
        let other = self.source("Weapons")?;
        let other_before = self.app.world.get::<AudioSource>(other).unwrap().output_group.clone();
        self.state.inspector_locked = true;
        self.state.locked_entity = Some(entity);
        self.state.selected = Some(other);
        self.state.fold_audio = false;
        let hint = "MissingGroupIdentifierWithAnUnbrokenNameLongEnoughToWrap123456789";
        self.app.world.get_mut::<AudioSource>(entity).unwrap().output_group.as_mut().unwrap().name_hint = hint.into();
        let tree = self.docked("inspector", 200.0, 1600.0);
        let pane = rect(&tree, "InspectorBody")?;
        require(pane.width == 200.0, "Inspector is not 200 px")?;
        let pick = "AudioOutputGroupPickBtn";
        require(labels(&tree, pick).replace(' ', "").contains(hint), "long missing group name lost characters")?;
        for (id, text) in [(pick, "Fallback: Master"), ("AudioOrphanGroupCard", "Group ID is preserved."), ("AudioRouteReadout", "Path Gain 1.000 (+0.00 dB)")] {
            require(labels(&tree, id).contains(text), format!("{id} missing {text}"))?;
            verify_text(&tree, id)?;
        }
        for id in [pick, "Btn_AudioRelinkGroup", "Btn_AudioResetDefaultSfx"] {
            require(rect(&tree, id)?.width == 184.0, format!("{id} is not full width"))?;
        }
        let accent = find(&tree, "AudioOrphanGroupCard::Accent")?;
        require(accent.computed_rect.width == 2.0 && accent.style.corner_radius == 0.0, "orphan warning accent must be square and 2 px")?;
        if let Some(frames) = frames.as_deref_mut() {
            frames.save(self, &tree, "inspector-200-fallback.png")?;
        }
        self.click(&tree, "Btn_AudioRelinkGroup", "::lbl")?;
        require(self.state.mixer_group_picker == Some(entity), "picker opened for the selection instead of the locked Inspector")?;
        let tree = self.docked("inspector", 200.0, 1600.0);
        let (buttons, decorations) = geometry(&tree, pane, |node| node.name.starts_with("AudioGroupPick_")
            || matches!(node.name.as_str(), "Inp_AudioGroupSearch" | "AudioOutputGroupPickBtn" | "Btn_AudioRelinkGroup" | "Btn_AudioResetDefaultSfx"))?;
        if let Some(frames) = frames {
            frames.save(self, &tree, "inspector-200-picker.png")?;
        }
        let order = self.state.audio.focus_order.borrow().iter().filter(|id| id.starts_with("AudioGroupPick_") || id.as_str() == "Inp_AudioGroupSearch").cloned().collect::<Vec<_>>();
        self.menu_cycle(&order, true)?;
        self.key(KeyCode::Escape, false, None)?;
        require(self.state.mixer_group_picker.is_none() && self.focus(true).as_deref() == Some(pick), "picker Escape did not restore focus")?;
        self.command(pick)?;
        self.docked("inspector", 200.0, 1600.0);
        self.key(KeyCode::Tab, false, None)?;
        self.key(KeyCode::KeyW, false, Some("weapons"))?;
        self.docked("inspector", 200.0, 1600.0);
        let result = format!("AudioGroupPick_{}", weapons.0);
        self.menu_cycle(&["Inp_AudioGroupSearch".into(), result.clone()], true)?;
        require(self.focus(true).as_ref() == Some(&result), "wrong filtered route")?;
        let authored = self.app.world.get::<AudioSource>(entity).unwrap().output_group.clone();
        let depth = self.app.world.resource::<me_scene::TransactionLog>().undo_len();
        self.key(KeyCode::Space, false, None)?;
        require(self.focus(true).as_deref() == Some(pick) && self.state.mixer_group_picker.is_none()
            && self.app.world.get::<AudioSource>(entity).unwrap().output_group.as_ref().is_some_and(|group| group.id == weapons),
            "Space did not bind the filtered route and restore focus")?;
        let rebound = self.docked("inspector", 200.0, 1600.0);
        require(labels(&rebound, "AudioRouteReadout").contains("Weapons (0.50) → Sfx (1.00) → Master (1.00) · Path Gain 0.500 (-6.02 dB)"), "relinked path gain missing")?;
        verify_text(&rebound, "AudioRouteReadout")?;
        require(self.app.world.resource::<me_scene::TransactionLog>().undo_len() == depth + 1 && self.state.undo(&mut self.app).is_some()
            && self.app.world.get::<AudioSource>(entity).unwrap().output_group == authored, "relink was not one scene undo")?;
        let orphan = self.docked("inspector", 200.0, 1600.0);
        self.click(&orphan, "Btn_AudioResetDefaultSfx", "::lbl")?;
        let source = self.app.world.get::<AudioSource>(entity).unwrap();
        require(source.output_group.is_none() && source.bus == me_audio::AudioBus::Sfx, "reset did not restore the default Sfx route")?;
        require(self.app.world.resource::<me_scene::TransactionLog>().undo_len() == depth + 1 && self.state.undo(&mut self.app).is_some()
            && self.app.world.get::<AudioSource>(entity).unwrap().output_group == authored, "reset was not one scene undo")?;
        require(self.app.world.get::<AudioSource>(other).unwrap().output_group == other_before,
            "relink or reset changed the entity selected behind the locked Inspector")?;
        self.state.inspector_locked = false;
        self.state.locked_entity = None;
        Ok(json!({"width": pane.width, "buttons": buttons, "decoration_samples": decorations, "tab_order": order, "filtered": result, "relink_undo": 1, "reset_undo": 1, "locked_inspector": true}))
    }

    fn runtime_ui(&mut self, weapons: MixerGroupId, frames: Option<&mut WindowFrames>) -> Result<Value> {
        self.disable_fixture_autoplay()?;
        self.play()?;
        self.start("Weapons")?;
        self.command(&format!("MixerSolo_{}", weapons.0))?;
        self.snapshot("CombatFocus", 3)?;
        self.step(30)?;
        self.state.toggle_audio_pause(&mut self.app);
        let tree = self.docked("audio_mixer", 560.0, 1400.0);
        let status = labels(&tree, "MixerTransitionStatus");
        require(status.contains("Default → CombatFocus (50% · Linear · Paused)"), format!("incorrect transition readout: {status}"))?;
        let progress = rect(&tree, "MixerTransitionProgress")?;
        let fill = rect(&tree, "MixerTransitionProgress::Fill")?;
        require(fill.height == 3.0 && find(&tree, "MixerTransitionProgress::Fill")?.style.corner_radius == 0.0
            && (fill.width / progress.width - 0.5).abs() < 0.01, "progress bar did not reflect sample position")?;
        require(labels(&tree, &format!("MixerSoloMuted_{}", MUSIC.0)) == "Solo-Muted"
            && labels(&tree, &format!("MixerPass_{}", SFX.0)) == "Pass-Thru"
            && labels(&tree, &format!("MixerVoices_{}", weapons.0)) == "1v"
            && labels(&tree, "MixerDevice") == "Headless 48kHz", "missing Solo, voice or device status")?;
        {
            let mut audio = self.app.world.get_non_send_mut::<me_audio::AudioEngine>().unwrap();
            audio.simulate_device_loss();
            require(audio.poll_audio_device(), "device loss did not switch the backend")?;
        }
        let lost = self.docked("audio_mixer", 560.0, 1400.0);
        let device = labels(&lost, "MixerDevice");
        require(device == "Headless 48kHz · Device Lost" && labels(&lost, "MixerTransitionStatus") == status,
            "device fallback did not preserve the paused transition display")?;
        if let Some(frames) = frames {
            frames.save(self, &lost, "mixer-560-paused-device-lost.png")?;
        }
        self.state.step_play_frame(&mut self.app);
        let stepped = self.docked("audio_mixer", 560.0, 1400.0);
        let stepped_status = labels(&stepped, "MixerTransitionStatus");
        require(stepped_status.contains("52% · Linear · Paused"), "one edit step did not advance snapshot progress by 800 frames")?;
        Ok(json!({"transition": status, "stepped": stepped_status, "progress_width": fill.width, "solo_muted": "Music", "voices": 1, "device": device}))
    }

    pub(super) fn click(&mut self, tree: &UiTree, id: &str, decoration: &str) -> Result {
        let r = rect(tree, &format!("{id}{decoration}"))?;
        let name = hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5);
        require(name == id, format!("{decoration} did not hit {id}: {name}"))?;
        self.command(&name)
    }
}

pub(super) fn rect(tree: &UiTree, id: &str) -> Result<UiRect> { find_named_rect(tree, id).ok_or_else(|| format!("missing rect {id}")) }
pub(super) fn find<'a>(tree: &'a UiTree, id: &str) -> Result<&'a UiNode> {
    tree.iter().find(|(_, node)| node.name == id).map(|(_, node)| node).ok_or_else(|| format!("missing control {id}"))
}
pub(super) fn is_button(node: &UiNode) -> bool { matches!(node.kind, WidgetKind::Button { .. }) }

fn belongs(tree: &UiTree, node: &UiNode, name: &str) -> bool {
    let mut parent = node.parent.and_then(|parent| tree.get(parent));
    while let Some(node) = parent {
        if node.name == name { return true; }
        parent = node.parent.and_then(|parent| tree.get(parent));
    }
    false
}

pub(super) fn labels(tree: &UiTree, id: &str) -> String {
    tree.iter().filter_map(|(_, node)| {
        if (node.name == id || belongs(tree, node, id)) && let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
    }).collect::<Vec<_>>().join(" ")
}

pub(super) fn verify_text(tree: &UiTree, id: &str) -> Result {
    for (_, node) in tree.iter().filter(|(_, node)| belongs(tree, node, id)) {
        if let WidgetKind::Label { text, font_size } = &node.kind {
            require(crate::kit::measure(text, *font_size, node.style.font) <= node.computed_rect.width + 0.01,
                format!("{id} clips label {text:?} at {} px", node.computed_rect.width))?;
        }
    }
    Ok(())
}

pub(super) fn mixer_glyph_buttons(tree: &UiTree) -> impl Iterator<Item = (&UiNode, usize, &str)> {
    tree.iter().filter(|(_, node)| !node.name.contains("::")).filter_map(|(_, node)| {
        [("MixerMute_", "M"), ("MixerSolo_", "S"), ("Btn_MixerPreviewSnap_", "▶")].into_iter().enumerate()
            .find_map(|(index, (prefix, glyph))| node.name.starts_with(prefix).then_some((node, index, glyph)))
    })
}

fn verify_mixer_glyphs(tree: &UiTree, pane: UiRect) -> Result<[usize; 3]> {
    let mut counts = [0; 3];
    for (button, index, glyph) in mixer_glyph_buttons(tree) {
        let label = find(tree, &format!("{}::lbl", button.name))?;
        let WidgetKind::Label { text, font_size } = &label.kind else { return Err(format!("{} has no glyph label", button.name)); };
        let r = label.computed_rect;
        let b = button.computed_rect;
        let [left, _, right, _] = label.style.padding_sides();
        require(text == glyph && label.style.text_align == TextAlign::Center, format!("{} must show the original centered glyph {glyph:?}", button.name))?;
        require(crate::kit::measure(glyph, *font_size, label.style.font) <= r.width - left - right,
            format!("{} clips {glyph:?} at {} px", button.name, r.width - left - right))?;
        require(r.x >= b.x && r.x + r.width <= b.x + b.width && r.y >= b.y && r.y + r.height <= b.y + b.height
            && r.x >= pane.x && r.x + r.width <= pane.x + pane.width && r.y >= pane.y && r.y + r.height <= pane.y + pane.height,
            format!("{} glyph label escapes the control or pane", button.name))?;
        counts[index] += 1;
    }
    Ok(counts)
}

fn geometry(tree: &UiTree, pane: UiRect, scope: impl Fn(&UiNode) -> bool) -> Result<(usize, usize)> {
    let buttons: Vec<_> = tree.iter().filter(|(_, node)| scope(node) && is_button(node)).collect();
    let mut samples = 0;
    for (index, (_, node)) in buttons.iter().enumerate() {
        let r = node.computed_rect;
        require(r.x >= pane.x - 0.01 && r.x + r.width <= pane.x + pane.width + 0.01
            && r.y >= pane.y - 0.01 && r.y + r.height <= pane.y + pane.height + 0.01, format!("{} {r:?} overflows the pane {pane:?}", node.name))?;
        if let Some((_, other)) = buttons[index + 1..].iter().find(|(_, other)| overlaps(r, other.computed_rect)) {
            return Err(format!("{} {r:?} overlaps {} {:?} in pane {pane:?}", node.name, other.name, other.computed_rect));
        }
        require(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5) == node.name, format!("{} center did not hit", node.name))?;
        for (id, child) in tree.iter().filter(|(_, child)| belongs(tree, child, &node.name)) {
            let r = child.computed_rect;
            if r.width <= 0.0 || r.height <= 0.0 { continue; }
            require(child.name.contains("::") && (r.width.min(r.height) > 4.0 || child.style.corner_radius == 0.0), format!("invalid decoration {}", child.name))?;
            require(crate::controls_ctx::resolve_hit(tree, id).is_some_and(|(name, _)| name == node.name), format!("{} does not bubble to {}", child.name, node.name))?;
            for [x, y] in [[0.5, 0.5], [0.05, 0.05], [0.95, 0.95]] {
                require(hover_name(tree, r.x + r.width * x, r.y + r.height * y) == node.name, format!("{} decoration sample missed {}", child.name, node.name))?;
                samples += 1;
            }
        }
    }
    Ok((buttons.len(), samples))
}

fn overlaps(a: UiRect, b: UiRect) -> bool {
    a.x + a.width > b.x + 0.01 && b.x + b.width > a.x + 0.01 && a.y + a.height > b.y + 0.01 && b.y + b.height > a.y + 0.01
}

#[test]
fn amx_production_controls() {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-mixer-snapshots");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_f77bb738");
    std::fs::create_dir_all(&dir).unwrap();
    let stage = me_project::StagingDir::new(&dir).unwrap();
    let report = Editor::new(&project, &stage.path().join("fixture"), &dir).unwrap().layout().unwrap();
    std::fs::write(dir.join("amx-11.json"), serde_json::to_vec_pretty(&report).unwrap()).unwrap();
}

#[test]
fn mixer_insert_order_panel_moves_effects_and_saves_output() {
    use me_project::audio_mixer::{AudioMixerAsset, AudioMixerLoadState, MixerInsert::*};
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio-mixer-snapshots");
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let mut editor = Editor::new(&project, &stage.path().join("fixture"), stage.path()).unwrap();
    let weapons = editor.group("Weapons").unwrap();
    let order = |editor: &Editor| editor.state.mixer.group(weapons).unwrap().ordered_inserts();
    editor.command(&format!("MixerStripSelect_{}", weapons.0)).unwrap();
    editor.command("MixerEchoAdd").unwrap();
    editor.command("MixerCompressorAdd").unwrap();
    let before = editor.state.mixer.history_depths();
    let view = editor.docked("audio_mixer", 300.0, 1600.0);
    assert!(!is_button(find(&view, "MixerProcessingOrderUp_Echo").unwrap()));
    assert!(!is_button(find(&view, "MixerProcessingOrderDown_Compressor").unwrap()));
    assert_eq!(order(&editor), [Echo, Compressor]);
    editor.click(&view, "MixerProcessingOrderDown_Echo", "::lbl").unwrap();
    assert_eq!(order(&editor), [Compressor, Echo]);
    assert_eq!(editor.state.mixer.history_depths(), [before[0] + 1, 0]);
    assert_eq!(editor.focus(false).as_deref(), Some("MixerProcessingOrderUp_Echo"));
    let moved = editor.docked("audio_mixer", 300.0, 1600.0);
    assert!(rect(&moved, "MixerInsertOrderRow_Compressor").unwrap().y < rect(&moved, "MixerInsertOrderRow_Echo").unwrap().y);
    editor.key(KeyCode::Space, false, None).unwrap();
    assert_eq!(order(&editor), [Echo, Compressor]);
    editor.command("MixerUndo").unwrap();
    assert_eq!(order(&editor), [Compressor, Echo]);
    editor.command("MixerRedo").unwrap();
    assert_eq!(order(&editor), [Echo, Compressor]);
    editor.command("MixerUndo").unwrap();
    editor.command("MixerEchoBypass").unwrap();
    assert_eq!(order(&editor), [Compressor, Echo]);
    editor.command("MixerEchoRemove").unwrap();
    assert_eq!(order(&editor), [Compressor]);
    editor.command("MixerEchoAdd").unwrap();
    assert_eq!(order(&editor), [Compressor, Echo]);

    editor.command(&format!("Btn_MixerRouteOut_{}", weapons.0)).unwrap();
    let before_route = editor.state.mixer.history_depths();
    editor.command(&format!("MixerParent_{}", weapons.0)).unwrap();
    assert_eq!(editor.state.mixer.history_depths(), before_route);
    editor.command(&format!("MixerParent_{}", MUSIC.0)).unwrap();
    assert_eq!(editor.state.mixer.group(weapons).unwrap().output, Some(MUSIC));
    editor.command("MixerUndo").unwrap();
    assert_eq!(editor.state.mixer.group(weapons).unwrap().output, Some(SFX));
    editor.command("MixerRedo").unwrap();
    assert_eq!(editor.state.mixer.group(weapons).unwrap().output, Some(MUSIC));

    editor.command("Btn_SaveAudioMixer").unwrap();
    let AudioMixerLoadState::Ready(saved) = AudioMixerAsset::load_state(&editor.root) else { panic!("failed to reload saved mixer"); };
    assert_eq!(saved, editor.state.mixer.asset);
}
