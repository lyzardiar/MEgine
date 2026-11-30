use super::*;
use crate::state::FocusedInput;
use crate::tool_state::frame_debugger_actions::{Channel, Target};
use me_ui::WidgetKind;

const DOCK_SIZES: [([u32; 2], Option<f32>, &str); 3] = [
    (FULL, None, "columns"), ([1024, 720], Some(690.0), "tabs"), ([880, 640], Some(380.0), "stacked"),
];

pub(super) fn preflight(editor: &mut Editor, out: &Path) -> Result {
    fs::create_dir_all(out)?;
    editor.click("Menu_Window")?;
    editor.click("MenuSub_win-analysis")?;
    editor.click("Win_FrameDebugger")?;
    require(editor.state.dock.is_tab_active("frame_debugger") && editor.state.focus_panel == FocusPanel::FrameDebugger,
        "FD-01 Window > Analysis did not open and focus Frame Debugger")?;
    let mut cold_widths = Vec::new();
    for (size, dock_width, _) in DOCK_SIZES {
        editor.set_workspace(size, dock_width);
        let tree = editor.tree();
        let panel = rect(&tree, "FrameDebuggerBody")?;
        let button = rect(&tree, "Btn_FdEmptyCapture::Label")?;
        require(hover_name(&tree, button.x + button.width * 0.5, button.y + button.height * 0.5) == "Btn_FdEmptyCapture",
            format!("FD-02 capture label did not resolve to its button at {size:?}"))?;
        cold_widths.push((size, panel.width, panel.height));
        editor.screenshot(&out.join(format!("{}x{}-disabled.png", size[0], size[1])))?;
    }
    write_ron(&out.join("disabled_dock_sizes.ron"), &cold_widths)?;
    editor.set_workspace(FULL, None);
    println!("Dock disabled_layouts={} menu_open=pass capture_hit=pass", cold_widths.len());
    Ok(())
}

pub(super) fn verify(editor: &mut Editor, out: &Path) -> Result {
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    require(editor.state.focus_panel == FocusPanel::FrameDebugger, "FD-01 Ctrl+8 did not focus Frame Debugger")?;
    verify_keyboard(editor, out)?;
    let mut layouts = Vec::new();
    let game_size = editor.state.tools.frame_dbg.report().ok_or("missing PBR report")?.target_size;
    for (size, dock_width, mode) in DOCK_SIZES {
        editor.set_workspace(size, dock_width);
        let tree = editor.tree();
        let panel = rect(&tree, "FrameDebuggerBody")?;
        let tree_pane = rect(&tree, "FdTreePane")?;
        let preview = rect(&tree, "FdPreviewPane")?;
        let toolbar = rect(&tree, "FdToolbar")?;
        let gap = 0.5;
        match mode {
            "columns" => {
                let details = rect(&tree, "FdStatePane")?;
                require(panel.width >= 860.0 && tree_pane.x + tree_pane.width <= preview.x + gap
                    && preview.x + preview.width <= details.x + gap && (preview.y - details.y).abs() < gap, "FD-12 wide panels must occupy three nonoverlapping columns")?;
            }
            "tabs" => require((560.0..860.0).contains(&panel.width) && tree_pane.x + tree_pane.width <= preview.x + gap
                && crate::workspace::find_rect(&tree, "Tab_FdState").is_some(), "FD-12 medium Dock must lay out tree and tabbed preview side by side")?,
            _ => {
                let transport = rect(&tree, "FdToolbar::Transport")?;
                require(panel.width < 560.0 && toolbar.y + toolbar.height <= transport.y + gap
                    && tree_pane.y + tree_pane.height <= preview.y + gap, "FD-12 narrow Dock must stack tree above preview and split the toolbar")?;
            }
        }
        require(editor.state.tools.frame_dbg.report().is_some_and(|r| r.target_size == game_size),
            "FD-12 Dock resize changed the frozen capture size")?;
        let step = editor.state.tools.frame_dbg.selected;
        editor.click_child("Btn_FdStepPrev::Label", "Btn_FdStepPrev")?;
        require(editor.state.tools.frame_dbg.selected == step - 1, format!("FD-02 {mode} step label did not bubble"))?;
        let row = format!("FdEventRow_{}", step - 1);
        editor.click_child(&format!("{row}::Label"), &row)?;
        editor.click_child("Btn_FdStepLast::Label", "Btn_FdStepLast")?;
        require(editor.state.tools.frame_dbg.selected == editor.state.tools.frame_dbg.last(), "FD-02 last-step label failed")?;
        let name = format!("{}x{}", size[0], size[1]);
        editor.screenshot(&out.join(format!("{name}.png")))?;
        if mode != "columns" {
            editor.click_child("Tab_FdState::Label", "Tab_FdState")?;
            verify_cards(&editor.tree())?;
            editor.screenshot(&out.join(format!("{name}-state.png")))?;
            editor.click_child("Tab_FdPreview::Label", "Tab_FdPreview")?;
        } else { verify_cards(&editor.tree())?; }
        let tree = editor.tree();
        require(tree.iter().any(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { view_id: 6, .. })
            && n.computed_rect.width > 1.0 && n.computed_rect.height > 1.0), "FD-04 attachment preview is missing view_id 6")?;
        require(crate::workspace::find_rect(&tree, "Banner_FrozenViewport").is_some(), "FD-04 frozen viewport banner missing")?;
        let labels = tree.iter().filter_map(|(_, n)| match &n.kind { WidgetKind::Label { text, .. } => Some((n.name.as_str(), text.as_str())), _ => None });
        if !editor.gpu.caps.supports_timestamp_query {
            let labels: Vec<_> = labels.collect();
            let pass_times: Vec<_> = labels.iter().filter(|(id, _)| id.starts_with("FdPassRow_") && id.ends_with("::Timing")).collect();
            require(labels.iter().any(|(id, text)| id.starts_with("Badge_FdGpuTiming::") && (text.contains("N/A") || text.contains("Off")))
                && !pass_times.is_empty() && pass_times.iter().all(|(_, text)| *text == "N/A"),
                "FD-10 GPU timing badge or Pass N/A is missing")?;
        }
        layouts.push((size, mode, panel.width, panel.height));
    }
    write_ron(&out.join("dock_sizes.ron"), &layouts)?;
    println!("Dock snapshots={} panel_widths={:?}", layouts.len(), layouts.iter().map(|r| r.2).collect::<Vec<_>>());
    editor.set_workspace(FULL, None);
    verify_isolation_and_recovery(editor, out)?;
    verify_lifecycle(editor, out)
}

fn verify_keyboard(editor: &mut Editor, out: &Path) -> Result {
    let tree = editor.tree();
    for name in ["Slider_FdStep::Track", "Slider_FdStep::Progress"] {
        let node = tree.iter().find(|(_, n)| n.name == name).map(|(_, n)| n).ok_or_else(|| format!("FD-02 missing {name}"))?;
        require(node.style.corner_radius == 0.0, format!("FD-02 {name} needs square corners"))?;
    }
    editor.key(KeyCode::Space, ModifiersState::SHIFT);
    require(editor.state.dock.maximized.as_ref().is_some_and(|t| t.id == "frame_debugger"), "FD-01 Shift+Space did not maximize the panel")?;
    editor.key(KeyCode::Space, ModifiersState::SHIFT);
    require(editor.state.dock.maximized.is_none(), "FD-01 Shift+Space did not restore the Dock")?;
    editor.key(KeyCode::Home, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == 0 && editor.state.tools.frame_dbg.options.attachment == Attachment::Depth,
        "FD-07/09 Home did not select the first step and auto-select depth")?;
    let tree = editor.tree();
    let cut = tree.iter().find(|(_, n)| n.name == "FdTruncateCursor::Line").map(|(_, n)| n).ok_or("FD-02 missing truncation line")?;
    require(cut.style.corner_radius == 0.0, "FD-02 truncation line needs square corners")?;
    editor.click("Tab_FdAttachColor0")?;
    require(editor.state.tools.frame_dbg.options.attachment == Attachment::Depth, "FD-07 Color0 activated on a depth-only pass")?;
    editor.screenshot(&out.join("shadow-depth.png"))?;
    editor.key(KeyCode::BracketRight, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == 1, "FD-09 right bracket did not step forward")?;
    editor.key(KeyCode::ArrowLeft, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == 0, "FD-09 left arrow did not step back")?;
    let selected = editor.state.selected.ok_or("PBR fixture needs a selected hierarchy entity for Delete isolation")?;
    let entity_count = editor.app.world.entities().len();
    for code in [KeyCode::Delete, KeyCode::Escape] { editor.key(code, ModifiersState::empty()); }
    require(editor.state.selected == Some(selected) && editor.app.world.get_entity(selected).is_ok() && editor.app.world.entities().len() == entity_count
        && editor.state.tools.frame_dbg.status == Status::Frozen, "FD-09 Delete/Escape changed scene selection or destroyed capture")?;
    editor.click("Input_FdSearch")?;
    require(editor.state.focused_input == FocusedInput::FrameDebugSearch, "FD-09 search did not take text focus")?;
    editor.key(KeyCode::ArrowRight, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == 0, "FD-09 search arrow leaked into stepping")?;
    editor.key(KeyCode::Escape, ModifiersState::empty());
    require(editor.state.focused_input == FocusedInput::None && editor.state.tools.frame_dbg.status == Status::Frozen,
        "FD-09 Escape did not release search focus and preserve capture")?;
    let forward = editor.state.tools.frame_dbg.report().and_then(|r| r.passes.iter().find(|p| p.label == "forward_pbr_pass"))
        .ok_or("missing Forward")?.range.start;
    editor.state.tools.frame_dbg.set_step(forward);
    require(editor.state.tools.frame_dbg.options.attachment == Attachment::Color, "FD-07 Forward did not restore preferred Color0")?;
    editor.key(KeyCode::KeyD, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.options.attachment == Attachment::Depth, "FD-07 D did not select Forward depth")?;
    editor.key(KeyCode::KeyC, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.options.attachment == Attachment::Color, "FD-07 C did not restore Forward color")?;
    editor.click_child("Btn_FdChanR::Label", "Btn_FdChanR")?;
    require(editor.state.tools.frame_dbg.options.channel == Channel::R, "FD-07 channel selection did not route")?;
    let grayscale = editor.replay(forward, Attachment::Color, &out.join("forward-red-attachment.png"))?;
    require(grayscale.pixels().all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255), "FD-07 red channel did not broadcast to opaque grayscale")?;
    editor.screenshot(&out.join("forward-red.png"))?;
    editor.click_child("Btn_FdChanRGBA::Label", "Btn_FdChanRGBA")?;
    editor.key(KeyCode::End, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == editor.state.tools.frame_dbg.last(), "FD-09 End did not seek to last event")?;
    let fd = &editor.state.tools.frame_dbg;
    let prev_pass_end = fd.current().and_then(|(e, _)| fd.report()?.passes.get(e.pass.checked_sub(1)?))
        .map(|pass| pass.range.end - 1).ok_or("missing previous Pass")?;
    editor.key(KeyCode::PageUp, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == prev_pass_end, "FD-09 PageUp did not select previous Pass end")?;
    editor.key(KeyCode::PageDown, ModifiersState::empty());
    require(editor.state.tools.frame_dbg.selected == editor.state.tools.frame_dbg.last(), "FD-09 PageDown did not select next Pass end")
}

fn verify_isolation_and_recovery(editor: &mut Editor, out: &Path) -> Result {
    // Let the compositor publish the restored Dock size before measuring the preview slot.
    editor.frame()?;
    let game = editor.slot("game_view")?;
    let scene = editor.slot("scene_view")?;
    let preview = editor.slot("FdAttachmentViewport")?;
    let before = editor.screenshot(&out.join("isolation-frozen-before.png"))?;
    let last = editor.state.tools.frame_dbg.last();
    editor.state.tools.frame_dbg.set_step(0);
    let step = editor.screenshot(&out.join("isolation-frozen-step0.png"))?;
    require(region_delta(&before, &step, scene) == 0 && region_delta(&before, &step, game) > 100
        && region_delta(&before, &step, preview) > 100, "FD-04 selected step did not update both preview slots in isolation")?;
    editor.state.tools.frame_dbg.set_step(last);
    editor.state.cam_yaw += 0.47;
    let camera = editor.app.world.query::<(me_ecs::Entity, &me_render::Camera3D)>().iter(&editor.app.world)
        .find(|(_, camera)| camera.active).map(|(e, _)| e).ok_or("PBR fixture missing an active camera")?;
    translate_camera(editor, camera, 1.5)?;
    let moved = editor.screenshot(&out.join("isolation-frozen-after.png"))?;
    let frozen_pixels = region_delta(&before, &moved, game);
    let preview_pixels = region_delta(&before, &moved, preview);
    let live_scene_pixels = region_delta(&before, &moved, scene);
    require(frozen_pixels == 0 && preview_pixels == 0 && live_scene_pixels > 100,
        format!("FD-03/04 isolation: Game changed {frozen_pixels}, preview changed {preview_pixels}, Scene changed {live_scene_pixels}"))?;
    let shell = |image: &image::RgbaImage| image::imageops::crop_imm(image, 0, 0, 140, 28).to_image();
    require(pixel_delta(&shell(&before), &shell(&moved))?.0 == 0,
        "FD-03 Editor shell changed while moving cameras")?;
    editor.click_at([scene.x + scene.width * 0.5, scene.y + scene.height * 0.5]);
    editor.key(KeyCode::ArrowLeft, ModifiersState::empty());
    require(editor.state.focus_panel == FocusPanel::Scene && editor.state.tools.frame_dbg.selected == last,
        "FD-03/09 Scene did not acquire focus independently of the frozen Game")?;
    editor.click_child("Btn_FdToggleEnable::Label", "Btn_FdToggleEnable")?;
    let resumed = editor.screenshot(&out.join("resumed-live.png"))?;
    let changed = region_delta(&moved, &resumed, game);
    let fd = &editor.state.tools.frame_dbg;
    require(changed > 100 && fd.status == Status::Disabled && fd.session.is_none() && fd.preview.is_none(),
        format!("FD-11 Disable did not release the session and render the changed Game camera ({changed} changed pixels)"))?;
    translate_camera(editor, camera, -3.0)?;
    let after_resume = editor.screenshot(&out.join("resumed-camera-changed.png"))?;
    let changed_live = region_delta(&resumed, &after_resume, game);
    require(changed_live > 100, format!("FD-11 live Game did not reflect the post-Disable camera edit ({changed_live} changed pixels)"))?;
    println!("isolation scene_changed={live_scene_pixels} frozen_game_changed={frozen_pixels} embedded_changed={preview_pixels} resumed_game_changed={changed} post_disable_changed={changed_live}");
    Ok(())
}

fn translate_camera(editor: &mut Editor, camera: me_ecs::Entity, dx: f32) -> Result {
    editor.app.world.get_mut::<me_ecs::LocalTransform>(camera).ok_or("PBR camera transform missing")?.translation[0] += dx;
    editor.app.tick_edit_only();
    Ok(())
}

fn verify_lifecycle(editor: &mut Editor, out: &Path) -> Result {
    editor.click("Btn_FdEmptyCapture")?;
    editor.frozen()?;
    editor.click_child("Btn_FrozenResumeLive::Label", "Btn_FrozenResumeLive")?;
    require(editor.state.tools.frame_dbg.status == Status::Disabled, "FD-11 Resume Live did not close capture")?;
    editor.load(CANVAS)?;
    editor.click("PlayButton")?;
    require(editor.state.is_playing && !editor.state.is_paused, "FD-11 fixture did not enter running Play")?;
    editor.click("Btn_FdToggleEnable")?;
    editor.frozen()?;
    require(editor.state.is_paused && editor.state.tools.frame_dbg.auto_paused, "FD-11 Game capture did not auto-pause Play")?;
    editor.click("Btn_FrozenResumeLive")?;
    require(!editor.state.is_paused, "FD-11 Resume Live did not restore Play")?;
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::F5, ModifiersState::empty());
    editor.frozen()?;
    editor.click("PlayButton")?;
    require(!editor.state.is_playing && editor.state.tools.frame_dbg.status == Status::Disabled
        && editor.state.tools.frame_dbg.notice.is_some(), "FD-11 Stop did not invalidate the frozen capture")?;
    editor.screenshot(&out.join("stop-invalidated.png"))?;
    editor.key(KeyCode::Digit8, ModifiersState::CONTROL);
    editor.key(KeyCode::Space, ModifiersState::SHIFT);
    editor.click("Btn_FdToggleEnable")?;
    for _ in 0..3 { editor.frame()?; }
    require(editor.state.tools.frame_dbg.status == Status::Unavailable, "FD-03 missing target did not time out")?;
    editor.screenshot(&out.join("target-unavailable.png"))?;
    editor.click("Btn_FdOpenTargetViewport")?;
    editor.frozen()?;
    editor.click("Drop_FdTargetViewport")?;
    editor.click("FdTargetScene")?;
    editor.frozen()?;
    let fd = &editor.state.tools.frame_dbg;
    require(fd.target == Target::Scene && fd.frozen(0) && !fd.frozen(2), "FD-03 Scene retarget did not isolate Game")?;
    editor.screenshot(&out.join("scene-target.png"))?;
    editor.state.reimport_selected_asset();
    let fd = &editor.state.tools.frame_dbg;
    require(fd.status == Status::Disabled && fd.session.is_none() && fd.notice.is_some(), "FD-11 asset reimport did not invalidate the capture")?;
    editor.screenshot(&out.join("asset-invalidated.png"))?;
    println!("lifecycle auto_pause=pass stop_invalidation=pass asset_invalidation=pass unavailable_recovery=pass scene_retarget=pass");
    Ok(())
}

fn verify_cards(tree: &UiTree) -> Result {
    for name in ["Card_FdEventSummary", "Card_FdSourceSummary", "Card_FdPipelineState", "Card_FdGraphBindings"] {
        require(crate::workspace::find_rect(tree, name).is_some(), format!("FD-08 missing state card {name}"))?;
    }
    Ok(())
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    crate::workspace::find_rect(tree, id).ok_or_else(|| format!("missing widget {id}").into())
}

fn region_delta(before: &image::RgbaImage, after: &image::RgbaImage, rect: UiRect) -> usize {
    let [x0, x1] = [(rect.x + 8.0).ceil() as u32, (rect.x + rect.width - 8.0).floor() as u32];
    let [y0, y1] = [(rect.y + 40.0).ceil() as u32, (rect.y + rect.height - 8.0).floor() as u32];
    (y0..y1.min(before.height())).flat_map(|y| (x0..x1.min(before.width())).map(move |x| (x, y)))
        .filter(|&(x, y)| before.get_pixel(x, y) != after.get_pixel(x, y)).count()
}
