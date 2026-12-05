import copy
import importlib.util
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


def good(role):
    rows = []
    current = None
    generation = 1
    for case, names in v.STEPS.items():
        for name in names.split():
            before, after = copy.deepcopy(current), copy.deepcopy(current)
            events, extras = [], {}
            if name == "startup":
                after, events = state("Outpost", generation, 1), v.INIT
            elif name in {"increment-main", "increment-preserved-main"}:
                after["mainScriptCount"] += 1.0
                events = [f"count:Outpost:{after['mainScriptCount']:.0f}"]
            elif (name.startswith("load-") and name not in v.ERRORS) or name == "reload-by-path":
                generation += 1
                after["entities"].update(members("Additive", generation))
                after["entityCount"] += 5
                after["additive"] = {"name": "Additive", "buildIndex": 1}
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
                after["runtimeError"] = {"code": v.ERRORS[name], "path": v.ERROR_PATHS.get(name, ""), "message": "Injected failure"}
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


class Tests(unittest.TestCase):
    def test_valid_reports(self):
        for role in ("editor", "player"):
            with self.subTest(role=role):
                v.reconcile(good(role), role)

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
