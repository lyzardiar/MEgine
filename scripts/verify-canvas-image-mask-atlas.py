"""Verify zero-padding Linear atlas Cook, runtime binding and edge sampling."""

from argparse import ArgumentParser
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from uuid import UUID
from zipfile import ZipFile
import json
import os
import re
import subprocess
import sys

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/canvas-image-mask")
ATLAS = PACK / "MaskUiAtlas.spriteatlas.ron"
SHEET = PACK / "Textures/mask_sheet.png"
SCENE = Path("assets/AtlasEdgeProbe.mscene.ron")
FIXTURE = "417b4afb39c5002bdbc0d087a9a5ffa55f7e4e91"
SIZE = (768, 288)
BACKGROUND = (24, 28, 36, 255)
AMBER = (255, 200, 0, 255)
MAGENTA = (255, 0, 255, 255)
CYAN = (0, 220, 255, 255)


def check(condition, message):
    if not condition:
        raise ValueError(message)


def extract_fixture(ref, project):
    source = subprocess.check_output(["git", "archive", "--format=zip", ref, "--", PACK.as_posix()], cwd=ROOT)
    with ZipFile(BytesIO(source)) as archive:
        archive.extractall(project)


def read_guid(asset):
    sidecar = asset.with_name(asset.name + ".meta")
    match = re.search(r"\bguid: (\(\(([0-9, ]+)\)\))", sidecar.read_text(encoding="utf-8"))
    check(match, f"{sidecar}: missing GUID")
    return match[1], str(UUID(bytes=bytes(map(int, match[2].split(",")))))


def make_probe(project, source_guid):
    camera = "camera: Some((projection: Orthographic, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: (0.09411765, 0.10980392, 0.14117647, 1.0), active: true))"
    canvas = ("rect_transform: Some((anchor_min: (0.0, 0.0), anchor_max: (1.0, 1.0), pivot: (0.0, 1.0), size_delta: (0.0, 0.0))), "
              "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1.0))")
    entities = [(1, "Camera", "None", 10, camera), (2, "Canvas", "None", 0, canvas)]
    for slice_id, (name, x, w) in enumerate((("RingFrame", 16, 256), ("BleedNeighbor", 288, 128), ("DiamondMask", 432, 256)), 1):
        rect = ("rect_transform: Some((anchor_min: (0.0, 1.0), anchor_max: (0.0, 1.0), pivot: (0.0, 1.0), "
                f"anchored_position: ({x}, -16), size_delta: ({w}, 256)))")
        image = f'ui_image: Some((sprite_guid: Some({source_guid}), sprite_path: "{SHEET.as_posix()}", sprite_slice_id: {slice_id}))'
        entities.append((slice_id + 2, name, "Some(2)", 0, f"{rect}, {image}"))
    rows = [
        f'(stable_id: {entity}, name: "{name}", tag: "", parent_id: {parent}, sibling_index: {entity}, '
        f'translation: (0.0, 0.0, {z}), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), {components}),'
        for entity, name, parent, z, components in entities
    ]
    (project / SCENE).write_text('(schema_version: 30, name: "Atlas edge probe", entities: [\n' + "\n".join(rows) + "\n])\n", encoding="utf-8")


def run(command, log, commands, env=None):
    command = list(map(str, command))
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            encoding="utf-8", errors="replace", timeout=60)
    output = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", result.stdout)
    log.write_text(output, encoding="utf-8")
    commands.append({"argv": command, "exit": result.returncode, "log": log.name})
    check(result.returncode == 0, f"{log.name}: command exited {result.returncode}")
    return output


def bindings(output, source_guid, atlas_guid):
    rows = re.findall(r"Sprite atlas binding\s+source_guid=(\S+) slice=(\d+) atlas=(\S+) page=(\d+) slot=(\d+) rect=\[([0-9, ]+)\]", output)
    found = {int(slice_id): (int(page), int(slot), tuple(map(int, rect.split(","))))
             for source, slice_id, atlas, page, slot, rect in rows if source == source_guid and atlas == atlas_guid}
    check(set(found) == {1, 2, 3}, f"expected three atlas-backed slices, got {found}")
    check(len({(page, slot) for page, slot, _ in found.values()}) == 1, "slices did not share one actual atlas texture")
    check(not re.search(rf"Sprite source binding\s+source_guid={source_guid}\b", output), "runtime fell back to source texture")
    return found


def edge_pixels(image):
    check(image.size == SIZE, f"wrong capture size: {image.size}")
    # Magnification places the outermost screen pixels between a source edge and its texel center.
    points = {
        (271, 144): AMBER, (80, 271): AMBER, (288, 144): MAGENTA, (415, 144): MAGENTA,
        (560, 16): BACKGROUND, (560, 17): BACKGROUND, (432, 144): BACKGROUND,
        (559, 144): CYAN, (687, 144): BACKGROUND,
    }
    for point, expected in points.items():
        actual = image.getpixel(point)
        check(actual == expected, f"{point}: got {actual}, expected {expected}")
    return {f"{x},{y}": rgba for (x, y), rgba in points.items()}


def verify_padding(out, ref, cli, player, padding, commands):
    project = out / f"pad-{padding}"
    extract_fixture(ref, project)
    atlas_file = project / ATLAS
    if padding:
        original = atlas_file.read_bytes()
        check(original.count(b"padding_px: 0,") == 1, "fixture does not specify exactly one zero-padding setting")
        atlas_file.write_bytes(original.replace(b"padding_px: 0,", f"padding_px: {padding},".encode()))
    source_ron, source_guid = read_guid(project / SHEET)
    _, atlas_guid = read_guid(atlas_file)
    cook = run([cli, "cook", project], out / f"cook-{padding}.log", commands)
    check("Sprite Atlas catalog: 1 atlas(es), 1 page(s)" in cook, "Cook did not publish one atlas page")

    make_probe(project, source_ron)
    capture = out / f"edges-{padding}.png"
    env = dict(os.environ, RUST_LOG="info,me_render::sprite_assets=debug")
    output = run([player, "--project", project, "--scene", SCENE, "--width", SIZE[0], "--height", SIZE[1],
                  "--frames", 0, "--headless-capture", capture], out / f"player-{padding}.log", commands, env)
    regions = bindings(output, source_guid, atlas_guid)
    _, _, ring = regions[1]
    _, _, neighbor = regions[2]
    _, _, diamond = regions[3]
    check(tuple(r[2:] for r in (ring, neighbor, diamond)) == ((128, 128), (64, 128), (64, 64)), "baked content sizes differ")
    check(ring[0] + ring[2] + 2 * padding == neighbor[0] and ring[1] == neighbor[1],
          f"unexpected ring-to-magenta packing for {padding} px: {regions}")
    if padding == 0:
        check(ring[1] + ring[3] == diamond[1] and ring[0] <= diamond[0] and diamond[0] + diamond[2] <= ring[0] + ring[2],
              f"opaque RingFrame must touch DiamondMask top edge to stress alpha sampling: {regions}")
    with Image.open(capture) as loaded:
        image = loaded.convert("RGBA")
    return image.tobytes(), {"atlas_guid": atlas_guid, "source_guid": source_guid, "bindings": regions,
                             "pixel_probes": edge_pixels(image), "rgba_sha256": sha256(image.tobytes()).hexdigest()}


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--fixture-ref", default=FIXTURE)
    parser.add_argument("--out", type=Path, default=ROOT / "tmp/docs-artifacts/canvas-image-mask/atlas")
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    cli, player = args.cli.resolve(), args.player.resolve()
    receipt = {"fixture": args.fixture_ref, "commands": [], "variants": {}}
    exit_code = 1
    try:
        receipt["binaries"] = {path.name: sha256(path.read_bytes()).hexdigest() for path in (cli, player)}
        baseline = None
        for pad in (0, 2, 8):
            pixels, evidence = verify_padding(out, args.fixture_ref, cli, player, pad, receipt["commands"])
            receipt["variants"][str(pad)] = evidence
            if baseline is None:
                baseline = pixels
            check(pixels == baseline, f"{pad} px control differs from the zero-padding capture")
        exit_code = 0
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        receipt["failure"] = str(error)
        print(error, file=sys.stderr)
    finally:
        receipt["exit"] = exit_code
        (out / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    print(f"atlas verifier exit={exit_code}, receipt={out / 'receipt.json'}")
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
