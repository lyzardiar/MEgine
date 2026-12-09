"""Prepare a disposable RawImage project and replay it through existing headless hosts."""

import argparse
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MATERIAL = ROOT / "assets/canvas-raw-image"
GUID = "(112,213,184,19,64,111,76,169,157,1,66,129,91,153,201,"
BLACK = "000000FF"
FULL = (
    "FF0000FF 00FF00FF 0000FFFF FFFF00FF",
    "FF00FFFF 00FFFFFF FFFFFFFF FF8000FF",
    "8000FFFF 0080FFFF 80FF00FF FF0080FF",
    "408000FF 804000FF 004080FF BCBCBCFF",
)


def rect(x, y, width, height, rotation=0):
    return (f"rect_transform:Some((anchor_min:(0,1),anchor_max:(0,1),pivot:(0,1),"
            f"anchored_position:({x},{-y}),size_delta:({width},{height}),rotation_degrees:{rotation}))")


def node(number, name, parent, *fields):
    parent = "None" if parent is None else f"Some({parent})"
    return (f'(stable_id:{number},name:"{name}",tag:"",parent_id:{parent},sibling_index:{number},'
            f'translation:(0,0,0),rotation:(0,0,0,1),scale:(1,1,1),{",".join(fields)})')


def raw(path="assets/raw-image.png", guid=f"Some(({GUID}17)))", uv="0,0,1,1", tint="1,1,1,1", raycast="true"):
    return f'ui_raw_image:Some((texture:(guid:{guid},path:"{path}"),uv_rect:({uv}),tint:({tint}),raycast_target:{raycast}))'


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def prepare(project):
    for name in ("raw-image.png", "mask.png"):
        for suffix in ("", ".meta"):
            target = project / "assets" / (name + suffix)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(MATERIAL / (name + suffix), target)
    for name, last in (("decoy", 16), ("closed", 17), ("prefab", 18), ("override", 19)):
        source = "mask.png" if name == "decoy" else "raw-image.png"
        shutil.copyfile(MATERIAL / source, project / f"assets/{name}.png")
        write(project / f"assets/{name}.png.meta",
              (MATERIAL / "raw-image.png.meta").read_text(encoding="utf-8").replace("201, 17", f"200, {last}"))
    camera = node(1, "Camera", None,
                  "camera:Some((projection:Orthographic,orthographic_size:0.9,fov_y_degrees:60,"
                  "near:0.01,far:100,clear_flags:SolidColor,clear_color:(0,0,0,1),active:true))"
                  ).replace("translation:(0,0,0)", "translation:(0,0,10)")
    canvas = node(2, "Canvas", None, rect(0, 0, 320, 180),
                  "ui_canvas:Some((render_mode:ScreenSpaceOverlay,camera_binding:Entity(1)))",
                  "canvas_scaler:Some((scale_mode:ScaleWithScreenSize,reference_resolution:(320,180)))")
    under = node(3, "Under", 2, rect(40, 32, 64, 64), "ui_image:Some((color:(0,0,0,1)))")
    group = "ui_canvas_group:Some((alpha:0.5))"
    tint = "0.25,1,0.5,0.5"
    local = "0.25,0.5,0.5,0.5"
    clip = node(4, "Clip", 2, rect(48, 40, 48, 48), "ui_rect_mask_2d:Some(())")
    mask = node(5, "Mask", 4, rect(-8, -8, 64, 64),
                f'ui_image:Some((sprite_guid:Some(({GUID}18))),sprite_path:"assets/mask.png",raycast_target:false))',
                "ui_mask:Some((alpha_cutoff:0.5,show_mask_graphic:false))")
    prefab_path = "assets/Raw.prefab.ron"
    prefab_guid = "((49,141,200,66,156,53,85,233,166,60,246,110,151,248,93,55))"
    prefab_image = raw("assets/prefab.png", "None")
    write(project / prefab_path, '(schema_version:69,name:"RawPrefab",entities:['
          + node(10, "Raw", None, rect(40, 32, 64, 64), prefab_image) + "])")
    write(project / f"{prefab_path}.meta", f"(schema_version:2,guid:{prefab_guid},importer:Prefab)")
    prefab_link = f'prefab_link:Some((source:(guid:Some({prefab_guid}),path:"{prefab_path}"),'
    cases = {
        "full": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw())],
        "local": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw(uv=local))],
        "tint": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw(uv=local, tint=tint), group)],
        "none": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw("", "None", local, tint), group)],
        "clip": [under, node(4, "Scroll", 2, rect(56, 32, 48, 64),
                      "ui_scroll_rect:Some((viewport:Entity(5),content:Entity(6),horizontal:false,vertical:true,movement_type:Clamped,normalized_position:(0,1)))"),
                 node(5, "Viewport", 4, rect(0, 0, 48, 64), "ui_rect_mask_2d:Some(())"),
                 node(6, "Content", 5, rect(0, 0, 48, 96)),
                 node(7, "Raw", 6, rect(-16, 0, 64, 64), raw())],
        "soft": [node(4, "Clip", 2, rect(40, 32, 64, 48), "ui_rect_mask_2d:Some((softness:(9,0)))"),
                 node(6, "Raw", 4, rect(0, 0, 64, 64), raw("", "None"))],
        "missing": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw("assets/a-very-long-folder/missing-texture.png", "None", local, tint), group),
                    node(7, "TextureSource", 2, rect(400, 0, 64, 64), raw(raycast="false"))],
        "wrong-type": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw("assets/mask.png", "None"))],
        "renamed": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw("assets/decoy.png"))],
        "wrong-guid": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw(guid=f"Some(({GUID}99)))"))],
        "rotated": [node(6, "Raw", 2, rect(104, 96, 64, 64, 180), raw())],
        "project-camera": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw())],
        "project-world": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw())],
        "bad-uv": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw(uv="0.5,0,1,1"))],
        "closed": [node(6, "Raw", 2, rect(40, 32, 64, 64), raw("assets/closed.png", "None"))],
        "prefab-dependency": [
            node(6, "Raw", 2, rect(40, 32, 64, 64), prefab_image,
                 prefab_link + "instance_root_id:6,source_entity_id:10))"),
            node(7, "Override", 2, rect(120, 32, 64, 64), raw("assets/override.png", "None", local, tint),
                 prefab_link + 'instance_root_id:7,source_entity_id:10,overridden_fields:["name","rect_transform.anchored_position","ui_raw_image.texture","ui_raw_image.uv_rect"]))'),
        ],
    }
    for name, image, extra in (
        ("mask", raw(), ()), ("mask-alpha", raw(uv="0.75,0,0.25,0.25"), ()),
        ("mask-transparent", raw(tint="1,1,1,0"), ()), ("mask-raycast-off", raw(raycast="false"), ()),
        ("mask-group-off", raw(), ("ui_canvas_group:Some((blocks_raycasts:false))",)),
    ):
        cases[name] = [under, clip, mask, node(6, "Raw", 5, rect(0, 0, 64, 64), image, *extra)]
    scene_rows = []
    for index, (name, nodes) in enumerate(cases.items(), 1):
        scene = f"assets/scenes/{name}.mscene.ron"
        guid = f"((92,124,120,28,153,97,69,71,151,122,15,13,20,57,9,{index}))"
        scene_canvas = canvas
        if name == "project-camera":
            scene_canvas = canvas.replace("ScreenSpaceOverlay", "ScreenSpaceCamera")
        if name == "project-world":
            scene_canvas = (canvas.replace("ScreenSpaceOverlay", "WorldSpace")
                            .replace("translation:(0,0,0)", "translation:(-1.6,0.9,0)"))
        write(project / scene, f'(schema_version:69,name:"{name}",entities:[\n' +
              ",\n".join([camera, scene_canvas, *nodes]) + "\n])\n")
        write(project / f"{scene}.meta", f"(schema_version:2,guid:{guid},importer:Scene)\n")
        enabled = str(name not in {"missing", "wrong-type", "wrong-guid", "bad-uv", "closed"}).lower()
        scene_rows.append(f'(guid:{guid},path:"{scene}",enabled:{enabled})')
    write(project / "meproject.ron", '(schema_version:1,name:"Canvas RawImage",engine_version:"2.0.0-alpha.0",'
          'startup_scene:"assets/scenes/full.mscene.ron",scenes:Some([' + ",".join(scene_rows) + "]))")
    write(project / "idle.ron", "CameraStackProbe(frames:[()])\n")
    return cases


def check_frame(path, case, scale):
    from PIL import Image
    with Image.open(path) as source:
        image = source.convert("RGBA")
    assert image.size == (320 * scale, 180 * scale), image.size
    full = [(x, y, value) for y, row in zip((40, 56, 72, 88), FULL)
            for x, value in zip((48, 64, 80, 96), row.split())]
    probes = {
        "full": full, "renamed": full, "bad-uv": full, "project-camera": full, "project-world": full,
        "rotated": [(144 - x, 128 - y, value) for x, y, value in full],
        "local": [(56, 48, "00FF00FF"), (88, 48, "0000FFFF"), (56, 80, "00FFFFFF"), (88, 80, "FFFFFFFF")],
        "tint": [(88, 80, "478963FF")], "recovered": [(88, 80, "478963FF")],
        "none": [(56, 48, "478963FF"), (88, 80, "478963FF")],
        "clip": [(55, 40, BLACK), (56, 40, "00FF00FF"), (64, 40, "00FF00FF"), (80, 40, "0000FFFF")],
        "clip-scroll": [(55, 40, BLACK), (64, 40, "0080FFFF"), (80, 40, "80FF00FF"), (64, 72, BLACK)],
        "soft": [(44, 56, "BCBCBCFF" if scale == 1 else "B7B7B7FF")],
    }
    if case.startswith("mask"):
        center = {"mask-alpha": "BCBCBCFF", "mask-transparent": BLACK}.get(case, "FFFFFFFF")
        probes[case] = [(80, 56, center), (64, 56, BLACK), (44, 56, BLACK)]
    if case in ("missing", "wrong-type", "wrong-guid"):
        colors = {image.getpixel((x * scale, y * scale)) for x in range(44, 103, 4) for y in range(36, 92, 4)}
        assert len(colors) == 2, (case, colors)
        return 1
    for x, y, expected in probes.get(case, ()):
        actual = image.getpixel((x * scale, y * scale))
        assert all(abs(a - b) <= 1 for a, b in zip(actual, bytes.fromhex(expected))), (case, scale, x, y, actual, expected)
    return len(probes.get(case, ()))


def run(command, log, expected=0):
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("wb") as stream:
        status = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT, check=False).returncode
    assert (status == 0) == (expected == 0), (status, log)


def verify_package(cli, output, project):
    package = output / "package"
    run([cli, "build", project, "--target", "windows", "--out", package], output / "package.log")
    packaged = package / "Library/RawImage"
    index = (packaged / "index.ron").read_text(encoding="utf-8")
    assert len(list(packaged.glob("*.mcook"))) == 3
    assert all(index.count(f"assets/{name}.png") == 1 for name in ("raw-image", "prefab", "override"))
    assert all(name not in index for name in ("decoy.png", "closed.png"))
    for name in ("raw-image", "prefab", "override", "closed", "decoy"):
        assert not (package / f"assets/{name}.png").exists()
    for case in ("missing", "wrong-type", "bad-uv", "bad-sidecar"):
        invalid = output / "invalid" / case
        prepare(invalid)
        manifest = invalid / "meproject.ron"
        selected = "full" if case == "bad-sidecar" else case
        relative = f"assets/scenes/{selected}.mscene.ron"
        guid = (invalid / f"{relative}.meta").read_text(encoding="utf-8").split("guid:", 1)[1].split(",importer", 1)[0]
        write(manifest, '(schema_version:1,name:"Invalid RawImage",engine_version:"2.0.0-alpha.0",'
              f'startup_scene:"{relative}",scenes:Some([(guid:{guid},path:"{relative}",enabled:true)]))')
        if case == "bad-sidecar":
            write(invalid / "assets/raw-image.png.meta", "(malformed)")
        run([cli, "build", invalid, "--target", "windows", "--out", output / "rejected" / case],
            output / "invalid" / f"{case}.log", expected=1)
        assert "ui_raw_image" in (output / "invalid" / f"{case}.log").read_text(encoding="utf-8")
    print("Cook checked three unique payloads and four rejected inputs")
    return package


def check_pointer(folder, route, case):
    if route == "editor":
        rows = json.loads((folder / "host.json").read_text(encoding="utf-8"))["events"][0]["pointer"]
    else:
        prefix = "Canvas stack: "
        line = next(line for line in (folder / "host.log").read_text(encoding="utf-8").splitlines() if line.startswith(prefix))
        rows = json.loads(line[len(prefix):])["pointer"]
    hits = [(event["hit"] or {}).get("name") for event in rows if event["action"] == "Press(Left)"]
    center = "Under" if case in ("mask-raycast-off", "mask-group-off") else "Raw"
    assert hits == [center, "Under", "Under"], (case, route, hits)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "tmp/docs-artifacts/task_e1b0295a")
    parser.add_argument("--editor", type=Path)
    parser.add_argument("--player", type=Path)
    parser.add_argument("--cli", type=Path)
    parser.add_argument("--project", type=Path, help="Existing source or isolated cooked project")
    parser.add_argument("--case", action="append")
    parser.add_argument("--scale", type=int, choices=(1, 2), default=1)
    args = parser.parse_args()
    output = args.out.resolve()
    project = args.project.resolve() if args.project else output / "source"
    cases = prepare(project) if args.project is None else None
    if args.cli:
        verify_package(args.cli.resolve(), output, project)
    if not args.editor and not args.player:
        print(f"Prepared {len(cases or ())} scenes at {project}")
        return
    width, height = str(320 * args.scale), str(180 * args.scale)
    ran = probes = 0
    for case in args.case or ((*cases, "clip-scroll", "recovered") if cases else ("full", "local", "mask")):
        cooked = (project / "build-manifest.ron").is_file()
        source = {"clip-scroll": "clip", "recovered": "missing"}.get(case, case)
        scene = f"assets/scenes/{source}.mscene.{'bin' if cooked else 'ron'}"
        replay = output / f"replay-{case}-{args.scale}x.ron"
        events = []
        if case.startswith("mask"):
            for x in (80, 64, 44):
                point = f"{x * args.scale + 0.5},{56 * args.scale + 0.5}"
                events.extend((f"Press({point})", f"Release({point})"))
        if case == "clip-scroll":
            events.append(f"Wheel({64 * args.scale + 0.5},{40 * args.scale + 0.5},0,-2)")
            for x, y in ((64, 40), (55, 40), (64, 72)):
                point = f"{x * args.scale + 0.5},{y * args.scale + 0.5}"
                events.extend((f"Press({point})", f"Release({point})"))
        frames = '(input:"[' + ",".join(events) + ']")'
        if case == "recovered":
            frames = '(),(before:[RawImageTextureFrom("Raw","TextureSource")])'
        write(replay, f'CameraStackProbe(frames:[{frames}])\n')
        for route, host in (("editor", args.editor), ("player", args.player)):
            if host is None:
                continue
            folder = output / route / f"{case}-{args.scale}x"
            folder.mkdir(parents=True, exist_ok=True)
            frame = folder / "frame.png"
            if route == "editor":
                command = ["--nographics", "--capture-canvas-raw-image", "game", project, scene,
                           width, height, replay, folder]
            else:
                command = ["--project", project, "--scene", scene, "--width", width, "--height", height,
                           "--frames", "0", "--headless-capture", frame, "--frame-debug-capture", folder / "debug",
                           "--no-gpu-timestamps", "--canvas-event-script", replay]
            run([host.resolve(), *command], folder / "host.log")
            probes += check_frame(frame, case, args.scale)
            if events:
                check_pointer(folder, route, case)
            ran += 1
    print(f"Captured {ran} frames, checked {probes} pixels")


if __name__ == "__main__":
    main()
