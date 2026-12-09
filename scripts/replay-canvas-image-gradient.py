"""Run the shared gradient fixture with frozen Editor, Player and CLI binaries."""
import argparse
import hashlib
import importlib
import json
import os
import re
import shutil
import struct
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "assets/canvas-image-gradient"
OUT = ROOT / "tmp/docs-artifacts/task_641bd2c9"
ROUTES = ("editor-game", "player-source", "player-cook", "scene", "inspector-320", "inspector-200")
ORACLE_ROUTES = {"editor-game": "editor_source", "editor-cook": "editor_cook", "player-source": "player_source", "player-cook": "player_cook", "scene": "scene"}


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def fingerprint(root):
    if os.name == "nt":
        # Cooked atlas generations can exceed MAX_PATH in a managed worktree.
        absolute = str(root.resolve())
        if not absolute.startswith("\\\\?\\"):
            prefix = "\\\\?\\UNC\\" if absolute.startswith("\\\\") else "\\\\?\\"
            absolute = prefix + absolute.removeprefix("\\\\")
        root = Path(absolute)
    entries = {file.relative_to(root).as_posix(): sha(file) for file in sorted(root.rglob("*"))
               if file.is_file() and file.suffix.lower() not in (".exe", ".pdb")}
    return {"sha256": hashlib.sha256(json.dumps(entries, sort_keys=True).encode()).hexdigest(), "files": entries}


def validate_sample_references(pack, assets):
    path = "assets/Samples.png"
    sidecar = (pack / f"{path}.meta").read_text(encoding="utf-8")
    guid_field = r"\(\(([\d,]+)\)\)"
    guid = re.search(r"\bguid:" + guid_field, sidecar)[1]
    slices = set(re.findall(r"\(id:(\d+),name:", sidecar))
    atlas = pack / "assets/Samples.spriteatlas.ron"
    atlas_source = atlas.read_text(encoding="utf-8")
    if not re.search(r"\bmax_page_size:(2048|4096),", atlas_source):
        raise ValueError(f"{atlas.name}: unsupported page size")
    atlas_refs = re.findall(r'Sprite\(guid:' + guid_field + r',path:"assets/Samples\.png",slice_id:(\d+)\)', atlas_source)
    if sorted(atlas_refs) != sorted((guid, slice_id) for slice_id in ("1", "2", "3")) or slices != {"1", "2", "3"}:
        raise ValueError(f"{atlas.name}: GUID or slice IDs differ from {path}.meta")
    for scene in sorted(assets):
        if not scene.name.endswith(".mscene.ron"):
            continue
        source = scene.read_text(encoding="utf-8")
        refs = re.findall(r'sprite_guid:Some\(' + guid_field + r'\),sprite_path:"assets/Samples\.png",sprite_slice_id:(\d+)', source)
        if len(refs) != source.count(f'sprite_path:"{path}"') or any(value != guid or slice_id not in slices for value, slice_id in refs):
            raise ValueError(f"{scene.name}: GUID or slice ID differs from {path}.meta")


def validate_manifest(pack, manifest):
    if manifest["schema_version"] != 1:
        raise ValueError("unsupported fixture manifest")
    assets = {file for file in (pack / "assets").rglob("*") if file.is_file()}
    guids = set()
    for file in sorted(assets):
        if file.suffix == ".meta":
            if file.with_suffix("") not in assets:
                raise ValueError(f"sidecar has no source asset: {file.name}")
            guid = re.search(r"\bguid:\(\(([\d,]+)\)\)", file.read_text(encoding="utf-8"))
            if not guid or guid[1] in guids:
                raise ValueError(f"missing or duplicate sidecar GUID: {file.name}")
            guids.add(guid[1])
        elif Path(f"{file}.meta") not in assets:
            raise ValueError(f"missing sidecar: {file.name}")
    validate_sample_references(pack, assets)
    scene_route = manifest["scene_route"]
    if scene_route["case"] not in manifest["cases"] or pack / scene_route["scene"] not in assets:
        raise ValueError("missing Scene parity fixture")
    for name, case in manifest["cases"].items():
        if not re.fullmatch(r"[a-z0-9-]+", name):
            raise ValueError(f"invalid fixture name {name}")
        for key in ("scene", "replay"):
            if not (pack / case[key]).is_file():
                raise ValueError(f"{name}: missing {case[key]}")
        scene = pack / case["scene"]
        if scene not in assets:
            raise ValueError(f"{name}: scene is outside the shared assets")
        if "archive_magic" in case and scene.read_bytes()[:8].decode() != case["archive_magic"]:
            raise ValueError(f"{name}: legacy archive magic differs")
        width, height = case["size"]
        for x, y, w, h in case["rois"].values():
            if x < 0 or y < 0 or min(w, h) <= 0 or x + w > width or y + h > height:
                raise ValueError(f"{name}: ROI outside the target")
    if {case["id"] for case in manifest["cases"].values()} != {f"CIG-{n:02}" for n in range(1, 6)}:
        raise ValueError("missing CIG group")


def invoke(path, argv):
    path.mkdir(parents=True, exist_ok=True)
    log = path / "host.log"
    try:
        with log.open("wb") as stream:
            exit_code = subprocess.run(argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT, check=False).returncode
        return {"command": list(map(str, argv)), "exit": exit_code, "log": "host.log"}
    except OSError as error:
        return {"command": list(map(str, argv)), "exit": None, "log": "host.log", "error": str(error)}


def plan(root, manifest, cases, routes, binaries):
    source, cooked = root / "source", root / "cooked"
    jobs = []
    if "player-cook" in routes or "editor-cook" in routes:
        jobs.append(("package", None, [root / "tools" / binaries["cli"].name, "build", root / "cook-input", "--target", "windows", "--out", cooked]))
    scene_route = manifest["scene_route"]
    for name, case in cases.items():
        w, h = map(str, case["size"])
        scene, replay = case["scene"], source / case["replay"]
        for route in routes:
            directory = root / route / name
            if route in ("editor-game", "editor-cook") or (route == "scene" and name == scene_route["case"]):
                project = cooked if route == "editor-cook" else source
                selected = case.get("cook_scene", str(Path(scene).with_suffix(".bin"))) if route == "editor-cook" else scene
                if route == "scene":
                    selected = scene_route["scene"]
                jobs.append((route, name, [binaries["editor"], "--nographics", "--capture-canvas-image-gradient",
                                           "scene" if route == "scene" else "game", project, selected, w, h, replay, directory]))
            if route in ("player-source", "player-cook"):
                project = source if route == "player-source" else cooked
                selected = scene if route == "player-source" else case.get("cook_scene", str(Path(scene).with_suffix(".bin")))
                jobs.append((route, name, [binaries["player"], "--project", project, "--scene", selected,
                                           "--width", w, "--height", h, "--frames", "0",
                                           "--headless-capture", directory / "frame.png", "--frame-debug-capture", directory / "debug",
                                           "--no-gpu-timestamps", "--canvas-event-script", replay]))
    if any(route.startswith("inspector-") for route in routes):
        name = manifest["inspector"]["case"]
        jobs.append(("inspector", name, [binaries["editor"], "--nographics", "--verify-canvas-image-gradient-authoring",
                                         root / "inspector" / name, "--capture"]))
    return jobs


def inspect_frame(directory, route, case, expected_backend):
    png = directory / "frame.png"
    with png.open("rb") as stream:
        header = stream.read(26)
    if header[:8] != b"\x89PNG\r\n\x1a\n" or header[24:26] != b"\x08\x06":
        raise ValueError("capture did not produce an RGBA8 PNG")
    size = list(struct.unpack("!II", header[16:24]))
    if size != case["size"]:
        raise ValueError(f"capture size {size} differs from {case['size']}")
    frame = 0 if route == "scene" else case["frame"]
    if route in ("editor-game", "editor-cook", "scene"):
        host = read_json(directory / "host.json")
        backend = host["backend"]
        if host["frame"] != frame:
            raise ValueError(f"Editor reported frame {host['frame']}, expected {frame}")
        template = "template.ron" if route != "scene" else None
        events = host["events"]
    else:
        template = "debug/report.ron"
        template_report = (directory / template).read_text(encoding="utf-8")
        backend = re.search(r'\bbackend:\s*"([^"]+)"', template_report)
        if not backend:
            raise ValueError("Player debugger omitted backend")
        backend = backend[1]
        log = (directory / "host.log").read_text(encoding="utf-8", errors="replace").splitlines()
        steps = [int(line.split("index=", 1)[1].split()[0]) for line in log if line.startswith("Canvas step: index=")]
        if not steps or steps[-1] != frame:
            raise ValueError(f"Player reported frames {steps}, expected terminal frame {frame}")
        events = [json.loads(line.removeprefix("Canvas stack: ")) for line in log if line.startswith("Canvas stack: ")]
    if expected_backend and backend.lower() != expected_backend.lower():
        raise ValueError(f"backend {backend} differs from selected {expected_backend}")
    if template and not (directory / template).is_file():
        raise ValueError(f"missing production template trace {template}")
    expected_clicks = case.get("click_receivers")
    pointer = [event for step in events for event in step["pointer"]] if expected_clicks else []
    clicks = [event["button_click"]["entity"]["name"] for event in pointer if event["button_click"]]
    cancels = [event["cancel_reason"] for event in pointer if event.get("cancel_reason")]
    return {"png": "frame.png", "png_sha256": sha(png), "size": size, "frame": frame, "backend": backend,
            "template": template, "events": events, "rois": case["rois"],
            **({"pointer_verdict": {"clicks": clicks, "expected": expected_clicks, "cancels": cancels,
                                     "pass": clicks == expected_clicks and not cancels}} if expected_clicks else {}),
            **({"archive": "archive.json"} if (directory / "archive.json").is_file() else {})}


def oracle_probes(case, row, routes):
    rois = row["rois"]
    if case in ("opaque", "alpha"):
        return [dict(name=name, kind=case, roi=roi, direction=name.split("-")[1], reverse=name.endswith("reverse"))
                for name, roi in rois.items()]
    fields = {
        "alpha-transparent": [("alpha", "alpha")],
        "multiply": [("multiply", "mixed"), ("white-gradient", "white"), ("white-disabled", "white")],
        "hard-clip": [("target", "hard-clip")], "shadow": [("shadow", "shadow")],
        "shadow-transparent": [("shadow", "shadow")], "outline": [("outline", "outline")],
        "effects": [("shadow", "shadow-outline")],
    }
    probes = [dict(name=name, kind=kind, roi=rois[name]) for name, kind in fields.get(case, [])]
    for probe in probes:
        if probe["kind"] == "shadow":
            probe["local"] = [4, 1]
    if case == "soft-clip" and "soft-coverage-alpha" in routes:
        probes.append(dict(name="target", kind="soft-clip", roi=rois["target"], local=[0, 0],
                           coverage_image=routes["soft-coverage-alpha"]["editor_source"]))
    return probes


def scene_parity(root, fixture, size, frames, probes):
    oracle = importlib.import_module("verify-canvas-image-linear-gradient")
    rois = oracle.verify_scene_pair(root, frames, size, probes)
    width, height = size
    aspect = width / height
    # The capture requests 0.005 world units per reference pixel of half-height.
    # Build the camera model with the same clamp as EditorState::build_scene_camera.
    requested_half_height = height * 0.005
    half_height = max(requested_half_height, 0.5)
    pixels_per_unit = height / (2 * half_height)
    canvas_ppu = fixture["canvas_pixels_per_world_unit"]
    x, y = fixture["canvas_top_left_world"]
    report = {
        "size": size,
        "frames": {route: {"path": path, "sha256": sha(root / path)} for route, path in frames.items()},
        "projection": {
            "editor_source": {"canvas": "ScreenSpaceOverlay", "camera_half_height": fixture["game_camera_half_height"],
                              "canvas_origin_px": [0, 0], "canvas_scale_px": [1, 1]},
            "scene": {"canvas": "WorldSpace", "camera_requested_half_height": requested_half_height,
                      "camera_half_height": half_height, "camera_half_width": half_height * aspect, "aspect": aspect,
                      "camera_pixels_per_world_unit": pixels_per_unit, "canvas_pixels_per_world_unit": canvas_ppu,
                      "canvas_top_left_world": [x, y], "canvas_origin_px": [width / 2 + x * pixels_per_unit, height / 2 - y * pixels_per_unit],
                      "canvas_scale_px": [pixels_per_unit / canvas_ppu] * 2},
        },
        "rois": rois,
        "failed_rois": sum(not roi["pass"] for roi in rois),
    }
    path = root / "scene-parity-report.json"
    write_json(path, report)
    return {"path": path.name, "sha256": sha(path), "rois": len(rois), "failed_rois": report["failed_rois"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for role in ("editor", "player", "cli"):
        parser.add_argument(f"--{role}", type=Path)
    parser.add_argument("--candidate", help="full Git SHA of the frozen binaries")
    parser.add_argument("--case", action="append", default=[], help="fixture name or CIG ID, repeatable")
    parser.add_argument("--route", choices=(*ROUTES, "editor-cook"), action="append", default=[])
    parser.add_argument("--backend", help="required adapter backend reported by each runtime route")
    parser.add_argument("--output-root", type=Path, default=OUT, help="parent directory for candidate evidence")
    parser.add_argument("--run-id", default="replay", help="output subdirectory within the candidate evidence directory")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--check-fixture", action="store_true")
    modes.add_argument("--plan", action="store_true")
    args = parser.parse_args()
    manifest = read_json(PACK / "manifest.json")
    validate_manifest(PACK, manifest)
    source_fingerprint = fingerprint(PACK)
    if args.check_fixture:
        print(f"{len(manifest['cases'])} fixtures; SHA256 {source_fingerprint['sha256']}")
        return 0
    if not args.candidate or not re.fullmatch(r"[0-9a-f]{40}", args.candidate):
        parser.error("--candidate requires a full lowercase Git SHA")
    groups = {case["id"] for case in manifest["cases"].values()} | set(manifest["inspector"]["ids"])
    if set(args.case) - (groups | manifest["cases"].keys()):
        parser.error("unknown --case")
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.run_id):
        parser.error("invalid --run-id")
    root = args.output_root.resolve() / args.candidate[:7] / args.run_id
    cases = {name: case for name, case in manifest["cases"].items() if not args.case or name in args.case or case["id"] in args.case}
    routes = args.route or ROUTES
    if args.case and not args.route:
        routes = ([route for route in ROUTES if not route.startswith("inspector-")] if cases else []) + (
            ["inspector-320", "inspector-200"] if set(args.case) & set(manifest["inspector"]["ids"]) else [])
    binaries = {role: (getattr(args, role) or Path(f"tmp/shared-release-candidates/{args.candidate[:7]}/me-{role}.exe")).resolve()
                for role in ("editor", "player", "cli")}
    jobs = plan(root, manifest, cases, routes, binaries)
    if args.plan:
        for route, name, argv in jobs:
            print(f"{route}/{name or 'project'} {subprocess.list2cmdline(list(map(str, argv)))}")
        return 0
    if not jobs:
        parser.error("no routes apply to the selected cases")
    required = {("cli" if route == "package" else "player" if route.startswith("player") else "editor") for route, _, _ in jobs}
    for role in required:
        if not binaries[role].is_file():
            parser.error(f"missing {role} binary: {binaries[role]}")
    root.parent.mkdir(parents=True, exist_ok=True)
    root.mkdir()
    shutil.copytree(PACK, root / "source")
    if "cli" in required:
        shutil.copytree(PACK, root / "cook-input")
        (root / "tools").mkdir()
        # The Windows packager also copies an adjacent Player executable. Stage
        # only the CLI so the Cook payload and its fingerprint contain assets.
        shutil.copy2(binaries["cli"], root / "tools" / binaries["cli"].name)
    report = {"schema_version": 1, "candidate": args.candidate, "input": source_fingerprint,
              "binaries": {role: {"path": str(binaries[role]), "sha256": sha(binaries[role])} for role in sorted(required)}, "runs": []}
    image_routes = {}
    backends = set()
    for route, name, argv in jobs:
        directory = root / route / name if name else root / route
        row = {"route": route, "case": name, "evidence_dir": directory.relative_to(root).as_posix(),
               "ids": manifest["inspector"]["ids"] if route == "inspector" else [cases[name]["id"]] if name else []}
        if route in ("player-cook", "editor-cook") and "package" not in report:
            row.update(command=list(map(str, argv)), exit=None, error="Cook did not publish a package")
        else:
            row.update(invoke(directory, argv))
        if (directory / "prefab-transactions.json").is_file():
            row["transactions"] = "prefab-transactions.json"
        if row["exit"] == 0:
            try:
                if route == "package":
                    report["package"] = fingerprint(root / "cooked")
                elif route in ORACLE_ROUTES:
                    row.update(inspect_frame(directory, route, cases[name], args.backend))
                    if "pointer_verdict" in row and not row["pointer_verdict"]["pass"]:
                        row["error"] = "production pointer replay differed from fixture"
                    backends.add(row["backend"])
                    image_routes.setdefault(name, {})[ORACLE_ROUTES[route]] = (directory / row["png"]).relative_to(root).as_posix()
                else:
                    filename = "editor-gradient-authoring-report.json"
                    author = read_json(directory / filename)
                    widths = [event["requested_width"] for event in author["events"] if "requested_width" in event]
                    row.update(window=author["window"], widths=widths, transactions=filename, reports_sha256=sha(directory / filename))
                    if author["exit_code"] or author["window"] != manifest["inspector"]["window"] or widths != manifest["inspector"]["widths"]:
                        raise ValueError("Inspector report did not complete both prescribed widths")
            except (OSError, ValueError, KeyError) as error:
                row["error"] = str(error)
        elif route == "inspector" and (directory / "editor-gradient-authoring-report.json").is_file():
            row["transactions"] = "editor-gradient-authoring-report.json"
        report["runs"].append(row)
        write_json(root / "replay-report.json", report)
    if len(backends) > 1:
        report["error"] = f"runtime routes selected different backends: {sorted(backends)}"
    scene_fixture = manifest["scene_route"]
    name = scene_fixture["case"]
    paths = image_routes.get(name, {})
    if {"editor_source", "scene"} <= paths.keys():
        frames = {route: paths[route] for route in ("editor_source", "scene")}
        try:
            report["scene_parity"] = scene_parity(root, scene_fixture, cases[name]["size"], frames, oracle_probes(name, cases[name], image_routes))
        except (ImportError, OSError, ValueError, KeyError) as error:
            report["scene_parity"] = {"error": str(error)}
    oracle = {}
    for name, paths in image_routes.items():
        if {"editor_source", "player_source", "player_cook"} <= paths.keys():
            probes = oracle_probes(name, cases[name], image_routes)
            if probes:
                oracle[name] = dict(routes=paths, probes=probes, transparent=cases[name]["clear_rgba8"][3] == 0)
    write_json(root / "pixel-manifest.json", {"frames": oracle})
    failures = sum(row["exit"] != 0 or "error" in row for row in report["runs"])
    report["failed_runs"] = failures
    write_json(root / "replay-report.json", report)
    print(f"{len(jobs)} runs, {failures} failed; {root / 'replay-report.json'}")
    parity = report.get("scene_parity", {})
    if parity:
        print(parity.get("error") or f"Scene/Game: {parity['rois']} ROIs, {parity['failed_rois']} failed; {parity['path']}")
    return int(failures > 0 or "error" in report or "error" in parity or parity.get("failed_rois", 0) > 0)


if __name__ == "__main__":
    raise SystemExit(main())
