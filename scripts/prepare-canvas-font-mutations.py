#!/usr/bin/env python3
"""Prepare independent FA-02/04/06/07 projects (Canvas font spec sections 4.2-4.4).

Run from the checkout with `python -B scripts/prepare-canvas-font-mutations.py
--wide-font <MeTestLatin-wide.ttf>`. Use --project to select a fixture explicitly
and --output to choose a fresh directory under the Canvas font evidence root.
Read summary.json for the project paths and SHA-256 fingerprints. The QA driver
owns the output directory until it has consumed the staged projects.
"""

import argparse
from hashlib import file_digest, sha256
import json
from pathlib import Path
import re
import shutil
import stat
import struct
import sys
from uuid import UUID, uuid4


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/canvas-font-assets"
SCENE = Path("assets/scenes/Main.mscene.ron")
FONTS = Path("assets/Fonts")
LATIN = FONTS / "MeTestLatin.ttf"
COLLECTION = FONTS / "MeTestCollection.ttc"
CJK = FONTS / "MeTestCjk.ttf"
EXTRA = FONTS / "MeTestExtra.ttf"
GUIDS = {
    LATIN: UUID("4cf7b9cc-372c-478e-8065-63210577aab0"),
    COLLECTION: UUID("4d3a8322-f69b-418f-8259-d7090164f9fc"),
    CJK: UUID("87472ece-858e-4ebb-a9c5-0906c2fd58f0"),
    EXTRA: UUID("65433d87-7004-45b2-bdcc-615adbd38881"),
}
LABEL = "Label_FA04_SharedSymbol"
TOKEN = re.compile(r'\s+|\ufeff|//[^\r\n]*|/\*|"(?:\\.|[^"\\])*"|[A-Za-z_][A-Za-z_0-9]*|[0-9]+|.', re.DOTALL)
COMMENT_BOUNDARY = re.compile(r"/\*|\*/")
CLOSE = {"(": ")", "[": "]", "{": "}"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def real_node(info, path):
    require(not stat.S_ISLNK(info.st_mode) and not getattr(info, "st_file_attributes", 0) & 0x400,
            f"link or reparse point is not allowed: {path}")
    return info


def checked_path(path):
    require(".." not in path.parts and (not path.drive or path.is_absolute()), f"unsafe path: {path}")
    path = path.absolute()
    for entry in (*reversed(path.parents), path):
        try:
            real_node(entry.lstat(), entry)
        except FileNotFoundError:
            break
    require(path.resolve() == path, f"path resolves outside its declared location: {path}")
    return path


def checked_output(path, source, wide):
    require(".." not in path.parts, f"unsafe output path: {path}")
    require(path.absolute().is_relative_to(EVIDENCE) and path.absolute() != EVIDENCE,
            f"output must be a fresh child of {EVIDENCE}")
    output = checked_path(path)
    require(not any(part.endswith((".", " ")) or ":" in part for part in output.relative_to(EVIDENCE).parts),
            f"unsafe output name: {output}")
    require(not output.is_relative_to(source) and not source.is_relative_to(output)
            and not wide.is_relative_to(output), "output overlaps an input")
    require(not output.exists(), f"output already exists: {output}")
    return output


def file_fingerprint(path):
    with path.open("rb") as stream:
        return {"size": path.stat().st_size, "sha256": file_digest(stream, "sha256").hexdigest()}


def fingerprint(root):
    directories = []
    files = {}

    def scan(directory):
        for path in sorted(directory.iterdir()):
            info = real_node(path.lstat(), path)
            relative = path.relative_to(root).as_posix()
            if stat.S_ISDIR(info.st_mode):
                directories.append(relative)
                scan(path)
            else:
                require(stat.S_ISREG(info.st_mode), f"expected a regular fixture file: {path}")
                files[relative] = file_fingerprint(path)

    scan(root)
    manifest = {"directories": sorted(directories), "files": files}
    return dict(manifest, sha256=sha256(json.dumps(manifest, sort_keys=True, separators=(",", ":")).encode()).hexdigest())


def copy_project(source, target, manifest):
    target.mkdir()
    for directory in manifest["directories"]:
        (target / directory).mkdir()
    for relative in manifest["files"]:
        origin = source / relative
        real_node(origin.lstat(), origin)
        with origin.open("rb") as source_file, (target / relative).open("xb") as target_file:
            shutil.copyfileobj(source_file, target_file)


class Ron:
    """Find fixture fields and retain their exact character spans."""

    def __init__(self, data):
        self.source = data.decode("utf-8")
        self.tokens = []
        self.ends = {}
        stack = []
        position = 0
        while position < len(self.source):
            token = TOKEN.match(self.source, position)
            text = token[0]
            position = token.end()
            if text == "/*":
                depth = 1
                for delimiter in COMMENT_BOUNDARY.finditer(self.source, position):
                    depth += 1 if delimiter[0] == "/*" else -1
                    if depth == 0:
                        position = delimiter.end()
                        break
                require(depth == 0, "unterminated RON comment")
                continue
            if text.isspace() or text == "\ufeff" or text.startswith("//"):
                continue
            index = len(self.tokens)
            self.tokens.append(token)
            if text in CLOSE:
                stack.append(index)
            if text in CLOSE.values():
                require(stack and CLOSE[self.at(stack[-1])] == text, "unbalanced RON delimiters")
                self.ends[stack.pop()] = index
        require(not stack and self.tokens, "empty or unbalanced RON")

    def at(self, index):
        return self.tokens[index][0]

    def items(self, span, opener):
        start, end = span
        require(self.at(start) == opener and self.ends.get(start) == end, f"expected a RON {opener} group")
        first = index = start + 1
        while index < end:
            if self.at(index) == ",":
                require(index > first, "empty RON item")
                yield first, index - 1
                first = index + 1
            index = self.ends.get(index, index) + 1
        if first < end:
            yield first, end - 1

    def fields(self, span):
        result = {}
        for start, end in self.items(span, "("):
            name = self.at(start)
            require(start + 2 <= end and self.at(start + 1) == ":" and name not in result, f"invalid duplicate or malformed RON field {name}")
            result[name] = (start + 2, end)
        return result

    def some(self, span):
        start, end = span
        require(end - start >= 3 and self.at(start) == "Some" and self.at(start + 1) == "("
                and self.ends.get(start + 1) == end, "expected an explicit Some(...)")
        return start + 2, end - 1

    def bounds(self, span):
        first, last = span
        return self.tokens[first].start(), self.tokens[last].end()

    def raw(self, span):
        first, last = self.bounds(span)
        return self.source[first:last]

    def guid(self, span):
        start, end = span
        if start == end:
            return UUID(json.loads(self.at(start)))
        require(self.at(start) == "(" and self.ends.get(start) == end and
                self.at(start + 1) == "(" and self.ends.get(start + 1) == end - 1, "malformed AssetGuid")
        byte_items = list(self.items((start + 1, end - 1), "("))
        require(len(byte_items) == 16 and all(first == last and self.at(first).isascii()
                and self.at(first).isdigit() for first, last in byte_items), "malformed AssetGuid bytes")
        return UUID(bytes=bytes(int(self.at(first)) for first, _ in byte_items))

    def root_fields(self):
        return self.fields((0, len(self.tokens) - 1))


def meta_path(font):
    return font.with_name(font.name + ".meta")


def face_metadata(data):
    ron = Ron(data)
    fields = ron.root_fields()
    require(ron.raw(fields["importer"]) == "Font", "expected Font sidecar")
    slot = ron.fields(fields["font"]).get("face_index") if "font" in fields else None
    face = int(ron.raw(slot)) if slot else 0
    return ron, ron.guid(fields["guid"]), face, slot


def change_face(data):
    ron, guid, face, slot = face_metadata(data)
    require(face == 1 and slot is not None, "expected TTC face 1 in the baseline sidecar")
    first, last = ron.bounds(slot)
    result = (ron.source[:first] + "0" + ron.source[last:]).encode()
    require(face_metadata(result)[1:3] == (guid, 0), "TTC face switch lost its GUID")
    return result


def reorder_fallback(data, order):
    ron = Ron(data)
    entities = list(ron.items(ron.root_fields()["entities"], "["))
    matches = []
    for entity in entities:
        fields = ron.fields(entity)
        if "name" in fields and json.loads(ron.raw(fields["name"])) == LABEL:
            matches.append(fields)
    require(len(matches) == 1, f"expected exactly one {LABEL}")
    text = ron.fields(ron.some(matches[0]["ui_text"]))
    slots = list(ron.items(text["fallback_fonts"], "["))
    require(len(slots) == 2, f"expected two fallback references on {LABEL}")

    def check_slot(slot, expected):
        fields = ron.fields(slot)
        hint = json.loads(ron.raw(fields["path"])).replace("\\", "/") if "path" in fields else ""
        if "guid" in fields and ron.raw(fields["guid"]) != "None":
            require(ron.guid(ron.some(fields["guid"])) == GUIDS[expected], f"unexpected {LABEL} fallback GUID")
        else:
            require(hint.casefold() == expected.as_posix().casefold(), f"unexpected {LABEL} fallback path")

    for slot, font in zip(slots, order):
        check_slot(slot, font)
    a, b = ron.bounds(slots[0])
    c, d = ron.bounds(slots[1])
    return (ron.source[:a] + ron.source[c:d] + ron.source[b:c] + ron.source[a:b] + ron.source[d:]).encode()


def tt_metrics(data, offset, width):
    require(len(data) < 16384 and data[offset:offset + 4] in (b"\x00\x01\x00\x00", b"true"), "expected a small TrueType fixture face")
    count, = struct.unpack_from(">H", data, offset + 4)
    require(offset + 12 + 16 * count <= len(data), "truncated TrueType directory")
    tables = {}
    for index in range(count):
        tag, _, start, length = struct.unpack_from(">4sIII", data, offset + 12 + 16 * index)
        require(tag not in tables and start + length <= len(data), "invalid TrueType table directory")
        tables[tag] = data[start:start + length]
    require(all(tables.get(tag) for tag in (b"cmap", b"glyf", b"loca", b"maxp", b"OS/2")), "missing TrueType fixture tables")
    head, hhea, hmtx = (tables[key] for key in (b"head", b"hhea", b"hmtx"))
    units, = struct.unpack_from(">H", head, 18)
    fs_type, = struct.unpack_from(">H", tables[b"OS/2"], 8)
    metrics, = struct.unpack_from(">H", hhea, 34)
    require(metrics > 1 and len(hmtx) >= metrics * 4, "missing TrueType advance metrics")
    advances = [advance for advance, _ in struct.iter_unpack(">Hh", hmtx[:metrics * 4])]
    require(units == 1000 and fs_type == 0 and advances[0] == width and set(advances) == {250, width},
            f"fixture requires a {width}-unit advance and 250-unit space")


def validate_project(source, original):
    for path in (Path("meproject.ron"), Path("ProjectSettings/FontSettings.ron"), SCENE, *GUIDS, *(meta_path(font) for font in GUIDS)):
        require(path.as_posix() in original["files"], f"missing fixture file: {path}")
    for font, guid in GUIDS.items():
        actual = face_metadata((source / meta_path(font)).read_bytes())[1:3]
        require(actual == (guid, int(font == COLLECTION)), f"unexpected fixture GUID or face: {font}")
    ttc = (source / COLLECTION).read_bytes()
    require(ttc.startswith(b"ttcf") and struct.unpack_from(">I", ttc, 8)[0] == 2, "expected a two-face TTC fixture")
    for offset, width in zip(struct.unpack_from(">II", ttc, 12), (500, 750)):
        tt_metrics(ttc, offset, width)
    tt_metrics((source / LATIN).read_bytes(), 0, 500)


def mutations(source, wide, output, command):
    require(source.is_dir() and (source / "meproject.ron").is_file(), f"missing FA fixture project: {source}")
    require(wide.is_file(), f"missing explicit wide font: {wide}")
    require(wide.stat().st_size < 16384, "wide font exceeds fixture size limit")
    width_bytes = wide.read_bytes()
    tt_metrics(width_bytes, 0, 750)
    wide_before = {"size": len(width_bytes), "sha256": sha256(width_bytes).hexdigest()}
    original = fingerprint(source)
    validate_project(source, original)
    output.mkdir(parents=True)
    stage = output / "stage"
    stage.mkdir()
    states = {}

    def record(name, parent, edits, remove=()):
        src, before = (source, original) if parent is None else states[parent]
        project = stage / name
        copy_project(src, project, before)
        require(fingerprint(project) == before, f"{name}: staging copy differs from its input")
        for path, content in edits.items():
            # Overwrite via a fresh sibling, so even an aliased file is never opened for writing.
            target = project / path
            temporary = target.with_name(target.name + ".fa-new")
            with temporary.open("xb") as stream:
                stream.write(content)
            temporary.replace(target)
        for path in remove:
            (project / path).unlink()
        after = fingerprint(project)
        changed = {rel for rel in before["files"].keys() | after["files"].keys() if before["files"].get(rel) != after["files"].get(rel)}
        require(changed == {path.as_posix() for path in (*edits, *remove)} and before["directories"] == after["directories"],
                f"{name}: unexpected file changes {sorted(changed)}")
        states[name] = project, after
        return {"project": f"stage/{name}", "input": parent or "source", "changed_files": sorted(changed), "before": before, "after": after}

    try:
        results = {"baseline": record("baseline", None, {})}
        baseline = stage / "baseline"
        collection_meta = meta_path(COLLECTION)
        latin_meta = meta_path(LATIN)
        scene = (baseline / SCENE).read_bytes()
        latin = {path: (baseline / path).read_bytes() for path in (LATIN, latin_meta)}
        results["fa02b-face0"] = record("fa02b-face0", "baseline",
                                      {collection_meta: change_face((baseline / collection_meta).read_bytes())})
        results["fa02b-face0"]["collection_face_index"] = face_metadata((states["fa02b-face0"][0] / collection_meta).read_bytes())[2]
        swapped = reorder_fallback(scene, (CJK, EXTRA))
        results["fa04b-extra-first"] = record("fa04b-extra-first", "baseline", {SCENE: swapped})
        results["fa04b-extra-first"]["local_fallback_order"] = [str(GUIDS[EXTRA]), str(GUIDS[CJK])]
        results["fa04c-restored"] = record("fa04c-restored", "fa04b-extra-first", {SCENE: reorder_fallback(swapped, (EXTRA, CJK))})
        results["fa04c-restored"]["local_fallback_order"] = [str(GUIDS[CJK]), str(GUIDS[EXTRA])]
        results["fa06-missing"] = record("fa06-missing", "baseline", {}, tuple(latin))
        results["fa06-restored"] = record("fa06-restored", "fa06-missing", latin)
        results["fa07-wide"] = record("fa07-wide", "baseline", {LATIN: width_bytes})
        wide_project = states["fa07-wide"][0]
        require((wide_project / latin_meta).read_bytes() == latin[latin_meta] and
                face_metadata(latin[latin_meta])[1] == GUIDS[LATIN], "wide replacement changed the Latin sidecar or GUID")
        for name in ("baseline", "fa04c-restored", "fa06-restored"):
            require(fingerprint(states[name][0]) == original, f"{name}: fingerprint does not match the source baseline")
        source_after = fingerprint(source)
        wide_after = file_fingerprint(wide)
        require(source_after == original and wide_after == wide_before, "input fingerprint changed during staging")
        summary = {"schema": 1, "status": "passed", "exit_code": 0, "command": command,
                   "source": {"project": str(source), "before": original, "after": source_after},
                   "wide_input": {"path": str(wide), "before": wide_before, "after": wide_after},
                   "latin_guid": str(GUIDS[LATIN]), "ttc_guid": str(GUIDS[COLLECTION]), "states": results}
        (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    except (OSError, ValueError, KeyError, struct.error) as error:
        # Only the directory this invocation created can be removed on failure.
        require(checked_path(stage) == stage and stage.parent == output and output.is_relative_to(EVIDENCE),
                "refusing to remove an unexpected stage path")
        shutil.rmtree(stage)
        (output / "summary.json").write_text(json.dumps({"schema": 1, "status": "failed", "exit_code": 1,
            "command": command, "error": str(error)}, indent=2) + "\n", encoding="utf-8")
        raise
    return output / "summary.json"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("--project", type=Path, default=ROOT / "assets/canvas-font-assets")
    parser.add_argument("--wide-font", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=EVIDENCE / f"mutation-{uuid4().hex[:12]}")
    args = parser.parse_args()
    try:
        source = checked_path(args.project)
        wide = checked_path(args.wide_font)
        output = checked_output(args.output, source, wide)
        receipt = mutations(source, wide, output, [sys.executable, *sys.argv])
    except (OSError, ValueError, KeyError, struct.error) as error:
        print(f"Canvas font staging failed: {error}", file=sys.stderr)
        return 1
    print(f"7 isolated states; receipt {receipt}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
