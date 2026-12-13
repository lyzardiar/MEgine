//! Direct authored references in saved animation, Sprite, Tile and material documents.

use me_anim::{AnimationClip2D, AnimatorController, TrackKind2D};
use me_asset::{SpriteAtlas, SpriteAtlasEntry};
use me_base::AssetGuid;
use serde::de::DeserializeOwned;

mod material;
mod tiles;

#[cfg(test)]
mod tests;

enum Media {
    Clip,
    Controller,
    Atlas,
    Tile,
    RuleTile,
    RuleTileVariant,
    Material,
    TypedMaterial,
}

fn kind(path: &str) -> Option<Media> {
    let path = path.to_ascii_lowercase();
    [
        (".anim2d.ron", Media::Clip),
        (".controller.ron", Media::Controller),
        (".spriteatlas.ron", Media::Atlas),
        (".tile.ron", Media::Tile),
        (".ruletile.ron", Media::RuleTile),
        (".ruletilevariant.ron", Media::RuleTileVariant),
        (".mat.ron", Media::Material),
        (".mmat.ron", Media::TypedMaterial),
    ].into_iter().find_map(|(suffix, kind)| path.ends_with(suffix).then_some(kind))
}

pub(super) fn supports(path: &str) -> bool { kind(path).is_some() }

pub(super) fn visit(path: &str, bytes: &[u8], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    let kind = kind(path).ok_or("Unsupported animation, Sprite, Tile or material document")?;
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?.trim_start_matches('\u{feff}');
    match kind {
        Media::Clip => clip(parse(text)?, emit),
        Media::Controller => {
            controller(parse(text)?, emit);
            Ok(())
        }
        Media::Atlas => atlas(parse(text)?, emit),
        Media::Tile => tiles::tile(parse(text)?, emit),
        Media::RuleTile => tiles::rule_tile(parse(text)?, emit),
        Media::RuleTileVariant => tiles::variant(parse(text)?, emit),
        Media::Material => material::snapshot(parse(text)?, emit),
        Media::TypedMaterial => material::typed(parse(text)?, emit),
    }
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    ron::Options::default().with_recursion_limit(32).from_str(text).map_err(|error| error.to_string())
}

fn reference(emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32), label: &str, guid: Option<AssetGuid>, hint: &str, slice: u32) {
    let guid = guid.filter(|guid| !guid.is_zero());
    if guid.is_some() || !hint.is_empty() { emit(label, guid, hint, slice); }
}

fn clip(clip: AnimationClip2D, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if clip.version != AnimationClip2D::default().version { return Err(format!("Unsupported 2D clip version {}", clip.version)); }
    for track in &clip.tracks {
        let (property, keys) = match &track.kind {
            TrackKind2D::SpriteFrame { keys } => ("Sprite Frame", keys),
            TrackKind2D::ImageFrame { keys } => ("Image Frame", keys),
            _ => continue,
        };
        for key in keys {
            let frame = &key.value;
            reference(emit, &format!("Slot {} {property}, tick {}", track.slot, key.tick),
                Some(frame.sprite_guid), &frame.sprite_path, frame.sprite_slice_id);
        }
    }
    clip.validate().map_err(|error| error.to_string())
}

fn controller(controller: AnimatorController, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) {
    // `motion` is an embedded glTF clip name or demo label. The typed 2D motion fields carry project references.
    super::records::visit_controller_states("Base Layer", &controller.states, emit);
    if let Some(layer) = &controller.override_layer_2d {
        super::records::visit_controller_states("Override Layer", &layer.states, emit);
    }
}

fn atlas(atlas: SpriteAtlas, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if atlas.schema_version != SpriteAtlas::default().schema_version {
        return Err(format!("Unsupported Sprite Atlas schema {}", atlas.schema_version));
    }
    let mut has_folder = false;
    for (index, entry) in atlas.entries.iter().enumerate() {
        match entry {
            SpriteAtlasEntry::Sprite { guid, path, slice_id } =>
                reference(emit, &format!("Atlas Sprite {}", index + 1), Some(*guid), path, *slice_id),
            SpriteAtlasEntry::Folder { path } => {
                has_folder = true;
                reference(emit, "Atlas folder", None, path, 0);
            }
        }
    }
    if !matches!(atlas.max_page_size, 2048 | 4096) || !SpriteAtlas::is_valid_padding(atlas.padding_px) {
        return Err("Invalid Sprite Atlas page size or padding".into());
    }
    if has_folder { return Err("Sprite Atlas folder members were not expanded".into()); }
    Ok(())
}
