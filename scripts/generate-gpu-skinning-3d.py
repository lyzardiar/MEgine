"""Reproduce the original GLB and scene fixtures for the 3D skinning acceptance run."""

import argparse
import json
import math
from pathlib import Path
import re
import struct
import uuid


ROOT = Path(__file__).resolve().parents[1] / "assets/gpu-skinning-3d"
NAMESPACE = uuid.UUID("6b169098-5987-51d8-a0aa-0bd783715d0f")


def box():
    corners = [(-0.2, -0.2), (0.2, -0.2), (0.2, 0.2), (-0.2, 0.2)]
    positions, normals, indices = [], [], []
    # Each face owns its hard-edge vertices. The sides share their elbow vertices
    # between sections, and only the two outer ends have caps.
    for edge, normal in enumerate([(0, 0, -1), (0, 1, 0), (0, 0, 1), (0, -1, 0)]):
        base = len(positions)
        for x in (0, 1, 2):
            positions.extend((x, y, z) for y, z in (corners[edge], corners[(edge + 1) % 4]))
        normals.extend([normal] * 6)
        for i in (base, base + 2):
            indices.extend((i, i + 1, i + 2, i + 1, i + 3, i + 2))
    for x, sign, triangles in [(0, -1, (0, 2, 1, 0, 3, 2)), (2, 1, (0, 1, 2, 0, 2, 3))]:
        indices.extend(len(positions) + index for index in triangles)
        positions.extend((x, y, z) for y, z in corners)
        normals.extend([(sign, 0, 0)] * 4)
    assert (len(positions), len(indices) // 3) == (32, 20)
    return positions, normals, indices


def glb(bad_weights):
    blob = bytearray()
    accessors, views = [], []

    def accessor(values, component, kind, target=None, **bounds):
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        fmt = {5123: "H", 5126: "f"}[component]
        blob.extend(bytes(-len(blob) % 4))
        offset = len(blob)
        for value in values:
            blob.extend(struct.pack("<" + fmt * width, *((value,) if width == 1 else value)))
        views.append(dict(buffer=0, byteOffset=offset, byteLength=len(blob) - offset))
        if target:
            views[-1]["target"] = target
        accessors.append(dict(bufferView=len(views) - 1, componentType=component, count=len(values), type=kind, **bounds))
        return len(accessors) - 1

    positions, normals, indices = box()
    weights = [(0.8, 0.8, 0, 0) if x == 1 and bad_weights else (1 - x / 2, x / 2, 0, 0) for x, _, _ in positions]
    attributes = dict(
        POSITION=accessor(positions, 5126, "VEC3", 34962, min=[0, -0.2, -0.2], max=[2, 0.2, 0.2]),
        NORMAL=accessor(normals, 5126, "VEC3", 34962),
        JOINTS_0=accessor([(0, 1, 0, 0)] * len(positions), 5123, "VEC4", 34962),
        WEIGHTS_0=accessor(weights, 5126, "VEC4", 34962),
    )
    triangles = accessor(indices, 5123, "SCALAR", 34963)
    inverse_bind = accessor([(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, 0, 0, 1) for x in (0, -1)], 5126, "MAT4")
    times = accessor([0, 0.5, 1], 5126, "SCALAR", min=[0], max=[1])
    identity = (0, 0, 0, 1)
    rest = accessor([identity] * 3, 5126, "VEC4")
    bend = accessor([identity, (0, 0, math.sqrt(0.5), math.sqrt(0.5)), identity], 5126, "VEC4")
    animations = [
        dict(name=name, samplers=[dict(input=times, output=output, interpolation="LINEAR") for output in (rest, tip)],
             channels=[dict(sampler=i, target=dict(node=node, path="rotation")) for i, node in enumerate((1, 2))])
        for name, tip in [("Rest", rest), ("Bend90", bend)]
    ]
    blob.extend(bytes(-len(blob) % 4))
    model = dict(
        asset=dict(version="2.0", generator="MEngine generate-gpu-skinning-3d.py"), scene=0, scenes=[dict(nodes=[0, 1])],
        nodes=[dict(name="TwoJointBar", mesh=0, skin=0), dict(name="Root", children=[2]), dict(name="Tip", translation=[1, 0, 0])],
        meshes=[dict(name="TwoJointBar", primitives=[dict(attributes=attributes, indices=triangles)])],
        skins=[dict(name="BarRig", inverseBindMatrices=inverse_bind, skeleton=1, joints=[1, 2])],
        animations=animations, accessors=accessors, bufferViews=views, buffers=[dict(byteLength=len(blob))],
    )
    header = json.dumps(model, separators=(",", ":"), ensure_ascii=True).encode("ascii")
    header += b" " * (-len(header) % 4)
    return (struct.pack("<4sII", b"glTF", 2, 28 + len(header) + len(blob))
            + struct.pack("<I4s", len(header), b"JSON") + header + struct.pack("<I4s", len(blob), b"BIN\0") + blob)


def guid_ron(guid):
    return "((" + ", ".join(str(byte) for byte in guid.bytes) + "))"


def meta(relative, scene):
    path = ROOT / (relative + ".meta")
    if path.is_file():
        content = path.read_bytes()
        if content.lstrip().startswith(b"{"):
            guid = uuid.UUID(json.loads(content)["guid"])
        else:
            match = re.search(rb"\bguid:\s*\(\(\s*([0-9,\s]+?)\s*\)\)", content)
            if match is None:
                raise ValueError(f"Invalid GUID in {path}")
            guid = uuid.UUID(bytes=bytes(int(part) for part in match[1].split(b",") if part.strip()))
        return guid, content
    guid = uuid.uuid5(NAMESPACE, relative)
    if scene:
        content = f"(\n    schema_version: 2,\n    guid: {guid_ron(guid)},\n    importer: Scene,\n)\n"
    else:
        content = json.dumps(dict(schemaVersion=1, guid=str(guid), importer="model"), indent=2) + "\n"
    return guid, content.encode()


def scene(name, model, guid, invalid):
    def pitch(y, z):
        angle = math.atan2(y, z)
        return (math.sin(angle / 2), 0.0, 0.0, math.cos(angle / 2))

    def entity(id_, name, tag, xyz, fields, rotation=(0.0, 0.0, 0.0, 1.0), scale=(1.0, 1.0, 1.0)):
        return (f'        (stable_id: {id_}, name: "{name}", tag: "{tag}", parent_id: None,\n'
                f'         translation: {xyz}, rotation: {rotation}, scale: {scale},\n'
                f'         {fields}),\n')

    def mesh(id_, color, shadows):
        return (f"mesh: Some((mesh_id: {id_}, base_color: {color}, metallic: 0.0, roughness: 0.9, "
                f"emissive: (0.0, 0.0, 0.0), shading_model: 0, cast_shadows: {shadows}, receive_shadows: true)),")

    def arm(id_, name, x, color, clip):
        skin = (f'skinned_mesh_3d: Some((enabled: true, model_guid: Some({guid_ron(guid)}), '
                f'model_path: "assets/gpu-skinning-3d/{model}", skin_index: 0, clip_name: "{clip}", '
                'playing: true, looping: true, speed: 1.0, initial_time: 0.0))')
        return entity(id_, name, "Untagged", (x, 0.2, 0.0), mesh(4294967295, color, 1) + "\n         " + skin)

    entities = entity(1, "MainCamera", "camera", (0.0, 3.2, 5.2),
                      "camera: Some((fov_y_degrees: 45.0, near: 0.05, far: 50.0, clear_color: (0.06, 0.08, 0.12, 1.0), active: true))",
                      pitch(-3.4, 5.6))
    entities += entity(2, "Sun", "light", (0.0, 0.0, 0.0),
                       "dir_light: Some((color: (1.0, 1.0, 1.0), intensity: 3.2, cast_shadows: true))", pitch(-0.8, 0.6))
    entities += entity(3, "Ground", "geometry", (0.0, -1.0, 0.0), mesh(2, (0.75, 0.75, 0.75, 1.0), 0))
    if invalid:
        entities += arm(4, "Arm_Invalid", 0.5, (0.15, 0.75, 0.90, 1.0), "Bend90")
    else:
        entities += arm(4, "Arm_Rest", -2.5, (0.90, 0.15, 0.15, 1.0), "Rest")
        entities += arm(5, "Arm_Bent", 0.5, (0.15, 0.75, 0.90, 1.0), "Bend90")
    return f'(\n    schema_version: 21,\n    name: "{name}",\n    entities: [\n{entities}    ],\n)\n'.encode()


def fixtures():
    for name, invalid in [("MultiInstance", False), ("InvalidWeights", True)]:
        model = "Models/InvalidWeightsBar.glb" if invalid else "Models/TwoJointBar.glb"
        document = f"scenes/{name}.mscene.ron"
        guid, model_meta = meta(model, False)
        yield model, glb(invalid)
        yield model + ".meta", model_meta
        yield document, scene(name, model, guid, invalid)
        yield document + ".meta", meta(document, True)[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare generated bytes with the checked-in fixture")
    options = parser.parse_args()
    files = list(fixtures())
    for relative, content in files:
        path = ROOT / relative
        if options.check:
            if not path.is_file() or path.read_bytes() != content:
                raise SystemExit(f"Generated bytes differ: {path}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
    print(f"GPU Skinning 3D: {len(files)} deterministic files, 32 vertices / 20 triangles per GLB; {ROOT}")


if __name__ == "__main__":
    main()
