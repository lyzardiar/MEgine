//! Editor document and transaction probes for the Canvas controls fixture.

use super::{CONTENT, Controls, INPUT, SCENE, SCROLL, VerifyResult, WIDE, near};
use crate::keyboard::EditorKeyInput;
use me_ecs::Entity;
use me_scene::transaction::CanvasComponentEdit;
use me_scene::{
    CanvasBindingError, CanvasBindingSlot, CanvasEntityBinding, RectMask2D, RuntimeCanvasEntityBinding,
    SCENE_SCHEMA_VERSION, SceneOp, ScrollRect, TransactionBatch, UiImage, UiInputField,
    load_scene_bin, load_scene_ron, save_scene_bin, scene_record_id,
};
use me_ui_bridge::CanvasControlIssue;
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn padding(controls: &mut Controls, _: &Path) -> VerifyResult {
    let mask = controls.entity("Outer_Mask");
    let item = controls.entity("ItemBtn_0");
    let viewport = controls.entity("Viewport");
    let original = *controls.world().get::<RectMask2D>(mask).unwrap();
    // Replace the inner mask with the legacy UiImage clip in the isolated scene.
    commit(controls, "Mixed mask and image clip", [
        (viewport, CanvasComponentEdit::RectMask2D(None)),
        (viewport, CanvasComponentEdit::Image(Some(UiImage { color: [0.0; 4], clip_children: true, raycast_target: false, ..Default::default() }))),
    ]);
    let frame = controls.runtime().frame();
    let node = frame.node(item).unwrap();
    assert_eq!(frame.clips().chain(node.clip_chain).count(), 2);
    assert_eq!(node.clip.map(|clip| [clip.x, clip.y, clip.width, clip.height]), Some([70.0, 120.0, 420.0, 320.0]));

    for (left, expected) in [(-10.0, 50.0), (40.0, 80.0)] {
        let value = RectMask2D { padding: [left, 0.0, 30.0, 0.0], ..original };
        commit(controls, "Change mask padding", [(mask, CanvasComponentEdit::RectMask2D(Some(value)))]);
        near(controls.runtime().frame().node(item).unwrap().clip.unwrap().x, expected);
    }
    let empty = RectMask2D { padding: [500.0, 0.0, 0.0, 0.0], ..original };
    commit(controls, "Empty mask", [(mask, CanvasComponentEdit::RectMask2D(Some(empty)))]);
    expect_issue(controls, mask, CanvasControlIssue::EmptyMask);
    assert!(!controls.draws(item));
    Ok(())
}

pub(super) fn reconnect(controls: &mut Controls, _: &Path) -> VerifyResult {
    let scroll = controls.entity(SCROLL);
    let content = controls.entity(CONTENT);
    let id = scene_record_id(controls.world(), content).unwrap();
    let baseline = *controls.world().get::<ScrollRect>(scroll).unwrap();
    assert_eq!(baseline.content.status(controls.world()), CanvasEntityBinding::Entity(id));
    let wrong_target = controls.entity("Confirm_Btn");
    let wrong = RuntimeCanvasEntityBinding::bind_in_world(controls.world(), wrong_target);
    for (value, issue) in [
        (ScrollRect { content: RuntimeCanvasEntityBinding::Unassigned, ..baseline }, CanvasControlIssue::ScrollContentUnassigned),
        (ScrollRect { viewport: wrong, ..baseline }, CanvasControlIssue::InvalidScrollViewport(CanvasBindingError::InvalidTarget)),
        (ScrollRect { content: wrong, ..baseline }, CanvasControlIssue::InvalidScrollContent(CanvasBindingError::InvalidTarget)),
    ] {
        commit(controls, "Set diagnostic binding", [(scroll, CanvasComponentEdit::ScrollRect(Some(value)))]);
        expect_issue(controls, scroll, issue);
    }
    commit(controls, "Restore source binding", [(scroll, CanvasComponentEdit::ScrollRect(Some(baseline)))]);
    let editor = &mut controls.editor;
    editor.state.select_entity(Some(content), &editor.app);
    editor.state.focus_panel = crate::state::FocusPanel::Hierarchy;
    editor_key(controls, KeyCode::Delete, ModifiersState::empty());
    assert!(controls.world().get_entity(content).is_err());
    assert_eq!(CanvasBindingSlot::ScrollContent.resolve(controls.world(), scroll), Err(CanvasBindingError::Missing(id)));
    assert_eq!(controls.world().get::<ScrollRect>(scroll).unwrap().content.status(controls.world()), CanvasEntityBinding::Missing(id));
    expect_issue(controls, scroll, CanvasControlIssue::InvalidScrollContent(CanvasBindingError::Missing(id)));

    editor_key(controls, KeyCode::KeyZ, ModifiersState::CONTROL);
    let restored = controls.entity(CONTENT);
    assert_eq!(scene_record_id(controls.world(), restored), Some(id));
    assert_eq!(CanvasBindingSlot::ScrollContent.resolve(controls.world(), scroll), Ok(restored));
    assert!(controls.runtime().frame().control_diagnostics().iter().all(|issue| issue.entity != scroll));
    controls.play();
    let baseline_offset = controls.offset();
    let wheel = controls.wheel([280.0, 160.0], [0.0, -1.0]);
    assert!(wheel.consumed && wheel.layout_changed);
    assert_eq!(wheel.scroll.unwrap().content, restored);
    near(controls.offset(), baseline_offset + 32.0);
    Ok(())
}

pub(super) fn reopen(controls: &mut Controls, output: &Path) -> VerifyResult {
    let mask = controls.entity("Outer_Mask");
    let scroll = controls.entity(SCROLL);
    let input = controls.entity(INPUT);
    let path = controls.editor.state.absolute_scene_path(Path::new(SCENE));
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let original_file = fs::read(&path)?;
    let original_meta = fs::read(&meta)?;
    let original = fields(controls);
    let updated = (
        RectMask2D { padding: [17.0, 2.0, 19.0, 4.0], ..original.0 },
        ScrollRect { normalized_position: [0.0, 0.4], ..original.1 },
        UiInputField { character_limit: 12, ..original.2.clone() },
    );
    commit(controls, "Edit Canvas controls", [
        (mask, CanvasComponentEdit::RectMask2D(Some(updated.0))),
        (scroll, CanvasComponentEdit::ScrollRect(Some(updated.1))),
        (input, CanvasComponentEdit::InputField(Some(updated.2.clone()))),
    ]);
    assert_eq!(fields(controls), updated);
    assert_eq!(controls.editor.state.undo(&mut controls.editor.app).as_deref(), Some("Edit Canvas controls"));
    assert_eq!(fields(controls), original);
    assert_eq!(controls.editor.state.redo(&mut controls.editor.app).as_deref(), Some("Edit Canvas controls"));
    assert_eq!(fields(controls), updated);

    // Save in the isolated project and restore the replay fixture even if a later assertion fails.
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> VerifyResult {
        controls.editor.state.save_current_scene(&mut controls.editor.app);
        assert!(!controls.editor.state.scene_dirty);
        let ron = load_scene_ron(&path)?;
        assert_eq!(ron.schema_version, SCENE_SCHEMA_VERSION);
        controls.editor.state.open_scene_document(Path::new(SCENE), &mut controls.editor.app)?;
        controls.resize(WIDE);
        expect_values(controls, &updated);
        expect_bindings(controls);
        assert_eq!(fs::read(&meta)?, original_meta);

        let bin_path = output.join("controls_roundtrip.mscene.bin");
        save_scene_bin(&bin_path, &ron)?;
        let archive_magic = format!("MSCENE{SCENE_SCHEMA_VERSION:02}");
        assert!(fs::read(&bin_path)?.starts_with(archive_magic.as_bytes()));
        let binary = load_scene_bin(&bin_path)?;
        assert_eq!(binary.schema_version, SCENE_SCHEMA_VERSION);
        me_scene::restore_scene_snapshot(&mut controls.editor.app.world, &binary);
        controls.resize(WIDE);
        expect_values(controls, &updated);
        expect_bindings(controls);
        Ok(())
    }));
    fs::write(&path, original_file)?;
    if fs::read(&meta)? != original_meta { fs::write(meta, original_meta)?; }
    match checked {
        Ok(result) => result,
        Err(error) => std::panic::resume_unwind(error),
    }
}

type Fields = (RectMask2D, ScrollRect, UiInputField);

fn fields(controls: &mut Controls) -> Fields {
    let (mask, scroll, input) = (controls.entity("Outer_Mask"), controls.entity(SCROLL), controls.entity(INPUT));
    (*controls.world().get(mask).unwrap(), *controls.world().get(scroll).unwrap(), controls.world().get::<UiInputField>(input).unwrap().clone())
}

fn expect_values(controls: &mut Controls, expected: &Fields) {
    let actual = fields(controls);
    assert_eq!(actual.0, expected.0);
    assert_eq!(actual.1.normalized_position, expected.1.normalized_position);
    assert_eq!(actual.2.character_limit, expected.2.character_limit);
}

fn expect_bindings(controls: &mut Controls) {
    for (slot, owner, target) in [
        (CanvasBindingSlot::ScrollViewport, SCROLL, "Viewport"),
        (CanvasBindingSlot::ScrollContent, SCROLL, CONTENT),
        (CanvasBindingSlot::InputText, INPUT, "Text"),
        (CanvasBindingSlot::InputPlaceholder, INPUT, "Placeholder"),
    ] {
        let (owner, target) = (controls.entity(owner), controls.entity(target));
        assert_eq!(slot.resolve(controls.world(), owner), Ok(target), "{slot:?}");
    }
}

fn commit<const N: usize>(controls: &mut Controls, label: &str, edits: [(Entity, CanvasComponentEdit); N]) {
    let ops = edits.into_iter().map(|(entity, component)| SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }).collect();
    assert!(controls.editor.state.commit_tx(&mut controls.editor.app, TransactionBatch { label: label.into(), ops }).is_some(), "{label}");
    controls.resize(WIDE);
}

fn expect_issue(controls: &Controls, entity: Entity, expected: CanvasControlIssue) {
    let diagnostics = controls.runtime().frame().control_diagnostics();
    assert!(diagnostics.iter().any(|issue| issue.entity == entity && issue.issue == expected), "missing {expected:?}: {diagnostics:?}");
}

fn editor_key(controls: &mut Controls, code: KeyCode, modifiers: ModifiersState) {
    let editor = &mut controls.editor;
    editor.controls.modifiers = modifiers;
    for pressed in [true, false] {
        editor.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.controls.modifiers = ModifiersState::empty();
}
