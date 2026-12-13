//! Shared Canvas and Sprite creation menus for the native editor.

use crate::canvas_ops::{scrollbar, standard_controls::StandardControl};
use crate::state::{EditorState, OpenMenu};
use crate::menu_engine::{MenuEntry, item, item_ex, submenu};
use crate::canvas_layout_actions::content_fit as fit;
use me_app::App;
use me_ecs::Entity;
use me_scene::{RectTransform, UiCanvas};
use me_ui::icons::lucide as ic;

pub(crate) fn sprite_menu(playing: bool) -> MenuEntry {
    let mut entries = vec![item("CreateSpriteBtn", Some(ic::IMAGE), "Sprite", ""),
        item_ex(crate::inspector_sprite_mask::CREATE, Some(crate::inspector_sprite_mask::ICON), "Sprite Mask", "", !playing, false),
        item_ex("CreateTilemapBtn", Some(ic::LAYOUT_GRID), "Create Tilemap", "", !playing, false),
        submenu("TilemapLayout", Some(ic::LAYOUT_GRID), "Tilemap", if playing { Vec::new() } else { crate::tile_palette::creation_entries(false) })];
    entries.extend([crate::inspector_2d::inspector_sprite_shape_2d::actions::create_entry(playing), crate::particle_2d_ops::creation_entry(playing)]);
    entries.push(item_ex(crate::inspector_sorting_group::actions::CREATE, Some(ic::LAYERS), "Sorting Group", if playing { "Read-only while playing" } else { "" }, !playing, false));
    entries.extend(crate::physics_2d::creation_entries(playing));
    entries.push(item("Create_ShadowCaster2D", Some(ic::SQUARE), "Shadow Caster 2D", ""));
    submenu("go-2d", Some(ic::IMAGE), "2D Object", entries)
}

pub(crate) fn ui_menu(playing: bool) -> MenuEntry {
    let mut entries = vec![
        item("CreateUiCanvasBtn", Some(ic::LAYOUT_GRID), "Canvas", ""),
        item("CreateUiPanelBtn", Some(ic::SQUARE), "Panel", ""),
        item("CreateUiImageBtn", Some(ic::IMAGE), "Image", ""),
        item("CreateUiRawImageBtn", Some(ic::IMAGE), "Raw Image", ""),
        item_ex("Menu_CreateUiMask", Some(crate::inspector_2d::inspector_ui_mask_actions::SCAN), "Mask", "", !playing, false),
        item("CreateUiTextBtn", Some(ic::FILE_TEXT), "Text", ""),
        item("CreateUiButtonBtn", Some(ic::MOUSE_POINTER_2), "Button", ""),
        item("Menu_CreateUiScrollView", Some(ic::LAYOUT_GRID), "Scroll View", ""),
        item_ex(fit::CREATE, Some(ic::MAXIMIZE_2), "Auto-Fit Scroll View", if playing { "Read-only while playing" } else { "" }, !playing, false),
        item_ex(crate::inspector_virtual_list_actions::CREATE, Some(ic::LIST), "Virtual List", if playing { "Read-only while playing" } else { "" }, !playing, false),
        item("Menu_CreateUiInputField", Some(ic::FILE_TEXT), "Input Field", ""),
    ];
    entries.extend(crate::inspector_drag_drop_actions::create_entries(playing));
    entries.extend(StandardControl::ALL.into_iter().filter_map(|kind| kind.create_id().map(|id|
        item_ex(id, Some(kind.icon()), kind.title(), "", !playing || kind != StandardControl::Scrollbar, false))));
    entries.extend([
        MenuEntry::Separator,
        item("CreateUiHBoxBtn", Some(ic::LAYOUT_GRID), "Horizontal Group", ""),
        item("CreateUiVBoxBtn", Some(ic::LAYOUT_GRID), "Vertical Group", ""),
        item("CreateUiGridBtn", Some(ic::LAYOUT_GRID), "Grid Group", ""),
    ]);
    submenu("go-ui", Some(ic::LAYOUT_GRID), "UI", entries)
}

pub(crate) fn camera_menu(playing: bool) -> MenuEntry {
    submenu("go-camera", Some(ic::VIDEO), "Camera", vec![
        item_ex("CreateCameraBtn", Some(ic::VIDEO), "Perspective Camera", if playing { "Read-only while playing" } else { "" }, !playing, false),
        item("CreateCamera2DBtn", Some(ic::VIDEO), "Orthographic 2D Camera", ""),
        item_ex(crate::inspector_camera_follow_2d::actions::CREATE, Some(ic::VIDEO), "Orthographic Follow Camera 2D", if playing { "Read-only while playing" } else { "" }, !playing, false),
    ])
}

pub(crate) fn effects_menu(playing: bool) -> MenuEntry {
    submenu("go-effects", Some(ic::SPARKLES), "Effects", vec![
        crate::inspector_particle_3d::creation_entry(playing),
    ])
}

pub(crate) fn scene_create_entries(playing: bool, is_2d: bool) -> Vec<MenuEntry> {
    let mut entries = crate::context_menus::create_3d_object_entries(playing);
    entries.extend([MenuEntry::Separator, sprite_menu(playing), effects_menu(playing), camera_menu(playing), ui_menu(playing)]);
    if is_2d { entries.push(submenu("scene-create-light", Some(ic::SUN), "Light", crate::context_menus::create_light_entries(playing))); }
    entries
}

pub(crate) fn component_entries(app: &App, entity: Option<Entity>, enabled: bool, state: &EditorState) -> [MenuEntry; 3] {
    let group_target = if state.open_menu == OpenMenu::Component { state.selected } else { entity };
    let group_editable = enabled && !state.is_playing && group_target.is_some_and(|e| !state.locked_entities.contains(&e.to_bits()));
    let fitter_reason = fit::add_reason(&app.world, entity);
    let has_rect = enabled && entity.is_some_and(|e| app.world.get::<RectTransform>(e).is_some());
    let navigation = entity.is_some_and(|e| app.world.get::<me_scene::UiNavigation>(e).is_some());
    let has_graphic = entity.is_some_and(|e| app.world.get::<me_scene::UiImage>(e).is_some() || app.world.get::<me_scene::UiRawImage>(e).is_some());
    let graphic = |id, label| item_ex(id, Some(ic::IMAGE), label, if has_graphic { "A graphic component already exists" } else { "" }, enabled && !has_graphic && !state.is_playing, false);
    let button_reason = crate::inspector_2d_actions::button_add_reason(state, app, entity);
    let canvas_root = entity.is_some_and(|e| app.world.get::<UiCanvas>(e).is_some());
    let has_sprite = entity.is_some_and(|e| app.world.get::<me_render::SpriteRenderer>(e).is_some());
    let has_text = entity.is_some_and(|e| app.world.get::<me_scene::UiText>(e).is_some());
    let entry = |name: &str, id: &str, glyph, added: bool| {
        item_ex(id, Some(glyph), name, if added { "Already added" } else { "" }, enabled && !added, false)
    };
    let input_entry = |id: &str, icon, title: &str, added: bool| {
        let blocker = entity.and_then(|e| scrollbar::mount_blocker(state, &app.world, e, id));
        let hint = if added { "Already added" } else { blocker.unwrap_or("") };
        item_ex(id, Some(icon), title, hint, enabled && !added && blocker.is_none(), false)
    };
    let control = |kind: crate::inspector_canvas_control_actions::Control| {
        let added = entity.is_some_and(|e| kind.present(&app.world, e));
        input_entry(kind.add_id(), kind.icon(), kind.title(), added)
    };
    [
        submenu("comp-render-2d", Some(ic::IMAGE), "Rendering 2D", {
            let mut entries = vec![entry("Sprite Renderer", "Add2D_Sprite", ic::IMAGE, has_sprite), crate::inspector_sprite_mask::add_entry(state, app, group_target, enabled), crate::inspector_2d::inspector_sprite_shape_2d::actions::add_entry(state, app, group_target, enabled)];
            entries.push(crate::inspector_sorting_group::actions::add_entry(&app.world, group_target, state.is_playing, group_editable));
            let has_shared = entity.is_some_and(|e| app.world.get::<me_render::sprite_skin::SharedSpriteSkeleton2D>(e).is_some());
            entries.push(item_ex("AddComp_SharedSpriteSkeleton2D", Some(ic::SHAPES), "Shared Sprite Skeleton", "", enabled && !has_shared && !state.is_playing, false));
            let has_skin = entity.is_some_and(|e| app.world.get::<me_render::SpriteSkin2D>(e).is_some());
            entries.push(item_ex("AddComp_SpriteSkin2D", Some(ic::SHAPES), "Sprite Skin 2D", if has_skin { "Already added" } else { "" }, enabled && !has_skin && !state.is_playing, false));
            entries.push(crate::inspector_ik2d::add_menu_item(app, state, enabled));
            entries.push(crate::inspector_camera_follow_2d::actions::entry(state, app, group_target));
            entries.extend(crate::lighting_2d_actions::component_entries(&app.world, entity));
            entries
        }),
        submenu("comp-ui", Some(ic::LAYOUT_GRID), "UI", {
            let mut entries = vec![
                entry("Canvas", "Add2D_Canvas", ic::LAYOUT_GRID, canvas_root), graphic("Add2D_Image", "Image"), {
                    let reason = crate::inspector_raw_image::add_reason(state, app, entity);
                    item_ex("Add2D_RawImage", Some(ic::IMAGE), "Raw Image", reason, enabled && reason.is_empty(), false)
                },
                crate::inspector_2d::inspector_ui_mask_actions::add_entry(&app.world, group_target, group_editable),
                entry("Text", "Add2D_Text", ic::FILE_TEXT, has_text), item_ex("Add2D_Button", Some(ic::MOUSE_POINTER_2), "Button", button_reason, enabled && button_reason.is_empty(), false),
                crate::inspector_canvas_group_actions::add_entry(&app.world, group_target, group_editable),
                crate::inspector_event_trigger::add_entry(state, &app.world, group_target, enabled),
                MenuEntry::Separator,
                control(crate::inspector_canvas_control_actions::Control::Mask), control(crate::inspector_canvas_control_actions::Control::Scroll),
                crate::inspector_virtual_list_actions::add_entry(state, &app.world, group_target, enabled),
                control(crate::inspector_canvas_control_actions::Control::Input),
            ];
            entries.extend(crate::inspector_drag_drop_actions::add_entries(state, &app.world, group_target, enabled));
            entries.extend(crate::inspector_graphic_effects::entries(state, app, group_target));
            entries.extend(StandardControl::ALL.into_iter().map(|kind| {
                let added = entity.is_some_and(|e| kind.present(&app.world, e));
                input_entry(kind.add_id(), kind.icon(), kind.title(), added)
            }));
            entries.push(item_ex("Add2D_Navigation", Some(ic::COMPASS), "Navigation", if navigation { "Already added" } else { "" }, enabled && !navigation, false));
            entries
        }),
        submenu("comp-layout", Some(ic::LAYOUT_GRID), "Layout", vec![
            item_ex("Add2D_LayoutHorizontal", Some(ic::LAYOUT_GRID), "Horizontal Layout Group", "", has_rect, false),
            item_ex("Add2D_LayoutVertical", Some(ic::LAYOUT_GRID), "Vertical Layout Group", "", has_rect, false),
            item_ex("Add2D_LayoutGrid", Some(ic::LAYOUT_GRID), "Grid Layout Group", "", has_rect, false),
            item_ex("Add2D_LayoutElement", Some(ic::LAYOUT_GRID), "Layout Element",
                if canvas_root { "Canvas root is not arranged by a parent group" } else { "" }, has_rect && !canvas_root, false),
            item_ex(fit::ADD, Some(ic::MAXIMIZE_2), "Content Size Fitter", if !enabled && entity.is_some() && fitter_reason.is_empty() { "Read-only while playing" } else { fitter_reason },
                enabled && fitter_reason.is_empty(), false),
            crate::canvas_layout_actions::aspect::add_entry(app, state, entity, enabled),
        ]),
    ]
}
