#!/usr/bin/env python3
"""Stage the HR fixture and change source bytes only inside a staged project."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tempfile
import uuid


ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/script-play-hot-reload")
SOURCE = ROOT / PACK
OUTPUT = ROOT / "tmp/docs-artifacts/script-play-hot-reload"
MARKER = ".hr-fixture"
OPERATIONS = (
    "rev2", "rev2-dap", "syntax-error", "init-throws", "replay-rejected",
    "rev3-save-storm", "delete-step", "move-back", "add-dependency", "legacy",
)


def stage():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    project = Path(tempfile.mkdtemp(prefix="project-", dir=OUTPUT))
    for folder in ("Scripts", "Animations", "scenes"):
        shutil.copytree(SOURCE / folder, project / PACK / folder)
    shutil.copyfile(SOURCE / "meproject.ron", project / "meproject.ron")
    (project / MARKER).touch()
    return project


def staged_project(path):
    project = path.resolve(strict=True)
    if project.parent != OUTPUT.resolve() or not (project / MARKER).is_file():
        raise ValueError("use the project path returned by stage")
    for item in (project / "assets", project / PACK, project / PACK / "Scripts",
                 project / "meproject.ron", project / "step.ts.saved",
                 *(project / PACK / "Scripts").iterdir()):
        if item.is_symlink() or item.is_junction():
            raise ValueError(f"unexpected link: {item}")
    return project


def write(path, source):
    # An atomic replace leaves the asset GUID sidecar in place.
    with tempfile.NamedTemporaryFile(mode="wb", dir=path.parent, prefix=".hr-", delete=False) as stream:
        temp = Path(stream.name)
        stream.write(source.encode("utf-8"))
    try:
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def step_source(revision, delta):
    return f"export const revision: number = {revision};\nexport const delta: number = {delta};\n"


def edit(project, operation):
    scripts = project / PACK / "Scripts"
    step = scripts / "step.ts"
    a, b = (scripts / name for name in ("A.js", "B.ts"))
    base_a, base_b = ((SOURCE / "Scripts" / file.name).read_text(encoding="utf-8") for file in (a, b))
    if operation in ("rev2", "rev2-dap"):
        if operation == "rev2-dap":
            locals_before_breakpoint = "    const activeRevision: number = revision;\n    const sharedDelta: number = delta;\n"
            new_b = base_b.replace("    const before:", locals_before_breakpoint + "    const before:", 1)
            write(b, new_b.replace("rev=${revision} counter=${this.counter} delta=${delta}",
                                   "rev=${activeRevision} counter=${this.counter} delta=${sharedDelta}", 1))
        write(step, step_source(2, 10))
    elif operation == "syntax-error":
        write(step, "export const revision: number = 3;\nexport const delta: = ;\n")
    elif operation in ("init-throws", "replay-rejected"):
        stage_write = "ctx.setPosition(ctx.entity, [999, 999, 999]); ctx.log.info('HR candidate-only A'); "
        write(a, base_a.replace("onStart(ctx) { ", f"onStart(ctx) {{ {stage_write}", 1))
        failure = (
            'throw new Error("HR injected B.onStart");' if operation == "init-throws"
            else 'ctx.replayAnimation(ctx.findEntityByName("A"));'
        )
        write(b, base_b.replace("onStart(ctx: ScriptContext): void { ", f"onStart(ctx: ScriptContext): void {{ {failure} ", 1))
        write(step, step_source(3, 100))
    elif operation == "rev3-save-storm":
        write(a, base_a)
        write(b, base_b)
        for delta in (20, 50, 100, 100):
            write(step, step_source(3, delta))
    elif operation == "delete-step":
        saved = project / "step.ts.saved"
        if saved.exists():
            raise ValueError("step.ts is already saved")
        step.rename(saved)
    elif operation == "move-back":
        (project / "step.ts.saved").replace(step)
    elif operation == "add-dependency":
        extra = scripts / "extra.ts"
        guid = ", ".join(map(str, uuid.uuid5(uuid.NAMESPACE_URL, "MEgine/assets/script-play-hot-reload/Scripts/extra.ts").bytes))
        write(extra.with_suffix(".ts.meta"), f"(schema_version: 2, guid: (({guid})), importer: Script)\n")
        write(extra, "export const extraDelta: number = 10;\n")
        write(step, 'import { extraDelta } from "./extra.ts";\nexport const revision: number = 2;\nexport const delta: number = extraDelta;\n')
    elif operation == "legacy":
        manifest = project / "meproject.ron"
        source = (SOURCE / manifest.name).read_text(encoding="utf-8")
        write(a, 'import "./Legacy.js";\n' + base_a)
        write(manifest, source.replace("    startup_scene:", f'    script_entry: "{PACK.as_posix()}/Scripts/Legacy.js",\n    startup_scene:', 1))


def fingerprint(project):
    files = [project / "meproject.ron", *(project / PACK).glob("Scripts/*")]
    hashes = {path.relative_to(project).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
              for path in sorted(files) if path.suffix in {".js", ".ts", ".ron", ".meta"}}
    print(hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("stage")
    mutate = commands.add_parser("edit")
    mutate.add_argument("project", type=Path)
    mutate.add_argument("operation", choices=OPERATIONS)
    commands.add_parser("fingerprint").add_argument("project", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "stage":
            print(stage())
        else:
            project = staged_project(args.project)
            if args.command == "edit":
                edit(project, args.operation)
            fingerprint(project)
    except (OSError, ValueError) as err:
        parser.exit(1, f"{err}\n")


if __name__ == "__main__":
    main()
