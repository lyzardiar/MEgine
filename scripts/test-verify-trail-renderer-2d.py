"""Synthetic, engine-free contract and failure tests."""

import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image


SCRIPT = Path(__file__).with_name("verify-trail-renderer-2d.py")
SPEC = importlib.util.spec_from_file_location("trail_verifier", SCRIPT)
VERIFY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFY)
ARTIFACTS = SCRIPT.resolve().parents[1] / "tmp/docs-artifacts/trail-renderer-2d/task_3119a49a"


def save_image(path, image):
    image.save(path)
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fixture_steps(case_id):
    points, decisions, queues, width, color = VERIFY.TRACKS[case_id]
    strip_ids = {}
    steps = []
    for index, queue in enumerate(queues):
        strips = []
        for births in queue.split("|") if queue else ():
            strip_id = strip_ids.get(births[0], index + 10)
            samples = []
            for offset, birth in enumerate(map(int, births)):
                strip_ids[str(birth)] = strip_id
                rgba = [channel / 255 for channel in color]
                full_width = width
                if case_id.startswith("TR-01"):
                    fraction = offset / max(1, len(births) - 1)
                    full_width = 2 + 2 * fraction
                    rgba = [1, 1, 1, fraction] if case_id.endswith(".alpha") else [fraction] * 3 + [1]
                samples.append({"birth_step": birth, "xy": points[birth], "width": full_width, "rgba_linear": rgba})
            strips.append({"id": strip_id, "samples": samples})
        expired = [index - 2] if (case_id == "TR-04" and index in (2, 3)) or (case_id == "TR-04.same_step" and index == 2) else []
        evicted = [index - 3] if case_id == "TR-05" and index >= 3 else []
        steps.append({"step": index, "observed_xy": points[index], "decision": VERIFY.DECISIONS[decisions[index]],
                      "expired_steps": expired, "evicted_steps": evicted, "strips": strips})
    return steps


def draw(event, stable_id, kind, *path):
    return {"event_id": event, "sources": [{"id": stable_id, "kind": kind, "sort_path": path, "geometry_range": [0, 6]}]}


def frame_draws(case_id, state):
    trail = draw(12, "trail", "Trail", ("Foreground", 50))
    if case_id == "TR-06" and state == "group_disabled":
        return [draw(10, "blue", "Sprite", ("Gameplay", -1)), draw(11, "green", "Sprite", ("Gameplay", 1)),
                trail, draw(13, "yellow", "Sprite", ("Foreground", 60))]
    if case_id == "TR-06" and state == "same_key":
        return [draw(10, "trail", "Sprite", ("Foreground", 50)), trail]
    if case_id in ("TR-06", "TR-07"):
        draws = [
            draw(10, "blue", "Sprite", ("Gameplay", -1)), draw(12, "trail", "Trail", ("Gameplay", 0), ("Foreground", 50)),
            draw(15, "yellow", "Sprite", ("Gameplay", 0), ("Foreground", 60)), draw(18, "green", "Sprite", ("Gameplay", 1)),
        ]
        return draws[:{"before_trail": 1, "through_trail": 2}.get(state, len(draws))]
    visible = {
        "TR-01": ("s2", "s3"), "TR-01.parent": ("s2", "s3"), "TR-01.same_frame": ("s3",), "TR-01.alpha": ("s3",),
        "TR-02": ("s1", "s2"), "TR-03": ("s2", "s3"), "TR-04": ("s1", "s6"),
        "TR-04.same_step": ("s2",), "TR-05": ("s2", "s3", "s4"),
    }
    return [trail] if state in visible.get(case_id, ()) else []


def fixture(folder, editor):
    folder.mkdir()
    cases = {}
    for case_id in VERIFY.TRACKS.keys() | VERIFY.FRAMES.keys():
        steps = fixture_steps(case_id) if case_id in VERIFY.TRACKS else []
        case = cases[case_id] = {"steps": steps, "frames": {}}
        states = VERIFY.FRAMES.get(case_id, {}).copy()
        if case_id == "TR-08" and editor:
            states.update(VERIFY.EDITOR_FRAMES)
            case["steps"] = fixture_steps("TR-01")
        for state, probes in states.items():
            image = Image.new("RGBA", (128, 96), (0, 0, 0, 255))
            for point, rgba in probes.items():
                image.putpixel(point, rgba)
            if state == "unfrozen":
                image.putpixel((18, 47), (255, 255, 255, 255))
            filename = f"{case_id}-{state}.png"
            case["frames"][state] = {"image": filename, "sha256": save_image(folder / filename, image),
                                     "probes": [[*point, *rgba] for point, rgba in probes.items()],
                                     "draws": frame_draws(case_id, state)}
    cases["TR-01.parent"]["checks"] = {"child_local_xy": [[0, 0]] * 4}
    cases["TR-01.same_frame"]["checks"] = {"render_frame_ids": [0, 1, 2, 2]}
    for name, incoming, outgoing in (
        ("TR-02", [[2, 2], [6, -2]], [[2, 2], [6, -2]]),
        ("TR-02.acute", [[1, 1], [7, -1]], [[1, 1], [7, -1]]),
        ("TR-02.reverse", [[4, 2], [4, -2]], [[4, -2], [4, 2]]),
    ):
        cases[name]["checks"] = {"join": {"incoming": incoming, "outgoing": outgoing, "connector_triangles": 0}}
    cases["TR-08"]["checks"] = {
        name: {"passed": True, "evidence": {"baseline_sha256": "a" * 64, "scene": "legacy2d.ron", "trail": None}}
        for name in ("legacy_ron", "legacy_binary")
    }
    if editor:
        cases["TR-08"]["checks"].update({name: {"passed": True, "evidence": "synthetic operation"} for name in VERIFY.EDITOR_CHECKS})
        cases["TR-08"]["checks"]["paused_remove_reattach"]["evidence"] = {
            key: {"decision": "seed", "step": step, "strips": [{"samples": [{"birth_step": step}]}]}
            for key, step in (("seed", 7), ("fixed_first", 8))
        }
    return {"schema_version": 1, "cases": cases}


class ComparatorTests(unittest.TestCase):
    def setUp(self):
        ARTIFACTS.mkdir(parents=True, exist_ok=True)
        temporary = tempfile.TemporaryDirectory(dir=ARTIFACTS)
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.editor_path, self.player_path = root / "editor/report.json", root / "player/report.json"
        self.editor, self.player = fixture(self.editor_path.parent, True), fixture(self.player_path.parent, False)

    def write(self):
        for path, value in ((self.editor_path, self.editor), (self.player_path, self.player)):
            path.write_text(json.dumps(value), encoding="utf-8")

    def compare(self):
        self.write()
        return VERIFY.compare(self.editor_path, self.player_path)

    def reject(self, case_id, expected):
        result = self.compare()
        self.assertEqual(result["exit_code"], 1, result)
        self.assertTrue(any(expected in item for item in result["cases"][case_id]["differences"]), result)

    def pixel(self, case, frame, point, color, *, both=False, report_probe=False):
        sides = [(self.editor_path, self.editor)]
        if both:
            sides.append((self.player_path, self.player))
        for path, report in sides:
            payload = report["cases"][case]["frames"][frame]
            image_path = path.parent / payload["image"]
            with Image.open(image_path) as source:
                image = source.copy()
            image.putpixel(point, color)
            payload["sha256"] = save_image(image_path, image)
            if report_probe:
                for probe in payload["probes"]:
                    if tuple(probe[:2]) == point:
                        probe[2:] = color

    def test_cli_accepts_correct_reports(self):
        self.write()
        output = self.editor_path.parent / "verdict.json"
        command = [sys.executable, "-B", str(SCRIPT), "--editor", str(self.editor_path),
                   "--player", str(self.player_path), "--output", str(output)]
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", check=False)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        verdict = json.loads(output.read_text(encoding="utf-8"))
        self.assertEqual(verdict["exit_code"], 0)
        self.assertEqual(len(verdict["cases"]), 15)
        self.assertTrue(all(case["passed"] for case in verdict["cases"].values()))
        self.assertTrue(verdict["cases"]["TR-08"]["editor_author"]["passed"])
        self.player["cases"]["TR-05"]["steps"][3]["evicted_steps"] = [1]
        self.write()
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", check=False)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertFalse(json.loads(output.read_text(encoding="utf-8"))["cases"]["TR-05"]["passed"])
        self.player_path.write_text('{"schema_version":1,"cases":{},"cases":{}}', encoding="utf-8")
        done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", check=False)
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)

    def test_runtime_aliases_and_sort_sources(self):
        self.write()
        data = self.editor
        cases = data["cases"]
        cases["TR-01.multi_step"] = cases.pop("TR-01.same_frame")
        cases["TR-02.reversal"] = cases.pop("TR-02.reverse")
        frames = cases["TR-06"]["frames"]
        frames["s3"] = frames.pop("group_enabled")
        cases["TR-06.disabled_group"] = {"frames": {"s3": frames.pop("group_disabled")}}
        cases["TR-06.same_entity"] = {"frames": {"s3": frames.pop("same_key")}}
        frames = cases["TR-07"]["frames"]
        for canonical, actual in (("live", "s3"), ("last_after_mutation", "last_after_live_change"), ("unfrozen", "live_after_release")):
            frames[actual] = frames.pop(canonical)
        self.editor_path.write_text(json.dumps(data), encoding="utf-8")
        normalized = VERIFY.read_report(self.editor_path)
        self.assertIn("TR-01.same_frame", normalized)
        self.assertIn("TR-02.reverse", normalized)
        self.assertIn("group_disabled", normalized["TR-06"]["frames"])
        self.assertIn("unfrozen", normalized["TR-07"]["frames"])
        draws = VERIFY.read_draws([{"event_id": 0, "sources": [{"object": 3, "type": "Trail", "sort_path": [{"key": [100, 0, 0, 0]}], "geometry_range": [0, 6]}]}])
        self.assertEqual(VERIFY.flat(draws), [("trail", "Trail", (("Gameplay", 0),))])

    def test_corner_is_recomputed_from_raw_triangles(self):
        geometry = self.editor["cases"]["TR-02"]["checks"]["join"]
        geometry["triangles"] = [[[0, 0], [0, 0], [2, 2]], [[0, 0], [6, -2], [2, 2]], [[2, 2], [6, -2], [0, 0]], [[6, -2], [0, 0], [0, 0]]]
        check = VERIFY.Differences()
        VERIFY.verify_corner("TR-02", self.editor["cases"]["TR-02"], check)
        self.assertEqual(check.items, [])
        geometry["triangles"][0][2] = [3, 2]
        VERIFY.verify_corner("TR-02", self.editor["cases"]["TR-02"], check)
        self.assertTrue(check.items)

    def test_rejects_expired_sample_on_both_ends(self):
        for report in (self.editor, self.player):
            steps = report["cases"]["TR-04"]["steps"]
            steps[2]["strips"] = steps[1]["strips"]
        self.reject("TR-04", "strip sample births")

    def test_rejects_bridge_in_reports_and_pixels(self):
        queue = self.player["cases"]["TR-03"]["steps"][3]["strips"]
        queue[0]["samples"].extend(queue.pop()["samples"])
        self.pixel("TR-03", "s3", (25, 47), (255, 0, 255, 255), both=True, report_probe=True)
        result = self.compare()
        differences = result["cases"]["TR-03"]["differences"]
        self.assertEqual(result["exit_code"], 1)
        self.assertTrue(any("strips expected" in item for item in differences))
        self.assertTrue(any("probe (25, 47): expected (0, 0, 0, 255)" in item for item in differences))

    def test_rejects_budget_reason(self):
        step = self.editor["cases"]["TR-05"]["steps"][3]
        step["expired_steps"], step["evicted_steps"] = [0], []
        self.reject("TR-05", "evicted_steps expected [0]")

    def test_rejects_wrong_layer_path_and_order(self):
        frames = self.player["cases"]["TR-06"]["frames"]
        frames["group_enabled"]["draws"][1]["sources"][0]["sort_path"] = [("Foreground", 50)]
        tied = frames["same_key"]["draws"]
        tied[0]["sources"], tied[1]["sources"] = tied[1]["sources"], tied[0]["sources"]
        result = self.compare()
        self.assertEqual(result["exit_code"], 1)
        differences = result["cases"]["TR-06"]["differences"]
        self.assertTrue(any("source order/paths" in item for item in differences))
        self.assertTrue(any("Sprite before Trail" in item for item in differences))

    def test_rejects_frozen_tail_one_byte_off_probe(self):
        self.pixel("TR-07", "last_after_mutation", (0, 0), (1, 0, 0, 255), both=True)
        self.reject("TR-07", "frozen target differs from live byte-for-byte")

    def test_rejects_incorrect_draw_prefix(self):
        self.editor["cases"]["TR-07"]["frames"]["through_trail"]["draws"].pop()
        self.reject("TR-07", "incorrect encoded Draw prefix")

    def test_rejects_missing_probe_on_both_ends(self):
        for report in (self.editor, self.player):
            report["cases"]["TR-01"]["frames"]["s3"]["probes"].pop()
        self.reject("TR-01", "missing probe")

    def test_rejects_probe_disagreeing_with_png(self):
        self.pixel("TR-01", "s2", (18, 47), (208, 207, 207, 255))
        self.reject("TR-01", "differs from PNG")

    def test_gray_and_full_target_tolerance(self):
        self.pixel("TR-01", "s2", (18, 47), (208, 207, 206, 255), both=True, report_probe=True)
        self.pixel("TR-01", "s3", (0, 0), (1, 0, 0, 255))
        self.assertEqual(self.compare()["exit_code"], 0)
        self.pixel("TR-01", "s3", (0, 0), (2, 0, 0, 255))
        self.reject("TR-01", "maximum channel delta is 2")

    def test_probe_bytes_must_match_between_ends(self):
        self.pixel("TR-01", "s2", (18, 47), (208, 207, 207, 255), report_probe=True)
        self.reject("TR-01", "cross-end probe coordinates or RGBA bytes differ")

    def test_gray_alpha_exact_and_linear_tolerance(self):
        self.pixel("TR-01", "s2", (18, 47), (207, 207, 207, 254), both=True, report_probe=True)
        self.editor["cases"]["TR-01"]["steps"][3]["strips"][0]["samples"][1]["width"] = 3.0000005
        self.player["cases"]["TR-01"]["steps"][3]["strips"][0]["samples"][1]["rgba_linear"][3] = 0.999998
        differences = self.compare()["cases"]["TR-01"]["differences"]
        self.assertTrue(any("probe (18, 47): expected" in item for item in differences))
        self.assertTrue(any("rgba_linear expected" in item for item in differences))
        self.assertFalse(any("width expected" in item for item in differences))

    def test_rejects_missing_editor_author_evidence_and_ignores_player_omission(self):
        self.assertEqual(self.compare()["exit_code"], 0)
        del self.editor["cases"]["TR-08"]["checks"]["drag_escape"]
        self.reject("TR-08", "Editor/author/drag_escape")
        self.assertFalse(self.compare()["cases"]["TR-08"]["editor_author"]["passed"])

    def test_reattach_is_required_only_for_the_editor(self):
        self.assertEqual(self.compare()["exit_code"], 0)
        frame = self.editor["cases"]["TR-08"]["frames"].pop("reattach_empty")
        self.reject("TR-08", "Editor/author/reattach_empty")
        self.editor["cases"]["TR-08"]["frames"]["reattach_empty"] = frame
        self.player["cases"]["TR-08"]["frames"]["reattach_empty"] = self.player["cases"]["TR-08"]["frames"]["legacy_ron_loaded"]
        self.reject("TR-08", "unexpected Editor-only frames")

    def test_reattach_rejects_stale_pixels_draws_and_seed_samples(self):
        self.pixel("TR-08", "reattach_empty", (1, 1), (100, 11, 18, 255))
        case = self.editor["cases"]["TR-08"]
        case["frames"]["reattach_empty"]["draws"] = [draw(12, "trail", "Trail", ("Foreground", 50))]
        evidence = case["checks"]["paused_remove_reattach"]["evidence"]
        evidence["seed"]["strips"][0]["samples"].append({"birth_step": 6})
        evidence["fixed_first"]["decision"] = "append"
        verdict = self.compare()["cases"]["TR-08"]["editor_author"]
        self.assertFalse(verdict["passed"])
        failures = "\n".join(verdict["differences"])
        for expected in ("pixels differ from edit_before", "still drawn", "sample born at s7", "new seed at s8"):
            self.assertIn(expected, failures)

    def test_rejects_separating_the_fixed_substeps_into_different_frames(self):
        self.player["cases"]["TR-01.same_frame"]["checks"]["render_frame_ids"] = [0, 1, 2, 3]
        self.reject("TR-01.same_frame", "same render frame")

    def test_rejects_invalid_geometry_and_png_hash(self):
        self.editor["cases"]["TR-02.acute"]["checks"]["join"]["incoming"] = [[-1, 2], [9, -2]]
        self.player["cases"]["TR-02"]["frames"]["s2"]["sha256"] = "0" * 64
        result = self.compare()
        self.assertEqual(result["exit_code"], 1)
        self.assertTrue(any("capped at 4" in item for item in result["cases"]["TR-02.acute"]["differences"]))
        self.assertTrue(any("SHA-256 mismatch" in item for item in result["cases"]["TR-02"]["differences"]))


if __name__ == "__main__":
    unittest.main()
