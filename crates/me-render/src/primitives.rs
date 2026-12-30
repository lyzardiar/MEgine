//! Built-in procedural 3D meshes (`CookedVertex` + indices) aligned 1:1 with Unity's 6 standard
//! primitives (`Cube=0`, `Sphere=1`, `Plane=2`, `Capsule=3`, `Cylinder=4`, `Quad=5`), plus
//! `MeshMetadata` and deduplicated wireframe edge index extraction.

use me_base::{CookedMesh, CookedVertex};
use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Read-only CPU metadata retained by `SceneRenderer` for every uploaded mesh slot.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshMetadata {
    pub mesh_id: u32,
    pub name: String,
    pub source_path: Option<String>,
    pub is_builtin: bool,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub submesh_count: u32,
    pub vertex_stride: u32,
    pub skin_vertex_stride: u32,
    #[cfg(all(feature = "anim", feature = "assets"))]
    pub skin_bounds: Option<crate::skinning_3d::SkinBounds>,
    pub vram_bytes: u64,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub sphere_center: [f32; 3],
    pub sphere_radius: f32,
}

impl MeshMetadata {
    pub fn from_cooked(
        mesh_id: u32,
        name: impl Into<String>,
        source_path: Option<String>,
        is_builtin: bool,
        mesh: &CookedMesh,
    ) -> Self {
        let stride = std::mem::size_of::<CookedVertex>() as u32;
        let vb = mesh.vertices.len() as u64 * stride as u64;
        let ib = mesh.indices.len() as u64 * 4;
        Self {
            mesh_id,
            name: name.into(),
            source_path,
            is_builtin,
            vertex_count: mesh.vertices.len() as u32,
            triangle_count: (mesh.indices.len() / 3) as u32,
            submesh_count: 1,
            vertex_stride: stride,
            skin_vertex_stride: 0,
            #[cfg(all(feature = "anim", feature = "assets"))]
            skin_bounds: None,
            vram_bytes: vb + ib,
            aabb_min: mesh.aabb_min,
            aabb_max: mesh.aabb_max,
            sphere_center: mesh.sphere_center,
            sphere_radius: mesh.sphere_radius.max(0.05),
        }
    }

    pub fn with_skin_stream(mut self) -> Self {
        if self.skin_vertex_stride == 0 {
            self.skin_vertex_stride = me_gpu::resources::SKIN_VERTEX_STRIDE as u32;
            self.vram_bytes += self.vertex_count as u64 * me_gpu::resources::SKIN_VERTEX_STRIDE;
        }
        self
    }

    pub fn local_center(&self) -> [f32; 3] {
        [
            (self.aabb_min[0] + self.aabb_max[0]) * 0.5,
            (self.aabb_min[1] + self.aabb_max[1]) * 0.5,
            (self.aabb_min[2] + self.aabb_max[2]) * 0.5,
        ]
    }

    pub fn local_size(&self) -> [f32; 3] {
        [
            (self.aabb_max[0] - self.aabb_min[0]).abs(),
            (self.aabb_max[1] - self.aabb_min[1]).abs(),
            (self.aabb_max[2] - self.aabb_min[2]).abs(),
        ]
    }
}

/// The six fixed renderer slots and the exact geometry uploaded for each.
pub fn builtin_meshes() -> [(&'static str, CookedMesh); 6] {
    [
        ("Cube", create_cube_mesh(0.5)),
        ("Sphere", create_sphere_mesh(0.5, 24, 32)),
        ("Plane", create_plane_mesh(10.0)),
        ("Capsule", create_capsule_mesh(0.5, 1.0, 12, 24)),
        ("Cylinder", create_cylinder_mesh(0.5, 2.0, 24)),
        ("Quad", create_quad_mesh(0.5)),
    ]
}

pub fn builtin_mesh_metadata(mesh_id: u32) -> Option<&'static MeshMetadata> {
    if mesh_id >= 6 { return None; }
    static META: std::sync::OnceLock<[MeshMetadata; 6]> = std::sync::OnceLock::new();
    Some(&META.get_or_init(|| {
        let mut id = 0;
        builtin_meshes().map(|(name, mesh)| {
            let metadata = MeshMetadata::from_cooked(id, name, None, true, &mesh);
            id += 1;
            metadata
        })
    })[mesh_id as usize])
}

/// Fallback local AABB for built-in mesh slots when `SceneRenderer` is not available (e.g. BVH picking).
pub fn builtin_mesh_aabb(mesh_id: u32) -> ([f32; 3], [f32; 3]) {
    match mesh_id {
        0 => ([-0.5; 3], [0.5; 3]),
        1 => ([-0.5; 3], [0.5; 3]),
        2 => ([-10.0, -0.04, -10.0], [10.0, 0.04, 10.0]),
        3 | 4 => ([-0.5, -1.0, -0.5], [0.5, 1.0, 0.5]),
        5 => ([-0.5, -0.5, -0.04], [0.5, 0.5, 0.04]),
        _ => ([-0.55; 3], [0.55; 3]),
    }
}

/// Build deduplicated undirected triangle edge pairs (`LineList` indices) for GPU wireframe passes.
pub fn extract_wireframe_indices(indices: &[u32]) -> Vec<u32> {
    let tri_count = indices.len() / 3;
    let mut seen: HashSet<u64> = HashSet::with_capacity(tri_count * 2);
    let mut out = Vec::with_capacity(tri_count * 4);
    for &[i0, i1, i2] in indices.as_chunks::<3>().0 {
        for (a, b) in [(i0, i1), (i1, i2), (i2, i0)] {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let key = ((lo as u64) << 32) | (hi as u64);
            if seen.insert(key) {
                out.push(lo);
                out.push(hi);
            }
        }
    }
    out
}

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
            vertices.push(CookedVertex { position: pos, normal: n, uv: uvs[i], tangent: [1.0, 0.0, 0.0, 1.0] });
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

/// Unity-aligned subdivided 10x10 Plane (`121` vertices, `200` triangles).
pub fn create_plane_mesh(half_size: f32) -> CookedMesh {
    let h = half_size;
    let divs = 10u32;
    let mut vertices = Vec::with_capacity(((divs + 1) * (divs + 1)) as usize);
    let mut indices = Vec::with_capacity((divs * divs * 6) as usize);
    for gz in 0..=divs {
        let v = gz as f32 / divs as f32;
        let z = h - v * 2.0 * h;
        for gx in 0..=divs {
            let u = gx as f32 / divs as f32;
            let x = -h + u * 2.0 * h;
            vertices.push(CookedVertex {
                position: [x, 0.0, z],
                normal: [0.0, 1.0, 0.0],
                uv: [u, 1.0 - v],
                tangent: [1.0, 0.0, 0.0, 1.0],
            });
        }
    }
    let stride = divs + 1;
    for gz in 0..divs {
        for gx in 0..divs {
            let i0 = gz * stride + gx;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }
    CookedMesh {
        vertices,
        indices,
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
        let phi = v * PI;
        let radial = if r == rings { 0.0 } else { phi.sin() };
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let nx = radial * theta.cos();
            let ny = phi.cos();
            let nz = radial * theta.sin();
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
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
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

/// Unity-aligned Capsule: hemisphere caps (`radius`) + cylinder body (`cyl_height`), total height `cyl_height + 2*radius`.
pub fn create_capsule_mesh(radius: f32, cyl_height: f32, hemi_rings: u32, sectors: u32) -> CookedMesh {
    let half_cyl = cyl_height * 0.5;
    let total_rings = hemi_rings * 2 + 1;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=total_rings {
        let (phi, y_off) = if r <= hemi_rings {
            ((r as f32 / hemi_rings as f32) * FRAC_PI_2, half_cyl)
        } else {
            (FRAC_PI_2 + ((r - hemi_rings - 1) as f32 / hemi_rings as f32) * FRAC_PI_2, -half_cyl)
        };
        let v = r as f32 / total_rings as f32;
        let radial = if r == total_rings { 0.0 } else { phi.sin() };
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let nx = radial * theta.cos();
            let ny = phi.cos();
            let nz = radial * theta.sin();
            vertices.push(CookedVertex {
                position: [nx * radius, ny * radius + y_off, nz * radius],
                normal: [nx, ny, nz],
                uv: [u, v],
                tangent: [-theta.sin(), 0.0, theta.cos(), 1.0],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..total_rings {
        for s in 0..sectors {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
    let hy = half_cyl + radius;
    CookedMesh {
        vertices,
        indices,
        aabb_min: [-radius, -hy, -radius],
        aabb_max: [radius, hy, radius],
        sphere_center: [0.0; 3],
        sphere_radius: (radius * radius + hy * hy).sqrt(),
    }
}

/// Unity-aligned Cylinder (`radius = 0.5`, `height = 2.0`) with top/bottom caps.
pub fn create_cylinder_mesh(radius: f32, height: f32, sectors: u32) -> CookedMesh {
    let hy = height * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for row in 0..=1 {
        let y = if row == 0 { hy } else { -hy };
        let v = row as f32;
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let (nx, nz) = (theta.cos(), theta.sin());
            vertices.push(CookedVertex {
                position: [nx * radius, y, nz * radius],
                normal: [nx, 0.0, nz],
                uv: [u, v],
                tangent: [-nz, 0.0, nx, 1.0],
            });
        }
    }
    let stride = sectors + 1;
    for s in 0..sectors {
        let (i0, i1, i2, i3) = (s, s + 1, s + stride, s + stride + 1);
        indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
    }
    for (y, ny, flip) in [(hy, 1.0f32, false), (-hy, -1.0f32, true)] {
        let center_idx = vertices.len() as u32;
        vertices.push(CookedVertex { position: [0.0, y, 0.0], normal: [0.0, ny, 0.0], uv: [0.5, 0.5], tangent: [1.0, 0.0, 0.0, 1.0] });
        for s in 0..=sectors {
            let theta = (s as f32 / sectors as f32) * TAU;
            let (cx, cz) = (theta.cos(), theta.sin());
            vertices.push(CookedVertex {
                position: [cx * radius, y, cz * radius],
                normal: [0.0, ny, 0.0],
                uv: [cx * 0.5 + 0.5, cz * 0.5 + 0.5],
                tangent: [1.0, 0.0, 0.0, 1.0],
            });
        }
        for s in 0..sectors {
            let a = center_idx + 1 + s;
            let b = a + 1;
            if flip {
                indices.extend_from_slice(&[center_idx, a, b]);
            } else {
                indices.extend_from_slice(&[center_idx, b, a]);
            }
        }
    }
    CookedMesh {
        vertices,
        indices,
        aabb_min: [-radius, -hy, -radius],
        aabb_max: [radius, hy, radius],
        sphere_center: [0.0; 3],
        sphere_radius: (radius * radius + hy * hy).sqrt(),
    }
}

/// Unity-aligned vertical XY Quad (`1.0 x 1.0` when `half_size = 0.5`).
pub fn create_quad_mesh(half_size: f32) -> CookedMesh {
    let h = half_size;
    let vertices = vec![
        CookedVertex { position: [-h, -h, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [h, -h, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [h, h, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        CookedVertex { position: [-h, h, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
    ];
    CookedMesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        aabb_min: [-h, -h, -0.01],
        aabb_max: [h, h, 0.01],
        sphere_center: [0.0; 3],
        sphere_radius: (2.0 * h * h).sqrt(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_metadata_matches_uploaded_geometry_and_counts_the_skin_stream_once() {
        for (id, (name, mesh)) in builtin_meshes().into_iter().enumerate() {
            let meta = builtin_mesh_metadata(id as u32).unwrap();
            assert_eq!(meta.name, name);
            assert_eq!(meta.vertex_count as usize, mesh.vertices.len());
            assert_eq!(meta.triangle_count as usize * 3, mesh.indices.len());
            assert_eq!((meta.aabb_min, meta.aabb_max), (mesh.aabb_min, mesh.aabb_max));
            assert_eq!(meta.skin_vertex_stride, 0);
            let skinned = meta.clone().with_skin_stream().with_skin_stream();
            assert_eq!(skinned.skin_vertex_stride, 24);
            assert_eq!(skinned.vram_bytes - meta.vram_bytes, meta.vertex_count as u64 * 24);
        }
        assert!(builtin_mesh_metadata(6).is_none() && builtin_mesh_metadata(u32::MAX).is_none());
    }

    #[test]
    fn builtin_triangles_face_their_vertex_normals() {
        use me_base::Vec3;
        for (name, mesh) in builtin_meshes() {
            let mut faces = 0;
            for &[i, j, k] in mesh.indices.as_chunks::<3>().0 {
                let vertices = [i, j, k].map(|id| &mesh.vertices[id as usize]);
                let [a, b, c] = vertices.map(|v| Vec3::from_array(v.position));
                let face = (b - a).cross(c - a);
                if face == Vec3::ZERO { continue; } // Shared positions at sphere and capsule poles.
                assert!(vertices.iter().all(|v| face.dot(Vec3::from_array(v.normal)) > 0.0), "{name} triangle {i}, {j}, {k}");
                faces += 1;
            }
            assert!(faces > 0, "{name}");
        }
    }

    #[test]
    fn all_six_unity_primitives_produce_valid_metadata_wireframe_and_bounds() {
        let builtins = [
            (0u32, "Cube", create_cube_mesh(0.5)),
            (1u32, "Sphere", create_sphere_mesh(0.5, 24, 16)),
            (2u32, "Plane", create_plane_mesh(10.0)),
            (3u32, "Capsule", create_capsule_mesh(0.5, 0.5, 24, 8)),
            (4u32, "Cylinder", create_cylinder_mesh(0.5, 2.0, 24)),
            (5u32, "Quad", create_quad_mesh(0.5)),
        ];
        for (id, name, cooked) in builtins {
            assert!(!cooked.vertices.is_empty());
            assert_eq!(cooked.indices.len() % 3, 0);
            let wire = extract_wireframe_indices(&cooked.indices);
            assert!(!wire.is_empty());
            assert_eq!(wire.len() % 2, 0);
            let meta = MeshMetadata::from_cooked(id, name, None, true, &cooked);
            assert_eq!(meta.vertex_count as usize, cooked.vertices.len());
            assert_eq!(meta.triangle_count as usize, cooked.indices.len() / 3);
            assert!(meta.vram_bytes > 0);
            let (bmin, bmax) = builtin_mesh_aabb(id);
            assert!(bmax[0] > bmin[0] && bmax[1] > bmin[1]);
        }
        // Plane 10x10 subdivision check (11x11 = 121 verts, 200 tris)
        let plane = create_plane_mesh(10.0);
        assert_eq!(plane.vertices.len(), 121);
        assert_eq!(plane.indices.len(), 600);
    }
}
