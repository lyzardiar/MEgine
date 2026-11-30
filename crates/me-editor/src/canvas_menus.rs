//! Shared Canvas and Sprite creation menus for the native editor.

use crate::menu_engine::{MenuEntry, item, item_ex, submenu};
use me_ui::icons::lucide as ic;

pub(crate) fn sprite_menu() -> MenuEntry {
    submenu("go-2d", Some(ic::IMAGE), "2D Object", vec![item("CreateSpriteBtn", Some(ic::IMAGE), "Sprite", ""), item("Create_ShadowCaster2D", Some(ic::SQUARE), "Shadow Caster 2D", "")])
}

pub(crate) fn ui_menu() -> MenuEntry {
    submenu("go-ui", Some(ic::LAYOUT_GRID), "UI", vec![
        item("CreateUiCanvasBtn", Some(ic::LAYOUT_GRID), "Canvas", ""),
        item("CreateUiPanelBtn", Some(ic::SQUARE), "Panel", ""),
        item("CreateUiImageBtn", Some(ic::IMAGE), "Image", ""),
        item("CreateUiTextBtn", Some(ic::FILE_TEXT), "Text", ""),
        item("CreateUiButtonBtn", Some(ic::MOUSE_POINTER_2), "Button", ""),
    ])
}

pub(crate) fn camera_menu() -> MenuEntry {
    submenu("go-camera", Some(ic::VIDEO), "Camera", vec![
        item("CreateCameraBtn", Some(ic::VIDEO), "Perspective Camera", ""),
        item("CreateCamera2DBtn", Some(ic::VIDEO), "Orthographic 2D Camera", ""),
    ])
}

pub(crate) fn scene_create_entries(is_2d: bool) -> Vec<MenuEntry> {
    let mut entries = crate::context_menus::create_3d_object_entries();
    entries.extend([MenuEntry::Separator, sprite_menu(), camera_menu(), ui_menu()]);
    if is_2d { entries.push(submenu("scene-create-light", Some(ic::SUN), "Light", crate::context_menus::create_light_entries())); }
    entries
}

pub(crate) fn component_entries(enabled: bool, world: &me_ecs::World, entity: Option<me_ecs::Entity>) -> [MenuEntry; 2] {
    let entry = |name: &str, id: &str, glyph| item_ex(id, Some(glyph), name, "", enabled, false);
    [
        submenu("comp-render-2d", Some(ic::IMAGE), "Rendering 2D", {
            let mut entries = vec![entry("Sprite Renderer", "Add2D_Sprite", ic::IMAGE)];
            entries.extend(crate::lighting_2d_actions::component_entries(world, entity));
            entries
        }),
        submenu("comp-ui", Some(ic::LAYOUT_GRID), "UI", vec![
            entry("Canvas", "Add2D_Canvas", ic::LAYOUT_GRID), entry("Image", "Add2D_Image", ic::IMAGE),
            entry("Text", "Add2D_Text", ic::FILE_TEXT), entry("Button", "Add2D_Button", ic::MOUSE_POINTER_2),
        ]),
    ]
}
