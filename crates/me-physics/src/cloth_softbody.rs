//! Serialized XPBD cloth and soft-body components and mesh/constraint builders.

use crate::components2d::finite_or;
use crate::xpbd::{
    XpbdBodyState, XpbdDistanceConstraint, XpbdVolumeConstraint, build_cooked_vertices_from,
    tet_signed_volume,
};
use me_base::{CookedVertex, Mat4, Vec3};
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};

/// Vertex pinning preset for [`Cloth3D`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ClothPinMode {
    #[default]
    TopEdge,
    TopCorners,
    LeftEdge,
    FourCorners,
    None,
    Custom,
}

/// XPBD 3D cloth component.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct Cloth3D {
    pub enabled: bool,
    pub width: f32,
    pub height: f32,
    pub columns: u32,
    pub rows: u32,
    pub pin_mode: ClothPinMode,
    pub custom_pins: Vec<u32>,
    pub mass_per_vertex: f32,
    pub stretch_compliance: f32,
    pub bend_compliance: f32,
    pub damping: f32,
    pub substeps: u32,
    pub gravity_scale: f32,
    pub wind_velocity: [f32; 3],
    pub wind_turbulence: f32,
    pub collision_margin: f32,
    pub collide_with_scene: bool,
    pub ground_plane_y: Option<f32>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub double_sided: bool,
    pub cast_shadows: bool,
}

impl Default for Cloth3D {
    fn default() -> Self {
        Self {
            enabled: true,
            width: 2.0,
            height: 2.0,
            columns: 12,
            rows: 12,
            pin_mode: ClothPinMode::TopEdge,
            custom_pins: Vec::new(),
            mass_per_vertex: 0.15,
            stretch_compliance: 0.0002,
            bend_compliance: 0.05,
            damping: 0.02,
            substeps: 4,
            gravity_scale: 1.0,
            wind_velocity: [2.5, 0.0, 0.8],
            wind_turbulence: 0.4,
            collision_margin: 0.03,
            collide_with_scene: true,
            ground_plane_y: None,
            base_color: [0.78, 0.22, 0.20, 1.0],
            metallic: 0.0,
            roughness: 0.82,
            double_sided: true,
            cast_shadows: true,
        }
    }
}

impl Cloth3D {
    /// Deterministic hash of simulation topology/constraint parameters.
    pub fn config_hash(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.width.to_bits().hash(&mut h);
        self.height.to_bits().hash(&mut h);
        self.columns.hash(&mut h);
        self.rows.hash(&mut h);
        std::mem::discriminant(&self.pin_mode).hash(&mut h);
        self.custom_pins.hash(&mut h);
        self.mass_per_vertex.to_bits().hash(&mut h);
        self.stretch_compliance.to_bits().hash(&mut h);
        self.bend_compliance.to_bits().hash(&mut h);
        h.finish()
    }

    /// Build the local-space rest mesh without allocating simulation state (for Edit-mode preview).
    pub fn build_rest_mesh(&self) -> (Vec<CookedVertex>, Vec<u32>) {
        let state = self.build_xpbd_state(Mat4::IDENTITY);
        let verts = build_cooked_vertices_from(&state.rest_local, &state.uvs, &state.surface_indices);
        (verts, state.surface_indices)
    }

    /// Initialize an [`XpbdBodyState`] transformed by `world_mat`.
    pub fn build_xpbd_state(&self, world_mat: Mat4) -> XpbdBodyState {
        let cols = self.columns.clamp(2, 48);
        let rows = self.rows.clamp(2, 48);
        let width = finite_or(self.width, 2.0).max(0.05);
        let height = finite_or(self.height, 2.0).max(0.05);
        let mass = finite_or(self.mass_per_vertex, 0.15).max(1e-4);
        let stretch_c = finite_or(self.stretch_compliance, 0.0002).max(0.0);
        let bend_c = finite_or(self.bend_compliance, 0.05).max(0.0);

        let n = (cols * rows) as usize;
        let mut rest_local = Vec::with_capacity(n);
        let mut positions = Vec::with_capacity(n);
        let mut inv_masses = Vec::with_capacity(n);
        let mut uvs = Vec::with_capacity(n);

        let custom_set: HashSet<u32> = self.custom_pins.iter().copied().collect();
        for r in 0..rows {
            let v = r as f32 / (rows - 1) as f32;
            let y = -v * height;
            for c in 0..cols {
                let u = c as f32 / (cols - 1) as f32;
                let x = (u - 0.5) * width;
                let idx = r * cols + c;
                let local = Vec3::new(x, y, 0.0);
                let pinned = match self.pin_mode {
                    ClothPinMode::TopEdge => r == 0,
                    ClothPinMode::TopCorners => r == 0 && (c == 0 || c == cols - 1),
                    ClothPinMode::LeftEdge => c == 0,
                    ClothPinMode::FourCorners => (r == 0 || r == rows - 1) && (c == 0 || c == cols - 1),
                    ClothPinMode::None => false,
                    ClothPinMode::Custom => custom_set.contains(&idx),
                };
                rest_local.push(local);
                positions.push(world_mat.transform_point3(local));
                inv_masses.push(if pinned { 0.0 } else { 1.0 / mass });
                uvs.push([u, v]);
            }
        }

        let mut surface_indices = Vec::with_capacity(((cols - 1) * (rows - 1) * 6) as usize);
        let mut distance_constraints = Vec::new();
        let mut bend_constraints = Vec::new();
        let mut seen_dist = HashSet::<(u32, u32)>::new();
        let mut seen_bend = HashSet::<(u32, u32)>::new();

        let add_dist = |a: u32, b: u32, list: &mut Vec<XpbdDistanceConstraint>, seen: &mut HashSet<(u32, u32)>, comp: f32| {
            let key = (a.min(b), a.max(b));
            if seen.insert(key) {
                let rest_len = (positions[a as usize] - positions[b as usize]).length().max(1e-4);
                list.push(XpbdDistanceConstraint { a, b, rest_len, compliance: comp });
            }
        };

        for r in 0..rows {
            for c in 0..cols {
                let i = r * cols + c;
                if c + 1 < cols {
                    add_dist(i, i + 1, &mut distance_constraints, &mut seen_dist, stretch_c);
                }
                if r + 1 < rows {
                    add_dist(i, i + cols, &mut distance_constraints, &mut seen_dist, stretch_c);
                }
                if c + 1 < cols && r + 1 < rows {
                    let i00 = i;
                    let i10 = i + 1;
                    let i01 = i + cols;
                    let i11 = i + cols + 1;
                    // Outward normal facing +Z.
                    surface_indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
                    add_dist(i00, i11, &mut distance_constraints, &mut seen_dist, stretch_c);
                    add_dist(i10, i01, &mut distance_constraints, &mut seen_dist, stretch_c);
                }
                if c + 2 < cols {
                    add_dist(i, i + 2, &mut bend_constraints, &mut seen_bend, bend_c);
                }
                if r + 2 < rows {
                    add_dist(i, i + 2 * cols, &mut bend_constraints, &mut seen_bend, bend_c);
                }
            }
        }

        XpbdBodyState {
            rest_local,
            prev_positions: positions.clone(),
            positions,
            velocities: vec![Vec3::ZERO; n],
            inv_masses,
            uvs,
            surface_indices,
            distance_constraints,
            bend_constraints,
            volume_constraints: Vec::new(),
            last_world_matrix: world_mat,
            elapsed: 0.0,
            config_hash: self.config_hash(),
            aero_forces: Vec::new(),
            hit_normals: Vec::new(),
            prepared_colliders: Vec::new(),
            active_colliders: Vec::new(),
        }
    }
}

/// Geometry preset for [`SoftBody3D`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SoftBodyShape {
    Box {
        half_extents: [f32; 3],
        subdivisions: [u32; 3],
    },
    Sphere {
        radius: f32,
        rings: u32,
        sectors: u32,
    },
}

impl Default for SoftBodyShape {
    fn default() -> Self {
        Self::Box {
            half_extents: [0.5, 0.5, 0.5],
            subdivisions: [2, 2, 2],
        }
    }
}

/// XPBD volume-preserving tetrahedral 3D soft body component.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SoftBody3D {
    pub enabled: bool,
    pub shape: SoftBodyShape,
    pub total_mass: f32,
    pub stretch_compliance: f32,
    pub volume_compliance: f32,
    pub damping: f32,
    pub substeps: u32,
    pub gravity_scale: f32,
    pub friction: f32,
    pub restitution: f32,
    pub collision_margin: f32,
    pub collide_with_scene: bool,
    pub ground_plane_y: Option<f32>,
    pub pinned_vertices: Vec<u32>,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub cast_shadows: bool,
}

impl Default for SoftBody3D {
    fn default() -> Self {
        Self {
            enabled: true,
            shape: SoftBodyShape::default(),
            total_mass: 4.0,
            stretch_compliance: 0.002,
            volume_compliance: 0.0005,
            damping: 0.03,
            substeps: 6,
            gravity_scale: 1.0,
            friction: 0.45,
            restitution: 0.15,
            collision_margin: 0.02,
            collide_with_scene: true,
            ground_plane_y: None,
            pinned_vertices: Vec::new(),
            base_color: [0.25, 0.72, 0.85, 1.0],
            metallic: 0.05,
            roughness: 0.35,
            cast_shadows: true,
        }
    }
}

impl SoftBody3D {
    /// Deterministic hash of simulation topology/constraint parameters.
    pub fn config_hash(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match self.shape {
            SoftBodyShape::Box { half_extents, subdivisions } => {
                0u8.hash(&mut h);
                for v in half_extents { v.to_bits().hash(&mut h); }
                subdivisions.hash(&mut h);
            }
            SoftBodyShape::Sphere { radius, rings, sectors } => {
                1u8.hash(&mut h);
                radius.to_bits().hash(&mut h);
                rings.hash(&mut h);
                sectors.hash(&mut h);
            }
        }
        self.total_mass.to_bits().hash(&mut h);
        self.stretch_compliance.to_bits().hash(&mut h);
        self.volume_compliance.to_bits().hash(&mut h);
        self.pinned_vertices.hash(&mut h);
        h.finish()
    }

    /// Build the local-space rest mesh without allocating simulation state (for Edit-mode preview).
    pub fn build_rest_mesh(&self) -> (Vec<CookedVertex>, Vec<u32>) {
        let state = self.build_xpbd_state(Mat4::IDENTITY);
        let verts = build_cooked_vertices_from(&state.rest_local, &state.uvs, &state.surface_indices);
        (verts, state.surface_indices)
    }

    /// Initialize an [`XpbdBodyState`] transformed by `world_mat`.
    pub fn build_xpbd_state(&self, world_mat: Mat4) -> XpbdBodyState {
        let total_mass = finite_or(self.total_mass, 4.0).max(1e-3);
        let stretch_c = finite_or(self.stretch_compliance, 0.002).max(0.0);
        let volume_c = finite_or(self.volume_compliance, 0.0005).max(0.0);
        let pin_set: HashSet<u32> = self.pinned_vertices.iter().copied().collect();

        let (rest_local, uvs, surface_indices, raw_tets) = match self.shape {
            SoftBodyShape::Box { half_extents, subdivisions } => build_box_tets(half_extents, subdivisions),
            SoftBodyShape::Sphere { radius, rings, sectors } => build_sphere_tets(radius, rings, sectors),
        };

        let n = rest_local.len();
        let mass_per_v = (total_mass / n.max(1) as f32).max(1e-4);
        let inv_masses: Vec<f32> = (0..n)
            .map(|i| if pin_set.contains(&(i as u32)) { 0.0 } else { 1.0 / mass_per_v })
            .collect();
        let positions: Vec<Vec3> = rest_local.iter().map(|&p| world_mat.transform_point3(p)).collect();

        let mut distance_constraints = Vec::new();
        let mut seen_edges = HashSet::<(u32, u32)>::new();
        let mut volume_constraints = Vec::with_capacity(raw_tets.len());
        for [a, mut b, mut c, d] in raw_tets {
            let mut vol = tet_signed_volume(positions[a as usize], positions[b as usize], positions[c as usize], positions[d as usize]);
            if vol < 0.0 {
                std::mem::swap(&mut b, &mut c);
                vol = -vol;
            }
            if vol > 1e-8 {
                volume_constraints.push(XpbdVolumeConstraint {
                    i0: a,
                    i1: b,
                    i2: c,
                    i3: d,
                    rest_volume: vol,
                    compliance: volume_c,
                });
            }
            let pairs = [(a, b), (a, c), (a, d), (b, c), (b, d), (c, d)];
            for (u, v) in pairs {
                let key = (u.min(v), u.max(v));
                if seen_edges.insert(key) {
                    let rest_len = (positions[u as usize] - positions[v as usize]).length().max(1e-4);
                    distance_constraints.push(XpbdDistanceConstraint { a: u, b: v, rest_len, compliance: stretch_c });
                }
            }
        }

        XpbdBodyState {
            rest_local,
            prev_positions: positions.clone(),
            positions,
            velocities: vec![Vec3::ZERO; n],
            inv_masses,
            uvs,
            surface_indices,
            distance_constraints,
            bend_constraints: Vec::new(),
            volume_constraints,
            last_world_matrix: world_mat,
            elapsed: 0.0,
            config_hash: self.config_hash(),
            aero_forces: Vec::new(),
            hit_normals: Vec::new(),
            prepared_colliders: Vec::new(),
            active_colliders: Vec::new(),
        }
    }
}

/// Live simulation state component for [`Cloth3D`].
#[derive(Component, Clone, Debug, Default)]
pub struct ClothRuntime3D {
    pub state: XpbdBodyState,
    pub revision: u64,
    pub pending_impulse: Vec3,
}

/// Live simulation state component for [`SoftBody3D`].
#[derive(Component, Clone, Debug, Default)]
pub struct SoftBodyRuntime3D {
    pub state: XpbdBodyState,
    pub revision: u64,
    pub pending_impulse: Vec3,
}

type TetGeometry = (Vec<Vec3>, Vec<[f32; 2]>, Vec<u32>, Vec<[u32; 4]>);

fn build_box_tets(half_extents: [f32; 3], subdivisions: [u32; 3]) -> TetGeometry {
    let he = Vec3::from_array(half_extents.map(|v| finite_or(v, 0.5).max(0.05)));
    let sx = subdivisions[0].clamp(1, 8);
    let sy = subdivisions[1].clamp(1, 8);
    let sz = subdivisions[2].clamp(1, 8);
    let nx = sx + 1;
    let ny = sy + 1;
    let nz = sz + 1;

    let idx = |ix: u32, iy: u32, iz: u32| -> u32 { (iz * ny + iy) * nx + ix };
    let mut rest = Vec::with_capacity((nx * ny * nz) as usize);
    let mut uvs = Vec::with_capacity((nx * ny * nz) as usize);
    for iz in 0..nz {
        let fz = iz as f32 / sz as f32;
        for iy in 0..ny {
            let fy = iy as f32 / sy as f32;
            for ix in 0..nx {
                let fx = ix as f32 / sx as f32;
                rest.push(Vec3::new((fx * 2.0 - 1.0) * he.x, (fy * 2.0 - 1.0) * he.y, (fz * 2.0 - 1.0) * he.z));
                uvs.push([fx, fy]);
            }
        }
    }

    // Alternating-parity 5-tetrahedra decomposition ensures shared-face diagonal compatibility.
    let mut tets = Vec::with_capacity((sx * sy * sz * 5) as usize);
    let mut surf = Vec::new();
    for iz in 0..sz {
        for iy in 0..sy {
            for ix in 0..sx {
                let even = (ix + iy + iz) % 2 == 0;
                let v = [
                    idx(ix, iy, iz),
                    idx(ix + 1, iy, iz),
                    idx(ix, iy + 1, iz),
                    idx(ix + 1, iy + 1, iz),
                    idx(ix, iy, iz + 1),
                    idx(ix + 1, iy, iz + 1),
                    idx(ix, iy + 1, iz + 1),
                    idx(ix + 1, iy + 1, iz + 1),
                ];
                let local_tets = if even {
                    [
                        [v[0], v[3], v[6], v[5]],
                        [v[1], v[3], v[0], v[5]],
                        [v[2], v[6], v[0], v[3]],
                        [v[4], v[5], v[0], v[6]],
                        [v[7], v[3], v[6], v[5]],
                    ]
                } else {
                    // X-mirrored with (i1, i2) swapped to keep positive signed volume.
                    [
                        [v[1], v[7], v[2], v[4]],
                        [v[0], v[1], v[2], v[4]],
                        [v[3], v[2], v[7], v[1]],
                        [v[5], v[1], v[4], v[7]],
                        [v[6], v[7], v[2], v[4]],
                    ]
                };
                tets.extend_from_slice(&local_tets);

                if iz == 0 {
                    surf.extend_from_slice(&[v[0], v[2], v[1], v[1], v[2], v[3]]);
                }
                if iz == sz - 1 {
                    surf.extend_from_slice(&[v[4], v[5], v[6], v[5], v[7], v[6]]);
                }
                if iy == 0 {
                    surf.extend_from_slice(&[v[0], v[1], v[4], v[1], v[5], v[4]]);
                }
                if iy == sy - 1 {
                    surf.extend_from_slice(&[v[2], v[6], v[3], v[3], v[6], v[7]]);
                }
                if ix == 0 {
                    surf.extend_from_slice(&[v[0], v[4], v[2], v[2], v[4], v[6]]);
                }
                if ix == sx - 1 {
                    surf.extend_from_slice(&[v[1], v[3], v[5], v[3], v[7], v[5]]);
                }
            }
        }
    }
    (rest, uvs, surf, tets)
}

fn build_sphere_tets(radius: f32, rings: u32, sectors: u32) -> TetGeometry {
    let r = finite_or(radius, 0.5).max(0.05);
    let rings = rings.clamp(4, 24);
    let sectors = sectors.clamp(6, 32);

    // Vertex 0 is the center node so every surface triangle forms a volume tetrahedron.
    let mut rest = vec![Vec3::ZERO];
    let mut uvs = vec![[0.5, 0.5]];

    let north = 1u32;
    rest.push(Vec3::new(0.0, r, 0.0));
    uvs.push([0.5, 0.0]);

    for ring in 1..rings {
        let phi = PI * ring as f32 / rings as f32;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        let v = ring as f32 / rings as f32;
        for sec in 0..sectors {
            let theta = TAU * sec as f32 / sectors as f32;
            let u = sec as f32 / sectors as f32;
            rest.push(Vec3::new(r * sin_p * theta.cos(), r * cos_p, r * sin_p * theta.sin()));
            uvs.push([u, v]);
        }
    }

    let south = rest.len() as u32;
    rest.push(Vec3::new(0.0, -r, 0.0));
    uvs.push([0.5, 1.0]);

    let ring_vert = |ring: u32, sec: u32| -> u32 { 2 + (ring - 1) * sectors + (sec % sectors) };
    let mut surf = Vec::new();
    let mut push_tri = |a: u32, b: u32, c: u32| {
        let n = (rest[b as usize] - rest[a as usize]).cross(rest[c as usize] - rest[a as usize]);
        let outward = rest[a as usize] + rest[b as usize] + rest[c as usize];
        if n.dot(outward) >= 0.0 {
            surf.extend_from_slice(&[a, b, c]);
        } else {
            surf.extend_from_slice(&[a, c, b]);
        }
    };

    for sec in 0..sectors {
        push_tri(north, ring_vert(1, sec + 1), ring_vert(1, sec));
    }
    for ring in 1..rings - 1 {
        for sec in 0..sectors {
            let a = ring_vert(ring, sec);
            let b = ring_vert(ring, sec + 1);
            let c = ring_vert(ring + 1, sec);
            let d = ring_vert(ring + 1, sec + 1);
            push_tri(a, b, c);
            push_tri(b, d, c);
        }
    }
    for sec in 0..sectors {
        push_tri(ring_vert(rings - 1, sec), ring_vert(rings - 1, sec + 1), south);
    }

    let mut tets = Vec::with_capacity(surf.len() / 3);
    for tri in surf.chunks_exact(3) {
        tets.push([0, tri[0], tri[1], tri[2]]);
    }
    (rest, uvs, surf, tets)
}
