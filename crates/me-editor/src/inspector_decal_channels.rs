//! Multi-channel controls for `DecalProjector` Inspector (Blend Mode, Channel Mask,
//! Normal/ORM paths, Normal Strength, Roughness, Metallic).

use crate::insp_widgets::{checkbox_row, ping_icon_btn, prop_row, slider_row};
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_render::{
    DECAL_CHANNEL_ALBEDO, DECAL_CHANNEL_METALLIC, DECAL_CHANNEL_NORMAL, DECAL_CHANNEL_ROUGHNESS,
    DecalBlendMode, DecalProjector,
};
use me_ui::icons::lucide as ic;
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) const NORMAL_STRENGTH_MIN: f32 = 0.0;
pub(crate) const NORMAL_STRENGTH_MAX: f32 = 2.0;
pub(crate) const ROUGHNESS_MIN: f32 = 0.04;
pub(crate) const ROUGHNESS_MAX: f32 = 1.0;
pub(crate) const METALLIC_MIN: f32 = 0.0;
pub(crate) const METALLIC_MAX: f32 = 1.0;

pub(crate) const CHANNEL_BITS: [(u8, &str, &str); 4] = [
    (DECAL_CHANNEL_ALBEDO, "Albedo", "DecalChanAlbedoToggle@"),
    (DECAL_CHANNEL_NORMAL, "Normal", "DecalChanNormalToggle@"),
    (DECAL_CHANNEL_ROUGHNESS, "Roughness", "DecalChanRoughnessToggle@"),
    (DECAL_CHANNEL_METALLIC, "Metallic", "DecalChanMetallicToggle@"),
];

pub(crate) fn blend_mode_label(mode: DecalBlendMode) -> &'static str {
    match mode {
        DecalBlendMode::Alpha => "Alpha",
        DecalBlendMode::Multiply => "Multiply",
        DecalBlendMode::Additive => "Additive",
    }
}

pub(crate) fn channel_mask_text(mask: u8) -> String {
    let mut parts = Vec::with_capacity(4);
    if (mask & DECAL_CHANNEL_ALBEDO) != 0 { parts.push("A"); }
    if (mask & DECAL_CHANNEL_NORMAL) != 0 { parts.push("N"); }
    if (mask & DECAL_CHANNEL_ROUGHNESS) != 0 { parts.push("R"); }
    if (mask & DECAL_CHANNEL_METALLIC) != 0 { parts.push("M"); }
    if parts.is_empty() { "None".into() } else { parts.join(" ") }
}

pub(crate) fn map_text(path: &str, layer: u32) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        if layer == 0 { "None".into() } else { format!("Layer #{layer}") }
    } else if layer == 0 {
        trimmed.to_owned()
    } else {
        format!("{trimmed} (#{layer})")
    }
}

#[allow(clippy::too_many_arguments)]
fn path_row(
    tree: &mut UiTree,
    state: &EditorState,
    body: UiNodeId,
    row_name: &str,
    label: &str,
    value_name: &str,
    path: &str,
    layer: u32,
    ping_id: &str,
    clear_id: &str,
) {
    let row = prop_row(tree, body, row_name, label);
    let text = map_text(path, layer);
    let lbl = kit::text_grow(tree, value_name, &text, 11.5, pk::MUTED, FontKind::Sans);
    tree.add_child(row, lbl);
    let has_path = !path.trim().is_empty();
    let ping = ping_icon_btn(tree, state, ping_id, has_path,
        if has_path { "Locate Texture in Project" } else { "No project texture assigned" });
    tree.add_child(row, ping);
    if has_path {
        let clear = kit::icon_btn(tree, state, clear_id, ic::X, 20.0, 11.0, false, pk::MUTED);
        tree.add_child(row, clear);
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, owner: Entity, decal: &DecalProjector) {
    let bits = owner.to_bits();

    let blend_row = prop_row(tree, body, "DecalBlendModeRow", "Blend Mode");
    for (id_prefix, label, mode) in [
        ("DecalBlendAlpha@", "Alpha", DecalBlendMode::Alpha),
        ("DecalBlendMultiply@", "Multiply", DecalBlendMode::Multiply),
        ("DecalBlendAdditive@", "Additive", DecalBlendMode::Additive),
    ] {
        let btn = kit::text_btn(
            tree, state, &format!("{id_prefix}{bits}"), None, label,
            false, 20.0, true, decal.blend_mode == mode, pk::TEXT,
        );
        tree.add_child(blend_row, btn);
    }

    for (bit, label, prefix) in CHANNEL_BITS {
        checkbox_row(tree, body, &format!("{prefix}{bits}"), label, (decal.channel_mask & bit) != 0);
    }

    path_row(
        tree, state, body, "DecalNormalTexRow", "Normal Path", "DecalNormalTexValue",
        &decal.normal_path, decal.normal_tex, "DecalNormalTexPingBtn", &format!("DecalClearNormal@{bits}"),
    );
    path_row(
        tree, state, body, "DecalOrmTexRow", "ORM Path", "DecalOrmTexValue",
        &decal.orm_path, decal.orm_tex, "DecalOrmTexPingBtn", &format!("DecalClearOrm@{bits}"),
    );

    slider_row(
        tree, body, &format!("Slider_DecalNormalStrength@{bits}"),
        "Normal Strength", decal.normal_strength, NORMAL_STRENGTH_MIN, NORMAL_STRENGTH_MAX,
    );
    slider_row(
        tree, body, &format!("Slider_DecalRoughness@{bits}"),
        "Roughness", decal.roughness, ROUGHNESS_MIN, ROUGHNESS_MAX,
    );
    slider_row(
        tree, body, &format!("Slider_DecalMetallic@{bits}"),
        "Metallic", decal.metallic, METALLIC_MIN, METALLIC_MAX,
    );
}

fn parse_entity(id: &str, prefix: &str) -> Option<Entity> {
    let bits = id.strip_prefix(prefix)?.parse::<u64>().ok()?;
    Entity::try_from_bits(bits)
}

fn mutate(
    name: &str,
    prefix: &str,
    label: &str,
    state: &mut EditorState,
    app: &mut App,
    f: impl FnOnce(&mut DecalProjector),
) -> bool {
    let Some(owner) = parse_entity(name, prefix) else { return false; };
    if let Some(mut decal) = app.world.get::<DecalProjector>(owner).cloned() {
        f(&mut decal);
        super::edit(state, app, owner, Some(decal), label);
    }
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    for (bit, label, prefix) in CHANNEL_BITS {
        if mutate(name, prefix, &format!("Toggle Decal {label} Channel"), state, app, |d| {
            let next = (d.channel_mask & bit) == 0;
            d.set_channel(bit, next);
        }) {
            return true;
        }
    }
    mutate(name, "DecalBlendAlpha@", "Set Decal Blend Alpha", state, app, |d| d.blend_mode = DecalBlendMode::Alpha)
        || mutate(name, "DecalBlendMultiply@", "Set Decal Blend Multiply", state, app, |d| d.blend_mode = DecalBlendMode::Multiply)
        || mutate(name, "DecalBlendAdditive@", "Set Decal Blend Additive", state, app, |d| d.blend_mode = DecalBlendMode::Additive)
        || mutate(name, "DecalClearAlbedo@", "Clear Decal Albedo Path", state, app, |d| {
            d.albedo_path.clear();
            d.albedo_tex = 0;
        })
        || mutate(name, "DecalClearNormal@", "Clear Decal Normal Path", state, app, |d| {
            d.normal_path.clear();
            d.normal_tex = 0;
        })
        || mutate(name, "DecalClearOrm@", "Clear Decal ORM Path", state, app, |d| {
            d.orm_path.clear();
            d.orm_tex = 0;
        })
}

pub(crate) fn slider(state: &mut EditorState, app: &mut App, id: &str, t: f32) -> bool {
    if !t.is_finite() { return false; }
    let t = t.clamp(0.0, 1.0);
    mutate(id, "Slider_DecalNormalStrength@", "Edit Decal Normal Strength", state, app, |d| {
        d.normal_strength = NORMAL_STRENGTH_MIN + t * (NORMAL_STRENGTH_MAX - NORMAL_STRENGTH_MIN);
    }) || mutate(id, "Slider_DecalRoughness@", "Edit Decal Roughness", state, app, |d| {
        d.roughness = ROUGHNESS_MIN + t * (ROUGHNESS_MAX - ROUGHNESS_MIN);
    }) || mutate(id, "Slider_DecalMetallic@", "Edit Decal Metallic", state, app, |d| {
        d.metallic = METALLIC_MIN + t * (METALLIC_MAX - METALLIC_MIN);
    })
}
