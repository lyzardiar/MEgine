use super::{Editor, FIELD, Result, SPRITE, RED, color, order, require};
use super::evidence::Observation;
use crate::controls_ctx::hover_name;
use crate::headless_prefab_overrides::editor::{bottom, center, find, label, node, right};
use crate::inspector_panel::prefab::{apply as editor_apply, prefab_ops};
use crate::state::OpenMenu;
use me_ui::{UiNode, UiRect, UiTree};
use serde_json::json;
use winit::{event::MouseButton, keyboard::{KeyCode, ModifiersState}};

pub(super) const CONFIRM: &str = "PrefabApplyConfirm";
pub(super) const SUBMIT: &str = "PrefabApplyConfirmBtn";
pub(super) const CANCEL: &str = "PrefabApplyCancelBtn";
pub(super) const FEEDBACK: &str = "PrefabApplyFeedback";
pub(super) const RETRY: &str = "PrefabApplyRetryBtn";
pub(super) const REVIEW: &str = "PrefabApplyReviewBtn";
pub(super) const RESCAN: &str = "PrefabRescanSourceBtn";
const POPUP: &str = "PrefabOverridesPopup";
const TOGGLE: &str = "PrefabOverridesBtn";

#[derive(Clone, Copy)]
pub(super) enum Entry {
    Field(&'static str),
    Component(&'static str),
    RemovedSprite,
    All,
}

impl Entry {
    pub fn action(self) -> &'static str {
        match self {
            Self::Field(_) => "FieldCtx_ApplyField",
            Self::Component(_) | Self::RemovedSprite => "CompCtx_ApplyPrefab",
            Self::All => "PrefabPopupApplyAllBtn",
        }
    }

    pub fn choose(self, editor: &mut Editor) -> Result {
        match self {
            Self::Field(control) => {
                editor.field("Fold_Sprite", control)?;
                editor.mouse(control, MouseButton::Right)
            }
            Self::Component(menu) => editor.click(menu),
            Self::RemovedSprite => {
                node(&editor.tree(), "PrefabRemovedComp_sprite")?;
                editor.click("CompMenu_Sprite")
            }
            Self::All => editor.click(TOGGLE),
        }
    }

    pub fn open(self, editor: &mut Editor) -> Result {
        self.choose(editor)?;
        editor.click(self.action())
    }
}

fn subtree<'a>(tree: &'a UiTree, root: &str) -> Result<Vec<&'a UiNode>> {
    let (id, _) = tree.iter().find(|(_, child)| child.name == root).ok_or_else(|| format!("missing UI control {root}"))?;
    let mut todo = vec![id];
    let mut nodes = Vec::new();
    while let Some(id) = todo.pop() {
        let Some(widget) = tree.get(id) else { continue; };
        todo.extend(widget.children.iter().rev());
        nodes.push(widget);
    }
    Ok(nodes)
}

fn join_text<'a>(nodes: impl IntoIterator<Item = &'a UiNode>) -> String {
    nodes.into_iter().filter_map(|widget| {
        let text = label(widget);
        (!text.is_empty()).then_some(text)
    }).collect::<Vec<_>>().join("\n")
}

pub(super) fn visible_text(tree: &UiTree) -> String { join_text(tree.iter().map(|(_, widget)| widget)) }

pub(super) fn confirmation(editor: &mut Editor, observation: &mut Observation, title: &str) -> Result<String> {
    let tree = editor.tree();
    let text = join_text(subtree(&tree, CONFIRM)?);
    let source = observation.relative(editor)?;
    observation.entries.push(json!({"step": "confirmation", "title": title, "text": text, "focus": editor.state.prefab_ui.keyboard}));
    require(text.contains(title), format!("confirmation missing {title}"))?;
    require(text.split_whitespace().collect::<String>().contains(&source), format!("confirmation missing full source path {source}"))?;
    let owner = editor.state.inspected_entity().and_then(|entity| editor.node(entity).ok()).map(|link| link.instance_root)
        .and_then(|root| editor.app.world.get::<me_scene::SceneName>(root)).ok_or("confirmation has no linked owner")?;
    require(text.contains(&owner.0), format!("confirmation missing owner instance {}", owner.0))?;
    if source.len() > 100 {
        let lines = subtree(&tree, "PrefabApplyDetails")?;
        let wrapped = lines.iter().filter(|widget| {
            let sample = label(widget);
            !sample.is_empty() && source.contains(sample)
        }).count();
        observation.entries.push(json!({"step": "wrapped_source_path", "label_lines": wrapped}));
        require(wrapped >= 2, "long source path did not wrap inside the details viewport")?;
    }
    node(&tree, SUBMIT)?;
    node(&tree, CANCEL)?;
    focus(editor, CANCEL)?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub(super) fn feedback(editor: &mut Editor, observation: &mut Observation, expected: &[&str]) -> Result<String> {
    let tree = editor.tree();
    let summary = join_text(subtree(&tree, FEEDBACK)?);
    let details = join_text(subtree(&tree, CONFIRM)?);
    observation.entries.push(json!({"step": "feedback", "summary": summary, "text": details, "focus": editor.state.prefab_ui.keyboard}));
    let lowered = summary.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    require(expected.iter().any(|item| lowered.contains(&item.to_ascii_lowercase())), format!("missing readable error/summary in {summary:?}"))?;
    Ok(details)
}

pub(super) fn impact(text: &str) -> Result {
    let text = text.to_ascii_lowercase();
    require(text.contains("instance") && (text.contains("update") || text.contains("inherit")), "confirmation missing sibling impact")
}

pub(super) fn blocked(editor: &mut Editor, action: &str, reasons: &[&str]) -> Result {
    let tree = editor.tree();
    if find(&tree, action).is_some() { editor.click(action)?; }
    let tree = editor.tree();
    let text = visible_text(&tree).split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    require(reasons.iter().any(|reason| text.contains(reason)), format!("disabled {action} missing readable reason"))?;
    require(find(&tree, SUBMIT).is_none(), format!("blocked {action} still offers source publication"))
}

pub(super) fn focus(editor: &Editor, id: &str) -> Result {
    let actual = focused(editor);
    require(actual.as_deref() == Some(id), format!("focus {actual:?}, expected {id}"))
}

pub(super) fn focused(editor: &Editor) -> Option<String> {
    if editor.state.open_menu == OpenMenu::None {
        prefab_ops::keyboard_target(&editor.state)
    } else { editor.state.prefab_ui.keyboard.clone() }
}

pub(super) fn submit(editor: &mut Editor) -> Result {
    editor.click(SUBMIT)?;
    drain_write(editor)
}

pub(super) fn drain_write(editor: &mut Editor) -> Result {
    require(editor_apply::writing(&editor.state), "Apply action did not schedule a write")?;
    let tree = editor.tree();
    require(join_text(subtree(&tree, FEEDBACK)?).contains("Applying"), "write phase missing Applying feedback")?;
    editor.key(KeyCode::Escape);
    require(editor_apply::writing(&editor.state), "Escape ended the pending write")?;
    editor_apply::finish_write(&mut editor.state, &mut editor.app);
    require(!editor_apply::writing(&editor.state), "Apply write did not complete")
}

pub(super) fn rescan(editor: &mut Editor) -> Result {
    let tree = editor.tree();
    let at = center(node(&tree, RESCAN)?.computed_rect);
    require(hover_name(&tree, at[0], at[1]) == RESCAN, "Re-scan action center is occluded")?;
    editor.mouse_at(at, MouseButton::Left);
    Ok(())
}

fn closed(editor: &mut Editor) -> Result {
    require(find(&editor.tree(), CONFIRM).is_none(), "Apply confirmation remained open")
}

pub(super) fn prepare(editor: &mut Editor, observation: &mut Observation) -> Result<super::evidence::Snapshot> {
    color(editor, 101, RED)?;
    let before = observation.capture(editor, "authored")?;
    FIELD.open(editor)?;
    confirmation(editor, observation, "Apply Field")?;
    Ok(before)
}

fn cancel(editor: &mut Editor, observation: &mut Observation, dismiss: impl FnOnce(&mut Editor) -> Result, expected_focus: Option<&str>) -> Result {
    let before = prepare(editor, observation)?;
    dismiss(editor)?;
    closed(editor)?;
    if let Some(id) = expected_focus { focus(editor, id)?; }
    before.unchanged(&observation.capture(editor, "cancelled")?)
}

pub(super) fn cancel_button(editor: &mut Editor, observation: &mut Observation) -> Result {
    cancel(editor, observation, |editor| editor.click(CANCEL), Some("OpenColor_Sprite"))
}

pub(super) fn cancel_escape(editor: &mut Editor, observation: &mut Observation) -> Result {
    cancel(editor, observation, |editor| { editor.key(KeyCode::Escape); Ok(()) }, Some("OpenColor_Sprite"))
}

pub(super) fn cancel_outside(editor: &mut Editor, observation: &mut Observation) -> Result {
    cancel(editor, observation, |editor| {
        let tree = editor.tree();
        let inspector = node(&tree, "InspectorOuter")?.computed_rect;
        let popup = node(&tree, POPUP)?.computed_rect;
        let at = [(inspector.x + popup.x) * 0.5, center(inspector)[1]];
        require(inspector.contains(at[0], at[1]) && !popup.contains(at[0], at[1]), "outside click lacks an Inspector gutter")?;
        let owner = editor.state.inspected_entity();
        editor.mouse_at(at, MouseButton::Left);
        require(editor.state.inspected_entity() == owner, "Inspector gutter click changed the selected owner")
    }, Some("OpenColor_Sprite"))
}

pub(super) fn cancel_selection(editor: &mut Editor, observation: &mut Observation) -> Result {
    let before = prepare(editor, observation)?;
    for target in [201, 100] {
        editor.select(target)?;
        closed(editor)?;
        require(editor.state.prefab_ui.keyboard.as_deref() != Some("OpenColor_Sprite"), "old field stole focus during selection")?;
        editor.select(101)?;
        FIELD.open(editor)?;
        confirmation(editor, observation, "Apply Field")?;
    }
    editor.click(CANCEL)?;
    before.unchanged(&observation.capture(editor, "selection_cancelled")?)
}

pub(super) fn window_blur(editor: &mut Editor, observation: &mut Observation) -> Result {
    cancel(editor, observation, |editor| {
        editor.window_blur();
        require(editor.state.prefab_ui.keyboard.as_deref() != Some(CANCEL), "confirmation Cancel kept focus after window blur")
    }, None)
}

pub(super) fn play(editor: &mut Editor, observation: &mut Observation) -> Result {
    let before = prepare(editor, observation)?;
    editor.click("PlayButton")?;
    require(editor.state.is_playing, "Play button did not enter Play")?;
    closed(editor)?;
    editor.select(101)?;
    for entry in [FIELD, SPRITE, Entry::All] {
        // Disabled routes may be omitted from the Inspector or rendered without a dispatch ID.
        let _ = entry.choose(editor);
        let tree = editor.tree();
        if find(&tree, entry.action()).is_some() { editor.click(entry.action())?; }
        closed(editor)?;
        editor.key(KeyCode::Escape);
    }
    let saved = super::evidence::Pair::read(&observation.path)?;
    require(saved == before.pair, "Play wrote the Prefab source")?;
    editor.click("PlayButton")?;
    require(!editor.state.is_playing, "Play button did not Stop")?;
    before.unchanged(&observation.capture(editor, "stopped")?)
}

pub(super) fn keyboard(editor: &mut Editor, observation: &mut Observation) -> Result {
    let before = prepare(editor, observation)?;
    editor.shortcut(KeyCode::KeyZ);
    before.unchanged(&observation.capture(editor, "blocked_global_undo")?)?;
    editor.key(KeyCode::Enter);
    closed(editor)?;
    before.unchanged(&observation.capture(editor, "first_enter_cancelled")?)?;
    FIELD.open(editor)?;
    confirmation(editor, observation, "Apply Field")?;
    editor.keys(KeyCode::Tab, ModifiersState::SHIFT);
    focus(editor, SUBMIT)?;
    editor.key(KeyCode::Tab);
    focus(editor, CANCEL)?;
    editor.key(KeyCode::Tab);
    focus(editor, SUBMIT)?;
    editor.key(KeyCode::Enter);
    drain_write(editor)?;
    let after = observation.capture(editor, "keyboard_applied")?;
    let mut expected = super::source_from(&before)?;
    super::source_member(&mut expected, 11)?.sprite.as_mut().ok_or("source sprite missing")?.color = RED;
    super::written(&before, &after, expected, 1, editor)?;
    focus(editor, "OpenColor_Sprite")
}

pub(super) fn component_fallback(editor: &mut Editor, observation: &mut Observation) -> Result {
    editor.select(101)?;
    super::edit(editor, 101, "sprite", None)?;
    let before = observation.capture(editor, "removed_override")?;
    Entry::RemovedSprite.open(editor)?;
    confirmation(editor, observation, "Apply Component")?;
    submit(editor)?;
    let after = observation.capture(editor, "component_removed_from_source")?;
    let mut expected = super::source_from(&before)?;
    super::source_member(&mut expected, 11)?.sprite = None;
    super::written(&before, &after, expected, 1, editor)?;
    require(find(&editor.tree(), "PrefabRemovedComp_sprite").is_none(), "applied removal kept its ghost row")?;
    focus(editor, TOGGLE)
}

pub(super) fn narrow_field(editor: &mut Editor, observation: &mut Observation) -> Result { narrow(editor, observation, FIELD, "Apply Field", "OpenColor_Sprite") }
pub(super) fn narrow_component(editor: &mut Editor, observation: &mut Observation) -> Result { narrow(editor, observation, SPRITE, "Apply Component", "CompMenu_Sprite") }
pub(super) fn narrow_all(editor: &mut Editor, observation: &mut Observation) -> Result { narrow(editor, observation, Entry::All, "Apply All", TOGGLE) }

fn narrow(editor: &mut Editor, observation: &mut Observation, entry: Entry, title: &str, expected_focus: &str) -> Result {
    color(editor, 101, RED)?;
    order(editor)?;
    let before = observation.capture(editor, "authored")?;
    entry.open(editor)?;
    confirmation(editor, observation, title)?;
    geometry(editor, observation, &[CANCEL, SUBMIT])?;
    editor.key(KeyCode::Tab);
    focus(editor, SUBMIT)?;
    geometry(editor, observation, &[CANCEL, SUBMIT])?;
    editor.key(KeyCode::Escape);
    let tree = editor.tree();
    require(find(&tree, CONFIRM).is_none(), "narrow Escape did not close confirmation")?;
    if matches!(entry, Entry::All) && find(&tree, POPUP).is_some() {
        require(editor.state.prefab_ui.keyboard.as_deref().is_some_and(|id| id.starts_with("PrefabOvrItem_")), "Apply All did not return to the first remaining override")?;
    } else { focus(editor, expected_focus)?; }
    before.unchanged(&observation.capture(editor, "narrow_cancelled")?)
}

pub(super) fn geometry(editor: &mut Editor, observation: &mut Observation, actions: &[&str]) -> Result {
    let tree = editor.tree();
    let inspector = node(&tree, "InspectorOuter")?.computed_rect;
    let popup = node(&tree, POPUP)?.computed_rect;
    let confirm = node(&tree, CONFIRM)?.computed_rect;
    let nodes = subtree(&tree, CONFIRM)?;
    let overflow = nodes.iter().filter(|widget| widget.computed_rect.width > 0.0).map(|widget| {
        let rect = widget.computed_rect;
        (popup.x - rect.x).max(right(rect) - right(popup)).max(0.0)
    }).fold(0.0, f32::max);
    let mut targets: Vec<(&str, UiRect, String)> = Vec::new();
    for &id in actions {
        let rect = nodes.iter().find(|widget| widget.name == id).ok_or_else(|| format!("missing confirmation action {id}"))?.computed_rect;
        let [x, y] = center(rect);
        targets.push((id, rect, hover_name(&tree, x, y)));
    }
    observation.entries.push(json!({"step": "geometry", "window": [880, 640], "inspector_px": inspector.width, "popup_px": popup.width,
        "confirm_px": confirm.width, "net_px": targets.first().map(|(_, rect, _)| rect.width), "horizontal_overflow_px": overflow,
        "controls": targets.iter().map(|(id, rect, hit)| json!({"id": id, "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height, "center_hit": hit})).collect::<Vec<_>>()}));
    let near = |actual: f32, expected: f32| (actual - expected).abs() <= 0.01;
    require(near(inspector.width, 200.0) && near(popup.width, 192.0) && near(confirm.width, 180.0)
        && near(popup.x - inspector.x, 4.0) && near(right(inspector) - right(popup), 4.0),
        format!("wrong 200/192/4 px narrow geometry: Inspector {inspector:?}, popup {popup:?}"))?;
    require(overflow <= 0.01, format!("horizontal overflow {overflow} px"))?;
    for (index, (id, rect, hit)) in targets.iter().enumerate() {
        require(near(rect.width, 180.0) && near(rect.x - popup.x, 6.0) && rect.height >= 24.0 && rect.y >= popup.y && bottom(*rect) <= bottom(popup) + 0.01,
            format!("{id} lacks a full-width, fully visible 180×24 px target: {rect:?}"))?;
        require(hit.as_str() == *id, format!("{id} center hit {hit:?}"))?;
        for (other, previous, _) in &targets[..index] {
            require(bottom(*rect) <= previous.y + 0.01 || bottom(*previous) <= rect.y + 0.01, format!("{id} overlaps {other}"))?;
        }
    }
    if let Some(id) = editor.state.prefab_ui.keyboard.as_deref().filter(|id| actions.contains(id)) {
        let style = node(&tree, id)?.style;
        require(style.border_width > 0.0 && style.border_color == crate::theme_ext::pk::PINK, format!("focus ring not drawn on {id}"))?;
    }
    Ok(())
}

pub(super) fn wrapped_error(editor: &mut Editor, observation: &mut Observation, message: &str) -> Result {
    let tree = editor.tree();
    let compact = message.split_whitespace().collect::<String>();
    let labels = subtree(&tree, "PrefabApplyDetails")?.into_iter().filter_map(|widget| {
        let text = label(widget).split_whitespace().collect::<String>();
        (!text.is_empty() && compact.contains(&text)).then_some(text)
    }).collect::<Vec<_>>();
    observation.entries.push(json!({"step": "wrapped_error", "label_lines": labels.len()}));
    require(labels.len() >= 2 && labels.concat() == compact, "full refresh cause did not occupy multiple contained lines")
}
