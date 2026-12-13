use me_base::AssetGuid;
use me_scene::{CanvasSpriteSlots, format::EntityRecord};

pub(super) fn visit(record: &EntityRecord, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    if let Some(image) = &record.ui_image {
        emit("Image", image.sprite_guid, &image.sprite_path, image.sprite_slice_id);
        emit("Image render texture", image.render_texture_guid, &image.render_texture_path, 0);
    }
    if let Some(image) = &record.ui_raw_image {
        emit("Raw image", image.texture.guid, &image.texture.path, 0);
    }
    if let Some(text) = &record.ui_text {
        if let Some(font) = &text.font {
            emit("Font", font.guid, &font.path, 0);
        }
        for (index, font) in text.fallback_fonts.iter().enumerate() {
            emit(&format!("Fallback font [{index}]"), font.guid, &font.path, 0);
        }
        for binding in &text.inline_sprite_bindings {
            let sprite = &binding.sprite;
            emit(&format!("Inline sprite {:.64}", binding.key), sprite.guid, &sprite.path, sprite.slice_id);
        }
    }
    if let Some(table) = record.localized_text.as_ref().and_then(|binding| binding.table.as_ref()) {
        emit("String table", table.guid, &table.path, 0);
    }
    if let Some(dropdown) = &record.ui_dropdown {
        for (index, option) in dropdown.options.iter().enumerate() {
            emit(&format!("Dropdown option [{index}]"), option.sprite_guid, &option.sprite_path, option.sprite_slice_id);
        }
    }
    if let Some(button) = &record.ui_button {
        visit_slots("Button", &button.sprites, emit);
    }
    if let Some(toggle) = &record.ui_toggle {
        visit_slots("Toggle", &toggle.sprites, emit);
        visit_slots("Toggle on", &toggle.on_sprites, emit);
    }
}

fn visit_slots(control: &str, slots: &CanvasSpriteSlots, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    for (state, sprite) in [
        ("normal", &slots.normal), ("hover", &slots.hovered), ("focus", &slots.focused),
        ("pressed", &slots.pressed), ("disabled", &slots.disabled),
    ] {
        if let Some(sprite) = sprite {
            emit(&format!("{control} {state}"), sprite.guid, &sprite.path, sprite.slice_id);
        }
    }
}
