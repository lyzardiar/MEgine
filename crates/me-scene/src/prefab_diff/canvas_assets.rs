//! Compare Canvas asset identities while retaining references for field operations.

use super::{PrefabDiffError as Error, PrefabFieldValue as Value, fields::{Field, asset_identity, required}};
use crate::{CanvasSpriteSlots, EntityRecord, format::font::{normalize_fallbacks, normalize_primary}};
use me_base::{AssetGuid, FontAssetRef};

pub(crate) fn paths_changed(before: &EntityRecord, after: &EntityRecord) -> bool {
    before.ui_text.as_ref().zip(after.ui_text.as_ref()).is_some_and(|(before, after)| {
        before.font != after.font || before.fallback_fonts != after.fallback_fonts
    }) || before.ui_button.as_ref().zip(after.ui_button.as_ref()).is_some_and(|(before, after)| before.sprites != after.sprites)
        || before.ui_toggle.as_ref().zip(after.ui_toggle.as_ref()).is_some_and(|(before, after)| {
            before.sprites != after.sprites || before.on_sprites != after.on_sprites
        })
}

fn font_identity(font: &FontAssetRef) -> (Option<AssetGuid>, &str, u32) {
    asset_identity((font.guid, &font.path, 0))
}

pub(super) const FONT: Field = Field {
    key: "ui_text.font",
    read: |record| record.ui_text.as_ref().map(|text| {
        let canonical = normalize_primary(text.font.clone());
        Value::project(&text.font, &canonical.as_ref().map(font_identity))
    }).transpose(),
    write: |record, value| {
        let font = normalize_primary(required(value)?.decode()?);
        record.ui_text.as_mut().ok_or(Error::ComponentMissing)?.font = font;
        Ok(())
    },
};

pub(super) const FALLBACK_FONTS: Field = Field {
    key: "ui_text.fallback_fonts",
    read: |record| record.ui_text.as_ref().map(|text| {
        let canonical = normalize_fallbacks(text.fallback_fonts.clone());
        let identities: Vec<_> = canonical.iter().map(font_identity).collect();
        Value::project(&text.fallback_fonts, &identities)
    }).transpose(),
    write: |record, value| {
        let fallbacks = normalize_fallbacks(required(value)?.decode()?);
        record.ui_text.as_mut().ok_or(Error::ComponentMissing)?.fallback_fonts = fallbacks;
        Ok(())
    },
};

fn read_sprites(slots: &CanvasSpriteSlots) -> Result<Value, Error> {
    let comparable = [&slots.normal, &slots.hovered, &slots.focused, &slots.pressed, &slots.disabled]
        .map(|slot| slot.as_ref().map(|sprite| asset_identity((sprite.guid, &sprite.path, sprite.slice_id))));
    Value::project(slots, &comparable)
}

macro_rules! sprite_slots {
    ($component:ident, $field:ident) => {
        Field {
            key: concat!(stringify!($component), ".", stringify!($field)),
            read: |record| record.$component.as_ref().map(|value| read_sprites(&value.$field)).transpose(),
            write: |record, value| {
                let slots = required(value)?.decode()?;
                record.$component.as_mut().ok_or(Error::ComponentMissing)?.$field = slots;
                Ok(())
            },
        }
    };
}

pub(super) const BUTTON_SPRITES: Field = sprite_slots!(ui_button, sprites);
pub(super) const TOGGLE_SPRITES: Field = sprite_slots!(ui_toggle, sprites);
pub(super) const TOGGLE_ON_SPRITES: Field = sprite_slots!(ui_toggle, on_sprites);
