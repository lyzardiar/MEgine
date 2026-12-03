#!/usr/bin/env python3
"""Check the static LOD camera and mesh inputs, with optional mesh regeneration."""

import argparse
import hashlib
import json
import math
import struct
import uuid
from pathlib import Path


FIXTURE = Path(__file__).resolve().parents[1] / "assets/static-mesh-lod-group"
GRIDS = ((5, 2), (2, 2), (1, 1))


def make_glb(name, columns, rows):
    positions, normals, uvs, tangents, indices = [], [], [], [], []
    # For each signed face, U × V points out of the cube.
    for axis in range(3):
        for sign in (1, -1):
            u, v = (axis + 1) % 3, (axis + 2) % 3
            base = len(positions)
            for row in range(rows + 1):
                for column in range(columns + 1):
                    point, normal, tangent = [0.0] * 3, [0.0] * 3, [0.0] * 3
                    point[axis], point[u], point[v] = sign * 0.5, column / columns - 0.5, sign * (row / rows - 0.5)
                    normal[axis], tangent[u] = sign, 1.0
                    positions.append(point)
                    normals.append(normal)
                    uvs.append((column / columns, row / rows))
                    tangents.append((*tangent, 1.0))
            for row in range(rows):
                for column in range(columns):
                    a = base + row * (columns + 1) + column
                    b = a + 1
                    c = a + columns + 1
                    d = c + 1
                    indices.extend((a, b, c, b, d, c))

    streams = [(values, "f", 5126, kind, 34962) for values, kind in
               zip((positions, normals, uvs, tangents), ("VEC3", "VEC3", "VEC2", "VEC4"))]
    streams.append(([(index,) for index in indices], "I", 5125, "SCALAR", 34963))
    buffer, views, accessors = bytearray(), [], []
    for values, fmt, component, kind, target in streams:
        payload = b"".join(struct.pack("<" + fmt * len(value), *value) for value in values)
        views.append(dict(buffer=0, byteOffset=len(buffer), byteLength=len(payload), target=target))
        accessors.append(dict(bufferView=len(views) - 1, componentType=component, count=len(values), type=kind))
        buffer.extend(payload)
    accessors[0].update(min=[-0.5] * 3, max=[0.5] * 3)
    accessors[4].update(min=[0], max=[len(positions) - 1])
    doc = {
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}], "materials": [{"alphaMode": "OPAQUE"}],
        "meshes": [{"name": name, "primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2, "TANGENT": 3},
            "indices": 4, "mode": 4, "material": 0,
        }]}],
        "buffers": [{"byteLength": len(buffer)}], "bufferViews": views, "accessors": accessors,
    }
    contents = json.dumps(doc, separators=(",", ":")).encode()
    contents += b" " * (-len(contents) % 4)
    glb = struct.pack("<4sII", b"glTF", 2, 28 + len(contents) + len(buffer))
    glb += struct.pack("<I4s", len(contents), b"JSON") + contents
    glb += struct.pack("<I4s", len(buffer), b"BIN\0") + buffer
    return glb, len(indices), hashlib.sha256(payload).hexdigest()


def check_camera(script):
    group, camera = script["group"], script["camera_defaults"]
    for case in script["cases"]:
        for frame_number, frame in enumerate(case["frames"], 1):
            for row in frame:
                sample = dict(zip(case["columns"], row, strict=True))
                target = sample.get("target", case.get("target"))
                projection = script["targets"][target]
                width, height = sample.get("viewport", camera["viewport"])
                depth = sample["depth"]
                half_height = sample.get("half_height")
                scale = sample.get("scale", group["scale"])
                radius = group["local_diameter"] * max(map(abs, scale)) / 2
                x, y, _ = case.get("group_translation", group["translation"])
                coverage, level, forward, shadow = None, None, 0, 0
                if width and height:
                    if projection == "perspective":
                        pyy = camera["perspective_pyy"]
                        coverage = min(1, radius * pyy / max(depth, camera["near"]))
                        slopes = (width / height / pyy, 1 / pyy)
                        inside_sides = all(abs(offset) <= depth * slope + radius * math.hypot(1, slope)
                                           for offset, slope in zip((x, y), slopes))
                    else:
                        coverage = min(1, radius / half_height)
                        inside_sides = abs(x) <= half_height * width / height + radius and abs(y) <= half_height + radius
                    level = next((i for i, threshold in enumerate(group["thresholds"]) if coverage >= threshold), None)
                    if level is not None:
                        shadow = group["members"][level]["triangles"]
                        inside_depth = depth + radius >= camera["near"] and depth - radius <= camera["far"]
                        forward = shadow if inside_sides and inside_depth else 0
                expected = sample["coverage"]
                coverage_matches = coverage == expected
                if coverage is not None and expected is not None:
                    tolerance = 0 if expected in group["thresholds"] else script["coverage_tolerance"]
                    coverage_matches = abs(coverage - expected) <= tolerance
                if not coverage_matches or (level, forward, shadow) != (
                        sample["level"], sample["forward_triangles"], sample["main_shadow_triangles"]):
                    raise SystemExit(f"{case['id']} frame {frame_number} {target}: "
                                     f"calculated coverage={coverage}, level={level}, forward={forward}, main_light={shadow}")
        print(f"{case['id']} input truth: {len(case['frames'])} frames, {sum(map(len, case['frames']))} view samples")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="write fixture GLBs and sidecars")
    args = parser.parse_args()
    script = json.loads((FIXTURE / "camera-script.json").read_text(encoding="utf-8"))
    for level, grid in enumerate(GRIDS):
        name = f"CubeLOD{level}"
        glb, count, index_hash = make_glb(name, *grid)
        filename = f"{name}.glb"
        guid = uuid.uuid5(uuid.NAMESPACE_URL, f"megin://static-mesh-lod-group/assets/meshes/{filename}")
        meta = {"schemaVersion": 1, "guid": str(guid), "importer": "model"}
        member = script["group"]["members"][level]
        relative = f"assets/meshes/{filename}"
        if (member["mesh"], member["triangles"], member["index_sha256"]) != (relative, count // 3, index_hash):
            raise SystemExit(f"Camera script mesh identity, triangle count or index hash differs: {filename}")
        path = FIXTURE / relative
        for path, data in ((path, glb), (path.with_suffix(".glb.meta"), (json.dumps(meta, indent=2) + "\n").encode())):
            if args.write:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            if path.read_bytes() != data:
                raise SystemExit(f"Fixture differs from generator: {path}")
        print(f"{filename} {count // 3} tris {count} indices "
              f"glb_sha256={hashlib.sha256(glb).hexdigest()} indices_u32le_sha256={index_hash} guid={guid}")
    check_camera(script)


if __name__ == "__main__":
    main()
