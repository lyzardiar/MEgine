#!/usr/bin/env python3
"""SpriteShape2D fixture and frozen-candidate headless verification."""
import argparse, hashlib, pathlib, re, shutil, subprocess, sys
ROOT = pathlib.Path(__file__).resolve().parents[1]
FIX = ROOT / "assets/sprite-shape-2d"
FILES = {
 "Textures/TerrainFill.png": (1, "Sprite", "62ba4b0c79041c0b4c4f69dc4b886d6b9a0e48bb06d38bf971206bd5f4305407"),
 "Textures/GrassEdge.png": (2, "Sprite", "58d00268e9d66219f4bbdee81ced629ea7e770c8a37c4383d4ab251e54600896"),
 "Atlases/TerrainShape.spriteatlas.ron": (3, "SpriteAtlas", "a04aad6dc68e8163077604b7fe7ca7591703cecc388d4c9650ff4d166f7b0561"),
 "scenes/ConcaveCurveAndSeam.mscene.ron": (4, "Scene", "9273382fa5a7d7b173b8123b75c53aff1a732024205848106c6c8f727f6933d4"),
 "scenes/TransformMirrorAndSelfIntersect.mscene.ron": (5, "Scene", "e54e5f632bfaf8879cf2154b2faf276b832c24d296d17ae8372a3df99db5bb45"),
}
def static_check():
    for rel, (number, importer, digest) in FILES.items():
        p = FIX / rel
        assert hashlib.sha256(p.read_bytes()).hexdigest() == digest, f"fixture mismatch: {p}"
        meta = pathlib.Path(str(p) + ".meta").read_text(encoding="utf-8")
        guid = ", ".join(map(str, [83,83,50,68,0,1,64,1,128,0,0,0,0,0,0,number]))
        assert f"guid: (({guid}))" in meta and "schema_version: 2" in meta and f"importer: {importer}" in meta, f"invalid metadata: {p}"
        if importer == "Sprite": assert "pixels_per_unit: 16.0" in meta and "filter_mode: Nearest" in meta
    assert not list(FIX.rglob("DecoyBanner.png*")), "Decoy must only exist in sandbox"
    print("fixture static OK: 5 assets, 5 sidecars, 26 probes")

def compare(sb):
    import json, pathlib, struct, sys, zlib



    def read_png_rgba8(path: pathlib.Path):
        data = path.read_bytes()
        assert data[:8] == b"\x89PNG\r\n\x1a\n"
        pos, w, h, idat = 8, 0, 0, bytearray()
        while pos < len(data):
            ln, tag = struct.unpack(">I4s", data[pos:pos+8])
            chunk = data[pos+8:pos+8+ln]
            pos += 12 + ln
            if tag == b"IHDR":
                w, h, bd, ct, *_ = struct.unpack(">IIBBBBB", chunk)
                assert (w, h, bd, ct) == (640, 360, 8, 6), (w, h, bd, ct)
            elif tag == b"IDAT":
                idat.extend(chunk)
        raw = zlib.decompress(bytes(idat))
        stride = w * 4
        out = bytearray(w * h * 4)
        pos = 0
        def paeth(a, b, c):
            p = a + b - c
            pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
            return a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
        for y in range(h):
            ft = raw[pos]; pos += 1
            row = bytearray(raw[pos:pos+stride]); pos += stride
            prev = out[(y-1)*stride : y*stride] if y > 0 else bytes(stride)
            for i in range(stride):
                a = row[i-4] if i >= 4 else 0
                b = prev[i]
                c = prev[i-4] if i >= 4 else 0
                if ft == 1: row[i] = (row[i] + a) & 0xFF
                elif ft == 2: row[i] = (row[i] + b) & 0xFF
                elif ft == 3: row[i] = (row[i] + ((a + b) >> 1)) & 0xFF
                elif ft == 4: row[i] = (row[i] + paeth(a, b, c)) & 0xFF
            out[y*stride:(y+1)*stride] = row
        return out

    def px_at(buf, x, y):
        i = (y * 640 + x) * 4
        return tuple(buf[i:i+4])

    def diff_metrics(a, b):
        n_px = 640 * 360
        rgb_sum, max_diff = 0, 0
        for i in range(0, len(a), 4):
            dr, dg, db, da = abs(a[i]-b[i]), abs(a[i+1]-b[i+1]), abs(a[i+2]-b[i+2]), abs(a[i+3]-b[i+3])
            rgb_sum += dr + dg + db
            max_diff = max(max_diff, dr, dg, db, da)
        return rgb_sum / (3.0 * n_px), max_diff

    imgs = {k: read_png_rgba8(sb / f"{k}.png") for k in (
        "E_s1_pad2", "P_s1_pad2", "E_s1_pad8", "P_s1_pad8",
        "E_s2_pad2", "P_s2_pad2", "E_s2_pad8", "P_s2_pad8", "P_s1_fallback",
    )}

    s1_probes = [
        (208, 200, (18, 24, 38, 255)),   (110, 170, (92, 64, 51, 255)),   (90, 170, (140, 98, 57, 255)),
        (110, 210, (92, 64, 51, 255)),   (176, 54,  (34, 197, 94, 255)),  (144, 54, (16, 185, 129, 255)),
        (152, 66,  (217, 119, 6, 255)),  (152, 92,  (92, 64, 51, 255)),   (152, 40, (18, 24, 38, 255)),
        (159, 305, (16, 185, 129, 255)), (160, 305, (34, 197, 94, 255)),  (480, 76, (34, 197, 94, 255)),
        (480, 60,  (18, 24, 38, 255)),
    ]
    s2_probes = [
        (66, 112,  (34, 197, 94, 255)),  (66, 136,  (16, 185, 129, 255)), (78, 112,  (217, 119, 6, 255)),
        (88, 112,  (92, 64, 51, 255)),   (124, 132, (34, 197, 94, 255)),  (160, 102, (34, 197, 94, 255)),
        (196, 102, (16, 185, 129, 255)), (184, 114, (217, 119, 6, 255)),  (336, 282, (34, 197, 94, 255)),
        (336, 270, (217, 119, 6, 255)),  (316, 236, (92, 64, 51, 255)),   (520, 180, (18, 24, 38, 255)),
        (520, 148, (18, 24, 38, 255)),
    ]

    for key in ("E_s1_pad2", "P_s1_pad2", "E_s1_pad8", "P_s1_pad8", "P_s1_fallback"):
        for x, y, exp in s1_probes:
            got = px_at(imgs[key], x, y)
            assert max(abs(a - b) for a, b in zip(got, exp)) <= 1, f"{key} ({x},{y}) got {got} != {exp}"

    for key in ("E_s2_pad2", "P_s2_pad2", "E_s2_pad8", "P_s2_pad8"):
        for x, y, exp in s2_probes:
            got = px_at(imgs[key], x, y)
            assert max(abs(a - b) for a, b in zip(got, exp)) <= 1, f"{key} ({x},{y}) got {got} != {exp}"

    for a, b in (
        ("E_s1_pad2", "E_s1_pad8"), ("P_s1_pad2", "P_s1_pad8"),
        ("E_s2_pad2", "E_s2_pad8"), ("P_s2_pad2", "P_s2_pad8")
    ):
        mae, mdiff = diff_metrics(imgs[a], imgs[b])
        assert mae == 0.0 and mdiff <= 1, f"Atlas rebake drift {a} vs {b}: MAE={mae}, MaxDiff={mdiff}"

    mae, mdiff = diff_metrics(imgs["P_s1_pad8"], imgs["P_s1_fallback"])
    assert mae == 0.0 and mdiff == 0, f"SourceFallback drift: MAE={mae}, MaxDiff={mdiff}"

    for a, b in (("E_s1_pad2", "P_s1_pad2"), ("E_s1_pad8", "P_s1_pad8"), ("E_s2_pad2", "P_s2_pad2"), ("E_s2_pad8", "P_s2_pad8")):
        mae, mdiff = diff_metrics(imgs[a], imgs[b])
        assert mae <= 0.50 and mdiff <= 2, f"Editor/Player parity drift {a} vs {b}: MAE={mae}, MaxDiff={mdiff}"

    report = json.loads((sb / "editor_verify_report.json").read_text(encoding="utf-8"))
    assert report["atlas_sampling_verified"] is True and report["rebake_mesh_rebuilds"] == 0 and report["self_intersect_warnings"] == 1
    print("SPRITE_SHAPE_2D_ALL_7_DIMENSIONS_VERIFIED_OK")


def run(exe, args, cwd, log):
    command = [str(exe), *map(str, args)]
    with log.open("wb") as stream:
        stream.write(("command: " + repr(command) + "\n").encode("utf-8"))
        stream.flush()
        result = subprocess.run(command, cwd=cwd, stdout=stream, stderr=subprocess.STDOUT, timeout=300)
    if result.returncode: raise RuntimeError(f"{exe.name} exited {result.returncode}; see {log}")


def filesystem_path(path):
    if sys.platform != "win32":
        return path
    name = str(path)
    if name.startswith("\\\\?\\"):
        return path
    if name.startswith("\\\\"):
        return pathlib.Path("\\\\?\\UNC\\" + name[2:])
    return pathlib.Path("\\\\?\\" + name)


def require_fallback(log):
    output = log.read_text(encoding="utf-8", errors="replace")
    # tracing may color the level and target in candidate output.
    output = re.sub(r"\x1b\[[0-9;]*m", "", output)
    warning = r"me_render::sprite_assets: Sprite atlas \S+ generation \S+ page (\d+): invalid Sprite Atlas: page \1 missing: .+\. Using source Sprite\s*$"
    if not re.search(warning, output, re.MULTILINE):
        raise RuntimeError(f"missing atlas page source Sprite fallback was not reported; see {log}")


def capture_player(player, project, scene, out, log, frame):
    out.mkdir()
    try:
        run(player, ["--project", project, "--scene", scene, "--width", "640", "--height", "360", "--frames", "0", "--nographics", "--out", out], ROOT, log)
    finally:
        source = out / "player.png"
        if source.is_file():
            shutil.copyfile(source, frame)


def verify_matrix(sb, evidence, editor, player):
    try:
        run(editor, ["--nographics", "--verify-sprite-shape-2d", sb], ROOT, evidence / "editor.log")
    finally:
        for name in ("editor_verify_report.json", "E_s1_pad2.png", "E_s2_pad2.png", "E_s1_pad8.png", "E_s2_pad8.png",
                     "E_s1_fallback.png", "inspector_normal.png", "inspector_200px.png", "scene_conflict.png"):
            source = sb / name
            if source.is_file():
                shutil.copyfile(source, evidence / name)

    scenes = ["assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron", "assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron"]
    for tag in ("pad2", "pad8"):
        for index, scene in enumerate(scenes, 1):
            capture_player(player, sb / f"proj_{tag}", scene, sb / f"player_{tag}_s{index}",
                           evidence / f"player_{tag}_s{index}.log", evidence / f"P_s{index}_{tag}.png")

    fallback = sb / "proj_fallback"
    shutil.copytree(sb / "proj_pad8", fallback)
    pages = list((fallback / "Library/Cache/sprite-atlas").rglob("*.mcook"))
    if not pages: raise RuntimeError("no atlas page found for fallback test")
    for page in pages: page.unlink()
    log = evidence / "player_fallback_s1.log"
    capture_player(player, fallback, scenes[0], sb / "player_fallback_s1", log, evidence / "P_s1_fallback.png")
    require_fallback(log)
    compare(evidence)

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--static", action="store_true", help="only check fixture and metadata")
    ap.add_argument("--bin-dir", type=pathlib.Path, help="frozen release binary directory")
    ap.add_argument("--evidence-dir", type=pathlib.Path, help="new directory under tmp/docs-artifacts")
    args = ap.parse_args(); static_check()
    if args.static: return
    if not args.bin_dir or not args.evidence_dir: ap.error("--bin-dir and --evidence-dir are required")
    evidence = args.evidence_dir.resolve(); artifacts = (ROOT / "tmp/docs-artifacts").resolve()
    if evidence == artifacts or not evidence.is_relative_to(artifacts): raise ValueError("evidence directory must be below tmp/docs-artifacts")
    evidence = filesystem_path(evidence)
    evidence.mkdir(parents=True, exist_ok=False)
    bindir = args.bin_dir.resolve(); suffix = ".exe" if sys.platform == "win32" else ""
    editor, player = (bindir / (name + suffix) for name in ("me-editor", "me-player"))
    for binary in (editor, player):
        print(f"candidate {binary}: sha256={hashlib.sha256(binary.read_bytes()).hexdigest()}")
    sb = evidence / "sandbox"
    sb.mkdir()
    try:
        verify_matrix(sb, evidence, editor, player)
    finally:
        shutil.rmtree(sb)

if __name__ == "__main__":
    try: main()
    except (AssertionError, OSError, ValueError, RuntimeError, subprocess.SubprocessError) as exc:
        print(f"SPRITE_SHAPE_2D_FAILED: {exc}", file=sys.stderr); sys.exit(1)
