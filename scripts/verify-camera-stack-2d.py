"""Audit the frozen camera-stack batch and replay paths affected by the Base fix."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

from PIL import Image, ImageChops


OLD = "release-016b3e1"
FINAL = "release-3420f5d"
RECEIPTS = {
    "render_original": (OLD, "cs01-04-09/run-525d14d2/acceptance.json", "0cd4756cb977a2856a623222bb59ac77e83957957634361d5df053e3f8e6fe5e"),
    "authoring_original": (OLD, "cs02-07/receipt.json", "f3941d7f5bd222cd41b14426f97a995d3896b1870fb5525ae91c72913a47e6da"),
    "input_original": (OLD, "cs03-05-06/run-20f0c6f8-final/acceptance.json", "e6be312050b1155656cc3a81b630f6f62f6b2d9d8fd015a03f2a38bfa68513ea"),
    "legacy_original": (OLD, "cs08/acceptance.json", "e652fc605a0e696db861edf713df2bb40abfdd848b9c7d1a132558fc10bd7270"),
    "render_release": (FINAL, "cs01-04-09/acceptance.json", "77db080a6c5f5dac87b3ecc06c60dde896b081c9b53f7856325c2823ad3e7777"),
    "authoring_undo": (FINAL, "cs04-undo/undo.json", "21ca42e5d7e431c68c75f4685d5e8851a2c4f7d03db568cf77cee0a19de0254f"),
    "undo_command": (FINAL, "cs04-undo/test-command.json", "073bbb596d1d50567f51bd10cd4fd063df57031f49ea95ef6c6a3c9284a7498e"),
    "cross_package": (OLD, "cross-package.json", "f9703cc4f7e5caf73724e45b73f67754a25141b6862918cdbbe501e568cb36f2"),
}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def link(path):
    return {"path": str(path), "sha256": sha(path)}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(["git", *args])


def audit_candidate(path, fingerprint):
    candidate = read(path)
    source = candidate["source"]
    cfg = candidate["configuration"]
    require(sha(path) == fingerprint, f"{path}: manifest fingerprint")
    require(source == candidate["source_after"] and not source["status"] and candidate["build_exit"] == 0,
            f"{path}: dirty or failed build")
    require(git("rev-parse", source["commit"] + "^{tree}").decode().strip() == source["tree"], "candidate tree")
    for name, key in (("Cargo.toml", "manifest_sha256"), ("Cargo.lock", "lock_sha256")):
        blob = git("show", f"{source['commit']}:{name}")
        require(hashlib.sha256(blob).hexdigest() == source[key], f"{path}: {name}")
    require(sha(path.with_name("build.log")) == candidate["build_log_sha256"], f"{path}: build log")
    require((cfg["target"], cfg["profile"], cfg["lto"], cfg["codegen_units"]) ==
            ("x86_64-pc-windows-msvc", "release", "thin", 16), f"{path}: target")
    for exe, flag in (("cargo", "-V"), ("rustc", "-vV")):
        require(subprocess.check_output([exe, flag], text=True).strip() == cfg[exe], f"{path}: {exe}")
    require(Path(os.environ["CARGO_TARGET_DIR"]).samefile(cfg["target_dir"]), "shared target")
    require(all(os.getenv(key) == value for key, value in cfg["environment"].items()), "build environment")
    require(all(sha(file) == digest for file, digest in cfg["config_sha256"].items()), "Cargo config")
    for artifact in candidate["artifacts"].values():
        require(artifact["identity_exit"] == 0 and Path(artifact["path"]).stat().st_size == artifact["bytes"]
                and sha(artifact["path"]) == artifact["sha256"], f"artifact {artifact['path']}")
    return candidate


def verify_links(tree):
    if isinstance(tree, dict):
        if {"path", "sha256"} <= tree.keys():
            require(sha(tree["path"]) == tree["sha256"], f"evidence changed: {tree['path']}")
        for key, value in tree.items():
            if isinstance(value, str) and tree.get(key + "_sha256") and Path(value).is_absolute():
                require(sha(value) == tree[key + "_sha256"], f"evidence changed: {value}")
            if isinstance(value, (list, dict)):
                verify_links(value)
    elif isinstance(tree, list):
        for item in tree:
            verify_links(item)


def capture(older, candidate, output, project, label, result):
    role = older.get("host", older.get("role"))
    argv = older["argv"].copy()
    argv[0] = candidate["artifacts"]["me-" + role]["path"]
    destination = output / label
    destination.mkdir()
    def set_flag(flag, value):
        argv[argv.index(flag) + 1] = str(value)

    if role == "editor":
        old_project, relative, old_input = argv[3], argv[4], argv[7]
        argv[3], argv[8] = str(project), str(destination)
    else:
        old_project, relative = (argv[argv.index(flag) + 1] for flag in ("--project", "--scene"))
        old_input = argv[argv.index("--canvas-event-script") + 1]
        set_flag("--project", project)
        set_flag("--headless-capture", destination / "game.png")
        set_flag("--frame-debug-capture", destination)
    scene_hash = older.get("scene_sha256", older.get("fixture_sha256"))
    require(sha(Path(old_project) / relative) == sha(project / relative) == scene_hash, f"{label}: scene fingerprint")
    require(sha(old_input) == older["script_sha256"], f"{label}: input fingerprint")
    script = destination / "input.ron"
    shutil.copy2(old_input, script)
    if role == "editor":
        argv[7] = str(script)
    else:
        set_flag("--canvas-event-script", script)
    cwd = output / "empty-cwd"
    cwd.mkdir(exist_ok=True)
    log = destination / "host.log"
    with log.open("wb") as stream:
        code = subprocess.run(argv, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT, timeout=90,
                              creationflags=subprocess.CREATE_NO_WINDOW, env={**os.environ, "RUST_LOG": "warn"}).returncode
    row = dict(label=label, role=role, argv=argv, cwd=str(cwd), exit_code=code, log=link(log),
               scene=link(project / relative), script=link(script))
    result.append(row)
    require(code == 0, f"{label}: host exit {code}, see {log}")
    text = log.read_text(encoding="utf-8", errors="replace")
    snapshots = [json.loads(line.removeprefix("Canvas stack: ")) for line in text.splitlines()
                 if line.startswith("Canvas stack: ")]
    row["snapshots"] = snapshots
    row["cancels"] = [line.partition("reason=")[2] for line in text.splitlines()
                      if line.startswith("Canvas cancel: reason=")]
    row["files"] = {name: link(destination / file) for name, file in
                    (("image", "game.png"), ("replay", "preview.png"), ("report", "report.ron"))}
    row["max_replay_lsb"] = delta(row["files"]["image"]["path"], row["files"]["replay"]["path"])
    require(row["max_replay_lsb"] == 0, f"{label}: replay differs")
    ron = (destination / "report.ron").read_text(encoding="utf-8")
    row["adapter"], row["backend"] = (re.search(pattern, ron)[1] for pattern in
                                     (r'adapter_name: "([^"]+)"', r'backend: "([^"]+)"'))
    return row, ron


def delta(left, right):
    with Image.open(left) as a, Image.open(right) as b:
        require(a.size == b.size, "different frame dimensions")
        return max(high for _, high in ImageChops.difference(a.convert("RGBA"), b.convert("RGBA")).getextrema())


def semantics(snap):
    members = [m["camera"]["id"] for m in snap["members"] if m["camera"]]
    owners = {r["name"]: (r["mode"], r["camera"]["id"] if r["camera"] else None) for r in snap["roots"]}
    controls = {c["name"]: {k: c[k] for k in ("clicks", "text", "value_changes") if k in c} for c in snap["controls"]}
    return {"size": snap["size"], "members": members, "owners": owners, "controls": controls, "focus": snap["focus"]}


def input_replay(prior, candidate, output, result):
    project = output / "input-project"
    seed = next(r for r in prior["runs"] if r["host"] == "editor")
    shutil.copytree(seed["argv"][3], project, ignore=shutil.ignore_patterns("Library"))
    for old in prior["runs"]:
        label = f"{old['host']}-{old['case']}"
        row, _ = capture(old, candidate, output, project, label, result)
        require(row["cancels"] == old["cancels"], f"{label}: cancel ledger")
        row["semantic_states"] = [semantics(s) for s in row["snapshots"]]
        require(row["semantic_states"] == [semantics(s) for s in old["snapshots"]], f"{label}: observable input state")
        require((row["adapter"], row["backend"]) == (old["trace"]["adapter"], old["trace"]["backend"]),
                f"{label}: adapter changed")
        row["max_prior_lsb"] = delta(row["files"]["image"]["path"], old["files"]["image"]["path"])
        require(row["max_prior_lsb"] == 0, f"{label}: prior frame differs")


def legacy_replay(prior, candidate, output, result):
    project = output / "legacy-project"
    seed = next(r for r in prior["commands"] if r["role"] == "editor" and r["generation"] == "candidate")
    shutil.copytree(seed["argv"][3], project, ignore=shutil.ignore_patterns("Library"))
    for old in prior["commands"]:
        if old["generation"] != "candidate":
            continue
        label = "legacy-" + old["label"]
        row, ron = capture(old, candidate, output, project, label, result)
        require((row["adapter"], row["backend"]) == (old["adapter"], old["backend"]), f"{label}: adapter")
        row["clicks"] = [[c["clicks"] for c in s["controls"] if c["name"] == "Legacy Pointer Probe"] for s in row["snapshots"]]
        require(row["clicks"] == [[0], [0], [1]] and
                all(not s["members"] and len(s["roots"]) == 1 for s in row["snapshots"]), f"{label}: input")
        passes = re.findall(r'pass_label:\s*"([^"]+)"', ron)
        require("camera_stack_2d" not in ron and all(passes.count(p) == 1 for p in old["stages"]), f"{label}: Pixel Perfect stages")
        row["max_prior_lsb"] = delta(row["files"]["image"]["path"], old["frame"])
        require(row["max_prior_lsb"] == 0, f"{label}: prior frame differs")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, required=True)
    parser.add_argument("--player", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, default=Path(os.environ.get("CARGO_TARGET_DIR", "target")).parent /
                        "tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c")
    args = parser.parse_args()
    base, out = args.evidence.resolve(), args.output.resolve()
    allowed = (Path.cwd().resolve() / "tmp/docs-artifacts", base.parents[2])
    require(any(out != root and out.is_relative_to(root) for root in allowed), "output must be under tmp/docs-artifacts")
    out.mkdir(parents=True)
    result = {"driver": link(Path(__file__).resolve()), "argv": sys.argv, "cwd": str(Path.cwd()), "evidence": {},
              "input_replay": [], "legacy_replay": [], "failures": []}
    try:
        manifest = base / FINAL / "candidate.json"
        candidate = audit_candidate(manifest, "4c9898058dcdf8027cad7ffc0a714c84610fc87fac4a67873e90ecbe66a47c74")
        baseline = base / OLD / "candidate.json"
        audit_candidate(baseline, "1425b3dfe350bd98b656394f6eae9452817ca330365aa22ebe6dadba4c7ba2d3")
        result.update(candidate=link(manifest), previous_candidate=link(baseline), source=candidate["source"],
                      configuration=candidate["configuration"], artifacts=candidate["artifacts"],
                      local_head=git("rev-parse", "HEAD").decode().strip(),
                      local_status=git("status", "--porcelain", "--untracked-files=all").decode().splitlines())
        for role in ("editor", "player"):
            require(getattr(args, role).samefile(candidate["artifacts"]["me-" + role]["path"]), f"{role}: wrong frozen executable")
        result["release_build_differences"] = git("diff", "--name-only", candidate["source"]["commit"], "HEAD", "--",
                                                  "crates", "Cargo.lock", "Cargo.toml", "assets", ".cargo").decode().splitlines()
        handoff = base / FINAL / "handoff-task_4667393c.json"
        require(sha(handoff) == "da4833c429c90e2027d9759a84ff0a7d22fb015e353bc58b75318009e4ac50d5",
                "incoming handoff fingerprint")
        result["evidence"]["incoming_handoff"] = link(handoff)
        receipts = {}
        for name, (release, path, digest) in RECEIPTS.items():
            file = base / release / path
            require(sha(file) == digest, f"{name}: receipt fingerprint")
            result["evidence"][name] = link(file)
            receipts[name] = read(file)
            verify_links(receipts[name])
            require(not receipts[name].get("failures") and not receipts[name].get("errors"), f"{name}: failed")
        old_conflict = base.parents[2] / "producer-cs04-base-l4iumr9z/receipt.json"
        require(sha(old_conflict) == "4071df4ff2bd21557e166c13cebf768b15e1eac0317bc61137306ac4c49801d1", "original competition failure")
        result["evidence"]["original_competition_failure"] = link(old_conflict)
        require(len(receipts["render_release"]["runs"]) == 36 and len(receipts["render_original"]["runs"]) == 92
                and receipts["authoring_original"]["pass"] and receipts["undo_command"]["exit_code"] == 0
                and receipts["cross_package"]["exit_code"] == 0, "required baseline gates")
        authoring = base / OLD / "verify-camera-stack-authoring.py"
        require(sha(authoring) == "ad31ecc03e262009a4def850aca0337fe9a4d132f81add8e171ef1e77c625bc6", "authoring driver fingerprint")
        command = [sys.executable, "-B", str(authoring), "--editor", str(args.editor.resolve()), "--player",
                   str(args.player.resolve()), "--output", str(out / "authoring"), "--candidate", str(manifest)]
        log = out / "authoring.log"
        with log.open("wb") as stream:
            code = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT, timeout=600).returncode
        result["authoring"] = {"argv": command, "exit_code": code, "log": link(log)}
        require(code == 0, f"authoring exit {code}, see {log}")
        result["authoring"]["receipt"] = link(out / "authoring/receipt.json")
        input_replay(receipts["input_original"], candidate, out, result["input_replay"])
        legacy_replay(receipts["legacy_original"], candidate, out, result["legacy_replay"])
        require(len(result["input_replay"]) == 30 and len(result["legacy_replay"]) == 8, "incomplete replay matrix")
        by_label = {row["label"]: row for row in result["input_replay"]}
        result["input_cross_host"] = {}
        for label, editor in by_label.items():
            if not label.startswith("editor-"):
                continue
            case = label.removeprefix("editor-")
            player = by_label["player-" + case]
            maximum = delta(editor["files"]["image"]["path"], player["files"]["image"]["path"])
            result["input_cross_host"][case] = maximum
            require(maximum == 0, f"{case}: cross-host frame differs")
        result["cases"] = {
            "CS-01": ["render_release", "render_original"],
            "CS-02": ["authoring"],
            "CS-03": ["input_replay"],
            "CS-04": ["render_release", "authoring_undo", "render_original"],
            "CS-05": ["input_replay"],
            "CS-06": ["input_replay"],
            "CS-07": ["authoring"],
            "CS-08": ["legacy_replay", "legacy_original"],
            "CS-09": ["render_release", "render_original", "input_replay"],
        }
    except (OSError, ValueError, KeyError, IndexError, RuntimeError, subprocess.SubprocessError) as error:
        result["failures"].append(str(error))
    finally:
        result["exit_code"] = int(bool(result["failures"]))
        (out / "acceptance.json").write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"input: {len(result['input_replay'])}; legacy: {len(result['legacy_replay'])}; failures: {result['failures']}")
    return result["exit_code"]


if __name__ == "__main__":
    sys.exit(main())
