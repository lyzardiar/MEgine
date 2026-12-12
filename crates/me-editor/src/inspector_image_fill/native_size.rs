//! Size a Canvas Image's authored RectTransform from its current source.

use crate::canvas_layout_actions::allows_rect_field;
use crate::canvas_ops::edit_components;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::{canvas_binding_ui, kit};
use me_app::App;
use me_asset::SpriteRegion;
use me_base::SpriteDrawMode;
use me_ecs::Entity;
use me_scene::{CanvasComponentEdit as Edit, RectTransform, UiImage};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const BUTTON: &str = "UiImgNativeSizeBtn";
pub(super) const LABEL: &str = "Set Native Size";

// Canvas sprite rendering uses 100 reference pixels per logical unit.
const CANVAS_REFERENCE_PPU: f32 = 100.0;

pub(super) fn build(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    entity: Entity,
    image: &UiImage,
    region: Option<SpriteRegion>,
    width: f32,
) {
    if !supports_native_size(image) {
        return;
    }
    let status = native_rect(app, state, entity, image, || region);
    let enabled = status.is_ok();
    let button = kit::text_btn(
        tree,
        state,
        BUTTON,
        None,
        LABEL,
        false,
        24.0,
        true,
        enabled && state.canvas_controls.focus.as_deref() == Some(BUTTON),
        if enabled { pk::TEXT } else { pk::MUTED },
    );
    tree.get_mut(button).unwrap().accessible_label = Some(LABEL.into());
    tree.add_child(parent, button);
    if let Err(reason) = status {
        tree.get_mut(button).unwrap().kind = WidgetKind::Panel;
        tree.set_style(
            button,
            UiStyle {
                fill_color: pk::INPUT,
                hit_test_transparent: true,
                ..tree.get(button).unwrap().style
            },
        );
        canvas_binding_ui::wrapped_label(
            tree,
            parent,
            "UiImgNativeSizeReason",
            reason,
            pk::MUTED,
            width,
        );
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if id != BUTTON {
        return false;
    }
    if state.inspected_entity() == Some(entity)
        && let Some(image) = app
            .world
            .get::<UiImage>(entity)
            .filter(|image| supports_native_size(image))
        && let Ok(rect) = native_rect(app, state, entity, image, || {
            super::source::resolve(state, image).region
        })
        && app.world.get::<RectTransform>(entity) != Some(&rect)
    {
        edit_components(state, app, entity, LABEL, [Edit::Rect(Some(rect))]);
    }
    true
}

fn supports_native_size(image: &UiImage) -> bool {
    image.has_render_texture()
        || matches!(
            image.draw_mode,
            SpriteDrawMode::Simple | SpriteDrawMode::Filled
        )
}

fn native_rect(
    app: &App,
    state: &EditorState,
    entity: Entity,
    image: &UiImage,
    sprite: impl FnOnce() -> Option<SpriteRegion>,
) -> Result<RectTransform, &'static str> {
    if state.is_playing || crate::inspector_2d_actions::object_locked(state, &app.world, entity) {
        return Err("Native size is unavailable while the Image is read-only.");
    }
    let mut rect = *app
        .world
        .get::<RectTransform>(entity)
        .ok_or("The Image has no Rect Transform.")?;
    if ["RectWidth", "RectHeight", "AnchorMaxX", "AnchorMaxY"]
        .into_iter()
        .any(|field| !allows_rect_field(app, entity, field))
    {
        return Err("The Canvas or layout controls this Rect Transform.");
    }
    let size = if image.has_render_texture() {
        let texture = state
            .render_texture
            .index
            .resolve_ref(&image.render_texture())
            .ok()
            .flatten()
            .ok_or("The Render Texture dimensions are unavailable.")?;
        [
            texture.descriptor.width as f32,
            texture.descriptor.height as f32,
        ]
    } else {
        let region = sprite().ok_or("Assign a readable Source Image to use native size.")?;
        let [_, _, width, height] = region.rect_px;
        let units_per_pixel = CANVAS_REFERENCE_PPU / region.pixels_per_unit;
        [
            width as f32 * units_per_pixel,
            height as f32 * units_per_pixel,
        ]
    };
    if !size.into_iter().all(|axis| axis.is_finite() && axis > 0.0) {
        return Err("The source has invalid dimensions.");
    }

    // A fixed anchor makes size_delta the full logical size on each axis.
    rect.anchor_max = rect.anchor_min;
    rect.size_delta = size;
    Ok(rect)
}
