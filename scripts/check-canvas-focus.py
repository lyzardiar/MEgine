"""Replay both Canvas focus fixtures and compare every step with checked-in truth."""

import argparse
import json
import re
import subprocess
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
ASSETS = Path("assets/canvas-focus-navigation")
QUOTED = r'"(?:\\.|[^"\\])*"'
STEP = re.compile(
    rf'Canvas step: index=(\d+) entity=(None|{QUOTED}) mode=(\w+) size=(\d+)x(\d+) '
    r'bounds=.* clicks=(\d+) value_changes=(\d+) submits=(\d+) missing_diagnostics=(\d+)'
)


def read_truth(path):
    source = path.read_text(encoding="utf-8")
    rows = re.findall(
        rf'\(step: "(\w+)", focused_entity: (None|Some\({QUOTED}\)), mode: (\w+),\s*'
        r'echoes: (\{[^}]*\}),\s*counts: \(clicks: (\d+), value_changes: (\d+), '
        r'submits: (\d+), missing_diagnostics: (\d+)\)\)', source,
    )
    expected = [
        (label, None if entity == "None" else json.loads(entity[5:-1]), mode, json.loads(echoes), tuple(map(int, counts)))
        for label, entity, mode, echoes, *counts in rows
    ]
    checks = {}
    for label, line in re.findall(r'^\s*"(\w+)": \[(.*)\],$', source, re.M):
        checks[label] = re.findall(rf'(\w+)\(({QUOTED}|true|false)(?:, (.*?))?\)(?=, \w+\(|$)', line)
        assert len(checks[label]) == len(re.findall(r'(?:^|, )\w+\(', line)) - line.count('Some('), (label, line)
    return expected, checks


def read_trace(log):
    snapshots = []
    visuals, echoes = {}, {}
    missing = []
    for line in log:
        if match := STEP.fullmatch(line):
            step, name, mode, width, height, *counts = match.groups()
            assert int(step) == len(snapshots), line
            snapshots.append({
                "focus": None if name == "None" else json.loads(name), "mode": mode,
                "size": (int(width), int(height)), "counts": tuple(map(int, counts)),
                "visual": visuals.copy(), "echo": echoes.copy(), "missing": missing,
                "rect": {}, "scroll": {}, "button": {}, "input": {},
            })
            missing = []
        elif line.startswith("Canvas nav-missing: "):
            missing.append(line.removeprefix("Canvas nav-missing: "))
        elif match := re.fullmatch(r'Canvas capture: step=(\d+) captured=(true|false)', line):
            snapshots[int(match[1])]["captured"] = match[2] == "true"
        elif match := re.fullmatch(rf'Canvas (\w+): step=(\d+) entity=({QUOTED}) (.*)', line):
            kind, index, name, details = match.groups()
            snap = snapshots[int(index)]
            name = json.loads(name)
            if kind == "visual":
                visuals[name] = snap["visual"][name] = details.removeprefix("state=")
            elif kind == "text":
                echoes[name] = snap["echo"][name] = json.loads(details.removeprefix("text="))
            elif kind in ("scroll", "rect"):
                snap[kind][name] = json.loads(details.split("=", 1)[1])
            elif kind == "button":
                enabled, count = re.fullmatch(r'enabled=(true|false) clicks=(\d+)', details).groups()
                snap[kind][name] = (enabled == "true", int(count))
            elif kind == "input":
                text, caret, preedit, submits = re.fullmatch(
                    rf'text=({QUOTED}) caret=(None|Some\(\d+\)) preedit=({QUOTED}) submits=(\d+)', details
                ).groups()
                snap[kind][name] = (json.loads(text), None if caret == "None" else int(caret[5:-1]), json.loads(preedit), int(submits))
    return snapshots


def check_steps(host, expected, checks, actual):
    assert len(actual) == len(expected), (host, len(actual), len(expected))
    checked = 0
    for index, (snapshot, (label, entity, mode, echoes, counts)) in enumerate(zip(actual, expected)):
        observed = (snapshot["focus"], snapshot["mode"], {name: snapshot["echo"].get(name) for name in echoes}, snapshot["counts"])
        assert observed == (entity, mode, echoes, counts), (host, label, observed, (entity, mode, echoes, counts))
        for kind, raw_name, value in checks.get(label, ()):
            name = json.loads(raw_name)
            if kind == "Visual":
                got, want = snapshot["visual"].get(name, "Normal"), value
            elif kind == "Click":
                got, want = snapshot["button"][name][1], int(value)
            elif kind == "Interactable":
                got, want = snapshot["button"][name][0], value == "true"
            elif kind == "ScrollNormalized":
                got, want = snapshot["scroll"][name], json.loads(value.replace("(", "[").replace(")", "]"))
            elif kind == "ClippedRectPx":
                got = snapshot["rect"].get(name)
                want = None if value == "None" else list(map(int, value[6:-2].split(",")))
            elif kind in ("CaretVisible", "CaretCharIndex", "InputText", "Preedit", "Submit"):
                text, caret, preedit, submits = snapshot["input"][name]
                if kind == "CaretVisible":
                    got, want = caret is not None, value == "true"
                elif kind == "CaretCharIndex":
                    got, want = caret, int(value)
                elif kind == "InputText":
                    got, want = text, json.loads(value)
                elif kind == "Preedit":
                    got, want = preedit, json.loads(value)
                else:
                    got, want = (text, submits - actual[index - 1]["input"][name][3]), (json.loads(value), 1)
            elif kind == "NavMissing":
                direction, target = value.split(", ")
                got, want = snapshot["missing"], [f'entity={raw_name} dir={direction} target_id={target}']
            elif kind == "EditorGameCaptured":
                if host == "Player":
                    continue
                got, want = snapshot.get("captured"), name
            else:
                raise ValueError(f"Unknown truth check {kind}")
            assert got == want, (host, label, kind, name, got, want)
            checked += 1
    return checked


def run(binary, args, log):
    with log.open("wb") as output:
        result = subprocess.run([str(binary), *map(str, args)], cwd=ROOT, stdout=output, stderr=subprocess.STDOUT)
    if result.returncode:
        tail = "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-10:])
        raise RuntimeError(f"{binary.name} exited {result.returncode}. See {log}\n{tail}")
    return log.read_text(encoding="utf-8", errors="replace").splitlines()


def diff_pixels(first, second):
    with Image.open(first) as a, Image.open(second) as b:
        assert a.size == b.size, (first, a.size, second, b.size)
        rgb = ImageChops.difference(a.convert("RGB"), b.convert("RGB"))
        alpha = ImageChops.difference(a.convert("RGBA").getchannel("A"), b.convert("RGBA").getchannel("A"))
        return sum(any(pixel) or delta != 0 for pixel, delta in zip(rgb.getdata(), alpha.getdata()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path)
    parser.add_argument("player", type=Path)
    parser.add_argument("proof", type=Path)
    parser.add_argument("--legacy-player", type=Path, help="Player built at the shared base before navigation")
    args = parser.parse_args()
    proof = args.proof.resolve()
    proof.mkdir(parents=True, exist_ok=True)
    empty = proof / "initial-events.ron"
    empty.write_text("[]\n", encoding="utf-8")
    editor = proof / "editor"
    editor_log = run(args.editor.resolve(), ["--nographics", "--verify-canvas-focus", editor], proof / "editor.log")
    sections = list(index for index, line in enumerate(editor_log) if line.startswith("Canvas fixture: "))
    assert len(sections) == 2, sections
    report = []
    for start, end, (scene, key, count) in zip(sections, [sections[1], len(editor_log)], [("LegacyWake", "legacy-wake", 4), ("Main", "main-focus", 47)]):
        expected, checks = read_truth(ROOT / ASSETS / "repros" / f"{key}-truth.ron")
        assert len(expected) == count, (scene, len(expected))
        editor_checks = check_steps("Editor", expected, checks, read_trace(editor_log[start:end]))
        assert f"Canvas Editor save/reopen and Play/Stop: {scene} PASS" in editor_log[start:end]
        common = ["--project", ROOT, "--scene", ASSETS / "scenes" / f"{scene}.mscene.ron", "--width", "1280", "--height", "720", "--frames", "0"]
        results = {}
        for label, event_script in [("first", empty), ("last", ROOT / ASSETS / "repros" / f"{key}-events.ron")]:
            player = proof / f"player-{scene}-{label}.png"
            log = run(args.player.resolve(), common + ["--canvas-event-script", event_script, "--headless-capture", player], proof / f"player-{scene}-{label}.log")
            if label == "last":
                results["Player checks"] = check_steps("Player", expected, checks, read_trace(log))
            results[f"{label} pixel differences"] = diff_pixels(editor / f"{scene}-{label}.png", player)
        if scene == "LegacyWake" and args.legacy_player:
            historical = proof / "legacy-wake-historical.png"
            run(args.legacy_player.resolve(), common + ["--headless-capture", historical], proof / "legacy-wake-historical.log")
            results["historical first pixel differences"] = diff_pixels(historical, editor / f"{scene}-first.png")
        report.append({"scene": scene, "steps per host": count, "Editor checks": editor_checks, **results})
    print(json.dumps(report, ensure_ascii=False))
    (proof / "comparison.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    assert all(value == 0 for result in report for key, value in result.items() if key.endswith("pixel differences")), "Canvas pixel mismatch"


if __name__ == "__main__":
    main()
