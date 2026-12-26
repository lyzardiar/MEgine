pub(super) fn compute_uv_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    out_tangents: &mut [[f32; 4]],
) {
    use std::collections::HashMap;
    let n_verts = positions.len();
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
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let uv0 = uvs.get(i0).copied().unwrap_or([0.0, 0.0]);
        let uv1 = uvs.get(i1).copied().unwrap_or([0.0, 0.0]);
        let uv2 = uvs.get(i2).copied().unwrap_or([0.0, 0.0]);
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
            let p = positions[idx];
            let n = normals.get(idx).copied().unwrap_or([0.0, 1.0, 0.0]);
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

    for i in 0..n_verts {
        let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
        let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        let (nx, ny, nz) = (n[0] / n_len, n[1] / n_len, n[2] / n_len);
        let gid = vert_group[i];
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
            out_tangents[i] = [tx, ty, tz, w];
        } else {
            let (ux, uy, uz) = if ny.abs() < 0.9 { (0.0, 1.0, 0.0) } else { (1.0, 0.0, 0.0) };
            let mut fx = uy * nz - uz * ny;
            let mut fy = uz * nx - ux * nz;
            let mut fz = ux * ny - uy * nx;
            let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-6);
            fx /= fl;
            fy /= fl;
            fz /= fl;
            out_tangents[i] = [fx, fy, fz, 1.0];
        }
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
