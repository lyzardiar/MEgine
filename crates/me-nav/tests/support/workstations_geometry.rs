use me_base::{Quat, Vec3};
use super::NavTriangle3D;

fn quad(out: &mut Vec<NavTriangle3D>, [a, b, c, d]: [[f32; 3]; 4]) {
    out.extend([[a, b, c], [a, c, d]]);
}

fn floor(out: &mut Vec<NavTriangle3D>, x: [f32; 2], z: [f32; 2]) {
    quad(out, [[x[0], 0.0, z[0]], [x[0], 0.0, z[1]], [x[1], 0.0, z[1]], [x[1], 0.0, z[0]]]);
}

fn prism(out: &mut Vec<NavTriangle3D>, points: [[f32; 3]; 8]) {
    for face in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2]] {
        quad(out, face.map(|i| points[i]));
    }
}

fn corners(min: [f32; 3], max: [f32; 3]) -> [[f32; 3]; 8] {
    let [x, y, z] = min;
    let [u, v, w] = max;
    [[x, y, z], [x, y, w], [u, y, w], [u, y, z], [x, v, z], [x, v, w], [u, v, w], [u, v, z]]
}

fn cube(out: &mut Vec<NavTriangle3D>, min: [f32; 3], max: [f32; 3]) {
    prism(out, corners(min, max));
}

fn ramp(out: &mut Vec<NavTriangle3D>, center: [f32; 3], degrees: f32, depth: f32) {
    let q = Quat::from_rotation_x(degrees.to_radians());
    prism(out, corners([-2.2, -0.2, -depth / 2.0], [2.2, 0.2, depth / 2.0])
        .map(|p| (Vec3::from_array(center) + q * Vec3::from_array(p)).to_array()));
}

pub(crate) fn geometry(plug: bool) -> Vec<NavTriangle3D> {
    let mut out = Vec::new();
    for x in [[-50.0, -30.0], [-30.0, -10.0], [-10.0, 10.0]] {
        floor(&mut out, x, [-10.0, 10.0]);
    }
    floor(&mut out, [13.0, 19.0], [-3.0, 3.0]);
    cube(&mut out, [-1.0, -1.0, -1.0], [1.0, 0.0, 1.0]);
    cube(&mut out, [-0.5, 0.0, -3.0], [0.5, 2.5, 3.0]);
    for z in [[-10.0, -4.35], [-3.65, 3.10], [4.90, 10.0]] {
        cube(&mut out, [-18.4, 0.0, z[0]], [-17.6, 2.5, z[1]]);
    }
    if plug { cube(&mut out, [-18.4, 0.0, 3.10], [-17.6, 2.5, 4.90]); }
    cube(&mut out, [-50.0, -1.0, -5.0], [-41.2, 2.0, -1.0]);
    cube(&mut out, [-41.2, 1.2, -5.0], [-38.8, 2.0, -1.0]);
    cube(&mut out, [-38.8, -1.0, -5.0], [-30.0, 2.0, -1.0]);
    cube(&mut out, [-30.4, 0.0, -10.0], [-29.6, 2.5, -5.0]);
    ramp(&mut out, [-45.8, 0.7267949, 0.8052559], 30.0, 4.4);
    ramp(&mut out, [-34.2, 0.774167, -0.5232051], 60.0, 2.6);
    out
}
