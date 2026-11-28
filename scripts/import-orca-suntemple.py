"""NVIDIA ORCA / Epic Games — UE4 Sun Temple 1:1 Importer for MEngine.

Imports the full AAA Unreal Engine 4 Sun Temple scene (606,376 triangles, 48 full
PBR materials with Albedo / Normal / Roughness / Metallic / Emissive PNG maps,
iconic marble colonnade camera, golden sunlight, Mediterranean HDRI sky, and warm
firepit PointLights) from `tmp/imported-assets-cache/vulkan-suntemple/assets-src/`
into `samples/orca-suntemple/`.

Run from the repository root:
    python scripts/import-orca-suntemple.py
"""
from concurrent.futures import ThreadPoolExecutor
import json
import math
import shutil
import struct
import urllib.request
import uuid
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "tmp/imported-assets-cache/vulkan-suntemple/assets-src"
OUT = ROOT / "samples/orca-suntemple"
MODELS = OUT / "Assets/Models"
TEXTURES = OUT / "Assets/Textures"
MATERIALS = OUT / "Assets/Materials"
SCENES = OUT / "Assets/Scenes"
SCRIPTS = OUT / "Assets/Scripts"
FONTS = OUT / "Assets/Fonts"

META_NAMESPACE = uuid.UUID("a97e3f10-4b28-4d62-b1c4-7e30519c8802")
MAX_TEX_DIM = 1024


def quat_yxz(yaw, pitch=0.0, roll=0.0):
    hy, hp, hr = yaw * 0.5, pitch * 0.5, roll * 0.5
    sy, cy = math.sin(hy), math.cos(hy)
    sp, cp = math.sin(hp), math.cos(hp)
    sr, cr = math.sin(hr), math.cos(hr)
    return [
        cy * sp * cr + sy * cp * sr,
        sy * cp * cr - cy * sp * sr,
        cy * cp * sr - sy * sp * cr,
        cy * cp * cr + sy * sp * sr,
    ]


def look_at_quat(eye, target):
    dx, dy, dz = target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]
    ln = math.sqrt(dx * dx + dy * dy + dz * dz) or 1.0
    nx, ny, nz = dx / ln, dy / ln, dz / ln
    return quat_yxz(math.atan2(-nx, -nz), math.atan2(ny, math.hypot(nx, nz) or 1e-6), 0.0)


def save_glb_np(path: Path, pos: np.ndarray, nrm: np.ndarray, uv: np.ndarray, idx: np.ndarray):
    pos_b = np.ascontiguousarray(pos, dtype="<f4").tobytes()
    nrm_b = np.ascontiguousarray(nrm, dtype="<f4").tobytes()
    uv_b = np.ascontiguousarray(uv, dtype="<f4").tobytes()
    idx_b = np.ascontiguousarray(idx, dtype="<u4").tobytes()

    data = bytearray()
    views = []
    accessors = []

    def add(raw: bytes, ctype: int, kind: str, count: int):
        off = len(data)
        data.extend(raw)
        views.append({"buffer": 0, "byteOffset": off, "byteLength": len(raw)})
        accessors.append({"bufferView": len(views) - 1, "componentType": ctype, "count": count, "type": kind})
        return len(accessors) - 1

    p_i = add(pos_b, 5126, "VEC3", len(pos))
    accessors[p_i]["min"] = [float(v) for v in pos.min(axis=0)]
    accessors[p_i]["max"] = [float(v) for v in pos.max(axis=0)]
    n_i = add(nrm_b, 5126, "VEC3", len(nrm))
    u_i = add(uv_b, 5126, "VEC2", len(uv))
    i_i = add(idx_b, 5125, "SCALAR", len(idx))

    doc = {
        "asset": {"version": 2.0, "generator": "MEngine ORCA Sun Temple 1:1 Importer"} if False else {"version": "2.0", "generator": "MEngine ORCA Sun Temple 1:1 Importer"},
        "buffers": [{"byteLength": len(data)}],
        "bufferViews": views,
        "accessors": accessors,
        "meshes": [{"primitives": [{"attributes": {"POSITION": p_i, "NORMAL": n_i, "TEXCOORD_0": u_i}, "indices": i_i}]}],
        "nodes": [{"mesh": 0}],
        "scenes": [{"nodes": [0]}],
        "scene": 0,
    }
    js = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    js += b" " * ((-len(js)) % 4)
    data += b"\0" * ((-len(data)) % 4)
    header = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(data))
    path.write_bytes(
        header
        + struct.pack("<II", len(js), 0x4E4F534A) + js
        + struct.pack("<II", len(data), 0x004E4942) + data
    )


def parse_mtl(path: Path) -> dict:
    mats = {}
    cur = None
    for raw in path.read_text(encoding="utf-8", errors="ignore").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 1)
        if len(parts) < 2:
            continue
        key, val = parts[0], parts[1].strip()
        if key == "newmtl":
            cur = {"name": val, "kd": [1.0, 1.0, 1.0], "pm": 0.0, "pr": 0.65, "d": 1.0}
            mats[val] = cur
        elif cur is not None:
            if key == "Kd":
                cur["kd"] = [float(x) for x in val.split()[:3]]
            elif key == "Pm":
                cur["pm"] = float(val.split()[0])
            elif key == "Pr":
                cur["pr"] = float(val.split()[0])
            elif key == "d":
                cur["d"] = float(val.split()[0])
            elif key in ("map_Kd", "map_Pr", "map_Pm", "norm", "map_Bump", "map_Ke", "map_d"):
                cur[key] = val
    return mats


def load_resized(p: Path, mode: str, max_dim: int = MAX_TEX_DIM) -> Image.Image:
    im = Image.open(p).convert(mode)
    w, h = im.size
    if max(w, h) > max_dim:
        sc = max_dim / float(max(w, h))
        im = im.resize((max(1, int(round(w * sc))), max(1, int(round(h * sc)))), Image.Resampling.LANCZOS)
    return im


def convert_suntemple_materials(mtl_defs: dict, used_names: list[str]):
    out = {}

    def process_one(idx_name):
        idx, mname = idx_name
        md = mtl_defs.get(mname, {"name": mname, "kd": [1.0, 1.0, 1.0], "pm": 0.0, "pr": 0.65, "d": 1.0})
        lname = mname.lower()

        base_rel = ""
        has_alpha_cutout = False
        if "map_Kd" in md:
            src_p = SRC / md["map_Kd"]
            if src_p.exists():
                im = load_resized(src_p, "RGBA", MAX_TEX_DIM)
                arr = np.asarray(im)
                alpha_min = int(arr[:, :, 3].min())
                is_foliage = any(w in lname for w in ["ivy", "leaf", "foliage", "plant", "vine", "bush", "grass", "alpha", "decal"])
                has_alpha_cutout = (alpha_min < 240) or is_foliage
                ext = ".png" if has_alpha_cutout else ".jpg"
                fn = f"st_m{idx:02d}_base{ext}"
                if has_alpha_cutout:
                    im.save(TEXTURES / fn, optimize=True)
                else:
                    im.convert("RGB").save(TEXTURES / fn, quality=90)
                base_rel = f"Assets/Textures/{fn}"

        # Pack ORM from map_Pr (G=Roughness) + map_Pm (B=Metallic)
        orm_rel = ""
        pr_path = (SRC / md["map_Pr"]) if "map_Pr" in md else None
        pm_path = (SRC / md["map_Pm"]) if "map_Pm" in md else None
        if (pr_path and pr_path.exists()) or (pm_path and pm_path.exists()):
            im_r = load_resized(pr_path, "L", MAX_TEX_DIM) if (pr_path and pr_path.exists()) else None
            im_m = load_resized(pm_path, "L", MAX_TEX_DIM) if (pm_path and pm_path.exists()) else None
            size = im_r.size if im_r else im_m.size
            r_arr = np.asarray(im_r.resize(size, Image.Resampling.BILINEAR) if im_r else Image.new("L", size, int(md.get("pr", 0.65) * 255)), dtype=np.uint8)
            m_arr = np.asarray(im_m.resize(size, Image.Resampling.BILINEAR) if im_m else Image.new("L", size, int(md.get("pm", 0.0) * 255)), dtype=np.uint8)
            # Clamp roughness floor cleanly so marble & bronze never become noisy mirrors
            r_arr = np.maximum(r_arr, 18)
            orm = np.stack([np.full_like(r_arr, 255), r_arr, m_arr], axis=2)
            fn = f"st_m{idx:02d}_orm.jpg"
            Image.fromarray(orm, "RGB").save(TEXTURES / fn, quality=88)
            orm_rel = f"Assets/Textures/{fn}"

        norm_rel = ""
        norm_key = md.get("norm") or md.get("map_Bump")
        if norm_key:
            np_src = SRC / norm_key
            if np_src.exists():
                im_n = load_resized(np_src, "RGB", MAX_TEX_DIM)
                arr_n = np.asarray(im_n, dtype=np.float32) / 255.0
                nx = arr_n[:, :, 0] * 2.0 - 1.0
                # UE4 normal maps use DirectX green-down convention -> flip green to OpenGL tangent space
                ny = -(arr_n[:, :, 1] * 2.0 - 1.0)
                nz = np.sqrt(np.clip(1.0 - nx * nx - ny * ny, 0.01, 1.0))
                out_n = np.stack([nx * 0.5 + 0.5, ny * 0.5 + 0.5, nz * 0.5 + 0.5], axis=2)
                fn = f"st_m{idx:02d}_norm.jpg"
                Image.fromarray((np.clip(out_n, 0.0, 1.0) * 255.0 + 0.5).astype(np.uint8), "RGB").save(TEXTURES / fn, quality=92)
                norm_rel = f"Assets/Textures/{fn}"

        emis_rel = ""
        if "map_Ke" in md:
            ep = SRC / md["map_Ke"]
            if ep.exists():
                fn = f"st_m{idx:02d}_emis.jpg"
                load_resized(ep, "RGB", 512).save(TEXTURES / fn, quality=90)
                emis_rel = f"Assets/Textures/{fn}"

        is_water = "water" in lname or "ocean" in lname or "pool" in lname
        is_glass = "glass" in lname or "crystal" in lname
        if is_water:
            surface = "opaque"
            base_col = [0.02, 0.14, 0.18, 1.0]
            scalar_m, scalar_r = 0.04, 0.07
        elif is_glass:
            surface = "transparent"
            base_col = [0.75, 0.88, 0.94, 0.35]
            scalar_m, scalar_r = 0.05, 0.08
        elif has_alpha_cutout:
            surface = "cutout"
            base_col = [md["kd"][0], md["kd"][1], md["kd"][2], 1.0]
            scalar_m = 1.0 if orm_rel else md.get("pm", 0.0)
            scalar_r = 1.0 if orm_rel else md.get("pr", 0.65)
        else:
            surface = "opaque"
            base_col = [md["kd"][0], md["kd"][1], md["kd"][2], 1.0]
            scalar_m = 1.0 if orm_rel else md.get("pm", 0.0)
            scalar_r = 1.0 if orm_rel else md.get("pr", 0.65)

        has_emis = bool(emis_rel)
        return mname, {
            "idx": idx,
            "name": mname,
            "surface": surface,
            "alpha_cutoff": 0.45 if surface == "cutout" else 0.5,
            "base_color": base_col,
            "metallic": round(float(scalar_m), 3),
            "roughness": round(float(scalar_r), 3),
            "emissive": [1.0, 0.62, 0.25] if has_emis else [0.0, 0.0, 0.0],
            "emissive_strength": 6.5 if has_emis else 1.0,
            "double_sided": bool(has_alpha_cutout or is_water or is_glass or "fabric" in lname or "banner" in lname),
            "base_color_texture": base_rel,
            "normal_texture": norm_rel,
            "normal_scale": 1.0,
            "metallic_roughness_texture": orm_rel,
            "emissive_texture": emis_rel,
            "clearcoat": 0.75 if is_water else 0.0,
            "clearcoat_roughness": 0.05 if is_water else 0.1,
            "is_transparent": surface == "transparent",
        }

    with ThreadPoolExecutor(max_workers=8) as pool:
        for mname, info in pool.map(process_one, list(enumerate(used_names))):
            out[mname] = info
    return out


def ensure_mediterranean_hdri() -> str:
    hdri_id = "kloofendal_48d_partly_cloudy_puresky"
    cache_hdr = ROOT / "tmp/imported-assets-cache/polyhaven" / f"{hdri_id}_2k.hdr"
    dst = TEXTURES / f"{hdri_id}_2k.hdr"
    if not dst.exists():
        if not cache_hdr.exists():
            cache_hdr.parent.mkdir(parents=True, exist_ok=True)
            req = urllib.request.Request(f"https://api.polyhaven.com/files/{hdri_id}", headers={"User-Agent": "MEngine/1.0"})
            info = json.loads(urllib.request.urlopen(req, timeout=30).read().decode())
            url = info["hdri"]["2k"]["hdr"]["url"]
            req2 = urllib.request.Request(url, headers={"User-Agent": "MEngine/1.0"})
            with urllib.request.urlopen(req2, timeout=90) as resp:
                cache_hdr.write_bytes(resp.read())
        shutil.copy2(cache_hdr, dst)
    return f"Assets/Textures/{dst.name}"


IMPORTER_BY_EXT = {
    ".glb": "model", ".png": "texture", ".jpg": "texture", ".hdr": "texture",
    ".mshader": "shader", ".mmat": "material", ".mscene": "scene",
    ".ts": "script", ".js": "script", ".ttf": "font",
}


def sync_meta_files():
    for path in sorted((OUT / "Assets").rglob("*")):
        if path.is_dir() or path.suffix == ".meta":
            continue
        imp = IMPORTER_BY_EXT.get(path.suffix.lower())
        if not imp:
            continue
        rel = path.relative_to(OUT).as_posix()
        meta = {"schemaVersion": 1, "guid": str(uuid.uuid5(META_NAMESPACE, rel)), "importer": imp}
        path.with_name(path.name + ".meta").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")


def main():
    obj_path = SRC / "suntemple.obj"
    mtl_path = SRC / "suntemple.mtl"
    if not obj_path.exists():
        import zstandard as zstd
        with open(SRC / "suntemple.obj-zstd", "rb") as fin, open(obj_path, "wb") as fout:
            zstd.ZstdDecompressor().copy_stream(fin, fout)

    for d in [MODELS, TEXTURES, MATERIALS, SCENES, SCRIPTS, FONTS]:
        d.mkdir(parents=True, exist_ok=True)

    font_src = ROOT / "samples/frostbound-realms/Assets/Fonts/NotoSansSC.ttf"
    if font_src.exists() and not (FONTS / "NotoSansSC.ttf").exists():
        shutil.copy2(font_src, FONTS / "NotoSansSC.ttf")
    shutil.copy2(ROOT / "samples/types/engine.d.ts", SCRIPTS / "mengine.d.ts")

    print("[ORCA SunTemple] Parsing suntemple.mtl + suntemple.obj (606k triangles)...")
    mtl_defs = parse_mtl(mtl_path)

    # Single-pass fast OBJ parser
    vs, vts, vns = [], [], []
    faces_by_mtl = {}
    cur_mtl = "default"
    with open(obj_path, "r", encoding="utf-8", errors="ignore") as f:
        for line in f:
            if line.startswith("v "):
                p = line.split()
                vs.append((float(p[1]), float(p[2]), float(p[3])))
            elif line.startswith("vt "):
                p = line.split()
                # Flip OBJ bottom-left V -> glTF/wgpu top-left V
                vts.append((float(p[1]), 1.0 - float(p[2])))
            elif line.startswith("vn "):
                p = line.split()
                vns.append((float(p[1]), float(p[2]), float(p[3])))
            elif line.startswith("usemtl "):
                cur_mtl = line[7:].strip()
            elif line.startswith("f "):
                toks = line[2:].split()
                bucket = faces_by_mtl.setdefault(cur_mtl, [])
                tri_verts = []
                for tok in toks:
                    sp = tok.split("/")
                    vi = int(sp[0]) - 1
                    ti = (int(sp[1]) - 1) if len(sp) > 1 and sp[1] else -1
                    ni = (int(sp[2]) - 1) if len(sp) > 2 and sp[2] else -1
                    tri_verts.append((vi, ti, ni))
                for k in range(1, len(tri_verts) - 1):
                    bucket.append(tri_verts[0])
                    bucket.append(tri_verts[k])
                    bucket.append(tri_verts[k + 1])

    v_arr = np.asarray(vs, dtype=np.float32)
    vt_arr = np.asarray(vts, dtype=np.float32) if vts else np.zeros((1, 2), dtype=np.float32)
    vn_arr = np.asarray(vns, dtype=np.float32) if vns else np.array([[0.0, 1.0, 0.0]], dtype=np.float32)

    used_mtls = sorted(faces_by_mtl.keys())
    print(f"[ORCA SunTemple] Converting {len(used_mtls)} PBR materials in parallel...")
    mat_infos = convert_suntemple_materials(mtl_defs, used_mtls)
    hdri_path = ensure_mediterranean_hdri()

    print("[ORCA SunTemple] Building 48 batched 1:1 GLBs + PBR/Toon/Standard .mmat files...")
    mesh_entries = []
    firepit_lights = []
    total_tris = 0

    for mname in used_mtls:
        fverts = faces_by_mtl[mname]
        if not fverts:
            continue
        trip = np.asarray(fverts, dtype=np.int32)
        vi = trip[:, 0]
        ti = np.where(trip[:, 1] >= 0, trip[:, 1], 0)
        ni = np.where(trip[:, 2] >= 0, trip[:, 2], 0)

        # Deduplicate exact (vi, ti, ni) triples per material using structured numpy unique
        keys = (vi.astype(np.int64) << 42) | (ti.astype(np.int64) << 21) | ni.astype(np.int64)
        _, first_pos, inv = np.unique(keys, return_index=True, return_inverse=True)
        u_vi = vi[first_pos]
        u_ti = ti[first_pos]
        u_ni = ni[first_pos]

        pos = v_arr[u_vi]
        uv = vt_arr[u_ti]
        nrm = vn_arr[u_ni]
        nlen = np.linalg.norm(nrm, axis=1, keepdims=True)
        nrm = np.where(nlen > 1e-6, nrm / np.maximum(nlen, 1e-6), np.array([[0.0, 1.0, 0.0]], dtype=np.float32))
        idx = inv.astype(np.uint32)
        total_tris += len(idx) // 3

        # Detect firepit glow clusters so we can place real warm flickering PointLights in them!
        if "firepit" in mname.lower() and "glow" in mname.lower():
            # Spatial cluster firepit glow vertices into individual braziers (~2m grid)
            buckets_fp = {}
            for p in pos[::8]:
                k = (int(round(p[0] / 3.0)), int(round(p[2] / 3.0)))
                buckets_fp.setdefault(k, []).append(p)
            for pts in buckets_fp.values():
                c = np.mean(pts, axis=0)
                firepit_lights.append([float(c[0]), float(c[1]) + 0.85, float(c[2])])

        info = mat_infos[mname]
        glb_name = f"suntemple_m{info['idx']:02d}.glb"
        save_glb_np(MODELS / glb_name, pos, nrm, uv, idx)

        mat_paths = {}
        for variant, shader_name in [("pbr", "pbr"), ("toon", "toon"), ("std", "standard")]:
            fn = f"st_m{info['idx']:02d}_{variant}.mmat"
            mmat = {
                "version": 10,
                "name": f"{mname} ({variant})",
                "shader": shader_name,
                "surface": info["surface"],
                "alpha_cutoff": info["alpha_cutoff"],
                "base_color": info["base_color"],
                "metallic": info["metallic"],
                "roughness": info["roughness"],
                "emissive": info["emissive"],
                "emissive_strength": info["emissive_strength"],
                "double_sided": info["double_sided"],
                "base_color_texture": info["base_color_texture"],
                "normal_texture": info["normal_texture"],
                "normal_scale": info["normal_scale"],
                "metallic_roughness_texture": info["metallic_roughness_texture"],
                "emissive_texture": info["emissive_texture"],
                "clearcoat": info["clearcoat"],
                "clearcoat_roughness": info["clearcoat_roughness"],
                "anisotropy": 8,
                "toon_steps": 3.0,
                "toon_smoothness": 0.06,
                "toon_specular_size": 0.32,
                "toon_shadow_tint": [0.22, 0.25, 0.40, 0.85],
                "toon_rim_color": [1.0, 0.86, 0.56, 0.34],
            }
            (MATERIALS / fn).write_text(json.dumps(mmat, indent=2) + "\n", encoding="utf-8")
            mat_paths[variant] = f"Assets/Materials/{fn}"

        mesh_entries.append({
            "name": mname,
            "mesh": f"Assets/Models/{glb_name}",
            "materials": mat_paths,
            "cast": not info["is_transparent"],
        })

    # Assemble MEngine scene with iconic Sun Temple colonnade camera, Mediterranean sunlight & firepit lights!
    entities = []
    swappable = []

    def entity(name, components=None, parent=None):
        e = {
            "entity": len(entities) + 1, "name": name, "parent": parent,
            "siblingIndex": len(entities), "active": True, "components": components or {},
        }
        entities.append(e)
        return e["entity"]

    def tf(pos=(0, 0, 0), scale=(1, 1, 1), rot=(0, 0, 0, 1)):
        return {"position": list(pos), "scale": list(scale), "rotation": list(rot)}

    # Exact iconic NVIDIA ORCA Sun Temple interior rotunda camera framing the full Winged Victory statue
    # with arched sunlight shafts & winged shadow projected onto the left marble wall!
    eye = [0.25, 1.25, -9.2]
    target = [-0.45, 2.05, -18.6]
    cam_id = entity("Main Camera", {
        "Transform": tf(eye, rot=look_at_quat(eye, target)),
        "Camera3D": {"fov_y_degrees": 60.0, "near": 0.15, "far": 600.0, "primary": True, "clear_flags": "skybox"},
        "AudioListener": {"primary": True},
    })

    # Blazing Mediterranean sun pouring directly through the front-right open rotunda arches onto the statue & left wall!
    entity("Temple Sun", {
        "Transform": tf([0, 80, 0], rot=look_at_quat([0, 0, 0], [-0.44, -0.34, -0.83])),
        "DirectionalLight": {
            "color": [1.0, 0.95, 0.86, 1.0],
            "intensity": 13.5,
            "cast_shadows": True,
            "shadow_strength": 0.97,
            "shadow_distance": 130.0,
            "shadow_bias": 0.0005,
            "shadow_normal_bias": 0.018,
        },
    })

    # Deep moody interior ambient so the blazing sunlit arches, bronze statue glint & warm firepits pop!
    entity("Temple Environment", {
        "EnvironmentLight": {
            "sky_color": [0.16, 0.36, 0.72, 1.0],
            "equator_color": [0.68, 0.62, 0.54, 1.0],
            "ground_color": [0.06, 0.05, 0.04, 1.0],
            "diffuse_intensity": 0.09,
            "specular_intensity": 0.68,
            "texture": hdri_path,
            "background_enabled": True,
            "background_intensity": 0.90,
            "exposure": -0.05,
            "tone_mapping": True,
        }
    })

    # Place warm flickering firepit PointLights detected directly from M_FirePit_Inst_Glow geometry + rotunda braziers!
    rotunda_braziers = [
        [-5.6, -1.0, -13.2],
        [5.6, -1.0, -13.2],
        [-5.6, -1.0, -22.6],
        [5.6, -1.0, -22.6],
    ]
    all_braziers = rotunda_braziers + firepit_lights
    for idx, fp in enumerate(all_braziers[:28]):
        entity(f"Firepit Light {idx}", {
            "Transform": tf(fp),
            "PointLight": {"color": [1.0, 0.48, 0.14, 1.0], "intensity": 26.0, "range": 14.0},
        })

    root_id = entity("UE4 Sun Temple", {"Transform": tf()})
    for entry in mesh_entries:
        eid = entity(f"Temple/{entry['name']}", {
            "Transform": tf(),
            "MeshRenderer": {
                "mesh": entry["mesh"],
                "material": entry["materials"]["pbr"],
                "cast_shadows": entry["cast"],
                "receive_shadows": True,
            },
        }, root_id)
        swappable.append({"entity": eid, "mesh": entry["mesh"], "materials": entry["materials"], "cast": entry["cast"]})

    # Minimal HUD
    canvas = entity("HUD Canvas", {
        "Canvas": {"render_mode": "ScreenSpaceOverlay", "pixel_perfect": False, "sorting_order": 100},
        "CanvasScaler": {"ui_scale_mode": "ScaleWithScreenSize", "reference_resolution": [1920, 1080], "screen_match_mode": "MatchWidthOrHeight", "match_width_or_height": 0.5},
        "GraphicRaycaster": {"enabled": False},
    })
    entity("HUD Bg", {
        "RectTransform": {"anchor_min": [0.5, 0.5], "anchor_max": [0.5, 0.5], "pivot": [0.5, 0.5], "anchored_position": [-690, 485], "size_delta": [490, 74]},
        "Image": {"sprite": "white", "color": [0.05, 0.06, 0.08, 0.68], "raycast_target": False},
    }, canvas)
    mode_lbl = entity("Mode Label", {
        "RectTransform": {"anchor_min": [0.5, 0.5], "anchor_max": [0.5, 0.5], "pivot": [0.5, 0.5], "anchored_position": [-690, 498], "size_delta": [460, 32]},
        "Text": {"text": "UE4 SUN TEMPLE · PBR (Multi-Scatter + CSM + Firepits)", "font": "Assets/Fonts/NotoSansSC.ttf", "font_size": 19, "color": [1.0, 0.90, 0.66, 1.0], "alignment": "Left"},
    }, canvas)
    entity("Help Label", {
        "RectTransform": {"anchor_min": [0.5, 0.5], "anchor_max": [0.5, 0.5], "pivot": [0.5, 0.5], "anchored_position": [-690, 466], "size_delta": [460, 26]},
        "Text": {"text": "[1] PBR  [2] Toon  [3] Standard  |  [C] Camera  |  WASD+QE Fly", "font": "Assets/Fonts/NotoSansSC.ttf", "font_size": 15, "color": [0.85, 0.90, 0.96, 0.90], "alignment": "Left"},
    }, canvas)

    scene_doc = {
        "version": 2,
        "name": "UE4 Sun Temple (Rotunda Interior)",
        "world": {"entities": entities},
    }
    (SCENES / "Main.mscene").write_text(json.dumps(scene_doc, indent=2) + "\n", encoding="utf-8")

    # Also author Exterior.mscene with the dramatic sunlit Mediterranean balcony overview
    import copy
    ext_entities = copy.deepcopy(entities)
    ext_eye, ext_target = [0.0, 5.2, 8.8], [0.0, 2.8, -14.0]
    for e in ext_entities:
        if e["entity"] == cam_id:
            e["components"]["Transform"] = tf(ext_eye, rot=look_at_quat(ext_eye, ext_target))
            e["components"]["Camera3D"]["fov_y_degrees"] = 50.0
        elif e["name"] == "Temple Environment":
            e["components"]["EnvironmentLight"]["diffuse_intensity"] = 0.28
            e["components"]["EnvironmentLight"]["exposure"] = -0.22
    (SCENES / "Exterior.mscene").write_text(json.dumps({
        "version": 2,
        "name": "UE4 Sun Temple (Exterior)",
        "world": {"entities": ext_entities},
    }, indent=2) + "\n", encoding="utf-8")

    (OUT / "project.json").write_text(json.dumps({
        "name": "ORCA UE4 Sun Temple",
        "version": 1,
        "language": "typescript",
        "mainScene": "Assets/Scenes/Main.mscene",
        "buildScenes": ["Assets/Scenes/Main.mscene", "Assets/Scenes/Exterior.mscene"],
        "startupScript": "Assets/Scripts/Main.ts",
        "assetMode": "all",
    }, indent=2) + "\n", encoding="utf-8")

    (OUT / "README.md").write_text(
        "# UE4 Sun Temple (NVIDIA ORCA / Epic Games 1:1)\n\n"
        f"1:1 import of Epic Games' AAA UE4 Sun Temple ({total_tris:,} triangles, {len(mesh_entries)} PBR materials, "
        f"{len(firepit_lights)} dynamic firepit PointLights, 4-cascade CSM, Cubemap IBL, SSAO, Bloom, AgX).\n\n"
        "- Press `1` / `2` / `3`: Live switch **PBR** / **Toon** / **Standard**\n"
        "- Press `C`: Cycle Colonnade / Statue Close-up / Courtyard / Ocean Balcony cameras\n"
        "- `WASD` + `Q/E` + Arrows: Free-fly through the temple\n",
        encoding="utf-8",
    )

    main_ts = f"""/// <reference path="./mengine.d.ts" />
// NVIDIA ORCA UE4 Sun Temple — Live PBR/Toon/Standard + Camera Tour
const CAM_ID = {cam_id};
const MODE_LBL = {mode_lbl};
const SWAPPABLE: Array<{{ entity: number; mesh: string; materials: {{ pbr: string; toon: string; std: string }}; cast: boolean }}> = {json.dumps(swappable)};

const PRESETS = [
  {{ eye: [-0.65, 1.35, -10.5], target: [-0.35, 1.75, -19.2] }},
  {{ eye: [0.0, 5.2, 8.8], target: [0.0, 2.8, -14.0] }},
  {{ eye: [0.0, 1.6, -24.0], target: [0.0, 1.8, -55.0] }},
  {{ eye: [5.5, 2.2, -13.5], target: [-1.5, 1.5, -18.5] }},
];

let preset = 0;
let camPos: [number, number, number] = [0.0, 5.2, 8.8];
let yaw = 0.0;
let pitch = -0.10;

function setComp(entity: number, component: string, value: unknown): void {{
  engine.pushCommandJson(JSON.stringify({{ op: 'setComponent', entity, component, value }}));
}}

function quatYXZ(y: number, p: number): [number, number, number, number] {{
  const hy = y * 0.5, hp = p * 0.5;
  const sy = Math.sin(hy), cy = Math.cos(hy), sp = Math.sin(hp), cp = Math.cos(hp);
  return [cy * sp, sy * cp, -sy * sp, cy * cp];
}}

function lookAtAngles(e: number[], t: number[]): [number, number] {{
  const dx = t[0] - e[0], dy = t[1] - e[1], dz = t[2] - e[2];
  const len = Math.hypot(dx, dy, dz) || 1;
  return [Math.atan2(-dx / len, -dz / len), Math.atan2(dy / len, Math.hypot(dx / len, dz / len) || 1e-6)];
}}

function applyMode(next: 'pbr' | 'toon' | 'std'): void {{
  for (const item of SWAPPABLE) {{
    setComp(item.entity, 'MeshRenderer', {{
      mesh: item.mesh,
      material: item.materials[next],
      cast_shadows: item.cast,
      receive_shadows: true,
    }});
  }}
  const label = next === 'pbr'
    ? 'UE4 SUN TEMPLE · PBR (Multi-Scatter + CSM + Firepits)'
    : next === 'toon'
    ? 'UE4 SUN TEMPLE · TOON / CEL SHADING'
    : 'UE4 SUN TEMPLE · STANDARD (Half-Lambert + Blinn-Phong)';
  setComp(MODE_LBL, 'Text', {{ text: label, font: 'Assets/Fonts/NotoSansSC.ttf', font_size: 19, color: [1.0, 0.90, 0.66, 1.0], alignment: 'Left' }});
}}

function applyPreset(idx: number): void {{
  preset = idx % PRESETS.length;
  const p = PRESETS[preset];
  camPos = [p.eye[0], p.eye[1], p.eye[2]];
  [yaw, pitch] = lookAtAngles(p.eye, p.target);
  setComp(CAM_ID, 'Transform', {{ position: camPos, scale: [1, 1, 1], rotation: quatYXZ(yaw, pitch) }});
}}

function onSceneLoaded(): void {{
  [yaw, pitch] = lookAtAngles(PRESETS[0].eye, PRESETS[0].target);
}}

function onTick(dt: number): void {{
  const pressed = engine.input.pressedKeys || [];
  const keys = engine.input.keys || [];
  if (pressed.includes('Digit1')) applyMode('pbr');
  if (pressed.includes('Digit2')) applyMode('toon');
  if (pressed.includes('Digit3')) applyMode('std');
  if (pressed.includes('KeyC')) applyPreset(preset + 1);

  const hasMove = ['KeyW', 'KeyS', 'KeyA', 'KeyD', 'KeyQ', 'KeyE', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].some((k) => keys.includes(k));
  if (hasMove) {{
    const speed = (keys.includes('ShiftLeft') ? 16.0 : 6.5) * dt;
    const turn = 1.45 * dt;
    if (keys.includes('ArrowLeft')) yaw += turn;
    if (keys.includes('ArrowRight')) yaw -= turn;
    if (keys.includes('ArrowUp')) pitch = Math.min(1.2, pitch + turn * 0.8);
    if (keys.includes('ArrowDown')) pitch = Math.max(-1.2, pitch - turn * 0.8);
    const fx = -Math.sin(yaw) * Math.cos(pitch), fy = Math.sin(pitch), fz = -Math.cos(yaw) * Math.cos(pitch);
    const rx = Math.cos(yaw), rz = -Math.sin(yaw);
    if (keys.includes('KeyW')) {{ camPos[0] += fx * speed; camPos[1] += fy * speed; camPos[2] += fz * speed; }}
    if (keys.includes('KeyS')) {{ camPos[0] -= fx * speed; camPos[1] -= fy * speed; camPos[2] -= fz * speed; }}
    if (keys.includes('KeyD')) {{ camPos[0] += rx * speed; camPos[2] += rz * speed; }}
    if (keys.includes('KeyA')) {{ camPos[0] -= rx * speed; camPos[2] -= rz * speed; }}
    if (keys.includes('KeyE')) camPos[1] += speed;
    if (keys.includes('KeyQ')) camPos[1] -= speed;
    setComp(CAM_ID, 'Transform', {{ position: camPos, scale: [1, 1, 1], rotation: quatYXZ(yaw, pitch) }});
  }}
}}
"""
    (SCRIPTS / "Main.ts").write_text(main_ts, encoding="utf-8")
    sync_meta_files()
    print(f"[DONE] Built ORCA Sun Temple: {len(entities)} entities, {len(mesh_entries)} material batches, {total_tris:,} triangles, {min(24, len(firepit_lights))} firepit PointLights!")


if __name__ == "__main__":
    main()
