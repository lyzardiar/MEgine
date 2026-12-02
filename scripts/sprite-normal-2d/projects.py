"""Isolated project mutations and assertions on published/submitted engine records."""
import hashlib
import os
from pathlib import Path
import re
import shutil

from PIL import Image
from fixture import ATLAS, GEM, IDS, NORMAL, PACK, SCATTER, SCATTER_NORMAL, SCENES, require, scene_path, sidecar

STAGES = ("scatter", "pad2", "pad8", "page-fallback")
COLOR_FALLBACK = "color-page-fallback"
DRIVER_PHASES = (
    *((stage, SCENES, None) for stage in STAGES),
    (COLOR_FALLBACK, ("FlipRotation",), None),
    ("lights-off", ("MixedOrder",), None),
    ("missing-normal", ("FlipRotation",), "flat"),
    ("mismatch-size", ("FlipRotation",), "flat"),
    ("srgb", ("FlipRotation",), "flat"),
    ("guid-heal", ("FlipRotation",), None),
    ("mirrored", ("FlipRotation",), "mirrored"),
)
CACHE = Path("Library/Cache/sprite-atlas")
LEGACY_V8 = "LightingLegacyV8.mscene.bin"


def io_path(path):
    value = str(path)
    if os.name != "nt" or value.startswith("\\\\?\\"):
        return path
    if value.startswith("\\\\"):
        return Path("\\\\?\\UNC\\" + value[2:])
    return Path("\\\\?\\" + value)


def replace(path, before, after, expected=1):
    content = path.read_text(encoding="utf-8")
    require(content.count(before) == expected, f"{path.name}: expected {expected} occurrences of {before!r}")
    path.write_text(content.replace(before, after), encoding="utf-8")


def prepare(root, output):
    projects = {}
    for phase in ("scatter", "pad2", "lights-off", "missing-normal", "mismatch-size",
                  "srgb", "guid-heal", "mirrored", "override", "fix-now", "ui"):
        project = output / phase / "project"
        shutil.copytree(root / PACK, project / PACK)
        projects[phase] = project
    flip = projects["mirrored"] / scene_path("FlipRotation")
    text = flip.read_text(encoding="utf-8")
    pattern = r'(name: "GemWest_FlipX"[^)]*\), rotation: \([^)]*\), scale: )\(1\.0, 1\.0, 1\.0\)'
    text, count = re.subn(pattern, r"\g<1>(-1.0, 1.0, 1.0)", text)
    require(count == 1, "negative scale variant did not match the west gem")
    flip.write_text(text, encoding="utf-8")
    replace(projects["lights-off"] / scene_path("MixedOrder"), "light_2d: Some((enabled: true", "light_2d: Some((enabled: false", 2)
    (projects["missing-normal"] / PACK / NORMAL).unlink()
    for phase in ("mismatch-size", "override"):
        Image.new("RGBA", (32, 16), (255, 0, 128, 255)).save(projects[phase] / PACK / NORMAL)
    for phase in ("srgb", "fix-now"):
        replace(sidecar(projects[phase] / PACK / NORMAL), "srgb: false", "srgb: true")
    source = projects["guid-heal"] / PACK / NORMAL
    renamed = source.with_name("BevelGem_renamed_n.png")
    source.rename(renamed)
    sidecar(source).rename(sidecar(renamed))


def prepare_legacy(root, output):
    cases = {
        "legacy-light": (Path("assets/lighting-2d-mvp/scenes/Main.mscene.ron"), (320, 180)),
        "legacy-atlas": (Path("assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron"), (1280, 720)),
    }
    project = output / "legacy" / "project"
    for pack in ("assets/lighting-2d-mvp", "assets/sprite-atlas-pixel-perfect"):
        shutil.copytree(root / pack, project / pack)
    old_binary = (root / "crates/me-scene/tests/fixtures/lighting-legacy-v8.bin").read_bytes()
    require(old_binary.startswith(b"MSCENE08"), "fixed first-edition compatibility archive is not MSCENE08")
    (project / "assets/lighting-2d-mvp/scenes" / LEGACY_V8).write_bytes(old_binary)
    return project, cases


def active_atlas(project):
    root = project / CACHE
    catalog = (root / "catalog.ron").read_text(encoding="utf-8")
    generations = re.findall(r'\bgeneration:\s*"([^"]+)"', catalog)
    require(len(generations) == 1, f"{project.parent.name}: expected exactly one published atlas generation")
    directory = (root / "generations" / generations[0]).resolve()
    require(directory.parent == (root / "generations").resolve(), "published atlas generation is outside cache")
    return directory


def check_atlas(project, pad, *, missing_page=None, previous=None):
    directory = active_atlas(project)
    manifest_path = directory / "manifest.ron"
    manifest = manifest_path.read_text(encoding="utf-8")
    pages = re.findall(r"page_index:\s*(\d+),\s*width:\s*(\d+),\s*height:\s*(\d+),\s*srgb:\s*(true|false)", manifest)
    require(len(pages) == 2 and [(i, srgb) for i, _, _, srgb in pages] == [("0", "true"), ("1", "false")],
            f"atlas requires page 00 sRGB and page 01 Linear, got {pages}")
    entries = {}
    sections = manifest.split("entries:", 1)
    require(len(sections) == 2, "missing atlas entries")
    for raw_guid, slot, x, y, w, h in re.findall(
            r"guid:\s*\(\(([\d,\s]+)\)\),\s*slice_id:\s*0\s*,?\s*\),\s*page_index:\s*(\d+),\s*"
            r"content_rect_px:\s*\(\s*(\d+),\s*(\d+),\s*(\d+),\s*(\d+)\s*\)", sections[1]):
        guid = tuple(map(int, re.findall(r"\d+", raw_guid)))
        entries[guid] = (int(slot), int(x), int(y), int(w), int(h))
    for asset, slot in ((GEM, 0), (NORMAL, 1)):
        location = entries.get(IDS[asset])
        require(location == (slot, pad, pad, 64, 64), f"{asset} packed region {location}, expected page {slot} at padding {pad}")
    require(IDS[SCATTER] not in entries and IDS[SCATTER_NORMAL] not in entries, "scatter assets leaked into atlas")
    payloads = ("page-00.mcook", "page-01.mcook")
    present = [name for index, name in enumerate(payloads) if index != missing_page]
    require(all((directory / name).is_file() == (name in present) for name in payloads),
            "packed color/Linear page presence differs from requested stage")
    generation = directory.name
    if previous is not None:
        old = active_atlas(previous)
        if missing_page is not None:
            require(old.name == generation, "fallback changed the active generation")
            for relative in ("manifest.ron", *present):
                require((old / relative).read_bytes() == (directory / relative).read_bytes(), f"fallback changed {relative}")
            require((previous / CACHE / "catalog.ron").read_bytes() == (project / CACHE / "catalog.ron").read_bytes(),
                    "fallback changed published catalog")
        else:
            require(old.name != generation, "pad8 reused the pad2 generation")
    return {"padding_px": pad, "page_formats": ["sRGB", "Linear"], "generation": generation, "missing_page": missing_page,
            "page_sha256": {name: hashlib.sha256((directory / name).read_bytes()).hexdigest() for name in present}}


def source_events(report):
    return re.split(r"\bevent_id:\s*\d+", report)[1:]


def check_draws(scene, report):
    if scene == "ScaleAndShadow":
        draws = len(re.findall(r'\bpipeline_label:\s*"light_2d_shadow_stencil"', report))
        require(draws > 0, "Player has no submitted hard-shadow stencil draw")
        return {"shadow_draws": draws}
    if scene.startswith("legacy-"):
        if scene == "legacy-light":
            require('pass_label: "lightmap_2d"' in report, "legacy lighting did not submit a flat lightmap pass")
        require(not re.search(r'(?i)lightmap_2d[^"\n]*(directional|mrt|basis)', report), "legacy frame advertised a directional lightmap")
        return {"lightmap_passes": report.count('pass_label: "lightmap_2d"')}
    if scene != "MixedOrder":
        return {}
    expected = ((100, 0), (100, 1), (100, 2), (200, 0), "HUD")
    seen, world, overlay = [], [], []
    for event in source_events(report):
        pass_id = re.search(r"\bpass_index:\s*(\d+)", event)
        submit_id = re.search(r"\bsubmit_index:\s*(\d+)", event)
        if pass_id is None or submit_id is None:
            continue
        location = (int(submit_id[1]), int(pass_id[1]))
        sources = re.search(r"\bquad_sources:\s*\[(.*?)\]", event, re.S)
        if sources is None:
            continue
        for span in re.split(r"\binstances:\s*\(", sources[1])[1:]:
            key = re.search(r"\bsprite_sort_key:\s*Some\(\(\s*(-?\d+),\s*(-?\d+),", span)
            if key:
                value = (int(key[1]), int(key[2]))
                world.append(location)
            elif re.search(r'\bkind:\s*"Glyph"', span):
                value = "HUD"
                overlay.append(location)
            else:
                continue
            if not seen or seen[-1] != value:
                seen.append(value)
    require(tuple(seen) == expected, f"actual Player draw order {seen}, expected {expected}")
    require(len(set(world)) == 1 and all(location > world[0] for location in overlay),
            f"Player split the world stream or failed overlay separation: world={set(world)}, HUD={set(overlay)}")
    return {"submitted_order": ["BottomNormalGem", "MidTranslucentFlat", "TopNormalGem", "TopUnlitBadge", "HudTitleText"],
            "world_submit_pass": world[0], "overlay_submit_pass": overlay[0]}
