"""Targeted contract tests with synthetic host evidence and real fixture inputs."""

import contextlib
import copy
import importlib.util
import io
from pathlib import Path
import shutil
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from PIL import Image


MODULE = importlib.util.spec_from_file_location("verify_lod", Path(__file__).with_name("verify-static-mesh-lod.py"))
lod = importlib.util.module_from_spec(MODULE)
MODULE.loader.exec_module(lod)


def encoded_frame(sample):
    legacy = sample["archive"].startswith("legacy_")
    size, target = sample["viewport"], sample["target"] + "View"
    frame = {"target": target, "target_size": size, "camera": None, "lod_view": None, "passes": []}
    if 0 in size:
        return frame
    height = sample.get("half_height")
    projection = "Orthographic" if height else "Perspective"
    depth = sample.get("depth", 8)
    view = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, -depth, 1]
    view_proj = view.copy()
    view_proj[5] = 1 / height if height else 1
    frame["camera"] = {"entity_bits": 21, "projection": projection, "view": view, "view_projection": view_proj}
    if not legacy:
        want = sample["expected"]
        if want["level"] is not None:
            member = SPEC["group"]["members"][want["level"]]
        center = sample["changes"].get("group_translation", [0, 0, 0])
        scale = sample["changes"].get("scale", [1, 1, 1])
        selection = {"group_stable_id": 10, "coverage": want["coverage"], "requested_level": want["requested_level"],
                     "effective_level": want["level"], "status": want["status"], "color_visible": want.get("color_visible", True),
                     "pixel_height": want["coverage"] * size[1], "world_sphere": {"center": center, "diameter": 2 * max(map(abs, scale))},
                     "unavailable_levels": [{"level": int(level), "member_issues": [[11 + int(level), reason]]} for level, reason in want.get("unavailable", {}).items()]}
        frame["lod_view"] = {"projection": projection, "projection_rect": [0, 0, *size], "selections": [selection], "pass_triangles": []}
    mode = 1 if legacy else lod.SHADOW_MODES[want.get("cast_shadows", "On")]
    passes = [("shadow_csm_pass", {"directional_shadow": {"cascade": 0}}, "main_shadow_triangles"),
              ("forward_pbr_pass", "forward", "forward_triangles")]
    if not legacy and want["local_shadow_triangles"]:
        passes.insert(1, ("shadow_local_pass[0]", {"local_shadow": {"slot": 0}}, "local_shadow_triangles"))
    for pass_index, (label, kind, field) in enumerate(passes):
        forward = kind == "forward"
        members = [(11, 12, lod.CUBE_INDEX_SHA256, None), (10, 12, lod.CUBE_INDEX_SHA256, None)] if legacy else []
        if not legacy and forward:
            members.append((20, 12, lod.CUBE_INDEX_SHA256, None))
        if not legacy and want[field]:
            renderer = member["stable_id"]
            source = {"group_stable_id": 10, "mesh_identity": renderer + 10, "member_stable_id": renderer,
                      "requested_level": want["requested_level"], "effective_level": want["level"], "coverage": want["coverage"]}
            members.append((renderer, want[field], member["index_sha256"], source))
        draws = []
        for i, (renderer, triangles, index_sha, provenance) in enumerate(members):
            source = {"renderer_stable_id": renderer, "mesh_identity": renderer + 10, "index_sha256": list(bytes.fromhex(index_sha)),
                      "cast_shadows": 0 if renderer == 20 else mode,
                      "color_decision": "shadows_only" if provenance and mode == 3 else
                      "outside_frustum" if provenance and want.get("color_visible") is False else "eligible"}
            two_sided = not forward and mode == 2
            pipeline = "fixture-pipe"
            if two_sided:
                pipeline = "me-render-point-shadow-2s-pipe" if "local_shadow" in kind else "me-render-shadow-2s-pipe"
            draws.append({"event_id": 10 * pass_index + i, "stage": "pbr_opaque" if forward else "shadow_caster",
                          "pipeline": pipeline, "cull_mode": None if two_sided else "Back",
                          "indices": [0, triangles * 3], "instances": [i, i+1], "base_vertex": 0, "index_offset_bytes": 0,
                          "source": source, "lod": provenance})
        frame["passes"].append({"pass_index": pass_index, "label": label, "kind": kind, "draws": draws})
        if not legacy:
            frame["lod_view"]["pass_triangles"].append({"pass_index": pass_index, "triangles": want[field]})
    return frame


def make_rows(directory, host, plan, archives):
    rows, reopens, orders = [], [], {}
    editor = host == "editor"
    for i, sample in enumerate(plan["frames"]):
        normal = encoded_frame(sample)
        suspended = 0 in sample["viewport"]
        row = {key: sample.get(key) for key in (*lod.IDENTITY, "viewport", "depth", "half_height", "sequence")}
        key = lod.frame_key(sample)
        orders[key] = orders.get(key, -1) + 1
        row.update(suspended=suspended, viewport_order=orders[key], simulation_frame=list(orders).index(key), error=None,
                   scene=str(archives[sample["archive"]]))
        row["ordinary" if editor else "normal"] = None if editor and suspended else normal
        row["debug"] = copy.deepcopy(row["ordinary" if editor else "normal"])
        rows.append(row)
        if suspended:
            row.update(ordinary_frame=None, debug_report=None, replay=None)
            continue
        paths = [directory / f"{i}-{mode}.png" for mode in ("normal", "replay")]
        Image.new("RGBA", sample["viewport"], (12, 45, 246, 255)).save(paths[0])
        shutil.copyfile(*paths)
        report = directory / f"{i}.ron"
        report.write_text("(synthetic: true)", encoding="utf-8")
        if editor:
            image_info = lambda path: {"path": path.name, "size": sample["viewport"]}
            row.update(ordinary_frame=image_info(paths[0]), debug_report=report.name,
                       replay={"last_step": 30, "image": image_info(paths[1]), "max_channel_difference": 0})
        else:
            _, totals = lod.validate_draws(normal, sample, SPEC, "synthetic source")
            row.update(normal_png=paths[0].name, debug_png=paths[1].name, debug_ron=report.name,
                       normal_pass_triangles=totals, debug_pass_triangles=totals,
                       replay={"last_step": 30, "step": 30, "max_channel_delta": 0, "camera_changed": bool(sample.get("replay_camera"))})
        if sample.get("replay_camera"):
            moved = encoded_frame({**sample, **sample["replay_camera"], "expected": lod.expected(0.5, 0, 0, 120, 120)})
            if editor:
                row.update(replay_other_view=moved, retained_forward_indices=144)
            else:
                other = directory / f"{i}-other.png"
                shutil.copyfile(paths[0], other)
                row.update(after_camera_change=moved, after_camera_change_png=other.name)
        if sample["archive"] in ("reopened_ron", "reopened_bin", "legacy_bin"):
            reopens.append({"same_draw_sequence": True, "same_rgba": True})
    return {"schema_version": 1, "exit_code": 0, "error": None, "frames": rows, "reopens": reopens}


SPEC = lod.read_json(lod.FIXTURE / "camera-script.json")


def write_manifest(directory):
    project = directory / "project"
    scenes = project / "assets/scenes"
    scenes.mkdir(parents=True)
    archives = {
        key: (lod.HISTORY / f"assets/scenes/Legacy41.mscene.{key[-3:]}" if key.startswith("legacy_")
              else scenes / (key + (".mscene.bin" if key.endswith("_bin") else ".mscene.ron")))
        for key in (*lod.ARCHIVES, "authored_ron", "authored_bin")
    }
    manifest = {"schema_version": 1, "project": str(project), "legacy_project": str(lod.HISTORY), "group": 10, "camera": 21,
                "members": [], "archives": [], "camera_script_blake3": lod.blake3_digest(lod.FIXTURE / "camera-script.json")}
    for key, path in archives.items():
        if key.startswith("legacy_"):
            relative = path.relative_to(lod.HISTORY)
        else:
            path.write_bytes(b"MSCENE43" if key.endswith("_bin") else b"(synthetic:true)")
            relative = path.relative_to(project)
        manifest[lod.ARCHIVES.get(key, key)] = relative.as_posix()
        manifest["archives"].append({"path": relative.as_posix(), "blake3": lod.blake3_digest(path)})
    for original in lod.fixture_members(SPEC):
        mesh = original["mesh"]
        member = {"stable_id": original["stable_id"], "mesh": mesh, "index_count": original["triangles"] * 3}
        for suffix, field in (("", "blake3"), (".meta", "meta_blake3")):
            path = project / (mesh + suffix)
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(lod.FIXTURE / (mesh + suffix), path)
            member[field] = lod.blake3_digest(path)
        manifest["members"].append(member)
    lod.write_json(directory / "project-manifest.json", manifest)
    return archives


def write_author_report(directory, editor):
    def state(undo, resolved=True):
        return {"undo": undo, "redo": 0, "dirty": False, "author": {"levels": [{"members": [{"id": 11, "resolved": resolved}]}]}}

    confirmations = ["author-entry", "threshold-confirmed", "member-confirmed", "LodGroup_Center_0-confirmed", "LodGroup_Center_1-confirmed",
                     "LodGroup_Center_2-confirmed", "LodGroup_Diameter-confirmed", "bounds-recomputed"]
    states = {
        "add-component": {"added": state(1)},
        "author-input-and-bounds": {**{name: state(i) for i, name in enumerate(confirmations)}, "threshold-cancel": state(1),
                                    "threshold-same": state(1), "threshold-invalid-order": state(1), "bounds-same": state(7)},
        "level-count-and-undo": {"levels-entry": state(1)},
        "scene-preview-and-member-identity": {**{key: state(1, False) for key in ("deleted-member-stable-reference",
                                               "forced-missing-zero-transactions", "cull-zero-transactions", "auto-zero-transactions",
                                               "same-name-mesh-keeps-missing-id")}, "undo-delete-reconnects-original-id": state(0)},
        "archives-and-play-stop": {"archive-author-input": state(1), "reopen-ron": state(0), "reopen-binary": state(0),
                                   "play-author-entry": state(1), "stop-restores-author-and-history": state(1)},
    }
    lod.write_json(directory / "ld-07-editor-report.json", {
        "schema_version": 1, "id": "LD-07", "exit_code": 0, "error": None, "window": [880, 640], "inspector_width": 200,
        "binary_blake3": lod.blake3_digest(editor),
        "probe": {"cases": [{"name": name, "passed": True, "error": None,
                             "steps": [{"step": key, "state": sample} for key, sample in case.items()]} for name, case in states.items()]},
    })


class ReconciliationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        lod.OUTPUT_ROOT.mkdir(parents=True, exist_ok=True)
        cls.scratch = tempfile.TemporaryDirectory(dir=lod.OUTPUT_ROOT, prefix="contract-test-")
        cls.addClassCleanup(cls.scratch.cleanup)
        cls.directory = Path(cls.scratch.name)
        cls.plan_path = cls.directory / "plan.json"
        cls.manifest = cls.directory / "project-manifest.json"
        cls.player_dir = cls.directory / "player"
        cls.player_dir.mkdir()
        cls.plan = lod.build_plan(SPEC)
        lod.write_json(cls.plan_path, cls.plan)
        cls.archives = {key: cls.directory / f"{key}.mscene" for key in lod.ARCHIVES}
        cls.editor = make_rows(cls.directory, "editor", cls.plan, cls.archives)
        cls.player = make_rows(cls.player_dir, "player", cls.plan, cls.archives)
        cls.editor.update(project_manifest=cls.manifest.name, author_report="ld-07-editor-report.json", plan_blake3=lod.blake3_digest(cls.plan_path))
        cls.player.update(project_manifest=str(cls.manifest), plan=str(cls.plan_path))

    def reconcile(self, host, mutate=None):
        report = copy.deepcopy(self.editor if host == "editor" else self.player)
        if mutate:
            mutate(report)
        receipt = {"sha256": {}}
        directory = self.directory if host == "editor" else self.player_dir
        lod.validate_host(report, host, directory, self.plan_path, self.plan["frames"], SPEC, self.archives, receipt)
        return receipt

    def index(self, case, frame, archive="counting"):
        return next(i for i, row in enumerate(self.plan["frames"]) if (row["case"], row["frame"], row["archive"]) == (case, frame, archive))

    def test_full_two_host_plan_and_reopens(self):
        self.assertEqual([row["target"] for row in self.plan["frames"][:4]], ["Game", "Scene", "Scene", "Game"])
        self.assertEqual(len(self.plan["frames"]), 64)
        for host in ("editor", "player"):
            receipt = self.reconcile(host)
            self.assertEqual(len(receipt["reopens"][host]), 27)

    def test_missing_frame_rejected(self):
        with self.assertRaisesRegex(lod.ValidationError, "expected 64 samples"):
            self.reconcile("editor", lambda report: report["frames"].pop())

    def test_ld04_plan_cannot_weaken_narrow_shadow_truth(self):
        spec = copy.deepcopy(SPEC)
        spec["cases"][3]["frames"][1][0][-1] = 0
        with self.assertRaisesRegex(lod.ValidationError, "narrow Forward 0 / CSM 48"):
            lod.build_plan(spec)

    def test_reordered_frame_and_split_simulation_rejected(self):
        with self.assertRaises(lod.ValidationError):
            self.reconcile("editor", lambda report: report["frames"].reverse())
        with self.assertRaisesRegex(lod.ValidationError, "same simulation"):
            self.reconcile("editor", lambda report: report["frames"][1].update(simulation_frame=9000))

    def test_unexpected_renderer_rejected(self):
        with self.assertRaisesRegex(lod.ValidationError, "unexpected independent Renderer"):
            self.reconcile("player", lambda report: report["frames"][0]["normal"]["passes"][-1]["draws"][0]["source"].update(renderer_stable_id=21))

    def test_index_range_and_index_identity_rejected(self):
        def draw(report):
            return report["frames"][0]["normal"]["passes"][0]["draws"][0]
        with self.assertRaisesRegex(lod.ValidationError, "index range"):
            self.reconcile("player", lambda report: draw(report).update(indices=[0, 141]))
        with self.assertRaisesRegex(lod.ValidationError, "uploaded indices"):
            self.reconcile("player", lambda report: draw(report)["source"].update(index_sha256=[0] * 32))

    def test_ld04_narrow_requires_real_directional_draw(self):
        index = self.index("LD-04", 1)
        with self.assertRaisesRegex(lod.ValidationError, "directional encoded 0 triangles"):
            self.reconcile("player", lambda report: report["frames"][index]["debug"]["passes"][0].update(draws=[]))

    def test_wrong_reported_pass_total_rejected(self):
        with self.assertRaisesRegex(lod.ValidationError, "pass totals disagree"):
            self.reconcile("player", lambda report: report["frames"][0]["normal_pass_triangles"][0].update(lod_triangles=0))

    def test_ld06_two_sided_shadow_lanes(self):
        sample = self.plan["frames"][self.index("LD-06", 2)]
        lod.validate_draws(encoded_frame(sample), sample, SPEC, "LD-06 TwoSided")
        for label, wrong_pipeline in (("shadow_csm_pass", "me-render-point-shadow-2s-pipe"),
                                      ("shadow_local_pass[0]", "me-render-shadow-2s-pipe")):
            for field, value, error in (
                ("pipeline", wrong_pipeline, "TwoSided shadow requires"),
                ("cull_mode", "Back", "without culling"),
                ("cast_shadows", lod.SHADOW_MODES["On"], "caster shadow mode differs"),
                ("indices", [0, 141], "index range"),
                ("index_sha256", [0] * 32, "uploaded indices"),
            ):
                with self.subTest(pass_label=label, field=field):
                    frame = encoded_frame(sample)
                    draw = next(entry["draws"][0] for entry in frame["passes"] if entry["label"] == label)
                    target = draw["source"] if field in ("cast_shadows", "index_sha256") else draw
                    target[field] = value
                    with self.assertRaisesRegex(lod.ValidationError, error):
                        lod.validate_draws(frame, sample, SPEC, "LD-06 TwoSided")
        frame = encoded_frame(sample)
        next(entry for entry in frame["passes"] if entry["label"] == "shadow_local_pass[0]")["draws"].clear()
        with self.assertRaisesRegex(lod.ValidationError, "local encoded 0 triangles, expected 48"):
            lod.validate_draws(frame, sample, SPEC, "LD-06 TwoSided")

    def test_ld06_retained_range_rejected(self):
        held = self.index("LD-06", 4)
        with self.assertRaisesRegex(lod.ValidationError, "index range"):
            self.reconcile("editor", lambda report: report["frames"][held]["debug"]["passes"][-1]["draws"][-1].update(indices=[0, 360]))

    def test_reopen_legacy_order_rejected(self):
        def reverse(report):
            row = report["frames"][self.index("LD-07", 0, "legacy_bin")]
            for evidence in (row["ordinary"], row["debug"]):
                draws = evidence["passes"][0]["draws"]
                draws.reverse()
                draws[0]["event_id"], draws[1]["event_id"] = 0, 1
        with self.assertRaisesRegex(lod.ValidationError, "changed ordered geometry"):
            self.reconcile("editor", reverse)

    def test_decoded_alpha_delta_overrules_zero_receipt(self):
        image = self.player_dir / "changed-alpha.png"
        Image.new("RGBA", (800, 400), (12, 45, 246, 254)).save(image)
        with self.assertRaisesRegex(lod.ValidationError, "maximum channel difference is 1"):
            self.reconcile("player", lambda report: report["frames"][0].update(debug_png=image.name))

    def test_failure_returns_nonzero_with_receipt(self):
        with patch.object(lod, "verify", side_effect=lod.ValidationError("fixture failure")), contextlib.redirect_stderr(io.StringIO()):
            result = lod.main(["--editor", "fake-editor", "--player", "fake-player", "--output", str(self.directory)])
        receipt = lod.read_json(next(self.directory.glob("run-*/receipt.json")))
        self.assertEqual(result, 1)
        self.assertEqual(receipt["exit_code"], 1)
        self.assertEqual(receipt["error"], "fixture failure")

    def test_launch_contract_and_combined_receipt(self):
        output = self.directory / "launcher"
        output.mkdir()
        binaries = {role: output / (role + ".exe") for role in ("me-editor", "me-player")}
        for role, path in binaries.items():
            path.write_text(role, encoding="ascii")
        candidate = output / "candidate.json"
        lod.write_json(candidate, {"source": {"commit": "f" * 40}, "build_exit": 0, "configuration": {"profile": "release"},
                                  "artifacts": {role: {"sha256": lod.sha256(path)} for role, path in binaries.items()}})
        archives = None

        def native_stub(argv, **_):
            nonlocal archives
            plan_path = Path(argv[argv.index("--static-mesh-lod-plan") + 1])
            plan = lod.read_json(plan_path)
            self.assertEqual(len(plan["frames"]), 64)
            if "--verify-static-mesh-lod" in argv:
                self.assertIn("--nographics", argv)
                directory = Path(argv[argv.index("--verify-static-mesh-lod") + 1])
                archives = write_manifest(directory)
                write_author_report(directory, binaries["me-editor"])
                report = make_rows(directory, "editor", plan, archives)
                report.update(project_manifest="project-manifest.json", author_report="ld-07-editor-report.json",
                              plan_blake3=lod.blake3_digest(plan_path))
                lod.write_json(directory / "editor-frames.json", report)
            else:
                self.assertIn("--frame-debug-capture", argv)
                self.assertIn("--headless-capture", argv)
                directory = Path(argv[argv.index("--headless-capture") + 1]).parent
                report = make_rows(directory, "player", plan, archives)
                report.update(project_manifest=str(plan_path.parent / "project-manifest.json"), plan=str(plan_path))
                lod.write_json(directory / "player-frames.json", report)
            return SimpleNamespace(returncode=0)

        with patch.object(lod.subprocess, "run", side_effect=native_stub), contextlib.redirect_stdout(io.StringIO()):
            result = lod.main(["--editor", str(binaries["me-editor"]), "--player", str(binaries["me-player"]),
                               "--candidate", str(candidate), "--output", str(output)])
        receipt = lod.read_json(next(output.glob("run-*/receipt.json")))
        self.assertEqual((result, receipt["exit_code"]), (0, 0), receipt.get("error"))
        self.assertEqual([command["host"] for command in receipt["commands"]], ["editor", "player"])
        self.assertEqual([command["exit_code"] for command in receipt["commands"]], [0, 0])
        self.assertEqual(receipt["author"]["cases"][-1], "archives-and-play-stop")


if __name__ == "__main__":
    unittest.main()
