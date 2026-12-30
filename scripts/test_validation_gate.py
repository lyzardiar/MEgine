"""Exercise the gate with mocks and a copied runner in a temporary repository."""

from contextlib import nullcontext, redirect_stderr
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from validation_guard import exclusive_gate


SCRIPT = Path(__file__).absolute().with_name("run-validation-gate.py")
SPEC = importlib.util.spec_from_file_location("validation_gate", SCRIPT)
gate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gate)

CHILD = """import json, os, pathlib, sys
print(json.dumps({'cwd': str(pathlib.Path.cwd()), 'incremental': os.getenv('CARGO_INCREMENTAL'), 'args': sys.argv[2:]}))
sys.exit(int(sys.argv[1]))
"""
MAINTENANCE = """import json, pathlib, sys
from validation_guard import BusyGate, exclusive_gate
outer, active = (pathlib.Path("tmp") / name for name in ("validation-gate.lock", "validation-active.lock"))
with exclusive_gate(active.absolute()):
    try:
        with exclusive_gate(outer.absolute()):
            raise AssertionError("expected the outer lock to be busy")
    except BusyGate:
        pass
print(json.dumps({'script': pathlib.Path(sys.argv[0]).name, 'args': sys.argv[1:]}))
"""
LOCK_PROBE = """from pathlib import Path
import sys
sys.path.insert(0, str(Path.cwd() / "scripts"))
from validation_guard import BusyGate, exclusive_gate
for name in ("validation-gate.lock", "validation-active.lock"):
    try:
        with exclusive_gate(Path.cwd() / "tmp" / name):
            raise AssertionError(f"expected {name} to be busy")
    except BusyGate:
        pass
print("both locks busy during validation")
"""


class ValidationGateTests(unittest.TestCase):
    def setUp(self):
        scratch = SCRIPT.parent.parent / "tmp" / "docs-artifacts"
        scratch.mkdir(parents=True, exist_ok=True)
        workspace = TemporaryDirectory(prefix="validation-gate-", dir=scratch)
        self.addCleanup(workspace.cleanup)
        self.parent = Path(workspace.name)
        self.root = self.parent / "repo with spaces"
        self.scripts = self.root / "scripts"
        self.scripts.mkdir(parents=True)
        self.wrapper = self.scripts / SCRIPT.name
        shutil.copyfile(SCRIPT, self.wrapper)
        shutil.copyfile(SCRIPT.with_name("validation_guard.py"), self.scripts / "validation_guard.py")
        for script in ("prune-cargo-debug-hashes.py", "prune-stage-artifacts.py"):
            (self.scripts / script).write_text(MAINTENANCE, encoding="utf-8")
        self.stage = gate.EVIDENCE / "first-stage" / "retention-901.completed.json"
        self.manifest = self.root / self.stage
        self.manifest.parent.mkdir(parents=True)
        self.manifest.write_text("{}", encoding="utf-8")

    def cli(self, *args, active=False):
        env = dict(os.environ, CARGO_INCREMENTAL="1", PYTHONIOENCODING="utf-8")
        env.pop(gate.ACTIVE, None)
        if active:
            env[gate.ACTIVE] = "1"
        return subprocess.run([sys.executable, "-B", str(self.wrapper), *map(str, args)],
                              cwd=self.parent, env=env, shell=False, capture_output=True, encoding="utf-8", timeout=10)

    def mock_run(self, effects, *stages, windows=True):
        results = [subprocess.CompletedProcess([], item) if isinstance(item, int) else item for item in effects]
        options = [value for stage in stages for value in ("--completed-stage", str(stage))]
        errors = io.StringIO()
        with (patch.object(gate, "ROOT", self.root), patch.object(gate, "WINDOWS", windows),
              patch.object(gate, "exclusive_gate", side_effect=lambda path: nullcontext()),
              patch.object(gate.subprocess, "run", side_effect=results) as run,
              patch.dict(os.environ, {gate.ACTIVE: "", "CARGO_INCREMENTAL": "1"}), redirect_stderr(errors)):
            code = gate.main([*options, "--", "validator.exe", "with spaces", "--flag"])
            self.assertEqual(os.environ["CARGO_INCREMENTAL"], "1")
            self.assertEqual(os.environ[gate.ACTIVE], "")
        for call in run.call_args_list:
            self.assertEqual(call.kwargs["cwd"], self.root)
            self.assertIs(call.kwargs["shell"], False)
            self.assertEqual(call.kwargs["env"]["CARGO_INCREMENTAL"], "0")
        return code, [call.args[0] for call in run.call_args_list], errors.getvalue()

    def test_real_subprocess_environment_argv_and_status(self):
        args = ["with spaces", 'double"quote', r"a\b", "&", "--literal", "字符"]
        for code in (17, 0):
            with self.subTest(code=code):
                run = self.cli("--jsonl", "--completed-stage", self.stage, "--", sys.executable, "-B", "-c", CHILD, code, *args)
                self.assertEqual(run.returncode, code, run.stderr)
                records = [json.loads(line) for line in run.stdout.splitlines()]
                self.assertEqual(records[0], {"cwd": str(self.root), "incremental": "0", "args": args})
                expected = ["prune-cargo-debug-hashes.py"] if gate.WINDOWS else []
                if code == 0 and gate.WINDOWS:
                    expected.append("prune-stage-artifacts.py")
                    self.assertEqual(records[-1]["args"][:2], ["--completed-stage", str(self.manifest)])
                self.assertEqual([record["script"] for record in records[1:]], expected)
                for record in records[1:]:
                    self.assertIn("--jsonl", record["args"])

    def test_real_lock_rejects_concurrent_gate_and_can_be_reused(self):
        with exclusive_gate(self.root / "tmp" / "validation-gate.lock"):
            run = self.cli("--", sys.executable, "-B", "-c", "print('should not run')")
            self.assertEqual(run.returncode, 1, run.stderr)
            self.assertEqual(run.stdout, "")
            self.assertIn("validation gate:", run.stderr)
        run = self.cli("--", sys.executable, "-B", "-c", "print('ran')")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertTrue(run.stdout.startswith("ran"))

    def test_validation_and_maintenance_hold_their_expected_locks(self):
        run = self.cli("--", sys.executable, "-B", "-c", LOCK_PROBE)
        self.assertEqual(run.returncode, 0, run.stderr)
        probe, *maintenance = run.stdout.splitlines()
        self.assertEqual(probe, "both locks busy during validation")
        if gate.WINDOWS:
            self.assertEqual([json.loads(line)["script"] for line in maintenance],
                             ["prune-cargo-debug-hashes.py", "prune-stage-artifacts.py"])

    def test_active_lock_alone_prevents_validation(self):
        with exclusive_gate(self.root / "tmp" / "validation-active.lock"):
            run = self.cli("--", sys.executable, "-B", "-c", "print('should not run')")
        self.assertEqual(run.returncode, 1, run.stderr)
        self.assertEqual(run.stdout, "")
        self.assertIn("validation-active.lock", run.stderr)
        with exclusive_gate(self.root / "tmp" / "validation-gate.lock"):
            pass

    def test_real_lock_rejects_hard_link(self):
        other = self.parent / "private"
        other.write_text("keep", encoding="utf-8")
        os.link(other, self.root / "tmp" / "validation-gate.lock")
        run = self.cli("--", sys.executable, "-B", "-c", "print('should not run')")
        self.assertEqual(run.returncode, 1, run.stderr)
        self.assertEqual(run.stdout, "")
        self.assertEqual(other.read_text(encoding="utf-8"), "keep")

    def test_main_command_and_maintenance_priority(self):
        second = gate.EVIDENCE / "second-stage" / "retention-902.completed.json"
        code, calls, errors = self.mock_run([0, 11, 12, 0], self.stage, second)
        self.assertEqual(code, 11)
        self.assertEqual(calls[0], ["validator.exe", "with spaces", "--flag"])
        flags = list(gate.MAINTENANCE_FLAGS)
        self.assertEqual(calls[1], [sys.executable, "-B", str(self.scripts / "prune-cargo-debug-hashes.py"),
                                    "--target", str(self.root / "target"), *flags])
        self.assertEqual(calls[2:], [[sys.executable, "-B", str(self.scripts / "prune-stage-artifacts.py"),
                                      "--completed-stage", str(self.root / stage), *flags] for stage in (self.stage, second)])
        self.assertIn("prune-cargo-debug-hashes.py exited 11", errors)
        self.assertIn("prune-stage-artifacts.py exited 12", errors)

    def test_success_without_explicit_stages_prunes_pending(self):
        code, calls, errors = self.mock_run([0, 0, 0])
        self.assertEqual(code, 0)
        self.assertEqual(errors, "")
        self.assertEqual(calls[2:], [[sys.executable, "-B", str(self.scripts / "prune-stage-artifacts.py"),
                                      "--pending", *gate.MAINTENANCE_FLAGS]])

    def test_validation_failure_preserves_its_exit_code(self):
        code, calls, errors = self.mock_run([23, 11], self.stage)
        self.assertEqual(code, 23)
        self.assertEqual(len(calls), 2)
        self.assertIn("prune-cargo-debug-hashes.py exited 11", errors)

    def test_interrupt_and_launch_failure_skip_maintenance(self):
        for effect, expected in ((KeyboardInterrupt(), 130), (130, 130), (gate.CTRL_C_EXIT, 130),
                                 (-15, 143), (FileNotFoundError("validator"), 1)):
            with self.subTest(effect=effect):
                code, calls, _ = self.mock_run([effect], self.stage)
                self.assertEqual(code, expected)
                self.assertEqual(len(calls), 1)

    def test_maintenance_start_failure_is_visible(self):
        code, calls, errors = self.mock_run([0, FileNotFoundError("cleanup"), 0], self.stage)
        self.assertEqual(code, 1)
        self.assertEqual(len(calls), 3)
        self.assertIn("prune-cargo-debug-hashes.py could not start: cleanup", errors)

    def test_non_windows_only_validates(self):
        code, calls, _ = self.mock_run([0], self.stage, windows=False)
        self.assertEqual(code, 0)
        self.assertEqual(len(calls), 1)

    def test_invalid_stage_paths_are_rejected_before_start(self):
        for invalid in (
            self.stage.with_name(self.stage.name.upper()),
            self.stage.parent / ".." / self.stage.parent.name / self.stage.name,
            self.stage.parent.parent.with_name("HUB_32826711") / self.stage.parent.name / self.stage.name,
            gate.EVIDENCE / "COM1" / self.stage.name,
            gate.EVIDENCE / "trailing." / self.stage.name,
            gate.EVIDENCE / "with space" / self.stage.name,
            gate.EVIDENCE / self.stage.name,
            self.stage.parent / "nested" / self.stage.name,
            self.stage.with_name("retention-.completed.json"),
            self.stage.with_name("retention-901.completed.json:stream"),
        ):
            with self.subTest(invalid=invalid):
                with patch.object(gate, "ROOT", self.root), patch.object(gate.subprocess, "run") as execute:
                    with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
                        gate.main(["--completed-stage", str(self.stage), "--completed-stage", str(invalid), "--", "validator.exe"])
                self.assertEqual(error.exception.code, 2)
                execute.assert_not_called()

    def test_valid_duplicate_manifest_is_processed_once(self):
        code, calls, _ = self.mock_run([0, 0, 0], self.stage, self.manifest)
        self.assertEqual(code, 0)
        self.assertEqual(len(calls), 3)
        self.assertEqual(calls[-1][3:5], ["--completed-stage", str(self.manifest)])

    def test_invalid_cli_and_recursion_do_not_start_validation(self):
        outside = self.root / "tmp" / "not-in-evidence.json"
        invalid = self.cli("--completed-stage", outside, "--", "validator.exe")
        missing = self.cli("validator.exe")
        recursive = self.cli("--", "validator.exe", active=True)
        self.assertEqual(invalid.returncode, 2)
        self.assertIn("--completed-stage:", invalid.stderr)
        self.assertEqual(missing.returncode, 2)
        self.assertEqual(recursive.returncode, 1)
        self.assertIn("recursive invocation", recursive.stderr)
        for run in (invalid, missing, recursive):
            self.assertEqual(run.stdout, "")


if __name__ == "__main__":
    unittest.main()
