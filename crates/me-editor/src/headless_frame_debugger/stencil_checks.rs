use super::*;
use me_render::frame_debugger::CANVAS_STENCIL_PALETTE;

const MASK: &str = "assets/canvas-image-mask/scenes/Main.mscene.ron";

pub(super) fn run(output: &Path, no_timestamps: bool) -> Result {
    let root = std::env::current_dir()?;
    let output = std::path::absolute(output)?;
    let project = output.join("project");
    for pack in ["assets/canvas-image-mask", "assets/canvas-2d-mvp"] {
        crate::headless_canvas::copy_fixture(&root.join(pack), &project.join(pack))?;
    }
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
    let mut editor = Editor::new(gpu, project);
    editor.set_workspace(FULL, None);
    editor.state.game_aspect = crate::state::GameAspect::Ratio16x9;
    editor.load(MASK)?;
    capture(&mut editor)?;
    let (push, draw, pop) = (event(&editor, "Mask_HideGraphic", "canvas_mask_push")?,
        event(&editor, "Btn_MaskedA2", "canvas_masked_draw")?, event(&editor, "Mask_HideGraphic", "canvas_mask_pop")?);
    require(push > 0 && draw == push + 1 && pop == draw + 1, format!("expected three adjacent independent rows, found {push}, {draw}, {pop}"))?;
    let fd = &editor.state.tools.frame_dbg;
    let stencil = fd.session.as_ref().and_then(|session| session.shared_report()).and_then(|report| report.canvas_mask_stencil())
        .ok_or("missing canvas_mask_stencil attachment")?;
    require(stencil.format == "Stencil8" && stencil.clear == Some(0) && stencil.stored, "unexpected Canvas stencil attachment metadata")?;

    editor.state.tools.frame_dbg.set_step(push - 1);
    let before = preview(&mut editor, Attachment::Color)?;
    editor.key(KeyCode::ArrowRight, ModifiersState::empty());
    require(row_has_label(&mut editor, push, "MaskPush"), "hidden Push must have a selectable MaskPush row")?;
    let at_push = preview(&mut editor, Attachment::Color)?;
    let (push_changed, push_delta) = pixel_delta(&before, &at_push)?;
    require(push_changed == 0, format!("hidden MaskPush changed {push_changed} Color0 pixels, max delta {push_delta}"))?;
    editor.key(KeyCode::KeyS, ModifiersState::empty());
    check_legend(&mut editor)?;
    let pushed = preview(&mut editor, Attachment::Stencil)?;
    require(depth_at(&pushed, [568, 176], 1), "hidden MaskPush did not stamp depth 1 at Zone A2")?;

    editor.key(KeyCode::ArrowRight, ModifiersState::empty());
    require(row_has_label(&mut editor, draw, "MaskedDraw"), "masked child must have a selectable MaskedDraw row")?;
    let drawn = preview(&mut editor, Attachment::Stencil)?;
    require(pixel_delta(&pushed, &drawn)?.0 == 0, "MaskedDraw modified stencil")?;
    editor.click("Tab_FdAttachColor0")?;
    let at_draw = preview(&mut editor, Attachment::Color)?;
    let (draw_changed, _) = pixel_delta(&at_push, &at_draw)?;
    require(draw_changed > 0, "MaskedDraw did not change Color0")?;
    editor.key(KeyCode::ArrowRight, ModifiersState::empty());
    require(row_has_label(&mut editor, pop, "MaskPop"), "colorless Pop must have a selectable MaskPop row")?;
    let at_pop = preview(&mut editor, Attachment::Color)?;
    let (pop_changed, pop_delta) = pixel_delta(&at_draw, &at_pop)?;
    require(pop_changed == 0, format!("MaskPop changed {pop_changed} Color0 pixels, max delta {pop_delta}"))?;
    editor.click("Tab_FdAttachStencil")?;
    require(depth_at(&preview(&mut editor, Attachment::Stencil)?, [568, 176], 0), "MaskPop did not restore Zone A2 to depth 0")?;

    let mut zone_c_steps = Vec::new();
    for (name, stage, depth) in [("Mask_L2_Ring", "canvas_mask_push", 1), ("Mask_L4_Diamond", "canvas_mask_push", 2),
        ("Mask_L4_Diamond", "canvas_mask_pop", 1), ("Mask_L2_Ring", "canvas_mask_pop", 0)] {
        let step = event(&editor, name, stage)?;
        editor.state.tools.frame_dbg.set_step(step);
        require(depth_at(&preview(&mut editor, Attachment::Stencil)?, [256, 536], depth), format!("Zone C step {step} {name} {stage}: expected depth {depth}"))?;
        zone_c_steps.push(step);
    }
    let final_step = editor.state.tools.frame_dbg.last();
    editor.key(KeyCode::End, ModifiersState::empty());
    let end = preview(&mut editor, Attachment::Stencil)?;
    let end_nonzero = end.pixels().filter(|pixel| pixel.0 != stencil_color(0)).count();
    require(end_nonzero == 0, format!("frame ended with {end_nonzero} nonzero stencil pixels"))?;

    editor.load(CANVAS)?;
    capture(&mut editor)?;
    let tree = editor.tree();
    require(tree.iter().any(|(_, node)| node.name == "Tab_FdAttachStencil::Label" && node.style.text_color == crate::theme_ext::pk::DIM),
        "Stencil tab must be visually disabled on an unmasked capture")?;
    editor.key(KeyCode::KeyS, ModifiersState::empty());
    editor.click("Tab_FdAttachStencil")?;
    let fd = &editor.state.tools.frame_dbg;
    require(fd.attachment(Attachment::Stencil).is_none() && fd.options.attachment == Attachment::Color, "unmasked stencil tab/shortcut must leave Color0 selected")?;
    let evidence = serde_json::json!({
        "adapter": editor.gpu.caps.adapter_name, "backend": format!("{:?}", editor.gpu.caps.backend), "fixture": MASK,
        "target_size": [end.width(), end.height()], "hidden_push": push, "masked_draw": draw, "pop": pop,
        "push_color_changed": push_changed, "draw_color_changed": draw_changed, "pop_color_changed": pop_changed,
        "zone_c_steps": zone_c_steps, "zone_c_depths": [1, 2, 1, 0], "final_step": final_step, "final_nonzero": end_nonzero,
        "legend_swatches": CANVAS_STENCIL_PALETTE.len(), "unmasked_stencil_disabled": true,
    });
    fs::write(output.join("im12-stencil.json"), serde_json::to_string_pretty(&evidence)?)?;
    println!("IM-12 passed: Push #{push} / MaskedDraw #{draw} / Pop #{pop}, Color0 changed={push_changed}/{draw_changed}/{pop_changed}, Zone C=1/2/1/0, final nonzero={end_nonzero}, unmasked tab disabled");
    Ok(())
}

fn capture(editor: &mut Editor) -> Result {
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::F5, ModifiersState::empty());
    editor.frozen()
}

fn event(editor: &Editor, name: &str, stage: &str) -> Result<usize> {
    let fd = &editor.state.tools.frame_dbg;
    let report = fd.session.as_ref().and_then(|session| session.shared_report()).ok_or("no shared capture report")?;
    report.events.iter().find(|event| event.stage_tag == stage && event.quad_sources.iter().any(|span| {
        me_ecs::Entity::try_from_bits(span.entity_bits).and_then(|entity| editor.app.world.get::<me_scene::SceneName>(entity)).is_some_and(|n| n.0 == name)
    })).map(|event| event.event_id as usize).ok_or_else(|| format!("missing {stage} for {name}").into())
}

fn row_has_label(editor: &mut Editor, step: usize, label: &str) -> bool {
    let tree = editor.tree();
    let id = format!("FdEventRow_{step}::Label");
    let prefix = format!("#{step} {label}");
    editor.state.tools.frame_dbg.selected == step && tree.iter().any(|(_, node)| node.name == id
        && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.starts_with(&prefix)))
}

fn check_legend(editor: &mut Editor) -> Result {
    let tree = editor.tree();
    let legend = crate::workspace::find_rect(&tree, "FdStencilLegend").ok_or("missing stencil legend")?;
    for (depth, rgb) in CANVAS_STENCIL_PALETTE.into_iter().enumerate() {
        let id = format!("FdStencilLegend::{depth}");
        require(tree.iter().any(|(_, node)| node.name == format!("{id}::Label") && node.computed_rect.width > 0.0 && node.computed_rect.height > 0.0
            && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == &depth.to_string())), format!("missing stencil depth label {depth}"))?;
        require(tree.iter().any(|(_, node)| {
            let r = node.computed_rect;
            node.name == format!("{id}::Swatch") && node.style.fill_color == crate::theme_ext::hex(rgb) && node.style.corner_radius == 0.0
                && r.width > 0.0 && r.height == 4.0 && r.x >= legend.x && r.x + r.width <= legend.x + legend.width
        }), format!("invalid stencil depth swatch {depth}"))?;
    }
    Ok(())
}

fn preview(editor: &mut Editor, attachment: Attachment) -> Result<image::RgbaImage> {
    editor.frame()?;
    let fd = &editor.state.tools.frame_dbg;
    require(fd.options.attachment == attachment && !fd.preview_dirty, format!("step {} did not replay expected attachment", fd.selected))?;
    read_preview(&editor.gpu, fd.preview.as_ref().ok_or("missing frame preview")?)
}

fn stencil_color(depth: usize) -> [u8; 4] {
    let [_, r, g, b] = CANVAS_STENCIL_PALETTE[depth].to_be_bytes();
    [r, g, b, 255]
}

fn depth_at(image: &image::RgbaImage, [x, y]: [u32; 2], depth: usize) -> bool {
    image.get_pixel(x * image.width() / 1280, y * image.height() / 720).0 == stencil_color(depth)
}
