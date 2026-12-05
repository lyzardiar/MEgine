use super::{named, require, tick};
use crate::{canvas::PlayerCanvas, canvas_events::{CanvasEvent, KeyPhase}};
use me_app::App;
use me_ecs::{Entity, Mut, World};
use me_platform::{KeyCode, Modifiers};
use me_scene::{UiDropdown, UiInputField, UiText};
use me_script::localization_api::LocalizationRuntime;
use me_ui_bridge::{CanvasImeEvent, CanvasKeySample, CanvasRuntime, canvas_localization::{ResolvedCanvasTexts, effective_dropdown_caption, effective_ui_text}};
use serde_json::{Value, json};

pub(super) fn run(app: &mut App, canvas: &mut PlayerCanvas, apply: &impl Fn(&mut World) -> Result<(), String>, before_locale: &str) -> Result<Value, String> {
    let name_input = named(&mut app.world, "NameInput")?;
    let empty_placeholder = named(&mut app.world, "EmptyInputPlaceholder")?;
    let dropdown = named(&mut app.world, "LocaleDropdown")?;
    let echo = named(&mut app.world, "DropdownValueEcho")?;
    app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| {
        require(runtime.set_input_focus(world, Some(name_input)), "LC-06", "NameInput could not receive focus")?;
        let text = runtime.route_text(world, "User_9", 1);
        require(text.value_changed, "LC-06", "NameInput failed to accept User_9")?;
        runtime.route_key(world, CanvasKeySample { key: KeyCode::ArrowLeft, modifiers: Modifiers { shift: true, ..Default::default() }, time: 2 }, None);
        Ok::<_, String>(())
    })?;
    canvas.refresh(app);
    let prior = app.world.resource::<CanvasRuntime>().input_state(&app.world, name_input).ok_or("NameInput has no state")?;
    require(prior.selection.as_ref().is_some_and(|range| !range.is_empty()), "LC-06", "NameInput selection was not established")?;
    apply(&mut app.world)?;
    tick(app, canvas)?;
    let selected = app.world.resource::<CanvasRuntime>().input_state(&app.world, name_input).ok_or("NameInput lost state")?;
    require(selected.selection == prior.selection && selected.caret_index == prior.caret_index && selected.focused, "LC-06", "language switch changed caret, focus or selection")?;
    require(effective_ui_text(&app.world, empty_placeholder) == Some("请输入昵称"), "LC-06", "empty input placeholder did not refresh")?;
    app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| {
        runtime.route_ime(world, CanvasImeEvent::Preedit("同", Some((0, "同".len()))), 3);
    });
    canvas.refresh(app);
    let composing = app.world.resource::<CanvasRuntime>().input_state(&app.world, name_input).ok_or("NameInput lost state before IME check")?;
    require(composing.composing && !composing.preedit_underlines.is_empty(), "LC-06", "IME pre-edit was not established")?;
    require(app.world.resource_mut::<LocalizationRuntime>().set_locale(before_locale), "LC-06", "could not restore pre-check locale")?;
    tick(app, canvas)?;
    let after = app.world.resource::<CanvasRuntime>().input_state(&app.world, name_input).ok_or("NameInput lost state after IME switch")?;
    require(after.composing && after.committed_text == composing.committed_text && after.caret_index == composing.caret_index
        && after.selection == composing.selection && after.preedit_underlines == composing.preedit_underlines, "LC-06", "language switch changed the active IME composition")?;
    app.world.resource_scope(|world, mut runtime: Mut<CanvasRuntime>| {
        runtime.route_ime(world, CanvasImeEvent::Disabled, 4);
        runtime.set_input_focus(world, None);
    });
    let target = center(&app.world, dropdown)?;
    canvas.apply_frame(app, vec![CanvasEvent::left(Some(target), true), CanvasEvent::left(Some(target), false)], 0.0, &[], None)?;
    canvas.apply_frame(app, vec![CanvasEvent::Key { key: KeyCode::ArrowDown, phase: KeyPhase::Tap, modifiers: Modifiers::default() }], 0.0, &[], None)?;
    let popup = |world: &World| world.resource::<CanvasRuntime>().open_dropdown().copied().ok_or("LC-06: Dropdown popup closed");
    let opened = popup(&app.world)?;
    let selected = app.world.get::<UiDropdown>(dropdown).ok_or("Missing dropdown value")?.value;
    let original_caption = effective_dropdown_caption(&app.world, dropdown).unwrap_or_default().to_owned();
    let original_echo = app.world.get::<UiText>(echo).ok_or("Missing dropdown callback echo")?.text.clone();
    require(opened.highlighted_index == Some(2) && selected == 1, "LC-06", "fixture did not establish dropdown selected value 1 and highlighted index 2")?;
    apply(&mut app.world)?;
    tick(app, canvas)?;
    let refreshed = popup(&app.world)?;
    let latest_caption = effective_dropdown_caption(&app.world, dropdown).unwrap_or_default();
    let resolved = app.world.resource::<ResolvedCanvasTexts>();
    let options: Vec<_> = (0..3).map(|index| resolved.option(dropdown, index).map(|result| result.text.as_str())).collect();
    require(refreshed.host == opened.host && refreshed.highlighted_index == opened.highlighted_index, "LC-06", "language switch changed dropdown owner or highlight")?;
    require(app.world.get::<UiDropdown>(dropdown).is_some_and(|control| control.value == selected)
        && app.world.get::<UiText>(echo).is_some_and(|text| text.text == original_echo), "LC-06", "language switch changed dropdown value or emitted a value callback")?;
    require(latest_caption != original_caption && options.get(selected as usize).copied().flatten() == Some(latest_caption), "LC-06", format!("dropdown caption did not follow the localized selected option ({latest_caption:?}, {options:?})"))?;
    require(app.world.get::<UiInputField>(name_input).is_some_and(|input| input.text == "User_9"), "LC-06", "language switch changed the user's input")?;
    Ok(json!({"input":"User_9","selection_preserved":true,"ime_preserved":true,"dropdown_value":selected,"dropdown_highlight":refreshed.highlighted_index,"dropdown_caption":latest_caption,"dropdown_options":options,"value_callback_count":0}))
}

pub(super) fn center(world: &World, entity: Entity) -> Result<[f32; 2], String> {
    let bounds = world.resource::<CanvasRuntime>().frame().clipped_screen_rect(entity).ok_or_else(|| format!("{entity:?} has no visible screen bounds"))?;
    Ok([bounds.x + bounds.width / 2.0, bounds.y + bounds.height / 2.0])
}
