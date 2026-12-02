"""Compare fixed-candidate Canvas Graphic Effects captures and record each UE case."""

import argparse
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import re
import runpy
from uuid import uuid4

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = runpy.run_path(str(ROOT / "scripts/canvas-graphic-effects-fixture.py"))
PACK = FIXTURE["PACK_PATH"]
EVIDENCE = Path("tmp/docs-artifacts/testing-batches/canvas-graphic-effects")
HOSTS = ("editor_game", "player")
SHA = re.compile(r"[0-9a-f]{64}")
COMMIT = re.compile(r"[0-9a-f]{40}")


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_json(path):
    def object_pairs(pairs):
        data = dict(pairs)
        require(len(data) == len(pairs), f"{path.name}: duplicate JSON field")
        return data

    def invalid(text):
        raise ValueError(f"{path.name}: invalid JSON constant {text}")
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=object_pairs, parse_constant=invalid)


def fixture():
    expected = FIXTURE["contents"]()
    for name, content in expected.items():
        require((PACK / name).read_bytes() == content, f"{name}: fixture bytes differ from generator")
    old_bin = FIXTURE["LEGACY_BIN"]
    old = PACK / old_bin
    require(old.read_bytes().startswith(b"MSCENE30"), "legacy BIN must use the pinned pre-effect MSCENE30 writer")
    listed = set(expected) | {old_bin, "README.md"}
    present = {file.relative_to(PACK).as_posix() for file in PACK.rglob("*") if file.is_file()}
    require(listed == present, f"orphan or unexpected assets: {sorted(present ^ listed)}")
    asset = sorted(name for name in listed if name != "README.md" and not name.endswith(".meta"))
    for name in asset:
        require((PACK / (name + ".meta")).is_file(), f"missing sidecar for {name}")
    return {"pairs": len(asset), "scenes": sum(name.endswith(".mscene.ron") for name in asset),
            "legacy_bin_sha256": digest(old), "manifest_sha256": digest(PACK / "manifest.json")}


def scaled(point, size, native=False):
    if native:
        return tuple(point)
    factor = size[0] // 320
    require(tuple(size) == (320 * factor, 180 * factor), f"unsupported reference target {size}")
    return tuple(c * factor + factor // 2 for c in point)


def expected_probe(probe, size):
    channel = "alpha" if "alpha" in probe else "rgba"
    return probe.get("expected_by_size", {}).get(f"{size[0]}x{size[1]}", probe[channel])


def bounds(rect, size, native=False):
    factor = 1 if native else size[0] // 320
    x, y, w, h = rect
    return tuple(c * factor for c in (x, y, x + w, y + h))


def difference(left, right, tolerance, roi=None):
    require(left.size == right.size and left.mode == right.mode == "RGBA", "RGBA comparison requires equal dimensions")
    if roi:
        x0, y0, x1, y1 = roi
        require(0 <= x0 < x1 <= left.width and 0 <= y0 < y1 <= left.height, f"ROI out of frame: {roi}")
        left, right = left.crop(roi), right.crop(roi)
    diff = ImageChops.difference(left, right)
    bands = diff.split()
    max_value = max(band.getextrema()[1] for band in bands)
    per_pixel = ImageChops.lighter(ImageChops.lighter(*bands[:2]), ImageChops.lighter(*bands[2:]))
    histogram = per_pixel.histogram()
    return {"max_channel_delta": max_value, "different_pixels": sum(histogram[1:]),
            "out_of_tolerance_pixels": sum(histogram[tolerance + 1:]), "tolerance": tolerance, "size": list(left.size)}


def overlaps(a, b):
    x, y, w, h = a
    u, v, k, l = b
    return min(x + w, u + k) > max(x, u) and min(y + h, v + l) > max(y, v)


def validate_hosts(obs):
    require(obs["admitted"] == {"image": True, "text": True, "missing": False, "dual": False, "outside": False}, "host eligibility")
    require(obs["undo_deltas"] == {"add": 1, "toggle": 1, "reset": 1, "remove": 1, "same_value": 0}, "host operation transaction count")
    need_true(obs, "disabled_reasons_verified", "host_removal_suspends", "host_restore_recovers", "undo_redo_restores_presence")


def need_true(obs, *keys):
    for key in keys:
        require(obs[key] is True, f"{key} must be observed")


def validate_inspector(obs, spec):
    require(obs["window"] == spec["window"] and obs["logical_width"] == 200, "Inspector window or width")
    require(isinstance(obs["dpi"], (int, float)) and obs["dpi"] > 0, "positive DPI required")
    containers = obs["containers"]
    require(set(containers) == {"inspector", "color_popup"}, "both Inspector and color popup evidence required")
    require(containers["inspector"][2] == spec["net_width"], "Inspector net width")
    seen = {}
    for item in obs["hotspots"]:
        group, identity, rect = item["container"], item["id"], item["rect"]
        require(identity == item["hit"], f"{identity}: center hit resolved to {item['hit']}")
        x, y, w, h = rect
        ax, ay, aw, ah = containers[group]
        require(w >= 20 and h >= 20, f"{identity}: hotspot below 20×20")
        require(ax <= x <= x + w <= ax + aw and ay <= y <= y + h <= ay + ah, f"{identity}: hotspot overflows container")
        existing = seen.setdefault(group, {})
        require(identity not in existing and not any(overlaps(rect, other) for other in existing.values()), f"{identity}: duplicate or overlapping hotspot")
        existing[identity] = rect
    require(set(seen) == set(containers) and len(seen["inspector"]) >= 7, "missing Inspector or color hotspots")
    require(len(obs["errors"]) >= 2, "two simultaneous field errors required")
    for item in obs["errors"]:
        require(item["clipped"] is False and item["rect"][2] <= spec["net_width"], f"{item['id']}: field error clipped")
    need_true(obs, "tab", "shift_tab", "enter", "escape_to_color")


def validate_invalid(obs):
    expected = {("offset_x", "NaN"), ("offset_x", "33"), ("width", "-1"), ("width", "17"), ("rgba", "1.01")}
    actual = {(record["field"], record["input"]) for record in obs["rejected"]}
    require(actual == expected and len(obs["rejected"]) == len(expected), "invalid input matrix incomplete")
    for record in obs["rejected"]:
        require(record["undo_delta"] == 0, f"{record['field']}: invalid draft created a transaction")
        need_true(record, "error_shown", "last_valid_preview", "focus_retained")
    require(obs["negative_zero"] == {"canonical_bits": 0, "undo_delta": 0}, "negative zero normalization")
    require(obs["reset_undo_delta"] == 1, "Reset must create one transaction")
    need_true(obs, "stored_invalid_layer_suppressed", "other_layer_visible", "reset_restores_layer", "undo_restores_invalid_value")


def validate_transactions(obs, expected_prefab):
    timeline = obs["drag"]
    prior = timeline["before"]
    for step in ("during", "canceled", "late_release", "undo"):
        require(all(timeline[step][key] == prior[key] for key in ("dirty", "undo", "overrides")), f"drag {step}: transaction state differs")
    require(timeline["during"]["value"] != prior["value"], "drag preview did not change")
    for step in ("canceled", "late_release", "undo"):
        require(timeline[step]["value"] == prior["value"], f"drag {step}: value differs")
    require(timeline["canceled"]["redo"] == timeline["late_release"]["redo"] == prior["redo"], "cancel or late release changed redo")
    require(timeline["commit"]["undo"] == prior["undo"] + 1 and timeline["redo"] == timeline["commit"], "drag commit or redo")
    require(timeline["undo"]["redo"] == timeline["commit"]["redo"] + 1, "drag undo did not add redo")
    require(obs["legacy_added_effect_fields"] == 0, "legacy RON gained effect fields")
    require(obs["prefab_initial_fields"] == expected_prefab["instances"], "two Prefab override sets differ")
    need_true(obs, "color_cancel", "focus_loss_cancel", "switch_selection_cancel", "play_stop", "reopen", "instances_isolated",
              "source_propagation", "field_restore", "component_restore", "missing_source_keeps_links")


def validate_input(obs):
    points = ("Host", "EffectOnly", "GroupPassThrough", "ZeroFillRect")
    expected = dict(zip(points, ("EffectButton", "UnderButton", "GroupUnder", "ZeroFillButton")))
    for size in ("320x180", "1280x720"):
        active, control = (obs[size][kind] for kind in ("effects", "control"))
        require(active == control, f"{size}: enabling effects changed input or layout")
        require(active["receivers"] == expected, f"{size}: pointer receivers")
        require(active["link_clicks"] == {"glyph": 1, "effect_only": 0}, f"{size}: text link hit parity")
        factor = int(size.split("x")[0]) // 320
        require(active["rects"] == {"EffectButton": [factor * v for v in (40, 40, 40, 24)],
            "ZeroFillButton": [factor * v for v in (182, 40, 36, 24)]}, f"{size}: hit control rectangles")


def validate_budget(obs, fmt, reference_device):
    modes = ("off", "default", "max", "pressure")
    require(set(obs) == set(modes), "four budget variants required")
    for mode in modes:
        row = obs[mode]
        require(row["target"] == fmt["target"] and row["measured_frames"] == fmt["measured_frames"]
            and row["warmup_frames"] == fmt["warmup_frames"], f"{mode}: target, warmup or sample count")
        if mode != "pressure":
            for key in ("image_hosts", "text_hosts", "visible_glyphs"):
                require(row[key] == fmt[key], f"{mode}: {key}")
        for key, limit in (("coverage_samples_peak", fmt["samples_max"]), ("temporary_bytes_peak", fmt["temporary_bytes_max"])):
            require(0 <= row[key] <= limit, f"{mode}: {key} exceeds {limit}")
        for key in ("extra_draws_peak", "extra_passes_peak", "coverage_masks_peak", "readbacks", "budget_bypassed_hosts", "budget_diagnostics"):
            require(type(row[key]) is int and row[key] >= 0, f"{mode}: invalid {key}")
        require(row["readbacks"] == 0, f"{mode}: pipeline read pixels to CPU")
        require(0 < row["cpu_p95_ms"], f"{mode}: CPU p95")
        require((row["gpu_p95_ms"] is not None and row["gpu_p95_ms"] > 0) or
                (row["gpu_p95_ms"] is None and bool(row["gpu_unavailable_reason"])), f"{mode}: GPU p95 or unavailable reason")
    require(all(obs["off"][key] == 0 for key in ("coverage_samples_peak", "temporary_bytes_peak", "extra_draws_peak",
        "extra_passes_peak", "coverage_masks_peak", "budget_bypassed_hosts")), "effects-off path allocated or encoded extra work")
    require(obs["pressure"]["budget_bypassed_hosts"] > 0 and obs["pressure"]["budget_diagnostics"] == 1, "pressure did not bypass or deduplicate")
    need_true(obs["pressure"], "painter_order", "sentinel_bypassed", "empty_coverage_distinct")
    timings = {}
    for variant in ("default", "max"):
        timings[variant] = {}
        for key in ("cpu", "gpu"):
            limit = fmt[f"{key}_delta_p95_ms"]
            old, new = (obs[mode][f"{key}_p95_ms"] for mode in ("off", variant))
            delta = new - old if old is not None and new is not None else None
            status = "unmeasured"
            if delta is not None:
                status = "reference_device_passed" if reference_device else "recorded"
                if reference_device:
                    require(delta <= limit, f"{variant}: {key} p95 delta exceeds {limit} ms")
            timings[variant][key] = {"status": status, "delta_p95_ms": delta, "reference_limit_ms": limit}
    return timings


class Compare:
    def __init__(self, index, capture_root, candidate):
        self.index, self.root = index, capture_root
        self.spec = read_json(PACK / "manifest.json")
        self.result = {"candidate": index.get("candidate"), "cases": {}, "pixels": [], "probes": [], "captures": {}}
        require(index.get("version") == 1 and index.get("candidate") == candidate and COMMIT.fullmatch(candidate), "capture schema or candidate mismatch")
        self.adapter = set()
        for host in HOSTS:
            data = index["hosts"][host]
            require(data["profile"] == "release" and data["commands"] and SHA.fullmatch(data["sha256"]), f"{host}: pinned Release provenance")
            require(all(cmd["argv"] and cmd["exit_code"] == 0 for cmd in data["commands"]), f"{host}: command did not exit zero")
            require(data["adapter"] and data["backend"], f"{host}: missing adapter/backend")
            self.adapter.add((data["adapter"], data["backend"]))
        require(len(self.adapter) == 1, "Editor and Player must share an adapter/backend")
        self.result["hosts"] = index["hosts"]

    @contextmanager
    def case(self, identity):
        try:
            yield
        except (KeyError, OSError, ValueError, TypeError, IndexError) as error:
            self.result["cases"][identity] = {"status": "failed", "detail": str(error)}
        else:
            self.result["cases"][identity] = {"status": "passed"}

    def read_frame(self, case, size, role):
        key = f"{case}/{size[0]}x{size[1]}"
        row = self.index["frames"][key]
        require(row["frame"] == self.spec["frame"] and row["scene"] == self.spec["jobs"][case]["scene"], f"{key}: scene or frame mismatch")
        name = row[role]
        path = (self.root / name).resolve()
        require(path.is_relative_to(self.root), f"capture escapes evidence directory: {name}")
        with Image.open(path) as source:
            require(source.mode == "RGBA" and source.size == tuple(size), f"{name}: expected RGBA8 {size}")
            image = source.copy()
        self.result["captures"][str(path.relative_to(self.root))] = digest(path)
        return image

    def compare(self, left, right, label, limit, *, roi=None):
        report = difference(left, right, limit, roi)
        self.result["pixels"].append({"id": label, "roi": roi, **report})
        require(report["out_of_tolerance_pixels"] == 0, f"{label}: max delta {report['max_channel_delta']} > {limit}")

    def job(self, name):
        job = self.spec["jobs"][name]
        for size in job["sizes"]:
            images = {host: self.read_frame(name, size, host) for host in HOSTS}
            label = f"{name}/{size[0]}x{size[1]}"
            self.compare(*images.values(), label, 1)
            for host, image in images.items():
                for probe in job["probes"]:
                    point = scaled(probe["point"], size, job.get("native_px", False))
                    pixel = image.getpixel(point)
                    expected = expected_probe(probe, size)
                    actual, expected = ((pixel[3],), (expected,)) if "alpha" in probe else (pixel, expected)
                    delta = max(abs(a - b) for a, b in zip(actual, expected))
                    self.result["probes"].append({"id": label, "host": host, "point": point, "actual": actual,
                                                  "expected": expected, "delta": delta, "tolerance": probe["tolerance"]})
                    require(delta <= probe["tolerance"], f"{label} {host} {point}: {actual} != {expected} (delta {delta})")
            if "no_magenta_roi" in job:
                roi = bounds(job["no_magenta_roi"], size)
                for host, image in images.items():
                    leaked = sum(r > 127 and g < 64 and b > 127 and a > 0 for r, g, b, a in image.crop(roi).getdata())
                    require(leaked == 0, f"{label} {host}: {leaked} neighboring magenta pixels in texture-hole ROI")
            if "scene_roi" in job:
                scene = self.read_frame(name, size, "editor_scene")
                self.compare(scene, images["editor_game"], f"{label} Scene/Game ROI", 1, roi=bounds(job["scene_roi"], size))
            for role in job.get("game_controls", []):
                control = self.read_frame(name, size, role)
                self.compare(control, images["editor_game"], f"{label} Game/{role}", 0)

    def equality(self, left):
        for pair in self.spec["equality"]:
            if pair["left"] != left:
                continue
            right = pair["right"]
            for size in self.spec["jobs"][left]["sizes"]:
                roi = bounds(pair["roi"], size, pair.get("native_px", False)) if "roi" in pair else None
                for host in HOSTS:
                    self.compare(self.read_frame(left, size, host), self.read_frame(right, size, host),
                                 f"{left}/{right} {host} {size}", pair["tolerance"], roi=roi)

    def run(self):
        obs = self.index["observations"]
        self.result["observations"] = obs
        with self.case("CGE-UE-01"):
            validate_hosts(obs["hosts"])
        with self.case("CGE-UE-02"):
            validate_inspector(obs["inspector"], self.spec["inspector"])
        with self.case("CGE-UE-03"):
            validate_invalid(obs["invalid"])
        with self.case("CGE-UE-04"):
            validate_transactions(obs["transactions"], self.spec["prefab"])
            for case in ("prefab_linked", "prefab_materialized", "legacy_ron", "legacy_bin"):
                self.job(case)
            self.equality("prefab_linked")
            self.equality("legacy_ron")
        with self.case("CGE-UE-05"):
            for case in ("layer_order", "outline_off", "rect_clipped", "later_sibling", "hit_effects", "hit_control"):
                self.job(case)
            validate_input(obs["input"])
        with self.case("CGE-UE-06"):
            for case in ("half_alpha", "soft_coverage", "outside_source", "fully_clipped", "empty_coverage", "coverage", "coverage_baked",
                         "missing_control", "mask_shown", "mask_hidden", "mask_control", "OverlayHalf", "OverlayDouble", "CameraDouble", "WorldRotated"):
                self.job(case)
            for case in ("coverage", "mask_hidden"):
                self.equality(case)
            counters = obs["effects"]
            for counter in ("effect_stencil_writes", "hidden_mask_color_passes", "zero_fill_layers", "empty_text_layers", "alpha_zero_layers",
                            "fully_clipped_layers", "missing_sprite_layers"):
                require(counters[counter] == 0, f"{counter}: expected 0, got {counters[counter]}")
            need_true(counters, "mask_aperture_unchanged", "glyph_hole_preserved", "projection_points_verified")
        with self.case("CGE-06"):
            for variant in ("off", "default", "max", "pressure", "pressureoff"):
                self.job("budget_" + variant)
            self.equality("budget_pressure")
            (adapter, backend), = self.adapter
            reference_device = "RX 6800 XT" in adapter and backend.casefold() == "vulkan"
            self.result["budget_timings"] = validate_budget(obs["budget"], self.spec["budget"], reference_device)
        return self.result



def synthetic_observations(spec):
    hosts = {"admitted": {"image": True, "text": True, "missing": False, "dual": False, "outside": False},
             "undo_deltas": {"add": 1, "toggle": 1, "reset": 1, "remove": 1, "same_value": 0},
             **dict.fromkeys(("disabled_reasons_verified", "host_removal_suspends", "host_restore_recovers", "undo_redo_restores_presence"), True)}
    hotspots = [{"container": "inspector", "id": f"field_{i}", "hit": f"field_{i}", "rect": [8, i * 23, 184, 20]} for i in range(7)]
    hotspots.append({"container": "color_popup", "id": "picker", "hit": "picker", "rect": [300, 0, 24, 24]})
    inspector = {"window": [880, 640], "dpi": 1.0, "logical_width": 200, "hotspots": hotspots,
                 "containers": {"inspector": [8, 0, 184, 300], "color_popup": [300, 0, 180, 340]},
                 "errors": [{"id": f"error_{i}", "rect": [8, 175 + i * 36, 184, 32], "clipped": False} for i in range(2)],
                 **dict.fromkeys(("tab", "shift_tab", "enter", "escape_to_color"), True)}
    invalid = {"rejected": [{"field": f, "input": value, "undo_delta": 0, "error_shown": True,
                 "last_valid_preview": True, "focus_retained": True} for f, value in (
                     ("offset_x", "NaN"), ("offset_x", "33"), ("width", "-1"), ("width", "17"), ("rgba", "1.01"))],
               "negative_zero": {"canonical_bits": 0, "undo_delta": 0}, "reset_undo_delta": 1,
               **dict.fromkeys(("stored_invalid_layer_suppressed", "other_layer_visible", "reset_restores_layer", "undo_restores_invalid_value"), True)}
    before = {"undo": 0, "redo": 0, "dirty": False, "value": [8, 8], "overrides": []}
    commit = {"undo": 1, "redo": 0, "dirty": True, "value": [6, 7], "overrides": ["ui_shadow.offset"]}
    transactions = {"drag": {"before": before, "during": {**before, "value": [6, 7]}, "commit": commit,
        "undo": {**before, "redo": 1}, "redo": commit, "canceled": before, "late_release": before},
        "legacy_added_effect_fields": 0, "prefab_initial_fields": spec["prefab"]["instances"],
        **dict.fromkeys(("color_cancel", "focus_loss_cancel", "switch_selection_cancel", "play_stop", "reopen", "instances_isolated",
                        "source_propagation", "field_restore", "component_restore", "missing_source_keeps_links"), True)}
    effects = {**dict.fromkeys(("effect_stencil_writes", "hidden_mask_color_passes", "zero_fill_layers", "empty_text_layers",
               "alpha_zero_layers", "fully_clipped_layers", "missing_sprite_layers"), 0),
               **dict.fromkeys(("mask_aperture_unchanged", "glyph_hole_preserved", "projection_points_verified"), True)}
    input_obs = {}
    for size, factor in (("320x180", 1), ("1280x720", 4)):
        data = {"receivers": {"Host": "EffectButton", "EffectOnly": "UnderButton", "GroupPassThrough": "GroupUnder", "ZeroFillRect": "ZeroFillButton"},
                "link_clicks": {"glyph": 1, "effect_only": 0},
                "rects": {"EffectButton": [factor*v for v in (40,40,40,24)], "ZeroFillButton": [factor*v for v in (182,40,36,24)]}}
        input_obs[size] = {"effects": data, "control": data}
    zeros = dict.fromkeys(("coverage_samples_peak", "temporary_bytes_peak", "extra_draws_peak", "extra_passes_peak", "coverage_masks_peak",
                           "readbacks", "budget_bypassed_hosts", "budget_diagnostics"), 0)
    val = {"target": [1280, 720], "warmup_frames": 120, "measured_frames": 300, "image_hosts": 100, "text_hosts": 100,
           "visible_glyphs": 1000, "cpu_p95_ms": 1.0, "gpu_p95_ms": 1.0, **zeros}
    budget = {"off": val, "default": {**val, "coverage_samples_peak": 500000, "cpu_p95_ms": 1.5},
              "max": {**val, "coverage_samples_peak": 1000000, "cpu_p95_ms": 1.5},
              "pressure": {**val, "coverage_samples_peak": 4194304, "budget_bypassed_hosts": 5, "budget_diagnostics": 1,
                           "painter_order": True, "sentinel_bypassed": True, "empty_coverage_distinct": True}}
    return {"hosts": hosts, "inspector": inspector, "invalid": invalid, "transactions": transactions,
            "input": input_obs, "effects": effects, "budget": budget}


def synthetic_index(root):
    spec = read_json(PACK / "manifest.json")
    frames = {}
    for case, job in spec["jobs"].items():
        for size in job["sizes"]:
            key = f"{case}/{size[0]}x{size[1]}"
            roles = (*HOSTS, *job.get("game_controls", []), *(("editor_scene",) if "scene_roi" in job else ()))
            bg = (0, 0, 0, 0) if case in ("half_alpha", "soft_coverage") else (0, 0, 0, 255)
            image = Image.new("RGBA", size, bg)
            probes = spec["jobs"]["coverage"]["probes"] if case == "coverage_baked" else job["probes"]
            for probe in probes:
                expected = expected_probe(probe, size)
                pixel = tuple(expected) if "rgba" in probe else (255, 0, 0, expected)
                image.putpixel(scaled(probe["point"], size, job.get("native_px", False)), pixel)
            frames[key] = {"scene": job["scene"], "frame": spec["frame"]}
            for role in roles:
                path = f"{key}/{role}.png"
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                frame = image.copy()
                if case == "layer_order" and role in ("player", "editor_scene"):
                    # One LSB in Game/Player, a large Scene difference outside the ROI.
                    x, y = size[0] - 1, size[1] - 1
                    frame.putpixel((x, y), (0, 0, 0, 254 if role == "player" else 0))
                frame.save(root / path)
                frames[key][role] = path
    host = {"profile": "release", "sha256": "1" * 64, "adapter": "Synthetic RX 6800 XT", "backend": "Vulkan",
            "commands": [{"argv": ["synthetic"], "exit_code": 0}]}
    return {"version": 1, "synthetic": True, "candidate": "a" * 40, "hosts": dict.fromkeys(HOSTS, host),
            "frames": frames, "observations": synthetic_observations(spec)}


def self_test(output):
    from copy import deepcopy
    import subprocess
    import sys

    root = output / "synthetic"
    base = synthetic_index(root)
    results = []

    def run(name, data, expected, failing=None, *, allow_synthetic=True):
        index = root / f"{name}.json"
        index.write_text(json.dumps(data), encoding="utf-8")
        proof = output / name
        argv = [sys.executable, __file__, "--compare", str(index), "--out", str(proof), "--candidate", base["candidate"]]
        if allow_synthetic:
            argv.append("--allow-synthetic")
        child = subprocess.run(argv, capture_output=True, text=True, check=False)
        report = read_json(proof / "receipt.json")
        actual = [key for key, row in report.get("cases", {}).items() if row["status"] == "failed"]
        results.append({"name": name, "argv": argv, "expected_exit": expected, "exit_code": child.returncode,
                        "failed_cases": actual, "receipt": (proof / "receipt.json").relative_to(output).as_posix()})
        require(child.returncode == expected and (failing is None or actual == [failing]),
                f"{name}: unexpected exit/cases {child.returncode}, {actual}")

    def changed_pixel(report, case, role, point, pixel, name):
        entry = report["frames"][f"{case}/320x180"]
        with Image.open(root / entry[role]) as source:
            image = source.copy()
        image.putpixel(point, pixel)
        entry[role] = name + ".png"
        image.save(root / entry[role])

    run("positive", base, 0)
    run("synthetic-as-production", base, 1, allow_synthetic=False)
    negative = deepcopy(base)
    for role in HOSTS:
        changed_pixel(negative, "layer_order", role, (60, 55), (254, 255, 255, 255), "opaque-" + role)
    run("integer-probe", negative, 1, "CGE-UE-05")
    negative = deepcopy(base)
    for role in HOSTS:
        changed_pixel(negative, "half_alpha", role, (90, 50), (255, 0, 0, 18), "alpha-" + role)
    run("alpha-probe", negative, 1, "CGE-UE-06")
    negative = deepcopy(base)
    changed_pixel(negative, "outline_off", "player", (100, 100), (0, 0, 0, 253), "full-frame")
    run("alpha-only-full-frame", negative, 1, "CGE-UE-05")
    negative = deepcopy(base)
    changed_pixel(negative, "layer_order", "gizmos_off", (318, 179), (0, 0, 0, 254), "game-control")
    run("game-control-zero-delta", negative, 1, "CGE-UE-05")
    negative = deepcopy(base)
    changed_pixel(negative, "layer_order", "editor_scene", (39, 39), (0, 0, 0, 253), "scene-roi")
    run("scene-roi", negative, 1, "CGE-UE-05")
    negative = deepcopy(base)
    for role in HOSTS:
        changed_pixel(negative, "coverage_baked", role, (34, 34), (255, 0, 255, 255), "atlas-bleed-" + role)
    run("atlas-neighbor", negative, 1, "CGE-UE-06")
    negative = deepcopy(base)
    negative["observations"]["budget"]["pressure"]["coverage_samples_peak"] += 1
    run("budget-cap", negative, 1, "CGE-06")
    negative = deepcopy(base)
    negative["observations"]["invalid"]["negative_zero"]["canonical_bits"] = 2147483648
    run("negative-zero", negative, 1, "CGE-UE-03")
    negative = deepcopy(base)
    del negative["frames"]["legacy_bin/320x180"]
    run("missing-legacy-capture", negative, 1, "CGE-UE-04")
    return {"status": "passed", "trials": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--fixture-only", action="store_true")
    mode.add_argument("--self-test", action="store_true")
    mode.add_argument("--compare", type=Path, metavar="CAPTURES_JSON")
    parser.add_argument("--candidate", help="Full fixed Release candidate Git SHA, required with --compare")
    parser.add_argument("--allow-synthetic", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--out", type=Path, default=ROOT / EVIDENCE / ("verify-" + uuid4().hex[:12]))
    args = parser.parse_args()
    if args.compare and not args.candidate:
        parser.error("--compare requires --candidate")
    output = args.out.resolve()
    if not any(path.parts[-len(EVIDENCE.parts):] == EVIDENCE.parts for path in (output, *output.parents)):
        parser.error(f"--out must be under {EVIDENCE.as_posix()}")
    output.mkdir(parents=True)
    result = {"status": "failed"}
    try:
        if args.fixture_only:
            result = {"status": "passed", **fixture()}
        elif args.self_test:
            result = self_test(output)
        else:
            index_path = args.compare.resolve()
            index = read_json(index_path)
            require(not index.get("synthetic") or args.allow_synthetic, "synthetic evidence requires self-test mode")
            comparison = Compare(index, index_path.parent, args.candidate)
            result = comparison.run()
            result["status"] = "passed" if all(row["status"] == "passed" for row in result["cases"].values()) else "failed"
    except (KeyError, ValueError, OSError, TypeError, IndexError) as error:
        result["detail"] = str(error)
    finally:
        (output / "receipt.json").write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"CGE {result['status']}; {output / 'receipt.json'}")
    return 0 if result["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
