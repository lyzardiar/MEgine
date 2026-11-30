use super::*;
use crate::game_input::GameInputState;
use me_base::{SpriteDrawMode, Vec2};
use me_ecs::{ParentEntity, WorldTransform};
use me_render::{Camera3D, Light2D, LightMode2D, SpriteRenderer};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, GridConstraint, LayoutGroupKind, RectMask2D, RectTransform, RuntimeCanvasEntityBinding,
    ScrollMovementType, ScrollRect, UiButton, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup, UiText, animation_2d::AnimationRuntime2D};
use me_ui::{CanvasTextLayout, SelectableVisualState, TextAlignV};
use report::{Checks, luma, near};

const COLD: [u8; 4] = [240, 246, 252, 255];
const MUTED: [u8; 4] = [148, 163, 184, 255];
const GOLD: [u8; 4] = [251, 191, 36, 255];
const CLEAR_COLOR: [u8; 4] = [52, 211, 153, 255];
const TOP_ANCHORS: ([f32; 2], [f32; 2]) = ([0.0, 1.0], [1.0, 1.0]);

pub(super) fn verify(editor: &mut Editor, checks: &mut Checks) -> Result {
    let edit = editor.save_reopen(MAIN, false)?;
    let authored = topology(editor);
    checks.stage("PS-01–06", "authored Canvas topology and color tokens", authored);
    let hero = editor.entity("Hero")?;
    let history = editor.history();
    editor.play(SIZE)?;
    let initial = initial_pixels(editor, checks);
    checks.stage("PS-02/06", "initial HUD and lit world", initial);
    let layout = layout_and_input(editor, checks);
    checks.stage("PS-03/04/05/08/09", "disabled inventory, pointer, focus and resize", layout);
    editor.stop(&edit, history, hero)?;

    for device in [Device::Keyboard, Device::Gamepad] {
        let hero = editor.entity("Hero")?;
        editor.play(SIZE)?;
        let result = playthrough(editor, device, checks);
        checks.stage("PS-07", &format!("{device:?} complete Main route"), result);
        editor.stop(&edit, history, hero)?;
    }
    Ok(())
}

fn topology(editor: &mut Editor) -> Result {
    let hud = editor.entity("HUD_Canvas")?;
    let canvas = editor.component::<UiCanvas>(hud)?;
    let scaler = editor.component::<CanvasScaler>(hud)?;
    require(canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay && canvas.sorting_order == 10 && canvas.pixel_perfect
        && canvas.send_navigation_events && canvas.first_selected == RuntimeCanvasEntityBinding::Unassigned
        && editor.app.world.get::<LightMode2D>(hud).is_none_or(|mode| *mode == LightMode2D::Unlit), "HUD_Canvas must be an Unlit overlay with initially unassigned focus")?;
    require(scaler.scale_mode == CanvasScaleMode::ScaleWithScreenSize && scaler.reference_resolution == [1280.0, 720.0]
        && scaler.match_width_or_height == 0.5, "unexpected HUD canvas scaler")?;
    for (child, parent) in [
        ("TopBar_Root", "HUD_Canvas"), ("Modal_Backdrop", "HUD_Canvas"), ("Inventory_Panel", "HUD_Canvas"), ("Settings_Panel", "HUD_Canvas"),
        ("Status_Group", "TopBar_Root"), ("Banner_Slot", "TopBar_Root"), ("Banner_Text", "Banner_Slot"), ("TopActions_Group", "TopBar_Root"),
        ("Crystal_Chip", "Status_Group"), ("Lantern_Chip", "Status_Group"), ("Crystal_Text", "Crystal_Chip"), ("Lantern_Text", "Lantern_Chip"),
        ("Bag_Btn", "TopActions_Group"), ("Settings_Btn", "TopActions_Group"), ("Pause_Btn", "TopActions_Group"), ("Bag_ReadyDot", "Bag_Btn"),
        ("Inv_Header", "Inventory_Panel"), ("Inv_Scroll", "Inventory_Panel"), ("Inv_DetailText", "Inventory_Panel"), ("Inv_Footer", "Inventory_Panel"),
        ("Inv_Viewport", "Inv_Scroll"), ("Inv_GridContent", "Inv_Viewport"), ("Inv_Slot_0", "Inv_GridContent"), ("Inv_Slot_1", "Inv_GridContent"),
        ("Inv_Slot_2", "Inv_GridContent"), ("Inv_Slot_3", "Inv_GridContent"), ("Infuse_Btn", "Inv_Footer"), ("Inv_Done_Btn", "Inv_Footer"),
        ("Set_Header", "Settings_Panel"), ("Toggle_CaveVis_Btn", "Settings_Panel"), ("Toggle_Shadows_Btn", "Settings_Panel"),
        ("Set_ControlsCard", "Settings_Panel"), ("Set_Footer", "Settings_Panel"), ("Resume_Btn", "Set_Footer"), ("Restart_Run_Btn", "Set_Footer"),
    ] {
        let id = editor.entity(child)?;
        let expected = editor.entity(parent)?;
        require(editor.component::<ParentEntity>(id)?.0 == expected, format!("{child} must be a direct child of {parent}"))?;
    }
    let sprite_path = format!("{PACK}/Textures/PropsAndUi.png");
    let source = editor.state.project_root.join(&sprite_path);
    let sprite = AssetMeta::read(&source, &sprite_path, ImporterKind::Sprite)?.sprite;
    let [x, y, width, height] = sprite.slices.iter().find(|slice| slice.id == 6).ok_or("missing PropsAndUi panel slice #6")?.rect_px;
    let pixels = image::open(&source)?.into_rgba8();
    let base_color = pixels.get_pixel_checked(x + width / 2, y + height / 2).ok_or("invalid PropsAndUi panel slice bounds")?.0;
    for name in ["TopBar_Root", "Inventory_Panel", "Settings_Panel"] {
        let id = editor.entity(name)?;
        let image = editor.component::<UiImage>(id)?;
        let rect = editor.component::<RectTransform>(id)?;
        let token = [22, 28, 42, 230];
        let matches_color = (image.color == [1.0; 4] && base_color == token) || (base_color == [255; 4] && color_is(image.color, token));
        require(image.draw_mode == SpriteDrawMode::Sliced && image.sprite_slice_id == 6 && matches_color,
            format!("{name} must use PropsAndUi sliced #6 and #161C2AE6"))?;
        require(image.sprite_path.ends_with("/PropsAndUi.png"), format!("{name} has an unexpected sprite"))?;
        let group = editor.component::<UiLayoutGroup>(id)?;
        if name == "TopBar_Root" {
            let padding = group.padding;
            require(group.enabled && matches!(group.kind, LayoutGroupKind::Horizontal(row) if row.spacing == 12.0)
                && [padding.left, padding.right, padding.top, padding.bottom] == [16.0, 16.0, 8.0, 8.0]
                && (rect.anchor_min, rect.anchor_max) == TOP_ANCHORS && rect.size_delta[1] == 56.0,
                "TopBar_Root must stretch across the top and use the authored row spacing and padding")?;
        } else {
            let width = if name == "Inventory_Panel" { 520.0 } else { 440.0 };
            let height = if name == "Inventory_Panel" { 360.0 } else { 340.0 };
            require(group.enabled && matches!(group.kind, LayoutGroupKind::Vertical(_)) && rect.size_delta == [width, height],
                format!("{name} must use the authored vertical stack and size"))?;
        }
    }
    let backdrop = editor.entity("Modal_Backdrop")?;
    let image = editor.component::<UiImage>(backdrop)?;
    let rect = editor.component::<RectTransform>(backdrop)?;
    require(image.raycast_target && image.sprite_path.is_empty() && color_is(image.color, [9, 12, 20, 184])
        && rect.anchor_min == [0.0; 2] && rect.anchor_max == [1.0; 2] && rect.size_delta == [0.0; 2], "backdrop must occupy the entire Canvas and consume pointer input")?;
    let banner = editor.entity("Banner_Slot")?;
    require(editor.component::<UiLayoutElement>(banner)?.flexible_width == Some(1.0), "Banner_Slot must take the remaining width")?;
    let scroll = editor.entity("Inv_Scroll")?;
    let viewport = editor.entity("Inv_Viewport")?;
    let grid = editor.entity("Inv_GridContent")?;
    let scroll = editor.component::<ScrollRect>(scroll)?;
    let mask = editor.component::<RectMask2D>(viewport)?;
    let group = editor.component::<UiLayoutGroup>(grid)?;
    require(scroll.enabled && scroll.vertical && !scroll.horizontal && scroll.movement_type == ScrollMovementType::Clamped
        && scroll.drag_threshold_px == 6.0 && scroll.viewport.target() == Some(viewport) && scroll.content.target() == Some(grid)
        && mask.enabled && mask.padding == [4.0; 4] && group.enabled && matches!(group.kind, LayoutGroupKind::Grid(grid)
            if grid.constraint == GridConstraint::Flexible && grid.cell_size == [104.0, 84.0] && grid.spacing == [10.0, 10.0]),
        "inventory must bind the clamped ScrollRect, viewport mask and flexible grid")?;
    for (name, expected) in [("Crystal_Text", COLD), ("Banner_Text", COLD), ("Lantern_Text", MUTED), ("Inv_Slot_0_Count", [192, 132, 252, 255])] {
        let text = text(editor, name)?;
        require(color_is(text.color, expected) && !text.raycast_target, format!("wrong foreground token or raycast target for {name}"))?;
    }
    let dot = editor.entity("Bag_ReadyDot")?;
    require(color_is(editor.component::<UiImage>(dot)?.color, GOLD), "Bag_ReadyDot must use warm gold")?;
    let mut buttons = editor.app.world.query::<(Entity, &UiButton, &SceneName)>();
    let mut decorations = editor.app.world.query::<(&ParentEntity, Option<&UiText>, Option<&UiImage>, &SceneName)>();
    let world = &editor.app.world;
    for (id, button, name) in buttons.iter(world) {
        require(button.normal_color == [1.0; 4] && button.hovered_color == [0.92, 0.96, 1.0, 1.0]
            && button.focused_color == [0.82, 0.94, 1.0, 1.0] && button.pressed_color == [0.68, 0.78, 0.92, 1.0]
            && button.disabled_color == [0.50, 0.52, 0.58, 0.60], format!("wrong five-state tint on {}", name.0))?;
        for (_, text, image, child) in decorations.iter(world).filter(|(parent, ..)| parent.0 == id) {
            require(!text.is_some_and(|text| text.raycast_target) && !image.is_some_and(|image| image.raycast_target),
                format!("button decoration {} intercepts pointer input", child.0))?;
        }
    }
    Ok(())
}

fn initial_pixels(editor: &mut Editor, checks: &mut Checks) -> Result {
    editor.render()?;
    check_initial(editor)?;
    let image = editor.pixels()?;
    let probes = report::pixel_probes(editor.camera()?, &image);
    let world = &probes["world_points"];
    let altar = world["altar"]["luma"].as_f64().ok_or("missing altar probe")?;
    let lit = world["pillar_lit"]["luma"].as_f64().ok_or("missing lit pillar probe")?;
    let shadow = world["pillar_shadow"]["luma"].as_f64().ok_or("missing shadow probe")?;
    let rect = rect(editor, "Pause_Label")?;
    let topbar = pixels_in(&image, rect).map(|(_, _, rgb)| luma(&rgb)).fold(0.0, f64::max);
    checks.record("PS-06", "F0 altar, pillar shadows and bright HUD foreground", altar < 35.0 && lit > 2.5 * shadow && topbar > 160.0,
        json!({"pixel_probes": probes, "topbar_button_peak_luma": topbar}));
    Ok(())
}

fn check_initial(editor: &mut Editor) -> Result {
    let actual = report::snapshot(editor)?;
    require(actual["auto_replay"] == false && actual["hud"]["crystal_text"] == "Crystals: 0/2" && actual["hud"]["lantern_text"] == "Lantern: Dim"
        && actual["hud"]["banner_text"] == "CAVERN LANTERN · COLLECT 2 LUMITE" && actual["crystals_collected"] == 0 && actual["goal_portal_active"] == false
        && actual["hud"]["bag_ready"] == false && actual["faulted_script_slots"] == 0, format!("Main initial/restart state differs: {}", actual["hud"]))?;
    require(near(light(editor, "Hero_Lantern")?.outer_radius, 2.5) && near(light(editor, "GlobalLight2D")?.intensity, 0.12), "initial lamp or ambient light differs")?;
    expect_mode(editor, false, false, None)
}

fn layout_and_input(editor: &mut Editor, checks: &mut Checks) -> Result {
    for (size, world_rect, scale) in [
        ([2560, 1440], [0, 0, 2560, 1440], 8), (SIZE, [0, 0, 1280, 720], 4),
        ([880, 640], [120, 140, 640, 360], 2), ([1024, 768], [32, 114, 960, 540], 3),
    ] {
        editor.resize(size);
        editor.render()?;
        let camera = editor.camera()?;
        let camera_id = camera.entity.ok_or("missing scene camera entity")?;
        let pixel = editor.component::<Camera3D>(camera_id)?.pixel_perfect_2d.ok_or("camera has no PixelPerfect configuration")?;
        let actual_rect = camera.visible_rect;
        checks.record("PS-09", &format!("Game layout at {size:?}"), actual_rect == world_rect && pixel.reference_resolution == [320, 180] && pixel.assets_pixels_per_unit == 16
            && actual_rect[2] / 320 == scale && topbar_fits(editor)?, json!({"viewport": actual_rect, "expected": world_rect, "integer_scale": actual_rect[2] / 320}));
    }
    let bag = point(editor, "Bag_Btn")?;
    require(bag[1] < 114.0, "Bag_Btn is outside the top letterbox probe")?;
    click(editor, "Bag_Btn")?;
    expect_mode(editor, true, false, Some("Inv_Slot_0"))?;
    checks.record("PS-09", "Overlay button click in the PixelPerfect black bar", true, json!({"press_xy": bag, "world_top": 114}));
    let backdrop = editor.entity("Modal_Backdrop")?;
    let outside = [8.0, editor.size[1] as f32 - 8.0];
    require(editor.canvas().frame().hit_test(outside).is_some_and(|hit| hit.entity == backdrop), "modal backdrop did not own a point outside the panel")?;
    editor.pointer(outside, PointerAction::Press(MouseButton::Left))?;
    editor.step()?;
    require(!editor.app.world.resource::<GameInputState>().0.is_mouse_just_pressed(MouseButton::Left), "modal backdrop press leaked to gameplay")?;
    editor.pointer(outside, PointerAction::Release(MouseButton::Left))?;
    editor.step()?;
    let infuse = editor.entity("Infuse_Btn")?;
    require(!editor.component::<UiButton>(infuse)?.interactable && visual(editor, infuse) == SelectableVisualState::Disabled,
        "uncharged Infuse must be disabled and dimmed")?;
    click(editor, "Infuse_Btn")?;
    require(editor.active("Inventory_Panel")? && !editor.active("Settings_Panel")? && editor.active("Modal_Backdrop")?
        && near(light(editor, "Hero_Lantern")?.outer_radius, 2.5) && !editor.active("Goal_Portal")?, "disabled Infuse changed the world or closed inventory")?;
    let hero = editor.entity("Hero")?;
    let pose = editor.component::<WorldTransform>(hero)?.translation();
    let animation = editor.app.world.resource::<AnimationRuntime2D>().frame(hero).cloned();
    editor.key(KeyCode::ArrowRight, true)?;
    for _ in 0..6 { editor.step()?; }
    editor.key(KeyCode::ArrowRight, false)?;
    editor.step()?;
    require(editor.component::<WorldTransform>(hero)?.translation() == pose && editor.app.world.resource::<AnimationRuntime2D>().frame(hero) == animation.as_ref(),
        "modal direction input moved the Hero or its animation")?;

    editor.resize(SIZE);
    editor.render()?;
    let grid = editor.entity("Inv_GridContent")?;
    let wide = editor.canvas().frame().layout_group_info(grid).ok_or("missing wide inventory grid")?;
    checks.record("PS-03", "standard one-row inventory", wide.grid == Some([4, 1]), json!({"grid": wide.grid}));
    let scroll = narrow_scroll(editor, grid, checks);
    checks.stage("PS-03/09", "narrow grid, wheel, drag and focus visibility", scroll);

    press(editor, KeyCode::KeyP)?;
    expect_mode(editor, false, true, Some("Toggle_CaveVis_Btn"))?;
    let settings = settings_fit(editor);
    checks.stage("PS-09", "narrow settings column and footer layout", settings);
    editor.resize(SIZE);
    press(editor, KeyCode::KeyI)?;
    expect_mode(editor, true, false, Some("Inv_Slot_0"))?;
    press(editor, KeyCode::Escape)?;
    expect_mode(editor, false, false, None)?;
    require(editor.state.game_input.captured, "Escape closed inventory and released Game capture")?;
    // The third-level cancel is exhausted only after both modal and focused-control ownership are gone.
    press(editor, KeyCode::Tab)?;
    require(editor.focus() == Some("Bag_Btn"), "Tab must explicitly acquire topbar focus")?;
    press(editor, KeyCode::Escape)?;
    expect_mode(editor, false, false, None)?;
    require(editor.state.game_input.captured, "Escape clearing topbar focus released Game capture")?;
    editor.key(KeyCode::Escape, true)?;
    editor.step()?;
    require(!editor.state.game_input.captured, "unclaimed Escape must release Editor Game capture")?;
    checks.record("PS-04/05/08", "disabled tint, runtime modal switch, frozen simulation and three Escape tiers", true, Value::Null);
    Ok(())
}

fn narrow_scroll(editor: &mut Editor, id: Entity, checks: &mut Checks) -> Result {
    // Emulate the physical Game slot of the 880-pixel split with a 480-pixel Game pane.
    editor.resize([480, 640]);
    editor.render()?;
    editor.step()?;
    let frame = editor.canvas().frame();
    let grid = frame.layout_group_info(id).ok_or("missing narrow inventory grid")?;
    checks.record("PS-03", "narrow inventory 2×2 grid and clip", grid.grid == Some([2, 2]) && grid.clipped, json!({"grid": grid.grid, "clipped": grid.clipped}));
    let bag = text(editor, "Bag_Label")?.text.clone();
    let settings = text(editor, "Settings_Label")?.text.clone();
    checks.record("PS-09", "compact Game header labels and touch targets", topbar_fits(editor)? && bag == "Bag" && settings == "Set",
        json!({"bag": bag, "settings": settings}));
    let scroll = editor.entity("Inv_Scroll")?;
    let viewport = point(editor, "Inv_Viewport")?;
    let viewport_entity = editor.entity("Inv_Viewport")?;
    require(editor.canvas().frame().hit_test(viewport).is_some_and(|hit| hit.entity == viewport_entity), "scroll viewport gap must own pointer and wheel input")?;
    let before = editor.canvas().scroll_status(&editor.app.world, scroll).ok_or("inventory scroll unavailable")?;
    require(before.overflow[1] > 0.0, "wheel, drag and focus-to-reveal require vertical overflow in the authored narrow inventory")?;
    editor.wheel(viewport)?;
    editor.step()?;
    let wheel = editor.canvas().scroll_status(&editor.app.world, scroll).ok_or("inventory scroll unavailable after wheel")?;
    require(wheel.offset[1] > before.offset[1] && editor.app.world.resource::<GameInputState>().0.scroll_delta == Vec2::ZERO,
        format!("wheel did not move inventory or leaked into Game: {:?} -> {:?}, game scroll {:?}", before.offset, wheel.offset,
            editor.app.world.resource::<GameInputState>().0.scroll_delta))?;
    editor.pointer(viewport, PointerAction::Press(MouseButton::Left))?;
    editor.step()?;
    let lower = [viewport[0], viewport[1] + 25.0];
    editor.pointer(lower, PointerAction::Move)?;
    editor.step()?;
    editor.pointer(lower, PointerAction::Release(MouseButton::Left))?;
    editor.step()?;
    let drag = editor.canvas().scroll_status(&editor.app.world, scroll).ok_or("inventory scroll unavailable after drag")?;
    require(drag.offset[1] < wheel.offset[1], "drag did not scroll inventory back")?;
    press(editor, KeyCode::KeyI)?;
    press(editor, KeyCode::KeyI)?;
    expect_mode(editor, true, false, Some("Inv_Slot_0"))?;
    press(editor, KeyCode::ArrowDown)?;
    require(editor.focus() == Some("Inv_Slot_2"), "keyboard did not navigate to the second inventory row")?;
    let revealed = editor.canvas().scroll_status(&editor.app.world, scroll).ok_or("inventory scroll unavailable after navigation")?;
    require(revealed.offset[1] > drag.offset[1], "focus navigation did not reveal the second row")?;
    let target = point(editor, "Inv_Slot_2")?;
    let id = editor.entity("Inv_Slot_2")?;
    require(editor.canvas().frame().hit_test(target).is_some_and(|hit| hit.button == Some(id)), "revealed inventory slot cannot be hit")?;
    click(editor, "Inv_Slot_2")?;
    require(text(editor, "Inv_DetailText")?.text == "Empty ore slot.", "inventory slot click did not update its details")
}

#[derive(Clone, Copy, Debug)]
enum Device { Keyboard, Gamepad }

impl Device {
    fn edge(self, editor: &mut Editor, key: KeyCode, button: GamepadButton, pressed: bool) -> Result {
        match self {
            Self::Keyboard => editor.key(key, pressed),
            Self::Gamepad => { editor.button(button, pressed); Ok(()) }
        }
    }

    fn tap(self, editor: &mut Editor, key: KeyCode, button: GamepadButton) -> Result {
        for state in [true, false] { self.edge(editor, key, button, state)?; editor.step()?; }
        Ok(())
    }

    fn right(self, editor: &mut Editor, pressed: bool) -> Result { self.edge(editor, KeyCode::ArrowRight, GamepadButton::DPadRight, pressed) }

    fn jump(self, editor: &mut Editor, pressed: bool) -> Result { self.edge(editor, KeyCode::Space, GamepadButton::South, pressed) }
}

fn playthrough(editor: &mut Editor, device: Device, checks: &mut Checks) -> Result {
    editor.render()?;
    check_initial(editor)?;
    device.right(editor, true)?;
    for frame in 1..=124 {
        if frame == 56 { device.jump(editor, true)?; }
        if frame == 57 { device.jump(editor, false)?; }
        editor.step()?;
        match frame {
            45 => require(text(editor, "Crystal_Text")?.text == "Crystals: 1/2" && !editor.active("Crystal_1")?, "first crystal was not picked up by F45")?,
            75 => {
                let hero = editor.entity("Hero")?;
                let animation = editor.app.world.resource::<AnimationRuntime2D>().frame(hero).and_then(|sample| sample.state.as_deref());
                require(animation == Some("Jump") && editor.component::<SpriteRenderer>(hero)?.sprite_slice_id == 6, "first jump did not reach the Jump slice")?;
            }
            115 => checks.record("PS-02", &format!("{device:?} F115 second crystal and ready dot"),
                text(editor, "Crystal_Text")?.text == "Crystals: 2/2" && !editor.active("Crystal_2")? && editor.active("Bag_ReadyDot")?, report::snapshot(editor)?),
            _ => {}
        }
        require(editor.focus().is_none(), "direction input in Playing activated toolbar focus")?;
    }
    device.right(editor, false)?;
    editor.step()?;
    device.tap(editor, KeyCode::KeyI, GamepadButton::North)?;
    expect_mode(editor, true, false, Some("Infuse_Btn"))?;
    let infuse = editor.entity("Infuse_Btn")?;
    require(editor.component::<UiButton>(infuse)?.interactable && text(editor, "Inv_Slot_0_Count")?.text == "Lumite x2", "ready inventory did not show two Lumite or enable Infuse")?;
    let previous_clicks = editor.canvas().click_count(infuse);
    device.jump(editor, true)?;
    editor.step()?;
    let game_input = editor.app.world.resource::<GameInputState>();
    require(visual(editor, infuse) == SelectableVisualState::Pressed && editor.canvas().click_count(infuse) == previous_clicks
        && !game_input.0.is_key_just_pressed(me_platform::KeyCode::Space) && game_input.1.iter().all(|(_, pad)| !pad.just_pressed.contains(GamepadButton::South)),
        "submit down was not held by Canvas or leaked to gameplay")?;
    let jump_y = position(editor)?[1];
    device.jump(editor, false)?;
    editor.step()?;
    expect_mode(editor, false, false, None)?;
    require(near(light(editor, "Hero_Lantern")?.outer_radius, 6.5) && editor.active("Goal_Portal")? && !editor.active("Bag_ReadyDot")?
        && text(editor, "Lantern_Text")?.text == "Lantern: Charged" && color_is(text(editor, "Lantern_Text")?.color, GOLD)
        && near(position(editor)?[1], jump_y) && editor.canvas().click_count(infuse) == previous_clicks + 1,
        "Infuse did not execute once, update the HUD, unlock the portal and preserve vertical velocity")?;
    editor.step()?;
    require(near(position(editor)?[1], jump_y), "Infuse leaked a jump to the following fixed frame")?;
    checks.record("PS-04", &format!("{device:?} Infuse submit latch and no jump"), true, Value::Null);

    if matches!(device, Device::Gamepad) {
        editor.pad.update(editor.pad.pressed, Vec2::X);
    } else { device.right(editor, true)?; }
    for _ in 0..40 {
        if position(editor)?[0] >= 3.075 { break; }
        editor.step()?;
    }
    require((3.075..3.25).contains(&position(editor)?[0]), format!("{device:?} failed to reach the second jump edge"))?;
    if matches!(device, Device::Gamepad) {
        editor.pad.update(editor.pad.pressed, Vec2::ZERO);
    } else { device.right(editor, false)?; }
    editor.step()?;
    let full_before = editor.pixels()?;
    device.tap(editor, KeyCode::KeyP, GamepadButton::Start)?;
    expect_mode(editor, false, true, Some("Toggle_CaveVis_Btn"))?;
    let camera = editor.camera()?;
    let before = editor.pixels()?;
    device.tap(editor, KeyCode::Space, GamepadButton::South)?;
    require(near(light(editor, "GlobalLight2D")?.intensity, 0.28), "setting did not increase ambient intensity to 0.28")?;
    let cave_vis = text(editor, "Toggle_CaveVis_Label")?.text.clone();
    checks.record("PS-06", &format!("{device:?} setting text synchronized"), cave_vis == "High Cave Visibility: ON (0.28)", json!(cave_vis));
    let after = editor.pixels()?;
    let hud = rect(editor, "Crystal_Text")?;
    let (mut foreground, mut changed) = (0, 0);
    for (x, y, rgb) in pixels_in(&before, hud) {
        if rgb == COLD[..3] { foreground += 1; changed += usize::from(after.get_pixel(x, y).0[..3] != rgb); }
    }
    let dark_points = [[-7.30, 3.93], [-6.75, 1.75], [-5.75, 2.75]];
    let deltas = |first: &image::RgbaImage, second: &image::RgbaImage| dark_points.map(|point| {
        let (_, first) = report::world_pixel(camera, first, point)?;
        let (_, second) = report::world_pixel(camera, second, point)?;
        Some(luma(&second) - luma(&first))
    });
    let masked = deltas(&before, &after);
    checks.record("PS-06", &format!("{device:?} live ambient light and Unlit glyphs with settings open"), foreground > 0 && changed == 0
        && masked.into_iter().flatten().any(|delta| delta > 0.0),
        json!({"opaque_hud_pixels": foreground, "hud_rgb_changed_pixels": changed, "world_xy": dark_points, "world_luma_deltas": masked}));
    device.tap(editor, KeyCode::Escape, GamepadButton::East)?;
    expect_mode(editor, false, false, None)?;
    require(editor.state.game_input.captured, "modal cancel released Game capture")?;
    let unmasked = deltas(&full_before, &editor.pixels()?);
    checks.record("PS-06", &format!("{device:?} F150 dark-world luma increase"), unmasked.into_iter().flatten().any(|delta| delta >= 15.0),
        json!({"world_xy": dark_points, "world_luma_deltas": unmasked, "required_increase": 15.0}));
    let grounded_y = position(editor)?[1];
    device.right(editor, true)?;
    device.jump(editor, true)?;
    editor.step()?;
    let dt = editor.app.world.resource::<Time>().fixed_dt;
    let vy = (position(editor)?[1] - grounded_y) / dt;
    require(vy > 1.0 && editor.focus().is_none(), format!("first jump after closing settings did not reach gameplay, vy={vy}"))?;
    device.jump(editor, false)?;
    for _ in 0..64 {
        if text(editor, "Banner_Text")?.text == CLEAR { break; }
        editor.step()?;
    }
    device.right(editor, false)?;
    editor.step()?;
    let terminal = report::snapshot(editor)?;
    require(terminal["stage_cleared"] == true && terminal["crystals_collected"] == 2 && terminal["faulted_script_slots"] == 0
        && terminal["script_exceptions"].as_array().is_some_and(Vec::is_empty) && color_is(text(editor, "Banner_Text")?.color, CLEAR_COLOR),
        format!("{device:?} did not finish Main: {}", terminal["hero"]))?;
    checks.record("PS-02/07/08", &format!("{device:?} clear, HUD and capture"), true, terminal);
    device.tap(editor, KeyCode::KeyP, GamepadButton::Start)?;
    expect_mode(editor, false, true, Some("Toggle_CaveVis_Btn"))?;
    for expected in ["Toggle_Shadows_Btn", "Resume_Btn"] {
        device.tap(editor, KeyCode::ArrowDown, GamepadButton::DPadDown)?;
        require(editor.focus() == Some(expected), format!("settings expected focus on {expected}, got {:?}", editor.focus()))?;
        if expected == "Toggle_Shadows_Btn" {
            device.tap(editor, KeyCode::Space, GamepadButton::South)?;
            let shadows = light(editor, "Cave_Torch")?.shadows_enabled;
            let label = text(editor, "Toggle_Shadows_Label")?.text.clone();
            checks.record("PS-05/06", &format!("{device:?} live torch shadows setting"), !shadows && label == "Torch Hard Shadows: OFF",
                json!({"shadows_enabled": shadows, "label": label}));
        }
    }
    device.tap(editor, KeyCode::ArrowRight, GamepadButton::DPadRight)?;
    require(editor.focus() == Some("Restart_Run_Btn"), "settings navigation did not reach restart")?;
    device.tap(editor, KeyCode::Space, GamepadButton::South)?;
    check_initial(editor)
}

fn expect_mode(editor: &mut Editor, inventory: bool, settings: bool, focus: Option<&str>) -> Result {
    let actual = [editor.active("Inventory_Panel")?, editor.active("Settings_Panel")?, editor.active("Modal_Backdrop")?];
    require(actual == [inventory, settings, inventory || settings] && editor.focus() == focus && editor.state.game_live(),
        format!("expected modals [{inventory}, {settings}], focus {focus:?}; got {actual:?}, {:?}", editor.focus()))
}

fn visual(editor: &Editor, id: Entity) -> SelectableVisualState { editor.canvas().selectable_visual_state(&editor.app.world, id) }

fn position(editor: &mut Editor) -> Result<[f32; 3]> {
    let hero = editor.entity("Hero")?;
    Ok(editor.component::<WorldTransform>(hero)?.translation().to_array())
}

fn light<'a>(editor: &'a mut Editor, name: &str) -> Result<&'a Light2D> {
    let id = editor.entity(name)?;
    editor.component::<Light2D>(id)
}

fn text<'a>(editor: &'a mut Editor, name: &str) -> Result<&'a UiText> {
    let id = editor.entity(name)?;
    editor.component::<UiText>(id)
}

fn color_is(actual: [f32; 4], expected: [u8; 4]) -> bool {
    actual.into_iter().zip(expected).all(|(value, channel)| near(value, f32::from(channel) / 255.0))
}

fn rect(editor: &mut Editor, name: &str) -> Result<UiRect> {
    let id = editor.entity(name)?;
    editor.canvas().frame().node(id).map(|node| node.target_rect).ok_or_else(|| format!("unsolved Game Canvas node {name}").into())
}

fn point(editor: &mut Editor, name: &str) -> Result<[f32; 2]> {
    let rect = rect(editor, name)?;
    Ok([rect.x + rect.width / 2.0, rect.y + rect.height / 2.0])
}

fn press(editor: &mut Editor, key: KeyCode) -> Result {
    editor.key(key, true)?;
    editor.step()?;
    if editor.state.game_input.captured {
        editor.key(key, false)?;
        editor.step()?;
    }
    Ok(())
}

fn click(editor: &mut Editor, name: &str) -> Result {
    let point = point(editor, name)?;
    let button = editor.entity(name)?;
    require(editor.canvas().frame().hit_test(point).is_some_and(|hit| hit.button == Some(button)), format!("Canvas hit at {point:?} does not resolve {name}"))?;
    for action in [PointerAction::Press(MouseButton::Left), PointerAction::Release(MouseButton::Left)] {
        editor.pointer(point, action)?;
        editor.step()?;
    }
    require(!editor.app.world.resource::<GameInputState>().0.is_mouse_just_released(MouseButton::Left), format!("{name} release leaked to gameplay"))
}

fn topbar_fits(editor: &mut Editor) -> Result<bool> {
    let size = editor.size;
    let id = editor.entity("HUD_Canvas")?;
    let scale = editor.canvas().frame().layout(id).ok_or("missing solved HUD Canvas")?.scale_factor;
    let mut previous_right = 0.0;
    let mut fit = true;
    for name in ["Status_Group", "Banner_Slot", "Bag_Btn", "Settings_Btn", "Pause_Btn"] {
        let bounds = rect(editor, name)?;
        fit &= bounds.x >= previous_right - 1.0 && bounds.y >= 0.0 && bounds.x + bounds.width <= size[0] as f32 + 1.0
            && bounds.y + bounds.height <= 56.0 * scale + 1.0;
        if name.ends_with("_Btn") { fit &= bounds.width + 1.0 >= 64.0 * scale && bounds.height + 1.0 >= 36.0 * scale; }
        previous_right = bounds.x + bounds.width;
    }
    for name in ["Crystal_Text", "Lantern_Text", "Banner_Text", "Bag_Label", "Settings_Label", "Pause_Label"] {
        let id = editor.entity(name)?;
        let frame = editor.canvas().frame();
        let bounds = frame.node(id).ok_or_else(|| format!("missing visible topbar label {name}"))?.logical_rect.size();
        let text = editor.component::<UiText>(id)?;
        let metrics = frame.with_layout_text(|engine| engine.measure_canvas_text(&text.text, text.font_size, CanvasTextLayout {
            line_height_scale: text.line_height_scale, vertical: TextAlignV::Middle, wrap: text.wrap, pixel_perfect: true,
        }, text.wrap.then_some(bounds.x)));
        fit &= metrics.glyph_count > 0 && metrics.width <= bounds.x + 1.0 && metrics.height <= bounds.y + 1.0;
    }
    Ok(fit)
}

fn settings_fit(editor: &mut Editor) -> Result {
    let canvas = editor.entity("HUD_Canvas")?;
    let scale = editor.canvas().frame().layout(canvas).ok_or("missing solved HUD")?.scale_factor;
    let panel = rect(editor, "Settings_Panel")?;
    let [width, height] = editor.size.map(|side| side as f32);
    let expected_width = (width / scale - 32.0).min(440.0) * scale;
    require((panel.width - expected_width).abs() <= 1.0 && (panel.x + panel.width / 2.0 - width / 2.0).abs() <= 1.0
        && (panel.y + panel.height / 2.0 - height / 2.0).abs() <= 1.0, format!("settings panel bounds {panel:?}; expected width {expected_width} and centered alignment"))?;
    let visibility = rect(editor, "Toggle_CaveVis_Btn")?;
    let shadows = rect(editor, "Toggle_Shadows_Btn")?;
    let resume = rect(editor, "Resume_Btn")?;
    let restart = rect(editor, "Restart_Run_Btn")?;
    require((visibility.width - shadows.width).abs() <= 1.0 && visibility.y + visibility.height <= shadows.y + 1.0
        && (resume.width - restart.width).abs() <= 1.0 && resume.x + resume.width <= restart.x + 1.0
        && restart.x + restart.width <= panel.x + panel.width + 1.0, "settings toggles or two-column footer overflow")
}

fn pixels_in(image: &image::RgbaImage, rect: UiRect) -> impl Iterator<Item = (u32, u32, [u8; 3])> + '_ {
    let x = rect.x.ceil().max(0.0) as u32..((rect.x + rect.width).floor() as u32).min(image.width());
    let y = rect.y.ceil().max(0.0) as u32..((rect.y + rect.height).floor() as u32).min(image.height());
    y.flat_map(move |y| x.clone().map(move |x| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        (x, y, [r, g, b])
    }))
}
