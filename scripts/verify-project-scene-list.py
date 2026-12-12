"""Run C1-C6 / PSL-01-10 against one fixed Windows Editor/CLI/Player candidate."""

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
from uuid import UUID, NAMESPACE_URL, uuid5

from PIL import Image


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "assets/project-scene-list"
EVIDENCE = ROOT / "tmp/docs-artifacts/testing-batches/project-scene-list"
SCENES = "assets/scenes"
OUTPOST, DRAFT, SANCTUM = (f"{SCENES}/{name}.mscene.ron" for name in ("Outpost", "DraftSandbox", "Sanctum"))
BROKEN = f"{SCENES}/BrokenCorrupt.ron.fixture"
POINTS = ((8, 8), (160, 90), (98, 90))
PIXELS = {
    "Outpost": ((15, 31, 61), (185, 237, 255), (255, 224, 132)),
    "Sanctum": ((66, 20, 36), (255, 182, 171), (255, 224, 132)),
}
BUTTONS = {"BtnIncrement": 60, "BtnFailMissing": 130, "BtnFailDisabled": 200, "BtnGoSanctum": 270, "BtnReturnOutpost": 160}
SPRITES = [f"assets/textures/{name}.png" for name in ("outpost_emblem", "sanctum_crest", "wayfinder_pin")]
PROBE = re.compile(r"PSL-PROBE ([^\r\n]+)")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
ROW = re.compile(r'\(guid: (\(\([\d, ]+\)\)), path: "([^"]+)", enabled: (true|false)\),')
GROUPS = {
    "C1": ("startup", "editor-fixture"),
    "C2": ("legacy-start", "legacy-flat", "reordered-start", "editor-PSL-02", "editor-PSL-03", "legacy-save-hash"),
    "C3": ("all-disabled-build", "duplicate-guid", "missing-build", "excluded-missing-build", "corrupt-build", "same-name-build", "player-ambiguity", "bundle"),
    "C4": ("player-failures", "player-corruption", "editor-PSL-07", "editor-corruption"),
    "C5": ("player-round-trip", "editor-PSL-08"),
    "C6": ("editor-PSL-09",),
    "PSL-01": ("editor-PSL-01",),
    "PSL-02": ("editor-PSL-02", "reordered-start"),
    "PSL-03": ("legacy-start", "legacy-flat", "editor-PSL-03", "legacy-save-hash"),
    "PSL-04": ("editor-PSL-04", "all-disabled-build", "all-disabled-start", "empty-start"),
    "PSL-05": ("editor-PSL-05", "relocated-start", "missing-build", "excluded-missing-build"),
    "PSL-06": ("editor-PSL-06", "corrupt-build", "same-name-build", "player-ambiguity", "bundle"),
    "PSL-07": ("editor-PSL-07", "player-failures"),
    "PSL-08": ("editor-PSL-08", "player-round-trip"),
    "PSL-09": ("editor-PSL-09",),
    "PSL-10": ("editor-PSL-10",),
}


class Blocked(Exception):
    pass


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read(path):
    return path.read_text(encoding="utf-8")


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def meta(path):
    return path.with_name(path.name + ".meta")


def guid_bytes(path):
    values = re.search(r"\bguid:\s*\(\(([\d, ]+)\)\)", read(meta(path)))
    require(values is not None, f"missing GUID in {meta(path)}")
    return bytes(int(part) for part in values[1].split(","))


def guid_ron(value):
    return "((" + ", ".join(map(str, value)) + "))"


def set_rows(project, transform):
    manifest = project / "meproject.ron"
    header, rows = read(manifest).split("    scenes: Some([", 1)
    old = ROW.findall(rows)
    require(len(old) == 3, f"{manifest}: expected three source rows")
    new = transform(old)
    payload = "".join(f'        (guid: {guid}, path: "{scene}", enabled: {enabled}),\n' for guid, scene, enabled in new)
    manifest.write_text(header + "    scenes: Some([\n" + payload + "    ]),\n)\n", encoding="utf-8")


def legacy_manifest(project):
    manifest = project / "meproject.ron"
    manifest.write_text(read(manifest).split("    scenes: Some([", 1)[0] + ")\n", encoding="utf-8")


def new_scene(project, scene, source):
    destination = project / scene
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(project / source, destination)
    guid = guid_ron(uuid5(NAMESPACE_URL, "mengine://scene-list-acceptance/" + scene).bytes)
    meta(destination).write_text(f"(\n    schema_version: 2,\n    guid: {guid},\n    importer: Scene,\n)\n", encoding="utf-8")
    return guid, scene, "true"


def with_failure_action(project, action):
    original = project / OUTPOST
    text = read(original)
    require(text.count('value: Str("missing")') == 1, "missing fallback action in Outpost")
    original.write_text(text.replace('value: Str("missing")', f'value: Str("{action}")'), encoding="utf-8")


def summary_pixels(path, scene):
    with Image.open(path) as source:
        require(source.size == (320, 180), f"{path.name}: expected 320x180, got {source.size}")
        image = source.convert("RGBA")
        actual = [image.getpixel(point) for point in POINTS]
    require(all(got[3] == 255 and all(abs(a - b) <= 3 for a, b in zip(got, want))
                for got, want in zip(actual, PIXELS[scene])), f"{path.name}: observed {actual}; expected {PIXELS[scene]} RGB")
    return actual


def ron_list(values):
    return "[" + ", ".join(values) + "]"


class Flow:
    def __init__(self, project):
        self.frames = []
        self.sprite_ids = [str(UUID(bytes=guid_bytes(project / path))) for path in SPRITES]

    def click(self, button):
        x = BUTTONS[button]
        self.frames.extend([f'(input: "[Press({x},140)]", checks: [])',
                            f'(input: "[Release({x},140)]", checks: [])',
                            '(checks: [])'])

    def check(self, name, scene="Outpost", n=0, clicks=(), rectangles=False):
        outpost = scene == "Outpost"
        pixels = ron_list(f"({x}, {y}, {rgb})" for (x, y), rgb in zip(POINTS, PIXELS[scene]))
        sprites = ron_list(f'("{guid}", "{path}", {str(active).lower()})'
                           for guid, path, active in zip(self.sprite_ids, SPRITES, (outpost, not outpost, True)))
        checks = [f'id: "{name}"', f"pixels: {pixels}", "pixel_tolerance: 3", f"sprite_bindings: {sprites}",
                  f"entity_count: Some({15 if outpost else 7})",
                  "clicks: " + ron_list(f'("{button}", {count})' for button, count in clicks)]
        if outpost:
            checks.append(f'texts: [("PortalClicks", "Clicks: {n}")]')
        if rectangles:
            matches = list(BUTTONS.items())[:4] if outpost else [("BtnReturnOutpost", 160)]
            width = 62 if outpost else 108
            checks.append("rects: " + ron_list(f'("{button}", ({x - width // 2}, 128, {width}, 24))' for button, x in matches))
        self.frames.append("(checks: [(" + ", ".join(checks) + ")])")

    def write(self, path):
        path.write_text("CanvasAcceptance(frames: [\n    " + ",\n    ".join(self.frames) + "\n])\n", encoding="utf-8")


class Run:
    def __init__(self, output, binaries, candidate):
        self.output = output
        self.binaries = binaries
        self.candidate = candidate
        self.cases = {}
        self.commands = []
        self.identities = {}

    def step(self, name, action, needs=()):
        try:
            missing = [case for case in needs if self.cases.get(case, {}).get("status") != "passed"]
            if missing:
                raise Blocked("prerequisite not passed: " + ", ".join(missing))
            status, detail = "passed", action()
        except Blocked as error:
            status, detail = "not_executed", str(error)
        except (OSError, ValueError, AssertionError, subprocess.SubprocessError) as error:
            status, detail = "failed", str(error)
        self.cases[name] = {"status": status, "detail": detail}
        print(f"{name} {status}" + (f" {detail}" if status != "passed" else ""), flush=True)

    def invoke(self, tag, role, *args):
        argv = [str(self.binaries[role]), *map(str, args)]
        log = self.output / f"{tag}.log"
        command = {"argv": argv, "log": log.name, "exit": None}
        self.commands.append(command)
        try:
            result = subprocess.run(argv, cwd=ROOT, check=False, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    timeout=180, env={**os.environ, "RUST_LOG": "warn,me_gpu::device=info,me_script::session=info"})
        except subprocess.TimeoutExpired as error:
            log.write_bytes(error.stdout or b"")
            raise ValueError(f"{tag} timed out at 180s")
        text = ANSI.sub("", result.stdout.decode("utf-8", "replace"))
        log.write_text(text, encoding="utf-8")
        command["exit"] = result.returncode
        return result.returncode, text

    def stamp(self):
        for role, binary in self.binaries.items():
            code, payload = self.invoke(f"identity-{role}", role, "--engine-info")
            field = re.search(r'\bbuild_id:\s*"([^"]+)"', payload)
            require(code == 0 and field and re.search(rf"\brole:\s*{role.title()}\b", payload), f"invalid --engine-info for {role}: {payload.strip()}")
            self.identities[role] = {"path": str(binary), "sha256": sha(binary), "build_id": field[1], "engine_info": payload.strip()}
        require(len({item["build_id"] for item in self.identities.values()}) == 1, f"candidate build IDs differ: {self.identities}")
        return {role: item["sha256"] for role, item in self.identities.items()}

    def sandbox(self, key):
        path = self.output / "sandboxes" / key
        shutil.copytree(FIXTURE, path)
        return path

    def startup(self, tag, project, scene, error=None):
        report_paths = {}
        exit_codes = {}
        for role in ("editor", "player"):
            report = self.output / f"{tag}-{role}.ron"
            frame = self.output / f"{tag}-{role}.png"
            extra = ["--nographics"] if role == "editor" else ["--width", 320, "--height", 180, "--headless-capture", frame]
            code, _ = self.invoke(f"{tag}-{role}", role, "--project", project, *extra, "--hub-result", report)
            report_paths[role] = report
            exit_codes[role] = code
        require(all(code == (3 if error else 0) for code in exit_codes.values()), f"{tag}: unexpected startup codes {exit_codes}")
        for role, report in report_paths.items():
            payload = read(report)
            require(self.identities[role]["build_id"] in payload, f"{role} Ready report build ID does not match fixed candidate")
            if error:
                require(re.search(r"\bstatus:\s*Failed", payload) and re.search(rf'\berror_code:\s*Some\("{error}"\)', payload), f"{tag}: unexpected {role} failure: {payload.strip()}")
            else:
                quoted = re.search(r'\bscene:\s*("(?:[^"\\]|\\.)*")', payload)
                resolved = json.loads(quoted[1]).replace("\\", "/") if quoted else None
                require(re.search(r"\bstatus:\s*Ready", payload) and resolved == scene,
                        f"{tag}: unexpected {role} Ready path: {payload.strip()}")
        detail = {"reports": [path.name for path in report_paths.values()], "exit": exit_codes, "scene": scene}
        if error:
            require(not frame.exists(), f"{tag}: failed Player startup wrote a frame")
            detail["error_code"] = error
        else:
            label = "Sanctum" if scene.endswith("Sanctum.mscene.ron") else "Outpost"
            detail["player_pixels"] = summary_pixels(frame, label)
        return detail

    def build(self, tag, project, error=None, exit_code=None, preset=False, warning=None):
        exports = self.output / "exports"
        exports.mkdir(exist_ok=True)
        bundle = exports / tag
        if preset:
            bundle.mkdir()
            (bundle / "previous.txt").write_text("published", encoding="utf-8")
        before = sorted(path.relative_to(exports).as_posix() for path in exports.rglob("*"))
        code, log = self.invoke(tag, "cli", "build", project, "--target", "windows", "--out", bundle)
        if error:
            after = sorted(path.relative_to(exports).as_posix() for path in exports.rglob("*"))
            require((code == exit_code if exit_code is not None else code != 0) and error in log,
                    f"{tag}: exit={code}, missing expected diagnostic {error}; see {tag}.log")
            require(before == after and (not preset or read(bundle / "previous.txt") == "published"),
                    f"{tag}: failure changed package output or left staging files")
            return {"exit": code, "diagnostic": error, "output_unchanged": True}
        require(code == 0 and (bundle / "build-manifest.ron").is_file(), f"{tag}: exit={code}, build manifest absent; see {tag}.log")
        if warning:
            require(warning in log, f"{tag}: build omitted {warning}")
        require(sha(bundle / self.binaries["player"].name) == self.identities["player"]["sha256"], f"{tag}: bundled Player differs from fixed candidate")
        return {"exit": code, "bundle": str(bundle), "warning": warning}

    def player(self, tag, project, flow):
        script = self.output / f"{tag}.ron"
        flow.write(script)
        capture, hub = self.output / f"{tag}.png", self.output / f"{tag}-hub.ron"
        code, log = self.invoke(tag, "player", "--project", project, "--width", 320, "--height", 180,
                                "--canvas-event-script", script, "--headless-capture", capture, "--hub-result", hub)
        require(code == 0 and re.search(r"\bstatus:\s*Ready", read(hub)), f"{tag}: exit={code}, see {tag}.log and {hub.name}")
        require(self.identities["player"]["build_id"] in read(hub), f"{tag}: reported Player identity differs")
        return log

    def report(self):
        matrix = {}
        for case, parts in GROUPS.items():
            states = [self.cases.get(part, {}).get("status", "not_executed") for part in parts]
            status = "failed" if "failed" in states else "passed" if all(state == "passed" for state in states) else "not_executed"
            matrix[case] = {"status": status, "checks": dict(zip(parts, states))}
        counts = Counter(item["status"] for item in matrix.values())
        (self.output / "receipt.json").write_text(json.dumps({"commit": self.candidate, "binaries": self.identities,
            "commands": self.commands, "cases": self.cases, "matrix": matrix, "counts": counts}, indent=2), encoding="utf-8")
        lines = [f"Candidate {self.candidate}", *(f"{role} {data['sha256']}" for role, data in self.identities.items()),
                 " ".join(f"{status}={counts[status]}" for status in ("passed", "failed", "not_executed")),
                 *(f"{case} {item['status']}" for case, item in matrix.items())]
        (self.output / "receipt.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print("\n".join(lines[-17:]), flush=True)
        return 0 if counts["passed"] == len(GROUPS) and self.cases["candidate-unchanged"]["status"] == "passed" else 1


def unchanged(run, tag, project, scene):
    manifest = project / "meproject.ron"
    before = sha(manifest)
    evidence = run.startup(tag, project, scene)
    after = sha(manifest)
    require(after == before, f"{tag}: startup rewrote {manifest}")
    return {**evidence, "manifest_sha256_before": before, "manifest_sha256_after": after}


def start_cases(run):
    project = run.sandbox("default")
    run.step("startup", lambda: unchanged(run, "startup", project, OUTPOST))
    old = run.sandbox("legacy")
    legacy_manifest(old)
    run.step("legacy-start", lambda: unchanged(run, "legacy-start", old, OUTPOST))
    run.step("legacy-save-hash", lambda: legacy_save_hash(run), ("editor-PSL-03",))
    flat = run.sandbox("legacy-flat")
    legacy_manifest(flat)
    for item in (flat / "assets").iterdir():
        shutil.copytree(item, flat / item.name, dirs_exist_ok=True)
        shutil.rmtree(item)
    (flat / "assets").rmdir()
    outpost = flat / "scenes" / Path(OUTPOST).name
    outpost.write_text(read(outpost).replace('"assets/textures/', '"textures/').replace('"assets/scripts/', '"scripts/'), encoding="utf-8")
    run.step("legacy-flat", lambda: unchanged(run, "legacy-flat", flat, "scenes/" + outpost.name))
    reordered = run.output / "editor" / "reordered"
    run.step("reordered-start", lambda: unchanged(run, "reordered-start", reordered, SANCTUM), ("editor-PSL-02",))
    relocated = run.sandbox("relocated")
    replacement = relocated / SCENES / "sub" / Path(OUTPOST).name
    replacement.parent.mkdir()
    (relocated / OUTPOST).rename(replacement)
    meta(relocated / OUTPOST).rename(meta(replacement))
    run.step("relocated-start", lambda: unchanged(run, "relocated-start", relocated, replacement.relative_to(relocated).as_posix()))


def legacy_save_hash(run):
    sandbox = run.output / "editor" / "legacy"
    before = sha(sandbox / "implicit-manifest.ron")
    after = sha(sandbox / "meproject.ron")
    require(before != after and re.search(r"\bschema_version:\s*1\b", read(sandbox / "meproject.ron")),
            "explicit save did not persist a new schema-1 manifest")
    return {"before": before, "after": after}


def mutate_cases(run):
    disabled = run.sandbox("all-disabled")
    set_rows(disabled, lambda rows: [(guid, path, "false") for guid, path, _ in rows])
    run.step("all-disabled-build", lambda: run.build("all-disabled-build", disabled, "NoEnabledStartupScene", 3))
    run.step("all-disabled-start", lambda: run.startup("all-disabled-start", disabled, None, "NoEnabledStartupScene"))
    empty = run.sandbox("empty")
    set_rows(empty, lambda _: [])
    run.step("empty-start", lambda: run.startup("empty-start", empty, None, "NoEnabledStartupScene"))
    dupe = run.sandbox("duplicate-guid")
    set_rows(dupe, lambda rows: [*rows, rows[0]])
    run.step("duplicate-guid", lambda: run.build("duplicate-guid", dupe, "DuplicateSceneGuid"))
    missing = run.sandbox("missing")
    (missing / SANCTUM).unlink()
    meta(missing / SANCTUM).unlink()
    run.step("missing-build", lambda: run.build("missing-build", missing, "SceneFileMissing"))
    set_rows(missing, lambda rows: [(guid, path, "false" if path == SANCTUM else enabled) for guid, path, enabled in rows])
    run.step("excluded-missing-build", lambda: run.build("excluded-missing-build", missing, warning="SceneFileMissing"))
    corrupt = run.sandbox("corrupt")
    shutil.copyfile(corrupt / BROKEN, corrupt / SANCTUM)
    run.step("corrupt-build", lambda: run.build("corrupt-build", corrupt, "SceneCorruptOrUnsupported", preset=True))
    same = run.sandbox("same-name")
    with_failure_action(same, "ambiguous")
    bosses = [new_scene(same, f"{SCENES}/{region}/Boss.mscene.ron", DRAFT) for region in ("w1", "w2")]
    set_rows(same, lambda rows: [*rows, *bosses])
    run.step("same-name-build", lambda: run.build("same-name-build", same, warning="DuplicateSceneShortName"))
    run.step("player-ambiguity", lambda: special_failure(run, "ambiguity", Path(run.cases["same-name-build"]["detail"]["bundle"]), "Boss AmbiguousSceneName"), ("same-name-build",))
    run.step("bundle", lambda: check_bundle(run, run.sandbox("bundle-source")))


def check_bundle(run, project):
    result = run.build("bundle", project)
    bundle = Path(result["bundle"])
    payload = read(bundle / "build-manifest.ron")
    require("scenes:" in payload, "bundle omitted scene catalog")
    rows = payload.split("scenes:", 1)[1]
    indexes = re.findall(r"\bbuild_index:\s*(\d+)", rows)
    names = re.findall(r'\bshort_name:\s*"([^"]+)"', rows)
    require(indexes == ["0", "1"] and names == ["Outpost", "Sanctum"], f"unexpected bundle indexes {indexes} and order {names}")
    require(not list(bundle.rglob("DraftSandbox.mscene*")), "disabled DraftSandbox exists in Windows bundle")
    return {**result, "build_indexes": dict(zip(names, map(int, indexes))), "draft_files": 0}


def scene_markers(log):
    return [m[1].strip() for m in PROBE.finditer(log)]


def slots(log, check):
    rows = re.findall(rf"^Canvas binding {re.escape(check)} (\S+) (Some\(\d+\)|None)$", log, re.MULTILINE)
    require(len(rows) == 3 and set(dict(rows)) == set(SPRITES), f"{check}: incomplete binding evidence {rows}")
    return dict(rows)


def until_checkpoint(log, checkpoint):
    marker = f"Canvas checkpoint {checkpoint} PASS"
    require(marker in log, f"missing {checkpoint}")
    return scene_markers(log.split(marker, 1)[0])


def special_failure(run, tag, project, error):
    flow = Flow(FIXTURE)
    flow.click("BtnIncrement")
    flow.click("BtnFailMissing")
    flow.click("BtnIncrement")
    flow.check("after-special-failure", n=2, clicks=[("BtnIncrement", 2), ("BtnFailMissing", 1)])
    log = run.player(f"player-{tag}", project, flow)
    markers = until_checkpoint(log, "after-special-failure")
    require(markers.count(f"rejected {error} Outpost") == 1 and markers.count("velocity 0.750 0.000") == 1 and "destroy Outpost" not in markers,
            f"{tag}: unexpected pre-return lifecycle and physics markers {markers}")
    return {"rejected": error, "clicks": [1, 2], "destroy": 0, "velocity": [0.75, 0.0]}


def player_failures(run, project):
    flow = Flow(FIXTURE)
    flow.check("before", rectangles=True)
    flow.click("BtnIncrement")
    flow.check("one", n=1, clicks=[("BtnIncrement", 1)])
    for i, button in enumerate(("BtnFailMissing", "BtnFailDisabled"), 1):
        flow.click(button)
        flow.check(f"rejected-{i}", n=1, clicks=[("BtnIncrement", 1), (button, 1)])
    flow.click("BtnIncrement")
    flow.check("after-failures", n=2, clicks=[("BtnIncrement", 2)])
    log = run.player("player-failures", project, flow)
    markers = until_checkpoint(log, "after-failures")
    require(any(marker.startswith("active Outpost 0 ") for marker in markers), f"runtime did not report Outpost at index 0: {markers}")
    expected = ["clicks 0", "clicks 1", "rejected NonExistentVault SceneNotFound Outpost", "velocity 0.750 0.000",
                "rejected DraftSandbox SceneDisabled Outpost", "velocity 0.750 0.000", "clicks 2"]
    require([marker for marker in markers if not marker.startswith("active ")] == expected, f"unexpected lifecycle or physics markers {markers}")
    before = slots(log, "before")
    for check in ("rejected-1", "rejected-2", "after-failures"):
        require(slots(log, check) == before, f"{check}: Sprite bindings changed on failure")
    return {"markers": markers, "bindings": before}


def player_round_trip(run, project):
    flow = Flow(FIXTURE)
    flow.check("outpost-0", rectangles=True)
    flow.click("BtnIncrement")
    flow.check("after-increment", n=1, clicks=[("BtnIncrement", 1)])
    for n in range(1, 4):
        flow.click("BtnGoSanctum")
        flow.check(f"sanctum-{n}", "Sanctum", rectangles=True)
        flow.click("BtnReturnOutpost")
        flow.check(f"outpost-{n}", rectangles=True)
    log = run.player("player-round-trip", project, flow)
    bindings = {f"{name}-{n}": slots(log, f"{name}-{n}") for n in range(4)
                for name in (("outpost", "sanctum") if n else ("outpost",))}
    require(len({items[SPRITES[2]] for items in bindings.values()}) == 1, f"shared Sprite slot changed: {bindings}")
    for n in range(1, 4):
        for stage in (f"sanctum-{n}", f"outpost-{n}"):
            markers = until_checkpoint(log, stage)
            active = [marker.split(" ", 3)[1:3] for marker in markers if marker.startswith("active ")]
            expected = ["Sanctum", "1"] if stage.startswith("sanctum") else ["Outpost", "0"]
            require(active and active[-1] == expected, f"{stage}: wrong active scene or index: {active}")
            require(markers.count("destroy Outpost") == n and markers.count("destroy Sanctum") == n - stage.startswith("sanctum"),
                    f"{stage}: wrong number of onDestroy calls: {markers}")
    return {"cycles": 3, "bindings": bindings, "entities": {"Outpost": 15, "Sanctum": 7}}


def corrupt_player(run):
    project = run.sandbox("player-corrupt")
    with_failure_action(project, "corrupt")
    scene = new_scene(project, f"{SCENES}/BrokenCorrupt.mscene.ron", DRAFT)
    set_rows(project, lambda rows: [*rows, scene])
    result = run.build("player-corrupt-bundle", project)
    payload = Path(result["bundle"])
    paths = list((payload / SCENES).glob("BrokenCorrupt.mscene*"))
    candidates = [path for path in paths if path.suffix in (".ron", ".bin")]
    require(candidates, "no packaged scene payload to corrupt")
    for path in candidates:
        shutil.copyfile(project / BROKEN, path)
    return special_failure(run, "corruption", payload, "BrokenCorrupt SceneCorruptOrUnsupported")


def editor(run):
    output = run.output / "editor"
    code, _ = run.invoke("editor", "editor", "--nographics", "--verify-project-scene-list-ui", output)
    report = output / "editor.json"
    require(report.is_file(), f"Editor exit={code}; no editor.json")
    for case in json.loads(read(report))["cases"]:
        run.cases[f"editor-{case['id']}"] = {"status": case["status"], "detail": case["detail"]}
    return {"exit": code, "report": str(report)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path, help="one directory containing me-editor, me-cli and me-player")
    parser.add_argument("--candidate", required=True, help="Git commit used to compile all three binaries")
    parser.add_argument("--out", required=True, type=Path, help="fresh child of tmp/docs-artifacts/testing-batches/project-scene-list/")
    args = parser.parse_args()
    require(os.name == "nt", "Windows packaging verification requires Windows")
    output = args.out.resolve()
    evidence = EVIDENCE.resolve()
    require(evidence in output.parents and not output.exists(), "output must be a fresh descendant of the scene-list evidence directory")
    git = lambda *options: subprocess.check_output(["git", *options], cwd=ROOT, text=True).strip()
    candidate = git("rev-parse", "--verify", f"{args.candidate}^{{commit}}")
    require(git("rev-parse", "HEAD") == candidate and not git("status", "--short", "--untracked-files=no"), "candidate must match a clean tracked tree")
    output.mkdir(parents=True)
    binaries = {role: args.bin_dir.resolve() / f"me-{role}.exe" for role in ("editor", "cli", "player")}
    run = Run(output, binaries, candidate)
    run.step("candidate", run.stamp)
    if run.cases["candidate"]["status"] == "passed":
        run.step("editor", lambda: editor(run))
        run.step("startup-suite", lambda: start_cases(run))
        run.step("mutation-suite", lambda: mutate_cases(run))
        # Unpacked Player retains the authored disabled entry. Packaged Player exercises the published catalog.
        run.step("player-failures", lambda: player_failures(run, run.sandbox("runtime-failures")))
        run.step("player-round-trip", lambda: player_round_trip(run, Path(run.cases["bundle"]["detail"]["bundle"])), ("bundle",))
        run.step("player-corruption", lambda: corrupt_player(run))
    def verify_candidate():
        require(git("rev-parse", "HEAD") == candidate and not git("status", "--short", "--untracked-files=no"), "candidate tree changed during run")
        require(all(sha(binaries[role]) == data["sha256"] for role, data in run.identities.items()), "candidate binary changed during run")
        return candidate
    run.step("candidate-unchanged", verify_candidate, ("candidate",))
    return run.report()


if __name__ == "__main__":
    raise SystemExit(main())
