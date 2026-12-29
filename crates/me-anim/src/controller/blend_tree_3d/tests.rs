use super::*;
use crate::{AnimatorParamValue, controller::{BlendTreeChild1D, BlendTreeDirection2D}};

fn parameter(name: &str, value: f32) -> AnimatorParam {
    AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(value) }
}

fn linear(rows: &[(f32, &str)]) -> BlendTree3D {
    BlendTree3D::Linear(BlendTree1D {
        parameter: "Speed".into(),
        children: rows.iter().map(|&(threshold, clip)| BlendTreeChild1D { threshold, clip: clip.into() }).collect(),
    })
}

fn directional(rows: &[(f32, f32, &str)], center: Option<&str>) -> BlendTree3D {
    BlendTree3D::Directional(BlendTree2DDirectional {
        parameter_x: "X".into(), parameter_y: "Y".into(),
        directions: rows.iter().map(|&(x, y, clip)| BlendTreeDirection2D { x, y, clip: clip.into() }).collect(),
        center: center.map(str::to_owned),
    })
}

#[test]
fn linear_samples_follow_sorted_rows_and_clamp() {
    let mut tree = linear(&[(f32::MAX, "Run"), (-f32::MAX, "Walk")]);
    let parameters = [parameter("Speed", 0.0)];
    assert!(tree.validate(&parameters).is_err());
    assert_eq!(tree.samples(&parameters), None);
    assert_eq!(tree.canonicalize(&parameters).unwrap(), [1, 0]);
    assert_eq!(tree.clips().collect::<Vec<_>>(), ["Walk", "Run"]);
    assert_eq!(tree.samples(&parameters), Some([("Walk", 0.5), ("Run", 0.5), ("", 0.0)]));
    assert_eq!(tree.samples(&[parameter("Speed", f32::MAX)]), Some([("Run", 1.0), ("", 0.0), ("", 0.0)]));
    let normal = linear(&[(0.0, "Idle"), (2.0, "Walk")]);
    assert_eq!(normal.samples(&[parameter("Speed", -1.0)]), Some([("Idle", 1.0), ("", 0.0), ("", 0.0)]));
    assert_eq!(normal.samples(&[parameter("Speed", 3.0)]), Some([("Walk", 1.0), ("", 0.0), ("", 0.0)]));
}

#[test]
fn directional_samples_keep_center_and_storage_order_across_seam() {
    let mut tree = directional(&[(0.0, 1.0, "North"), (0.0, -1.0, "South"), (1.0, -0.0, "East")], Some("Idle"));
    let parameters = [parameter("X", 0.25), parameter("Y", -0.25)];
    assert_eq!(tree.samples(&parameters), None);
    assert_eq!(tree.canonicalize(&parameters).unwrap(), [2, 0, 1]);
    assert_eq!(tree.validate(&parameters), Ok(()));
    assert_eq!(tree.clips().collect::<Vec<_>>(), ["Idle", "East", "North", "South"]);
    let samples = tree.samples(&parameters).unwrap();
    assert_eq!(samples.map(|(clip, _)| clip), ["Idle", "East", "South"]);
    let radius = 0.25_f32.hypot(0.25);
    assert!((samples[0].1 - (1.0 - radius)).abs() < f32::EPSILON);
    assert_eq!(samples[1].1, samples[2].1);
    assert!((samples[1].1 - radius * 0.5).abs() < f32::EPSILON);
    assert_eq!(tree.samples(&[parameter("X", 2.0), parameter("Y", 0.0)]), Some([("East", 1.0), ("", 0.0), ("", 0.0)]));
    assert_eq!(tree.samples(&[parameter("X", 0.0), parameter("Y", -0.0)]), Some([("Idle", 1.0), ("", 0.0), ("", 0.0)]));
    let no_center = directional(&[(1.0, 0.0, "East"), (0.0, 1.0, "North")], None);
    assert_eq!(no_center.samples(&[parameter("X", 0.0), parameter("Y", -0.0)]), Some([("East", 1.0), ("", 0.0), ("", 0.0)]));
}

#[test]
fn invalid_trees_and_parameters_return_no_samples() {
    let speed = [parameter("Speed", 0.0)];
    for mut tree in [
        linear(&[]), linear(&[(0.0, "Walk")]), linear(&[(0.0, "Walk"), (1.0, "")]),
        linear(&[(0.0, "Walk"), (f32::INFINITY, "Run")]), linear(&[(-0.0, "Walk"), (0.0, "Run")]),
    ] {
        let before = tree.clone();
        assert_eq!(tree.samples(&speed), None);
        assert!(tree.canonicalize(&speed).is_err());
        assert_eq!(tree, before);
    }
    let axes = [parameter("X", 1.0), parameter("Y", 0.0)];
    for tree in [
        directional(&[], None), directional(&[(1.0, 0.0, "East")], None),
        directional(&[(1.0, 0.0, "East"), (2.0, 0.0, "Run")], None),
        directional(&[(1.0, 0.0, "East"), (0.0, 0.0, "Idle")], None),
        directional(&[(1.0, 0.0, "East"), (0.0, f32::NAN, "North")], None),
        directional(&[(1.0, 0.0, "East"), (0.0, 1.0, "")], None),
        directional(&[(1.0, 0.0, "East"), (0.0, 1.0, "North")], Some("")),
    ] {
        assert!(tree.validate(&axes).is_err());
        assert_eq!(tree.samples(&axes), None);
    }
    let tree = linear(&[(0.0, "Walk"), (1.0, "Run")]);
    assert_eq!(tree.samples(&[]), None);
    assert_eq!(tree.samples(&[speed[0].clone(), speed[0].clone()]), None);
    assert_eq!(tree.samples(&[parameter("Speed", f32::NAN)]), None);
    let wrong_type = AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Bool(false) };
    assert_eq!(tree.samples(&[wrong_type]), None);
}

#[test]
fn blend_trees_round_trip_as_rkyv_and_ron() {
    for tree in [
        linear(&[(0.0, "Walk"), (1.0, "Run")]),
        directional(&[(1.0, 0.0, "East"), (0.0, 1.0, "North")], Some("Idle")),
        directional(&[(1.0, 0.0, "East"), (0.0, 1.0, "North")], None),
    ] {
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&tree).unwrap();
        assert_eq!(rkyv::from_bytes::<BlendTree3D, rkyv::rancor::Error>(&bytes).unwrap(), tree);
        #[cfg(feature = "ron-format")]
        assert_eq!(ron::from_str::<BlendTree3D>(&ron::to_string(&tree).unwrap()).unwrap(), tree);
    }
}
