"""Windows tests using only a newly created local synthetic target directory."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import struct
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

if os.name == "nt":
    import msvcrt

    SCRIPT = Path(__file__).with_name("prune-cargo-debug-hashes.py")
    spec = importlib.util.spec_from_file_location("cargo_hashes", SCRIPT)
    prune = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(prune)


@unittest.skipUnless(os.name == "nt", "requires Windows Cargo cache and NTFS file handles")
class HashTests(unittest.TestCase):
    def setUp(self):
        root = SCRIPT.parent if "docs-artifacts" in SCRIPT.parts else SCRIPT.parent.parent / "tmp" / "docs-artifacts"
        root.mkdir(parents=True, exist_ok=True)
        folder = tempfile.TemporaryDirectory(prefix="cargo-hash-", dir=root)
        self.addCleanup(folder.cleanup)
        self.target = Path(folder.name) / "target"
        self.build = self.target / "debug" / "build"
        self.build.mkdir(parents=True)
        self.lock = self.build.parent / ".cargo-lock"
        self.lock.touch()

    def artifact(self, number, hours, crate="test-crate", kind="lib", unit=None):
        root = self.build / crate / f"{number:016x}"
        fp, out = root / "fingerprint", root / "out"
        fp.mkdir(parents=True)
        out.mkdir()
        unit = unit or crate
        target = unit.replace("-", "_")
        marker = f"{kind}-{unit}"
        stem = target if kind == "bin" else f"{target}-{root.name}"
        dependency = out / f"{stem}.d"
        dependency.write_text(f"{dependency}: lib.rs\n", encoding="utf-8")
        if kind == "lib":
            (out / f"lib{stem}.rmeta").write_bytes(b"rust")
        else:
            exe = bytearray(512)
            exe[:2] = b"MZ"
            struct.pack_into("<I", exe, 60, 64)
            exe[64:68] = b"PE\0\0"
            struct.pack_into("<2H", exe, 68, 0x8664, 5)
            struct.pack_into("<3H", exe, 84, 240, 0x22, 0x20B)
            (out / f"{stem}.exe").write_bytes(exe)
            pdb = bytearray(4096 * 3)
            pdb[:32] = prune.PDB_MAGIC
            struct.pack_into("<4I", pdb, 32, 4096, 2, 3, 64)
            (out / f"{stem}.pdb").write_bytes(pdb)
        (fp / marker).write_bytes(b"0" * 16)
        (fp / f"dep-{marker}").write_bytes(b"\x01\x00\x00\x00\xff")
        (fp / "invoked.timestamp").write_bytes(prune.STAMP)
        data = dict.fromkeys(prune.NUMERIC_KEYS, 1)
        data.update(deps=[], local=[], rustflags=[])
        (fp / f"{marker}.json").write_text(json.dumps(data), encoding="utf-8")
        self.age(root, hours)
        return root

    @staticmethod
    def age(root, hours):
        timestamp = time.time() - hours * 3600
        for path in (*root.glob("*/*"), *root.iterdir(), root):
            self_stat = path.lstat()
            assert not self_stat.st_file_attributes & 0x400
            os.utime(path, (timestamp, timestamp))

    def run_tool(self, *args, busy=False, jsonl=True):
        output = io.StringIO()
        argv = [str(SCRIPT), "--target", str(self.target), *args]
        if jsonl:
            argv.append("--jsonl")
        query = subprocess.CompletedProcess([], 0, "cargo\n" if busy else "", "")
        with patch.object(sys, "argv", argv), patch.object(prune.subprocess, "run", return_value=query) as processes:
            with contextlib.redirect_stdout(output):
                code = prune.main()
        for call in processes.call_args_list:
            shell = Path(call.args[0][0])
            self.assertTrue(shell.is_absolute())
            self.assertEqual(shell.parts[-3:], ("WindowsPowerShell", "v1.0", "powershell.exe"))
        text = output.getvalue()
        return code, {Path(item["path"]): item["action"] for item in map(json.loads, text.splitlines())} if jsonl else text

    def test_dry_run_and_apply_keep_two_per_crate_and_recent(self):
        later, recent, earlier = [self.artifact(i, age) for i, age in [(1, 30), (2, 12), (3, 60)]]
        newest = self.artifact(4, 1)
        other = self.artifact(1, 100, "other")
        code, report = self.run_tool()
        self.assertEqual(code, 0)
        self.assertEqual(report, {later: "would-remove", earlier: "would-remove", recent: "keep", newest: "keep", other: "keep"})
        self.assertTrue(earlier.exists())
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[earlier], "removed")
        self.assertFalse(earlier.exists())
        self.assertFalse(later.exists())
        self.assertTrue(other.exists())

    def test_recent_oldest_retained_by_age_floor(self):
        newest, middle, oldest = [self.artifact(i, i) for i in [1, 2, 3]]
        self.assertEqual(self.run_tool()[1], {newest: "keep", middle: "keep", oldest: "keep"})

    def test_unexpected_content_and_arbitrary_run_are_preserved(self):
        personal, unknown = self.artifact(1, 100), self.artifact(2, 150)
        note = personal / "out" / "notes.txt"
        note.write_bytes(b"keep")
        (unknown / "run").mkdir()
        self.artifact(3, 3)
        self.artifact(4, 2)
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[personal], "report-only")
        self.assertEqual(report[unknown], "report-only")
        self.assertEqual(note.read_bytes(), b"keep")

    def test_hardlink_and_directory_junction_are_preserved(self):
        hard, linked = self.artifact(1, 100), self.artifact(2, 110)
        original = next((hard / "out").glob("*.rmeta"))
        external = self.target / "external.rmeta"
        os.link(original, external)
        self.artifact(3, 3)
        self.artifact(4, 2)
        junction = linked / "out"
        saved = self.target / "copied-out"
        junction.rename(saved)
        command = ("$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);"
                   "$ErrorActionPreference='Stop';New-Item -ItemType Junction -Path $env:HASH_LINK"
                   " -Target $env:HASH_OUTSIDE | Out-Null")
        subprocess.run(["powershell.exe", "-NoProfile", "-Command", command], check=True,
                       env=dict(os.environ, HASH_LINK=str(junction), HASH_OUTSIDE=str(saved)))
        self.addCleanup(junction.rmdir)
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[hard], "report-only")
        self.assertEqual(report[linked], "report-only")
        self.assertTrue(original.samefile(external))
        self.assertTrue(junction.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)

    def test_executable_layouts_and_readable_size_summary(self):
        editor = self.artifact(1, 48, "me-editor", "bin")
        editor_test = self.artifact(2, 48, "me-editor", "test-bin")
        player_test = self.artifact(1, 48, "me-player", "test-integration-test", "fixture")
        for crate in ("me-editor", "me-player"):
            self.artifact(3, 2, crate, "bin")
            self.artifact(4, 1, crate, "test-bin")
        expected_bytes = sum(f.stat().st_size for parent in (editor, editor_test, player_test) for f in parent.glob("*/*"))
        code, summary = self.run_tool(jsonl=False)
        self.assertEqual(code, 0)
        self.assertIn(f"would-remove: 3 hashes, {expected_bytes:,} bytes", summary)
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertTrue(all(report[path] == "removed" for path in (editor, editor_test, player_test)))

    def test_executable_pair_requires_valid_headers_and_single_links(self):
        corrupt = self.artifact(1, 48, "me-editor", "bin")
        linked = self.artifact(2, 48, "me-editor", "test-bin")
        (corrupt / "out" / "me_editor.exe").write_bytes(b"MZ corrupted")
        self.age(corrupt, 48)
        shared = next((linked / "out").glob("*.pdb"))
        os.link(shared, self.target / "user-symbols.pdb")
        self.artifact(3, 1, "me-editor", "bin")
        self.artifact(4, 2, "me-editor", "test-bin")
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[corrupt], "report-only")
        self.assertEqual(report[linked], "report-only")
        self.assertTrue(shared.samefile(self.target / "user-symbols.pdb"))

    def old_and_new_hashes(self):
        old = self.artifact(1, 100)
        self.artifact(2, 2)
        self.artifact(3, 3)
        return old

    def test_unknown_crate_entry_does_not_abort_scan(self):
        old = self.old_and_new_hashes()
        unknown = self.build / "keep.personal"
        unknown.write_bytes(b"user file")
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[unknown], "report-only")
        self.assertEqual(report[old], "removed")
        self.assertEqual(unknown.read_bytes(), b"user file")

    def test_read_only_or_write_locked_output_preserves_whole_hash(self):
        readonly = self.old_and_new_hashes()
        locked = self.artifact(4, 120)
        read_file = next((readonly / "out").glob("*.rmeta"))
        lock_file = next((locked / "out").glob("*.rmeta"))
        before = {path: path.read_bytes() for folder in (readonly, locked) for path in folder.glob("*/*")}
        read_file.chmod(stat.S_IREAD)
        try:
            # This external writer shares DELETE. The pruning preflight must still refuse it.
            handle = prune.create(str(lock_file), 0x40000000, 7, None, 3, 0, None)
            self.assertNotEqual(handle, prune.ct.c_void_p(-1).value)
            try:
                code, report = self.run_tool("--apply", "--confirm-idle")
            finally:
                prune.close(handle)
            self.assertEqual(code, 1)
            self.assertEqual(report[readonly], "blocked")
            self.assertEqual(report[locked], "blocked")
            self.assertEqual({path: path.read_bytes() for path in before}, before)
        finally:
            read_file.chmod(stat.S_IWRITE)

    def test_new_file_identity_after_scan_preserves_whole_hash(self):
        old = self.old_and_new_hashes()
        target = next((old / "out").glob("*.rmeta"))
        before = {path: path.read_bytes() for path in old.glob("*/*")}
        replacement = self.target / "replacement"
        replacement.write_bytes(before[target])
        real_remove = prune.remove

        def replace_then_remove(snapshot):
            os.replace(replacement, target)
            return real_remove(snapshot)

        with patch.object(prune, "remove", side_effect=replace_then_remove):
            code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 1)
        self.assertEqual(report[old], "blocked")
        self.assertEqual({path: path.read_bytes() for path in before}, before)

    def test_scan_handles_refuse_file_and_directory_rename(self):
        old = self.old_and_new_hashes()
        path = next((old / "out").glob("*.rmeta"))
        for entry, directory in ((old, True), (path, False)):
            with prune.plain(entry, directory):
                with self.assertRaises(PermissionError):
                    entry.rename(entry.with_name(entry.name + "-renamed"))
            self.assertTrue(entry.exists())

    def test_late_disposition_failure_reports_partial_removal(self):
        old = self.old_and_new_hashes()
        originally_present = set(old.glob("*/*"))
        real_dispose = prune.dispose
        count = 0

        def fail_second(*args):
            nonlocal count
            count += 1
            if count == 2:
                raise OSError("simulated disposition failure")
            return real_dispose(*args)

        with patch.object(prune, "dispose", side_effect=fail_second):
            code, summary = self.run_tool("--apply", "--confirm-idle", jsonl=False)
        self.assertEqual(code, 1)
        self.assertIn("partial:", summary)
        self.assertIn("marked 1 for deletion before failure", summary)
        self.assertEqual(len(originally_present - set(old.glob("*/*"))), 1)

    def test_named_streams_on_file_or_directory_are_report_only(self):
        file_hash = self.old_and_new_hashes()
        dir_hash = self.artifact(4, 120)
        streams = [Path(f"{next((file_hash / 'out').glob('*.rmeta'))}:Notes"), Path(f"{dir_hash}:Notes")]
        for path in streams:
            path.write_bytes(b"user information")
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[file_hash], "report-only")
        self.assertEqual(report[dir_hash], "report-only")
        self.assertEqual([path.read_bytes() for path in streams], [b"user information"] * 2)

    def test_missing_unit_fingerprint_is_report_only(self):
        old = self.old_and_new_hashes()
        (old / "fingerprint" / "lib-test-crate").unlink()
        self.assertEqual(self.run_tool()[1][old], "report-only")
        code, summary = self.run_tool("--apply", "--confirm-idle", jsonl=False)
        self.assertEqual(code, 0)
        self.assertIn("missing Cargo unit fingerprint", summary)
        self.assertTrue(old.exists())

    def test_multiple_unit_fingerprints_are_report_only(self):
        old = self.old_and_new_hashes()
        (old / "fingerprint" / "bin-test-crate").write_bytes(b"0" * 16)
        self.assertEqual(self.run_tool()[1][old], "report-only")
        code, summary = self.run_tool("--apply", "--confirm-idle", jsonl=False)
        self.assertEqual(code, 0)
        self.assertIn("multiple Cargo unit fingerprints", summary)
        self.assertTrue(old.exists())

    def test_oversize_or_deep_fingerprint_json_is_report_only(self):
        huge = self.old_and_new_hashes()
        deep = self.artifact(4, 120)
        next((huge / "fingerprint").glob("*.json")).write_bytes(b" " * (prune.JSON_LIMIT + 1))
        next((deep / "fingerprint").glob("*.json")).write_text("[" * 2000 + "0" + "]" * 2000, encoding="utf-8")
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[huge], "report-only")
        self.assertEqual(report[deep], "report-only")

    def test_modern_profile_locks_block_apply(self):
        old = self.old_and_new_hashes()
        self.lock.unlink()
        locks = (self.build.parent / ".cargo-build-lock", self.build.parent / ".cargo-artifact-lock")
        for path in locks:
            path.touch()
        for path in locks:
            with self.subTest(lock=path.name), path.open("r+b") as active:
                msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
                self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
                self.assertTrue(old.exists())
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 0)
        self.assertFalse(old.exists())

    def test_mixed_lock_conflict_releases_any_locks_already_acquired(self):
        old = self.old_and_new_hashes()
        build_lock = self.build.parent / ".cargo-build-lock"
        artifact_lock = self.build.parent / ".cargo-artifact-lock"
        build_lock.touch()
        artifact_lock.touch()
        locks = (self.lock, build_lock, artifact_lock)
        for path in locks:
            with self.subTest(lock=path.name), path.open("r+b") as active:
                msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
                self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
                self.assertTrue(old.exists())
                for other in locks:
                    if other != path:
                        with prune.plain(other, False, cargo_lock=True):
                            pass
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 0)
        self.assertFalse(old.exists())

    def test_missing_partial_or_linked_profile_locks_block_apply(self):
        old = self.old_and_new_hashes()
        build_lock = self.build.parent / ".cargo-build-lock"
        artifact_lock = self.build.parent / ".cargo-artifact-lock"
        self.lock.unlink()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        self.lock.touch()
        artifact_lock.touch()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        artifact_lock.unlink()
        build_lock.touch()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        os.link(build_lock, artifact_lock)
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        self.assertTrue(old.exists())

    def test_preview_ignores_missing_and_busy_profile_locks(self):
        old = self.old_and_new_hashes()
        self.lock.unlink()
        self.assertEqual(self.run_tool(busy=True)[1][old], "would-remove")
        build_lock = self.build.parent / ".cargo-build-lock"
        build_lock.touch()
        (self.build.parent / ".cargo-artifact-lock").touch()
        with build_lock.open("r+b") as active:
            msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
            self.assertEqual(self.run_tool(busy=True)[1][old], "would-remove")
        self.assertTrue(old.exists())

    def test_process_guard_cargo_lock_and_confirmation(self):
        old = self.artifact(1, 100)
        self.artifact(2, 2)
        self.artifact(3, 3)
        with self.assertRaises(SystemExit) as denied, contextlib.redirect_stderr(io.StringIO()):
            self.run_tool("--apply")
        self.assertEqual(denied.exception.code, 2)
        self.assertEqual(self.run_tool("--apply", "--confirm-idle", busy=True)[0], 1)
        with self.lock.open("r+b") as active:
            msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
            self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        self.assertTrue(old.exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
