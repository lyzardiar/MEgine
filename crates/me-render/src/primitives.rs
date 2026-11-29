//! Built-in procedural 3D meshes (`CookedVertex` + indices) for instant scene bootstrap & tests.

use me_asset::{CookedMesh, CookedVertex};

pub fn create_cube_mesh(half_extent: f32) -> CookedMesh {
    let h = half_extent;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]]),
        ([0.0, 0.0, -1.0], [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]]),
        ([1.0, 0.0, 0.0], [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]]),
        ([-1.0, 0.0, 0.0], [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]]),
        ([0.0, 1.0, 0.0], [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]]),
        ([0.0, -1.0, 0.0], [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]]),
    ];
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, corners) in faces {
        let base = vertices.len() as u32;
        for (i, pos) in corners.into_iter().enumerate() {
            vertices.push(CookedVertex {
                position: pos,
                normal: n,
                uv: uvs[i],
                tangent: [1.0, 0.0, 0.0, 1.0],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    CookedMesh {
        vertices,
        indices,
        aabb_min: [-h; 3],
        aabb_max: [h; 3],
        sphere_center: [0.0; 3],
        sphere_radius: (3.0 * h * h).sqrt(),
    }
}

pub fn create_plane_mesh(half_size: f32) -> CookedMesh {
    let h = half_size;
    let vertices = vec![
        CookedVertex { position: [-h, 0.0, h], normal: [0.0, 1.0, 0.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [h, 0.0, h], normal: [0.0, 1.0, 0.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [h, 0.0, -h], normal: [0.0, 1.0, 0.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [-h, 0.0, -h], normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
    ];
    CookedMesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        aabb_min: [-h, 0.0, -h],
        aabb_max: [h, 0.0, h],
        sphere_center: [0.0; 3],
        sphere_radius: (2.0 * h * h).sqrt(),
    }
}

pub fn create_sphere_mesh(radius: f32, rings: u32, sectors: u32) -> CookedMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let nx = phi.sin() * theta.cos();
            let ny = phi.cos();
            let nz = phi.sin() * theta.sin();
            vertices.push(CookedVertex {
                position: [nx * radius, ny * radius, nz * radius],
                normal: [nx, ny, nz],
                uv: [u, v],
                tangent: [-theta.sin(), 0.0, theta.cos(), 1.0],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    CookedMesh {
        vertices,
        indices,
        aabb_min: [-radius; 3],
        aabb_max: [radius; 3],
        sphere_center: [0.0; 3],
        sphere_radius: radius,
    }
}
