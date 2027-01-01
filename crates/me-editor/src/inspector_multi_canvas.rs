//! Shared UI and Sprite Renderer properties. Only expose controls with a group edit path.
use super::*;
use crate::canvas_color::CanvasColor as Color;
use crate::insp_widgets::inspector_available_width;
use crate::inspector_2d::{self as ui, selection};
use me_base::SpriteDrawMode;
use me_render::SpriteRenderer;
use me_scene::{SelectableTransition, UiButton, UiImage, UiText};

impl Form<'_> {
    fn canvas_field(&self, tree: &mut UiTree, id: &str, label: &str) {
        let value = header::common(self.state, self.app, |app, e| crate::inspector_2d_actions::field_edit(&app.world, e, id, None).map(|v| v.0)).flatten();
        if !self.enabled || !selection::enabled(self.state, self.app, id) {
            return summary(tree, self.sec, &format!("Readonly{id}"), label, value);
        }
        let value = value.as_deref().unwrap_or("—");
        if id == "UiText" {
            ui::field(tree, self.state, self.sec, id, label, value, 54.0);
            return;
        }
        let row = property_rows(tree, self.sec, &format!("{id}Row"), label, 70.0, 4.0).1;
        ui::field_in_row(tree, self.state, row, id, value, 20.0);
        if id == "OrderInLayer" && ui::shared_order_invalid(self.state) {
            crate::insp_widgets::property_message(tree, self.sec, "OrderInLayerError", "Enter a 32-bit signed integer.", pk::ERR);
        }
    }

    pub(super) fn canvas_color(&self, tree: &mut UiTree, target: Color, label: &str) {
        let enabled = self.enabled && crate::color_picker::canvas_color_editable(self.state, self.app, target);
        Self { enabled, ..*self }.color(tree, target.trigger(), label, ColorTarget::Canvas(target));
    }

    pub(super) fn color_transition(&self, tree: &mut UiTree, control: crate::inspector_canvas_sprite_swap::Control) -> bool {
        use crate::inspector_canvas_sprite_swap::{Control, slots};
        let read = |e| control.read(&self.app.world, e);
        let mode = header::common(self.state, self.app, |_, e| read(e).map(|v| v.0)).flatten();
        let key = control.key();
        self.picker(tree, &format!("Swap{key}Mode"), "Transition", mode.map(|v| match v {
            SelectableTransition::ColorTint => "Color Tint", SelectableTransition::SpriteSwap => "Sprite Swap",
        }), OpenMenu::CanvasPicker);
        if mode != Some(SelectableTransition::SpriteSwap) { return mode == Some(SelectableTransition::ColorTint); }
        for group in 0..if control == Control::Toggle { 2 } else { 1 } {
            if control == Control::Toggle {
                let text = if group == 0 { "Off Sprites" } else { "On Sprites" };
                crate::insp_widgets::property_message(tree, self.sec, &format!("SwapToggleSprites{group}"), text, pk::TEXT);
            }
            for (i, label) in ["Normal", "Highlighted", "Selected", "Pressed", "Disabled"].into_iter().enumerate() {
                let slot = header::common(self.state, self.app, |_, e| {
                    let (_, shared, on) = read(e)?;
                    let bank = if group == 0 { shared } else { on? };
                    Some(slots(bank)[i])
                }).flatten();
                let name = slot.map(|s| s.as_ref().map_or_else(|| "None (Empty)".into(), |v| ui::sprite_picker_value(self.state, v.guid, &v.path, v.slice_id).0));
                self.picker(tree, &format!("Swap{key}Slot{}", group * 5 + i), label, name.as_deref(), OpenMenu::CanvasPicker);
            }
        }
        false
    }

    fn sprite_ref(&self, tree: &mut UiTree, sprite: bool) {
        let id = if sprite { "SpriteAssetPickBtn" } else { "UiImgSpritePickBtn" };
        let value = header::common(self.state, self.app, |app, e| {
            if sprite {
                let s = app.world.get::<SpriteRenderer>(e)?;
                Some((s.sprite_guid, &s.sprite_path, s.sprite_slice_id))
            } else {
                let i = app.world.get::<UiImage>(e)?;
                Some((i.sprite_guid, &i.sprite_path, i.sprite_slice_id))
            }
        }).flatten().map(|(guid, path, slice)| ui::sprite_picker_value(self.state, guid, path, slice).0);
        let enabled = self.enabled && selection::asset_editable(self.state, self.app, id);
        let label = if sprite { "Sprite" } else { "Source Image" };
        Self { enabled, ..*self }.picker(tree, id, label, value.as_deref(), OpenMenu::CanvasPicker);
    }

    pub(super) fn canvas(&self, tree: &mut UiTree, kind: Kind) {
        let Self { state, app, sec, enabled } = *self;
        let picker = |tree: &mut UiTree, id: &str, label: &str, value: Option<String>| self.picker(tree, id, label, value.as_deref(), OpenMenu::CanvasPicker);
        match kind {
            Kind::Sprite => {
                let read = |e| app.world.get::<SpriteRenderer>(e);
                self.sprite_ref(tree, true);
                self.canvas_color(tree, Color::Sprite, "Color");
                let draw = header::common(state, app, |_, e| read(e).map(|s| s.draw_mode)).flatten();
                picker(tree, ui::adaptive::DRAW, "Draw Mode", draw.map(|v| format!("{v:?}")));
                if draw == Some(SpriteDrawMode::Tiled) {
                    picker(tree, ui::adaptive::TILE, "Tile Mode", header::common(state, app, |_, e| read(e).map(|s| s.tile_mode)).flatten().map(|v| format!("{v:?}")));
                }
                if state.inspected_entities().iter().all(|&e| read(e).is_some_and(|s| matches!(s.draw_mode, SpriteDrawMode::Tiled | SpriteDrawMode::Sliced))) {
                    self.canvas_field(tree, "SpriteSizeX", "Width");
                    self.canvas_field(tree, "SpriteSizeY", "Height");
                    if enabled { ui::action(tree, state, sec, ui::adaptive::NATURAL, "Use Natural Size"); }
                }
                let layer = header::common(state, app, |_, e| read(e).map(|s| s.sorting_layer.as_str())).flatten();
                self.picker(tree, "SortingLayerPickBtn", "Sorting Layer", layer, OpenMenu::CanvasPicker);
                self.canvas_field(tree, "OrderInLayer", "Order in Layer");
            }
            Kind::UiImage => {
                self.sprite_ref(tree, false);
                self.canvas_color(tree, Color::Image, "Color");
                let draw = header::common(state, app, |a, e| a.world.get::<UiImage>(e).map(|i| i.draw_mode)).flatten();
                picker(tree, crate::inspector_image_fill_actions::DRAW_MODE, "Image Type", draw.map(|v| format!("{v:?}")));
                if draw == Some(SpriteDrawMode::Filled) && state.inspected_entities().iter().all(|&e| app.world.get::<UiImage>(e).is_some_and(|i| !i.has_render_texture())) {
                    self.image_fill(tree);
                } else { self.canvas_field(tree, "UiImageRadius", "Corner Radius"); }
                self.image_hit(tree);
            }
            Kind::UiText => {
                let read = |e| app.world.get::<UiText>(e);
                self.canvas_field(tree, "UiText", "Text");
                let Some(entity) = state.active_inspected_entity() else { return; };
                crate::inspector_font_ui::primary(tree, sec, app, state, entity);
                crate::inspector_font_ui::build(tree, sec, app, state, entity, inspector_available_width(tree, sec));
                self.canvas_field(tree, "UiFontSize", "Font Size");
                self.canvas_field(tree, "UiLineHeight", "Line Height");
                self.canvas_color(tree, Color::Text, "Color");
                picker(tree, "UiAlignHPickBtn", "Horizontal", header::common(state, app, |_, e| read(e).map(|t| t.h_align)).flatten().map(|v| format!("{v:?}")));
                picker(tree, "UiAlignVPickBtn", "Vertical", header::common(state, app, |_, e| read(e).map(|t| t.v_align)).flatten().map(|v| format!("{v:?}")));
                for (id, label, get) in [
                    ("UiTextWrapToggle", "Word Wrap", (|t: &UiText| t.wrap) as fn(&UiText) -> bool),
                    ("UiTextRichToggle", "Rich Text", |t: &UiText| t.rich_text),
                    ("UiTextRaycastToggle", "Raycast Target", |t: &UiText| t.raycast_target),
                    ("UiTextAutoSizeToggle", "Auto Size", |t: &UiText| t.auto_size.enabled),
                ] {
                    let row = property_rows(tree, sec, &format!("{id}Row"), label, 20.0, 4.0).1;
                    let val = header::common(state, app, |_, e| read(e).map(get)).flatten();
                    let ctrl = checkbox_value(tree, id, val, enabled);
                    tree.add_child(row, ctrl);
                }
                let mode = header::common(state, app, |_, e| read(e).map(|t| t.render_mode)).flatten();
                let mode_row = property_rows(tree, sec, "UiTextRenderModeRow", "Render Mode", 110.0, 3.0).1;
                let bmp = crate::kit::text_btn(tree, state, "UiTextRenderModeBitmap", None, "Bitmap", false, 20.0, true, mode == Some(me_scene::UiTextRenderMode::Bitmap), pk::TEXT);
                let sdf = crate::kit::text_btn(tree, state, "UiTextRenderModeSdf", None, "SDF", false, 20.0, true, mode == Some(me_scene::UiTextRenderMode::Sdf), pk::TEXT);
                tree.add_child(mode_row, bmp);
                tree.add_child(mode_row, sdf);
                ui::text_overflow::build(tree, state, &app.world, sec, entity, ui::text_overflow::input_role(&app.world, entity));
            }
            Kind::UiButton => {
                if self.color_transition(tree, crate::inspector_canvas_sprite_swap::Control::Button) {
                    for (target, label) in [(Color::Normal, "Normal Color"), (Color::Hover, "Highlighted"), (Color::Press, "Pressed Color"), (Color::Focus, "Selected Color"), (Color::Disabled, "Disabled Color")] {
                        self.canvas_color(tree, target, label);
                    }
                }
                self.on_click(tree);
            }
            _ => {}
        }
    }

    fn image_fill(&self, tree: &mut UiTree) {
        use crate::{inspector_image_fill as fill, inspector_image_fill_actions as actions};
        let Self { state, app, sec, enabled } = *self;
        let read = |e| app.world.get::<UiImage>(e).map(|i| i.fill.normalized());
        let method = header::common(state, app, |_, e| read(e).map(|f| f.method)).flatten();
        self.picker(tree, actions::METHOD, "Fill Method", method.map(|m| actions::METHOD_NAMES[m as usize]), OpenMenu::CanvasPicker);
        if let Some(method) = method {
            let origin = header::common(state, app, |_, e| read(e).map(|f| f.origin)).flatten();
            self.picker(tree, actions::ORIGIN, "Fill Origin", origin.map(|o| actions::origin_names(method)[o as usize]), OpenMenu::CanvasPicker);
        }
        let editable = actions::available(state, app, actions::AMOUNT);
        let amount = header::common(state, app, |a, e| crate::timeline_2d_actions::image_fill_amount(state, a, e).or_else(|| read(e).map(|f| f.amount))).flatten();
        if editable { fill::amount_row(tree, state, sec, inspector_available_width(tree, sec), amount, false, true); }
        else { summary(tree, sec, "ReadonlyUiImgFillAmount", "Fill Amount", amount.map(|v| format!("{v:.2}"))); }
        if state.inspected_entities().iter().all(|&e| read(e).is_some_and(|f| actions::radial(f.method))) {
            let row = property_rows(tree, sec, "UiImgFillClockwiseToggleRow", "Clockwise", 20.0, 4.0).1;
            let value = header::common(state, app, |_, e| read(e).map(|f| f.clockwise)).flatten();
            let control = checkbox_value(tree, actions::CLOCKWISE, value, enabled);
            tree.add_child(row, control);
        }
    }

    fn image_hit(&self, tree: &mut UiTree) {
        use crate::{inspector_image_fill::alpha as ui, inspector_image_fill_actions::alpha};
        let Self { state, app, sec, enabled } = *self;
        let read = |e| app.world.get::<UiImage>(e);
        let shape = header::common(state, app, |_, e| read(e).map(|i| i.alpha_hit_threshold.is_some())).flatten();
        let reason = header::common(state, app, |_, e| read(e).map(|i| alpha::lock_reason(state, i))).flatten().unwrap_or_else(|| {
            let targets = state.inspected_entities();
            let off = targets.iter().any(|&e| read(e).is_some_and(|i| !i.raycast_target));
            let filled = targets.iter().any(|&e| read(e).is_some_and(|i| i.draw_mode == SpriteDrawMode::Filled));
            Some(match (off, filled) {
                (true, true) => "All images need Raycast Target and a mode other than Filled.",
                (true, false) => "Enable Raycast Target for all.",
                _ => "Some images use Filled mode.",
            })
        });
        let enabled = enabled && reason.is_none();
        Self { enabled, ..*self }.picker(tree, alpha::PICK, "Hit Shape", shape.map(|v| alpha::SHAPES[usize::from(v)]), OpenMenu::CanvasPicker);
        if shape == Some(true) {
            let threshold = header::common(state, app, |_, e| read(e).and_then(|i| i.alpha_hit_threshold)).flatten();
            let unavailable = state.inspected_entities().iter().any(|&e| read(e).is_some_and(|i| ui::unavailable(&app.world, e, i)));
            ui::threshold(tree, state, sec, inspector_available_width(tree, sec), threshold, enabled, unavailable);
        }
        if let Some(reason) = reason { crate::insp_widgets::property_message(tree, sec, ui::LOCK_REASON, reason, pk::MUTED); }
    }

    fn on_click(&self, tree: &mut UiTree) {
        use crate::{inspector_2d_actions::button, inspector_canvas_group_actions as groups};
        use me_scene::ButtonClickBinding::*;
        let binding = button::shared(self.state, self.app);
        let sec = ui::button_event(tree, self.state, self.sec, binding, self.enabled);
        let form = Self { sec, ..*self };
        let check = |tree: &mut UiTree, id: &str, label: &str| {
            let value = header::common(self.state, self.app, |app, e| app.world.get::<UiButton>(e).and_then(|b| button::checked(&b.on_click, id))).flatten();
            let row = property_rows(tree, sec, &format!("{id}Row"), label, 20.0, 4.0).1;
            let control = checkbox_value(tree, id, value, self.enabled);
            tree.add_child(row, control);
            value == Some(true)
        };
        let Some(binding) = binding else { return; };
        if matches!(binding, SetText { .. } | ToggleEntityActive { .. } | SetButtonInteractable { .. } | SetCanvasGroupState { .. }) {
            form.canvas_field(tree, "ActionTarget", "Target Entity");
        }
        match binding {
            SetText { .. } => form.canvas_field(tree, "ActionTemplate", "Text Template"),
            ScriptCallback { .. } => form.canvas_field(tree, "ActionScript", "JS Function"),
            DemoCounterAndSwapSpriteOrder { .. } => {
                form.canvas_field(tree, "ActionCounter", "Counter Text");
                form.canvas_field(tree, "ActionSprite", "Target Sprite");
                form.canvas_field(tree, "ActionOrder", "Alt Order");
            }
            SetButtonInteractable { .. } => { check(tree, button::INTERACTABLE, "Set Interactable"); }
            SetCanvasGroupState { .. } => {
                if check(tree, groups::OVERRIDE_ALPHA, "Set Alpha") { form.canvas_field(tree, groups::ACTION_ALPHA, "Alpha"); }
                for ((enable, value, label), field) in groups::BOOLS.into_iter().zip(["Interactable", "Blocks Raycasts", "Ignore Parent"]) {
                    if check(tree, enable, label) { check(tree, value, field); }
                }
            }
            None | ToggleEntityActive { .. } => {}
        }
    }
}
