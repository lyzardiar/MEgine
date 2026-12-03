use super::{Replay, SCENE, Value, VerifyResult, json, open};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::tilemap::{CellCoord, Grid2D};
use winit::event::ElementState::{Pressed, Released};

pub(super) fn a1(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    open(replay, SCENE)?;
    let grid = replay.ui.entity("IsoGrid");
    let grid = replay.ui.app.world.get::<Grid2D>(grid).unwrap();
    let transforms = [Mat4::IDENTITY, Mat4::from_scale_rotation_translation(
        Vec3::new(1.5, 2., 1.), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(4., -3., 0.))];
    let geometries = transforms.map(|transform| grid.geometry(transform).unwrap());
    let mut rows = Vec::new();
    for ([x, y], [cx, cy], chunk, index) in [
        ([0., 0.5], [0, 0], [0, 0], 0), ([-1., 0.], [-1, 0], [-1, 0], 15),
        ([1., 0.], [0, -1], [0, -1], 240), ([0., -0.5], [-1, -1], [-1, -1], 255),
        ([-16., -8.5], [-17, -1], [-2, -1], 255), ([17., 8.], [16, -1], [1, -1], 240),
        ([0.5, 0.25], [0, 0], [0, 0], 0), ([-0.5, 0.25], [0, 0], [0, 0], 0),
        ([0.5, 0.75], [1, 0], [0, 0], 1), ([-0.5, 0.75], [0, 1], [0, 0], 16),
        ([0., 0.], [0, 0], [0, 0], 0), ([-16., -8.], [-16, 0], [-1, 0], 0),
        ([16., 8.], [16, 0], [1, 0], 0),
    ] {
        let point = Vec3::new(x, y, 0.).as_dvec3();
        let observed = std::array::from_fn::<_, 2, _>(|i| {
            let world = transforms[i].as_dmat4().transform_point3(point);
            let cell = geometries[i].world_to_cell_f64(world).expect("A1 ground pick");
            let (key, slot) = cell.split().unwrap();
            assert_eq!((cell, key, slot), (CellCoord::new(cx, cy), chunk, index), "A1 at {point:?}, transform {i}");
            ([cell.x, cell.y], key, slot)
        });
        let [(cell, chunk, index), (world_cell, world_chunk, world_index)] = observed;
        rows.push(json!({"point": [x, y], "cell": cell, "chunk": chunk, "index": index,
            "world_point": [4. - 2. * y, -3. + 1.5 * x], "world_cell": world_cell, "world_chunk": world_chunk, "world_index": world_index}));
    }
    report["a1"] = json!(rows);
    Ok(())
}

pub(super) fn scene(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    let mut scene = Replay::new(replay.root(), &replay.output.join("scene-1024x720"), [1024, 720], Some(&replay.ui.gpu))?;
    let replay = &mut scene;
    open(replay, SCENE)?;
    replay.select_entity("Base");
    replay.palette();
    replay.tool("Pick");
    replay.ui.state.show_grid = false;
    let edge = Vec3::new(0.5, 0.25, 0.);
    replay.ui.state.cam_target = edge;
    // Put the edge at the viewport center with an orthographic half-height of 2.
    replay.ui.state.cam_distance = 2. / 0.45;
    replay.move_to([0., 0.]);
    let baseline = replay.capture("shared-edge-baseline")?;
    let point = super::super::center(replay.scene_slot());
    replay.move_to(point);
    assert_eq!(replay.hover_cell(), Some(CellCoord::new(0, 0)), "shared edge Scene hover");
    let image = replay.capture("shared-edge")?;
    let corners = [[0., 0.], [1., 0.5], [0., 1.], [-1., 0.5]].map(|[x, y]| replay.project(Vec3::new(x, y, 0.)));
    replay.assert_outline(&image, &corners);
    assert!(corners.into_iter().all(|corner| changed_near(&baseline, &image, corner)), "all four hover corners must be drawn");
    let neighbor = replay.project(Vec3::new(1., -0.5, 0.));
    assert!(!changed_near(&baseline, &image, neighbor), "adjacent ground cell also got an outline");
    report["scene"]["shared_edge_cell"] = json!([0, 0]);

    // C1-06 displays the amber foreground above the red tile's ground footprint.
    let point = replay.project(Vec3::new(-0.5, 2., 0.));
    replay.move_to(point);
    assert_eq!(replay.hover_cell(), Some(CellCoord::new(1, 2)), "foreground facade must not intercept ground pick");
    replay.pointer(point, Pressed);
    replay.pointer(point, Released);
    replay.assert_selected_asset(&replay.root().join(super::RED));
    report["scene"]["tall_ground_cell"] = json!([1, 2]);

    replay.move_to([0., 0.]);
    let slot = replay.scene_slot();
    let mut rows = Vec::new();
    for (spacing, visible) in [(7.75, false), (8.25, true)] {
        // For the fixture's (1, ±0.5) projected lattice vectors, perpendicular spacing is 1/sqrt(1.25) world units.
        replay.ui.state.cam_target = Vec3::ZERO;
        replay.ui.state.cam_distance = slot.height / (0.9 * 1.25_f32.sqrt() * spacing);
        let fine = replay.project(Vec3::new(4.25, -1.125, 0.));
        let chunk = replay.project(Vec3::new(3., -1.5, 0.));
        replay.ui.state.show_grid = false;
        let off = replay.capture(&format!("lod-{spacing}-off"))?;
        replay.ui.state.show_grid = true;
        let on = replay.capture(&format!("lod-{spacing}-on"))?;
        let fine_drawn = changed_near(&off, &on, fine);
        // Count changed pixels around the origin seam separately, where dash gaps are legal.
        let seam_drawn = (-3..=3).any(|offset| changed_near(&off, &on, [chunk[0] + offset as f32 * 2., chunk[1] + offset as f32]));
        assert_eq!(fine_drawn, visible, "fine grid at {spacing} logical px");
        assert!(seam_drawn, "chunk boundary missing at {spacing} logical px");
        rows.push(json!({"spacing_px": spacing, "fine_grid": fine_drawn, "chunk_boundary": seam_drawn}));
    }
    report["scene"]["lod"] = json!(rows);
    Ok(())
}

fn changed_near(before: &image::RgbaImage, after: &image::RgbaImage, point: [f32; 2]) -> bool {
    let [x, y] = point.map(|v| v.round() as i32);
    (-2..=2).any(|dy| (-2..=2).any(|dx| {
        let [x, y] = [(x + dx) as u32, (y + dy) as u32];
        x < after.width() && y < after.height() && before.get_pixel(x, y) != after.get_pixel(x, y)
    }))
}
