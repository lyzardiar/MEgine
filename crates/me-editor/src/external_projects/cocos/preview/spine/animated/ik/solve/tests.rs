use super::*;
use serde_json::json;

fn rig_bones(upper: Value, lower: Value, goal: Vec2) -> (Rig, Vec<Value>) {
    let mut data = json!({
        "bones":[
            {"name":"root","rotation":21,"scaleX":-2,"scaleY":0.5,"shearY":12},
            upper, lower,
            {"name":"goal","parent":"root","x":goal.x,"y":goal.y}
        ],
        "ik":[{"name":"aim","bones":["upper","lower"],"target":"goal","stretch":true}]
    });
    let rig = Rig::extract(&mut data).unwrap().unwrap();
    (rig, data["bones"].as_array().unwrap().clone())
}

fn tip(bones: &[Value]) -> Vec2 {
    let transform = local(&bones[1]) * local(&bones[2]);
    transform
        .transform_point3((Vec2::X * number(&bones[2], "length", 0.)).extend(0.))
        .truncate()
}

#[test]
fn spine_ik_coincident_pivots_aim_upper_and_align_child() {
    let (mut rig, mut bones) = rig_bones(
        json!({"name":"upper","parent":"root","length":4,"shearX":10}),
        json!({"name":"lower","parent":"upper","length":7,"rotation":147.8}),
        Vec2::new(0., 8.),
    );
    let chain = &mut rig.chains[0];
    chain.mix = 0.5;
    chain.uniform = true;
    chain.compress = true;
    for (distance, scale) in [(8., 1.5), (2., 1.)] {
        rig.reset(&mut bones);
        bones[3]["y"] = json!(distance);
        rig.solve(&mut bones).unwrap();
        assert!((number(&bones[1], "rotation", 0.) - 40.).abs() < 0.001);
        assert!((number(&bones[1], "scaleX", 1.) - scale).abs() < 0.001);
        assert_eq!(number(&bones[1], "scaleY", 1.), 1.);
        assert_eq!(number(&bones[1], "shearX", 0.), 10.);
        assert_eq!(number(&bones[2], "rotation", 1.), 0.);
    }
}

#[test]
fn spine_ik_non_uniform_hits_goal_for_both_bends_and_restores_offset() {
    for (sx, sy) in [(2., 1.), (1., 2.), (-1., 2.), (2., -1.), (1., 1.0002)] {
        for bend in [-1., 1.] {
            let goal = Vec2::new(3. * sx, 4. * sy);
            let (mut rig, mut bones) = rig_bones(
                json!({"name":"upper","parent":"root","scaleX":sx,"scaleY":sy}),
                json!({"name":"lower","parent":"upper","x":3,"y":-0.95,"length":4,"scaleX":-1}),
                goal,
            );
            rig.chains[0].bend = bend;
            rig.solve(&mut bones).unwrap();
            assert_eq!(number(&bones[2], "y", 1.), 0.);
            assert!(tip(&bones).distance(goal) < 0.001);
            let elbow = local(&bones[1]).x_axis.truncate().truncate();
            assert!(elbow.perp_dot(goal) * bend > 0.);
            rig.reset(&mut bones);
            bones[1]["scaleY"] = json!(sx);
            rig.solve(&mut bones).unwrap();
            assert_eq!(number(&bones[2], "y", 0.), -0.95);
        }
    }
}

#[test]
fn spine_ik_unreachable_ellipse_clamps_at_radial_extremum_without_stretch() {
    // Squared reach is 5 + 2 cos(t) - 3 cos²(t), maximal at cos(t) = 1/3.
    let (rig, mut bones) = rig_bones(
        json!({"name":"upper","parent":"root","scaleY":2}),
        json!({"name":"lower","parent":"upper","x":1,"length":1}),
        Vec2::new(0., 10.),
    );
    rig.solve(&mut bones).unwrap();
    assert_eq!(number(&bones[1], "scaleX", 1.), 1.);
    assert!(tip(&bones).distance(Vec2::Y * (16_f32 / 3.).sqrt()) < 0.001);
}
