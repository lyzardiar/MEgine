use crate::{BakedNavMesh3D, NavBakeSettings3D, NavPoly3D, NavSpatialGrid3D, MAX_VERTS_PER_POLY};
use rkyv::{rancor::Error, util::AlignedVec};

mod areas;
pub use areas::{decode_navmesh_with_areas, encode_navmesh_with_areas};

pub const NAVMESH_BIN_MAGIC: &[u8; 8] = b"MENAVM01";
pub const NAVMESH_BIN_SCHEMA_VERSION: u32 = 1;
const HEADER_LEN: usize = 40;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavMeshArchiveV1 {
    pub schema_version: u32,
    pub bake_settings: NavBakeSettings3D,
    pub source_geometry_blake3: [u8; 32],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub vertices: Vec<[f32; 3]>,
    pub polygons: Vec<NavPoly3D>,
    pub island_ids: Vec<u32>,
    pub island_count: u32,
    pub triangles: Vec<[u32; 3]>,
    pub triangle_poly_ids: Vec<u32>,
    pub spatial_grid: NavSpatialGrid3D,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NavMeshFormatError {
    #[error("unsupported navmesh version {0}")]
    UnsupportedVersion(u32),
    #[error("corrupt navmesh: {0}")]
    CorruptNavMesh(String),
}

fn corrupt(reason: impl ToString) -> NavMeshFormatError {
    NavMeshFormatError::CorruptNavMesh(reason.to_string())
}

impl NavMeshArchiveV1 {
    pub fn from_baked(baked: BakedNavMesh3D, source_geometry_blake3: [u8; 32]) -> Self {
        let spatial_grid = NavSpatialGrid3D::build(&baked);
        let island_ids = baked.polygons.iter().map(|poly| poly.island_id).collect();
        Self {
            schema_version: NAVMESH_BIN_SCHEMA_VERSION,
            bake_settings: baked.settings,
            source_geometry_blake3,
            bounds_min: baked.bounds_min,
            bounds_max: baked.bounds_max,
            vertices: baked.vertices,
            polygons: baked.polygons,
            island_ids,
            island_count: baked.island_count,
            triangles: baked.triangles,
            triangle_poly_ids: baked.triangle_poly_ids,
            spatial_grid,
        }
    }

    pub fn into_baked(self) -> BakedNavMesh3D {
        BakedNavMesh3D {
            settings: self.bake_settings,
            bounds_min: self.bounds_min,
            bounds_max: self.bounds_max,
            vertices: self.vertices,
            polygons: self.polygons,
            island_count: self.island_count,
            triangles: self.triangles,
            triangle_poly_ids: self.triangle_poly_ids,
        }
    }

    pub fn validate(&self) -> Result<(), NavMeshFormatError> {
        if self.schema_version != NAVMESH_BIN_SCHEMA_VERSION {
            return Err(NavMeshFormatError::UnsupportedVersion(self.schema_version));
        }
        if self.bake_settings != self.bake_settings.sanitize().0 {
            return Err(corrupt("bake settings are not sanitized"));
        }
        if !valid_bounds(self.bounds_min, self.bounds_max) || !self.vertices.iter().flatten().all(|v| v.is_finite()) {
            return Err(corrupt("invalid mesh bounds or vertex coordinates"));
        }
        if self.island_ids.len() != self.polygons.len() || self.island_count as usize > self.polygons.len() {
            return Err(corrupt("invalid island table"));
        }
        for (id, poly) in self.polygons.iter().enumerate() {
            if poly.island_id >= self.island_count || self.island_ids[id] != poly.island_id {
                return Err(corrupt("invalid polygon island"));
            }
            if !valid_polygon(poly, &self.vertices) {
                return Err(corrupt("invalid polygon vertices, area or bounds"));
            }
        }
        self.validate_portals()?;
        self.validate_islands()?;
        self.validate_triangles()?;
        if !self.spatial_grid.validate(self.bake_settings.cell_size, self.bounds_min, self.bounds_max, &self.polygons) {
            return Err(corrupt("invalid spatial grid"));
        }
        Ok(())
    }

    fn validate_portals(&self) -> Result<(), NavMeshFormatError> {
        for (id, poly) in self.polygons.iter().enumerate() {
            for (edge, &neighbor) in poly.neighbors.iter().enumerate() {
                let Some(neighbor) = neighbor.map(|n| n as usize) else { continue };
                let Some(other) = self.polygons.get(neighbor) else { return Err(corrupt("portal polygon out of bounds")) };
                let (a, b) = edge_vertices(poly, edge);
                let reciprocal = other.neighbors.iter().enumerate().any(|(i, &back)| {
                    back == Some(id as u32) && edge_vertices(other, i) == (b, a)
                });
                if neighbor == id || !reciprocal || poly.island_id != other.island_id {
                    return Err(corrupt("portal edge is not reciprocal within its island"));
                }
            }
        }
        Ok(())
    }

    fn validate_islands(&self) -> Result<(), NavMeshFormatError> {
        let mut visited = vec![false; self.polygons.len()];
        let mut pending = Vec::new();
        let mut island = 0;
        for (id, poly) in self.polygons.iter().enumerate() {
            if visited[id] {
                continue;
            }
            if poly.island_id != island {
                return Err(corrupt("island IDs do not match portal-connected components"));
            }
            visited[id] = true;
            pending.push(id);
            while let Some(id) = pending.pop() {
                for &next in self.polygons[id].neighbors.iter().flatten() {
                    let next = next as usize;
                    if !visited[next] {
                        visited[next] = true;
                        pending.push(next);
                    }
                }
            }
            island += 1;
        }
        if island != self.island_count {
            return Err(corrupt("island count does not match portal-connected components"));
        }
        Ok(())
    }

    fn validate_triangles(&self) -> Result<(), NavMeshFormatError> {
        if self.triangles.len() != self.triangle_poly_ids.len() {
            return Err(corrupt("triangle owner table length mismatch"));
        }
        let mut seen = vec![0u8; self.polygons.len()];
        for (&tri, &id) in self.triangles.iter().zip(&self.triangle_poly_ids) {
            let Some(poly) = self.polygons.get(id as usize) else { return Err(corrupt("triangle owner out of bounds")) };
            let verts = &poly.vertex_indices;
            let fan = (1..verts.len() - 1).find(|&i| tri == [verts[0], verts[i], verts[i + 1]]);
            let Some(fan) = fan else { return Err(corrupt("triangle does not belong to its polygon fan")) };
            let mask = &mut seen[id as usize];
            let bit = 1 << (fan - 1);
            if *mask & bit != 0 {
                return Err(corrupt("duplicate polygon fan triangle"));
            }
            *mask |= bit;
        }
        if seen.iter().zip(&self.polygons).any(|(&mask, poly)| mask != (1 << (poly.vertex_indices.len() - 2)) - 1) {
            return Err(corrupt("incomplete polygon fan"));
        }
        Ok(())
    }
}

fn edge_vertices(poly: &NavPoly3D, edge: usize) -> (u32, u32) {
    let verts = &poly.vertex_indices;
    (verts[edge], verts[(edge + 1) % verts.len()])
}

fn valid_bounds(min: [f32; 3], max: [f32; 3]) -> bool {
    min.into_iter().zip(max).all(|(lo, hi)| lo.is_finite() && hi.is_finite() && lo <= hi)
}

fn valid_polygon(poly: &NavPoly3D, vertices: &[[f32; 3]]) -> bool {
    let verts = &poly.vertex_indices;
    if !(3..=MAX_VERTS_PER_POLY).contains(&verts.len()) || poly.neighbors.len() != verts.len()
        || !poly.area_m2.is_finite() || poly.area_m2 <= 0.0 || !valid_bounds(poly.aabb_min, poly.aabb_max)
    {
        return false;
    }
    let mut points = [[0.0f64; 2]; MAX_VERTS_PER_POLY];
    for (i, &id) in verts.iter().enumerate() {
        let Some(p) = vertices.get(id as usize) else { return false };
        if (0..3).any(|axis| p[axis] < poly.aabb_min[axis] || p[axis] > poly.aabb_max[axis]) {
            return false;
        }
        points[i] = [f64::from(p[0]), f64::from(p[2])];
    }
    // Each edge must support the whole strictly convex polygon in +Y CCW order.
    for i in 0..verts.len() {
        let next = (i + 1) % verts.len();
        let [x, z] = points[i];
        let [dx, dz] = [points[next][0] - x, points[next][1] - z];
        for (j, &[px, pz]) in points[..verts.len()].iter().enumerate() {
            if j != i && j != next && dz * (px - x) - dx * (pz - z) <= 0.0 {
                return false;
            }
        }
    }
    true
}

pub fn encode_navmesh(archive: &NavMeshArchiveV1) -> Result<Vec<u8>, NavMeshFormatError> {
    archive.validate()?;
    let payload = rkyv::to_bytes::<Error>(archive).map_err(corrupt)?;
    let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
    bytes.extend_from_slice(NAVMESH_BIN_MAGIC);
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

pub fn decode_navmesh(bytes: &[u8]) -> Result<NavMeshArchiveV1, NavMeshFormatError> {
    if bytes.len() < HEADER_LEN {
        return Err(corrupt("truncated navmesh header"));
    }
    if &bytes[..8] != NAVMESH_BIN_MAGIC {
        if &bytes[..6] == b"MENAVM" && bytes[6..8].iter().all(u8::is_ascii_digit) {
            let version = u32::from(bytes[6] - b'0') * 10 + u32::from(bytes[7] - b'0');
            return Err(NavMeshFormatError::UnsupportedVersion(version));
        }
        return Err(corrupt("invalid navmesh magic"));
    }
    let payload = &bytes[HEADER_LEN..];
    if &bytes[8..HEADER_LEN] != blake3::hash(payload).as_bytes() {
        return Err(corrupt("BLAKE3 checksum mismatch"));
    }
    let mut aligned = AlignedVec::<16>::with_capacity(payload.len());
    aligned.extend_from_slice(payload);
    let archived = rkyv::access::<ArchivedNavMeshArchiveV1, Error>(&aligned).map_err(corrupt)?;
    let archive = rkyv::deserialize::<NavMeshArchiveV1, Error>(archived).map_err(corrupt)?;
    archive.validate()?;
    Ok(archive)
}
