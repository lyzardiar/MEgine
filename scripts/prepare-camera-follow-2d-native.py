"""Stage the camera follow fixtures for the fixed Windows Editor candidate."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "assets/camera-follow-2d"
COMMIT = "feb9c189184781a14c4491ae06c2b050eabc9c2b"
EDITOR = ROOT / "target/camera-follow-feb9c18/bin/me-editor.exe"
EDITOR_HASH = "668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb"
SCENE = "scenes/Case02_BoundsClampAndCenter.mscene.ron"
SCRIPT = "Scripts/BoundsSweeper.js"
TEXTURE = "Textures/FollowMarkers.png"
POSITION_WRITE = "    ctx.setPosition("
POSITION_PROBE = ('    const qaTarget = ctx.getTransform().position;\n'
                  '    const qaCamera = ctx.getTransform(ctx.findEntityByName("Camera")).position;\n')


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def guids(text, field):
    pattern = rf"\b{field}:\s*(?:Some\()?\(\(([\d,\s]+)\)\)"
    return {bytes(int(part) for part in match.split(",")).hex() for match in re.findall(pattern, text)}


def prepare(destination, position_probe):
    if sha256(EDITOR) != EDITOR_HASH:
        raise ValueError(f"Editor SHA-256 differs from {COMMIT}")

    assets = [path for name, suffix in (("scenes", ".mscene.ron"), ("Scripts", ".js"), ("Textures", ".png"))
              for path in sorted((SOURCE / name).glob(f"*{suffix}"))]
    pairs = [(path, path.with_name(path.name + ".meta")) for path in assets]
    for _, sidecar in pairs:
        if not sidecar.is_file():
            raise ValueError(f"Missing asset sidecar: {sidecar.relative_to(SOURCE)}")

    case = (SOURCE / SCENE).read_text(encoding="utf-8")
    bindings = {}
    for path, field, importer in ((SCRIPT, "script", "Script"), (TEXTURE, "sprite", "Sprite")):
        meta = (SOURCE / (path + ".meta")).read_text(encoding="utf-8")
        bound = guids(meta, "guid")
        if (len(bound) != 1 or guids(case, f"{field}_guid") != bound or f'{field}_path: "{path}"' not in case
                or not re.search(rf"\bimporter:\s*{importer}\b", meta)):
            raise ValueError(f"Case02 asset binding differs from sidecar: {path}")
        bindings[path] = next(iter(bound))
    texture = (SOURCE / TEXTURE).read_bytes()
    if texture[:8] != b"\x89PNG\r\n\x1a\n" or texture[12:24] != b"IHDR\x00\x00\x00@\x00\x00\x00 ":
        raise ValueError("FollowMarkers.png must be a 64×32 PNG")
    marker_meta = (SOURCE / (TEXTURE + ".meta")).read_text(encoding="utf-8")
    slices = set(re.findall(r"\(id:\s*(\d+),\s*name:", marker_meta))
    if set(re.findall(r"sprite_slice_id:\s*(\d+)", case)) != {"1", "2"} or not {"1", "2"} <= slices:
        raise ValueError("Case02 requires Reticle and Ruler slices in the texture sidecar")

    probe_source = None
    if position_probe:
        original = (SOURCE / SCRIPT).read_text(encoding="utf-8")
        if original.count(POSITION_WRITE) != 1:
            raise ValueError("Expected one position setter in BoundsSweeper.js")
        probe_source = original.replace(POSITION_WRITE, POSITION_PROBE + POSITION_WRITE)

    # A nested assets directory switches the candidate to a different path policy.
    destination.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(SOURCE / "meproject.ron", destination / "meproject.ron")
    hashes = {}
    for pair in pairs:
        for source in pair:
            relative = source.relative_to(SOURCE)
            target = destination / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            digest = sha256(target)
            if digest != sha256(source):
                raise ValueError(f"Copied file differs: {relative}")
            hashes[relative.as_posix()] = digest

    receipt = {"candidate": COMMIT, "editor_sha256": EDITOR_HASH, "asset_mount": ".", "fixture": str(destination),
               "scene": SCENE, "bindings": bindings, "asset_pair_count": len(pairs), "asset_sha256": hashes}
    if probe_source is not None:
        probe_path = destination / SCRIPT
        probe_path.write_text(probe_source, encoding="utf-8", newline="\n")
        receipt["position_probe"] = {"path": SCRIPT, "original_sha256": hashes[SCRIPT],
                                     "breakpoint_line": probe_source[:probe_source.index(POSITION_WRITE)].count("\n") + 1}
        hashes[SCRIPT] = sha256(probe_path)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="new isolated project directory")
    parser.add_argument("--position-probe", action="store_true", help="expose read-only target and camera positions to DAP")
    args = parser.parse_args()
    destination = args.destination.resolve()
    if destination.is_relative_to(SOURCE):
        parser.error("destination must be outside the source fixture")
    try:
        receipt = prepare(destination, args.position_probe)
        (destination / "fixture-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print(f"Prepared {receipt['asset_pair_count']} asset/sidecar pairs at {destination}")
    print(f"Scene: {SCENE}")
    if args.position_probe:
        print(f"DAP breakpoint: {SCRIPT}:{receipt['position_probe']['breakpoint_line']}")


if __name__ == "__main__":
    main()
