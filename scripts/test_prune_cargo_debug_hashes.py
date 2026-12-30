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
        self.enterContext(patch.object(prune, "ACTIVE_LOCK", Path(folder.name) / "tmp" / "validation-active.lock"))
        self.build = self.target / "debug" / "build"
        self.build.mkdir(parents=True)
        self.incremental = self.build.parent / "incremental"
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
            (out / f"lib{stem}.rmeta").write_bytes(b"rust\0\0\0\x0b" + struct.pack("<QQ", 64, 80) + bytes(72))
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

    def cache(self, number, hours, crate="test_crate", *, main=False, check=False):
        root = self.incremental / (f"{crate}-{number:013x}" + ("-main" if main else ""))
        prefix = "s-hd7w4w1s9p-12ab3xy"
        session = root / (prefix + ("-final" if main else "-" + "1" * 25))
        session.mkdir(parents=True)
        (root / f"{prefix}.lock").touch()
        version = b"1.90.0 (test-build)"
        for name in ("dep-graph.bin", "query-cache.bin", "work-products.bin"):
            if check and name == "work-products.bin":
                continue
            (session / name).write_bytes(b"RSIC\0\0" + bytes([len(version)]) + version + bytes(16))
        if not check:
            (session / ("1" * 25 + ".o")).write_bytes(struct.pack("<HH", 0x8664, 1) + bytes(56))
        self.age(root, hours)
        return root, session

    def junction(self, path, saved):
        path.rename(saved)
        command = ("$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);"
                   "$ErrorActionPreference='Stop';New-Item -ItemType Junction -Path $env:HASH_LINK"
                   " -Target $env:HASH_OUTSIDE | Out-Null")
        subprocess.run(["powershell.exe", "-NoProfile", "-Command", command], check=True,
                       env=dict(os.environ, HASH_LINK=str(path), HASH_OUTSIDE=str(saved)))
        self.addCleanup(path.rmdir)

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

    def test_running_validation_blocks_manual_apply_but_not_preview(self):
        old = self.artifact(1, 30)
        self.artifact(2, 10)
        with prune.exclusive_gate(prune.ACTIVE_LOCK):
            self.assertEqual(self.run_tool()[1][old], "would-remove")
            self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (1, {self.target / "debug": "blocked"}))
            self.assertEqual(self.run_tool("--apply", "--confirm-idle", "--skip-active"), (0, {self.target / "debug": "skipped-active"}))
            self.assertTrue(old.is_dir())
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[1][old], "removed")

    def test_dry_run_and_apply_keep_one_per_crate_and_recent(self):
        later, recent, earlier = [self.artifact(i, age) for i, age in [(1, 30), (2, 5), (3, 60)]]
        newest = self.artifact(4, 1)
        other = self.artifact(1, 100, "other")
        stale = self.artifact(2, 101, "other")
        code, report = self.run_tool()
        self.assertEqual(code, 0)
        self.assertEqual(report, {later: "would-remove", earlier: "would-remove", recent: "keep", newest: "keep", other: "keep", stale: "would-remove"})
        self.assertTrue(earlier.exists())
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[earlier], "removed")
        self.assertFalse(earlier.exists())
        self.assertFalse(later.exists())
        self.assertFalse(stale.exists())
        self.assertTrue(other.exists())

    def test_recent_oldest_retained_by_age_floor(self):
        newest, middle, oldest = [self.artifact(i, i) for i in [1, 2, 3]]
        self.assertEqual(self.run_tool()[1], {newest: "keep", middle: "keep", oldest: "keep"})

    def test_six_hour_boundary_includes_nested_writes_in_both_caches(self):
        now = 1_800_000_000
        with patch.object(time, "time", return_value=now):
            keep, remove = [], []
            for number, age in enumerate((1, 6, 6 + 1 / 3600, 40), 1):
                build = self.artifact(number, age)
                root, session = self.cache(number, age)
                if number == 4:
                    for path in (build / "fingerprint" / "invoked.timestamp", session / "query-cache.bin"):
                        os.utime(path, (now, now - 60))
                (remove if number == 3 else keep).extend((build, root))
            expected = {path: "keep" for path in keep}
            self.assertEqual(self.run_tool(), (0, expected | {path: "would-remove" for path in remove}))
            self.assertTrue(all(path.exists() for path in remove))
            self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected | {path: "removed" for path in remove}))
            self.assertTrue(all(path.exists() for path in keep))
            self.assertFalse(any(path.exists() for path in remove))

    def test_incremental_only_keeps_latest_per_crate_and_validates_work_products(self):
        self.build.rmdir()
        old, session = self.cache(1, 80)
        for extension in ("bc", "pre-lto.bc"):
            (session / ("a" * 25 + "." + extension)).write_bytes(b"BC\xc0\xde" + bytes(12))
        bigobj = bytes.fromhex("0000ffff02006486") + bytes(4) + bytes.fromhex("c7a1bad1eebaa94baf20faf66aa4dcb8")
        (session / ("a" * 25 + ".o")).write_bytes(bigobj + bytes(16) + struct.pack("<I", 1) + bytes(48))
        (session / "thin-lto-past-keys.bin").write_bytes(b"a" * 25 + b" " + b"B" * 40 + b"\n")
        self.age(old, 80)
        checked, _ = self.cache(2, 24, check=True)
        newest, _ = self.cache(3, 20, main=True)
        other, _ = self.cache(1, 99, "other_crate")
        expected = {old: "removed", checked: "removed", newest: "keep", other: "keep"}
        self.assertEqual(self.run_tool("--apply", "--confirm-idle", "--skip-active"), (0, expected))
        self.assertEqual(set(self.incremental.iterdir()), {newest, other})

    def test_library_tests_check_metadata_and_application_builds(self):
        test = self.artifact(1, 20, "me-scene", "test-lib", "me_scene")
        check = self.artifact(2, 30, "me-scene", "test-lib", "me_scene")
        for extension in ("exe", "pdb"):
            (check / "out" / f"me_scene-{check.name}.{extension}").unlink()
        (check / "out" / f"libme_scene-{check.name}.rmeta").touch()
        self.age(check, 30)
        self.artifact(3, 10, "me-scene")
        stale = [test, check]
        for crate in ("me-cli", "me-hub"):
            stale.append(self.artifact(1, 20, crate, "bin"))
            self.artifact(2, 10, crate, "test-bin")
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertTrue(all(report[path] == "removed" and not path.exists() for path in stale))

    @staticmethod
    def link_outputs(root, *, export_image=None, import_image=None):
        out = root / "out"
        stem = next(out.glob("*.exe")).stem.encode("ascii")
        executable = stem + b".exe"
        symbol = b"tree_sitter_test"

        def coff(sections):
            start = 20 + 40 * len(sections)
            headers, contents = b"", b""
            for name, data in sections:
                headers += struct.pack("<8s6I2HI", name, 0, 0, len(data), start + len(contents), 0, 0, 0, 0, 0x40000040)
                contents += data
            return struct.pack("<HHIIIHH", 0x8664, len(sections), 0xffffffff, start + len(contents), 1, 0, 0) + headers + contents + bytes(18) + struct.pack("<I", 4)

        exports = struct.pack("<IIHHIIIIIII", 0, 0xffffffff, 0, 0, 0, 1, 1, 1, 0, 0, 0)
        exports += bytes(10) + (export_image or executable) + b"\0" + symbol + b"\0"
        exp = out / (stem.decode("ascii") + ".exp")
        exp.write_bytes(coff([(b".edata", exports), (b".debug$S", b"\x04\0\0\0")]))

        def ar_member(name, data):
            header = b"%-16s%-12d%-6d%-6d%-8d%-10d" % (name, 0, 0, 0, 0, len(data))
            return header + b"`\n" + data + (b"\n" if len(data) % 2 else b"")

        image = import_image or executable
        imported = symbol + b"\0" + image + b"\0"
        objects = [
            coff([(b".idata$2", bytes(20)), (b".idata$6", image + b"\0")]),
            coff([(b".idata$3", bytes(20))]),
            coff([(b".idata$4", bytes(8)), (b".idata$5", bytes(8))]),
            struct.pack("<HHHHIIHH", 0, 0xffff, 0, 0x8664, 0, len(imported), 0, 4) + imported,
        ]
        symbols = [b"__IMPORT_DESCRIPTOR_" + stem, b"__NULL_IMPORT_DESCRIPTOR", b"\x7f" + stem + b"_NULL_THUNK_DATA", symbol]
        ordered = sorted(symbols)
        long_names = ar_member(b"//", executable + b"\0")
        symbol_names = b"\0".join(symbols) + b"\0"
        sorted_names = b"\0".join(ordered) + b"\0"
        first = ar_member(b"/", bytes(20) + symbol_names)
        second = ar_member(b"/", bytes(32) + sorted_names)
        archive = b"!<arch>\n"
        offset = len(archive + first + second + long_names)
        offsets, members = [], b""
        for obj in objects:
            offsets.append(offset + len(members))
            members += ar_member(b"/0", obj)
        first = ar_member(b"/", struct.pack(">5I", 4, *offsets) + symbol_names)
        second = ar_member(b"/", struct.pack("<6I4H", 4, *offsets, 4, *(symbols.index(name) + 1 for name in ordered)) + sorted_names)
        lib = exp.with_suffix(".lib")
        lib.write_bytes(archive + first + second + long_names + members)
        return exp, lib

    def test_second_msvc_index_is_a_permutation_with_the_same_symbol_bindings(self):
        symbols = {b"alpha": 320, b"beta": 512}

        def valid(first, second, alpha, beta):
            data = struct.pack("<4I2H", 2, first, second, 2, alpha, beta) + b"alpha\0beta\0"
            return prune.valid_import_index(data, {320, 512}, symbols)

        self.assertTrue(valid(512, 320, 2, 1))
        self.assertFalse(valid(512, 320, 1, 2))
        self.assertFalse(valid(512, 512, 2, 1))
        self.assertFalse(valid(512, 321, 2, 1))
        self.assertFalse(valid(512, 320, 2, 0))

    def test_msvc_export_pair_is_removed_for_verified_builds(self):
        stale, keep = [], []
        for crate, kind in (("me-android-player", "test-lib"), ("me-cli", "bin")):
            path = self.artifact(1, 48, crate, kind)
            self.link_outputs(path)
            self.age(path, 48)
            stale.append(path)
            keep.append(self.artifact(2, 10, crate, kind))
        expected = {path: "keep" for path in keep}
        self.assertEqual(self.run_tool(), (0, expected | {path: "would-remove" for path in stale}))
        self.assertTrue(all(path.exists() for path in stale))
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected | {path: "removed" for path in stale}))
        self.assertTrue(all(not path.exists() for path in stale))

    def test_msvc_export_pair_preserves_unverified_builds(self):
        keep = self.artifact(100, 10, "me-cli", "bin")
        cases = ("exp-only", "lib-only", "wrong-stem", "bad-exp", "bad-lib", "truncated-exp", "truncated-lib",
                 "foreign-exp", "foreign-lib", "bad-index", "extra", "missing-exe", "missing-pdb", "hardlink")
        preserved = {}
        for number, case in enumerate(cases, 1):
            with self.subTest(case=case):
                root = self.artifact(number, 48, "me-cli", "bin")
                exp, lib = self.link_outputs(root, export_image=b"foreign.exe" if case == "foreign-exp" else None,
                                             import_image=b"foreign.exe" if case == "foreign-lib" else None)
                if case in ("exp-only", "lib-only"):
                    (lib if case == "exp-only" else exp).unlink()
                elif case == "wrong-stem":
                    lib.rename(lib.with_name("foreign.lib"))
                elif case == "bad-exp":
                    exp.write_bytes(b"\x64\x86\x02\0" + bytes(100) + b"me_cli.exe\0")
                elif case == "bad-lib":
                    lib.write_bytes(b"!<arch>\n__IMPORT_DESCRIPTOR_me_cli\0")
                elif case == "truncated-exp":
                    exp.write_bytes(exp.read_bytes()[:-1])
                elif case == "truncated-lib":
                    lib.write_bytes(lib.read_bytes()[:-1])
                elif case == "bad-index":
                    data = bytearray(lib.read_bytes())
                    struct.pack_into(">I", data, 72, 8)
                    lib.write_bytes(data)
                elif case == "extra":
                    lib.with_name("notes.txt").write_bytes(b"keep")
                elif case == "missing-exe":
                    exp.with_suffix(".exe").unlink()
                elif case == "missing-pdb":
                    exp.with_suffix(".pdb").unlink()
                elif case == "hardlink":
                    os.link(lib, self.target / "external.lib")
                self.age(root, 48)
                preserved[root] = {path: path.read_bytes() for path in root.rglob("*") if path.is_file()}
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, {keep: "keep"} | {path: "report-only" for path in preserved}))
        for root, files in preserved.items():
            self.assertEqual({path: path.read_bytes() for path in root.rglob("*") if path.is_file()}, files)

    @staticmethod
    def incremental_metadata(version=b"rustc 1.90.0 (test-build)"):
        header = b"rust\0\0\0\x0b" + struct.pack("<QQ", 80, 96) + bytes(range(1, 17))
        return header + bytes([len(version)]) + version + bytes(128 - len(header) - 1 - len(version))

    @staticmethod
    def thin_lto_record(unit=b"a", key=b"A"):
        return unit * 25 + b" " + key * 40 + b"\n"

    def test_incremental_metadata_and_thin_lto_keys_are_eligible(self):
        newest, _ = self.cache(4, 2)
        oldest = []
        for number, names in enumerate((
            ("metadata.rmeta",),
            ("thin-lto-past-keys.bin",),
            ("metadata.rmeta", "thin-lto-past-keys.bin"),
        ), 1):
            root, session = self.cache(number, 48)
            valid_files = {
                "metadata.rmeta": self.incremental_metadata(),
                "thin-lto-past-keys.bin": self.thin_lto_record() + self.thin_lto_record(b"z", b"9"),
            }
            for name in names:
                (session / name).write_bytes(valid_files[name])
            if "thin-lto-past-keys.bin" in names:
                for module in ("a" * 25, "z" * 25):
                    (session / f"{module}.pre-lto.bc").write_bytes(b"BC\xc0\xde" + bytes(12))
                    (session / f"{module}.o").write_bytes(struct.pack("<HH", 0x8664, 1) + bytes(56))
            self.age(root, 48)
            oldest.append(root)
        self.assertEqual(self.run_tool(), (0, {**dict.fromkeys(oldest, "would-remove"), newest: "keep"}))
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, {**dict.fromkeys(oldest, "removed"), newest: "keep"}))
        self.assertEqual(set(self.incremental.iterdir()), {newest})

    def test_invalid_incremental_metadata_or_thin_lto_keys_preserve_entire_group(self):
        keep, _ = self.cache(100, 2)
        metadata = self.incremental_metadata()
        record = self.thin_lto_record()
        bad_metadata = (
            b"", metadata[:40], metadata[:7] + b"\x0c" + metadata[8:],
            metadata[:8] + struct.pack("<QQ", 8, 96) + metadata[24:],
            metadata[:8] + struct.pack("<QQ", 96, 80) + metadata[24:],
            metadata[:8] + struct.pack("<QQ", 80, len(metadata)) + metadata[24:],
            metadata[:40] + b"\x00" + metadata[41:],
            self.incremental_metadata(b"rustc 1.91.0 (test-build)"),
        )
        bad_keys = (
            b"", record[:-1], record[:-1] + b"\r\n", record + record,
            record + self.thin_lto_record(b"z", b"b"), self.thin_lto_record(b"_"),
            record + self.thin_lto_record(b"z", b"g"), record[:-1] + b"\0",
        )
        cases = [
            *(("metadata.rmeta", data) for data in bad_metadata),
            *(("thin-lto-past-keys.bin", data) for data in bad_keys),
            ("missing-index", metadata),
        ]
        for number, (name, data) in enumerate(cases, 1):
            root, session = self.cache(number, 48)
            if name == "missing-index":
                (session / "query-cache.bin").unlink()
                name = "metadata.rmeta"
            (session / name).write_bytes(data)
            self.age(root, 48)
        before = {path: path.read_bytes() for path in self.incremental.rglob("*") if path.is_file()}
        expected = {path: "report-only" for path in self.incremental.iterdir()}
        expected[keep] = "keep"
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected))
        self.assertEqual({path: path.read_bytes() for path in before}, before)

    def test_unknown_incomplete_or_corrupt_incremental_caches_are_untouched(self):
        keep, _ = self.cache(100, 12)
        for number, case in enumerate(("extra", "unknown", "index", "version", "object", "working", "lock", "unpaired", "missing"), 1):
            root, session = self.cache(number, 48)
            if case == "extra":
                (root / "manual").mkdir()
            elif case == "unknown":
                (session / "notes.txt").write_bytes(b"keep")
            elif case == "index":
                (session / "query-cache.bin").write_bytes(b"RSIC\0\0\x40truncated")
            elif case == "version":
                (session / "dep-graph.bin").write_bytes(b"RSIC\0\0\x051.0.0payload")
            elif case == "object":
                next(session.glob("*.o")).write_bytes(b"\x64\x86\xff\xff" + bytes(56))
            elif case == "working":
                session.rename(root / (session.name.rsplit("-", 1)[0] + "-working"))
            elif case == "lock":
                next(root.glob("*.lock")).write_bytes(b"not empty")
            elif case == "unpaired":
                next(root.glob("*.lock")).unlink()
            else:
                (session / "work-products.bin").unlink()
            self.age(root, 48)
        malformed, _ = self.cache(44, 72)
        malformed.rename(self.incremental / "test_crate-not_rust")
        before = {path: path.read_bytes() for path in self.incremental.rglob("*") if path.is_file()}
        expected = {path: "report-only" for path in self.incremental.iterdir()}
        expected[keep] = "keep"
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected))
        self.assertEqual({path: path.read_bytes() for path in before}, before)

    def test_thin_lto_keys_require_complete_unique_records_with_matching_outputs(self):
        keep, _ = self.cache(100, 12)
        for number, case in enumerate(("truncated", "bad-key", "missing-object", "duplicate-tail", "missing-index"), 1):
            root, session = self.cache(number, 48)
            rows = []
            for index in range(9):
                module = f"{index + 1:025x}"
                (session / f"{module}.pre-lto.bc").write_bytes(b"BC\xc0\xde" + bytes(12))
                (session / f"{module}.o").write_bytes(struct.pack("<HH", 0x8664, 1) + bytes(56))
                rows.append(module.encode("ascii") + b" " + b"A" * 40 + b"\n")
            if case == "truncated":
                rows[-1] = rows[-1][:-1]
            elif case == "bad-key":
                rows[-1] = rows[-1].replace(b"A", b"G")
            elif case == "missing-object":
                (session / f"{module}.o").unlink()
            elif case == "duplicate-tail":
                rows[-1] = rows[0]
            else:
                (session / "work-products.bin").unlink()
            (session / "thin-lto-past-keys.bin").write_bytes(b"".join(rows))
            self.age(root, 48)
        before = {path: path.read_bytes() for path in self.incremental.rglob("*") if path.is_file()}
        expected = {path: "report-only" for path in self.incremental.iterdir()} | {keep: "keep"}
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected))
        self.assertEqual({path: path.read_bytes() for path in before}, before)

    def test_rmeta_requires_version_11_and_bounded_offsets(self):
        keep = self.artifact(100, 12)
        invalid = {}
        for number, data in enumerate((b"rust", b"", b"rust\0\0\0\x0a" + struct.pack("<QQ", 64, 80) + bytes(72),
                                       b"rust\0\0\0\x0b" + struct.pack("<QQ", 80, 64) + bytes(72),
                                       b"rust\0\0\0\x0b" + struct.pack("<QQ", 64, 96) + bytes(72)), 1):
            path = self.artifact(number, 48)
            metadata = next((path / "out").glob("*.rmeta"))
            metadata.write_bytes(data)
            self.age(path, 48)
            invalid[metadata] = data
        expected = {path.parent.parent: "report-only" for path in invalid} | {keep: "keep"}
        self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, expected))
        self.assertEqual({path: path.read_bytes() for path in invalid}, invalid)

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
        self.junction(junction, saved)
        code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[hard], "report-only")
        self.assertEqual(report[linked], "report-only")
        self.assertTrue(original.samefile(external))
        self.assertTrue(junction.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)

    def test_incremental_junctions_are_never_enumerated_and_targets_are_unchanged(self):
        linked, _ = self.cache(1, 100)
        nested, session = self.cache(2, 120)
        old, _ = self.cache(3, 48)
        self.cache(4, 24)
        links = (linked, session)
        targets = (self.target / "saved-crate", self.target / "saved-session")
        for path, target in zip(links, targets):
            self.junction(path, target)
        before = {path: path.read_bytes() for target in targets for path in target.rglob("*") if path.is_file()}
        iterdir = Path.iterdir

        def guarded(path):
            self.assertFalse(any(path == link or link in path.parents for link in (*links, *targets)), str(path))
            return iterdir(path)

        with patch.object(Path, "iterdir", guarded):
            code, report = self.run_tool("--apply", "--confirm-idle")
        self.assertEqual(code, 0)
        self.assertEqual(report[old], "removed")
        self.assertEqual(report[linked], "report-only")
        self.assertEqual(report[nested], "report-only")
        self.assertTrue(all(path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT for path in links))
        self.assertEqual({path: path.read_bytes() for path in before}, before)

    def test_incremental_root_junction_is_not_enumerated(self):
        old, _ = self.cache(1, 100)
        self.cache(2, 24)
        target = self.target / "saved-incremental"
        self.junction(self.incremental, target)
        self.build.rmdir()
        with patch.object(Path, "iterdir", side_effect=AssertionError("unexpected enumeration")):
            self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, {self.incremental: "report-only"}))
        self.assertTrue((target / old.name / "s-hd7w4w1s9p-12ab3xy.lock").exists())

    def test_incremental_hard_links_streams_and_read_only_files_protect_whole_cache(self):
        hard, hard_session = self.cache(1, 100)
        stream, stream_session = self.cache(2, 120)
        readonly, ro_session = self.cache(3, 140)
        self.cache(4, 24)
        linked = next(hard_session.glob("*.o"))
        external = self.target / "backup.o"
        os.link(linked, external)
        notes = Path(f"{stream_session}:Notes")
        notes.write_bytes(b"keep")
        ro_file = ro_session / "query-cache.bin"
        before = {path: path.read_bytes() for path in ro_session.iterdir()}
        ro_file.chmod(stat.S_IREAD)
        self.addCleanup(ro_file.chmod, stat.S_IWRITE)
        code, report = self.run_tool("--apply", "--confirm-idle", "--skip-active")
        self.assertEqual(code, 1)
        self.assertEqual(report[hard], "report-only")
        self.assertEqual(report[stream], "report-only")
        self.assertEqual(report[readonly], "blocked")
        self.assertTrue(linked.samefile(external))
        self.assertEqual(notes.read_bytes(), b"keep")
        self.assertEqual({path: path.read_bytes() for path in before}, before)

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

    def test_incremental_session_locked_or_replaced_after_scan_is_not_removed(self):
        old, session = self.cache(1, 100)
        self.cache(2, 12)
        lock = next(old.glob("*.lock"))
        index = session / "query-cache.bin"
        before = {path: path.read_bytes() for path in (*session.iterdir(), lock)}
        real_remove = prune.remove

        def lock_then_remove(snapshot):
            with lock.open("r+b") as active:
                msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
                return real_remove(snapshot)

        def replace_then_remove(snapshot):
            replacement = self.target / "new-index"
            replacement.write_bytes(before[index])
            os.replace(replacement, index)
            return real_remove(snapshot)

        for operation in (lock_then_remove, replace_then_remove):
            with self.subTest(operation=operation.__name__), patch.object(prune, "remove", side_effect=operation):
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

    def test_no_build_yet_is_a_safe_noop(self):
        self.target = self.target.parent / "fresh" / "target"
        self.target.parent.mkdir()
        for directory in (self.target, self.target / "debug"):
            self.assertEqual(self.run_tool("--apply", "--confirm-idle"), (0, {directory: "report-only"}))
            self.assertFalse(directory.exists())
            directory.mkdir()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)

    def test_check_profile_accepts_build_and_legacy_locks_without_artifact_lock(self):
        old = self.old_and_new_hashes()
        (self.build.parent / ".cargo-build-lock").touch()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 0)
        self.assertFalse(old.exists())

    def test_modern_profile_requires_compatibility_lock(self):
        old = self.old_and_new_hashes()
        self.lock.unlink()
        locks = (self.build.parent / ".cargo-build-lock", self.build.parent / ".cargo-artifact-lock")
        for path in locks:
            path.touch()
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
        self.assertTrue(old.exists())
        self.lock.touch()
        for path in locks:
            with self.subTest(lock=path.name), path.open("r+b") as active:
                msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
                self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 1)
                self.assertTrue(old.exists())
        self.assertEqual(self.run_tool("--apply", "--confirm-idle")[0], 0)
        self.assertFalse(old.exists())

    def test_skip_active_only_suppresses_process_and_lock_conflicts(self):
        old, _ = self.cache(1, 100)
        self.cache(2, 12)
        apply = ("--apply", "--confirm-idle")
        gate = (*apply, "--skip-active")
        skipped = (0, {self.build.parent: "skipped-active"})
        self.assertEqual(self.run_tool(*gate, busy=True), skipped)
        for path in (self.lock, next(old.glob("*.lock"))):
            with self.subTest(lock=path.name), path.open("r+b") as active:
                msvcrt.locking(active.fileno(), msvcrt.LK_NBLCK, 1)
                self.assertEqual(self.run_tool(*apply)[0], 1)
                self.assertEqual(self.run_tool(*gate), skipped)
                self.assertTrue(old.exists())
            with prune.plain(path, False, cargo_lock=True):
                pass
        with patch.object(prune, "assert_idle", side_effect=subprocess.TimeoutExpired("process query", 15)):
            self.assertEqual(self.run_tool(*gate)[0], 1)
        self.lock.unlink()
        self.assertEqual(self.run_tool(*gate)[0], 1)
        self.assertTrue(old.exists())

    def test_late_activity_never_masks_prior_removal_errors(self):
        old = self.old_and_new_hashes()
        cached, _ = self.cache(1, 100)
        self.cache(2, 12)
        checks = [None, None, prune.ActiveCache("busy")]
        with patch.object(prune, "assert_idle", side_effect=checks), patch.object(prune, "remove", side_effect=prune.RemovalError("error", 0)):
            code, report = self.run_tool("--apply", "--confirm-idle", "--skip-active")
        self.assertEqual(code, 1)
        self.assertEqual(report[old], "blocked")
        self.assertEqual(report[self.build.parent], "skipped-active")
        self.assertTrue(cached.exists())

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
