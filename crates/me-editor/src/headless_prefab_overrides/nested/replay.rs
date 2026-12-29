use super::*;
use crate::{controls_ctx::hover_name, inspector_panel::prefab::apply as editor_apply};
use me_gpu::OffscreenCaptureTarget;
use me_scene::{CanvasEntityBinding, PrefabSourceRegistry, prefab_instance::nested::scene_position};
use winit::{event::MouseButton, keyboard::KeyCode};

use super::super::editor::{center, find, label, node};

const APPLY: &str = "FieldCtx_ApplyField";
const CONFIRM: &str = "PrefabApplyConfirmBtn";
const REVIEW: &str = "PrefabApplyReviewBtn";
const CANCEL: &str = "PrefabApplyCancelBtn";
const POPUP: &str = "PrefabOverridesBtn";

impl Replay<'_> {
    pub(super) fn mouse(&mut self, id: &str, button: MouseButton) -> Result {
        let tree = self.editor.reveal(id)?;
        let rect = node(&tree, id)?.computed_rect;
        let [x, y] = center(rect);
        let hit = hover_name(&tree, x, y);
        self.note("pointer", json!({"control": id, "hit": hit, "point": [x, y], "button": format!("{button:?}"),
            "focus_before": self.editor.state.prefab_ui.keyboard}));
        require(hit == id, format!("{id} center hit {hit:?}"))?;
        self.editor.mouse_at([x, y], button);
        self.note("pointer-result", json!({"control": id, "focus_after": self.editor.state.prefab_ui.keyboard}));
        Ok(())
    }

    pub(super) fn click(&mut self, id: &str) -> Result { self.mouse(id, MouseButton::Left) }

    fn key(&mut self, key: KeyCode, control: bool) {
        let before = self.editor.state.prefab_ui.keyboard.clone();
        if control { self.editor.shortcut(key); } else { self.editor.key(key); }
        self.note("keyboard", json!({"key": format!("{key:?}"), "control": control, "focus_before": before,
            "focus_after": self.editor.state.prefab_ui.keyboard, "panel": format!("{:?}", self.editor.state.focus_panel),
            "history": self.editor.history_receipt()}));
    }

    pub(super) fn text(&mut self, ids: &[&str]) -> String {
        self.editor.tree().iter().filter(|(_, widget)| ids.is_empty() || ids.iter().any(|prefix| widget.name.starts_with(prefix)))
            .map(|(_, widget)| label(widget)).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
    }

    pub(super) fn visible_text(&mut self, container: &str, prefixes: &[&str]) -> Result<String> {
        let tree = self.editor.tree();
        let bounds = node(&tree, container)?.computed_rect;
        let mut lines = Vec::new();
        for (_, widget) in tree.iter().filter(|(_, widget)| prefixes.iter().any(|prefix| widget.name.starts_with(prefix))) {
            let me_ui::WidgetKind::Label { text, font_size } = &widget.kind else { continue; };
            let rect = widget.computed_rect;
            let width = crate::kit::measure(text, *font_size, widget.style.font);
            require(width <= rect.width + 0.1 && rect.x >= bounds.x - 0.1 && rect.x + width <= bounds.x + bounds.width + 0.1
                && rect.y >= bounds.y - 0.1 && rect.y + rect.height <= bounds.y + bounds.height + 0.1, format!("{} is clipped in {container}: {text}", widget.name))?;
            lines.push(text.as_str());
        }
        Ok(lines.join(" "))
    }

    pub(super) fn frame(&mut self, step: &str, size: [u32; 2], width: f32) -> Result {
        let tree = self.editor.tree();
        let actual = node(&tree, "InspectorOuter")?.computed_rect.width;
        require((actual - width).abs() < 0.05, format!("{step}: expected {width} px Inspector, got {actual}"))?;
        let paint = self.editor.compositor.collect_ui_paint(&tree);
        let target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        self.editor.compositor.render_frame(&[], crate::overlay_cfg(&self.editor.app, &self.editor.state), false, &paint, &target.view, size);
        let path = self.dir.join(format!("{step}-inspector-{width:.0}.png"));
        image::save_buffer(&path, &target.readback_rgba8(&self.gpu)?, size[0], size[1], image::ColorType::Rgba8)?;
        self.note("inspector-frame", json!({"step": step, "path": path, "size": size, "inspector_width": actual}));
        Ok(())
    }

    fn select_asset(&mut self, path: &Path) -> Result {
        self.editor.state.open_folder(path.parent().ok_or("asset has no parent folder")?.to_owned());
        let index = self.editor.state.project_items().iter().position(|entry| entry.path == path).ok_or("asset is missing from Project")?;
        let id = format!("ProjItem_{index}");
        let mut tree = self.editor.tree();
        loop {
            let grid = node(&tree, &crate::project_panel::project_grid_id(&self.editor.state))?.computed_rect;
            let at = center(grid);
            let before = find(&tree, &id).map(|widget| center(widget.computed_rect));
            if before.is_some_and(|[x, y]| grid.contains(x, y) && hover_name(&tree, x, y) == id) { break; }
            // open_folder starts at the top. Page down until the virtual row mounts.
            let lines = -(grid.height * 0.5).min(66.0) / 66.0;
            let offset = self.editor.state.project_scroll;
            crate::controls_ctx::route_wheel_scroll(at, winit::event::MouseScrollDelta::LineDelta(0.0, lines),
                Some(&tree), &mut self.editor.state, &mut self.editor.app);
            tree = self.editor.tree();
            let after = find(&tree, &id).map(|widget| center(widget.computed_rect));
            self.note("project-wheel", json!({"control": id, "before": before, "after": after, "lines": lines}));
            require(self.editor.state.project_scroll > offset, format!("{id} not reachable by scrolling Project"))?;
        }
        self.click(&id)?;
        require(self.editor.state.selected_asset.as_deref() == Some(path), "Project selected the wrong asset")
    }

    pub(super) fn rescan(&mut self) -> Result {
        if find(&self.editor.tree(), RESCAN).is_some() { self.click(RESCAN) }
        else { self.click("AssetRefreshBtn") }
    }

    fn blue(&mut self) -> Result {
        let path = self.asset_path("C");
        let mut child = load_prefab(&path)?;
        let image = child.entities.iter_mut().find(|row| row.stable_id == self.truth.child_reference.target)
            .and_then(|row| row.ui_image.as_mut()).ok_or("C image missing")?;
        image.color = [0.0, 0.0, 1.0, 1.0];
        let before = self.fingerprints()?;
        write_prefab(&path, &child)?;
        let after = self.fingerprints()?;
        self.note("author-C-blue", json!({"before": before, "injected": after}));
        self.editor.select(self.image(2)?)?;
        self.rescan()?;
        require(self.fingerprints()? == after, "rescan wrote author files")?;
        self.colors("child-blue", "PN-02-child-blue", true)
    }

    fn image(&self, slot: usize) -> Result<u64> { mapped(&self.truth.slots[slot], self.truth.child_reference.target) }

    pub(super) fn snapshot(&mut self, step: &str) -> Result<SceneAsset> {
        let scene = self.editor.scene();
        let parent = load_prefab(&self.asset_path("P"))?;
        let p = self.truth.assets["P"].source();
        let c = self.truth.assets["C"].source();
        let mut entries = Vec::new();
        for slot in &self.truth.slots {
            let mut members = Vec::new();
            for (&child, &member) in &slot.child_to_parent {
                let stable = mapped(slot, child)?;
                let link = row(&scene.entities, stable)?.prefab_link.as_ref().ok_or("scene member is missing its outer link")?;
                let inner = row(&parent.entities, member)?.prefab_link.as_ref().ok_or("P member is missing its inner link")?;
                let entity = self.editor.entity(stable)?;
                let position = scene_position(&self.editor.app.world, entity).ok_or("missing live nested identity")?;
                let runtime_root = me_scene::scene_record_id(&self.editor.app.world, position.scene_root);
                require(link.source.guid == p.guid && link.instance_root_id == slot.parent_root && link.source_entity_id == member
                    && inner.source.guid == c.guid && inner.instance_root_id == slot.position_id && inner.source_entity_id == child
                    && position.position_id == slot.position_id && position.child_member == child
                    && runtime_root == slot.parent_to_scene.get(&slot.position_id).copied(), format!("{} nested identity mismatch for {stable}", slot.slot))?;
                members.push(json!({"child": child, "parent": member, "scene": stable, "parent_keys": inner.overridden_fields, "scene_keys": link.overridden_fields}));
            }
            let ref_id = self.truth.child_reference.member;
            let parent_ref = row(&parent.entities, slot.child_to_parent[&ref_id])?.ui_slider.as_ref().ok_or("P slider missing")?;
            let scene_ref = row(&scene.entities, mapped(slot, ref_id)?)?.ui_slider.as_ref().ok_or("scene slider missing")?;
            require(parent_ref.target_graphic == CanvasEntityBinding::Entity(slot.child_to_parent[&self.truth.child_reference.target])
                && scene_ref.target_graphic == CanvasEntityBinding::Entity(slot.reference_target), format!("{} internal reference escaped its position", slot.slot))?;
            entries.push(json!({"slot": slot.slot, "outer_root": slot.parent_root, "position": slot.position_id, "members": members,
                "reference_field": self.truth.child_reference.field, "reference_target": slot.reference_target}));
        }
        let ids = self.truth.slots.iter().flat_map(|slot| slot.parent_to_scene.values()).collect::<std::collections::BTreeSet<_>>();
        require(ids.len() == self.truth.slots.iter().map(|slot| slot.parent_to_scene.len()).sum::<usize>(), "scene member IDs overlap across positions")?;
        self.note(step, json!({"parent_guid": self.truth.assets["P"].guid.to_string(), "child_guid": self.truth.assets["C"].guid.to_string(),
            "slots": entries, "files": self.fingerprints()?, "history": self.editor.history_receipt()}));
        Ok(scene)
    }

    fn color_key(&mut self, slot: usize, expected: bool) -> Result {
        let entity = self.editor.entity(self.image(slot)?)?;
        require(self.editor.node(entity)?.overridden_fields.contains(COLOR) == expected, format!("unexpected scene color key for slot {slot}"))
    }

    fn history(&mut self, key: KeyCode) -> Result {
        let [undo, redo] = self.editor.history();
        self.key(key, true);
        let actual = self.editor.history();
        require(if key == KeyCode::KeyZ { actual[0] + 1 == undo && actual[1] == redo + 1 }
            else { actual[0] == undo + 1 && actual[1] + 1 == redo }, format!("{key:?} failed to move exactly one history entry"))
    }
}

fn mapped(slot: &Slot, child: u64) -> Result<u64> {
    slot.child_to_parent.get(&child).and_then(|parent| slot.parent_to_scene.get(parent)).copied()
        .ok_or_else(|| format!("{} missing mapping for child {child}", slot.slot).into())
}

pub(super) fn roundtrip(replay: &mut Replay<'_>) -> Result {
    let source = load_prefab(&replay.asset_path("P"))?;
    // Authoring scene contains the two direct C instances under an unlinked root, like a user before Save As Prefab.
    let root = source.entities.iter().find(|entity| entity.parent_id.is_none()).ok_or("P root missing")?;
    let root_id = root.stable_id;
    let expected = replay.project.join("assets").join("Prefabs").join(format!("{}.prefab.ron", root.name));
    let authoring = replay.project.join("NestedAuthoring.mscene.ron");
    let document = SceneAsset { schema_version: source.schema_version, name: "NestedAuthoring".into(),
        physics_2d: Default::default(), physics_3d: Default::default(), audio_startup_snapshot: None, entities: source.entities.clone() };
    me_scene::save_scene_ron(&authoring, &document)?;
    replay.editor.open_path(&authoring)?;
    let root_entity = replay.editor.select(root_id)?;
    replay.mouse(&format!("EntityRow_{}", root_entity.to_bits()), MouseButton::Right)?;
    replay.click("SavePrefabBtn")?;
    let saved = load_prefab(&expected)?;
    let guid: AssetMeta = ron::de::from_bytes(&fs::read(AssetMeta::sidecar_path(&expected))?)?;
    let mut registry = PrefabSourceRegistry::scan(&replay.project)?;
    let reference = PrefabSourceRef { path: replay.editor.state.rel_path(&expected), guid: Some(guid.guid) };
    let entry = registry.register(&reference);
    let nested = entry.nested.as_ref().ok_or_else(|| format!("saved P did not reopen as nested: {:?}", entry.nested_issue))?;
    for slot in &replay.truth.slots[..2] {
        require(nested.positions.get(&slot.position_id).is_some_and(|position| position.members == slot.child_to_parent),
            format!("saved P changed {} position identity", slot.slot))?;
        let member = slot.child_to_parent[&replay.truth.child_reference.member];
        let expected_target = slot.child_to_parent[&replay.truth.child_reference.target];
        require(row(&saved.entities, member)?.ui_slider.as_ref().is_some_and(|slider| slider.target_graphic == CanvasEntityBinding::Entity(expected_target)),
            "saved P changed its child reference")?;
    }
    let mut workspace = me_scene::prefab_instance::nested::NestedPrefabWorkspace::open(&replay.project, &reference)?;
    workspace.save()?;
    let bytes = fs::read(&expected)?;
    let sidecar = fs::read(AssetMeta::sidecar_path(&expected))?;
    workspace.save()?;
    require(fs::read(&expected)? == bytes && fs::read(AssetMeta::sidecar_path(&expected))? == sidecar, "second P save changed asset or sidecar bytes")?;
    replay.note("created-parent-reopened", json!({"path": expected, "guid": guid.guid.to_string(), "blake3": blake3::hash(&bytes).to_hex().as_str(),
        "sidecar_blake3": blake3::hash(&sidecar).to_hex().as_str(), "repeat_save_unchanged": true}));
    let scene_path = replay.scene_path();
    replay.editor.open_path(&scene_path)?;
    let reference = replay.snapshot("before-save")?;
    replay.colors("roundtrip-initial", "PN-01", false)?;
    replay.key(KeyCode::KeyS, true);
    let first = fs::read(&scene_path)?;
    let saved = me_scene::load_scene_ron(&scene_path)?;
    require(saved.entities == reference.entities && !replay.editor.state.scene_dirty, "scene save changed materialized members")?;
    replay.editor.open_path(&scene_path)?;
    require(replay.snapshot("reopened")?.entities == reference.entities, "reopening changed scene member identities or keys")?;
    replay.key(KeyCode::KeyS, true);
    require(fs::read(&scene_path)? == first, "second scene save changed bytes")?;
    replay.color_key(2, true)?;
    replay.colors("roundtrip-reopen", "PN-01", true)
}

pub(super) fn scene_revert(replay: &mut Replay<'_>) -> Result {
    replay.blue()?;
    replay.snapshot("before-revert")?;
    replay.editor.field(IMAGE_FOLD, REVERT)?;
    let before = replay.editor.history();
    replay.click(REVERT)?;
    replay.editor.history_is(before[0] + 1, 0, true)?;
    replay.color_key(2, false)?;
    replay.snapshot("field-reverted")?;
    replay.colors("scene-revert", "PN-02-scene-revert", true)?;
    replay.history(KeyCode::KeyZ)?;
    replay.color_key(2, true)?;
    replay.colors("scene-undo", "PN-02-child-blue", false)?;
    replay.history(KeyCode::KeyY)?;
    replay.color_key(2, false)?;
    replay.colors("scene-redo", "PN-02-scene-revert", false)?;
    replay.history(KeyCode::KeyZ)?;
    replay.color_key(2, true)?;
    for action in ["CompCtx_RevertComp", "PrefabRevertNestedPositionBtn"] {
        replay.editor.select(replay.image(2)?)?;
        let original = replay.editor.scene();
        let before = replay.editor.history();
        if action == "CompCtx_RevertComp" { replay.click("CompMenu_UiImage")?; }
        replay.click(action)?;
        replay.editor.history_is(before[0] + 1, 0, true)?;
        replay.color_key(2, false)?;
        let changed = replay.snapshot(action)?;
        let target = replay.image(2)?;
        for entity in original.entities.iter().filter(|entity| entity.stable_id != target) {
            require(row(&changed.entities, entity.stable_id)? == entity, format!("{action} changed unrelated record {}", entity.stable_id))?;
        }
        replay.history(KeyCode::KeyZ)?;
        require(replay.editor.scene() == original, format!("{action} did not undo atomically"))?;
    }
    Ok(())
}

const PARENT_OPEN: &str = "PrefabNestedAssetOpen";
const PARENT_SAVE: &str = "PrefabNestedAssetSave";
const PARENT_CLOSE: &str = "PrefabNestedAssetCancel";
const PARENT_UNDO: &str = "PrefabNestedAssetUndo";
pub(super) fn parent_revert(replay: &mut Replay<'_>) -> Result {
    let member = replay.truth.slots[0].child_to_parent[&replay.truth.child_reference.target];
    revert_parent(replay, &format!("PrefabNestedAssetRevertField_{member}/{COLOR}"))
}

pub(super) fn parent_component(replay: &mut Replay<'_>) -> Result {
    let member = replay.truth.slots[0].child_to_parent[&replay.truth.child_reference.target];
    revert_parent(replay, &format!("PrefabNestedAssetRevertComponent_{member}/ui_image"))
}

pub(super) fn parent_position(replay: &mut Replay<'_>) -> Result {
    revert_parent(replay, &format!("PrefabNestedAssetRevertPosition_{}", replay.truth.slots[0].position_id))
}

fn revert_parent(replay: &mut Replay<'_>, action: &str) -> Result {
    replay.blue()?;
    let scene_before = replay.snapshot("before-parent-edit")?;
    let history = replay.editor.history_receipt();
    let path = replay.asset_path("P");
    let before = load_prefab(&path)?;
    let files = replay.fingerprints()?;
    let (size, width) = if action.contains("Position") { ([880, 640], 200.0) } else { ([1600, 900], 360.0) };
    replay.editor.layout(size, width);
    replay.select_asset(&path)?;
    replay.click(PARENT_OPEN)?;
    replay.editor.reveal(action)?;
    replay.frame("parent-revert-control", size, width)?;
    replay.click(action)?;
    replay.click(PARENT_UNDO)?;
    require(replay.fingerprints()? == files, "parent draft undo published files")?;
    replay.click(action)?;
    replay.click(PARENT_SAVE)?;
    if find(&replay.editor.tree(), PARENT_CLOSE).is_some() { replay.click(PARENT_CLOSE)?; }
    let after = load_prefab(&path)?;
    let left = replay.truth.slots[0].position_id;
    let right = replay.truth.slots[1].position_id;
    let member = replay.truth.slots[0].child_to_parent[&replay.truth.child_reference.target];
    assert_parent_reverted(&before, &after, left, right, member)?;
    require(replay.editor.history_receipt() == history, "parent editing changed scene history")?;
    let scene_after = replay.snapshot("after-parent-edit")?;
    require(scene_before.entities.len() == scene_after.entities.len(), "parent Revert changed scene topology")?;
    let after_files = replay.fingerprints()?;
    assert_only_parent_changed(&files, &after_files, &replay.truth.assets["P"].path)?;
    replay.note("parent-write", json!({"before": files, "after": after_files}));
    replay.colors("parent-revert", "PN-02-parent-revert", true)
}

fn assert_parent_reverted(before: &PrefabAsset, after: &PrefabAsset, left: u64, right: u64, member: u64) -> Result {
    let old = row(&before.entities, left)?;
    let new = row(&after.entities, left)?;
    require(old.translation == new.translation && old.rect_transform == new.rect_transform, "parent Revert moved the nested root")?;
    let link = row(&after.entities, member)?.prefab_link.as_ref().ok_or("P.L image link missing")?;
    require(!link.overridden_fields.contains(COLOR), "parent Revert retained the P.L color key")?;
    for other in before.entities.iter().filter(|entity| entity.prefab_link.as_ref().is_some_and(|link| link.instance_root_id == right)) {
        let saved = row(&after.entities, other.stable_id)?;
        require(other.prefab_link == saved.prefab_link, "parent Revert modified another position's keys")?;
    }
    Ok(())
}

fn assert_only_parent_changed(before: &Value, after: &Value, path: &str) -> Result {
    let before = before.as_object().ok_or("missing author fingerprints")?;
    let after = after.as_object().ok_or("missing author fingerprints")?;
    require(before.keys().eq(after.keys()) && after.iter().all(|(name, bytes)| (bytes != &before[name]) == (name == path)),
        format!("expected only {path} to change"))
}

fn start_apply(replay: &mut Replay<'_>) -> Result {
    replay.editor.select(replay.image(2)?)?;
    replay.editor.field(IMAGE_FOLD, IMAGE_COLOR)?;
    replay.mouse(IMAGE_COLOR, MouseButton::Right)?;
    replay.click(APPLY)
}

fn confirmation(replay: &mut Replay<'_>, require_inheritance: bool) -> Result {
    let text = replay.text(&["PrefabApplyConfirm", "PrefabApplyDetails"]);
    replay.note("confirmation", json!({"text": text, "write_target": replay.truth.assets["P"].path,
        "inherited_source": replay.truth.assets["C"].path, "focus": replay.editor.state.prefab_ui.keyboard}));
    let compact = text.split_whitespace().collect::<String>();
    for asset in ["P", "C"].into_iter().take(if require_inheritance { 2 } else { 1 }) {
        require(compact.contains(&replay.truth.assets[asset].path), format!("confirmation omitted {asset} path: {text}"))?;
    }
    require(text.contains("instance"), "confirmation omitted affected instances")?;
    require(replay.editor.state.prefab_ui.keyboard.as_deref() == Some(CANCEL), "Apply confirmation did not focus Cancel")
}

fn finish_apply(replay: &mut Replay<'_>) -> Result {
    replay.click(CONFIRM)?;
    require(editor_apply::writing(&replay.editor.state), "Apply did not enter write phase")?;
    editor_apply::finish_write(&mut replay.editor.state, &mut replay.editor.app);
    replay.editor.app.tick_edit_only();
    Ok(())
}

pub(super) fn apply(replay: &mut Replay<'_>) -> Result {
    replay.blue()?;
    replay.snapshot("before-apply")?;
    start_apply(replay)?;
    confirmation(replay, false)?;
    let files = replay.fingerprints()?;
    finish_apply(replay)?;
    let written = replay.fingerprints()?;
    replay.note("apply-write", json!({"before": files, "after": written}));
    assert_only_parent_changed(&files, &written, &replay.truth.assets["P"].path)?;
    replay.color_key(2, false)?;
    let parent = load_prefab(&replay.asset_path("P"))?;
    let member = replay.truth.slots[0].child_to_parent[&replay.truth.child_reference.target];
    require(row(&parent.entities, member)?.prefab_link.as_ref().is_some_and(|link| link.overridden_fields.contains(COLOR)), "Apply failed to store the key on P.L")?;
    let expected = replay.snapshot("after-apply")?;
    replay.colors("apply", "PN-03-apply", true)?;
    replay.key(KeyCode::KeyS, true);
    let path = replay.scene_path();
    replay.editor.open_path(&path)?;
    require(replay.snapshot("qa-project-reopen")?.entities == expected.entities, "QA project reopened with different records")?;
    replay.colors("qa-project-reopen", "PN-03-apply", false)
}

pub(super) fn conflicts(replay: &mut Replay<'_>) -> Result {
    replay.blue()?;
    for asset in ["P", "C"] {
        start_apply(replay)?;
        let original = replay.editor.scene();
        let path = replay.asset_path(asset);
        let bytes = fs::read(&path)?;
        let mut changed = bytes.clone();
        changed.extend_from_slice(b"\n// External edit after confirmation\n");
        fs::write(&path, changed)?;
        let injected = replay.fingerprints()?;
        finish_apply(replay)?;
        let after_submit = replay.fingerprints()?;
        let feedback = replay.text(&["PrefabApplyConfirm", "PrefabApplyDetails", "PrefabApplyFeedback"]);
        replay.note("apply-conflict", json!({"changed_asset": asset, "after_injection": injected, "after_submit": after_submit, "feedback": feedback}));
        require(after_submit == injected && replay.editor.scene() == original, format!("{asset} confirmation conflict caused a write or scene mutation"))?;
        require(find(&replay.editor.tree(), REVIEW).is_some(), format!("{asset} conflict failed to offer Review Changes"))?;
        replay.click(REVIEW)?;
        require(replay.fingerprints()? == injected && replay.editor.scene() == original, "review wrote author files or mutated the scene")?;
        replay.key(KeyCode::Escape, false);
        fs::write(&path, bytes)?;
        replay.rescan()?;
    }
    Ok(())
}

pub(super) fn boundaries(replay: &mut Replay<'_>) -> Result {
    let before = replay.snapshot("boundary-baseline")?;
    let files = replay.fingerprints()?;
    let selected = replay.editor.select(replay.image(2)?)?;
    replay.key(KeyCode::Delete, false);
    require(replay.editor.scene() == before, "Delete modified a nested non-root member")?;
    let owner = replay.editor.entity(replay.truth.slots[2].parent_root)?;
    replay.editor.state.reparent_entity(selected, Some(owner), &mut replay.editor.app);
    require(replay.editor.scene() == before, "Reparent modified a nested non-root member")?;
    let truncated = format!("{PACK}/Prefabs/Truncated.prefab.ron");
    let rejected = me_scene::save_prefab_subtree(&mut replay.editor.app.world, selected, &replay.project, &truncated)
        .err().ok_or("Save As Prefab accepted a truncated nested member")?;
    require(!replay.project.join(&truncated).exists(), "truncated capture wrote an asset")?;
    replay.note("truncated-capture", json!({"destination": truncated, "diagnostic": rejected.to_string()}));
    // A scene-local reference outside P is valid locally, but cannot be written into P's ID space.
    let slot = &replay.truth.slots[2];
    let external = replay.truth.slots[0].reference_target;
    let control = replay.editor.entity(mapped(slot, replay.truth.child_reference.member)?)?;
    let field = replay.truth.child_reference.field.clone();
    let value = me_scene::prefab_diff::PrefabFieldValue::new(&CanvasEntityBinding::Entity(external))?;
    let op = me_scene::SceneOp::SetPrefabField { entity_bits: control.to_bits(), field_key: field.clone().into(), value: Some(value) };
    let batch = me_scene::TransactionBatch { label: "Set external reference".into(), ops: vec![op] };
    require(replay.editor.state.commit_tx(&mut replay.editor.app, batch).is_some(), "could not set the scene-local external reference")?;
    let err = me_scene::transaction::preview_prefab_apply(&mut replay.editor.app.world, &replay.project, control,
        me_scene::transaction::PrefabApplyScope::Field(field.parse()?)).err().ok_or("Apply accepted an external scene reference")?;
    replay.note("out-of-scope-reference", json!({"field": field, "target": external, "diagnostic": err.to_string()}));
    replay.history(KeyCode::KeyZ)?;
    replay.mouse(&format!("EntityRow_{}", selected.to_bits()), MouseButton::Right)?;
    if find(&replay.editor.tree(), "SavePrefabBtn").is_some() { replay.click("SavePrefabBtn")?; }
    replay.key(KeyCode::Escape, false);
    cancel_component_apply(replay)?;
    replay.click(POPUP)?;
    disabled_action(replay, "PrefabPopupApplyAllBtn")?;
    require(replay.editor.scene() == before && replay.fingerprints()? == files, "boundary rejection changed scene or author files")
}

fn cancel_component_apply(replay: &mut Replay<'_>) -> Result {
    let scene = replay.editor.scene();
    let files = replay.fingerprints()?;
    let history = replay.editor.history_receipt();
    let position = replay.truth.slots[2].position_id;
    replay.click("CompMenu_UiImage")?;
    replay.click("CompCtx_ApplyPrefab")?;
    confirmation(replay, true)?;
    let text = replay.text(&["PrefabApplyDetails"]);
    let tree = replay.editor.tree();
    require(label(node(&tree, "PrefabApplyConfirm::title")?) == "Apply Component", "expected a component Apply confirmation")?;
    require(text.contains("Write target P") && text.contains("overrides to write") && text.split_whitespace().collect::<String>().contains(&format!("Position#{position}")),
        format!("component confirmation omitted the parent target, overrides or position #{position}: {text}"))?;
    let [x, y] = center(node(&tree, CANCEL)?.computed_rect);
    let hit = hover_name(&tree, x, y);
    require(hit == CANCEL, format!("default Cancel center hit {hit:?}"))?;
    replay.key(KeyCode::Enter, false);
    require(!editor_apply::writing(&replay.editor.state) && find(&replay.editor.tree(), "PrefabApplyConfirm").is_none(), "default Cancel did not close component Apply")?;
    let after = replay.fingerprints()?;
    let after_history = replay.editor.history_receipt();
    replay.note("component-apply-cancel", json!({"position": position, "cancel_hit": hit, "before": files, "after": after, "history_before": history, "history_after": after_history}));
    require(replay.editor.scene() == scene && after == files && after_history == history, "cancelling component Apply changed scene, files or history")
}

pub(super) fn disabled_action(replay: &mut Replay<'_>, id: &str) -> Result {
    let tree = replay.editor.tree();
    let control = find(&tree, id);
    let name = find(&tree, &format!("{id}::lbl")).or(control).map(label);
    let text = replay.text(&["CompCtx_", "PrefabPopup", "FieldCtx_", "PrefabSource", "PrefabNested"]);
    let history = replay.editor.history_receipt();
    replay.note("disabled-action", json!({"action": id, "rendered": control.is_some(), "label": name, "text": text}));
    if control.is_some() { replay.click(id)?; }
    require(find(&replay.editor.tree(), "PrefabApplyConfirm").is_none() && replay.editor.history_receipt() == history,
        format!("blocked action {id} changed history or opened an Apply confirmation"))
}

pub(super) fn feedback(replay: &mut Replay<'_>) -> Result {
    let mut errors = Vec::<String>::new();
    for (size, width) in [([1600, 900], 360.0), ([880, 640], 200.0)] {
        replay.editor.layout(size, width);
        for slot in [2, 3] {
            replay.editor.select(replay.image(slot)?)?;
            let source = replay.text(&["InspPrefabBanner", "PrefabSource", "PrefabNested", "PrefabMember"]);
            replay.note("nested-source", json!({"slot": replay.truth.slots[slot].slot, "text": source, "width": width}));
            replay.frame(&replay.truth.slots[slot].slot, size, width)?;
            let position = replay.truth.slots[slot].position_id;
            if !source.contains("C → P → Scene") || !source.contains(&format!("Position #{position}")) {
                errors.push(format!("{width} px Inspector omitted the source chain or position #{position}"));
            }
        }
        replay.editor.select(replay.image(2)?)?;
        let revert = replay.text(&["PrefabRevertNestedPositionBtn"]);
        replay.note("scene-revert-target", json!({"text": revert, "width": width}));
        if !revert.contains("Overrides to P") { errors.push(format!("{width} px Inspector omitted the scene Revert target")); }
        let original = replay.editor.scene();
        for (trigger, action, container, prefixes, frame) in [
            (POPUP, "PrefabPopupRevertAllBtn", "PrefabOverridesPopup", &["PrefabOverridesPopup::revert_scope", "PrefabPopupRevertAllBtn::lbl"][..], "instance-overrides"),
            ("PrefabRevertMenuBtn", "PrefabRevertWithOriginItem", "ActivePopoverMenu", &["ActivePopoverMenu_0::lbl", "ActivePopoverMenu_0::key"][..], "instance-revert-menu"),
        ] {
            replay.click(trigger)?;
            replay.frame(frame, size, width)?;
            let text = replay.visible_text(container, prefixes)?;
            replay.note("instance-revert-scope", json!({"width": width, "action": action, "text": text}));
            require(text.to_lowercase().contains("p's effective values") && text.contains("Clears current scene instance overrides")
                && (trigger == POPUP || text.contains("Reset Outer Root Name & Origin")), format!("{width} px {frame} omitted Revert scope: {text}"))?;
            let before = replay.editor.history();
            replay.click(action)?;
            replay.editor.history_is(before[0] + 1, 0, true)?;
            replay.color_key(2, false)?;
            let changed = replay.editor.scene();
            let target = replay.image(2)?;
            let expected = replay.image(0)?;
            require(row(&changed.entities, target)?.ui_image == row(&original.entities, expected)?.ui_image, "instance Revert did not restore P's effective image")?;
            let root = replay.truth.slots[2].parent_root;
            let anchor = |scene: &SceneAsset| -> Result<[f32; 2]> {
                Ok(row(&scene.entities, root)?.rect_transform.ok_or("outer root has no RectTransform")?.anchored_position)
            };
            let expected_anchor = if trigger == POPUP { anchor(&original)? } else { [0.0; 2] };
            require(anchor(&changed)? == expected_anchor, "instance Revert applied the wrong outer root placement")?;
            replay.history(KeyCode::KeyZ)?;
            require(replay.editor.scene() == original, "instance Revert did not undo atomically")?;
        }
        if find(&replay.editor.tree(), "PrefabSelectNestedChildBtn").is_some() {
            replay.click("PrefabSelectNestedChildBtn")?;
            require(replay.editor.state.selected_asset.as_deref() == Some(replay.asset_path("C").as_path()), "Select C picked the wrong asset")?;
        }
        start_apply(replay)?;
        replay.frame("apply-confirmation", size, width)?;
        if let Err(error) = confirmation(replay, true) { errors.push(error.to_string()); }
        replay.key(KeyCode::Tab, false);
        require(replay.editor.state.prefab_ui.keyboard.as_deref() == Some(CONFIRM), "Tab did not focus Apply")?;
        replay.frame("apply-keyboard-focus", size, width)?;
        replay.key(KeyCode::Escape, false);
        require(find(&replay.editor.tree(), CONFIRM).is_none(), "Escape left Apply confirmation open")?;
    }
    require(errors.is_empty(), errors.join("\n"))
}

pub(super) fn multi_level(replay: &mut Replay<'_>) -> Result {
    const LEAF_NAME: &str = "DeepGraphicWithAnAssetNameLongEnoughToWrapAtBothInspectorWidths.prefab.ron";
    const LEAF_MEMBER: u64 = 71;
    const C_COLOR: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
    const P_COLOR: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
    const SELECT_CHILD: &str = "PrefabSelectNestedChildBtn";
    const REVERT_POSITION: &str = "PrefabRevertNestedPositionBtn";
    let child_path = replay.asset_path("C");
    let parent_path = replay.asset_path("P");
    let leaf_path = child_path.with_file_name(LEAF_NAME);
    let member = replay.truth.child_reference.target;
    let parent = replay.truth.assets["P"].source();
    let child = replay.truth.assets["C"].source();
    let mut c = load_prefab(&child_path)?;
    let mut graphic = row(&c.entities, member)?.clone();
    (graphic.stable_id, graphic.parent_id) = (LEAF_MEMBER, None);
    let leaf = publish_prefab(replay, &leaf_path, &PrefabAsset { schema_version: c.schema_version, name: "Deep Graphic".into(), entities: vec![graphic] })?;
    let linked = c.entities.iter_mut().find(|record| record.stable_id == member).ok_or("C image missing")?;
    linked.ui_image.as_mut().ok_or("C image missing")?.color = C_COLOR;
    linked.prefab_link = Some(me_scene::SerializedPrefabLink { source: leaf.clone(), instance_root_id: member,
        source_entity_id: LEAF_MEMBER, overridden_fields: [COLOR.to_owned()].into() });
    write_prefab(&child_path, &c)?;
    let files = replay.fingerprints()?;
    let leaf_bytes = fs::read(&leaf_path)?;
    let leaf_meta = fs::read(AssetMeta::sidecar_path(&leaf_path))?;
    let target = replay.image(2)?;
    replay.editor.select(target)?;
    replay.rescan()?;
    let original = replay.snapshot("multi-level-identities")?;
    for (index, slot) in replay.truth.slots.iter().enumerate() {
        let stable_id = mapped(slot, member)?;
        let entity = replay.editor.entity(stable_id)?;
        let position = scene_position(&replay.editor.app.world, entity).ok_or("missing deep position")?;
        let signature = position.ancestry.iter().map(|hop| (hop.position_id, &hop.child, hop.child_member)).collect::<Vec<_>>();
        require(position.issue.is_none() && signature == [(slot.position_id, &child, member), (member, &leaf, LEAF_MEMBER)],
            format!("{} has wrong multi-level ancestry: {:?}", slot.slot, position.ancestry))?;
        let expected_origin = match index { 0 => "P", 2 => "Instance", _ => "C" };
        let origin = crate::inspector_panel::prefab::origin_label(&replay.editor.app, entity, COLOR);
        require(origin == expected_origin, format!("{} color owner changed: {origin}", slot.slot))?;
        if index % 2 == 1 {
            require(row(&original.entities, stable_id)?.ui_image.as_ref().is_some_and(|image| image.color == C_COLOR), "P lost the effective C override")?;
        }
    }
    let outer_position = replay.truth.slots[2].position_id;
    let parent_member = replay.truth.slots[0].child_to_parent[&member];
    let parent_revert = format!("PrefabNestedAssetRevertField_{parent_member}/{COLOR}");
    for (size, width) in [([1600, 900], 360.0), ([880, 640], 200.0)] {
        replay.editor.layout(size, width);
        replay.editor.select(target)?;
        let source = replay.visible_text("InspectorBody", &["PrefabNestedOrigin", "PrefabNestedParentPath", "PrefabNestedHop", "PrefabRevertNestedPositionBtn::lbl"])?;
        let paths = source.replace(' ', "");
        require(source.contains("C2 → C → P → Scene") && source.contains(&format!("Position #{outer_position}"))
            && source.contains(&format!("Position #{member}")) && source.contains(&format!("Member #{LEAF_MEMBER}"))
            && paths.contains(&parent.path) && paths.contains(&child.path) && paths.contains(&leaf.path)
            && source.contains("Overrides to P"), format!("{width} px Inspector omitted multi-level provenance: {source}"))?;
        replay.note("multi-level-source", json!({"width": width, "text": source}));
        replay.frame("multi-level-source", size, width)?;
        let before = replay.editor.history();
        replay.click(REVERT_POSITION)?;
        replay.editor.history_is(before[0] + 1, 0, true)?;
        replay.color_key(2, false)?;
        let reverted = replay.editor.scene();
        require(row(&reverted.entities, target)?.ui_image.as_ref().is_some_and(|image| image.color == P_COLOR), "scene Revert skipped the owning P override")?;
        for record in original.entities.iter().filter(|record| record.stable_id != target) {
            require(row(&reverted.entities, record.stable_id)? == record, "scene Revert changed an unrelated nested member")?;
        }
        replay.history(KeyCode::KeyZ)?;
        require(replay.editor.scene() == original, "multi-level scene Revert did not undo atomically")?;
        replay.click(SELECT_CHILD)?;
        require(replay.editor.state.selected_asset.as_deref() == Some(child_path.as_path()), "Select C skipped the immediate child")?;
        replay.select_asset(&parent_path)?;
        replay.click(PARENT_OPEN)?;
        let origin = format!("PrefabNestedAsset::Origin{parent_member}");
        let inherited = format!("PrefabNestedAsset::Hop{parent_member}/");
        let field = format!("PrefabNestedAsset::Field{parent_member}/{COLOR}");
        let tree = replay.editor.reveal_with_margin(&parent_revert, 18.0)?;
        let body = node(&tree, "InspectorBody")?.computed_rect;
        let button = node(&tree, &parent_revert)?.computed_rect;
        require(button.x >= body.x && button.x + button.width <= body.x + body.width
            && button.y >= body.y + 6.0 && button.y + button.height <= body.y + body.height - 6.0,
            format!("{width} px workspace clipped the Revert Field button"))?;
        let workspace = replay.visible_text("InspectorBody", &[&origin, &inherited, &field, &format!("{parent_revert}::lbl")])?;
        require(workspace.contains("C2 → C → P") && workspace.contains("P override") && workspace.contains("Revert Field to Child")
            && workspace.replace(' ', "").contains(&leaf.path), format!("{width} px workspace omitted multi-level ownership: {workspace}"))?;
        replay.note("multi-level-workspace", json!({"width": width, "text": workspace}));
        replay.frame("multi-level-workspace", size, width)?;
        replay.click(&parent_revert)?;
        require(!replay.text(&[&field]).contains(COLOR), "parent draft Revert left the local override")?;
        replay.click(PARENT_UNDO)?;
        require(replay.text(&[&field]).contains(COLOR), "workspace Undo lost the parent override")?;
        replay.click(PARENT_CLOSE)?;
    }
    require(replay.fingerprints()? == files && fs::read(&leaf_path)? == leaf_bytes
        && fs::read(AssetMeta::sidecar_path(&leaf_path))? == leaf_meta, "multi-level Inspector replay wrote author files")
}
