use super::*;

impl Form<'_> {
    pub(super) fn diagnostics(&mut self, body: UiNodeId, app: &App, entity: Entity, mask: UiMask, image: Option<&UiImage>, status: &diag::Status) {
        if !status.active { return; }
        let slot = self.tree.spawn("UiMaskDiagSlot", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 5.0, ..Default::default() });
        self.tree.add_child(body, slot);
        let width = self.inner - 14.0;
        if let Some(gate) = status.gate {
            use diag::Gate::*;
            let (id, title, message, buttons): (_, _, _, &[(&str, &str)]) = match gate {
                MissingImage if app.world.get::<me_scene::UiRawImage>(entity).is_some() => (
                    "UiMaskMissingImageCard", "Mask requires UI Image", "Remove Raw Image to add an Image, or convert this mask to RectMask2D.",
                    &[("Btn_UiMaskConvertToRectMask", "Convert to RectMask2D")]),
                MissingImage => ("UiMaskMissingImageCard", "Missing UI Image", "Fail-Closed · 0 draw and 0 hit. Add an Image to this entity.",
                    &[("Btn_UiMaskAddUiImage", "+ Add UI Image"), ("Btn_UiMaskAddAndPickSprite", "+ Add & Pick Sprite…")]),
                Unbound => ("UiMaskUnboundSpriteCard", "No Sprite assigned", "Fail-Closed · An empty source never becomes a solid white mask.",
                    &[("Btn_UiMaskPickSprite", "Pick Mask Sprite…"), ("Btn_UiMaskConvertToRectMask", "Convert to RectMask2D")]),
                Broken => {
                    let located = image.and_then(|image| crate::canvas_preview::resolve_sprite_source(self.state, image.sprite_guid, &image.sprite_path));
                    ("UiMaskBrokenSpriteCard", "Missing Sprite or slice", "Fail-Closed · The authored slice ID is preserved.",
                        if located.is_some() { &[("Btn_UiMaskRelinkSlice", "Relink Valid Slice…"), ("Btn_UiMaskUseFullRect0", "Use Full Rect #0"), ("Btn_UiMaskLocateBrokenSource", "Locate Source")] }
                        else { &[("Btn_UiMaskRelinkSprite", "Relink Sprite…"), ("Btn_UiMaskLocateBrokenSource", "Locate Source")] })
                }
                ZeroSize => {
                    let stretch = app.world.get::<RectTransform>(entity).is_some_and(|rect| rect.anchor_min != rect.anchor_max);
                    ("UiMaskZeroSizeCard", "Mask has zero area", "Fail-Closed · Restore a nonzero width and height.",
                        if stretch { &[("Btn_UiMaskFixZeroSize", "Restore 100×100"), ("Btn_UiMaskResetStretchOffsets", "Reset Stretch Offsets")] }
                        else { &[("Btn_UiMaskFixZeroSize", "Restore 100×100")] })
                }
                Singular(owner) => ("UiMaskSingularMatrixCard", "Singular Mask transform", "Fail-Closed · The mask transform cannot be inverted.",
                    if owner == entity { &[("Btn_UiMaskFixSingularScale", "Restore Mask Scale")] }
                    else { &[("Btn_UiMaskSelectSingularAncestor", "Select Singular Ancestor")] }),
                Depth => ("UiMaskDepth9Card", "Fail-Closed · Layer 9 / Max 8", "Entry stencil depth d = 8. This subtree has 0 draw and 0 hit. RectMask2D and siblings use 0 depth.", &[]),
            };
            let color = if gate == Depth { pk::ERR } else { pk::WARN };
            let card = self.diagnostic_card(slot, id, title, color);
            self.text(card, &format!("{id}::Message"), message, pk::TEXT, width);
            if gate == Depth {
                let divider = kit::hline(self.tree, "UiMaskDepth9Card::Divider");
                self.tree.set_style(divider, UiStyle { corner_radius: 0.0, ..self.tree.get(divider).unwrap().style });
                self.tree.add_child(card, divider);
                for (i, &ancestor) in status.ancestors.iter().enumerate() {
                    let depth = i + 1;
                    let name = app.world.get::<SceneName>(ancestor).map_or("Mask", |name| name.0.as_str());
                    let id = me_scene::scene_record_id(&app.world, ancestor).unwrap_or_else(|| ancestor.to_bits());
                    let image = app.world.get::<UiImage>(ancestor);
                    let source = image.map(|image| image.sprite_slice_id).unwrap_or_default();
                    let opaque = if image.is_some_and(|image| diag::opaque_rectangle(self.state, image)) { " Opaque★" } else { "" };
                    let row = kit::row(self.tree, format!("UiMaskDepth9Card::Ancestor{depth}"), 24.0, 4.0, [0.0; 2]);
                    self.tree.add_child(card, row);
                    let button_width = if self.stacked { 54.0 } else { 110.0 };
                    let width = width - button_width - 4.0;
                    let info = if self.stacked { format!("[d={depth}] {name}{opaque}") } else { format!("[d={depth}] {name} (#{id}) · Slice #{source}{opaque}") };
                    let caption = kit::text(self.tree, format!("UiMaskDepth9Card::AncestorLabel{depth}"), &fit(&info, width), 11.0, pk::TEXT, FontKind::Sans, Some(width));
                    self.tree.add_child(row, caption);
                    let label = if self.stacked { format!("Sel #{depth}") } else { format!("Select Ancestor #{depth}") };
                    self.button(row, &format!("Btn_UiMaskSelectAncestor_{depth}"), &label, button_width);
                }
                self.text(card, "UiMaskDepth9Card::Blocked", "[!d9] This node is blocked", pk::ERR, width);
                let mut buttons = vec![("Btn_UiMaskConvertToRectMask", "Convert to RectMask2D")];
                if status.ancestors.last().is_some_and(|&e| app.world.get::<me_ecs::ParentEntity>(e).is_some() && app.world.get::<me_scene::UiCanvas>(e).is_none()) {
                    buttons.push(("Btn_UiMaskLiftAboveParentMask", "Lift Above Mask #8"));
                }
                self.buttons(card, "UiMaskDepth9Card::Actions", &buttons, true);
            } else {
                self.buttons(card, &format!("{id}::Actions"), buttons, true);
                if status.ancestors.len() == usize::from(me_scene::MAX_UI_MASK_DEPTH) {
                    self.text(card, "Lbl_UiMaskCoexistingDepth9", "Stencil depth also exceeds 8", pk::ERR, width);
                }
            }
        } else if let Some((_, reason)) = diag::atlas_fallback(self.state, image) {
            let card = self.diagnostic_card(slot, "UiMaskAtlasFallbackNotice", "Atlas fallback · Source Alpha", pk::INFO);
            self.text(card, "UiMaskAtlasFallbackNotice::Reason", &reason, pk::TEXT, width);
            self.buttons(card, "UiMaskAtlasFallbackNotice::Actions", &[("Btn_UiMaskRebuildAtlas", "Rebuild Atlas"), ("Btn_UiMaskLocateAtlas", "Locate Atlas")], true);
        }
        if !mask.alpha_cutoff.is_finite() {
            let value = if mask.alpha_cutoff.is_nan() { "NaN" } else if mask.alpha_cutoff.is_sign_negative() { "−Inf" } else { "+Inf" };
            let card = self.diagnostic_card(slot, "UiMaskInvalidCutoffBanner", &format!("{value} → 0.05"), pk::WARN);
            self.text(card, "UiMaskInvalidCutoffBanner::Hint", "Runtime uses 0.05. The authored value is preserved until normalized.", pk::TEXT, width);
            self.buttons(card, "UiMaskInvalidCutoffBanner::Actions", &[("Btn_UiMaskNormalizeCutoff", "Normalize to 0.05")], true);
        }
    }

    fn diagnostic_card(&mut self, slot: UiNodeId, id: &str, title: &str, color: [f32; 4]) -> UiNodeId {
        let card = self.card(slot, id, true);
        let bar = self.tree.spawn(format!("{id}::AccentBar"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(2.0), height: Some(25.0),
            fill_color: color, corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
        });
        self.tree.add_child(card, bar);
        self.text(card, &format!("{id}::Title"), title, color, self.inner - 14.0);
        card
    }
}
