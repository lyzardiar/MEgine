"""Exercise the completed-stage retention command with synthetic Windows files."""

from contextlib import redirect_stdout
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).with_name("prune-stage-artifacts.py")
HASH = "0123456789abcdef"
BUILD = f"target/debug/build/sample/{HASH}/out"
RUST = f"{BUILD}/libsample-{HASH}.rlib"
SNAPSHOT = "engine-snapshot.tar"
WEB = "web-staging/player.wasm"


@unittest.skipUnless(os.name == "nt", "requires Windows file handles and NTFS")
class PruneStageArtifactsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location("prune_stage_artifacts", SCRIPT)
        cls.tool = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.tool)

    def setUp(self):
        scratch = SCRIPT.parent.parent / "tmp" / "docs-artifacts"
        scratch.mkdir(parents=True, exist_ok=True)
        temporary = tempfile.TemporaryDirectory(prefix="me-retention-", dir=scratch)
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / "validation"
        self.root.mkdir()
        self.enterContext(patch.object(self.tool.cache, "ACTIVE_LOCK", Path(temporary.name) / "tmp" / "validation-active.lock"))
        self.stage = self.root / "stage-01"
        self.stage.mkdir()
        self.enterContext(patch.object(self.tool, "ROOT", self.root))
        self.idle = self.enterContext(patch.object(self.tool.cache, "assert_idle"))

    def put(self, name, data=b"synthetic payload"):
        path = self.stage / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    @staticmethod
    def sha256(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def manifest(self, *entries):
        receipt = self.put("receipt.json", b'{"status":"completed","checks":1}\n')
        records = []
        for name in entries:
            path = self.stage / name
            info = path.stat()
            records.append({
                "path": name,
                "bytes": info.st_size,
                "mtime_ns": info.st_mtime_ns,
                "sha256": self.sha256(path),
            })
        data = {
            "schema": 1,
            "stage": self.stage.name,
            "status": "completed",
            "evidence": {"path": receipt.name, "sha256": self.sha256(receipt)},
            "disposable": records,
        }
        path = self.stage / "retention-build.completed.json"
        self.write_manifest(path, data)
        return path

    @staticmethod
    def write_manifest(path, data):
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")

    def run_command(self, *args, status=0):
        output = io.StringIO()
        argv = [str(SCRIPT), "--jsonl", *map(str, args)]
        with patch.object(sys, "argv", argv), redirect_stdout(output):
            actual = self.tool.main()
        self.assertEqual(actual, status, output.getvalue())
        return [json.loads(line) for line in output.getvalue().splitlines()]

    def command(self, manifest, *args, status=0):
        return self.run_command("--completed-stage", manifest, *args, status=status)

    def apply(self, manifest, *args, status=0):
        return self.command(manifest, "--apply", "--confirm-idle", *args, status=status)

    def assert_blocked(self, manifest, files, reason):
        rows = self.apply(manifest, status=1)
        self.assertEqual([row["action"] for row in rows], ["blocked"], rows)
        self.assertIn(reason, rows[0]["reason"])
        for path in files:
            self.assertTrue(path.is_file(), path)

    def test_explicit_preview_apply_and_repeat_preserve_evidence(self):
        candidates = [
            self.put(name) for name in (
                RUST, f"{BUILD}/libsample-{HASH}.rmeta", f"{BUILD}/flag_check.obj",
                f"{BUILD}/{HASH}-module.o", SNAPSHOT, WEB,
                "android-local/app/build/intermediates/classes.dex", "mobile-avd/test.img",
            )
        ]
        manifest = self.manifest(*(p.relative_to(self.stage).as_posix() for p in candidates))
        retained = {
            self.stage / "receipt.json": b'{"status":"completed","checks":1}\n',
            manifest: manifest.read_bytes(),
        }
        for name in ("reports/run.log", "reports/status.json", "reports/README.md",
                     "reports/frame.png", "reports/frame.jpg", "reports/measurements/timing.json",
                     "web-staging/replay.html", "target/debug/me-player.exe"):
            retained[self.put(name)] = b"synthetic payload"

        preview = self.command(manifest)
        self.assertEqual({Path(row["path"]) for row in preview}, set(candidates))
        self.assertTrue(all(row["action"] == "would-remove" for row in preview))
        self.assertTrue(all(path.is_file() for path in candidates))
        self.idle.assert_not_called()
        with patch.object(sys, "argv", [str(SCRIPT), "--completed-stage", str(manifest), "--apply"]), \
                patch("sys.stderr", new_callable=io.StringIO) as errors:
            with self.assertRaises(SystemExit) as exit_error:
                self.tool.main()
            self.assertEqual(exit_error.exception.code, 2)
            self.assertIn("--confirm-idle", errors.getvalue())

        removed = self.apply(manifest)
        self.assertEqual({Path(row["path"]) for row in removed}, set(candidates))
        self.assertTrue(all(row["action"] == "removed" for row in removed))
        self.idle.assert_called_once_with(self.stage, mobile=True)
        self.assertFalse(any(path.exists() for path in candidates))
        repeat = self.apply(manifest)
        self.assertEqual([row["action"] for row in repeat], ["absent"] * len(candidates) + ["empty"])
        self.idle.assert_called_once()
        self.assertEqual({path: path.read_bytes() for path in retained}, retained)

    def test_pending_discovers_only_direct_completed_manifests(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        self.put("retention-build.running.json", manifest.read_bytes())
        self.put("nested/retention-build.completed.json", manifest.read_bytes())

        rows = self.run_command("--pending")
        self.assertEqual([(row["action"], Path(row["path"])) for row in rows],
                         [("would-remove", candidate)])
        self.assertTrue(candidate.is_file())
        self.idle.assert_not_called()

    def test_matching_checksum_alone_does_not_confirm_completion(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        data = json.loads(manifest.read_bytes())
        for state in ({}, {"status": "running"}, {"status": "completed", "stage": "other"}):
            with self.subTest(state=state):
                receipt = self.put("receipt.json", json.dumps(state).encode())
                data["evidence"]["sha256"] = self.sha256(receipt)
                self.write_manifest(manifest, data)
                self.assert_blocked(manifest, [candidate], "does not confirm")
        self.idle.assert_not_called()

    def test_mixed_parent_spelling_is_never_reused(self):
        first = self.put("one/web-staging/a.wasm")
        second = self.put("one/web-staging/b.wasm")
        manifest = self.manifest("one/web-staging/a.wasm", "one/web-staging/b.wasm")
        data = json.loads(manifest.read_bytes())
        data["disposable"][1]["path"] = "ONE/web-staging/b.wasm"
        self.write_manifest(manifest, data)
        self.assert_blocked(manifest, [first, second], "ambiguous parent spelling")
        self.idle.assert_not_called()

    def test_status_and_completion_receipt_changes_block(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        completed = json.loads(manifest.read_bytes())
        self.write_manifest(manifest, dict(completed, status="running"))
        self.assert_blocked(manifest, [candidate], "expected a completed retention manifest")
        self.write_manifest(manifest, completed)
        self.put("receipt.json", b'{"status":"completed","checks":9}\n')
        self.assert_blocked(manifest, [candidate], "missing or changed completion evidence")
        self.idle.assert_not_called()

    def test_one_changed_sha_or_mtime_keeps_entire_group(self):
        first = self.put(SNAPSHOT)
        second = self.put(WEB)
        manifest = self.manifest(SNAPSHOT, WEB)
        data = second.read_bytes()
        original = second.stat()

        second.write_bytes(b"x" * len(data))
        os.utime(second, ns=(original.st_atime_ns, original.st_mtime_ns))
        self.assertEqual(second.stat().st_mtime_ns, original.st_mtime_ns)
        self.assert_blocked(manifest, [first, second], f"intermediate changed: {WEB}")

        second.write_bytes(data)
        os.utime(second, ns=(original.st_atime_ns, original.st_mtime_ns - 1_000_000_000))
        self.assertNotEqual(second.stat().st_mtime_ns, original.st_mtime_ns)
        self.assert_blocked(manifest, [first, second], f"intermediate changed: {WEB}")
        self.idle.assert_not_called()

    def test_path_escape_and_case_alias_block_whole_group(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        original = json.loads(manifest.read_bytes())
        record = original["disposable"][0]
        outside = self.root.parent / SNAPSHOT
        outside.write_bytes(b"outside validation")
        for alias in (f"../{SNAPSHOT}", f"nested/../{SNAPSHOT}", str(outside),
                      "engine-snapshot.tar:extra", "ENGINE-snapshot.tar",
                      "./engine-snapshot.tar", "engine-snapshot.tar."):
            with self.subTest(alias=alias):
                expected = "duplicate intermediate" if alias == "ENGINE-snapshot.tar" else "stage-relative path"
                self.write_manifest(manifest, dict(original, disposable=[record, dict(record, path=alias)]))
                self.assert_blocked(manifest, [candidate], expected)
                self.assertEqual(outside.read_bytes(), b"outside validation")
        external_manifest = outside.with_name(manifest.name)
        external_manifest.write_bytes(manifest.read_bytes())
        self.assert_blocked(external_manifest, [candidate], "expected a completed stage manifest inside")

    def test_junction_parent_is_rejected_without_touching_target(self):
        safe = self.put(SNAPSHOT)
        destination = self.root.parent / "junction-target"
        destination.mkdir()
        target = destination / "player.wasm"
        target.write_bytes(b"junction target")
        junction = self.stage / "web-staging"
        command = Path(os.environ["SystemRoot"]) / "System32" / "cmd.exe"
        result = subprocess.run([str(command), "/d", "/c", "mklink", "/J", str(junction), str(destination)],
                                capture_output=True, check=False)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.addCleanup(junction.rmdir)
        info = target.stat()
        manifest = self.manifest(SNAPSHOT)
        records = json.loads(manifest.read_bytes())
        records["disposable"].append({
            "path": WEB, "bytes": info.st_size, "mtime_ns": info.st_mtime_ns, "sha256": self.sha256(target),
        })
        self.write_manifest(manifest, records)
        self.assert_blocked(manifest, [safe, target], "reparse point")
        self.assertEqual(target.read_bytes(), b"junction target")

    def test_hard_link_keeps_entire_group(self):
        first, second = self.put(SNAPSHOT), self.put(WEB)
        manifest = self.manifest(SNAPSHOT, WEB)
        alias = self.root.parent / "hardlink-alias"
        os.link(second, alias)
        self.assert_blocked(manifest, [first, second, alias], "hard link")
        self.assertEqual(alias.read_bytes(), b"synthetic payload")

    def test_named_stream_keeps_entire_group(self):
        first, second = self.put(SNAPSHOT), self.put(WEB)
        manifest = self.manifest(SNAPSHOT, WEB)
        stream = Path(f"{second}:history")
        stream.write_bytes(b"preserved alternate stream")
        self.assert_blocked(manifest, [first, second], "named or unverified data stream")
        self.assertEqual(stream.read_bytes(), b"preserved alternate stream")

    def test_exclusive_file_handle_keeps_entire_group(self):
        first, second = self.put(SNAPSHOT), self.put(WEB)
        manifest = self.manifest(SNAPSHOT, WEB)
        cache = self.tool.cache
        handle = cache.create(str(second), 0x80000000, 0, None, 3, 0x80, None)
        self.assertNotEqual(handle, cache.ct.c_void_p(-1).value)
        try:
            rows = self.apply(manifest, status=1)
            self.assertEqual([row["action"] for row in rows], ["blocked"], rows)
            self.assertIn("WinError 32", rows[0]["reason"])
            self.idle.assert_not_called()
        finally:
            cache.close(handle)
        self.assertTrue(first.is_file())
        self.assertTrue(second.is_file())

    def test_manual_apply_uses_the_validation_lock(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        with self.tool.exclusive_gate(self.tool.cache.ACTIVE_LOCK):
            self.assertEqual(self.command(manifest)[0]["action"], "would-remove")
            self.assertEqual(self.apply(manifest, status=1)[0]["action"], "blocked")
            self.assertEqual(self.apply(manifest, "--skip-active")[0]["action"], "skipped-active")
            self.assertTrue(candidate.is_file())
            self.idle.assert_not_called()
        self.assertEqual(self.apply(manifest)[0]["action"], "removed")

    def test_active_stage_blocks_or_reports_skip(self):
        candidate = self.put(SNAPSHOT)
        manifest = self.manifest(SNAPSHOT)
        self.idle.side_effect = self.tool.cache.ActiveCache("synthetic process is using the stage")
        for args, status, action in (((), 1, "blocked"), (("--skip-active",), 0, "skipped-active")):
            with self.subTest(action=action):
                rows = self.apply(manifest, *args, status=status)
                self.assertEqual([row["action"] for row in rows], [action], rows)
                self.assertIn("synthetic process", rows[0]["reason"])
                self.assertTrue(candidate.is_file())
        self.idle.assert_called_with(self.stage, mobile=False)

    def test_protected_extensions_are_rejected_even_when_listed(self):
        candidate = self.put(SNAPSHOT)
        for name in ("run.log", "report.json", "README.md", "frame.png", "preview.jpg",
                     "me-player.exe", "wrong-snapshot.zip", f"{BUILD}/libother.rlib",
                     "release/player.wasm", "mobile-avd/run.txt", "web-staging/result.json"):
            with self.subTest(name=name):
                retained = self.put(name)
                manifest = self.manifest(SNAPSHOT, name)
                self.assert_blocked(manifest, [candidate, retained], "unrecognized")
        self.idle.assert_not_called()


if __name__ == "__main__":
    unittest.main()
