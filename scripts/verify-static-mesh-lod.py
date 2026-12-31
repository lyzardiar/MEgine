"""Run and independently reconcile the native Editor/Player LODGroup capture plan."""

import argparse
from collections import defaultdict
import hashlib
import json
import math
from pathlib import Path
import re
import shlex
import struct
import subprocess
import sys
import tempfile

from blake3 import blake3
from PIL import Image, ImageChops


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/static-mesh-lod-group"
HISTORY = ROOT / "assets/static-mesh-lod-group-history"
OUTPUT_ROOT = ROOT / "tmp/docs-artifacts/static-mesh-lod"
ARCHIVES = {
    "counting": "counting_scene", "reopened_ron": "reopened_ron", "reopened_bin": "reopened_bin",
    "legacy_ron": "legacy_ron", "legacy_bin": "legacy_bin",
}
IDENTITY = ("case", "frame", "target", "archive")
SHADOW_MODES = {"Off": 0, "On": 1, "TwoSided": 2, "ShadowsOnly": 3}
STAGES = {"forward": {"pbr_opaque"}, "directional": {"shadow_caster"}, "local": {"shadow_caster"}}
CUBE_INDEX_SHA256 = hashlib.sha256(b"".join(
    struct.pack("<6I", *(base + offset for offset in (0, 1, 2, 0, 2, 3))) for base in range(0, 24, 4)
)).hexdigest()


class ValidationError(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise ValidationError(message)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def blake3_digest(path):
    digest = blake3()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def read_json(path):
    with path.open(encoding="utf-8-sig") as stream:
        return json.load(stream, parse_constant=lambda value: reject_constant(value, path))


def reject_constant(value, path):
    raise ValidationError(f"{path}: non-finite JSON constant {value}")


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def fixture_members(spec):
    members = spec["group"]["members"]
    require(spec["group"]["stable_id"] == 10 and [member["stable_id"] for member in members] == [11, 12, 13], "unexpected fixture stable IDs")
    require([member["triangles"] for member in members] == [120, 48, 12], "unexpected fixture mesh sizes")
    return members


def expected(coverage, requested, level, forward, csm, local=0, status=None, **extra):
    return {
        "coverage": coverage, "requested_level": requested, "level": level,
        "forward_triangles": forward, "main_shadow_triangles": csm, "local_shadow_triangles": local,
        "status": status or ("CulledByThreshold" if level is None else "Selected"), "two_sided": False, **extra,
    }


def build_plan(spec):
    require(spec["schema_version"] == 1, "unsupported camera script schema")
    fixture_members(spec)
    require(spec["coverage_tolerance"] == 1e-6 and spec["group"]["thresholds"] == [0.5, 0.25, 0.0625], "unexpected coverage or threshold contract")
    require([case["id"] for case in spec["cases"]] == ["LD-01", "LD-02", "LD-03", "LD-04"], "camera script cases are missing or out of order")
    viewport = spec["camera_defaults"]["viewport"]
    frames = []
    for case in spec["cases"]:
        for index, views in enumerate(case["frames"]):
            for values in views:
                require(len(values) == len(case["columns"]), f"{case['id']} frame {index}: invalid column count")
                row = dict(zip(case["columns"], values))
                target = row.get("target", case.get("target"))
                require(target in spec["targets"], f"{case['id']} frame {index}: unknown target {target}")
                size = row.get("viewport", viewport)
                coverage, level = row["coverage"], row["level"]
                changes = {key: value for key, value in (("scale", row.get("scale")), ("group_translation", case.get("group_translation"))) if value is not None}
                want = expected(coverage, level, level, row["forward_triangles"], row["main_shadow_triangles"],
                                status="ViewportSuspended" if 0 in size else None)
                if case["id"] == "LD-04" and 0 not in size:
                    want["color_visible"] = row["forward_triangles"] > 0
                frames.append({"case": case["id"], "frame": index, "target": target, "archive": "counting",
                               "depth": row["depth"], "half_height": row.get("half_height"), "viewport": size,
                               "reset": case["reset"] == "per_frame" or index == 0, "changes": changes,
                               "freeze": case.get("freeze_each_target", False), "expected": want})
    require(len(frames) == 25 and len({(row["case"], row["frame"]) for row in frames}) == 23, "camera script must contain 23 frames/25 ordered target samples")
    order = [(row["frame"], row["target"]) for row in frames if row["case"] == "LD-01"]
    require(order == [(0, "Game"), (0, "Scene"), (1, "Scene"), (1, "Game")], "LD-01 requires both same-frame viewport orders")
    sizes = [(row["viewport"], row["expected"]["forward_triangles"], row["expected"]["main_shadow_triangles"])
             for row in frames if row["case"] == "LD-04"]
    require(sizes == [([800, 400], 48, 48), ([400, 400], 0, 48), ([800, 400], 48, 48), ([0, 400], 0, 0)],
            "LD-04 requires wide/narrow/restored/suspended in order and narrow Forward 0 / CSM 48")

    def add(case, depth, want, *, changes=None, replay_camera=None, reset=False):
        frames.append({"case": case, "frame": sum(row["case"] == case for row in frames), "target": "Game",
                       "archive": "counting", "depth": depth, "half_height": None, "viewport": viewport,
                       "reset": reset, "changes": changes or {}, "replay_camera": replay_camera, "expected": want})

    add("LD-05", 3, expected(1/3, 1, 1, 48, 48, unavailable={}), reset=True)
    add("LD-05", 3, expected(1/3, 1, 2, 12, 12, status="Fallback", unavailable={"1": "MeshUnavailable"}),
        changes={"members": [{"level": 1, "resident": False}]})
    add("LD-05", 3, expected(1/3, 1, 0, 120, 120, status="Fallback", unavailable={"1": "MeshUnavailable", "2": "Disabled"}),
        changes={"members": [{"level": 2, "enabled": False}]})
    add("LD-05", 3, expected(1/3, 1, None, 0, 0, status="NoUsableLevels",
                             unavailable={"0": "MeshUnavailable", "1": "MeshUnavailable", "2": "Disabled"}),
        changes={"members": [{"level": 0, "resident": False}]})
    add("LD-05", 3, expected(1/3, 1, 1, 48, 48, unavailable={"0": "MeshUnavailable", "2": "Disabled"}),
        changes={"members": [{"level": 1, "resident": True}]})
    add("LD-05", 16.01, expected(1/16.01, None, None, 0, 0, unavailable={}),
        changes={"members": [{"level": 0, "resident": True}, {"level": 2, "enabled": True}]})
    for mode, forward, shadow in (("Off", 48, 0), ("On", 48, 48), ("TwoSided", 48, 48), ("ShadowsOnly", 0, 48)):
        add("LD-06", 3, expected(1/3, 1, 1, forward, shadow, shadow, two_sided=mode == "TwoSided", cast_shadows=mode),
            changes={"members": [{"level": 1, "cast_shadows": mode}], "local_light": True}, reset=mode == "Off")
    add("LD-06", 3, expected(1/3, 1, 1, 48, 48, cast_shadows="On"), reset=True,
        replay_camera={"target": "Scene", "depth": 4, "half_height": 2})

    reopen = [row for row in frames if row["case"] in ("LD-01", "LD-02")]
    for archive in ("reopened_ron", "reopened_bin"):
        frames.extend({**row, "case": "LD-07", "sequence": row["case"], "archive": archive} for row in reopen)
    for archive in ("legacy_ron", "legacy_bin"):
        frames.append({"case": "LD-07", "frame": 0, "target": "Game", "archive": archive, "sequence": "legacy",
                       "viewport": viewport, "reset": True})
    return {"schema_version": 1, "project_manifest": "project-manifest.json", "frames": frames}


def in_directory(parent, path):
    parent = parent.resolve()
    full = (parent / path).resolve()
    require(full.is_relative_to(parent), f"artifact outside {parent}: {path}")
    return full


def record_file(receipt, path):
    if str(path) not in receipt["sha256"]:
        receipt["sha256"][str(path)] = sha256(path)
    return receipt["sha256"][str(path)]


def validate_manifest(manifest, run_dir, spec, receipt):
    require(manifest["schema_version"] == 1 and manifest["group"] == spec["group"]["stable_id"], "project manifest schema or group differs")
    require(type(manifest["camera"]) is int and manifest["camera"] > 0, "missing staged camera stable ID")
    require(manifest["camera_script_blake3"] == blake3_digest(FIXTURE / "camera-script.json"), "Editor staged a different camera script")
    project = in_directory(run_dir, manifest["project"])
    history = (run_dir / manifest["legacy_project"]).resolve()
    require(history == HISTORY.resolve(), "manifest did not point at the frozen legacy fixture project")
    members = fixture_members(spec)
    require(len(manifest["members"]) == len(members), "staged project member count differs")
    for actual, original in zip(manifest["members"], members):
        require(actual["stable_id"] == original["stable_id"] and actual["mesh"] == original["mesh"]
                and actual["index_count"] == 3 * original["triangles"], f"staged member differs: {actual}")
        for suffix, field in (("", "blake3"), (".meta", "meta_blake3")):
            original_path = in_directory(FIXTURE, original["mesh"] + suffix)
            staged = in_directory(project, actual["mesh"] + suffix)
            require(record_file(receipt, staged) == record_file(receipt, original_path), f"staged asset differs: {staged}")
            require(actual[field] == blake3_digest(staged), f"staged asset report fingerprint differs: {staged}")
    archives = {archive: in_directory(history if archive.startswith("legacy_") else project, manifest[key])
                for archive, key in ARCHIVES.items()}
    for kind in ("authored_ron", "authored_bin"):
        archives[kind] = in_directory(project, manifest[kind])
    require(len(set(archives.values())) == len(archives), "manifest reused a scene path for different archive inputs")
    staged_digests = {row["path"]: row["blake3"] for row in manifest["archives"]}
    require(len(manifest["archives"]) == len(staged_digests) == len(archives), "manifest scene fingerprints missing or repeated")
    for kind, path in archives.items():
        record_file(receipt, path)
        relative = path.relative_to(history if kind.startswith("legacy_") else project).as_posix()
        require(staged_digests.get(relative) == blake3_digest(path), f"manifest scene fingerprint differs: {path}")
        if kind.endswith("_bin"):
            with path.open("rb") as stream:
                magic = stream.read(8)
            if kind == "legacy_bin":
                require(magic == b"MSCENE41", f"legacy binary did not retain MSCENE41: {path}")
            else:
                require((re.fullmatch(rb"MSCEN[1-9][0-9]{2}", magic) or re.fullmatch(rb"MSCENE[0-9]{2}", magic) and int(magic[-2:]) > 41), f"new archive magic is invalid: {path}")
    for kind, extension in (("legacy_ron", "ron"), ("legacy_bin", "bin")):
        require(archives[kind] == history / f"assets/scenes/Legacy41.mscene.{extension}", f"{kind} is not the known archive")
    return project, archives


def candidate_identity(editor, player, manifest, receipt):
    binaries = {"me-editor": editor, "me-player": player}
    receipt["binaries"] = {role: {"path": str(path), "sha256": record_file(receipt, path)} for role, path in binaries.items()}
    if manifest is None and editor.parent == player.parent and (editor.parent / "candidate.json").is_file():
        manifest = editor.parent / "candidate.json"
    if manifest is not None:
        frozen = read_json(manifest)
        commit = frozen["source"]["commit"]
        require(frozen["build_exit"] == 0 and frozen["configuration"]["profile"] == "release", "candidate manifest does not certify a successful Release build")
        for role in binaries:
            require(frozen["artifacts"][role]["sha256"].lower() == receipt["binaries"][role]["sha256"], f"{role} SHA-256 does not match candidate manifest")
        provenance = {"manifest": str(manifest), "manifest_sha256": record_file(receipt, manifest)}
    else:
        target = editor.parent
        require(target == player.parent and target.parent.parent.name == "candidate-validation"
                and target.name.endswith("-release"), "provide --candidate for binaries outside one frozen candidate directory")
        commit = target.parent.name
        provenance = {"frozen_directory": str(target)}
    require(isinstance(commit, str) and re.fullmatch(r"[0-9a-f]{40}", commit) is not None, "invalid candidate commit")
    receipt["candidate"] = {"commit": commit, **provenance}


def close(actual, expected_value, tolerance):
    return type(actual) in (int, float) and math.isfinite(actual) and abs(actual - expected_value) <= tolerance


def pass_kind(entry, context):
    kind, label = entry["kind"], entry["label"]
    if kind == "forward":
        require(label == "forward_pbr_pass", f"{context}: unexpected Forward pass {label}")
        return "forward", 0
    require(isinstance(kind, dict) and len(kind) == 1, f"{context}: invalid pass kind {kind}")
    if "directional_shadow" in kind:
        index = kind["directional_shadow"]["cascade"]
        require(type(index) is int and index >= 0 and label == "shadow_csm_pass", f"{context}: invalid directional shadow pass {entry}")
        return "directional", index
    require("local_shadow" in kind, f"{context}: unknown geometry pass {kind}")
    index = kind["local_shadow"]["slot"]
    require(type(index) is int and index >= 0 and label == f"shadow_local_pass[{index}]", f"{context}: invalid local shadow pass {label}")
    return "local", index


def extent(span, context):
    require(isinstance(span, list) and len(span) == 2 and all(type(value) is int for value in span)
            and 0 <= span[0] < span[1] <= 2**32 - 1, f"{context}: invalid submission range {span}")
    return span[1] - span[0]


def validate_camera(frame, sample, spec, context):
    camera = frame["camera"]
    projection = "Orthographic" if sample["target"] == "Scene" or sample.get("half_height") is not None else "Perspective"
    require(camera["projection"] == projection, f"{context}: wrong camera projection")
    view, view_proj = camera["view"], camera["view_projection"]
    for matrix in (view, view_proj):
        require(len(matrix) == 16 and all(type(value) in (int, float) and math.isfinite(value) for value in matrix), f"{context}: invalid actual camera matrix")
    if sample["archive"].startswith("legacy_"):
        return
    center = sample["changes"].get("group_translation", spec["group"]["translation"])
    depth = -sum(value * view[index] for value, index in zip([*center, 1], (2, 6, 10, 14)))
    pyy = math.hypot(*(view_proj[index] for index in (1, 5, 9)))
    want_pyy = 1 / sample["half_height"] if projection == "Orthographic" else spec["camera_defaults"]["perspective_pyy"]
    require(close(depth, sample["depth"], 1e-4) and close(pyy, want_pyy, 1e-6), f"{context}: actual camera depth/Pyy {depth}/{pyy} differs")


def validate_selection(frame, sample, spec, context):
    view, want = frame["lod_view"], sample["expected"]
    require(view["projection"] == frame["camera"]["projection"] and view["projection_rect"] == [0, 0, *sample["viewport"]],
            f"{context}: selection used a different projection or viewport")
    require(len(view["selections"]) == 1, f"{context}: expected exactly one LOD selection")
    selection = view["selections"][0]
    require(selection["group_stable_id"] == spec["group"]["stable_id"] and selection.get("preview") is None and not selection.get("issues"),
            f"{context}: unexpected LOD group, preview, or issue")
    tolerance = 0 if want["coverage"] in spec["group"]["thresholds"] else spec["coverage_tolerance"]
    require(close(selection["coverage"], want["coverage"], tolerance), f"{context}: coverage {selection['coverage']} != {want['coverage']}")
    require(close(selection["pixel_height"], selection["coverage"] * sample["viewport"][1], 1e-5), f"{context}: pixel height differs from the actual viewport")
    require((selection["requested_level"], selection["effective_level"], selection["status"]) ==
            (want["requested_level"], want["level"], want["status"]), f"{context}: requested/effective level or status differs")
    if "color_visible" in want:
        require(selection["color_visible"] is want["color_visible"], f"{context}: LD-04 color-frustum decision differs")
    sphere, group = selection["world_sphere"], spec["group"]
    scale = sample["changes"].get("scale", group["scale"])
    require(sphere["center"] == sample["changes"].get("group_translation", group["translation"])
            and close(sphere["diameter"], group["local_diameter"] * max(map(abs, scale)), 1e-6), f"{context}: world sphere/scale differs")
    if "unavailable" in want:
        issues = {str(row["level"]): row["member_issues"] for row in selection.get("unavailable_levels", [])}
        expected_issues = {level: [[spec["group"]["members"][int(level)]["stable_id"], reason]] for level, reason in want["unavailable"].items()}
        require(issues == expected_issues, f"{context}: unavailable level reasons {issues} != {expected_issues}")
    return selection


def validate_draw(draw, lane, sample, spec, selection, context):
    source, lod = draw["source"], draw["lod"]
    require(draw["stage"] in STAGES[lane], f"{context}: unexpected geometry stage {draw['stage']}")
    require(isinstance(draw["pipeline"], str) and draw["pipeline"], f"{context}: missing pipeline")
    require(type(draw["base_vertex"]) is int and type(draw["index_offset_bytes"]) is int
            and draw["index_offset_bytes"] >= 0 and draw["index_offset_bytes"] % 4 == 0, f"{context}: invalid base vertex/index buffer offset")
    require(type(source["mesh_identity"]) is int, f"{context}: missing mesh identity")
    count = extent(draw["indices"], context)
    instances = extent(draw["instances"], context)
    require(count % 3 == 0 and instances == 1, f"{context}: invalid triangle indices or fixture instance count")
    triangles = count // 3 * instances
    renderer = source["renderer_stable_id"]
    require(type(renderer) is int, f"{context}: missing stable Renderer ID")
    index_sha = source["index_sha256"]
    require(isinstance(index_sha, list) and len(index_sha) == 32 and all(type(value) is int and 0 <= value <= 255 for value in index_sha),
            f"{context}: malformed uploaded index fingerprint")
    if lod is None:
        independent = renderer in (10, 11) and lane in ("forward", "directional") if selection is None else renderer == 20 and lane == "forward"
        require(independent, f"{context}: unexpected independent Renderer #{renderer} in {lane}")
        require(triangles == 12 and bytes(index_sha).hex() == CUBE_INDEX_SHA256, f"{context}: independent Renderer is not the expected indexed Cube")
        require(source["cast_shadows"] == (1 if selection is None else 0), f"{context}: unexpected independent Renderer shadow mode")
    else:
        require(selection is not None, f"{context}: legacy archive acquired LOD provenance")
        want = sample["expected"]
        level = want["level"]
        require(level is not None and lod["group_stable_id"] == spec["group"]["stable_id"] and lod["effective_level"] == level
                and lod["requested_level"] == selection["requested_level"] and lod["coverage"] == selection["coverage"],
                f"{context}: draw LOD provenance differs from this frame's selection")
        member = spec["group"]["members"][level]
        require(renderer == lod["member_stable_id"] == member["stable_id"] and lod["mesh_identity"] == source["mesh_identity"],
                f"{context}: draw member or mesh identity differs")
        require(triangles == member["triangles"] and bytes(index_sha).hex() == member["index_sha256"], f"{context}: index range or uploaded indices differ from the fixture")
        mode = want.get("cast_shadows", "On")
        require(source["cast_shadows"] == SHADOW_MODES[mode], f"{context}: caster shadow mode differs")
        if lane != "forward" and want["two_sided"]:
            # LD-06's local shadow pass comes from the fixture's point light.
            pipeline = "me-render-point-shadow-2s-pipe" if lane == "local" else "me-render-shadow-2s-pipe"
            require(draw["pipeline"] == pipeline and draw["cull_mode"] is None, f"{context}: {lane} TwoSided shadow requires {pipeline} without culling")
        if mode == "ShadowsOnly":
            require(source["color_decision"] == "shadows_only", f"{context}: ShadowsOnly color decision differs")
        if "color_visible" in want and not want["color_visible"]:
            require(source["color_decision"] == "outside_frustum", f"{context}: narrow LD-04 shadow draw did not retain the out-of-frustum caster")
    # Event IDs and ECS handles can differ after archive reloads. The signature keeps draw order, stable IDs and the encoded ranges.
    signature = {key: draw[key] for key in ("stage", "pipeline", "cull_mode", "indices", "base_vertex", "instances", "index_offset_bytes", "source", "lod")}
    return renderer, triangles, signature


def validate_draws(frame, sample, spec, context):
    require(frame["target"] == sample["target"] + "View" and frame["target_size"] == sample["viewport"], f"{context}: wrong target/size")
    validate_camera(frame, sample, spec, context)
    legacy = sample["archive"].startswith("legacy_")
    if legacy:
        require(frame["lod_view"] is None, f"{context}: legacy archive published LOD selections")
    selection = None if legacy else validate_selection(frame, sample, spec, context)
    previous_id = previous_pass = -1
    geometry_kinds = set()
    signatures, totals, declared_totals = [], [], []
    grouped = defaultdict(int)
    contributing = defaultdict(int)
    forward_ids = []
    for entry in frame["passes"]:
        lane, subpass = pass_kind(entry, context)
        index = entry["pass_index"]
        require(type(index) is int and index > previous_pass and (lane, subpass) not in geometry_kinds, f"{context}: duplicate or out-of-order geometry pass")
        geometry_kinds.add((lane, subpass))
        previous_pass = index
        all_triangles = lod_triangles = 0
        ids, draw_signatures = [], []
        for draw in entry["draws"]:
            event_id = draw["event_id"]
            require(type(event_id) is int and event_id > previous_id, f"{context}: duplicate or out-of-order DrawIndexed event")
            previous_id = event_id
            renderer, triangles, signature = validate_draw(draw, lane, sample, spec, selection, f"{context} {entry['label']} event {event_id}")
            ids.append(renderer)
            draw_signatures.append(signature)
            all_triangles += triangles
            if draw["lod"] is not None:
                lod_triangles += triangles
        require(len(set(ids)) == len(ids) and sum(draw["lod"] is not None for draw in entry["draws"]) <= 1,
                f"{context}: unexpected duplicate DrawIndexed in {entry['label']}")
        if legacy and lane in ("forward", "directional"):
            require(set(ids) == {10, 11}, f"{context}: legacy pass did not submit both stable Renderers")
        if lane == "forward":
            forward_ids = ids
        grouped[lane] += lod_triangles
        contributing[lane] += bool(lod_triangles)
        totals.append({"pass_index": index, "label": entry["label"], "kind": entry["kind"], "all_triangles": all_triangles, "lod_triangles": lod_triangles})
        declared_totals.append({"pass_index": index, "triangles": lod_triangles})
        signatures.append((entry["label"], entry["kind"], draw_signatures))
    require(("forward", 0) in geometry_kinds and any(lane == "directional" for lane, _ in geometry_kinds), f"{context}: missing encoded Forward or CSM pass")
    if not legacy:
        want = sample["expected"]
        for lane, field in (("forward", "forward_triangles"), ("directional", "main_shadow_triangles"), ("local", "local_shadow_triangles")):
            require(grouped[lane] == want[field] and contributing[lane] == bool(want[field]), f"{context}: {lane} encoded {grouped[lane]} triangles, expected {want[field]}")
        require(frame["lod_view"]["pass_triangles"] == declared_totals, f"{context}: reported per-Pass triangle totals differ from DrawIndexed ranges")
        if sample["archive"] != "counting" or (sample["case"] == "LD-04" and not want["color_visible"]):
            require(20 in forward_ids, f"{context}: missing independent Forward receiver")
    return signatures, totals


def png_path(value, directory, viewport, receipt):
    if isinstance(value, dict):
        require(value["size"] == viewport, f"recorded image size differs: {value}")
        value = value["path"]
    path = in_directory(directory, value)
    record_file(receipt, path)
    return path


def max_channel_difference(left, right, viewport):
    with Image.open(left) as a, Image.open(right) as b:
        require(a.format == b.format == "PNG" and a.size == b.size == tuple(viewport), f"PNG size/format mismatch: {left}, {right}")
        delta = ImageChops.difference(a.convert("RGBA"), b.convert("RGBA"))
        return max(high for _, high in delta.getextrema())


def validate_pair(summary, left, right, viewport, context):
    delta = max_channel_difference(left, right, viewport)
    summary["max_channel_difference"] = delta
    require(delta == 0, f"{context}: decoded PNG maximum channel difference is {delta}")


def validate_suspended(row, viewport, editor, context):
    if editor:
        require(all(row[key] is None for key in ("ordinary", "debug", "ordinary_frame", "debug_report", "replay"))
                and row.get("replay_other_view") is None and row.get("retained_forward_indices") is None, f"{context}: suspended Editor viewport encoded evidence")
    else:
        for key in ("normal", "debug"):
            frame = row[key]
            require(frame["target"] == row["target"] + "View" and frame["target_size"] == viewport
                    and frame["camera"] is None and frame["lod_view"] is None and frame["passes"] == [], f"{context}: suspended Player viewport encoded evidence")
        require(not any(row.get(key) is not None for key in ("normal_png", "debug_png", "debug_ron", "replay")), f"{context}: suspended Player viewport emitted a surface")


def validate_retained(row, sample, normal, spec, editor, context):
    replay_camera = sample["replay_camera"]
    moved = row["replay_other_view" if editor else "after_camera_change"]
    alternate = {**sample, **replay_camera, "expected": expected(0.5, 0, 0, 120, 120, cast_shadows="On")}
    validate_draws(moved, alternate, spec, f"{context} other live viewport")
    require(moved["camera"] != normal["camera"], f"{context}: retained replay reused the original live camera")
    frozen = row["debug"]
    spans = [draw["indices"] for entry in frozen["passes"] if entry["kind"] == "forward" for draw in entry["draws"] if draw["lod"] is not None]
    require(len(spans) == 1 and extent(spans[0], context) == 144, f"{context}: retained Forward submission did not keep 144 indices")
    if editor:
        require(row["retained_forward_indices"] == 144, f"{context}: missing retained Forward range receipt")
    else:
        require(row["replay"]["camera_changed"] is True, f"{context}: Player replay did not record a camera change")


def validate_row(row, sample, host, spec, directory, archives, receipt, summary):
    editor = host == "editor"
    context = f"{host} {sample['case']} frame {sample['frame']} {sample['target']} {sample['archive']}"
    for key in (*IDENTITY, "viewport", "depth", "half_height"):
        require(row.get(key) == sample.get(key), f"{context}: missing/out-of-order sample or wrong {key}: {row.get(key)}")
        if key not in ("depth", "half_height") or not sample["archive"].startswith("legacy_"):
            require(key in row, f"{context}: missing {key}")
    if editor:
        require(row.get("sequence") == sample.get("sequence"), f"{context}: wrong replay sequence")
    else:
        require(row["error"] is None, f"{context}: host sample error {row['error']}")
        require(Path(row["scene"]).resolve() == archives[sample["archive"]], f"{context}: replay did not open the staged scene")
    suspended = 0 in sample["viewport"]
    require(row["suspended"] is suspended, f"{context}: suspension differs")
    if suspended:
        validate_suspended(row, sample["viewport"], editor, context)
        summary["suspended"] = True
        return None
    normal, debug = row["ordinary" if editor else "normal"], row["debug"]
    signature, summary["ordinary_passes"] = validate_draws(normal, sample, spec, f"{context} ordinary")
    debug_signature, summary["debug_passes"] = validate_draws(debug, sample, spec, f"{context} debug")
    lod_view = lambda evidence: {key: value for key, value in (evidence["lod_view"] or {}).items() if key != "pass_triangles"}
    require(signature == debug_signature and normal["camera"] == debug["camera"]
            and lod_view(normal) == lod_view(debug), f"{context}: ordinary/frozen camera, selection or ordered draw sequence differs")
    if not editor:
        require(row["normal_pass_triangles"] == summary["ordinary_passes"]
                and row["debug_pass_triangles"] == summary["debug_passes"], f"{context}: Player pass totals disagree with actual ranges")
    replay = row["replay"]
    require(type(replay["last_step"]) is int and replay["last_step"] >= max(
        (draw["event_id"] for entry in debug["passes"] for draw in entry["draws"]), default=0), f"{context}: replay stopped before an encoded Draw")
    if not editor:
        require(replay["step"] == replay["last_step"], f"{context}: Player capture did not use the final replay step")
    viewport = sample["viewport"]
    normal_png = png_path(row["ordinary_frame" if editor else "normal_png"], directory, viewport, receipt)
    replay_png = png_path(replay["image"] if editor else row["debug_png"], directory, viewport, receipt)
    raw_debug = in_directory(directory, row["debug_report" if editor else "debug_ron"])
    record_file(receipt, raw_debug)
    summary["artifacts"] = {"ordinary_png": str(normal_png), "replay_png": str(replay_png), "debug_report": str(raw_debug)}
    validate_pair(summary, normal_png, replay_png, viewport, context)
    reported_delta = replay["max_channel_difference" if editor else "max_channel_delta"]
    require(reported_delta == summary["max_channel_difference"], f"{context}: reported replay pixel delta differs")
    if sample.get("replay_camera") is not None:
        validate_retained(row, sample, normal, spec, editor, context)
        if not editor:
            png_path(row["after_camera_change_png"], directory, viewport, receipt)
    return signature, normal_png


def frame_key(row):
    return row["case"], row["frame"], row["archive"], row.get("sequence")


def validate_host(report, host, directory, plan_path, frames, spec, archives, receipt):
    require(report["schema_version"] == 1 and report["exit_code"] == 0 and report["error"] is None, f"{host}: report did not succeed: {report.get('error')}")
    report_manifest = in_directory(directory.parent if host == "player" else directory, report["project_manifest"])
    require(report_manifest == plan_path.parent / "project-manifest.json", f"{host}: wrong project manifest")
    if host == "player":
        require(in_directory(plan_path.parent, report["plan"]) == plan_path, "Player used a different plan")
    else:
        require(report["author_report"] == "ld-07-editor-report.json", "Editor did not reference LD-07 author evidence")
        require(report["plan_blake3"] == blake3_digest(plan_path), "Editor used a different plan")
    reported = report["frames"]
    require(len(reported) == len(frames), f"{host}: expected {len(frames)} samples, found {len(reported)}")
    rows = receipt.setdefault("samples", {}).setdefault(host, [])
    observed, counter, artifacts = {}, {}, set()
    simulation_frame = None
    previous_key = None
    for sample, row in zip(frames, reported):
        summary = {key: sample[key] for key in IDENTITY}
        summary["sequence"] = sample.get("sequence")
        rows.append(summary)
        if host == "editor":
            key = frame_key(sample)
            prev_order = counter.get(key, 0)
            require(row["viewport_order"] == prev_order and type(row["simulation_frame"]) is int, f"editor {key}: invalid viewport order/frame ID")
            if prev_order:
                require(row["simulation_frame"] == simulation_frame, f"editor {key}: views did not encode in the same simulation frame")
            elif previous_key is not None and (key[0], *key[2:]) == (previous_key[0], *previous_key[2:]) and not sample["reset"]:
                require(row["simulation_frame"] > simulation_frame, f"editor {key}: continuous simulation did not advance")
            simulation_frame = row["simulation_frame"]
            previous_key = key
            counter[key] = prev_order + 1
            summary.update(simulation_frame=simulation_frame, viewport_order=prev_order)
        observed[(*frame_key(sample), sample["target"])] = validate_row(row, sample, host, spec, directory, archives, receipt, summary)
        for path in summary.get("artifacts", {}).values():
            require(path not in artifacts, f"{host}: artifact reused across capture stages or samples: {path}")
            artifacts.add(path)
    comparisons = receipt.setdefault("reopens", {}).setdefault(host, [])
    for sample in frames:
        archive = sample["archive"]
        if archive not in ("reopened_ron", "reopened_bin", "legacy_bin"):
            continue
        case, index, _, sequence = frame_key(sample)
        target = sample["target"]
        reference = (case, index, "legacy_ron", sequence, target) if archive == "legacy_bin" else (sequence, index, "counting", None, target)
        submitted, png = observed[(case, index, archive, sequence, target)]
        baseline, baseline_png = observed[reference]
        context = f"{host} {archive} {sequence} frame {index} {target}"
        require(submitted == baseline, f"{context}: changed ordered geometry passes or DrawIndexed ranges after reopen")
        result = {"archive": archive, "frame": index, "target": target, "sequence": sequence, "same_draw_sequence": True}
        comparisons.append(result)
        validate_pair(result, png, baseline_png, sample["viewport"], context)
    if host == "editor":
        reopen_rows = report["reopens"]
        require(len(reopen_rows) == len(comparisons) and all(row["same_draw_sequence"] is True and row["same_rgba"] is True for row in reopen_rows),
                "Editor reopen attestations incomplete or inconsistent")


def validate_author(path, receipt, editor=None):
    record_file(receipt, path)
    report = read_json(path)
    require(report["schema_version"] == 1 and report["id"] == "LD-07" and report["exit_code"] == 0 and report["error"] is None
            and report["window"] == [880, 640] and report["inspector_width"] == 200, "LD-07 author probe failed or has incorrect dimensions")
    if editor is not None:
        require(report["binary_blake3"] == blake3_digest(editor), "LD-07 author evidence came from a different Editor binary")
    cases = report["probe"]["cases"]
    names = ["add-component", "author-input-and-bounds", "level-count-and-undo", "scene-preview-and-member-identity", "archives-and-play-stop"]
    require([case["name"] for case in cases] == names and all(case["passed"] is True and case["error"] is None and case["steps"] for case in cases),
            "LD-07 author cases missing, out of order or failed")
    for index, case in enumerate(cases):
        states = {step["step"]: step["state"] for step in case["steps"] if "state" in step}
        if index == 1:
            chain = ["author-entry", "threshold-confirmed", "member-confirmed"] + [f"LodGroup_{field}-confirmed" for field in ("Center_0", "Center_1", "Center_2", "Diameter")] + ["bounds-recomputed"]
            require(all(states[right]["undo"] - states[left]["undo"] == 1 for left, right in zip(chain, chain[1:])), "LD-07 author confirmation did not add exactly one Undo")
            require(all(states[step]["undo"] == states["threshold-confirmed"]["undo"] for step in ("threshold-cancel", "threshold-same", "threshold-invalid-order"))
                    and states["bounds-same"]["undo"] == states["bounds-recomputed"]["undo"], "LD-07 cancellation, invalid or unchanged author input wrote history")
        elif index == 3:
            missing = states["deleted-member-stable-reference"]
            require(all(states[step] == missing for step in ("forced-missing-zero-transactions", "cull-zero-transactions", "auto-zero-transactions")),
                    "LD-07 Scene preview wrote author state/history")
            member = lambda step: states[step]["author"]["levels"][0]["members"]
            require(member("same-name-mesh-keeps-missing-id") == [{"id": 11, "resolved": False}]
                    and member("undo-delete-reconnects-original-id") == [{"id": 11, "resolved": True}], "LD-07 stable missing/Undo relationship differs")
        elif index == 4:
            require(states["stop-restores-author-and-history"] == states["play-author-entry"], "LD-07 Stop did not restore author data/history")
            for label in ("reopen-ron", "reopen-binary"):
                state = states[label]
                require(state["author"] == states["archive-author-input"]["author"] and state["undo"] == state["redo"] == 0
                        and state["dirty"] is False, f"LD-07 author {label} did not restore saved fields")
    receipt["author"] = {"cases": names, "steps": sum(len(case["steps"]) for case in cases), "report": str(path)}


def command_line(argv):
    if sys.platform == "win32":
        return "& " + " ".join("'" + arg.replace("'", "''") + "'" for arg in argv)
    return shlex.join(argv)


def run_host(receipt, host, executable, args, output):
    argv = [str(executable), *map(str, args)]
    log = output / f"{host}.log"
    record = {"host": host, "cwd": str(ROOT), "argv": argv, "repro": command_line(argv), "log": str(log), "exit_code": None}
    receipt["commands"].append(record)
    with log.open("wb") as stream:
        try:
            record["exit_code"] = subprocess.run(argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT,
                                                  creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0), timeout=900).returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            record["error"] = str(error)
    record_file(receipt, log)
    return record["exit_code"]


def read_host_report(directory, filename, receipt):
    path = directory / filename
    require(path.is_file(), f"missing {path}; see the host log and repro in receipt.json")
    record_file(receipt, path)
    return read_json(path)


def verify(editor, player, candidate, run_dir, receipt):
    candidate_identity(editor, player, candidate, receipt)
    source = FIXTURE / "camera-script.json"
    record_file(receipt, source)
    spec = read_json(source)
    plan = build_plan(spec)
    plan_path = run_dir / "plan.json"
    write_json(plan_path, plan)
    record_file(receipt, plan_path)
    receipt["plan"] = {"path": str(plan_path), "samples": len(plan["frames"])}
    for member in fixture_members(spec):
        for suffix in ("", ".meta"):
            record_file(receipt, in_directory(FIXTURE, member["mesh"] + suffix))
    for suffix in ("ron", "bin"):
        path = HISTORY / f"assets/scenes/Legacy41.mscene.{suffix}"
        record_file(receipt, path)
        record_file(receipt, path.with_name(path.name + ".meta"))

    editor_code = run_host(receipt, "editor", editor, ["--nographics", "--verify-static-mesh-lod", run_dir,
                                                     "--static-mesh-lod-plan", plan_path, "--no-gpu-timestamps"], run_dir)
    author_report = run_dir / "ld-07-editor-report.json"
    for artifact in (author_report, run_dir / "editor-frames.json"):
        if artifact.is_file():
            record_file(receipt, artifact)
    editor_manifest = read_host_report(run_dir, "project-manifest.json", receipt)
    project, archives = validate_manifest(editor_manifest, run_dir, spec, receipt)
    player_dir = run_dir / "player"
    player_dir.mkdir()
    # The native --replay-step default is the last event of each sample. A fixed index cannot serve frames of different lengths.
    player_code = run_host(receipt, "player", player, ["--project", project, "--headless-capture", player_dir / "final.png",
                                                     "--frame-debug-capture", player_dir / "frame-debug", "--static-mesh-lod-plan", plan_path,
                                                     "--no-gpu-timestamps"], run_dir)
    editor_report = read_host_report(run_dir, "editor-frames.json", receipt)
    player_report = read_host_report(player_dir, "player-frames.json", receipt)
    require(editor_code == 0 and player_code == 0, f"host exit codes Editor={editor_code}, Player={player_code}; see raw log and report paths in receipt.json")
    validate_author(author_report, receipt, editor)
    validate_host(editor_report, "editor", run_dir, plan_path, plan["frames"], spec, archives, receipt)
    validate_host(player_report, "player", player_dir, plan_path, plan["frames"], spec, archives, receipt)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", required=True, type=Path)
    parser.add_argument("--player", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--candidate", type=Path, help="frozen candidate.json; verifies the two binary digests and commit")
    options = parser.parse_args(argv)
    output = options.output.resolve()
    if not output.is_relative_to(OUTPUT_ROOT.resolve()):
        parser.error(f"--output must be under {OUTPUT_ROOT}")
    output.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="run-", dir=output))
    receipt = {"schema_version": 1, "cwd": str(ROOT), "commands": [], "sha256": {}}
    try:
        verify(options.editor.resolve(), options.player.resolve(), options.candidate.resolve() if options.candidate else None, run_dir, receipt)
    except (OSError, ValueError, TypeError, KeyError, IndexError) as error:
        receipt["error"] = str(error)
    receipt["exit_code"] = int("error" in receipt)
    saved = run_dir / "receipt.json"
    write_json(saved, receipt)
    if receipt["exit_code"]:
        print(f"LODGroup FAILED: {receipt['error']} ({saved})", file=sys.stderr)
    else:
        print(f"LODGroup LD-01..07 OK: {receipt['plan']['samples']} target samples per host ({saved})")
    return receipt["exit_code"]


if __name__ == "__main__":
    sys.exit(main())
