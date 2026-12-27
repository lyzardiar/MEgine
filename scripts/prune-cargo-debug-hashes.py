#!/usr/bin/env python3
"""Report or prune stale MEgine Cargo Debug compiler caches on Windows."""

import argparse
from collections import Counter
from contextlib import ExitStack, contextmanager
import ctypes as ct
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import time

HASH = re.compile(r"[0-9a-f]{16}")
UNIT = re.compile(r"(test-integration-test|test-bin|lib|bin)-([A-Za-z0-9_-]+)")
APPLICATIONS = {"me-editor", "me-player"}
JSON_LIMIT = 1024 * 1024
PDB_MAGIC = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\0\0\0"
STAMP = b"This file has an mtime of when this was started."
NUMERIC_KEYS = ("rustc", "target", "profile", "path", "config", "compile_kind")

if os.name == "nt":
    kernel = ct.WinDLL("kernel32", use_last_error=True)

    def winapi(name, result, *args):
        function = getattr(kernel, name)
        function.argtypes, function.restype = args, result
        return function

    system_directory = winapi("GetSystemDirectoryW", w.UINT, w.LPWSTR, w.UINT)
    create = winapi("CreateFileW", w.HANDLE, w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE)
    lock = winapi("LockFileEx", w.BOOL, w.HANDLE, w.DWORD, w.DWORD, w.DWORD, w.DWORD, w.LPVOID)
    basic_info = winapi("GetFileInformationByHandleEx", w.BOOL, w.HANDLE, ct.c_int, w.LPVOID, w.DWORD)
    dispose = winapi("SetFileInformationByHandle", w.BOOL, w.HANDLE, ct.c_int, w.LPVOID, w.DWORD)
    close = winapi("CloseHandle", w.BOOL, w.HANDLE)


class Overlapped(ct.Structure):
    _fields_ = [("internal", ct.c_size_t), ("high", ct.c_size_t), ("offset", w.DWORD),
                ("offset_high", w.DWORD), ("event", w.HANDLE)]


def require_default_stream(handle, path, directory):
    buffer = ct.create_string_buffer(1024)
    if not basic_info(handle, 7, buffer, len(buffer)):  # FileStreamInfo
        error = ct.get_last_error()
        if directory and error == 38:  # ERROR_HANDLE_EOF, directory has no streams
            return
        raise ct.WinError(error)
    offset, size = struct.unpack_from("<II", buffer)
    if offset or buffer.raw[24:24 + size] != "::$DATA".encode("utf-16-le"):
        raise ValueError(f"named or unverified data stream: {path}")


@contextmanager
def plain(path, directory, *, delete=False, cargo_lock=False, check_streams=False):
    # Read data and attributes so share checks apply. Never share DELETE.
    access = 0xC0000000 if cargo_lock else 0x10081 if delete else 0x81
    share = int(directory) if delete else 3  # Only directory enumeration can share reads during deletion.
    # OPEN_REPARSE_POINT | BACKUP_SEMANTICS.
    handle = create("\\\\?\\" + str(path), access, share, None, 3, 0x02200000, None)
    if handle == ct.c_void_p(-1).value:
        raise ct.WinError(ct.get_last_error())
    try:
        times = (ct.c_int64 * 5)()  # FILE_BASIC_INFO, including NTFS ChangeTime
        if not basic_info(handle, 0, ct.byref(times), ct.sizeof(times)):
            raise ct.WinError(ct.get_last_error())
        if times[4] & 0x440 or bool(times[4] & 16) != directory:
            raise ValueError(f"reparse point or unexpected entry: {path}")
        if delete and times[4] & 1:
            raise ValueError(f"read-only entry: {path}")
        stat = path.lstat()
        if not stat.st_ino or (not directory and stat.st_nlink != 1):
            raise ValueError(f"hard link or unidentified entry: {path}")
        if check_streams or delete:
            require_default_stream(handle, path, directory)
        held = Overlapped()
        if cargo_lock and not lock(handle, 3, 0, 1, 0, ct.byref(held)):
            raise ct.WinError(ct.get_last_error())
        yield handle, (stat.st_dev, stat.st_ino, stat.st_size, times[3]), stat.st_mtime
    finally:
        close(handle)


def valid_binary(name, data, size):
    if name.endswith(".pdb"):
        if len(data) < 56 or not data.startswith(PDB_MAGIC):
            return False
        block_size, _, blocks, directory_size = struct.unpack_from("<4I", data, 32)
        return block_size in {512, 1024, 2048, 4096, 8192} and blocks * block_size == size and 0 < directory_size < size
    if len(data) < 64 or not data.startswith(b"MZ"):
        return False
    offset, = struct.unpack_from("<I", data, 60)
    if not 64 <= offset <= len(data) - 26 or data[offset:offset + 4] != b"PE\0\0":
        return False
    machine, sections = struct.unpack_from("<2H", data, offset + 4)
    optional_size, flags, magic = struct.unpack_from("<3H", data, offset + 20)
    return machine == 0x8664 and 0 < sections <= 96 and optional_size >= 240 and flags & 2 and magic == 0x20B


def generated_files(candidate):
    if {p.name for p in candidate.iterdir()} != {"fingerprint", "out"}:
        raise ValueError("unknown entries or arbitrary build-script outputs")
    fingerprint, output = candidate / "fingerprint", candidate / "out"
    with plain(fingerprint, True, check_streams=True) as (_, fingerprint_id, fingerprint_time), \
         plain(output, True, check_streams=True) as (_, output_id, output_time):
        names = {p.name for p in fingerprint.iterdir()}
        units = [name for name in names if UNIT.fullmatch(name)]
        if not units:
            raise ValueError("missing Cargo unit fingerprint")
        if len(units) > 1:
            raise ValueError("multiple Cargo unit fingerprints")
        unit = units[0]
        kind, target = UNIT.fullmatch(unit).groups()
        normalized = target.replace("-", "_")
        required = {unit, f"{unit}.json", f"dep-{unit}", "invoked.timestamp"}
        if not required <= names <= required | {f"output-{unit}"}:
            raise ValueError("unexpected fingerprint files")
        artifacts = {p.name for p in output.iterdir()}
        stem = f"{normalized}-{candidate.name}"
        binary_layout = kind in {"test-bin", "test-integration-test"} or any(
            name.endswith((".exe", ".pdb")) for name in artifacts
        )
        archive = f"lib{stem}.rlib"
        metadata = f"lib{stem}.rmeta"
        if binary_layout:
            crate = candidate.parent.name
            if crate not in APPLICATIONS or kind == "lib" or (kind != "test-integration-test" and target != crate):
                raise ValueError("executable outside the verified Editor or Player layout")
            if kind == "bin" and f"{normalized}.d" in artifacts:
                stem = normalized
            dep = f"{stem}.d"
            pair = {dep, f"{stem}.exe", f"{stem}.pdb"}
            if not pair <= artifacts <= pair | {metadata}:
                raise ValueError("unexpected executable or symbol layout")
        else:
            dep = f"{stem}.d"
            if dep not in artifacts or not artifacts <= {dep, archive, metadata}:
                raise ValueError("unexpected compiler outputs")
        snapshot = {fingerprint: (True, fingerprint_id), output: (True, output_id)}
        last_write = max(fingerprint_time, output_time)
        for path in [*(fingerprint / name for name in sorted(names)), *(output / name for name in sorted(artifacts))]:
            with plain(path, False, check_streams=True) as (_, identity, mtime):
                snapshot[path] = (False, identity)
                last_write = max(last_write, mtime)
                is_json = path.name == f"{unit}.json"
                if is_json and identity[2] > JSON_LIMIT:
                    raise ValueError("fingerprint JSON exceeds 1 MiB")
                with path.open("rb") as file:
                    prefix = file.read(JSON_LIMIT + 1 if is_json else 1024)
                if path.name == unit:
                    valid = bool(re.fullmatch(b"[0-9a-f]{16}", prefix))
                elif is_json:
                    if len(prefix) > JSON_LIMIT:
                        raise ValueError("fingerprint JSON exceeds 1 MiB")
                    try:
                        record = json.loads(prefix)
                    except RecursionError as error:
                        raise ValueError("fingerprint JSON exceeds the parser nesting limit") from error
                    valid = isinstance(record, dict) and all(type(record.get(key)) is int for key in NUMERIC_KEYS)
                    valid = valid and all(isinstance(record.get(key), list) for key in ("deps", "local", "rustflags"))
                elif path.name == "invoked.timestamp":
                    valid = prefix == STAMP
                elif path.name == f"dep-{unit}":
                    valid = prefix[:5] == b"\x01\x00\x00\x00\xff"
                elif path.name == f"output-{unit}":
                    valid = prefix.startswith(b'{"$message_type":')
                elif path.name == dep:
                    source_path = str(output / dep).replace("\\", "/").casefold()
                    decoded = os.fsdecode(prefix).replace("\\ ", " ").replace("\\", "/").casefold()
                    valid = decoded.startswith(source_path + ":")
                elif path.name == archive:
                    valid = kind == "lib" and prefix.startswith(b"!<arch>\n")
                elif path.suffix in {".exe", ".pdb"}:
                    valid = valid_binary(path.name, prefix, identity[2])
                else:
                    valid = prefix.startswith(b"rust") or (kind != "lib" and not prefix)
                if not valid:
                    raise ValueError(f"unrecognized compiler file: {path.name}")
        return snapshot, last_write


class Report:
    def __init__(self, jsonl):
        self.jsonl = jsonl
        self.counts = Counter()
        self.lengths = Counter()
        self.reasons = Counter()

    def add(self, action, path, reason="", length=0):
        self.counts[action] += 1
        self.lengths[action] += length
        if action == "report-only":
            self.reasons[reason.split(": ", 1)[0]] += 1
        if self.jsonl:
            print(json.dumps({"action": action, "path": str(path), "reason": reason, "bytes": length}, ensure_ascii=True))
        elif action in {"blocked", "partial"}:
            print(f"{action}: {path} ({reason})")

    def finish(self):
        if self.jsonl:
            return
        for action in ("would-remove", "removed"):
            length = self.lengths[action]
            print(f"{action}: {self.counts[action]} hashes, {length:,} bytes ({length / 1024**3:.2f} GiB)")
        print(f"kept: {self.counts['keep']}   report-only: {self.counts['report-only']}   "
              f"blocked: {self.counts['blocked']}   partial: {self.counts['partial']}")
        for reason, count in self.reasons.most_common():
            print(f"  {count:5}  {reason}")


class RemovalError(ValueError):
    def __init__(self, error, marked):
        status = f"marked {marked} for deletion before failure" if marked else "no entries removed"
        super().__init__(f"{status}: {error}")
        self.marked = marked


def remove(snapshot):
    marked = 0
    try:
        with ExitStack() as tree:
            prepared = []
            for path in sorted(snapshot, key=lambda entry: (len(entry.parts), entry)):
                directory, expected = snapshot[path]
                entry = tree.enter_context(ExitStack())
                handle, identity, _ = entry.enter_context(plain(path, directory, delete=True))
                if identity != expected:
                    raise ValueError(f"entry changed since inspection: {path}")
                prepared.append((path, directory, handle, entry))
            for path, directory, _, _ in prepared:
                if directory and set(path.iterdir()) != {child for child in snapshot if child != path and child.parent == path}:
                    raise ValueError(f"directory changed since inspection: {path}")
            delete = w.BOOL(True)
            for _, _, handle, entry in reversed(prepared):
                if not dispose(handle, 4, ct.byref(delete), ct.sizeof(delete)):
                    raise ct.WinError(ct.get_last_error())
                marked += 1
                entry.close()
    except (OSError, ValueError) as error:
        raise RemovalError(error, marked) from error


def profile_locks(profile):
    legacy = profile / ".cargo-lock"
    build = profile / ".cargo-build-lock"
    artifacts = profile / ".cargo-artifact-lock"
    present = []
    for path in (legacy, build, artifacts):
        try:
            path.lstat()
        except FileNotFoundError:
            continue
        present.append(path)
    if not present or (build in present) != (artifacts in present):
        raise ValueError(f"missing or incomplete Cargo profile locks: {profile}")
    return present


def assert_idle(target):
    buffer = ct.create_unicode_buffer(260)
    length = system_directory(buffer, len(buffer))
    powershell = Path(buffer.value) / "WindowsPowerShell" / "v1.0" / "powershell.exe"
    if not 0 < length < len(buffer) or not powershell.is_absolute():
        raise OSError("cannot resolve the absolute path to Windows PowerShell")
    command = ("$OutputEncoding=[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);"
               "$ErrorActionPreference='Stop';"
               "(Get-Process | Where-Object { $_.ProcessName -match "
               "'^(cargo($|-)|rustc$|rustdoc$|crew-build$|build[-_]script[-_]build|me[-_](editor|player|cli)($|-))'"
               " -or ($_.Path -and $_.Path.StartsWith($env:MEGINE_CARGO_CACHE_ROOT,[StringComparison]::OrdinalIgnoreCase))"
               " }).ProcessName")
    result = subprocess.run([str(powershell), "-NoProfile", "-NonInteractive", "-Command", command],
                            capture_output=True, encoding="utf-8", check=True, timeout=15,
                            env=dict(os.environ, MEGINE_CARGO_CACHE_ROOT=str(target) + "\\"))
    if result.stdout.strip():
        raise ValueError(f"build or acceptance process active: {', '.join(result.stdout.split())}")


def scan(build, apply, report):
    cutoff = time.time() - 86400
    result = 0
    check_after = 0
    for crate in sorted(build.iterdir()):
        if not re.fullmatch(r"[A-Za-z0-9_-]+", crate.name):
            report.add("report-only", crate, "unrecognized crate directory")
            continue
        with ExitStack() as guard:
            try:
                guard.enter_context(plain(crate, True))
            except (OSError, ValueError) as error:
                report.add("report-only", crate, str(error))
                continue
            ready = []
            for candidate in sorted(crate.iterdir()):
                try:
                    if not HASH.fullmatch(candidate.name):
                        raise ValueError("unrecognized hash directory")
                    with plain(candidate, True, check_streams=True) as (_, identity, mtime):
                        snapshot, written = generated_files(candidate)
                        snapshot[candidate] = (True, identity)
                        ready.append((max(mtime, written), candidate, snapshot))
                except (OSError, ValueError) as error:
                    report.add("report-only", candidate, str(error))
            for index, (mtime, candidate, snapshot) in enumerate(sorted(ready, reverse=True)):
                length = sum(identity[2] for directory, identity in snapshot.values() if not directory)
                if index < 2 or mtime >= cutoff:
                    report.add("keep", candidate, "newest two verified hashes or touched within 24 hours", length)
                elif not apply:
                    report.add("would-remove", candidate, length=length)
                else:
                    if time.monotonic() >= check_after:
                        assert_idle(build.parent.parent)
                        check_after = time.monotonic() + 30
                    try:
                        remove(snapshot)
                        report.add("removed", candidate, length=length)
                    except RemovalError as error:
                        report.add("partial" if error.marked else "blocked", candidate, str(error))
                        result = 1
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", type=Path, default=Path(__file__).absolute().parent.parent / "target")
    parser.add_argument("--apply", action="store_true", help="remove verified stale compiler hashes")
    parser.add_argument("--confirm-idle", action="store_true", help="confirm the target is reserved for cache maintenance")
    parser.add_argument("--jsonl", action="store_true", help="show detailed entries as JSON lines")
    args = parser.parse_args()
    if args.apply and not args.confirm_idle:
        parser.error("--apply requires --confirm-idle")
    target = Path(os.path.abspath(args.target))
    if os.name != "nt" or not re.fullmatch(r"[A-Za-z]:\\", target.anchor) or target.name != "target":
        parser.error("expected a local Windows target directory")
    build = target / "debug" / "build"
    report = Report(args.jsonl)
    try:
        with ExitStack() as guard:
            for directory in (*reversed(build.parents), build):
                guard.enter_context(plain(directory, True))
            if args.apply:
                locks = profile_locks(build.parent)
                for path in locks:
                    guard.enter_context(plain(path, False, cargo_lock=True))
                if profile_locks(build.parent) != locks:
                    raise ValueError(f"Cargo profile locks changed during acquisition: {build.parent}")
                assert_idle(target)
            return scan(build, args.apply, report)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report.add("blocked", build, str(error))
        return 1
    finally:
        report.finish()


if __name__ == "__main__":
    sys.exit(main())
