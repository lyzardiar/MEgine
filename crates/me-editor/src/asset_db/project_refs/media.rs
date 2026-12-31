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
    SpriteRig,
    SpriteParts,
    SurfaceShader,
    MaterialSubGraph,
}

fn kind(path: &str) -> Option<Media> {
    if me_asset::surface_shader::is_subgraph(path) { return Some(Media::MaterialSubGraph); }
    if me_asset::surface_shader::is_shader(path) { return Some(Media::SurfaceShader); }
    let file = std::path::Path::new(path);
    if me_asset::SpriteRig2DAsset::is_asset_path(file) { return Some(Media::SpriteRig); }
    if me_asset::SpriteParts2DAsset::is_asset_path(file) { return Some(Media::SpriteParts); }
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

// Atlas folders are dynamic membership, not serialized references to
// individual IDs. Only their explicit Sprite entries can become dangling.
pub(super) fn supports_slices(path: &str) -> bool {
    matches!(kind(path), Some(Media::Clip | Media::Atlas | Media::Tile | Media::RuleTile | Media::RuleTileVariant | Media::SpriteRig | Media::SpriteParts))
}

pub(super) fn visit_slices(path: &str, bytes: &[u8], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    match kind(path) {
        Some(Media::Atlas) => atlas(parse(decode_text(bytes)?)?, emit, true),
        Some(Media::SpriteParts) => parts(parse(decode_text(bytes)?)?, emit, true),
        _ => visit(path, bytes, emit),
    }
}

fn decode_text(bytes: &[u8]) -> Result<&str, String> {
    Ok(std::str::from_utf8(bytes).map_err(|error| error.to_string())?.trim_start_matches('\u{feff}'))
}

pub(crate) fn visit(path: &str, bytes: &[u8], emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    let kind = kind(path).ok_or("Unsupported animation, Sprite, Tile or material document")?;
    let text = decode_text(bytes)?;
    match kind {
        Media::Clip => clip(parse(text)?, emit),
        Media::Controller => {
            controller(parse(text)?, emit);
            Ok(())
        }
        Media::Atlas => atlas(parse(text)?, emit, false),
        Media::Tile => tiles::tile(parse(text)?, emit),
        Media::RuleTile => tiles::rule_tile(parse(text)?, emit),
        Media::RuleTileVariant => tiles::variant(parse(text)?, emit),
        Media::Material => material::snapshot(parse(text)?, emit),
        Media::TypedMaterial => material::typed(parse(text)?, emit),
        Media::SpriteRig => rig(parse(text)?, emit),
        Media::SpriteParts => parts(parse(text)?, emit, false),
        Media::SurfaceShader => {
            let first = text.lines().next().unwrap_or_default().trim_start();
            if !first.strip_prefix("// me-surface-graph").is_some_and(|s| s.is_empty() || s.starts_with(char::is_whitespace)) {
                return Ok(());
            }
            if let Some(graph) = me_asset::surface_shader::graph::read_graph(text)? {
                for (guid, path) in me_asset::surface_shader::graph::collect_subgraph_refs(&graph) {
                    reference(emit, "Material SubGraph", guid, &path, 0);
                }
            }
            Ok(())
        }
        Media::MaterialSubGraph => {
            let asset = me_asset::surface_shader::graph::SubGraphAsset::from_ron(text)?;
            for (guid, path) in asset.collect_subgraph_refs() {
                reference(emit, "Material SubGraph", guid, &path, 0);
            }
            Ok(())
        }
    }
}

fn rig(rig: me_asset::SpriteRig2DAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if rig.schema_version != me_asset::SpriteRig2DAsset::SCHEMA_VERSION { return Err("Unsupported Sprite Rig schema".into()); }
    let mesh = &rig.mesh;
    reference(emit, "Rig Sprite", Some(mesh.source_sprite_guid), &mesh.source_sprite_path, mesh.source_sprite_slice_id);
    Ok(())
}

fn parts(parts: me_asset::SpriteParts2DAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32), slices: bool) -> Result<(), String> {
    if parts.version != 1 { return Err("Unsupported Sprite Parts version".into()); }
    if !slices {
        reference(emit, "Parts skeleton", Some(parts.skeleton_guid), &parts.skeleton_path, 0);
    }
    for part in parts.categories.iter().flat_map(|category| &category.parts) {
        let mesh = &part.mesh;
        reference(emit, "Part Sprite", Some(mesh.source_sprite_guid), &mesh.source_sprite_path, mesh.source_sprite_slice_id);
    }
    Ok(())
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

fn atlas(atlas: SpriteAtlas, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32), explicit_only: bool) -> Result<(), String> {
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
    if has_folder && !explicit_only { return Err("Sprite Atlas folder members were not expanded".into()); }
    Ok(())
}
