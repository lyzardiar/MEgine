#!/usr/bin/env python3
"""Prepare the authored projects and frozen Player fixture for PE2."""

import argparse
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "crates/me-scene/tests/fixtures/platform-effector-2d"
SIDECAR = "(schema_version: 2, guid: ((106, 15, 242, 147, 44, 155, 72, 40, 181, 109, 46, 37, 150, 65, 118, 247)), importer: Scene,)"


def write_project(root, variant, extension, data):
    project = root / variant
    relative = f"assets/scenes/Main.mscene.{extension}"
    scene = project / relative
    scene.parent.mkdir(parents=True, exist_ok=True)
    scene.write_bytes(data)
    scene.with_name(scene.name + ".meta").write_text(SIDECAR + "\n", encoding="utf-8")
    (project / "meproject.ron").write_text(
        f'(name: "Platform Effector {variant}", engine_version: "2.0.0-alpha.0", template: Some(Canvas2D), startup_scene: "{relative}")\n',
        encoding="utf-8",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--legacy-writer-input-only", action="store_true", help="only prepare the input for the production v70 writer")
    args = parser.parse_args()
    legacy_path = FIXTURES / "legacy70.mscene.ron"
    legacy = legacy_path.read_bytes()
    write_project(args.output, "legacy-ron", "ron", legacy)
    if args.legacy_writer_input_only:
        return
    old_bin = legacy_path.with_suffix(".bin").read_bytes()
    if not old_bin.startswith(b"MSCENE70"):
        parser.error("legacy fixture must use the production MSCENE70 format")
    write_project(args.output, "legacy-bin", "bin", old_bin)
    current = legacy.decode("utf-8").replace("schema_version: 70", "schema_version: 73")
    write_project(args.output, "omitted", "ron", current.encode("utf-8"))
    front = current.replace("Platform Effector Legacy", "Platform Effector").replace("0.0, 12.0", "0.0, -12.0")
    front = front.replace("0.0, -1.0, 0.0", "0.0, 1.0, 0.0").replace("0.0, 3.0", "0.0, -3.0")
    anchor = "            collider_2d: Some((shape: Cuboid"
    for variant, enabled in (("disabled", "false"), ("enabled", "true")):
        component = f"            one_way_platform_2d: Some((enabled: {enabled}, local_up: (1.0, 0.0), surface_arc_deg: 90.0, max_penetration: 0.04)),\n"
        write_project(args.output, variant, "ron", front.replace(anchor, component + anchor, 1).encode("utf-8"))
    print("Prepared 5 PE2 fixtures (4 RON projects and 1 historical BIN project)")


if __name__ == "__main__":
    main()
