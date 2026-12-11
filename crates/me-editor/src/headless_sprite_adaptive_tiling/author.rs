use super::{Editor, Entity, NARROW, Path, Result, Value, WIDE, control, game, json, open, rect, rect_values, require, reset, sprite, text};
use crate::keyboard::EditorKeyInput;
use me_base::{SpriteDrawMode, sprite_geometry::SpriteTileMode};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const DRAW: &str = "SpriteDrawModePickBtn";
const TILE: &str = "SpriteTileModePickBtn";
const TRACK: &str = "SpriteStretchTrack";
const VALUE: &str = "SpriteStretchValue";
const ERROR: &str = "SpriteStretchValueError";
const NATURAL: &str = "SpriteSizeNaturalBtn";
const NONE: ModifiersState = ModifiersState::empty();
const CONTROL: ModifiersState = ModifiersState::CONTROL;
const SIZE: [f32; 2] = [21.5, 14.0];

fn threshold_text(editor: &mut Editor) -> Result<String> {
    let tree = editor.tree();
    if control(&tree, "SpriteStretchValue::draft").is_some() { text(&tree, "SpriteStretchValue::draft") }
    else { text(&tree, "SpriteStretchValue::value") }
}

fn pick(editor: &mut Editor, id: &str, index: usize) -> Result {
    editor.click(id)?;
    editor.click(&format!("CanvasPick_{id}_{index}"))
}

fn edit(editor: &mut Editor, id: &str, value: &str) -> Result {
    editor.click(id)?;
    editor.key(KeyCode::KeyA, CONTROL);
    if value.is_empty() {
        editor.key(KeyCode::Backspace, NONE);
    } else {
        editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(value) });
    }
    Ok(())
}

fn enter(editor: &mut Editor, id: &str, value: &str) -> Result {
    edit(editor, id, value)?;
    editor.key(KeyCode::Enter, NONE);
    Ok(())
}

fn setup(editor: &mut Editor) -> Result<Entity> {
    let entity = reset(editor)?;
    pick(editor, DRAW, 2)?;
    pick(editor, TILE, 1)?;
    enter(editor, "CanvasEdit_SpriteSizeX", "21.5")?;
    enter(editor, "CanvasEdit_SpriteSizeY", "14")?;
    require(sprite(editor, entity)?.size == Some(SIZE), "size inputs failed to set 21.5 × 14")?;
    Ok(entity)
}

fn fields(editor: &mut Editor, tile: bool, threshold: bool, size: bool) -> Result {
    let tree = editor.tree();
    for (id, visible) in [(TILE, tile), (TRACK, threshold), (VALUE, threshold), ("CanvasEdit_SpriteSizeX", size), ("CanvasEdit_SpriteSizeY", size), (NATURAL, size)] {
        require(control(&tree, id).is_some() == visible, format!("{id} visibility should be {visible}"))?;
    }
    Ok(())
}

pub(super) fn visibility(editor: &mut Editor) -> Result<Value> {
    let panel = reset(editor)?;
    let empty = editor.select("New Sprite")?;
    require(editor.app.world.get::<me_render::SpriteRenderer>(empty).is_none(), "New Sprite already had a renderer")?;
    for id in ["OpenAddCompBtn", "MenuSub_comp-render-2d", "Add2D_Sprite"] { editor.click(id)?; }
    let authored = sprite(editor, empty)?;
    require(authored.draw_mode == SpriteDrawMode::Simple && authored.tile_mode == SpriteTileMode::Continuous && authored.adaptive_threshold == 0.5 && authored.size.is_none(), "missing default Sprite fields")?;
    fields(editor, false, false, false)?;
    editor.select(super::PANEL)?;
    pick(editor, DRAW, 1)?;
    fields(editor, false, false, true)?;
    pick(editor, DRAW, 2)?;
    fields(editor, true, false, true)?;
    pick(editor, TILE, 1)?;
    fields(editor, true, true, true)?;
    require(threshold_text(editor)? == "0.5", "first Adaptive threshold must display 0.5")?;
    let tree = editor.tree();
    let [track, value] = [rect(&tree, TRACK)?, rect(&tree, VALUE)?];
    require((track.y - value.y).abs() <= 1.0 && (value.width - 88.0).abs() <= 1.0 && (value.x - track.x - track.width - 8.0).abs() <= 1.0, "wide Stretch Value controls must share one row with an 88 px number and 8 px gap")?;
    enter(editor, VALUE, "0.75")?;
    enter(editor, "CanvasEdit_SpriteSizeX", "21.5")?;
    enter(editor, "CanvasEdit_SpriteSizeY", "14")?;
    pick(editor, TILE, 0)?;
    fields(editor, true, false, true)?;
    pick(editor, DRAW, 0)?;
    fields(editor, false, false, false)?;
    pick(editor, DRAW, 2)?;
    fields(editor, true, false, true)?;
    pick(editor, TILE, 1)?;
    require(sprite(editor, panel)?.size == Some(SIZE) && threshold_text(editor)? == "0.75", "mode switches lost hidden author data")?;
    editor.select("Canvas Image")?;
    fields(editor, false, false, false)?;
    Ok(json!({"wide_inspector_px": rect(&tree, "InspectorBody")?.width, "track": rect_values(track), "number": rect_values(value), "restored_threshold": 0.75, "retained_size": SIZE}))
}

pub(super) fn text_values(editor: &mut Editor) -> Result<Value> {
    let panel = setup(editor)?;
    let mut changes = Vec::new();
    for (input, expected, size_x, quads, axes) in [
        ("0", 0.0, "16", 12, ["X: Tile", "Y: Tile"]),
        ("1", 1.0, "26", 12, ["X: Tile", "Y: Stretch"]),
        ("0.75", 0.75, "21.5", 9, ["X: Stretch", "Y: Stretch"]),
    ] {
        enter(editor, "CanvasEdit_SpriteSizeX", size_x)?;
        let before = editor.history().0;
        enter(editor, VALUE, input)?;
        require(editor.history().0 == before + 1 && sprite(editor, panel)?.adaptive_threshold == expected && threshold_text(editor)? == input,
            format!("{input} failed to commit exactly once and round-trip in the field"))?;
        game::assert_preview(editor, panel, quads, axes)?;
        changes.push(json!({"value": expected, "quads": quads, "axes": axes}));
    }
    let history = editor.history();
    for input in ["", "NaN", "inf", "abc", "-0.01", "1.01", "1.00000001"] {
        enter(editor, VALUE, input)?;
        let tree = editor.tree();
        require(text(&tree, ERROR)? == "Enter a finite value from 0 to 1." && threshold_text(editor)? == "0.75", format!("{input:?} was not rejected with feedback"))?;
        require(editor.history() == history && sprite(editor, panel)?.adaptive_threshold == 0.75, format!("illegal input {input:?} changed data or history"))?;
    }
    edit(editor, VALUE, "1.01")?;
    editor.key(KeyCode::Tab, NONE);
    require(control(&editor.tree(), ERROR).is_some() && editor.history() == history, "Tab did not reject invalid input without adding history")?;
    enter(editor, VALUE, "0.75")?;
    require(editor.history() == history && control(&editor.tree(), ERROR).is_none(), "same-value submission changed history or retained the error")?;
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    Ok(json!({"committed_values": changes, "rejected_values": 8, "unchanged_history": history.0}))
}

pub(super) fn keyboard(editor: &mut Editor, output: &Path) -> Result<Value> {
    let panel = reset(editor)?;
    editor.layout(NARROW, 200.0);
    editor.click(DRAW)?;
    editor.key(KeyCode::Escape, NONE);
    focused(editor, DRAW, DRAW)?;
    editor.key(KeyCode::Enter, NONE);
    editor.key(KeyCode::ArrowDown, NONE);
    editor.key(KeyCode::ArrowDown, NONE);
    editor.key(KeyCode::Enter, NONE);
    require(sprite(editor, panel)?.draw_mode == SpriteDrawMode::Tiled, "keyboard Draw Mode picker failed to select Tiled")?;
    editor.key(KeyCode::Tab, NONE);
    focused(editor, TILE, TILE)?;
    editor.key(KeyCode::Space, NONE);
    editor.key(KeyCode::ArrowDown, NONE);
    editor.key(KeyCode::Enter, NONE);
    require(sprite(editor, panel)?.tile_mode == SpriteTileMode::Adaptive, "keyboard Tile Mode picker failed to select Adaptive")?;
    let stops = [(TRACK, TRACK), (VALUE, VALUE), ("SpriteSizeX", "CanvasEdit_SpriteSizeX"), ("SpriteSizeY", "CanvasEdit_SpriteSizeY"), (NATURAL, NATURAL)];
    let mut forward = Vec::new();
    for (focus, id) in stops {
        editor.key(KeyCode::Tab, NONE);
        forward.push((focus, rect_values(focused(editor, focus, id)?)));
    }
    for (focus, id) in stops[..4].iter().rev().copied().chain([(TILE, TILE), (DRAW, DRAW)]) {
        editor.key(KeyCode::Tab, ModifiersState::SHIFT);
        focused(editor, focus, id)?;
    }
    editor.key(KeyCode::Tab, NONE);
    editor.key(KeyCode::Tab, NONE);
    focused(editor, TRACK, TRACK)?;
    editor.key(KeyCode::KeyZ, CONTROL);
    focused(editor, TILE, TILE)?;
    fields(editor, true, false, true)?;
    editor.key(KeyCode::KeyY, CONTROL);
    editor.key(KeyCode::Tab, NONE);
    focused(editor, TRACK, TRACK)?;
    let before = editor.history().0;
    for (key, value) in [(KeyCode::Home, 0.0_f32), (KeyCode::ArrowRight, 0.01), (KeyCode::ArrowDown, 0.0), (KeyCode::End, 1.0)] {
        editor.key(key, NONE);
        require((sprite(editor, panel)?.adaptive_threshold - value).abs() <= 1e-6, format!("track key {key:?} failed"))?;
    }
    editor.key(KeyCode::ArrowUp, NONE);
    editor.route_key(EditorKeyInput { code: Some(KeyCode::ArrowLeft), pressed: true, repeat: true, text: None });
    require(editor.history().0 == before + 4 && sprite(editor, panel)?.adaptive_threshold == 1.0, "track key repeat or endpoint added a transaction")?;
    enter(editor, VALUE, "1.01")?;
    let tree = editor.reveal_control(ERROR)?;
    let body = rect(&tree, "InspectorBody")?;
    let [track, number, error] = [rect(&tree, TRACK)?, rect(&tree, VALUE)?, rect(&tree, ERROR)?];
    require((body.width - 200.0).abs() <= 1.0 && track.y < number.y && number.y < error.y && track.height >= 24.0 && number.height >= 24.0 && error.x >= body.x && error.x + error.width <= body.x + body.width + 1.0,
        format!("200 px narrow layout failed: body={body:?} track={track:?} number={number:?} error={error:?}"))?;
    editor.render(&tree, NARROW)?.save(output.join("inspector-narrow-invalid.png"))?;
    edit(editor, VALUE, "0.25")?;
    editor.key(KeyCode::Escape, NONE);
    require(sprite(editor, panel)?.adaptive_threshold == 1.0 && editor.history().0 == before + 4, "Esc committed a numeric draft")?;
    Ok(json!({"inspector_px": body.width, "forward_focus": forward, "error": rect_values(error)}))
}

fn focused(editor: &mut Editor, focus: &str, id: &str) -> Result<me_ui::UiRect> {
    let tree = editor.tree();
    let actual = editor.state.numeric_field.as_deref().or(editor.state.canvas_controls.focus.as_deref());
    require(actual == Some(focus), format!("expected focus {focus}, found {actual:?}"))?;
    let view = rect(&tree, "InspectorBody")?;
    let r = rect(&tree, id)?;
    require(r.height >= 24.0 && r.y >= view.y - 1.0 && r.y + r.height <= view.y + view.height + 1.0, format!("focused {id} is clipped: control={r:?}, inspector={view:?}"))?;
    Ok(r)
}

pub(super) fn drag(editor: &mut Editor, output: &Path) -> Result<Value> {
    let panel = setup(editor)?;
    let history = editor.history();
    let (start, end) = track_span(editor)?;
    game::assert_preview(editor, panel, 12, ["X: Tile", "Y: Stretch"])?;
    pointer(editor, start, Some(ElementState::Pressed));
    pointer(editor, end, None);
    require(editor.history() == history && sprite(editor, panel)?.adaptive_threshold == 0.5, "drag wrote component data or history before release")?;
    let draft = crate::inspector_2d::adaptive::preview(&editor.state, panel).ok_or("track did not create a preview")?;
    require((draft - 0.75).abs() < 1e-5 && (threshold_text(editor)?.parse::<f32>()? - draft).abs() < 1e-5, "threshold field did not mirror the active drag")?;
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    let tree = editor.tree();
    editor.render(&tree, WIDE)?.save(output.join("inspector-wide-drag.png"))?;
    game::capture(editor, game::CAPTURE)?.save(output.join("game-drag.png"))?;
    pointer(editor, end, Some(ElementState::Released));
    require(editor.history().0 == history.0 + 1 && (sprite(editor, panel)?.adaptive_threshold - draft).abs() < 1e-5, "drag did not commit exactly once on release")?;
    editor.key(KeyCode::KeyZ, CONTROL);
    game::assert_preview(editor, panel, 12, ["X: Tile", "Y: Stretch"])?;
    editor.key(KeyCode::KeyY, CONTROL);
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    let after = editor.history();
    for cancel in ["Esc", "capture loss", "selection change"] {
        let (start, end) = track_span(editor)?;
        pointer(editor, end, Some(ElementState::Pressed));
        pointer(editor, start, None);
        match cancel {
            "Esc" => editor.key(KeyCode::Escape, NONE),
            "capture loss" => editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app),
            _ => {
                let other = editor.entity("Painter Back")?;
                editor.click(&format!("EntityRow_{}", other.to_bits()))?;
                require(editor.state.selected == Some(other), "hierarchy click did not switch the inspected Sprite")?;
            }
        }
        pointer(editor, start, Some(ElementState::Released));
        require(editor.history() == after && (sprite(editor, panel)?.adaptive_threshold - draft).abs() < 1e-5
            && crate::inspector_2d::adaptive::preview(&editor.state, panel).is_none(), format!("{cancel} leaked the draft or created a transaction"))?;
        editor.select(super::PANEL)?;
    }
    edit(editor, VALUE, "0.25")?;
    editor.key(KeyCode::Escape, NONE);
    require(editor.history() == after && (sprite(editor, panel)?.adaptive_threshold - draft).abs() < 1e-5, "Esc committed the threshold text draft")?;
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    author_history(editor, panel)?;
    Ok(json!({"draft_threshold": draft, "history_before": history.0, "history_after": after.0, "quad_counts": [12, 9, 12, 9], "cancellations": 4, "author_undo_redo": ["Draw Mode", "Tile Mode", "Stretch Value"]}))
}

fn author_history(editor: &mut Editor, panel: Entity) -> Result {
    let before = editor.history().0;
    pick(editor, DRAW, 1)?;
    require(editor.history().0 == before + 1, "Draw Mode did not commit one transaction")?;
    fields(editor, false, false, true)?;
    game::submissions(editor, panel, 9)?;
    editor.key(KeyCode::KeyZ, CONTROL);
    fields(editor, true, true, true)?;
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    editor.key(KeyCode::KeyY, CONTROL);
    require(sprite(editor, panel)?.draw_mode == SpriteDrawMode::Sliced, "Draw Mode redo did not restore Sliced")?;
    fields(editor, false, false, true)?;
    game::submissions(editor, panel, 9)?;
    editor.key(KeyCode::KeyZ, CONTROL);

    pick(editor, TILE, 0)?;
    require(editor.history().0 == before + 1, "Tile Mode did not commit one transaction")?;
    fields(editor, true, false, true)?;
    game::submissions(editor, panel, 16)?;
    editor.key(KeyCode::KeyZ, CONTROL);
    fields(editor, true, true, true)?;
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    editor.key(KeyCode::KeyY, CONTROL);
    require(sprite(editor, panel)?.tile_mode == SpriteTileMode::Continuous, "Tile Mode redo did not restore Continuous")?;
    fields(editor, true, false, true)?;
    game::submissions(editor, panel, 16)?;
    editor.key(KeyCode::KeyZ, CONTROL);

    enter(editor, VALUE, "0.5")?;
    require(editor.history().0 == before + 1, "Stretch Value did not commit one transaction")?;
    game::assert_preview(editor, panel, 12, ["X: Tile", "Y: Stretch"])?;
    editor.key(KeyCode::KeyZ, CONTROL);
    game::assert_preview(editor, panel, 9, ["X: Stretch", "Y: Stretch"])?;
    editor.key(KeyCode::KeyY, CONTROL);
    require(sprite(editor, panel)?.adaptive_threshold == 0.5, "Stretch Value redo did not restore 0.5")?;
    game::assert_preview(editor, panel, 12, ["X: Tile", "Y: Stretch"])
}

fn track_span(editor: &mut Editor) -> Result<([f32; 2], [f32; 2])> {
    let r = rect(&editor.reveal_control(TRACK)?, TRACK)?;
    let y = r.y + r.height * 0.5;
    Ok(([r.x + r.width * 0.5, y], [r.x + r.width * 0.75, y]))
}

fn pointer(editor: &mut Editor, [x, y]: [f32; 2], edge: Option<ElementState>) {
    let tree = editor.tree();
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    if let Some(edge) = edge {
        let tree = editor.tree();
        editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    }
    editor.app.tick_edit_only();
}

pub(super) fn archives(editor: &mut Editor) -> Result<Value> {
    let panel = setup(editor)?;
    enter(editor, VALUE, "0.75")?;
    pick(editor, DRAW, 1)?;
    let project = editor.state.project_root.clone();
    let mut paths = Vec::new();
    for file in ["Adaptive-Hidden.mscene.ron", "Adaptive-Hidden.mscene.bin"] {
        let path = project.join("assets").join(file);
        editor.state.active_scene_name = file.into();
        editor.state.active_scene_path = Some(path.clone());
        editor.state.save_current_scene(&mut editor.app);
        require(path.is_file() && !editor.state.scene_dirty, format!("could not save {file}"))?;
        let mut reopened = Editor::new(&project, editor.gpu.clone());
        let panel = open(&mut reopened, &path)?;
        fields(&mut reopened, false, false, true)?;
        let hidden = sprite(&reopened, panel)?;
        require(hidden.draw_mode == SpriteDrawMode::Sliced && hidden.tile_mode == SpriteTileMode::Adaptive && hidden.adaptive_threshold == 0.75 && hidden.size == Some(SIZE), format!("{file} lost hidden data"))?;
        pick(&mut reopened, DRAW, 2)?;
        require(threshold_text(&mut reopened)? == "0.75", format!("{file} reopened with incorrect Stretch Value"))?;
        game::assert_preview(&mut reopened, panel, 9, ["X: Stretch", "Y: Stretch"])?;
        paths.push(file);
    }
    require(sprite(editor, panel)?.draw_mode == SpriteDrawMode::Sliced, "cold reopen changed the original author session")?;
    let old = reset(editor)?;
    require(sprite(editor, old)?.tile_mode == SpriteTileMode::Continuous && sprite(editor, old)?.adaptive_threshold == 0.5, "legacy RON missing fields did not use independent defaults")?;
    pick(editor, DRAW, 2)?;
    enter(editor, "CanvasEdit_SpriteSizeX", "31")?;
    enter(editor, "CanvasEdit_SpriteSizeY", "21")?;
    game::submissions(editor, old, 25)?;

    let ron = std::fs::read_to_string(project.join("assets").join(paths[0]))?;
    for (field, mode, threshold, quads) in [
        ("tile_mode: Adaptive", SpriteTileMode::Continuous, 0.75, 16),
        ("adaptive_threshold: 0.75", SpriteTileMode::Adaptive, 0.5, 12),
    ] {
        let (mut kept, mut removed) = (String::new(), 0);
        for line in ron.lines() {
            if line.trim().trim_end_matches(',') == field { removed += 1; continue; }
            kept.push_str(line);
            kept.push('\n');
        }
        require(removed == 1, format!("expected one {field} field in the saved RON"))?;
        let (name, _) = field.split_once(':').ok_or("missing RON field name")?;
        let path = project.join("assets").join(format!("Missing-{name}.mscene.ron"));
        std::fs::write(&path, kept)?;
        let mut reopened = Editor::new(&project, editor.gpu.clone());
        let panel = open(&mut reopened, &path)?;
        fields(&mut reopened, false, false, true)?;
        pick(&mut reopened, DRAW, 2)?;
        let loaded = sprite(&reopened, panel)?;
        require((loaded.tile_mode, loaded.adaptive_threshold, loaded.size) == (mode, threshold, Some(SIZE)), format!("missing {field} changed another author value"))?;
        fields(&mut reopened, true, mode == SpriteTileMode::Adaptive, true)?;
        game::submissions(&mut reopened, panel, quads)?;
    }

    let frozen = "FrozenSpriteV72.mscene.bin";
    let frozen_path = project.join("assets").join(frozen);
    std::fs::write(&frozen_path, include_bytes!("../../../me-scene/tests/fixtures/sprite-adaptive-v72.bin"))?;
    let mut reopened = Editor::new(&project, editor.gpu.clone());
    reopened.state.open_scene_document(&frozen_path, &mut reopened.app)?;
    let panel = reopened.select("GemWest_FlipX")?;
    let loaded = sprite(&reopened, panel)?;
    require(loaded.draw_mode == SpriteDrawMode::Tiled && loaded.tile_mode == SpriteTileMode::Continuous && loaded.adaptive_threshold == 0.5 && loaded.flip_x && loaded.size == Some([31.0, 21.0]),
        "frozen MSCENE72 lost Tiled mode, flip, dimensions, or legacy tiling defaults")?;
    fields(&mut reopened, true, false, true)?;
    Ok(json!({"archives": paths, "threshold": 0.75, "size": SIZE, "legacy_ron_quads": 25, "partial_ron_quads": [16, 12], "legacy_bin": frozen, "legacy_defaults": ["Continuous", "0.5"]}))
}
