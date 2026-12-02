#!/usr/bin/env python3
"""Prepare isolated Canvas fixtures and compare normalized offscreen observations."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/canvas-text-inline-sprites"
FA = ROOT / "assets/canvas-font-assets"
EVIDENCE = ROOT / "tmp/docs-artifacts/canvas-text-inline-sprites"
MARKER = ".canvas-inline-fixture"
SPRITE_META = Path("assets/Sprites/Geometry.png.meta")
ATLAS = Path("assets/Sprites/Inline.spriteatlas.ron")
CACHE = Path("Library/Cache/sprite-atlas/generations")
SCENES = Path("assets/scenes")
LIVE_LINK_MATRIX = SCENES / "LinkMatrix.mscene.ron"
LEGACY_LINK_MATRIX = SCENES / "LinkMatrixLegacy33.mscene.ron"
CHECKPOINTS = json.loads((FIXTURE / "truth.json").read_text(encoding="utf-8"))
CASES = CHECKPOINTS["cases"]
PROFILES = CHECKPOINTS["profiles"]
SIZE_IS = ("320x180", "640x360")
SHA256 = re.compile(r"[0-9a-f]{64}")


def need(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def read(path):
    return path.read_text(encoding="utf-8")


def write(path, data):
    path.write_text(data, encoding="utf-8")


def replace(text, original, new):
    need(text.count(original) == 1, f"expected one occurrence of {original!r}")
    return text.replace(original, new)


def guarded_project(path, existing):
    project = path.resolve()
    evidence = EVIDENCE.resolve()
    need(evidence.is_relative_to(ROOT.resolve()) and project.is_relative_to(evidence) and project != evidence,
         f"project must be a child of {EVIDENCE}")
    if existing:
        need(read(project / MARKER) == "IS", "project must be an isolated IS replica")
    return project


def font_probes():
    texts = []
    for match in re.finditer(r'text: ("(?:[^"\\]|\\.)*")', read(FIXTURE / LIVE_LINK_MATRIX)):
        texts.append(json.loads(match[1]))
    for case in CASES.values():
        for step in case["steps"]:
            texts.extend(action[2] for action in step["actions"] if action[0] == "set_text")
    return {ord(char) for text in texts for char in text if ord(char) > 127}


def prepare(project, profile):
    project = guarded_project(project, existing=False)
    project.mkdir(parents=True)
    start = "InlineMixed" if profile == "IS" else "LinkMatrix"
    copy_scenes = {
        scene for case_id, case in CASES.items() if case_id.startswith(profile + "-")
        for scene in [case["scene"], *(step.get("scene", case["scene"]) for step in case["steps"])]
    }
    settings_dir = project / "ProjectSettings"
    settings_dir.mkdir()
    shutil.copyfile(FA / "ProjectSettings/FontSettings.ron", settings_dir / "FontSettings.ron")
    fonts = project / "assets/Fonts"
    fonts.mkdir(parents=True)
    for filename in ("MeTestLatin.ttf", "MeTestCjk.ttf", "FONTS-LICENSE.txt"):
        shutil.copyfile(FA / "assets/Fonts" / filename, fonts / filename)
        if filename.endswith(".ttf"):
            shutil.copyfile(FA / "assets/Fonts" / (filename + ".meta"), fonts / (filename + ".meta"))
    if profile == "LK":
        from fontTools.ttLib import TTFont
        latin = fonts / "MeTestLatin.ttf"
        with TTFont(latin, recalcTimestamp=False) as font:
            space = font.getBestCmap()[ord(" ")]
            font["hmtx"][space] = (500, 0)
            font.save(latin)
        cjk = fonts / "MeTestCjk.ttf"
        with TTFont(cjk, recalcTimestamp=False) as font:
            glyph = font.getBestCmap()[ord("中")]
            for cmap in font["cmap"].tables:
                if cmap.isUnicode():
                    for codepoint in font_probes():
                        cmap.cmap.setdefault(codepoint, glyph)
            font.save(cjk)
    else:
        shutil.copytree(FIXTURE / "assets/Sprites", project / "assets/Sprites")

    scenes = project / SCENES
    scenes.mkdir()
    for scene in sorted(copy_scenes):
        for suffix in (".mscene.ron", ".mscene.ron.meta"):
            name = scene + suffix
            shutil.copyfile(FIXTURE / "assets/scenes" / name, scenes / name)
    write(project / "meproject.ron", read(FIXTURE / "meproject.ron").replace("InlineMixed", start))
    write(project / MARKER, profile)
    print(f"{profile} fixture: {len(copy_scenes)} scene(s), {project}")


def local_path(project, relative):
    path = project / relative
    need(path.resolve() == path, f"path must stay inside the replica without links: {relative}")
    need(path.is_relative_to(project) and ".." not in Path(relative).parts, f"invalid replica path: {relative}")
    return path


def mutate(project, operation, page):
    project = guarded_project(project, existing=True)
    sidecar = local_path(project, SPRITE_META)
    atlas = local_path(project, ATLAS)
    if operation == "repack":
        write(atlas, replace(read(atlas), "padding_px: 0", "padding_px: 2"))
        touched = atlas
    elif operation == "atlas-page":
        need(page is not None and page.is_relative_to(CACHE) and not page.is_absolute()
             and re.fullmatch(r"page-\d+\.mcook", page.name), "supply the published page relative to the replica")
        touched = local_path(project, page)
        disabled = local_path(project, page.with_suffix(".mcook.disabled"))
        need(not disabled.exists(), f"already quarantined: {disabled}")
        page_hash = digest(touched)
        touched.rename(disabled)
        print(f"atlas-page {page.as_posix()} sha256={page_hash} moved to {disabled.name}")
        return
    elif operation == "source-slice":
        text = read(sidecar)
        coin = re.findall(r'^ +\(id: 1, name: "Coin".*\n', text, re.M)
        need(len(coin) == 1, "source slice 1 must exist before removal")
        write(sidecar, replace(text, coin[0], ""))
        touched = sidecar
    elif operation == "wrong-guid":
        text = read(FIXTURE / SPRITE_META)
        write(sidecar, replace(text, "guid: ((95, 203,", "guid: ((96, 203,"))
        touched = sidecar
    else:
        if page is not None:
            need(page.is_relative_to(CACHE) and not page.is_absolute()
                 and re.fullmatch(r"page-\d+\.mcook", page.name), "supply the original replica page")
            original = local_path(project, page)
            disabled = local_path(project, page.with_suffix(".mcook.disabled"))
            need(not original.exists() or digest(original) == digest(disabled), f"published page changed: {page}")
            disabled.replace(original)
            print(f"restore {page.as_posix()} sha256={digest(original)}")
        shutil.copyfile(FIXTURE / SPRITE_META, sidecar)
        touched = sidecar
    print(f"{operation} {touched.relative_to(project).as_posix()} sha256={digest(touched)}")


def frames(report_path, checkpoint, size):
    from PIL import Image
    frame = checkpoint["frame"]
    need(SHA256.fullmatch(checkpoint["frame_sha256"]), "frame_sha256 must be a SHA-256")
    path = report_path.parent / frame
    need(digest(path) == checkpoint["frame_sha256"], f"frame fingerprint differs: {path}")
    with Image.open(path) as image:
        need(image.size == size, f"frame size {image.size} differs from target {size}")
        return image.convert("RGBA")


def sampled(image, step, scale):
    return [image.getpixel(tuple(int(value * scale) for value in sample["at"]))
            for sample in step["expect"]["pixels"]]


def pixel_match(first, second, tolerance):
    return len(first) == len(second) and all(
        abs(a - b) <= tolerance
        for actual, expected in zip(first, second)
        for a, b in zip(actual, expected, strict=True)
    )


def compare_checkpoint(actual, expected, tag):
    for field, value in expected.items():
        if field == "pixels":
            continue
        if field == "clicks":
            need(isinstance(actual.get("events"), list), f"{tag}: missing events")
            received = [event for event in actual["events"] if event["kind"] == "click"]
        else:
            need(field in actual, f"{tag}: missing {field}")
            received = actual[field]
        need(type(received) is type(value) and received == value,
             f"{tag}: {field} expected {value!r}, observed {received!r}")


def editor_session_id(value):
    # The raw report serializes the ASCII staging directory name as an OsStr.
    if isinstance(value, dict):
        need(len(value) == 1 and next(iter(value)) in {"Windows", "Unix"}, "invalid Editor Play session encoding")
        units = next(iter(value.values()))
        need(isinstance(units, list) and all(type(unit) is int and 0 <= unit < 128 for unit in units),
             "invalid Editor Play session name")
        value = bytes(units).decode("ascii")
    need(isinstance(value, str) and value, "missing Editor Play session")
    return value


def compare_report(path, kind, errors, profile_filter=None):
    report = json.loads(read(path))
    need(report.get("mode") == kind and report.get("schema_version") == 1, f"{path}: invalid mode or schema_version")
    need(re.fullmatch(r"[0-9a-f]{40}", report["candidate"]), f"{path}: candidate must be a full Git hash")
    need(SHA256.fullmatch(report["binary_sha256"]), f"{path}: binary_sha256 must be a SHA-256")
    need(report["fixture_sha256"] == digest(FIXTURE / "truth.json"), f"{path}: truth fingerprint differs")
    captures = {}
    events = {}
    checks = 0
    for case_id, case in CASES.items():
        if profile_filter is not None and not case_id.startswith(profile_filter + "-"):
            continue
        profile = PROFILES[case_id.split("-")[0]]
        for size, scale in zip(profile["sizes"], profile["logical_scale"], strict=True):
            size = tuple(size)
            resolution = f"{size[0]}x{size[1]}"
            tag = f"{kind}/{case_id}/{resolution}"
            observed = report["runs"].get(resolution, {}).get(case_id, {})
            chain = {}
            chain_sessions = {}
            sessions = set()
            button_clicks_cumulative = 0
            has_resets = any(step.get("reset_scene") for step in case["steps"])
            images = {}
            for step in case["steps"]:
                if kind == "standalone" and (resolution not in SIZE_IS or
                    (case_id not in {"IS-01", "IS-02", "IS-03", "IS-04", "IS-06"} or
                     (case_id == "IS-06" and step.get("environment") != "standalone"))):
                    continue
                if kind != "standalone" and step.get("environment") == "standalone":
                    continue
                name = step["name"]
                label = f"{tag}/{name}"
                try:
                    actual = observed[name]
                    expected = step["expect"]
                    compare_checkpoint(actual, expected, label)
                    resource_chain = step.get("resource_chain")
                    if kind == "editor" and (has_resets or resource_chain):
                        session = editor_session_id(actual["session"])
                        if step.get("reset_scene"):
                            need(session not in sessions, "reset step reused an earlier Editor Play session")
                            need(type(actual["button_clicks_before"]) is int and actual["button_clicks_before"] == 0,
                                 "parent button count was not reset before input")
                            button_clicks_cumulative += actual["button_clicks"]
                            need(type(actual["button_clicks_cumulative"]) is int and actual["button_clicks_cumulative"] == button_clicks_cumulative,
                                 f"parent button cumulative count must be {button_clicks_cumulative}")
                        sessions.add(session)
                        if resource_chain:
                            need(chain_sessions.setdefault(resource_chain, session) == session,
                                 "resource chain changed Editor Play session")
                    if "events" in actual and ("events" in expected or "clicks" in expected):
                        events[resolution, case_id, name] = actual["events"]
                    if "pixels" in expected or "same_frame_as" in step or name == "alt":
                        image = frames(path, actual, size)
                        if "pixels" in expected:
                            pixels = sampled(image, step, scale)
                            need(pixel_match(pixels, [sample["rgba"] for sample in expected["pixels"]], profile["pixel_tolerance"]),
                                 f"RGBA expected {[sample['rgba'] for sample in expected['pixels']]}, observed {pixels}")
                            captures[resolution, case_id, name] = pixels
                        if name == "alt":
                            images[name] = image
                        if "same_frame_as" in step:
                            need(image.tobytes() == images[step["same_frame_as"]].tobytes(), "alt-only edit changed pixels")
                    if resource_chain and "resource_state" in expected:
                        resource = actual["resource"]
                        need(type(resource["epoch"]) is int and resource["epoch"] >= 0, "missing runtime resource epoch")
                        need(resource["path"] and SHA256.fullmatch(resource["sha256"]), "missing resource path or fingerprint")
                        need(resource["exit_code"] == 0, "resource mutation or refresh failed")
                        need(isinstance(resource["command"], list) and resource["command"], "missing resource mutation or refresh command")
                        previous = chain.get(resource_chain)
                        if previous is not None:
                            need(resource["epoch"] > previous["epoch"], "resource epoch did not advance")
                            if name.startswith("repacked"):
                                need(resource["path"] != previous["path"], "atlas page did not change")
                        chain[resource_chain] = resource
                    checks += 1
                except (KeyError, ValueError, OSError, TypeError) as error:
                    errors.append(f"{label}: {error}")
    return report["candidate"], captures, events, checks


def capture_editor(args):
    output = guarded_project(args.output, existing=False)
    binary = args.binary.resolve(strict=True)
    need(re.fullmatch(r"[0-9a-f]{40}", args.candidate), "candidate must be a full Git hash")
    if output.exists():
        need(not (output / "editor-game").exists() and not (output / "editor-game-raw.json").exists(),
             "choose a fresh Editor Game output directory")
    command = [str(binary), "--verify-inline-sprite-game", str(output), "--nographics"]
    truth = FIXTURE / "truth.json"
    inputs = {path: digest(path) for root in (FIXTURE, FA / "assets/Fonts", FA / "ProjectSettings")
              for path in root.rglob("*") if path.is_file() and "Library" not in path.relative_to(root).parts}
    binary_sha256 = digest(binary)
    completed = subprocess.run(command, cwd=ROOT, check=False)
    report = json.loads(read(output / "editor-game-raw.json"))
    need(report["exit_code"] == completed.returncode, "Editor Game process and raw report exit codes differ")
    unchanged = all(digest(path) == sha256 for path, sha256 in inputs.items()) and digest(binary) == binary_sha256
    report.update(candidate=args.candidate, binary_sha256=binary_sha256, fixture_sha256=inputs[truth],
                  command=command, source_unchanged=unchanged,
                  inputs_sha256={path.relative_to(ROOT).as_posix(): sha256 for path, sha256 in sorted(inputs.items())})
    for cases in report["runs"].values():
        for steps in cases.values():
            for checkpoint in steps.values():
                frame = local_path(output, checkpoint["frame"])
                checkpoint["frame_sha256"] = digest(frame)
                if "resource" in checkpoint:
                    resource = checkpoint["resource"]
                    resource["sha256"] = digest(local_path(output, resource["artifact"]))
                    resource["source_sidecar_sha256"] = digest(local_path(output, resource["source_sidecar"]))
                    resource["mutation_artifacts"] = {
                        name: digest(path) for name in ("mutated-atlas.ron", "quarantined-page.mcook")
                        if (path := frame.parent / name).is_file()
                    }
    path = output / "editor.json"
    write(path, json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(f"Editor Game receipt: {path}, sha256={digest(path)}")
    need(unchanged and completed.returncode == 0, f"Editor Game exited {completed.returncode}; source unchanged={unchanged}; see {path}")
    errors = []
    _, _, _, checks = compare_report(path, "editor", errors, profile_filter="IS")
    need(not errors, "\n".join(errors[:25]))
    print(f"Editor Game {checks} IS checkpoints verified at both resolutions")


def verify(args):
    reports = [("editor", args.editor), ("player", args.player), ("standalone", args.standalone)]
    errors = []
    editor, player, standalone = [compare_report(path, kind, errors, profile_filter=args.profile) for kind, path in reports]
    need(editor[0] == player[0] == standalone[0], "report binaries came from different commits")
    for other in (player, standalone):
        for key, pixels in other[1].items():
            if key in editor[1] and key[1].startswith("IS") and not pixel_match(editor[1][key], pixels, 1):
                errors.append(f"{'/'.join(key)}: cross-runtime RGBA difference exceeds 1 LSB")
        for key, events in other[2].items():
            if key in editor[2] and editor[2][key] != events:
                errors.append(f"{'/'.join(key)}: cross-runtime event difference")
    for error in errors[:25]:
        print(error, file=sys.stderr)
    need(not errors, f"{len(errors)} observation failure(s)")
    print(f"candidate {editor[0]}: Editor {editor[3]}, Player {player[3]}, standalone {standalone[3]} checkpoints passed")


def check_inputs():
    from PIL import ImageFont
    latin = ImageFont.truetype(str(FA / "assets/Fonts/MeTestLatin.ttf"), 20)
    cjk = ImageFont.truetype(str(FA / "assets/Fonts/MeTestCjk.ttf"), 20)
    need([latin.getlength(char) for char in "A B"] == [10, 5, 10] and cjk.getlength("中") == 20,
         "FA reference advances changed")
    need(set(CASES) == {f"{prefix}-{i:02}" for prefix, count in (("IS", 6), ("LK", 10)) for i in range(1, count + 1)},
         "missing or unexpected case")
    live = read(FIXTURE / LIVE_LINK_MATRIX)
    legacy = read(FIXTURE / LEGACY_LINK_MATRIX)
    need("schema_version: 34," in live and "rich_text: true" in live and "ui_text_links: Some" in live,
         "LK live matrix requires v34 and authored rich-text links")
    need("schema_version: 33," in legacy and "Txt_LegacyLiteral" in legacy,
         "LK literal control requires the v33 matrix")
    need(CASES["LK-09"]["scene"] == LEGACY_LINK_MATRIX.name.removesuffix(".mscene.ron")
         and all(case["scene"] == LIVE_LINK_MATRIX.name.removesuffix(".mscene.ron")
                 for case_id, case in CASES.items() if case_id.startswith("LK-") and case_id != "LK-09"),
         "LK-09 must use the v33 matrix and other LK cases must use the live v34 matrix")
    need(all(step.get("reset_scene") is True for step in CASES["IS-03"]["steps"] if step["actions"]),
         "IS-03 input branches require fresh scene state")
    sidecars = list(FIXTURE.rglob("*.meta"))
    guids = set()
    for sidecar in sidecars:
        need(sidecar.with_suffix("").is_file(), f"orphan sidecar: {sidecar}")
        match = re.search(r"guid: \(\(([\d, ]+)\)\)", read(sidecar))
        need(match is not None, f"missing GUID: {sidecar}")
        guid = bytes(map(int, match[1].split(",")))
        need(len(guid) == 16 and guid not in guids, f"invalid or duplicate GUID: {sidecar}")
        guids.add(guid)
    assets = [path for path in (FIXTURE / "assets").rglob("*") if path.is_file() and path.suffix != ".meta"]
    for asset in [*assets, FIXTURE / "truth.json"]:
        need(asset.with_name(asset.name + ".meta").is_file(), f"no sidecar for {asset}")
    for case_id, case in CASES.items():
        need(len(case["steps"]) == len({step["name"] for step in case["steps"]}), f"duplicate checkpoints in {case_id}")
        for step in case["steps"]:
            scene = FIXTURE / SCENES / (step.get("scene", case["scene"]) + ".mscene.ron")
            need(scene.is_file(), f"missing scene: {scene}")
    from PIL import Image
    with Image.open(FIXTURE / SPRITE_META.with_suffix("")) as image:
        need(image.mode == "RGBA" and image.size == (17, 12), "bad geometry source")
        for y in range(12):
            for x in range(17):
                expected = (255, 0, 255, 255) if x == 16 else (0, 0, 0, 0) if 4 <= x < 12 and 3 <= y < 9 else (0, 224, 255, 255)
                need(image.getpixel((x, y)) == expected, f"bad source texel {x},{y}")
    print(f"fixture inputs: {len(CASES)} cases, {sum(len(case['steps']) for case in CASES.values())} checkpoints, "
          f"{len(sidecars)} sidecars; truth sha256={digest(FIXTURE / 'truth.json')}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check-inputs")
    setup = commands.add_parser("prepare")
    setup.add_argument("project", type=Path)
    setup.add_argument("--profile", choices=PROFILES, default="IS")
    change = commands.add_parser("mutate")
    change.add_argument("project", type=Path)
    change.add_argument("operation", choices=("repack", "atlas-page", "source-slice", "wrong-guid", "restore"))
    change.add_argument("--page", type=Path)
    capture = commands.add_parser("capture-editor")
    capture.add_argument("--binary", type=Path, required=True)
    capture.add_argument("--candidate", required=True)
    capture.add_argument("--output", type=Path, required=True)
    validate = commands.add_parser("verify")
    validate.add_argument("--profile", choices=PROFILES)
    for name in ("editor", "player", "standalone"):
        validate.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()
    try:
        if args.command == "prepare":
            prepare(args.project, args.profile)
        elif args.command == "mutate":
            mutate(args.project, args.operation, args.page)
        elif args.command == "check-inputs":
            check_inputs()
        elif args.command == "capture-editor":
            capture_editor(args)
        else:
            verify(args)
    except (OSError, TypeError, ValueError, KeyError, ImportError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
