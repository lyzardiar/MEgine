#!/usr/bin/env python3
"""Run the FA staging CLI against a fixed synthetic project and write its exit-code receipt."""

import json
import os
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile


SCRIPT = Path(__file__).with_name("prepare-canvas-font-mutations.py").resolve()
DRIVER = runpy.run_path(str(SCRIPT))


def test_font(advance, offset=0):
    """A small synthetic sfnt for testing advance parsing and copy isolation."""
    head, hhea, maxp, os2 = bytearray(54), bytearray(36), bytearray(32), bytearray(78)
    struct.pack_into(">I", head, 0, 0x00010000)
    struct.pack_into(">IHH", head, 12, 0x5F0F3CF5, 0, 1000)
    struct.pack_into(">Ihhh", hhea, 0, 0x00010000, 800, -200, 0)
    struct.pack_into(">H", hhea, 34, 3)
    struct.pack_into(">IH", maxp, 0, 0x00010000, 3)
    cmap = struct.pack(">HHHHIHHIIIIIII", 0, 1, 3, 10, 12, 12, 0, 40, 0, 2, 32, 32, 2, 65)
    cmap += struct.pack(">II", 65, 1)
    glyf = bytearray(30)
    for index, value in [(0, 1), (6, 400), (8, 500), (10, 2), (19, 400), (21, -200), (27, 500)]:
        struct.pack_into(">h", glyf, index, value)
    glyf[14:17] = b"\x01" * 3
    tables = {
        b"OS/2": os2, b"cmap": cmap, b"glyf": glyf, b"head": head, b"hhea": hhea,
        b"hmtx": struct.pack(">HhHhHh", advance, 0, advance, 0, 250, 0),
        b"loca": struct.pack(">HHHH", 0, 0, 15, 15), b"maxp": maxp,
    }
    out = bytearray(12 + 16 * len(tables))
    struct.pack_into(">IH", out, 0, 0x00010000, len(tables))
    for i, (tag, bytes_) in enumerate(sorted(tables.items())):
        struct.pack_into(">4sIII", out, 12 + i * 16, tag, 0, offset + len(out), len(bytes_))
        out.extend(bytes_)
        out.extend(bytes(-len(out) % 4))
    return bytes(out)


def guid_tuple(guid):
    return "((" + ", ".join(str(byte) for byte in guid.bytes) + "))"


def sample(folder):
    project = folder / "fixed-project"
    ttc_path = DRIVER["COLLECTION"]
    for font, guid in DRIVER["GUIDS"].items():
        path = project / font
        path.parent.mkdir(parents=True, exist_ok=True)
        if font == ttc_path:
            first = test_font(500, 20)
            second_offset = 20 + len(first)
            path.write_bytes(struct.pack(">4sIIII", b"ttcf", 0x00010000, 2, 20, second_offset) + first + test_font(750, second_offset))
        else:
            path.write_bytes(test_font(500))
        extra = ", font: (face_index: 1)" if font == ttc_path else ""
        DRIVER["meta_path"](path).write_text(f"(schema_version: 2, importer: Font, guid: {guid_tuple(guid)}{extra})\n", encoding="utf-8")
    (project / "meproject.ron").write_text('(schema_version: 1, name: "FA staging test")\n', encoding="utf-8")
    settings = project / "ProjectSettings/FontSettings.ron"
    settings.parent.mkdir()
    settings.write_text("(allow_system_fallback: false)\n", encoding="utf-8")
    scene = project / DRIVER["SCENE"]
    scene.parent.mkdir()
    cjk = DRIVER["CJK"]
    extra = DRIVER["EXTRA"]
    cjk_ref = f'(guid: Some({guid_tuple(DRIVER["GUIDS"][cjk])}), path: "{cjk.as_posix()}")'
    extra_ref = f'(path: "{extra.as_posix()}")'
    scene.write_bytes(('\ufeff(schema_version: 25, entities: [\r\n'
        '  (name: "Other", ui_text: Some((text: "Label_FA04_SharedSymbol [ignored]"))),\r\n'
        '  (name: "Label_FA04_SharedSymbol", ui_text: Some((text: "OK！", fallback_fonts: [\r\n'
        f'    {cjk_ref}, /* outer " /* nested */ comment */\r\n    {extra_ref},\r\n  ]))),\r\n'
        '])\r\n').encode())
    wide = folder / "MeTestLatin-wide.ttf"
    wide.write_bytes(test_font(750))
    return project, wide


def main():
    root = DRIVER["ROOT"]
    evidence = DRIVER["checked_path"](DRIVER["EVIDENCE"])
    evidence.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="mutation-self-test-", dir=evidence))
    project, wide = sample(folder)
    before = DRIVER["fingerprint"](project)
    records = {}
    positive = folder / "accepted"

    def run(label, output, code, expected, *, project_path=project, width_path=wide):
        cmd = [sys.executable, "-B", str(SCRIPT), "--project", str(project_path), "--wide-font", str(width_path), "--output", str(output)]
        result = subprocess.run(cmd, cwd=root, capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
        records[label] = {"command": cmd, "exit_code": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
        if result.returncode != code or expected not in result.stdout + result.stderr:
            raise ValueError(f"{label}: expected exit {code} and {expected!r}")

    try:
        run("fixed-sample", positive, 0, "7 isolated states")
        receipt = json.loads((positive / "summary.json").read_text(encoding="utf-8"))
        states = receipt["states"]
        require = DRIVER["require"]
        require(receipt["source"]["before"] == receipt["source"]["after"] == before, "source fingerprint")
        for state in ("baseline", "fa04c-restored", "fa06-restored"):
            require(states[state]["after"] == before, f"{state} baseline fingerprint")
        latin, collection = DRIVER["LATIN"], DRIVER["COLLECTION"]
        latin_meta, ttc_meta = map(DRIVER["meta_path"], (latin, collection))
        paths = {name: positive / entry["project"] for name, entry in states.items()}
        require(DRIVER["face_metadata"]((paths["fa02b-face0"] / ttc_meta).read_bytes())[2] == 0, "TTC face")
        require(states["fa04b-extra-first"]["changed_files"] == [DRIVER["SCENE"].as_posix()], "local fallback edit")
        require(all(not (paths["fa06-missing"] / path).exists() for path in (latin, latin_meta)), "removed pair")
        require((paths["fa07-wide"] / latin).read_bytes() == wide.read_bytes(), "explicit wide bytes")
        require((paths["fa07-wide"] / latin_meta).read_bytes() == (project / latin_meta).read_bytes(), "Latin GUID sidecar")
        require(all(not (path / ttc_meta).samefile(project / ttc_meta) for path in paths.values()), "physical copy isolation")
        outside = root / ("forbidden-" + folder.name)
        run("outside-output", outside, 1, "output must be a fresh child")
        require(not outside.exists(), "out-of-bounds command created the target")
        run("parent-traversal", folder / ".." / "forbidden", 1, "unsafe output path")
        run("existing-output", positive, 1, "output already exists")
        run("inside-input", project / "forbidden", 1, "output overlaps an input")
        run("not-wide", folder / "wrong-width", 1, "750-unit advance", width_path=project / latin)

        link = folder / "redirect"
        if os.name == "nt":
            env = dict(os.environ, MENGINE_TEST_FA_LINK=str(link), MENGINE_TEST_FA_TARGET=str(project))
            subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                            "New-Item -ItemType Junction -Path $env:MENGINE_TEST_FA_LINK -Target $env:MENGINE_TEST_FA_TARGET | Out-Null"],
                           env=env, check=True)
        else:
            link.symlink_to(project, target_is_directory=True)
        try:
            run("linked-output", link / "forbidden", 1, "link or reparse point")
            run("linked-source", folder / "bad-source", 1, "link or reparse point", project_path=link)
        finally:
            if os.name == "nt":
                link.rmdir()
            else:
                link.unlink()
        require(DRIVER["fingerprint"](project) == before, "negative commands changed the source")
        report = {"status": "passed", "exit_code": 0, "baseline_sha256": before["sha256"],
                  "positive_receipt": "accepted/summary.json", "commands": records}
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        report = {"status": "failed", "exit_code": 1, "error": str(error), "commands": records}
        print(error, file=sys.stderr)
    result = folder / "self-test.json"
    result.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"{report['status']}: {len(records)} CLI commands; receipt {result}")
    return report["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())
