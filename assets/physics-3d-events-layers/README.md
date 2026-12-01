# Four-track 3D physics verification

The scene uses authored built-in primitive meshes and stable scene record IDs. Run from the root of the fixed candidate checkout with its Editor and Player binaries.

```powershell
python -B assets/physics-3d-events-layers/verify.py --editor .\target\release\me-editor.exe --player .\target\release\me-player.exe --capture
```

The optional `--capture` flag renders both Game views at 1280×720 and compares PNG channels numerically. It uses Pillow and defaults to a maximum channel delta of 2. Every run gets its own directory under `tmp/docs-artifacts/testing-batches/physics-3d-events-layers`. The comparison receipt records the Git revision, SHA-256 of both executables, fixture, sidecar and runner, per-frame errors and log paths. Run `python -B assets/physics-3d-events-layers/verify.py --self-test` to exercise the comparator with synthetic reports.

## Direct commands

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/physics-3d-events-layers/manual-01'
.\target\release\me-editor.exe --nographics --verify-physics-3d $proof
foreach ($frame in 0, 30, 60) {
    .\target\release\me-player.exe --nographics --verify-physics-3d $proof --project "$proof/project" --scene assets/physics-3d-events-layers/scenes/Main.mscene.ron --frames $frame
}
foreach ($frame in 46, 90) {
    .\target\release\me-player.exe --nographics --verify-physics-3d $proof --project "$proof/project" --scene assets/physics-3d-events-layers/scenes/Main.mscene.ron --frames $frame --physics-3d-mutate
}
```

The Editor adds capture with `--physics-3d-capture`. The Player adds capture with `--headless-capture "$proof/player-f$frame.png"` or `--headless-capture "$proof/player-mutated-f$frame.png"` for the corresponding branch.

Both entry points run in the background and report assertion failures with a nonzero exit code. They use production scene loading and Play entry, including zero-step registration before sampling F0. The shared replay clears the gate mask and despawns the wall at the end of F45 and verifies the next fixed step for both hosts.

## Expected tracks

| Track | Bodies | Colliders | Main assertions |
| --- | ---: | ---: | --- |
| A, X = −6 | 2 | 3 | Trigger enter, trigger exit, floor collision. The F0 down ray excludes the sphere and hits floor at 4.00 or sensor at 1.60. |
| B, X = −2 | 3 | 3 | Zero events on the rejecting platform, one contact at the lower catch floor. Reciprocal repair catches the crate on the upper platform. |
| C, X = +2 | 2 | 2 | One gate collision before F45. Clear the gate mask at F45 and assert the box is awake and descending with one exit on F46. |
| D, X = +6 | 2 | 3 | Independent zone emits Enter at F1. Despawn the front wall at F45, assert Exit on F46 and ray TOI change from 2.60 to 6.60. |

The individual archive records prescribe **9 bodies and 11 colliders at F0** and **8 bodies and 10 colliders after the F45 deletion**. These counts supersede the aggregate 7/6 rigid-body numbers in the system table. The sensor entities on A and D each contribute one collider. Scene models and marker rails contribute zero physics handles.

`editor-receipt.json` indexes the checks and frame files. The unmutated F0/F30/F60 and mutated F46/F90 reports contain poses, handle counts, ray hits and cumulative events in runtime order. The comparison requires identical ordered event payloads. Position error and quaternion distance, allowing equivalent quaternion signs, are limited to 1e-5. The Editor also verifies its F90 terminal positions and restores the authored scene and undo/redo history on Stop.

## Coverage

- Runtime checks cover actor and collider removal, rigid body detachment, sensor reclassification, reciprocal layer filtering and event retention across three fixed substeps in one frame.
- Archive checks cover RON and binary write/read, the original sidecar, Layer 31, undo/redo, MSCENE03–08 and the old PBR RON sample. Optional capture adds the PBR Game draw check.
- The Editor headless entry checks Inspector authoring, project settings, Layer 31 controls and the 200 px layout. The renderer tests check outlines and frozen Pass mapping. The visual acceptance task covers native interactions.
