"""Collect and compare Sorting Group Editor/Player receipts from one fixed candidate."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
from uuid import uuid4

from PIL import Image, ImageChops


PACK = Path("assets/sprite-sorting-group")
EVIDENCE = Path("tmp/docs-artifacts/testing-batches/sprite-sorting-group")
SIZES = ((1280, 720), (1024, 768))
GUID_PREFIX = (83, 71, 50, 68, 174, 91, 74, 129, 150, 42, 199, 18, 88, 204, 0)
SCENES = ("S1_CrossLayer", "S2_NestedLocal", "S2_NestedRootEscape", "S3_InterleaveSprites",
          "S3_WorldStreamTilemap", "S4_DisabledGroup", "S5_ReparentTieBreak", "S6_PlayStop")
REGRESSIONS = {
    "reg-atlas-main": "assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron",
    "reg-atlas-pages": "assets/sprite-atlas-pixel-perfect/scenes/AtlasPages.mscene.ron",
    "reg-tilemap": "assets/tilemap-grid/scenes/Main.mscene.ron",
    "reg-canvas": "assets/canvas-2d-mvp/scenes/Main.mscene.ron",
    "reg-platformer": "assets/canvas-platformer-sample/scenes/Main.mscene.ron",
    "reg-v18": str(PACK / "legacy/OriginalWriterV18.mscene.ron"),
}
def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def scene(name):
    return PACK / "scenes" / f"{name}.mscene.ron"


def guid_tuple(text):
    return tuple(int(value) for value in re.findall(r"\d+", text))


def meta_guid(path):
    sidecar = path.with_name(path.name + ".meta").read_text(encoding="utf-8")
    require("schema_version: 2" in sidecar, f"{path} requires schema_version 2 metadata")
    return guid_tuple(re.search(r"guid:\s*\(\(([^)]+)", sidecar).group(1))


def fixture_check(root):
    expected = {
        "Textures/Atlas/AtlasSprites.png": 1, "Textures/Standalone/StandaloneBadge.png": 2,
        "GroupAtlas.spriteatlas.ron": 3, "Tiles/FloorSlate.tile.ron": 4, "Scripts/SortingGroupPlayRepro.js": 5,
        **{f"scenes/{name}.mscene.ron": index for index, name in enumerate(SCENES, 11)},
        "scenes/WT06_Lighting.mscene.ron": 21, "scenes/WT06_UnknownLayer.mscene.ron": 22,
        "scenes/WT05_Sliced.mscene.ron": 23, "scenes/WT07_ThreeLevels.mscene.ron": 24,
        "scenes/WT05_Kinds.mscene.ron": 26,
        "legacy/OriginalWriterV18.mscene.bin": 31, "legacy/OriginalWriterV18.mscene.ron": 32,
    }
    pack = root / PACK
    for relative, index in expected.items():
        path = pack / relative
        require(path.is_file() and meta_guid(path) == (*GUID_PREFIX, index), f"{relative} missing or GUID changed")
    atlas_meta = (pack / "Textures/Atlas/AtlasSprites.png.meta").read_text(encoding="utf-8")
    require(all(field in atlas_meta for field in ("Nearest", "16.0", "srgb: true", "mode: Multiple",
                                                   "border: Some((4.0, 4.0, 4.0, 4.0))")), "atlas import settings changed")
    slices = ((0, 0, 32, 32, (255, 0, 0, 255)), (32, 0, 64, 32, (0, 255, 0, 255)),
              (64, 0, 96, 32, (0, 0, 255, 255)), (96, 0, 128, 32, (255, 255, 0, 255)),
              (0, 32, 32, 64, (255, 255, 255, 255)), (32, 32, 48, 48, (255, 255, 255, 255)))
    with Image.open(pack / "Textures/Atlas/AtlasSprites.png") as atlas:
        require(atlas.mode == "RGBA" and atlas.size == (128, 64), "atlas image format")
        for x0, y0, x1, y1, tint in slices:
            require(atlas.crop((x0, y0, x1, y1)).getcolors() == [((x1 - x0) * (y1 - y0), tint)], "atlas swatch changed")
    with Image.open(pack / "Textures/Standalone/StandaloneBadge.png") as standalone:
        require(standalone.mode == "RGBA" and standalone.size == (32, 32)
                and standalone.getcolors() == [(1024, (0, 255, 255, 255))], "standalone swatch changed")
    for name in SCENES:
        text = (root / scene(name)).read_text(encoding="utf-8")
        require(all(value in text for value in ("schema_version: 20", "projection: Orthographic", "orthographic_size: 3.0",
                                                 "clear_color: (0.0, 0.0, 0.0, 1.0)", "(0.0, 0.0, 10.0)")), f"{name} camera changed")
    require((pack / "legacy/OriginalWriterV18.mscene.bin").read_bytes().startswith(b"MSCENE18"), "v18 signature changed")
    print(f"Fixture PASS {len(expected)} GUID/sidecar pairs, 7 pure-color source regions, 8 cameras", flush=True)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def compare(left, right, size):
    with Image.open(left) as a, Image.open(right) as b:
        require(a.size == b.size == size, f"{left.name}/{right.name} size {a.size}/{b.size} expected {size}")
        delta = ImageChops.difference(a.convert("RGBA"), b.convert("RGBA"))
        maximum = max(upper for _, upper in delta.getextrema())
        require(maximum == 0, f"{left.name}/{right.name} max_abs_diff={maximum}")
    return maximum


def verify_samples(path, samples):
    with Image.open(path) as source:
        image = source.convert("RGBA")
        for sample in samples:
            point = tuple(sample["point"])
            actual = image.getpixel(point)
            require(actual == tuple(sample["expected"]), f"{path.name} at {point}: {actual}, expected {sample['expected']}")


def extract_frame_debug(path):
    """Read the fixed Player RON report fields used for quad-source parity."""
    report = path.read_text(encoding="utf-8")
    slots = int(re.search(r"\bbindless_slots_per_page:\s*(\d+)", report).group(1))
    chunks = re.split(r"(?m)^\s*\(\s*\n\s+event_id:", report)[1:]
    batches = []
    for chunk in chunks:
        quad = re.search(r'QuadBatch\(\s*space:\s*"World",\s*texture_page:\s*(\d+),\s*instance_count:\s*(\d+)', chunk)
        if quad is None:
            continue
        leaves = []
        for span in re.finditer(r'\binstances:\s*\((\d+),\s*(\d+)\),\s*kind:\s*"([^"]+)",\s*entity_bits:\s*(\d+),'
                                r'\s*sprite_guid:\s*(None|Some\(\(\(([^)]+)\)\)\)),\s*sprite_slice_id:\s*(\d+)', chunk):
            start, end, kind, entity, _, guid, slice_id = span.groups()
            leaves.append((int(entity), kind, guid_tuple(guid) if guid else None, int(slice_id), int(end) - int(start)))
        page, count = map(int, quad.groups())
        require(sum(leaf[-1] for leaf in leaves) == count, f"missing Player sources in {path}")
        batches.append({"page": page, "instances": count, "leaves": leaves})
    return slots, batches


def canonical_leaves(events):
    # Entity handles are local to the process. Compare leaf identity partitions, kinds, GUIDs and spans.
    identities = {}
    return [[(identities.setdefault(entity, len(identities)), kind, guid, slice_id, count)
             for entity, kind, guid, slice_id, count in event["leaves"]] for event in events]


def editor_batches(report):
    return [{"page": event["page"], "instances": event["instances"], "leaves": [
        (leaf["entity_bits"], leaf["kind"], tuple(leaf["sprite_guid"]) if leaf["sprite_guid"] is not None else None,
         leaf["sprite_slice_id"], leaf["instances"][1] - leaf["instances"][0]) for leaf in event["leaves"]]}
        for event in report["events"]]


class Run:
    def __init__(self, root, output, binaries):
        self.root, self.output, self.binaries = root, output, binaries
        self.commands, self.rows = [], []

    def add(self, case, status, detail):
        self.rows.append({"id": case, "status": status, "detail": detail})
        print(f"{case} {status} {detail}", flush=True)

    def check(self, case, run):
        try:
            self.add(case, "PASS", run())
        except (OSError, ValueError, AssertionError, IndexError, KeyError, AttributeError, subprocess.SubprocessError) as error:
            self.add(case, "FAIL", str(error))

    def command(self, case, tag, binary, *args):
        log = self.output / f"{tag}.log"
        argv = [str(binary), *map(str, args)]
        receipt = {"case": case, "argv": argv, "cwd": str(self.root), "log": log.name, "exit_code": None}
        self.commands.append(receipt)
        with log.open("wb") as stream:
            proc = subprocess.run(argv, cwd=self.root, stdout=stream, stderr=subprocess.STDOUT, check=False, timeout=300)
        receipt["exit_code"] = proc.returncode
        return proc.returncode, log.read_text(encoding="utf-8", errors="replace")

    def editor(self, folder, fallback=False):
        sub = ("--sorting-group-missing-page",) if fallback else ()
        code, _ = self.command("WT-06C" if fallback else "WT-01–WT-07", folder, self.binaries["editor"],
                               "--nographics", "--verify-sprite-sorting-group", self.output / folder, *sub)
        path = self.output / folder / "summary.json"
        require(path.is_file(), f"Editor exit={code}; see {folder}.log")
        report = json.loads(path.read_text(encoding="utf-8"))
        for check in report["checks"]:
            self.add(check["id"], check["status"], check["detail"])
        require((code != 0) == any(check["status"] == "FAIL" for check in report["checks"]), "Editor exit status disagrees with its summary")
        return report["adapter"], report["build_id"]

    def cook(self, tag, project):
        code, _ = self.command("cook", f"cook-{tag}", self.binaries["cli"], "cook", project, "--clean")
        require(code == 0, f"cook {tag} exit={code}; see cook-{tag}.log")
        return "project cooked"

    def capture(self, case, tag, project, relative, size, *, frames=0, binary=None, debug=False, click=None):
        w, h = size
        png = self.output / f"{tag}-{w}x{h}.png"
        directory = png.with_suffix("")
        flags = ("--frame-debug-capture", directory, "--no-gpu-timestamps") if debug else ()
        if click is not None:
            flags += ("--simulate-click", ",".join(map(str, click)))
        code, log = self.command(case, directory.name, binary or self.binaries["player"], "--project", project, "--scene", relative,
                                 "--width", w, "--height", h, "--frames", frames, "--headless-capture", png, *flags)
        require(code == 0 and png.is_file(), f"Player exit={code}; see {directory.name}.log")
        return png, log, directory / "report.ron"

    def pair(self, case, label, relative, *, folder="editor", project_folder="project", frames=0, debug=False,
             expected=None, pages=None, baseline=None, player_tag=None):
        source = self.output / folder
        project = (self.output / "editor") / project_folder if folder == "editor" else source / project_folder
        for size in SIZES:
            w, h = size
            stem = source / f"{label}-{w}x{h}"
            data = json.loads(stem.with_suffix(".json").read_text(encoding="utf-8"))
            click = data.get("click")
            png, log, report = self.capture(case, f"player-{folder}-{player_tag or label}", project, relative, size, frames=frames, debug=debug, click=click)
            verify_samples(png, data["samples"])
            if debug:
                expected_adapter = self.adapter
                report_text = report.read_text(encoding="utf-8")
                require(f'backend: "{expected_adapter["backend"]}"' in report_text and
                        f'adapter_name: {json.dumps(expected_adapter["name"], ensure_ascii=False)}' in report_text, "Editor and Player used different adapters")
                slots, player = extract_frame_debug(report)
                require(slots == 128, f"Player resolved {slots} bindless slots")
                want = expected or (data["draws"]["world_quads"], data["draws"]["world_batches"])
                require((sum(b["instances"] for b in player), len(player)) == want, f"{label} Player world draws differ from {want}")
                if pages:
                    require([x["page"] for x in player] == pages, f"{label} Player page order differs from {pages}")
                editor_report = stem.with_name(stem.name + "-debug").with_suffix(".json")
                editor = editor_batches(json.loads(editor_report.read_text(encoding="utf-8")))
                require(canonical_leaves(editor) == canonical_leaves(player), f"{label} Editor/Player Frame Debugger leaves differ")
                if label == SCENES[4]:
                    fields = re.search(r"Tilemap submission: .*?uploaded=(\d+) quads=(\d+) batches=(\d+) world_quads=(\d+) world_batches=(\d+)", log)
                    require(fields and tuple(map(int, fields.groups())) == (0, 4, 1, 6, 3), "S3B Player repeat capture uploaded chunks or changed submission counts")
            if label == SCENES[3]:
                missing_group_page = "53473244-ae5b-4a81-962a-c71258cc0003" in log and "page 0 missing" in log
                require(missing_group_page == (folder == "fallback"), f"{label} Player page route disagrees with {folder}")
            compare(stem.with_suffix(".png"), png, size)
            if baseline is not None:
                previous, _, _ = self.capture(case, f"baseline-{player_tag or label}", project, relative, size, binary=baseline, click=click)
                compare(previous, png, size)
        source_note = ", prior Player matched" if baseline else ""
        return f"2/2 RGBA and samples max_abs_diff=0{source_note}"


def verify(run, baseline):
    run.adapter = None
    try:
        run.adapter, build_id = run.editor("editor")
        run.add("Editor-build", "PASS", str(build_id))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        run.add("Editor-build", "FAIL", str(error))
    fallback = None
    try:
        fallback = run.editor("fallback", fallback=True)
        require(fallback[0] == run.adapter, "missing-page Editor used a different adapter")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        run.add("WT-06C-missing-page-setup", "FAIL", str(error))

    hierarchy = run.root / "crates/me-editor/src/headless_sorting_group.rs"
    if hierarchy.is_file() and "--verify-sprite-sorting-group-hierarchy" in hierarchy.read_text(encoding="utf-8"):
        def hierarchy_receipt():
            code, log = run.command("WT-07-hierarchy", "editor-hierarchy", run.binaries["editor"],
                                    "--nographics", "--verify-sprite-sorting-group-hierarchy")
            require(code == 0 and "SortingGroupHierarchy PASS" in log, f"Hierarchy verifier exit={code}; see editor-hierarchy.log")
            return "production Hierarchy controls and 160px structural assertions"
        run.check("WT-07-hierarchy", hierarchy_receipt)
    else:
        run.add("WT-07-hierarchy", "NOT_RUN", "supplemental Hierarchy runner is absent from the candidate checkout")

    run.check("Cook-main", lambda: run.cook("main", run.output / "editor/project"))
    saved = run.output / "editor/saved-project"
    if saved.is_dir():
        run.check("Cook-saved", lambda: run.cook("saved", saved))

    matrix = (
        ("WT-01-Player", SCENES[0], SCENES[0], (4, 1), [0], 0),
        ("WT-02-Player-local", SCENES[1], SCENES[1], (5, 1), [0], 0),
        ("WT-02-Player-escape", "S2-live-escape", SCENES[2], (5, 1), [0], 0),
        ("WT-03-Player-initial", SCENES[6], SCENES[6], (5, 1), [0], 0),
        ("WT-04-Player", "S4-live", SCENES[5], (4, 1), [0], 0),
        ("WT-05-Player-reopened", "S5-reopened", SCENES[6], (5, 1), [0], 0),
        ("WT-05-Player-kinds", "WT05_Kinds", "WT05_Kinds", None, None, 1),
        ("WT-06-Player-atlas", SCENES[3], SCENES[3], (5, 1), [0], 0),
        ("WT-06-Player-stream", SCENES[4], SCENES[4], (6, 3), None, 0),
        ("WT-06-Player-cross-page", "WT06_CrossPage", "WT06_CrossPage", (3, 3), [0, 1, 0], 0),
        ("WT-06-Player-f0", "S6-f0", SCENES[7], (4, 1), [0], 0),
        ("WT-06-Player-f1", "S6-f1", SCENES[7], (4, 1), [0], 1),
    )
    for case, label, name, counts, pages, frames in matrix:
        if run.adapter is None or not (run.output / f"editor/{label}-1280x720.json").is_file():
            run.add(case, "NOT_RUN", f"missing Editor checkpoint {label} or adapter")
            continue
        run.check(case, lambda: run.pair(case, label, scene(name), frames=frames, expected=counts, pages=pages, debug=True,
                                         project_folder="saved-project" if label == "S5-reopened" else "project"))

    label = SCENES[3]
    if fallback and (run.output / f"fallback/{label}-1280x720.json").is_file():
        run.check("WT-06-Player-missing-page", lambda: run.pair("WT-06-Player-missing-page", label, scene(label),
                                                                folder="fallback", expected=(5, 1), pages=[0], debug=True))

        def missing_page_parity():
            for w, h in SIZES:
                name = f"{label}-{w}x{h}"
                compare(run.output / f"editor/{name}.png", run.output / f"fallback/{name}.png", (w, h))
                compare(run.output / f"player-editor-{name}.png", run.output / f"player-fallback-{name}.png", (w, h))
                hit = json.loads((run.output / f"editor/{name}-debug.json").read_text(encoding="utf-8"))
                miss = json.loads((run.output / f"fallback/{name}-debug.json").read_text(encoding="utf-8"))
                require(hit["named_leaves"] == miss["named_leaves"] and canonical_leaves(editor_batches(hit)) == canonical_leaves(editor_batches(miss)), "fallback changed Editor leaf identity")
            return "2/2 pixels and leaf spans match baked page"
        run.check("WT-06-page-removal-parity", missing_page_parity)
    else:
        run.add("WT-06-page-removal-parity", "NOT_RUN", "missing fallback Editor checkpoint")

    for label, relative in REGRESSIONS.items():
        case = f"WT-07-Player-{label}"
        if not (run.output / "editor/project" / relative).is_file():
            run.add(case, "NOT_RUN", "regression asset unavailable")
            continue
        run.check(case, lambda: run.pair(case, label, relative, baseline=baseline))
    if (run.output / "editor/reg-canvas-click-1280x720.json").is_file():
        run.check("WT-07-Player-canvas-click", lambda: run.pair("WT-07-Player-canvas-click", "reg-canvas-click",
                  REGRESSIONS["reg-canvas"], baseline=baseline))
    else:
        run.add("WT-07-Player-canvas-click", "NOT_RUN", "missing Editor Canvas input checkpoint")
    if (run.output / "editor/reg-v18-1280x720.json").is_file():
        run.check("WT-07-Player-v18-binary", lambda: run.pair("WT-07-Player-v18-binary", "reg-v18",
                  PACK / "legacy/OriginalWriterV18.mscene.bin", baseline=baseline, player_tag="reg-v18-bin"))
    else:
        run.add("WT-07-Player-v18-binary", "NOT_RUN", "missing Editor MSCENE18 RON checkpoint")
    if baseline is None:
        run.add("WT-07-prior-baseline", "NOT_RUN", "supply --baseline-player from the pre-integration candidate")
    archives = run.output / "editor/WT07-archives.json"
    if archives.is_file():
        archive = json.loads(archives.read_text(encoding="utf-8"))
        missing_bin, missing_ron = archive["missing_bin"], archive["missing_ron"]
        run.add("WT-07-archive-matrix", "NOT_RUN" if missing_bin or missing_ron else "PASS",
                f"{len(archive['files'])} decoded samples; missing binary versions {missing_bin}, RON versions {missing_ron}")
    else:
        run.add("WT-07-archive-matrix", "NOT_RUN", "missing Editor archive coverage receipt")


def summarize(rows):
    walks = {}
    for number in range(1, 8):
        name = f"WT-{number:02}"
        grouped = [row for row in rows if row["id"].startswith(name)]
        states = {row["status"] for row in grouped}
        walks[name] = "FAIL" if "FAIL" in states else "NOT_RUN" if not states or "NOT_RUN" in states else "PASS"
    return walks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--binary-dir", type=Path, help="Fixed candidate me-editor, me-cli and me-player directory")
    parser.add_argument("--baseline-player", type=Path, help="Pre-integration me-player for S7 full-image comparison")
    parser.add_argument("--fixture-only", action="store_true")
    args = parser.parse_args()
    root = args.repo.resolve()
    fixture_check(root)
    if args.fixture_only:
        return 0
    require(args.binary_dir is not None, "--binary-dir is required")
    binaries = {}
    for role in ("editor", "cli", "player"):
        base = args.binary_dir.resolve() / f"me-{role}"
        binaries[role] = next((path for path in (base.with_suffix(".exe"), base) if path.is_file()), base)
        require(binaries[role].is_file(), f"missing fixed candidate executable {base}")
    baseline = args.baseline_player.resolve() if args.baseline_player else None
    if baseline:
        require(baseline.is_file() and sha256(baseline) != sha256(binaries["player"]), "baseline Player must be a distinct executable")
    evidence = (root / EVIDENCE).resolve()
    require(evidence == root / EVIDENCE, "evidence path resolves outside the repository")
    output = evidence / f"run-{uuid4().hex[:12]}"
    output.mkdir(parents=True)
    run = Run(root, output, binaries)
    try:
        verify(run, baseline)
    finally:
        walks = summarize(run.rows)
        candidate = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, capture_output=True, text=True, check=True).stdout.strip()
        receipt = {"checkout_commit": candidate, "binaries": {key: {"path": str(path), "sha256": sha256(path)}
                   for key, path in binaries.items()}, "baseline_player": {"path": str(baseline), "sha256": sha256(baseline)} if baseline else None,
                   "adapter": run.adapter, "walkthroughs": walks, "checks": run.rows, "commands": run.commands}
        (output / "summary.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        print(f"Sorting Group {walks} → {(output / 'summary.json').relative_to(root)}", flush=True)
    return 1 if any(row["status"] == "FAIL" for row in run.rows) else 2 if "NOT_RUN" in walks.values() else 0


if __name__ == "__main__":
    raise SystemExit(main())
