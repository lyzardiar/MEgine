"""Universal Sketchfab / glTF 2.0 1:1 Showcase Importer for MEngine.

Imports any downloaded Sketchfab `.glb`, `.gltf`, or `.zip` (glTF/GLB archive)
with full 1:1 PBR materials (Albedo, Normal, ORM, Emissive, Alpha-Cutout,
Transparency, Double-Sided), centers & normalizes scale cleanly onto a studio
pedestal, and generates PBR / Toon / Standard live-switchable showcase samples.

Usage:
    python scripts/import-gltf-showcase.py <input_glb_or_zip> <sample_slug> "<Display Title>" [--default-mode pbr|toon|std]
"""
import argparse
import json
import math
import shutil
import struct
import urllib.request
import uuid
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
MAX_TEX_DIM = 2048


def mat4_from_trs(t, r, s):
    x, y, z, w = r
    xx, yy, zz = x * x, y * y, z * z
    xy, xz, yz = x * y, x * z, y * z
    wx, wy, wz = w * x, w * y, w * z
    sx, sy, sz = s
    return np.array([
        [(1 - 2 * (yy + zz)) * sx, (2 * (xy - wz)) * sy,      (2 * (xz + wy)) * sz,      t[0]],
        [(2 * (xy + wz)) * sx,     (1 - 2 * (xx + zz)) * sy,  (2 * (yz - wx)) * sz,      t[1]],
        [(2 * (xz - wy)) * sx,     (2 * (yz + wx)) * sy,      (1 - 2 * (xx + yy)) * sz,  t[2]],
        [0.0,                      0.0,                       0.0,                       1.0],
    ], dtype=np.float64)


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


def parse_glb(raw: bytes):
    magic, version, total = struct.unpack_from("<III", raw, 0)
    assert magic == 0x46546C67, "Invalid GLB"
    off = 12
    doc, bin_chunk = None, b""
    while off + 8 <= len(raw):
        clen, ctype = struct.unpack_from("<II", raw, off)
        off += 8
        chunk = raw[off:off + clen]
        off += clen
        if ctype == 0x4E4F534A:
            doc = json.loads(chunk.decode("utf-8"))
        elif ctype == 0x004E4942:
            bin_chunk = chunk
    return doc, [bin_chunk]


def read_accessor_np(doc, buffers, acc_idx: int) -> np.ndarray:
    acc = doc["accessors"][acc_idx]
    bv = doc["bufferViews"][acc["bufferView"]]
    buf = buffers[bv.get("buffer", 0)]
    dtype_map = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
    comp_map = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}
    dt = np.dtype(dtype_map[acc["componentType"]]).newbyteorder("<")
    ncomp = comp_map[acc["type"]]
    count = acc["count"]
    off = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = bv.get("byteStride")
    item_size = dt.itemsize * ncomp
    if not stride or stride == item_size:
        arr = np.frombuffer(buf, dtype=dt, count=count * ncomp, offset=off)
        return arr.reshape((count, ncomp)) if ncomp > 1 else arr
    raw = np.frombuffer(buf, dtype=np.uint8, count=count * stride, offset=off).reshape((count, stride))
    arr = np.ascontiguousarray(raw[:, :item_size]).view(dt)
    return arr.reshape((count, ncomp)) if ncomp > 1 else arr.reshape((count,))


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
        "asset": {"version": "2.0", "generator": "MEngine Sketchfab/glTF 1:1 Importer"},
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


def ensure_studio_hdri(textures_dir: Path) -> str:
    hdri_id = "studio_small_09"
    cache_hdr = ROOT / "tmp/imported-assets-cache/polyhaven" / f"{hdri_id}_2k.hdr"
    dst = textures_dir / f"{hdri_id}_2k.hdr"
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


def load_gltf_input(src_path: Path, extract_dir: Path):
    if src_path.suffix.lower() == ".zip":
        extract_dir.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(src_path, "r") as zf:
            zf.extractall(extract_dir)
        glbs = list(extract_dir.rglob("*.glb"))
        gltfs = list(extract_dir.rglob("*.gltf"))
        if glbs:
            src_path = glbs[0]
        elif gltfs:
            src_path = gltfs[0]
        else:
            raise RuntimeError(f"No .glb or .gltf found inside {src_path}")

    base_dir = src_path.parent
    if src_path.suffix.lower() == ".glb":
        doc, buffers = parse_glb(src_path.read_bytes())
    else:
        doc = json.loads(src_path.read_text(encoding="utf-8"))
        buffers = []
        for b in doc.get("buffers", []):
            uri = b.get("uri", "")
            if uri.startswith("data:"):
                import base64
                buffers.append(base64.b64decode(uri.split(",", 1)[1]))
            else:
                buffers.append((base_dir / uri).read_bytes())
    return doc, buffers, base_dir


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("input", type=Path)
    ap.add_argument("slug", type=str)
    ap.add_argument("title", type=str)
    ap.add_argument("--default-mode", choices=["pbr", "toon", "std"], default="pbr")
    args = ap.parse_args()

    out = ROOT / "samples" / args.slug
    models = out / "Assets/Models"
    textures = out / "Assets/Textures"
    materials = out / "Assets/Materials"
    scenes = out / "Assets/Scenes"
    scripts = out / "Assets/Scripts"
    fonts = out / "Assets/Fonts"
    for d in [models, textures, materials, scenes, scripts, fonts]:
        d.mkdir(parents=True, exist_ok=True)

    font_src = ROOT / "samples/frostbound-realms/Assets/Fonts/NotoSansSC.ttf"
    if font_src.exists() and not (fonts / "NotoSansSC.ttf").exists():
        shutil.copy2(font_src, fonts / "NotoSansSC.ttf")
    shutil.copy2(ROOT / "samples/types/engine.d.ts", scripts / "mengine.d.ts")

    extract_dir = ROOT / "tmp/imported-assets-cache/sketchfab" / args.slug
    doc, buffers, base_dir = load_gltf_input(args.input, extract_dir)

    # Extract & normalize all images
    img_paths = {}
    for idx, img in enumerate(doc.get("images", [])):
        im = None
        if "bufferView" in img:
            bv = doc["bufferViews"][img["bufferView"]]
            raw = buffers[bv.get("buffer", 0)][bv.get("byteOffset", 0):bv.get("byteOffset", 0) + bv["byteLength"]]
            import io
            im = Image.open(io.BytesIO(raw))
        elif "uri" in img:
            uri = img["uri"]
            if uri.startswith("data:"):
                import base64, io
                im = Image.open(io.BytesIO(base64.b64decode(uri.split(",", 1)[1])))
            else:
                p = base_dir / uri
                if p.exists():
                    im = Image.open(p)
        if im is None:
            continue
        im = im.convert("RGBA")
        w, h = im.size
        if max(w, h) > MAX_TEX_DIM:
            sc = MAX_TEX_DIM / float(max(w, h))
            im = im.resize((max(1, int(round(w * sc))), max(1, int(round(h * sc)))), Image.Resampling.LANCZOS)
        arr = np.asarray(im)
        has_alpha = int(arr[:, :, 3].min()) < 248
        ext = ".png" if has_alpha else ".jpg"
        fn = f"{args.slug}_tex_{idx:02d}{ext}"
        if has_alpha:
            im.save(textures / fn, optimize=True)
        else:
            im.convert("RGB").save(textures / fn, quality=92)
        img_paths[idx] = f"Assets/Textures/{fn}"

    def resolve_tex(tex_ref):
        if not tex_ref:
            return ""
        t = doc["textures"][tex_ref["index"]]
        return img_paths.get(t.get("source"), "")

    # Traverse scene & batch geometry by material
    buckets = {}
    nodes = doc.get("nodes", [])

    def visit(n_idx: int, parent_m: np.ndarray):
        node = nodes[n_idx]
        if "matrix" in node:
            local = np.array(node["matrix"], dtype=np.float64).reshape((4, 4)).T
        else:
            local = mat4_from_trs(
                node.get("translation", [0.0, 0.0, 0.0]),
                node.get("rotation", [0.0, 0.0, 0.0, 1.0]),
                node.get("scale", [1.0, 1.0, 1.0]),
            )
        world_m = parent_m @ local
        if "mesh" in node:
            mesh = doc["meshes"][node["mesh"]]
            lin = world_m[:3, :3]
            flip = float(np.linalg.det(lin)) < 0.0
            try:
                nrm_m = np.linalg.inv(lin).T.astype(np.float32)
            except np.linalg.LinAlgError:
                nrm_m = np.eye(3, dtype=np.float32)
            lin32 = lin.astype(np.float32)
            tr32 = world_m[:3, 3].astype(np.float32)
            for pr in mesh.get("primitives", []):
                if pr.get("mode", 4) != 4:
                    continue
                attrs = pr["attributes"]
                pos = read_accessor_np(doc, buffers, attrs["POSITION"]).astype(np.float32)
                nrm = read_accessor_np(doc, buffers, attrs["NORMAL"]).astype(np.float32) if "NORMAL" in attrs else np.tile([0.0, 1.0, 0.0], (len(pos), 1)).astype(np.float32)
                uv = read_accessor_np(doc, buffers, attrs["TEXCOORD_0"]).astype(np.float32) if "TEXCOORD_0" in attrs else np.zeros((len(pos), 2), dtype=np.float32)
                idx = read_accessor_np(doc, buffers, pr["indices"]).astype(np.uint32) if "indices" in pr else np.arange(len(pos), dtype=np.uint32)
                wp = pos @ lin32.T + tr32
                wn = nrm @ nrm_m.T
                wlen = np.linalg.norm(wn, axis=1, keepdims=True)
                wn = np.where(wlen > 1e-6, wn / np.maximum(wlen, 1e-6), np.array([[0.0, 1.0, 0.0]], dtype=np.float32))
                wi = idx.reshape(-1, 3)[:, [0, 2, 1]].reshape(-1) if flip else idx
                buckets.setdefault(pr.get("material", 0), []).append((wp, wn, uv, wi))
        for ch in node.get("children", []):
            visit(ch, world_m)

    scene_idx = doc.get("scene", 0)
    roots = doc["scenes"][scene_idx].get("nodes", []) if doc.get("scenes") else list(range(len(nodes)))
    for r in roots:
        visit(r, np.eye(4, dtype=np.float64))

    # Normalize model onto Y=0, centered at X=0,Z=0, height = 2.4m for crisp studio framing!
    all_p_sample = np.concatenate([c[0] for chunks in buckets.values() for c in chunks], axis=0)
    mn = all_p_sample.min(axis=0)
    mx = all_p_sample.max(axis=0)
    center = 0.5 * (mn + mx)
    span = float(max(mx - mn)) or 1.0
    norm_scale = 2.4 / span

    hdri_path = ensure_studio_hdri(textures)
    mats_doc = doc.get("materials", [{}])
    mesh_entries = []
    total_tris = 0

    for mat_idx, chunks in sorted(buckets.items()):
        pl, nl, ul, il = [], [], [], []
        off = 0
        for wp, wn, uv, wi in chunks:
            p_norm = (wp - np.array([center[0], mn[1], center[2]], dtype=np.float32)) * norm_scale
            pl.append(p_norm)
            nl.append(wn)
            ul.append(uv)
            il.append(wi + off)
            off += len(wp)
        all_p = np.concatenate(pl, axis=0)
        all_n = np.concatenate(nl, axis=0)
        all_u = np.concatenate(ul, axis=0)
        all_i = np.concatenate(il, axis=0)
        total_tris += len(all_i) // 3

        glb_name = f"{args.slug}_m{mat_idx:02d}.glb"
        save_glb_np(models / glb_name, all_p, all_n, all_u, all_i)

        mat = mats_doc[mat_idx] if mat_idx < len(mats_doc) else {}
        pbr = mat.get("pbrMetallicRoughness", {})
        amode = mat.get("alphaMode", "OPAQUE")
        surface = "cutout" if amode == "MASK" else ("transparent" if amode == "BLEND" else "opaque")
        emis = [float(x) for x in mat.get("emissiveFactor", [0.0, 0.0, 0.0])]
        emis_tex = resolve_tex(mat.get("emissiveTexture"))
        emis_str = float(mat.get("extensions", {}).get("KHR_materials_emissive_strength", {}).get("emissiveStrength", 1.0))
        if emis_tex and max(emis) < 0.01:
            emis = [1.0, 1.0, 1.0]
        if max(emis) > 0.05 and emis_str <= 1.0:
            emis_str = 3.2

        mat_paths = {}
        for variant, shader_name in [("pbr", "pbr"), ("toon", "toon"), ("std", "standard")]:
            fn = f"{args.slug}_m{mat_idx:02d}_{variant}.mmat"
            mmat = {
                "version": 10,
                "name": f"{mat.get('name', f'mat{mat_idx}')} ({variant})",
                "shader": shader_name,
                "surface": surface,
                "alpha_cutoff": float(mat.get("alphaCutoff", 0.45)) if surface == "cutout" else 0.5,
                "base_color": [float(x) for x in pbr.get("baseColorFactor", [1.0, 1.0, 1.0, 1.0])],
                "metallic": float(pbr.get("metallicFactor", 1.0 if pbr.get("metallicRoughnessTexture") else 0.0)),
                "roughness": float(pbr.get("roughnessFactor", 1.0 if pbr.get("metallicRoughnessTexture") else 0.55)),
                "emissive": emis,
                "emissive_strength": emis_str,
                "double_sided": bool(mat.get("doubleSided", False) or surface != "opaque"),
                "base_color_texture": resolve_tex(pbr.get("baseColorTexture")),
                "normal_texture": resolve_tex(mat.get("normalTexture")),
                "normal_scale": float(mat.get("normalTexture", {}).get("scale", 1.0)),
                "metallic_roughness_texture": resolve_tex(pbr.get("metallicRoughnessTexture")),
                "occlusion_texture": resolve_tex(mat.get("occlusionTexture")),
                "occlusion_strength": float(mat.get("occlusionTexture", {}).get("strength", 1.0)),
                "emissive_texture": emis_tex,
                "anisotropy": 8,
                "toon_steps": 3.0,
                "toon_smoothness": 0.05,
                "toon_specular_size": 0.30,
                "toon_shadow_tint": [0.24, 0.22, 0.36, 0.85],
                "toon_rim_color": [0.95, 0.90, 1.0, 0.42],
            }
            (materials / fn).write_text(json.dumps(mmat, indent=2) + "\n", encoding="utf-8")
            mat_paths[variant] = f"Assets/Materials/{fn}"

        mesh_entries.append({
            "name": mat.get("name", f"Part_{mat_idx}"),
            "mesh": f"Assets/Models/{glb_name}",
            "materials": mat_paths,
            "cast": surface != "transparent",
        })

    # Studio circular pedestal
    segs = 48
    p_verts, p_nrms, p_uvs, p_idx = [[0.0, 0.0, 0.0]], [[0.0, 1.0, 0.0]], [[0.5, 0.5]], []
    for k in range(segs):
        a = math.tau * k / segs
        p_verts.append([math.cos(a) * 4.5, 0.0, math.sin(a) * 4.5])
        p_nrms.append([0.0, 1.0, 0.0])
        p_uvs.append([0.5 + 0.5 * math.cos(a), 0.5 + 0.5 * math.sin(a)])
        p_idx.extend([0, 1 + (k + 1) % segs, 1 + k])
    save_glb_np(models / "studio_floor.glb", np.array(p_verts, np.float32), np.array(p_nrms, np.float32), np.array(p_uvs, np.float32), np.array(p_idx, np.uint32))
    (materials / "studio_floor.mmat").write_text(json.dumps({
        "version": 10, "name": "Studio Floor", "shader": "pbr", "surface": "opaque",
        "base_color": [0.10, 0.11, 0.13, 1.0], "metallic": 0.08, "roughness": 0.42,
    }, indent=2) + "\n", encoding="utf-8")

    entities, swappable = [], []

    def entity(name, components=None, parent=None):
        e = {"entity": len(entities) + 1, "name": name, "parent": parent, "siblingIndex": len(entities), "active": True, "components": components or {}}
        entities.append(e)
        return e["entity"]

    def tf(pos=(0, 0, 0), scale=(1, 1, 1), rot=(0, 0, 0, 1)):
        return {"position": list(pos), "scale": list(scale), "rotation": list(rot)}

    height_norm = float((mx[1] - mn[1]) * norm_scale)
    eye = [0.45, height_norm * 0.56, 3.35]
    target = [0.0, height_norm * 0.50, 0.0]
    cam_id = entity("Main Camera", {
        "Transform": tf(eye, rot=look_at_quat(eye, target)),
        "Camera3D": {"fov_y_degrees": 38.0, "near": 0.05, "far": 120.0, "primary": True, "clear_flags": "skybox"},
        "AudioListener": {"primary": True},
    })
    entity("Key Sun", {
        "Transform": tf([0, 12, 0], rot=look_at_quat([0, 0, 0], [-0.55, -0.58, -0.60])),
        "DirectionalLight": {"color": [1.0, 0.96, 0.90, 1.0], "intensity": 3.0, "cast_shadows": True, "shadow_strength": 0.88, "shadow_distance": 24.0, "shadow_bias": 0.0005, "shadow_normal_bias": 0.015},
    })
    entity("Rim Accent Light", {
        "Transform": tf([-2.6, 2.2, -2.4]),
        "PointLight": {"color": [0.35, 0.72, 1.0, 1.0], "intensity": 12.0, "range": 10.0},
    })
    entity("Warm Fill Light", {
        "Transform": tf([2.8, 1.6, 2.2]),
        "PointLight": {"color": [1.0, 0.82, 0.64, 1.0], "intensity": 6.0, "range": 10.0},
    })
    entity("Studio Environment", {
        "EnvironmentLight": {
            "sky_color": [0.16, 0.22, 0.34, 1.0], "equator_color": [0.22, 0.24, 0.28, 1.0], "ground_color": [0.05, 0.05, 0.06, 1.0],
            "diffuse_intensity": 0.55, "specular_intensity": 1.0, "texture": hdri_path,
            "background_enabled": True, "background_intensity": 0.45, "exposure": -0.1, "tone_mapping": True,
        }
    })
    entity("Studio Floor", {
        "Transform": tf([0, -0.002, 0]),
        "MeshRenderer": {"mesh": "Assets/Models/studio_floor.glb", "material": "Assets/Materials/studio_floor.mmat", "cast_shadows": False, "receive_shadows": True},
    })

    root_id = entity(args.title, {"Transform": tf()})
    for entry in mesh_entries:
        eid = entity(f"Model/{entry['name']}", {
            "Transform": tf(),
            "MeshRenderer": {"mesh": entry["mesh"], "material": entry["materials"][args.default_mode], "cast_shadows": entry["cast"], "receive_shadows": True},
        }, root_id)
        swappable.append({"entity": eid, "mesh": entry["mesh"], "materials": entry["materials"], "cast": entry["cast"]})

    (scenes / "Main.mscene").write_text(json.dumps({"version": 2, "name": args.title, "world": {"entities": entities}}, indent=2) + "\n", encoding="utf-8")
    (out / "project.json").write_text(json.dumps({
        "name": args.title,
        "version": 1,
        "language": "typescript",
        "mainScene": "Assets/Scenes/Main.mscene",
        "buildScenes": ["Assets/Scenes/Main.mscene"],
        "startupScript": "Assets/Scripts/Main.ts",
        "assetMode": "all",
    }, indent=2) + "\n", encoding="utf-8")
    (out / "README.md").write_text(f"# {args.title}\n\n1:1 glTF/PBR import ({total_tris:,} triangles, {len(mesh_entries)} materials). Press `1/2/3` to switch PBR / Toon / Standard, `Space` to toggle turntable.\n", encoding="utf-8")

    main_ts = f"""/// <reference path="./mengine.d.ts" />
const ROOT_ID = {root_id};
const SWAPPABLE: Array<{{ entity: number; mesh: string; materials: {{ pbr: string; toon: string; std: string }}; cast: boolean }}> = {json.dumps(swappable)};
let spin = true, angle = 0;
function setComp(entity: number, component: string, value: unknown): void {{ engine.pushCommandJson(JSON.stringify({{ op: 'setComponent', entity, component, value }})); }}
function applyMode(next: 'pbr' | 'toon' | 'std'): void {{
  for (const item of SWAPPABLE) setComp(item.entity, 'MeshRenderer', {{ mesh: item.mesh, material: item.materials[next], cast_shadows: item.cast, receive_shadows: true }});
}}
function onSceneLoaded(): void {{}}
function onTick(dt: number): void {{
  const pressed = engine.input.pressedKeys || [];
  if (pressed.includes('Digit1')) applyMode('pbr');
  if (pressed.includes('Digit2')) applyMode('toon');
  if (pressed.includes('Digit3')) applyMode('std');
  if (pressed.includes('Space')) spin = !spin;
  if (spin) {{
    angle += dt * 0.45;
    setComp(ROOT_ID, 'Transform', {{ position: [0, 0, 0], scale: [1, 1, 1], rotation: [0, Math.sin(angle * 0.5), 0, Math.cos(angle * 0.5)] }});
  }}
}}
"""
    (scripts / "Main.ts").write_text(main_ts, encoding="utf-8")

    ns = uuid.uuid5(uuid.NAMESPACE_DNS, f"mengine.showcase.{args.slug}")
    imp_map = {".glb": "model", ".png": "texture", ".jpg": "texture", ".hdr": "texture", ".mmat": "material", ".mscene": "scene", ".ts": "script", ".js": "script", ".ttf": "font"}
    for p in sorted((out / "Assets").rglob("*")):
        if p.is_file() and p.suffix != ".meta" and p.suffix.lower() in imp_map:
            rel = p.relative_to(out).as_posix()
            p.with_name(p.name + ".meta").write_text(json.dumps({"schemaVersion": 1, "guid": str(uuid.uuid5(ns, rel)), "importer": imp_map[p.suffix.lower()]}, indent=2) + "\n", encoding="utf-8")

    print(f"[DONE] Built {args.title} ({args.slug}): {len(mesh_entries)} materials, {total_tris:,} triangles.")


if __name__ == "__main__":
    main()
