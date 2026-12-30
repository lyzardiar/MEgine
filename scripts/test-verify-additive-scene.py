import copy
import contextlib
import importlib.util
import io
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("verify_additive", Path(__file__).with_name("verify-additive-scene.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)


def members(scene, generation):
    root = f"{generation}:100"
    return {
        scene + suffix: {
            "handle": f"{generation}:{local}",
            "recordId": local if scene != "Additive" else local + 100,
            "instanceGeneration": generation,
            "localId": local,
            "parentHandle": root if suffix in {" Child", " Texture 103", " Texture 104"} else None,
        }
        for suffix, local in v.MEMBERS.items()
    }


def state(scene, generation, revision):
    return dict(
        entities=members(scene, generation), entityCount=7, mainScriptCount=0.0,
        runtimeError=None, main={"name": scene, "path": f"assets/scenes/{scene}.mscene.ron", "buildIndex": 0 if scene == "Outpost" else 2},
        additive=None, residency=[[1, 1], [generation + 1, 2]], revision=revision,
    )


def good(role, packaged=False, cooked_startup_label=False):
    rows = []
    current = None
    generation = 1
    for case, names in v.STEPS.items():
        for name in names.split():
            before, after = copy.deepcopy(current), copy.deepcopy(current)
            events, extras = [], {}
            if name == "startup":
                after, events = state("Outpost", generation, 1), v.INIT
                if cooked_startup_label:
                    after["main"]["path"] = v.cooked_path(v.OUTPOST)
            elif name in {"increment-main", "increment-preserved-main"}:
                after["mainScriptCount"] += 1.0
                events = [f"count:Outpost:{after['mainScriptCount']:.0f}"]
            elif (name.startswith("load-") and name not in v.ERRORS) or name == "reload-by-path":
                generation += 1
                after["entities"].update(members("Additive", generation))
                after["entityCount"] += 5
                after["additive"] = {"name": "Additive", "path": v.ADDITIVE, "buildIndex": 1}
                after["runtimeError"] = None
                after["residency"].append([generation + 1, 3])
                events = v.LOAD
            elif name in v.UNLOAD_STEPS:
                for suffix in v.MEMBERS:
                    del after["entities"]["Additive" + suffix]
                after["entityCount"] -= 5
                after["additive"] = after["runtimeError"] = None
                after["residency"].pop()
                events = v.UNLOAD
            elif name in v.ERRORS:
                path = v.ERROR_PATHS.get(name, "")
                if packaged and path:
                    path = v.cooked_path(path)
                message = f"{v.ERROR_ASSETS[name]}: {v.ERROR_CAUSES[name]}" if name in v.ERROR_ASSETS else "Injected failure"
                after["runtimeError"] = {"code": v.ERRORS[name], "path": path, "message": message}
            elif name == "single-success-with-additive":
                generation += 1
                after = state("Sanctum", generation, 2)
                events = v.UNLOAD + v.DESTROY + [event.replace("Outpost", "Sanctum") for event in v.INIT]
            elif name == "single-return":
                generation += 1
                after = state("Outpost", generation, 3)
                events = ["disable:Sanctum", "destroy:Sanctum"] + v.INIT
            elif name == "editor-stop":
                editor = role == "editor"
                extras["applicable"] = editor
                edit = dict(document=v.OUTPOST, dirty=True, undoDepth=1, selected=42, snapshot={})
                before = {"runtime": current, "edit": edit}
                after = {"edit": copy.deepcopy(edit), "runtimeActive": False} if editor else {"applicable": False}
                events = v.UNLOAD + v.DESTROY if editor else []
            event_rows = [{"message": "additive-probe:" + event} for event in events]
            if name == "throwing-callback":
                event_rows.append({"message": "ADDITIVE_PROBE_CALLBACK_ROLLBACK", "faultKind": "RuntimeException"})
            rows.append(dict(case=case, step=name, ok=True, before=before, after=after, events=event_rows, **extras))
            current = after
    return {"schemaVersion": 1, "host": role, "passed": True, "steps": rows}


def render_evidence(steps=8, memory=True, entity_offset=0):
    counts = {"Sanctum": 7 + entity_offset, "Outpost": 11 + entity_offset}
    base = [dict(scene=name, slots=[[i + 1, i + 2]], resident_count=1, entities=counts[name], badge_rgba=v.badge(name))
            for i, name in enumerate(v.RENDER_SCENES)]
    common = [3, 1]
    previous = [4, 2]
    baselines = {name: dict(entities=counts[name] + 1, resident_count=2, memory=(
        dict(allocated_bytes=8000 + i * 4096, reserved_bytes=32768) if memory else None))
        for i, name in enumerate(v.RENDER_SCENES)}
    shared = dict(upload_error={"code": "SceneCorruptOrUnsupported", "message": "scene texture upload: texture exceeds device bounds"},
                  failure_active_scene=v.OUTPOST, failure_on_destroy_calls=0, failure_identical_frame=True,
                  failure_identical_slots=[common, previous], clicks_after_failure=2.0, shared_slot=common,
                  requested_steps=steps, scene_baselines=baselines, steps=[])
    for i in range(1, steps + 1):
        name = v.RENDER_SCENES[(i - 1) % 2]
        exclusive = [4 + i % 2, i + 2]
        shared["steps"].append(dict(step=i, scene=name, resident_count=2, slots=[common, exclusive], previous_exclusive_slot=previous,
                                    exclusive_slot=exclusive, outpost_on_destroy_calls=int(name == "Sanctum"), previous_script_slot_released=True,
                                    badge_rgba=v.badge(name), shared_rgba=[80, 205, 122, 255], entities=baselines[name]["entities"],
                                    gpu_memory=copy.deepcopy(baselines[name]["memory"])))
        previous = exclusive
    return base, shared


def write_render_evidence(directory, base, shared, progress=None):
    base_path, shared_path, progress_path = (directory / path for path in v.RENDER_REPORTS)
    for path, value in ((base_path, base), (shared_path, shared)):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value), encoding="utf-8")
    if progress is None:
        progress = "".join(json.dumps(row) + "\n" for row in shared["steps"])
    progress_path.write_text(progress, encoding="utf-8")


class Tests(unittest.TestCase):
    def test_valid_reports(self):
        for role in ("editor", "player"):
            with self.subTest(role=role):
                v.reconcile(good(role), role)
        v.reconcile(good("player", packaged=True), "player", Path("package"))
        v.reconcile(good("player", packaged=True), "player")
        v.reconcile(good("player", packaged=True, cooked_startup_label=True), "player")

    def test_rejects_wrong_cooked_identity_and_diagnostic(self):
        for step, field, wrong, reason in (
            ("startup", "main", {"path": "other/Outpost.mscene.bin", "name": "Outpost", "buildIndex": 0}, "startup state drift"),
            ("load-by-index", "additive", {"path": v.cooked_path(v.ADDITIVE), "name": "Additive", "buildIndex": 2}, "additive slot"),
            ("missing-scene-file", "runtimeError", {"path": v.ERROR_PATHS["missing-scene-file"], "code": "SceneFileMissing"}, "wrong error path"),
            ("missing-dependency", "runtimeError", {"path": v.cooked_path(v.ERROR_PATHS["missing-dependency"]), "code": v.ERRORS["missing-dependency"], "message": "wrong asset"}, "wrong asset diagnostic"),
        ):
            with self.subTest(step=step):
                report = good("player", packaged=True)
                row = next(row for row in report["steps"] if row["step"] == step)
                row["after"][field] = wrong
                with self.assertRaisesRegex(ValueError, reason):
                    v.reconcile(report, "player")

    def test_package_runs_against_isolated_fault_copy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package = root / "package"
            output = root / "out"
            binary = "me-player.exe" if v.sys.platform == "win32" else "me-player"
            paths = {binary, "meproject.ron", "build-manifest.ron",
                     *(v.cooked_path(path) for path in (v.OUTPOST, v.ADDITIVE, v.SANCTUM, *v.ERROR_PATHS.values())),
                     *v.ERROR_ASSETS.values(), *(path + ".meta" for path in v.ERROR_ASSETS.values())}
            for path in paths:
                file = package / path
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(b"original")

            def launch(command, **_):
                project = output / "package-faults"
                self.assertEqual(command, [str(project / binary), "--nographics", "--verify-additive-scene", str(output), "--project", str(project)])
                (output / "verification.json").write_text(json.dumps(good("player", packaged=True)), encoding="utf-8")
                return subprocess.CompletedProcess(command, 0)

            with patch("subprocess.run", side_effect=launch):
                self.assertEqual(v.run_package(package, output), 0)
            summary = json.loads((output / "summary.json").read_text(encoding="utf-8"))
            fault_copy = Path(summary["fixture"])
            self.assertTrue(summary["passed"])
            for path in summary["faults"]["removed"]:
                self.assertFalse((fault_copy / path).exists())
            for path in summary["faults"]["corrupted"]:
                self.assertNotEqual((fault_copy / path).read_bytes(), b"original")
            for path in paths:
                self.assertEqual((package / path).read_bytes(), b"original")

            with self.assertRaisesRegex(ValueError, "outside"):
                v.run_package(package, package / "out")

    def test_rejects_specific_mutations(self):
        for mutation, reason in (
            ("order", "load event order"),
            ("record", "record identity collision"),
            ("retired-child", "retired identity reused"),
            ("drift", "main state drift"),
            ("load-count", "expected 5 additional live entities"),
            ("unload-count", "expected 5 fewer live entities"),
        ):
            with self.subTest(mutation=mutation):
                report = good("editor")
                rows = {row["step"]: row for row in report["steps"]}
                row = rows["load-by-index"]
                if mutation == "order":
                    row["events"][0], row["events"][1] = row["events"][1], row["events"][0]
                elif mutation == "record":
                    row["after"]["entities"]["Additive"]["recordId"] = 100
                elif mutation == "retired-child":
                    child = row["after"]["entities"]["Additive Child"]
                    rows["reload-by-path"]["after"]["entities"]["Additive Child"]["handle"] = child["handle"]
                elif mutation == "drift":
                    row["after"]["mainScriptCount"] = 99
                elif mutation == "load-count":
                    row["after"]["entityCount"] += 1
                else:
                    rows["unload-and-reentry"]["after"]["entityCount"] += 1
                with self.assertRaisesRegex(ValueError, reason):
                    v.reconcile(report, "editor")

    def test_missing_and_nonzero(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            report = root / "verification.json"
            for code, reason in ((0, "missing report"), (1, "subprocess returned nonzero")):
                with self.subTest(code=code):
                    report.write_text("stale report", encoding="utf-8")
                    with patch("subprocess.run", return_value=subprocess.CompletedProcess(["probe"], code)):
                        row = v.probe(["probe"], root / "probe", [report], lambda: self.fail("invalid report accepted"))
                    self.assertFalse(report.exists())
                    self.assertFalse(row["passed"])
                    self.assertEqual(row["exitCode"], code)
                    self.assertIn(reason, row["reason"])

    def test_render_step_configuration(self):
        with patch.dict(v.os.environ, {}, clear=True):
            self.assertEqual(v.configured_render_steps(), 8)
        for text, expected in (("2", 2), ("+008", 8), ("100", 100)):
            with patch.dict(v.os.environ, {v.RENDER_STEPS_ENV: text}):
                self.assertEqual(v.configured_render_steps(), expected)
        for text in ("", "0", "1", "9", "101", "102", " 8", "1_00", "１０", "18446744073709551616"):
            with self.subTest(text=text), patch.dict(v.os.environ, {v.RENDER_STEPS_ENV: text}):
                with self.assertRaisesRegex(ValueError, v.RENDER_STEPS_ENV):
                    v.configured_render_steps()

    def test_render_reconciliation_accepts_default_and_extended_steps(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            editor, player = root / "editor", root / "player"
            for steps in (8, 100):
                with self.subTest(steps=steps):
                    write_render_evidence(editor, *render_evidence(steps))
                    write_render_evidence(player, *render_evidence(steps, memory=False))
                    if steps == 8:
                        self.assertEqual(v.reconcile_render(editor)["Outpost"]["resident_count"], 2)
                    else:
                        with self.assertRaisesRegex(ValueError, "step count"):
                            v.reconcile_render(editor)
                    self.assertIsNone(v.reconcile_render(player, steps)["Outpost"]["memory"])
                    cmd = [v.__file__, "--reconcile-render", str(editor), str(player)]
                    with patch.object(v.sys, "argv", cmd), patch.dict(v.os.environ, {v.RENDER_STEPS_ENV: str(steps)}), contextlib.redirect_stdout(io.StringIO()) as stdout:
                        self.assertEqual(v.main(), 0)
                    self.assertIn(f"{steps} switches, {steps // 2} round trips, GPU allocator data available", stdout.getvalue())
                    self.assertIn("GPU allocator data unavailable", stdout.getvalue())
            write_render_evidence(player, *render_evidence(100, entity_offset=1))
            with patch.object(v.sys, "argv", cmd), patch.dict(v.os.environ, {v.RENDER_STEPS_ENV: "100"}), contextlib.redirect_stderr(io.StringIO()) as stderr:
                self.assertEqual(v.main(), 1)
            self.assertIn("Editor and Player entities differ", stderr.getvalue())
            with patch.object(v.sys, "argv", cmd[:-1] + [str(editor)]), contextlib.redirect_stderr(io.StringIO()) as stderr:
                with self.assertRaises(SystemExit) as error:
                    v.main()
            self.assertEqual(error.exception.code, 2)
            self.assertIn("requires separate Editor and Player output directories", stderr.getvalue())

    def test_render_rejects_duplicate_or_tampered_progress(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            base, shared = render_evidence()
            lines = [json.dumps(row) + "\n" for row in shared["steps"]]
            modified = json.dumps(dict(shared["steps"][0], entities=0)) + "\n"
            duplicate_key = '{"step": 1, ' + lines[0][1:]
            for progress, reason in (
                ("".join(lines[:-1]), "missing or incomplete step 8"),
                ("".join(lines).rstrip("\n"), "missing or incomplete step 8"),
                ("".join(lines + lines[-1:]), "extra steps"),
                ("".join(lines[:1] + lines[:-1]), "differs at step 2"),
                ("".join([modified] + lines[1:]), "differs at step 1"),
                ("".join([duplicate_key] + lines[1:]), "duplicate JSON object key"),
            ):
                with self.subTest(reason=reason):
                    write_render_evidence(root, base, shared, progress)
                    with self.assertRaisesRegex(ValueError, reason):
                        v.reconcile_render(root)
            (root / v.RENDER_REPORTS[2]).unlink()
            with self.assertRaises(FileNotFoundError):
                v.reconcile_render(root)

    def test_render_rejects_invalid_rows_even_when_both_artifacts_match(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for field, value, reason in (
                ("step", 2, "wrong number or scene order"),
                ("scene", "Outpost", "wrong number or scene order"),
                ("entities", True, "scene counts drift"),
                ("slots", [[3, 1], [3, 5]], "duplicate resident slot index"),
                ("previous_exclusive_slot", [4, 2], "exclusive generation drift"),
                ("exclusive_slot", [5, 3], "exclusive generation drift"),
                ("previous_script_slot_released", False, "script release drift"),
                ("outpost_on_destroy_calls", True, "script release drift"),
                ("badge_rgba", [233.0, 41, 85, 255], "pixels drift"),
                ("gpu_memory", None, "GPU allocator availability changed"),
                ("gpu_memory", {"allocated_bytes": 33000, "reserved_bytes": 32768}, "invalid GPU memory byte counters"),
                ("gpu_memory", {"allocated_bytes": 8001, "reserved_bytes": 32768}, "GPU allocated bytes grew"),
            ):
                with self.subTest(field=field, value=value):
                    base, shared = render_evidence()
                    shared["steps"][2][field] = value
                    write_render_evidence(root, base, shared)
                    with self.assertRaisesRegex(ValueError, reason):
                        v.reconcile_render(root)
            base, shared = render_evidence(memory=False)
            shared["steps"][2]["gpu_memory"] = {"allocated_bytes": 0, "reserved_bytes": 0}
            write_render_evidence(root, base, shared)
            with self.assertRaisesRegex(ValueError, "GPU allocator availability changed"):
                v.reconcile_render(root)
            shared["failure_identical_frame"] = False
            write_render_evidence(root, base, shared)
            with self.assertRaisesRegex(ValueError, "GPU failure state drift"):
                v.reconcile_render(root)

    def test_run_reports_additive_failures(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            extension = ".exe" if v.sys.platform == "win32" else ""
            for role in ("editor", "player"):
                (root / f"me-{role}{extension}").write_bytes(b"candidate")
            for code, reason in ((0, "missing report"), (1, "subprocess returned nonzero")):
                with self.subTest(code=code):
                    output = root / "out"
                    with patch("subprocess.run", return_value=subprocess.CompletedProcess(["probe"], code)):
                        self.assertEqual(v.run(root, output), 1)
                    summary = json.loads((output / "summary.json").read_text(encoding="utf-8"))
                    self.assertFalse(summary["passed"])
                    self.assertEqual([host["host"] for host in summary["hosts"]], ["editor", "player"])
                    for host in summary["hosts"]:
                        self.assertFalse(host["additive"]["passed"])
                        self.assertIn(reason, host["additive"]["reason"])


if __name__ == "__main__":
    unittest.main()
