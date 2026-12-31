use super::{Draft, RAW_IMAGE_FILTERS, action};
use crate::inspector_components::static_preview;
use crate::sprite_authoring_ui as ui;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use crate::{insp_widgets, kit};
use me_asset::{DesktopTextureFormat, TextureImportSettings, meta::TextureWrapMode};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::Path;

pub(super) fn size_label(size: u32) -> String {
    if size == u32::MAX { "Unlimited".into() } else { format!("{size} px") }
}

pub(super) fn wrap_label(mode: TextureWrapMode) -> &'static str {
    super::WRAP_MODES.iter().find(|(_, _, value)| *value == mode).map_or("Repeat", |(_, label, _)| label)
}

pub(super) fn anisotropy_label(level: u8) -> String {
    super::ANISOTROPY_LEVELS.iter().find(|(_, _, value)| *value == level)
        .map_or_else(|| format!("{level}x"), |(_, label, _)| (*label).into())
}

pub(super) fn desktop_format_label(format: DesktopTextureFormat, settings: TextureImportSettings) -> &'static str {
    match format {
        DesktopTextureFormat::Auto if settings.normal_map => "Auto (BC5)",
        DesktopTextureFormat::Auto => "Auto (BC7)",
        DesktopTextureFormat::Rgba8 if settings.srgb && !settings.normal_map => "RGBA8 (sRGB)",
        DesktopTextureFormat::Rgba8 => "RGBA8 (Linear)",
    }
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, path: &Path, width: f32, height: f32, token: u64, draft: &Draft, fresh: bool) -> UiNodeId {
    let style = UiStyle { width: Some(width), height: Some(height), clip_children: true, ..Default::default() };
    let outer = tree.spawn("TextureImporter", WidgetKind::Panel, UiStyle { fill_color: pk::SIDE, ..style });
    let viewport = tree.spawn("InspectorBody", WidgetKind::Panel, style);
    tree.add_child(outer, viewport);
    let body = ui::content(tree, state, viewport, "InspectorContent", width, state.insp_scroll, 8.0);
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let caption = if draft.dirty() { format!("{filename} *") } else { filename.into_owned() };
    ui::title(tree, state, body, "TextureImporterName", &caption, path);

    let read_only = super::source::sidecar_read_only(path);
    let editable = fresh && draft.can_edit() && !read_only;
    let settings = draft.settings.effective();
    if draft.snapshot.is_ok() {
        for (field, title, value, enabled) in [
            ("Srgb", "sRGB", settings.srgb, editable && !settings.normal_map),
            ("NormalMap", "Normal Map", settings.normal_map, editable),
            ("GenerateMips", "Generate Mips", settings.generate_mips, editable),
        ] {
            let id = action(token, field);
            let row = ui::property_row(tree, body, &format!("{id}Row"), title);
            let control = insp_widgets::checkbox_value(tree, &id, Some(value), enabled);
            tree.get_mut(control).unwrap().accessible_label = Some(title.into());
            tree.add_child(row, control);
        }
        let filter_label = RAW_IMAGE_FILTERS.iter().find(|(_, _, mode)| *mode == settings.raw_image_filter).unwrap().1;
        let pickers = [
            Some(("MaxSize", "Max Size", size_label(settings.max_size))),
            Some(("DesktopFormat", "Desktop Format", desktop_format_label(settings.desktop_format, settings).to_owned())),
            (!settings.normal_map).then(|| ("RawImageFilter", "Raw Image Filter", filter_label.to_owned())),
            Some(("WrapU", "Wrap U", wrap_label(settings.wrap_u).to_owned())),
            Some(("WrapV", "Wrap V", wrap_label(settings.wrap_v).to_owned())),
            Some(("Anisotropy", "Anisotropy", anisotropy_label(settings.anisotropy))),
        ];
        for (name, title, label) in pickers.into_iter().flatten() {
            let id = action(token, name);
            let row = ui::property_row(tree, body, &format!("Texture{name}Row"), title);
            let field = insp_widgets::picker_field(tree, state, &id, None, &label,
                state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id.as_str()));
            if tree.get(row).unwrap().style.direction == FlexDir::Column {
                let style = tree.get(field).unwrap().style;
                tree.set_style(field, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..style });
            }
            tree.get_mut(field).unwrap().accessible_label = Some(title.into());
            tree.add_child(row, field);
            if !editable { crate::inspector_2d::selection::disable_last(tree, row); }
        }
        if settings.normal_map {
            ui::message(tree, body, "TextureNormalLinear", "Normal maps use linear color.", pk::MUTED);
        }
        ui::message(tree, body, "TextureMaterialMips", "Material texture arrays manage their own format and mips. Raw Image uses RGBA8.", pk::MUTED);
    }

    if let Some(diagnostic) = draft.diagnostic() {
        ui::error(tree, body, "TextureImportDiagnostic", diagnostic);
    } else if read_only {
        ui::error(tree, body, "TextureImportReadOnly", "The texture sidecar is read-only.");
    }
    let apply = action(token, "Apply");
    let revert = action(token, "Revert");
    let reimport = action(token, "Reimport");
    ui::buttons_enabled(tree, state, body, "TextureImportActions", ui::inner_width(tree, body), [
        (apply.as_str(), "Apply", editable && (draft.dirty() || draft.needs_sidecar)),
        (revert.as_str(), "Revert", fresh && draft.can_revert()),
        (reimport.as_str(), "Reimport", fresh && draft.can_edit()),
    ]);
    if draft.ordinary() {
        ui::action_enabled(tree, state, body, &action(token, "ShowSprite"), "Sprite Import Settings…", fresh && !draft.dirty());
    }
    let divider = kit::hline(tree, "TexturePreviewSeparator");
    tree.add_child(body, divider);
    static_preview::attach(tree, body, state, path, (width - 16.0).max(1.0), height.clamp(96.0, 320.0));
    outer
}
