#!/usr/bin/env python3
"""Author: MiYu. Generate and stage the fixed Prefab variant acceptance inputs."""
import argparse
import json
from pathlib import Path
from tempfile import mkdtemp
from uuid import NAMESPACE_URL, uuid5

ROOT = Path(__file__).resolve().parents[1]
PACK = Path("assets/prefab-variants")
SCENE = "scenes/SixInstances.mscene.ron"
TRUTH = "repros/pv-truth.json"
SOURCES = {name: f"Prefabs/{name}.prefab.ron" for name in ("B", "V1", "V2")}
VERSION = 33
SCENE_VERSION = 30
COLOR = "ui_image.color"
PLACEMENT = "rect_transform.anchored_position"
DIMS = [[1280, 720], [1024, 768]]
PALETTE = {name: [*rgb, 255] for name, rgb in zip("RGBYMC", (
    (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (255, 0, 255), (0, 255, 255),
))}
SLOTS = [
    dict(slot=name, source=source, members={str(n): (i + 1) * 100 + n - 10 for n in (10, 11, 12)},
         rect=[40 + 72 * i, 60, 40, 32], sample=[60 + 72 * i, 76])
    for i, (name, source) in enumerate(zip(("B0", "A1", "A2", "A3", "C1", "C2"), ("B", "V1", "V1", "V1", "V2", "V2")))
]


def guid(relative):
    return uuid5(NAMESPACE_URL, f"https://github.com/lyzardiar/MEgine/{(PACK / relative).as_posix()}")


def ron_guid(identity):
    return "((" + ", ".join(map(str, identity.bytes)) + "))"


def ron_color(code):
    return "(" + ", ".join(f"{value / 255:.1f}" for value in PALETTE[code]) + ")"


def source_ref(name, path=None):
    return f'(guid: Some({ron_guid(guid(SOURCES[name]))}), path: {json.dumps(path or (PACK / SOURCES[name]).as_posix())})'


def meta(relative, importer, identity=None):
    return f"(\n    schema_version: 2,\n    guid: {ron_guid(identity or guid(relative))},\n    importer: {importer},\n)\n"


def rect(x, y, w, h, stretch=False):
    anchor_min, anchor_max = ("(0.0, 0.0)", "(1.0, 1.0)") if stretch else ("(0.0, 1.0)", "(0.0, 1.0)")
    return f"rect_transform: Some((anchor_min: {anchor_min}, anchor_max: {anchor_max}, pivot: (0.0, 1.0), anchored_position: ({x:.1f}, {-y:.1f}), size_delta: ({w:.1f}, {h:.1f})))"


def entity(id, name, parent, sibling, *components, tag="", z=0, link=None):
    parent_ron = "None" if parent is None else f"Some({parent})"
    lines = [
        f'stable_id: {id}, name: "{name}", tag: "{tag}", parent_id: {parent_ron}, sibling_index: {sibling}',
        f"translation: (0.0, 0.0, {z:.1f}), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)",
        *components,
    ]
    if link is not None:
        source, root, member, keys = link
        lines.append(f"prefab_link: Some((source: {source_ref(source)}, instance_root_id: {root}, source_entity_id: {member}, overridden_fields: {json.dumps(keys)}))")
    return "        (\n" + "".join(f"            {line},\n" for line in lines) + "        ),\n"


def records(name, entities, version=VERSION):
    return f'(\n    schema_version: {version},\n    name: "{name}",\n    entities: [\n{"".join(entities)}    ],\n)\n'


def unit(color, slot=None, local_keys=()):
    source = slot["source"] if slot else None
    root, graphic, control = list(slot["members"].values()) if slot else (10, 11, 12)
    x, y, w, h = slot["rect"] if slot else (0, 0, 40, 32)
    tag = "VariantTwoGraphic" if source == "V2" else "BaseGraphic"
    order = (root // 100) - 1 if slot else 0
    return [
        entity(root, "VariantUnit", 2 if slot else None, order, rect(x, y, w, h), link=(source, root, 10, []) if slot else None),
        entity(graphic, "Graphic", root, 0, rect(0, 0, w, h),
               f"ui_image: Some((color: {ron_color(color)}, draw_mode: Simple, corner_radius: 0.0, raycast_target: false))",
               tag=tag, link=(source, root, 11, list(local_keys)) if slot else None),
        entity(control, "InternalControl", root, 1, rect(0, 0, w, h),
               f"ui_slider: Some((target_graphic: Entity({graphic})))", "ui_navigation: Some((mode: None))",
               link=(source, root, 12, []) if slot else None),
    ]


def variant(name, base="B", path=None, version=VERSION):
    key, value = (COLOR, ron_color("G")) if name == "V1" else ("tag", '"VariantTwoGraphic"')
    return (
        f'(\n    schema_version: {version},\n    name: "{name}",\n    base: {source_ref(base, path)},\n'
        f'    patches: [(source_entity_id: 11, fields: [(key: "{key}", op: Set({value}))])],\n)\n'
    )


def op(action, **arguments):
    return dict(action=action, **arguments)


def state(colors, sources, *, local=(), variant_color="G", **expectations):
    return dict(colors=list(colors), color_origin=sources.split(), local_color_overrides=list(local),
                variant_keys={"V1": [COLOR] if variant_color else [], "V2": ["tag"]},
                variant_color=variant_color, **expectations)


def step(id, operation, expected):
    return dict(id=id, operation=operation, expect=expected)


def truth():
    baseline = state("RGYGRM", "Base Variant Instance Variant Base Instance", local=["A2", "C2"])
    base_blue = state("BGYGBM", "Base Variant Instance Variant Base Instance", local=["A2", "C2"])
    reverted = state("BGGGBM", "Base Variant Variant Variant Base Instance", local=["C2"])
    applied = state("BYYYBM", "Base Variant Variant Variant Base Instance", local=["C2"], variant_color="Y")
    clean = state("BBBBBM", "Base Base Base Base Base Instance", local=["C2"], variant_color=None)
    missing = dict(applied, color_origin=None, variant_status="MissingAsset", apply_enabled=False, revert_enabled=False, instantiate_enabled=False)
    offline_edit = dict(missing, colors=list("BYYCBM"), local_color_overrides=["A3", "C2"])
    recovered = state("RYYCRM", "Base Variant Variant Instance Base Instance", local=["A3", "C2"], variant_color="Y")
    invalid = {
        "self-cycle": "PrefabVariantCycle", "two-cycle": "PrefabVariantCycle",
        "illegal-path": "InvalidAsset", "wrong-version": "UnsupportedVersion",
    }
    cases = {
        "PV-01": [step("baseline", op("open"), dict(baseline, check_identities=True))],
        "PV-02": [
            step("base-blue", op("edit_base_color", color="B"), base_blue),
            step("same-value", op("edit_base_color", color="G"), dict(base_blue, colors=list("GGYGGM"))),
            step("back-blue", op("edit_base_color", color="B"), base_blue),
        ],
        "PV-03": [
            step("revert-a2", op("revert_instance_field", slot="A2", member=11, field=COLOR), dict(reverted, history_delta=1, changed_assets=[])),
            step("undo", op("undo"), base_blue),
            step("redo", op("redo"), reverted),
            step("return-to-pv02", op("undo"), base_blue),
        ],
        "PV-04": [
            step("apply-a2", op("apply_instance_field", slot="A2", member=11, field=COLOR),
                 dict(applied, history_delta=1, changed_assets=["V1"], sidecars_unchanged=True, affected_slots=["A1", "A2", "A3"])),
            step("undo", op("undo"), base_blue),
            step("redo", op("redo"), applied),
            *[step(f"conflict-{asset.lower()}-{action}", op("external_edit_then_history", asset=asset, history=action),
                   dict(rejected=True, scene_unchanged=True, after_injection_assets_unchanged=True, history_delta=0))
              for asset in ("B", "V1") for action in ("undo", "redo")],
        ],
        "PV-05": [
            step("revert-v1", op("revert_variant_field", asset="V1", member=11, field=COLOR),
                 dict(clean, history_delta=1, changed_assets=["V1"], sidecars_unchanged=True, affected_slots=["A1", "A2", "A3"])),
            step("undo", op("undo"), applied),
            step("redo", op("redo"), clean),
        ],
        "PV-06": [
            step("missing", op("inject", fixture="missing"), missing),
            step("edit-while-missing", op("edit_instance_color", slot="A3", member=11, color="C"), offline_edit),
            step("foreign-guid", op("inject", fixture="foreign-guid"), dict(offline_edit, variant_status="GuidConflict", base_identity_conflict=True)),
            step("same-guid", op("restore_base", color="R"), dict(recovered, check_identities=True)),
        ],
        "PV-07": [
            *[step(mode, op("inject_and_cook", fixture=mode),
                   dict(diagnostic=diagnostic, preserves_materialization=True, cook_nonzero=True, published_files_unchanged=True,
                        author_files_unchanged_by_cook=True)) for mode, diagnostic in invalid.items()],
            step("variant-parent", op("inject_and_cook", fixture="variant-parent"),
                 dict(baseline, check_identities=True, affected_slots=["A1", "A2", "A3"], base_chain=["V2", "B"],
                      cook_nonzero=False, author_files_unchanged_by_cook=True)),
            step("old-prefab", op("regress", cases=["PF-AP-01", "PF-AP-02", "PF-AP-03", "PF-AP-04", "PF-AP-05", "PF-AP-06"]),
                 dict(passes=True, author_files_unchanged=True)),
        ],
        "PV-08": [
            step("no-source-package", op("cook_build_and_capture"), dict(recovered, sizes=DIMS, max_full_rgba_delta=0, empty_launch_cwd=True,
                  author_files_unchanged=True, absent_from_package=[path for rel in SOURCES.values() for path in ((PACK / rel).as_posix(), (PACK / (rel + ".meta")).as_posix())])),
        ],
    }
    return {
        "version": 1, "scene": (PACK / SCENE).as_posix(), "sizes": DIMS, "slot_order": [slot["slot"] for slot in SLOTS],
        "palette_rgba": PALETTE, "instances": SLOTS,
        "assets": {key: {"path": (PACK / path).as_posix(), "guid": str(guid(path))} for key, path in SOURCES.items()},
        "scene_guid": str(guid(SCENE)), "base_color": "R", "initial_variant_color": "G",
        "graphic": {"member": 11, "color_key": COLOR, "tags": {"B": "BaseGraphic", "V1": "BaseGraphic", "V2": "VariantTwoGraphic"}, "tag_origin": {"B": "Base", "V1": "Base", "V2": "Variant"}},
        "reference": {"member": 12, "field": "ui_slider.target_graphic", "destination_member": 11}, "root_placement_key": PLACEMENT,
        "checkpoints": {"PV-02": "open PV-01", "PV-03": "PV-02/back-blue", "PV-04": "PV-02/back-blue",
                        "PV-05": "PV-04/redo", "PV-06": "PV-04/redo", "PV-07": "fresh PV-01 per injection", "PV-08": "PV-06/same-guid"},
        "cases": cases,
    }


def fixture():
    camera = entity(1, "MainCamera", None, 0, "camera: Some((projection: Orthographic, orthographic_size: 5.0, fov_y_degrees: 60.0, near: 0.1, far: 100.0, clear_flags: SolidColor, clear_color: (0.0, 0.0, 0.0, 1.0), active: true))", z=10)
    canvas = entity(2, "Canvas", None, 1, rect(0, 0, 0, 0, stretch=True),
                    "ui_canvas: Some((render_mode: ScreenSpaceOverlay, scale_mode: ConstantPixelSize, scale_factor: 1.0, send_navigation_events: false))")
    instances = [record for slot, color in zip(SLOTS, "RGYGRM")
                 for record in unit(color, slot, [COLOR] if slot["slot"] in {"A2", "C2"} else [])]
    assets = {
        SOURCES["B"]: (records("B", unit("R")), "Prefab"),
        SOURCES["V1"]: (variant("V1"), "Prefab"),
        SOURCES["V2"]: (variant("V2"), "Prefab"),
        SCENE: (records("SixInstances", [camera, canvas, *instances], SCENE_VERSION), "Scene"),
        TRUTH: (json.dumps(truth(), indent=2) + "\n", "Raw"),
    }
    return {name: contents.encode() for path, (contents, importer) in assets.items()
            for name, contents in ((path, contents), (path + ".meta", meta(path, importer)))}


def write_files(directory, files):
    for name, data in files.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def stage(mode):
    parent = ROOT / "tmp/docs-artifacts/testing-batches/prefab-variants/task_948f92c3"
    parent.mkdir(parents=True, exist_ok=True)
    project = Path(mkdtemp(prefix=f"{mode}-", dir=parent))
    files = fixture()
    b, v1, v2 = (SOURCES[k] for k in ("B", "V1", "V2"))
    if mode in {"missing", "foreign-guid"}:
        if mode == "missing":
            del files[b], files[b + ".meta"]
        else:
            files[b] = records("B", unit("B")).encode()
            files[b + ".meta"] = meta(b, "Prefab", guid("Foreign.prefab.ron")).encode()
    elif mode == "self-cycle":
        files[v1] = variant("V1", "V1").encode()
    elif mode == "two-cycle":
        files[v1], files[v2] = variant("V1", "V2").encode(), variant("V2", "V1").encode()
    elif mode == "variant-parent":
        files[v1] = variant("V1", "V2").encode()
    elif mode == "illegal-path":
        files[v1] = variant("V1", path="../../outside.prefab.ron").replace(f"Some({ron_guid(guid(b))})", "None", 1).encode()
    elif mode == "wrong-version":
        files[v1] = variant("V1", version=999).encode()
    write_files(project / PACK, files)
    startup = (PACK / SCENE).as_posix()
    (project / "meproject.ron").write_bytes(
        f'(name: "Prefab Variant Fixture", engine_version: "2.0.0", startup_scene: "{startup}")\n'.encode()
    )
    print(project)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument("--write", action="store_true")
    modes.add_argument("--check", action="store_true")
    modes.add_argument("--stage", choices=("healthy", "missing", "foreign-guid", "self-cycle", "two-cycle", "variant-parent", "illegal-path", "wrong-version"))
    args = parser.parse_args()
    if args.stage:
        stage(args.stage)
        return
    files = fixture()
    if args.write:
        write_files(ROOT / PACK, files)
    else:
        mismatches = [name for name, data in files.items() if not (ROOT / PACK / name).is_file() or (ROOT / PACK / name).read_bytes() != data]
        if mismatches:
            parser.exit(1, "fixture mismatches: " + ", ".join(mismatches) + "\n")
    print(f"{len(files)} fixture files, {len(SLOTS)} slots, {len(truth()['cases'])} cases")


if __name__ == "__main__":
    main()
