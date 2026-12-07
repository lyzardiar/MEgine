use super::*;
use me_render::{BendDirection2D, IkEffector2D, IkFault2D, IkMirrorMode, SpriteSkin2D, sprite_ik::SpriteIkReadout2D};
use serde_json::json;

fn faults(ed: &Verification, host: Entity, fault: IkFault2D) -> usize {
    ed.app.world.get::<SpriteIkReadout2D>(host).into_iter().flat_map(|r| &r.diagnostics).filter(|d| d.fault == fault).count()
}

fn console(ed: &Verification, fault: IkFault2D) -> usize {
    let prefix = format!("Sprite IK 2D {fault:?}:");
    ed.state.console_logs.iter().filter(|l| l.level == "WARN" && l.message.starts_with(&prefix)).count()
}

pub(super) fn gates(ed: &mut Verification, e: &Evidence) -> VerifyResult {
    let host = open(ed, "K1_ReachCcw")?;
    expand_ik(ed)?;
    let skin = ed.app.world.get::<SpriteSkin2D>(host).cloned().ok_or("fixture has no skin")?;
    ed.app.world.get_mut::<SpriteIk2D>(host).unwrap().solvers[0].mid_joint_id = u32::MAX;
    let authored = ik(ed, host).solvers.clone();
    let undo = history(ed);
    let disabled = SpriteSkin2D { enabled: false, ..skin.clone() };
    let unassigned = SpriteSkin2D { rig_guid: None, rig_path: String::new(), ..skin.clone() };
    let missing = SpriteSkin2D { rig_guid: Some(me_base::AssetGuid([0xEF; 16])), rig_path: "missing.spriterig.ron".into(), ..skin.clone() };
    for (label, binding, banner) in [("U1", None, "Banner_IkMissingSkin2D"),
        ("U2-disabled", Some(disabled), "Banner_IkUnassignedRig"), ("U2-unassigned", Some(unassigned), "Banner_IkUnassignedRig"),
        ("U3-rig-missing", Some(missing), "Banner_IkUpstreamRigSuspended")] {
        ed.app.world.entity_mut(host).remove::<SpriteSkin2D>();
        if let Some(binding) = binding { ed.app.world.entity_mut(host).insert(binding); }
        for _ in 0..3 { ed.app.tick_edit_only(); ed.tree(); }
        e.state(ed, host, label)?;
        ensure(find_named_rect(&ed.tree(), banner).is_some(), format!("{label} did not display {banner}"))?;
        ensure(ik(ed, host).solvers == authored && history(ed) == undo && !ed.state.scene_dirty, format!("{label} modified authored IK"))?;
        ensure(ed.app.world.get::<SpriteIkReadout2D>(host).is_none_or(|r| r.pose().is_none()), format!("{label} did not bypass solving"))?;
        for fault in [IkFault2D::InvalidJointId, IkFault2D::BrokenBoneChain] {
            ensure(faults(ed, host, fault) == 0 && console(ed, fault) == 0, format!("{label} emitted secondary {fault:?}"))?;
        }
    }
    ed.app.world.entity_mut(host).insert(skin);
    ed.app.tick_edit_only();
    e.state(ed, host, "valid_rig_positive_control")?;
    ensure(faults(ed, host, IkFault2D::InvalidJointId) == 1, "malformed chain failed to trigger positive control")
}

fn stroke_color(ed: &mut Verification, color: [f32; 4]) -> usize {
    ed.tree().iter().filter(|(_, n)| n.name == crate::scene_ik2d_overlay::STROKE && n.style.fill_color == color).count()
}

pub(super) fn flip(ed: &mut Verification, e: &Evidence) -> VerifyResult {
    let host = open(ed, "K1_ReachCcw")?;
    expand_ik(ed)?;
    let undo = history(ed).0;
    let original = ik(ed, host).solvers[0].clone();
    for (label, badge, color) in [("before", "↺ CCW", 0x2FBF71), ("after", "↻ CW", 0x38BDF8), ("undo", "↺ CCW", 0x2FBF71)] {
        match label {
            "after" => {
                e.click(ed, "Btn_IkFlipBend_1")?;
                ensure(ik(ed, host).solvers[0].bend_direction == BendDirection2D::Clockwise && history(ed).0 == undo + 1, "Flip did not commit CW once")?;
                angles(ed, host, &[90.0, -90.0])?;
                pixels(ed, &[([156, 76], [255, 0, 0]), ([174, 65], [0, 255, 255])])?;
            }
            "undo" => {
                e.undo(ed)?;
                ensure(ik(ed, host).solvers[0] == original && history(ed).0 == undo, "Flip Undo did not restore the original chain")?;
                angles(ed, host, &[0.0, 90.0])?;
            }
            _ => {}
        }
        e.state(ed, host, label)?;
        let g = geometry(ed, host)?;
        e.write(&format!("{label}-geometry"), serde_json::to_value(&g)?)?;
        e.frame(ed, label, "scene_view")?;
        let tree = ed.tree();
        let view = rect(&tree, "scene_view")?;
        let project = |p| crate::scene_skin2d_overlay::project(&ed.state, [view.width, view.height], me_base::Vec3::from_array(p));
        let root = project(g.joints[0].position);
        let mid = project(g.joints[1].position);
        let axis = mid - root;
        let sign = if label == "after" { 1.0 } else { -1.0 };
        let probes = [0.35, 0.65, 0.95].map(|offset| {
            let angle = axis.y.atan2(axis.x) + sign * offset;
            let p = mid + me_base::Vec2::new(view.x + angle.cos() * 15.0, view.y + angle.sin() * 15.0);
            ([p.x, p.y], tree.iter().any(|(_, n)| n.name == crate::scene_ik2d_overlay::STROKE
                && n.style.fill_color == crate::theme_ext::hex(color) && me_base::Vec2::from_array(center(n.computed_rect)).distance(p) < 2.0))
        });
        e.write(&format!("{label}-bend-arc-probes"), json!(probes))?;
        ensure(label_under(&tree, "scene_view", badge) && probes.iter().all(|(_, hit)| *hit), format!("{label} did not draw the bend arc and {badge}"))?;
    }
    Ok(())
}

pub(super) fn weights(ed: &mut Verification, e: &Evidence) -> VerifyResult {
    for (case, tick, weight, angles_expected) in [("K3_Weight00", 0, 0.0, [0.0, 0.0]), ("K3_Weight05", 0, 0.5, [0.0, 45.0]),
        ("K3_Weight10", 0, 1.0, [0.0, 90.0]), ("K3_Weight05", 15, 0.5, [0.0, 67.5])] {
        let host = open(ed, case)?;
        expand_ik(ed)?;
        if tick > 0 { preview(ed, tick)?; }
        let label = format!("{case}-f{tick}");
        e.state(ed, host, &label)?;
        e.frame(ed, &label, "scene_view")?;
        reveal(ed, "Lbl_IkEffWeight_1::lbl")?;
        e.frame(ed, &format!("{label}-inspector"), "InspectorBody")?;
        angles(ed, host, &angles_expected)?;
        e.write(&format!("{label}-geometry"), serde_json::to_value(geometry(ed, host)?)?)?;
        let expected = if weight == 0.0 { "0.00 (0 ULP)".to_owned() } else { format!("{weight:.2}") };
        ensure(label_under(&ed.tree(), "Lbl_IkEffWeight_1::lbl", &expected), format!("{label} has wrong Inspector weight"))?;
        if weight == 0.0 {
            ensure(label_under(&ed.tree(), "scene_view", &expected), "zero-weight badge missing")?;
            let before = geometry(ed, host)?.joints;
            let bypassed = skinning_2d::game(ed, SIZE)?;
            ed.app.world.get_mut::<SpriteIk2D>(host).unwrap().enabled = false;
            ed.app.tick_edit_only();
            let control = geometry(ed, host)?.joints;
            let same = before.len() == control.len() && before.iter().zip(&control).all(|(a, b)| a.rotation_deg.to_bits() == b.rotation_deg.to_bits()
                && a.position.map(f32::to_bits) == b.position.map(f32::to_bits));
            let pixels_match = bypassed == skinning_2d::game(ed, SIZE)?;
            e.write("zero_ulp", json!({"matched": same, "joint_count": before.len(), "disabled_pixels_match": pixels_match}))?;
            ensure(same && pixels_match, "zero weight differs from disabled IK")?;
        } else if weight == 0.5 {
            let mut ghost = crate::theme_ext::hex(0x38BDF8);
            ghost[3] *= 0.46;
            let mut fan = crate::theme_ext::hex(0x38BDF8);
            fan[3] *= 0.65;
            let counts = [stroke_color(ed, ghost), stroke_color(ed, fan), stroke_color(ed, crate::theme_ext::hex(0x56B8F5))];
            e.write("partial_strokes", json!({"ghost": counts[0], "fan_rays": counts[1], "final": counts[2]}))?;
            ensure(counts.into_iter().all(|n| n > 0) && label_under(&ed.tree(), "scene_view", "w=0.50"), format!("{label} missing partial-weight drawing"))?;
        }
    }
    Ok(())
}

fn mirror_labels(ed: &mut Verification, e: &Evidence, checkpoint: &str, labels: [&str; 2]) -> Result<[UiRect; 2], Box<dyn std::error::Error>> {
    let tree = ed.tree();
    let viewport = rect(&tree, "scene_view")?;
    let paint = ed.compositor.collect_ui_paint(&tree);
    let mut boxes = [UiRect::default(); 2];
    for (i, text) in labels.into_iter().enumerate() {
        let (node, font_size) = tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text: actual, font_size } if node.name == "scene_view::ik2d_badge::text" && actual == text => Some((node, *font_size)),
            _ => None,
        }).ok_or_else(|| format!("missing Scene badge {text}"))?;
        let r = node.computed_rect;
        let width = crate::kit::measure(text, font_size, node.style.font);
        ensure(r.width >= width && viewport.contains(r.x, r.y) && viewport.contains(r.x + r.width, r.y + r.height),
            format!("{text} is clipped or too narrow: {r:?}"))?;
        let bounds = [r.x, r.y, r.width, r.height];
        let glyphs = paint.overlay_text_quads.iter().filter(|quad| quad.color == node.style.text_color
            && quad.clip_rect.into_iter().zip(bounds).all(|(a, b)| (a - b).abs() < 0.01)).count();
        ensure(glyphs >= 2, format!("{text} did not emit visible text quads"))?;
        e.write(checkpoint, json!({"badge": text, "rect": bounds, "measured_width": width, "paint_glyphs": glyphs}))?;
        boxes[i] = r;
    }
    ensure(me_ui::rect_layout::intersect_rect(boxes[0], boxes[1]).is_none(), format!("{checkpoint} Scene badges overlap: {boxes:?}"))?;
    Ok(boxes)
}

pub(super) fn mirror(ed: &mut Verification, e: &Evidence) -> VerifyResult {
    for case in ["K4_MirrorFlipX", "K4_MirrorNegScaleX"] {
        let host = open(ed, case)?;
        expand_ik(ed)?;
        let original = ik(ed, host).solvers[0].clone();
        let undo = history(ed).0;
        let mut original_scene = None;
        for (phase, badge, sign, mid) in [("before", "Anat", "CCW", [-1.0, 0.0]), ("after", "World", "CW", [0.0, 1.0]), ("undo", "Anat", "CCW", [-1.0, 0.0])] {
            if phase == "after" {
                e.click(ed, "Pick_IkMirrorMode_1")?;
                inspector::choice(ed, e, "World Chirality")?;
                ensure(history(ed).0 == undo + 1 && ik(ed, host).solvers[0].mirror_mode == IkMirrorMode::WorldChirality, "mirror pick did not commit once")?;
            } else if phase == "undo" {
                e.undo(ed)?;
                ensure(history(ed).0 == undo && ik(ed, host).solvers[0] == original, "mirror Undo did not restore the chain")?;
            }
            let label = format!("{case}-{phase}");
            e.state(ed, host, &label)?;
            e.frame(ed, &label, "scene_view")?;
            let bend = if sign == "CCW" { "↺ CCW" } else { "↻ CW" };
            let boxes = mirror_labels(ed, e, &format!("{label}-badges"), [&format!("⇄ σ=−1 · {badge}"), bend])?;
            ensure(label_under(&ed.tree(), "Lbl_IkMirrorHint_1::lbl", sign), "effective Inspector bend missing")?;
            reveal(ed, "Lbl_IkMirrorHint_1::lbl")?;
            e.frame(ed, &format!("{label}-inspector"), "InspectorBody")?;
            let g = geometry(ed, host)?;
            if phase == "undo" {
                ensure(original_scene.as_ref() == Some(&(boxes, g.vertices.iter().map(|v| v.map(f32::to_bits)).collect::<Vec<_>>())),
                    "mirror Undo did not restore Scene badge positions and evaluated mesh")?;
            } else if phase == "before" {
                original_scene = Some((boxes, g.vertices.iter().map(|v| v.map(f32::to_bits)).collect()));
            }
            e.write(&format!("{label}-geometry"), serde_json::to_value(&g)?)?;
            ensure(g.joints[1].position.into_iter().zip(mid).all(|(a, b)| near(a, b)), format!("{label} produced wrong elbow position"))?;
        }
    }
    Ok(())
}

pub(super) fn repair(ed: &mut Verification, e: &Evidence) -> VerifyResult {
    for (label, fault, id, expected_warnings) in [("overlap", IkFault2D::OverlappingJointChain, "Btn_IkDisableOverlapChain_2", 2),
        ("zero-offset", IkFault2D::ZeroLengthBone, "Btn_IkResetZeroOffset_1", 1),
        ("degenerate", IkFault2D::DegenerateTransform, "Btn_IkFixDegenerateTransform", 1)] {
        let host = open(ed, "K1_ReachCcw")?;
        ed.state.console_logs.clear();
        expand_ik(ed)?;
        match fault {
            IkFault2D::OverlappingJointChain => {
                let mut chain = ik(ed, host).solvers[0].clone();
                chain.id = 2;
                ed.app.world.get_mut::<SpriteIk2D>(host).unwrap().solvers.push(chain);
                ed.state.ik2d_expanded_chain = Some((host, 2));
            }
            IkFault2D::ZeroLengthBone => ed.app.world.get_mut::<SpriteIk2D>(host).unwrap().solvers[0].effector = IkEffector2D::LocalOffset { offset: [0.0, 0.0] },
            _ => ed.app.world.get_mut::<LocalTransform>(host).unwrap().scale[0] = 0.0,
        }
        let original = ik(ed, host).clone();
        let transform_before = transform(ed, host);
        let undo = history(ed).0;
        for _ in 0..4 { ed.app.tick_edit_only(); ed.tree(); }
        e.state(ed, host, &format!("{label}-before"))?;
        reveal(ed, id)?;
        e.frame(ed, &format!("{label}-before"), "InspectorBody")?;
        ensure(faults(ed, host, fault) == expected_warnings && console(ed, fault) == expected_warnings, format!("{label} wrong per-joint diagnostic/Console count"))?;
        e.click(ed, id)?;
        ed.app.tick_edit_only();
        e.state(ed, host, &format!("{label}-after"))?;
        ensure(faults(ed, host, fault) == 0 && history(ed).0 == undo + 1, format!("{label} repair did not resolve fault in one transaction"))?;
        e.undo(ed)?;
        ed.app.tick_edit_only();
        e.state(ed, host, &format!("{label}-undo"))?;
        ensure(ik(ed, host).solvers == original.solvers && same_transform(transform(ed, host), transform_before) && history(ed).0 == undo
            && faults(ed, host, fault) == expected_warnings && console(ed, fault) == expected_warnings, format!("{label} Undo or warning deduplication failed"))?;
    }
    Ok(())
}
