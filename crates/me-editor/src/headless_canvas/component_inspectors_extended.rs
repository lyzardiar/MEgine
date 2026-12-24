//! Offscreen verification for extended Inspector components and 1.5x HiDPI rendering.
use super::{Verification, auto_layout::node, find_named_rect};
use crate::state::{FocusPanel, FocusedInput};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect};
use std::path::Path;

#[test]
#[ignore = "offscreen extended component Inspector & HiDPI screenshots require a GPU"]
fn component_inspectors_extended_offscreen() {
    std::thread::Builder::new()
        .name("component-inspectors-extended".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(verify_extended_and_hidpi)
        .unwrap()
        .join()
        .unwrap();
}

pub(super) fn inspector_width(editor: &mut Verification, width: f32) {
    let tabs = |id| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
    let span = editor.dimensions[0] as f32 / editor.state.ui_scale_factor.max(0.5)
        - crate::dock_host::DOCK_SPLIT_PX;
    editor.state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal,
        ratio: (span - width) / span,
        first: tabs("scene_view"),
        second: tabs("inspector"),
    };
}

fn crop_panel(image: &image::RgbaImage, rect: UiRect, scale: f32, out: &Path) {
    let x = (rect.x * scale).round().max(0.0) as u32;
    let w = (rect.width * scale).round().max(1.0) as u32;
    let x = x.min(image.width().saturating_sub(1));
    let w = w.min(image.width() - x).max(1);
    image::imageops::crop_imm(image, x, 0, w, image.height())
        .to_image()
        .save(out)
        .unwrap();
}

fn verify_extended_and_hidpi() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = std::env::var_os("ME_INSPECTOR_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("tmp/docs-artifacts/hub_32826711/unity-parity/extended"));
    std::fs::create_dir_all(&output).unwrap();

    let mut editor = Verification::new(&root).unwrap();
    let pose = me_ecs::LocalTransform::IDENTITY;
    let cases: [(&str, me_ecs::Entity, &[&str]); 20] = {
        let world = &mut editor.app.world;
        [
            (
                "DirLight",
                world.spawn((pose, me_render::DirectionalLight::default())).id(),
                &["Fold_DirLight", "Slider_DirLightIntensity"],
            ),
            (
                "Skinned3D",
                world.spawn((pose, me_render::SkinnedMesh3D::default())).id(),
                &["Fold_SkinnedMesh3D", "Slot_Skin3dModel"],
            ),
            (
                "LODGroup",
                world.spawn((pose, me_render::LodGroup::default())).id(),
                &["LodGroup_Header", "LodGroup_AddLevel"],
            ),
            (
                "CamStack2D",
                world.spawn((pose, me_render::Camera3D::default(), me_render::CameraStack2D::default())).id(),
                &["CameraStack2D_Section", "CameraStack2D_Enabled"],
            ),
            (
                "VirtualCam2D",
                world.spawn((pose, me_render::VirtualCamera2D::default())).id(),
                &["Virtual2D_Fold", "Virtual2D_CameraEnabled"],
            ),
            (
                "CamFollow2D",
                world.spawn((pose, me_render::Camera3D::default(), me_render::CameraFollow2D::default())).id(),
                &["Fold_CameraFollow2D", "CamFollow2DTargetPickBtn"],
            ),
            (
                "Light2D",
                world.spawn((pose, me_render::Light2D::default(), me_render::ShadowCaster2D::default())).id(),
                &["Fold_Light2D", "Fold_ShadowCaster2D"],
            ),
            (
                "SortingMask2D",
                world.spawn((pose, me_render::SortingGroup::default(), me_render::SpriteMask2D::default())).id(),
                &["Fold_SortingGroup", "Fold_SpriteMask2D"],
            ),
            (
                "SpriteShape2D",
                world.spawn((pose, me_render::SpriteShape2D::default())).id(),
                &["Fold_SpriteShape2D", "Btn_SpriteShapeEditSpline"],
            ),
            (
                "SpriteSkinIK2D",
                world
                    .spawn((
                        pose,
                        me_render::SpriteSkin2D::default(),
                        me_render::SharedSpriteSkeleton2D {
                            library_guid: me_base::AssetGuid::default(),
                            library_path: String::new(),
                        },
                        me_render::SpriteIk2D::default(),
                    ))
                    .id(),
                &["Fold_SpriteSkin2D", "Fold_SkinSwapRoot", "Fold_SpriteIk2D"],
            ),
            (
                "Anim2D",
                world.spawn((pose, me_scene::animation_2d::AnimationPlayer2D::default())).id(),
                &["Fold_AnimPlayer2D", "Seg_Anim2dDriver"],
            ),
            (
                "Particles2D",
                world.spawn((pose, me_vfx::ParticleSystem2D::default())).id(),
                &["Particle2DFoldComponent", "Particle2DFoldMain"],
            ),
            (
                "TrailLine2D",
                world.spawn((pose, me_render::TrailRenderer2D::default(), me_render::LineRenderer2D::default())).id(),
                &["Fold_Trail2D", "Line2DFold"],
            ),
            (
                "Tilemap2D",
                world.spawn((pose, me_ecs::tilemap::Grid2D::default(), me_ecs::tilemap::Tilemap::default())).id(),
                &["Fold_Grid2D", "Fold_Tilemap"],
            ),
            (
                "Nav3D",
                world
                    .spawn((
                        pose,
                        me_scene::NavMeshSurface3D::default(),
                        me_scene::NavAgent3D::default(),
                        me_scene::NavMeshLink3D::default(),
                    ))
                    .id(),
                &["Fold_NavSurface3D", "Fold_NavAgent3D", "Fold_NavLink3D"],
            ),
            (
                "UiVirtualNav",
                world
                    .spawn((
                        pose,
                        me_scene::RectTransform::default(),
                        me_scene::UiVirtualList::default(),
                        me_scene::UiNavigation::default(),
                    ))
                    .id(),
                &["Fold_UiVirtualList", "Fold_UiNavigation"],
            ),
            (
                "UiEventDrag",
                world
                    .spawn((
                        pose,
                        me_scene::RectTransform::default(),
                        me_scene::UiEventTrigger::default(),
                        me_scene::UiDragSource::default(),
                        me_scene::UiDropZone::default(),
                    ))
                    .id(),
                &["Fold_EventTrigger", "Fold_UiDragSource", "Fold_UiDropZone"],
            ),
            (
                "Joints3D",
                world.spawn((pose, me_physics::FixedJoint3D::default(), me_physics::HingeJoint3D::default())).id(),
                &["Fold_FixedJoint3D", "Fold_HingeJoint3D"],
            ),
            (
                "Effectors2D_A",
                world
                    .spawn((
                        pose,
                        me_physics::BuoyancyEffector2D::default(),
                        me_physics::AreaDirectionalForce2D::default(),
                        me_physics::ConstantForce2D::default(),
                    ))
                    .id(),
                &["P2FoldBuoyancyEffector", "P2FoldAreaForce", "P2FoldConstantForce"],
            ),
            (
                "Effectors2D_B",
                world
                    .spawn((
                        pose,
                        me_physics::OneWayPlatform2D::default(),
                        me_physics::SurfaceEffector2D::default(),
                        me_physics::CompositeCollider2D::default(),
                    ))
                    .id(),
                &["P2FoldOneWay", "P2FoldSurfaceEffector", "P2FoldComposite"],
            ),
        ]
    };

    for (name, entity, _) in cases {
        editor.app.world.entity_mut(entity).insert(me_scene::SceneName(name.into()));
    }
    editor.state.show_activity_bar = false;
    editor.state.show_material_preview = false;
    editor.state.dock.maximized = None;
    editor.state.focus_panel = FocusPanel::Inspector;

    let mut width_checks = 0usize;
    let mut panel_captures = 0usize;
    for width in [200.0_f32, 320.0, 440.0] {
        inspector_width(&mut editor, width);
        for (name, entity, required) in cases {
            editor.state.selected = Some(entity);
            editor.state.insp_scroll = 0.0;
            let tree = editor.tree();
            let outer = find_named_rect(&tree, "InspectorOuter")
                .unwrap_or_else(|| panic!("{name}@{width}: missing InspectorOuter"));
            let body = find_named_rect(&tree, "InspectorBody")
                .unwrap_or_else(|| panic!("{name}@{width}: missing InspectorBody"));
            assert!(
                (body.width - width).abs() <= 1.0,
                "{name}@{width}: InspectorBody width mismatch {body:?}"
            );
            for &id in required {
                let r = find_named_rect(&tree, id)
                    .unwrap_or_else(|| panic!("{name}@{width}: missing {id}"));
                assert!(
                    r.width > 0.0
                        && r.height > 0.0
                        && r.x >= outer.x - 0.5
                        && r.x + r.width <= outer.x + outer.width + 0.5,
                    "{name}@{width} {id}: out of horizontal bounds {r:?} vs {outer:?}"
                );
            }
            let header_switches: &[(&str, &str)] = match name {
                "Anim2D" => &[("Fold_AnimPlayer2D", "Chk_Anim2dEnabled")],
                "SpriteSkinIK2D" => &[("Fold_SpriteSkin2D", "Chk_Skin2dEnabled"), ("Fold_SpriteIk2D", "Chk_Ik2dEnabled")],
                "VirtualCam2D" => &[("Virtual2D_Fold", "Virtual2D_CameraEnabled")],
                "Effectors2D_B" => &[("P2FoldComposite", "P2CompositeEnabled")],
                _ => &[],
            };
            for &(header, switch) in header_switches {
                let [h, s] = [header, switch].map(|id| node(&tree, id).computed_rect);
                assert!(s.height >= 14.0 && s.y >= h.y && s.y + s.height <= h.y + h.height && (h.x..=h.x + 32.0).contains(&s.x), "{name}@{width} {switch}: {h:?} {s:?}");
            }
            if name == "UiVirtualNav" {
                for i in [0, 1, 6, 7, 8] {
                    let id = crate::inspector_virtual_list_actions::FIELDS[i].0;
                    let field = node(&tree, id).computed_rect;
                    let value = node(&tree, &format!("{id}::value")).computed_rect;
                    assert!(field.width >= 76.0 && value.width >= 64.0 && field.x + field.width <= body.x + body.width + 0.5, "{id}@{width}: {field:?} {value:?}");
                }
            }
            if name == "SpriteShape2D" {
                let edit = node(&tree, "Btn_SpriteShapeEditSpline").computed_rect;
                let (left, right) = if width == 200.0 { (8.0, 8.0) } else { (18.0, 12.0) };
                assert!((edit.x - body.x - left).abs() <= 1.0 && (body.width - edit.width - left - right).abs() <= 1.0, "{name}@{width}: {edit:?} {body:?}");
                for id in ["Input_ShapePtPosY", "Input_ShapeDetailTol", "Btn_ShapeDeletePoint", "Btn_ShapeOrderUp"] {
                    let field = node(&tree, id).computed_rect;
                    assert!(field.width >= 18.0 && field.x >= edit.x - 0.5 && field.x + field.width <= edit.x + edit.width + 0.5, "{id}@{width}: {field:?}");
                }
            }
            if name == "Light2D" {
                for prefix in ["Light2d", "Shadow2d"] {
                    if width == 200.0 {
                        assert!(node(&tree, &format!("Drop_{prefix}Layers")).computed_rect.width >= 120.0);
                        continue;
                    }
                    for (i, (layer, rank)) in me_render::SORTING_LAYERS_2D.iter().enumerate() {
                        let id = format!("Chk_{prefix}Layer_Inline_{i}");
                        let label = node(&tree, &format!("{id}::lbl"));
                        let number = node(&tree, &format!("{id}::rank"));
                        let lead = node(&tree, &format!("{id}::lead"));
                        if matches!(lead.kind, me_ui::WidgetKind::Icon { glyph: me_ui::icons::lucide::CHECK, .. }) {
                            assert_eq!(lead.style.text_color, crate::theme_ext::pk::PINK);
                            assert_eq!(label.style.text_color, crate::theme_ext::pk::HI);
                            assert_eq!(number.style.text_color, crate::theme_ext::pk::TEXT);
                        }
                        let (text, order) = (label.computed_rect, number.computed_rect);
                        assert!(text.width >= crate::kit::measure(layer, 12.0, me_ui::FontKind::Sans) && text.x + text.width <= order.x, "{id}@{width}: {text:?} {order:?}");
                        assert!(order.width >= crate::kit::measure(&format!("{rank:+}"), 10.5, me_ui::FontKind::Mono) && order.x + order.width <= body.x + body.width + 0.5, "{id}@{width}: {order:?}");
                    }
                }
            }
            width_checks += 1;
            let panel_path = output.join(format!("{name}-{width}.png"));
            let frame = editor.capture_tree(&tree, None, &panel_path).unwrap();
            crop_panel(&frame, outer, tree.scale_factor, &panel_path);
            panel_captures += 1;
        }
    }

    // High-DPI 1.5x offscreen GPU verification.
    let mut hidpi = Verification::with_dimensions(&root, [2400, 1350]).unwrap();
    hidpi.state.ui_scale_factor = 1.5;
    hidpi.state.show_activity_bar = false;
    hidpi.state.dock.maximized = None;
    hidpi.state.focus_panel = FocusPanel::Inspector;

    let hero = hidpi.entity("HeroSphere");
    hidpi.state.selected = Some(hero);
    hidpi.state.insp_scroll = 0.0;
    let mesh_tree = hidpi.tree();
    assert_eq!(mesh_tree.scale_factor, 1.5, "expected HiDPI tree scale_factor == 1.5");
    let mesh_outer = find_named_rect(&mesh_tree, "InspectorOuter")
        .expect("HiDPI Mesh: missing InspectorOuter");
    assert!(
        mesh_outer.x + mesh_outer.width <= 1600.5,
        "HiDPI Mesh: InspectorOuter exceeds logical width: {mesh_outer:?}"
    );
    let paint = hidpi.compositor.collect_ui_paint(&mesh_tree);
    assert!(!paint.sdf_rects.is_empty(), "HiDPI Mesh: expected painted SDF rects");
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for rect in &paint.sdf_rects {
        let [x, y, w, h] = rect.bounds;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    assert!(
        min_x <= 0.5 && min_y <= 0.5 && max_x >= 2399.5 && max_y >= 1349.5,
        "HiDPI SDF rects did not cover physical [0..2400, 0..1350]: ({min_x}, {min_y})..({max_x}, {max_y})"
    );
    let hidpi_mesh_path = output.join("HiDPI-150pct-Mesh-2400x1350.png");
    let mesh_img = hidpi.capture_tree(&mesh_tree, None, &hidpi_mesh_path).unwrap();
    assert_eq!(mesh_img.dimensions(), (2400, 1350));
    let sample = mesh_img.get_pixel(0, 0);
    assert!(
        mesh_img.pixels().step_by(97).any(|p| p != sample),
        "HiDPI Mesh PNG pixels are unexpectedly uniform"
    );

    let spot_entity = hidpi
        .app
        .world
        .spawn((
            pose,
            me_scene::SceneName("高DPI聚光灯测试".into()),
            me_render::SpotLight::default(),
            me_render::DirectionalLight::default(),
        ))
        .id();
    hidpi.state.selected = Some(spot_entity);
    hidpi.state.insp_scroll = 0.0;
    hidpi.state.focused_input = FocusedInput::InspectorName;
    hidpi.state.insp_name_draft = "聚光灯".into();
    hidpi.state.ime_preedit = "测试".into();
    let ime_tree = hidpi.tree();
    assert_eq!(ime_tree.scale_factor, 1.5, "expected HiDPI IME tree scale_factor == 1.5");
    let ime_outer = find_named_rect(&ime_tree, "InspectorOuter")
        .expect("HiDPI IME: missing InspectorOuter");
    let hidpi_ime_path = output.join("HiDPI-150pct-IME-SpotLight-2400x1350.png");
    let hidpi_ime_panel_path = output.join("HiDPI-150pct-IME-SpotLight-panel.png");
    let ime_img = hidpi.capture_tree(&ime_tree, None, &hidpi_ime_path).unwrap();
    assert_eq!(ime_img.dimensions(), (2400, 1350));
    crop_panel(&ime_img, ime_outer, 1.5, &hidpi_ime_panel_path);

    println!(
        "Extended Inspector: {} cases, {} width checks passed, {} panel PNGs saved; HiDPI: {}, {}, {}",
        cases.len(),
        width_checks,
        panel_captures,
        hidpi_mesh_path.display(),
        hidpi_ime_path.display(),
        hidpi_ime_panel_path.display(),
    );
}
