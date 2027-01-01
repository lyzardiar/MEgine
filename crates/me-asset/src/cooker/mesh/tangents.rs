use me_base::CookedVertex;

/// Compute area-weighted smooth normals for a triangle soup referencing `positions`.
pub(crate) fn compute_smooth_normals(
    positions: &[[f32; 3]],
    tris: impl IntoIterator<Item = [usize; 3]>,
) -> Vec<[f32; 3]> {
    let mut accum = vec![[0.0f32; 3]; positions.len()];
    for [i0, i1, i2] in tris {
        let (p0, p1, p2) = (positions[i0], positions[i1], positions[i2]);
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for i in [i0, i1, i2] {
            accum[i][0] += n[0];
            accum[i][1] += n[1];
            accum[i][2] += n[2];
        }
    }
    accum
        .into_iter()
        .map(|v| {
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if len > 1e-6 { [v[0] / len, v[1] / len, v[2] / len] } else { [0.0, 1.0, 0.0] }
        })
        .collect()
}

/// Compute UV tangents directly on interleaved `CookedVertex` slices with zero extra vertex copies.
pub(crate) fn compute_uv_tangents_vertices(vertices: &mut [CookedVertex], indices: &[u32]) {
    let (vert_group, tan1, tan2) = accumulate_tangent_groups(
        vertices.len(),
        |i| vertices[i].position,
        |i| vertices[i].normal,
        |i| vertices[i].uv,
        indices,
    );
    for (i, v) in vertices.iter_mut().enumerate() {
        v.tangent = finalize_tangent(v.normal, vert_group[i], &tan1, &tan2);
    }
}

pub(crate) fn compute_uv_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    out_tangents: &mut [[f32; 4]],
) {
    let (vert_group, tan1, tan2) = accumulate_tangent_groups(
        positions.len(),
        |i| positions[i],
        |i| normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
        |i| uvs.get(i).copied().unwrap_or([0.0, 0.0]),
        indices,
    );
    for i in 0..positions.len() {
        let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
        out_tangents[i] = finalize_tangent(n, vert_group[i], &tan1, &tan2);
    }
}

fn accumulate_tangent_groups(
    n_verts: usize,
    pos_at: impl Fn(usize) -> [f32; 3],
    nrm_at: impl Fn(usize) -> [f32; 3],
    uv_at: impl Fn(usize) -> [f32; 2],
    indices: &[u32],
) -> (Vec<u32>, Vec<[f32; 3]>, Vec<[f32; 3]>) {
    use std::collections::HashMap;
    // Weld matching corners while keeping UV seams and mirrored charts separate.
    let mut vert_group: Vec<u32> = vec![u32::MAX; n_verts];
    let mut group_map: HashMap<([i32; 3], [i16; 3], [u32; 2], i8), u32> = HashMap::with_capacity(n_verts / 2 + 1);
    let mut tan1: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);
    let mut tan2: Vec<[f32; 3]> = Vec::with_capacity(n_verts / 2 + 1);

    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n_verts || i1 >= n_verts || i2 >= n_verts {
            continue;
        }
        let p0 = pos_at(i0);
        let p1 = pos_at(i1);
        let p2 = pos_at(i2);
        let uv0 = uv_at(i0);
        let uv1 = uv_at(i1);
        let uv2 = uv_at(i2);
        let (x1, y1, z1) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
        let (x2, y2, z2) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
        let (s1, t1) = (uv1[0] - uv0[0], uv1[1] - uv0[1]);
        let (s2, t2) = (uv2[0] - uv0[0], uv2[1] - uv0[1]);
        let denom = s1 * t2 - s2 * t1;
        if denom.abs() < 1e-10 {
            continue;
        }
        let sign = if denom < 0.0 { -1.0f32 } else { 1.0f32 };
        let handed: i8 = if denom < 0.0 { -1 } else { 1 };
        // Area-weighted tangent (+u) and OpenGL +Y bitangent (-v, pointing UP in image space)
        let sdir = [
            (t2 * x1 - t1 * x2) * sign,
            (t2 * y1 - t1 * y2) * sign,
            (t2 * z1 - t1 * z2) * sign,
        ];
        let tdir = [
            (s2 * x1 - s1 * x2) * sign,
            (s2 * y1 - s1 * y2) * sign,
            (s2 * z1 - s1 * z2) * sign,
        ];
        for (idx, uv) in [(i0, uv0), (i1, uv1), (i2, uv2)] {
            let p = pos_at(idx);
            let n = nrm_at(idx);
            let key = (
                [
                    (p[0] * 10_000.0).round() as i32,
                    (p[1] * 10_000.0).round() as i32,
                    (p[2] * 10_000.0).round() as i32,
                ],
                [
                    (n[0] * 256.0).round() as i16,
                    (n[1] * 256.0).round() as i16,
                    (n[2] * 256.0).round() as i16,
                ],
                uv.map(|component| (component + 0.0).to_bits()),
                handed,
            );
            let gid = *group_map.entry(key).or_insert_with(|| {
                let id = tan1.len() as u32;
                tan1.push([0.0; 3]);
                tan2.push([0.0; 3]);
                id
            });
            vert_group[idx] = gid;
            let g = gid as usize;
            tan1[g][0] += sdir[0];
            tan1[g][1] += sdir[1];
            tan1[g][2] += sdir[2];
            tan2[g][0] += tdir[0];
            tan2[g][1] += tdir[1];
            tan2[g][2] += tdir[2];
        }
    }

    (vert_group, tan1, tan2)
}

#[inline]
fn finalize_tangent(n: [f32; 3], gid: u32, tan1: &[[f32; 3]], tan2: &[[f32; 3]]) -> [f32; 4] {
    let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
    let (nx, ny, nz) = (n[0] / n_len, n[1] / n_len, n[2] / n_len);
    let (t, b) = if gid != u32::MAX {
        (tan1[gid as usize], tan2[gid as usize])
    } else {
        ([0.0; 3], [0.0; 3])
    };
    let dot = nx * t[0] + ny * t[1] + nz * t[2];
    let (mut tx, mut ty, mut tz) = (t[0] - nx * dot, t[1] - ny * dot, t[2] - nz * dot);
    let t_len = (tx * tx + ty * ty + tz * tz).sqrt();
    if t_len > 1e-6 {
        tx /= t_len;
        ty /= t_len;
        tz /= t_len;
        let cx = ny * tz - nz * ty;
        let cy = nz * tx - nx * tz;
        let cz = nx * ty - ny * tx;
        let w = if cx * b[0] + cy * b[1] + cz * b[2] < 0.0 { -1.0 } else { 1.0 };
        [tx, ty, tz, w]
    } else {
        let (ux, uy, uz) = if ny.abs() < 0.9 { (0.0, 1.0, 0.0) } else { (1.0, 0.0, 0.0) };
        let mut fx = uy * nz - uz * ny;
        let mut fy = uz * nx - ux * nz;
        let mut fz = ux * ny - uy * nx;
        let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-6);
        fx /= fl;
        fy /= fl;
        fz /= fl;
        [fx, fy, fz, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::compute_uv_tangents;

    #[test]
    fn welds_only_matching_uv_corners_with_the_same_handedness() {
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].repeat(4);
        let normals = [[0.0, 0.0, 1.0]; 12];
        let uvs = [
            [0.0, 0.0], [1.0, 0.0], [0.0, 1.0],
            [2.0, 2.0], [2.0, 1.0], [3.0, 2.0],
            [-0.0, 0.0], [1.0, -1.0], [0.0, 1.0],
            [0.0, 0.0], [1.0, 0.0], [0.0, -1.0],
        ];
        let mut tangents = [[0.0; 4]; 12];
        compute_uv_tangents(&positions, &normals, &uvs, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], &mut tangents);

        let length = 5.0_f32.sqrt();
        assert_eq!(tangents[0], [2.0 / length, 1.0 / length, 0.0, -1.0]);
        assert_eq!(tangents[3], [0.0, 1.0, 0.0, -1.0]);
        assert_eq!(tangents[6], tangents[0]);
        assert_eq!(tangents[9], [1.0, 0.0, 0.0, 1.0]);
    }
}
