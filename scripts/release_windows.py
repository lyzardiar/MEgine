"""Build, install-test and publish a matched MEngine Windows x64 distribution."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PROGRAMS = ("me-hub", "me-editor", "me-cli", "me-player")
HUB_FILES = ("me-hub.exe", "vcruntime140.dll", "CANVAS-FONTS-LICENSE.txt", "LUCIDE-LICENSE.txt")


def release_key(version: str, commit: str, revision: str | None, tag: str | None) -> str:
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.+-]+)?", version) or not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Expected the Cargo version and a full Git commit")
    if tag is not None and tag != f"mengine-v{version}":
        raise ValueError(f"Expected tag mengine-v{version}, got {tag!r}")
    key = f"{version}-win-x64-{commit[:12]}"
    if revision is None:
        return key
    if not re.fullmatch(r"[0-9a-zA-Z][0-9a-zA-Z._-]{0,47}", revision) or revision.endswith("."):
        raise ValueError("Invalid revision. Use a short alphanumeric label such as rc.2")
    return f"{key}-{revision}"


def verify_manifest(text: str, version: str, build_id: str):
    # Only accept the fixed string fields emitted by this build of Hub. The Rust
    # packager parses the complete RON and probes each declared executable.
    fields = {"engine_version": version, "build_id": build_id, "host_os": "windows", "host_arch": "x86_64",
              "editor": "me-editor.exe", "cli": "me-cli.exe", "player": "me-player.exe"}
    for name, value in fields.items():
        expected = re.escape(f'"{value}"')
        if name == "player":
            expected = rf"Some\(\s*{expected}\s*\)"
        if not re.search(rf"\b{name}:\s*{expected}\s*[,)]", text):
            raise ValueError(f"Unexpected {name} from me-hub engine describe, expected {value}")


def output(*args, cwd=ROOT, timeout=120):
    result = subprocess.run(args, cwd=cwd, capture_output=True, timeout=timeout, encoding="utf-8", errors="replace")
    if result.returncode:
        raise RuntimeError(f"{args[0]} {args[1:]} exited {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result.stdout.strip()


def sha256(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def signing(action, directory):
    script = ROOT / "scripts/windows_signing.ps1"
    subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-File", script, "-Action", action, "-Directory", directory],
                   cwd=ROOT, check=True, timeout=300)


def runtime_dll():
    finder = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    paths = output(finder, "-utf8", "-latest", "-products", "*", "-find",
                   r"VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll").splitlines()
    if not paths:
        raise FileNotFoundError("Install the MSVC x64 redistributable with Visual Studio Build Tools")
    return Path(max(paths, key=lambda name: tuple(map(int, Path(name).parents[2].name.split(".")))))


def build(build_id):
    env = dict(os.environ, MENGINE_BUILD_ID=build_id)
    cargo = ["cargo", "build", "--locked", "--release", "--target-dir", ROOT / "target"]
    packages = [arg for name in PROGRAMS for arg in ("-p", name)]
    subprocess.run([*cargo, *packages, "--features", "me-player/lan"], cwd=ROOT, env=env, check=True)
    subprocess.run([*cargo, "-p", "me-project", "--example", "me-engine-package"], cwd=ROOT, env=env, check=True)
    return ROOT / "target/release"


def assemble(binaries, dll, install, version, build_id, work):
    install.mkdir()
    for program in PROGRAMS:
        shutil.copyfile(binaries / f"{program}.exe", install / f"{program}.exe")
    shutil.copyfile(dll, install / dll.name)
    for notice in HUB_FILES[2:]:
        shutil.copyfile(ROOT / "crates/me-ui/assets/fonts" / notice, install / notice)
    shutil.copyfile(ROOT / "crates/me-audio/src/vorbis/LICENSE", install / "VORBIS-LICENSE.txt")
    manifest = output(install / "me-hub.exe", "--state-dir", work / "describe", "engine", "describe", cwd=work)
    verify_manifest(manifest, version, build_id)
    (install / "me-engine.ron").write_text(manifest + "\n", encoding="utf-8", newline="\n")


def pack_and_extract(archive, install, names, folder, destination):
    # Freeze ZIP order and timestamps. Run the checks on the actual unzipped bytes.
    with zipfile.ZipFile(archive, "x") as writer:
        for name in sorted(names):
            info = zipfile.ZipInfo(f"{folder}/{name}")
            info.compress_type = zipfile.ZIP_DEFLATED
            with (install / name).open("rb") as source, writer.open(info, "w") as target:
                shutil.copyfileobj(source, target, 1024 * 1024)
    with zipfile.ZipFile(archive) as reader:
        reader.extractall(destination)
    extracted = destination / folder
    for name in names:
        if sha256(install / name) != sha256(extracted / name):
            raise ValueError(f"ZIP contents differ for {name}")
    return extracted


def check_hub(hub_dir, work, engine_zip, *, bundled):
    work.mkdir()
    state = work / "state"
    project = work / "Sample Project"

    def hub(*args):
        return output(hub_dir / "me-hub.exe", "--state-dir", state, *args, cwd=work)

    if bundled:
        engine = hub_dir
    else:
        report = hub("engine", "import", engine_zip)
        if "status: Installed," not in report:
            raise ValueError(f"Expected a fresh install\n{report}")
        roots = list((state / "engines").glob("*/me-engine.ron"))
        if len(roots) != 1:
            raise ValueError(f"Expected one installed engine, found {roots}")
        engine = roots[0].parent

    # A second import must reuse the identical bundled or installed payload.
    report = hub("engine", "import", engine_zip)
    if "status: AlreadyInstalled," not in report:
        raise ValueError(f"Expected an identical engine\n{report}")
    print(f"{work.name}: offline package matched {engine.name}", flush=True)
    hub("project", "new", project, "--template", "3d", "--name", "Release Check", "--engine", engine)
    if not (project / "scripts/sdk/mengine.d.ts").is_file():
        raise ValueError("The template is missing the script SDK")
    report = hub("project", "open", project, "--target", "editor", "--headless", "--timeout-ms", "30000")
    if "status: Ready," not in report:
        raise ValueError(f"Editor did not report Ready\n{report}")
    print(f"{work.name}: Hub -> CLI new -> Editor Ready", flush=True)
    return engine, project


def check_player(engine, project, work):
    game = work / "Sample Build"
    output(engine / "me-cli.exe", "build", project, "--target", "windows", "--out", game, cwd=work)
    player = game / "me-player.exe"
    if sha256(player) != sha256(engine / player.name):
        raise ValueError("CLI did not bundle the matching Windows Player")
    wav = work / "smoke.wav"
    output(player, "--headless-audio-capture", wav, "--frames", "8", cwd=work)
    if wav.stat().st_size <= 44 or wav.read_bytes()[:4] != b"RIFF":
        raise ValueError("Player produced an invalid capture")
    print("Installed CLI -> Windows build -> Player 8 frames", flush=True)


def write_index(folder, version, build_id, commit, archives, rustc, certificate=None):
    files = {file.name: {"bytes": file.stat().st_size, "sha256": sha256(file)} for file in archives}
    index = folder / "release.json"
    data = {"version": version, "build_id": build_id, "commit": commit, "target": "x86_64-pc-windows-msvc",
            "rustc": rustc, "player_features": ["lan"], "artifacts": files}
    if certificate:
        data["signing"] = {"certificate": certificate.name, "certificate_sha256": sha256(certificate),
                           "signature": "SHA256SUMS.txt.p7s", "authenticode": [f"{name}.exe" for name in PROGRAMS]}
    index.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")
    lines = [f"{info['sha256']}  {name}\n" for name, info in files.items()]
    lines.append(f"{sha256(index)}  {index.name}\n")
    (folder / "SHA256SUMS.txt").write_text("".join(lines), encoding="ascii", newline="\n")


def source_commit():
    dirty = output("git", "status", "--porcelain", "--", "Cargo.toml", "Cargo.lock", "crates", "assets", "third_party", "plugins")
    if dirty:
        raise ValueError(f"Commit changes to engine inputs before releasing:\n{dirty}")
    return output("git", "rev-parse", "HEAD")


def release(args):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    commit = source_commit()
    key = release_key(version, commit, args.revision, args.tag)
    build_id = key.removeprefix(version + "-")
    destination = ROOT / "dist/releases" / key
    if destination.exists():
        raise FileExistsError(f"{destination} already exists. Use a new --revision to keep the original.")
    rustc = output("rustc", "-vV")
    if sys.platform != "win32" or "host: x86_64-pc-windows-msvc" not in rustc.splitlines():
        raise ValueError("Windows x64 and a native x86_64-pc-windows-msvc Rust toolchain are required")
    dll = runtime_dll()
    print(f"Building MEngine {key}", flush=True)
    binaries = build(build_id)
    scratch = ROOT / "tmp/docs-artifacts"
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="me-release-", dir=scratch) as temporary:
        work = Path(temporary)
        stage = work / "release"
        stage.mkdir()
        install = stage / "MEngine"
        assemble(binaries, dll, install, version, build_id, work)
        certificate = None
        if args.sign:
            # Freeze signed bytes before the engine package fingerprints the installation.
            signing("SignPrograms", install)
            certificate = stage / "MEngine-CodeSigning.cer"
            shutil.copyfile(ROOT / "releases/windows" / certificate.name, certificate)
        engine_zip = stage / f"MEngine-Editor-{key}.me-engine.zip"
        hub_zip = stage / f"MEngine-Hub-{key}.zip"
        full_zip = stage / f"MEngine-{key}.zip"
        # Hub fingerprints every file in a bundled installation. Use the same
        # installation tree for both formats so a reimport is idempotent.
        print(output(binaries / "examples/me-engine-package.exe", install, engine_zip, cwd=work), flush=True)
        standalone = pack_and_extract(hub_zip, install, HUB_FILES, "MEngine-Hub", work)
        portable = pack_and_extract(full_zip, install, [p.name for p in install.iterdir()], "MEngine", work)
        check_hub(portable, work / "Portable", engine_zip, bundled=True)
        engine, project = check_hub(standalone, work / "Standalone", engine_zip, bundled=False)
        check_player(engine, project, work)
        write_index(stage, version, build_id, commit, [full_zip, hub_zip, engine_zip], rustc.splitlines()[0], certificate)
        if args.sign:
            signing("SignManifest", stage)
            signing("VerifyRelease", stage)
        if source_commit() != commit:
            raise ValueError("Git HEAD changed during the build. Retry on a fixed revision.")
        destination.parent.mkdir(parents=True, exist_ok=True)
        stage.rename(destination)  # Atomic on Windows and fails if another publisher won.
    print(f"Published {destination}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sign", action="store_true", help="Sign Windows programs and SHA256SUMS.txt with the MEngine certificate in CurrentUser/My")
    parser.add_argument("--revision", help="Unique build suffix when rebuilding a commit, e.g. rc.2")
    parser.add_argument("--tag", help="Require this tag to equal mengine-v<Cargo version>")
    try:
        release(parser.parse_args())
    except (OSError, ValueError, KeyError, RuntimeError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        sys.exit(f"Release failed: {error}")
