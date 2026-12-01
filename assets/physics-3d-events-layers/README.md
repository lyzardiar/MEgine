# Four-track 3D physics verification

The scene uses authored built-in primitive meshes and stable scene record IDs. Run from the root of the fixed candidate checkout with its Editor and Player binaries.

```powershell
python assets/physics-3d-events-layers/verify.py --editor .\target\release\me-editor.exe --player .\target\release\me-player.exe
```

Add `--capture` to render both Game views at 1280×720 and compare PNG channels numerically. This optional pass uses Pillow and defaults to a maximum channel delta of 2. Every run gets its own directory under `tmp/docs-artifacts/testing-batches/physics-3d-events-layers`. The comparison receipt records the Git revision, SHA-256 of both executables, fixture, sidecar and runner, per-frame errors, and log paths.

## Direct commands

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/physics-3d-events-layers/manual-01'
.\target\release\me-editor.exe --nographics --verify-physics-3d $proof
foreach ($frame in 0, 30, 60) {
    .\target\release\me-player.exe --nographics --verify-physics-3d $proof --project "$proof/project" --scene assets/physics-3d-events-layers/scenes/Main.mscene.ron --frames $frame
}
```

The Editor adds capture with `--physics-3d-capture`. The Player adds capture with `--headless-capture "$proof/player-f$frame.png"`. For paired capture use the runner so it computes and records the numeric comparison.

Both entry points belong before normal option handling. The Editor calls `headless_physics_3d::run_if_requested(&args)` with `Vec<String>`. The Player calls `physics_3d_capture::run_if_requested(&args)` with the `Vec<OsString>` from `args_os().skip(1)`. Both return `Option<Result<(), String>>`. Route `Some(Err)` to a nonzero process exit. Play entry and Player application construction must complete the runtime's zero-step registration before these commands sample F0. The commands assert that contract through production scene load and host initialization.

## Expected tracks

| Track | Bodies | Colliders | Main assertions |
| --- | ---: | ---: | --- |
| A, X = −6 | 2 | 3 | Trigger enter, trigger exit, floor collision. The F0 down ray excludes the sphere and hits floor at 4.00 or sensor at 1.60. |
| B, X = −2 | 3 | 3 | Zero events on the rejecting platform, one contact at the lower catch floor. Reciprocal repair catches the crate on the upper platform. |
| C, X = +2 | 2 | 2 | One gate collision before F45. Inject sleeping state at F45, clear the gate mask, then assert wake, descent and one exit on F46. |
| D, X = +6 | 2 | 3 | Independent zone emits Enter at F1. Despawn the front wall at F45, assert Exit on F46 and ray TOI change from 2.60 to 6.60. |

The individual archive records prescribe **9 bodies and 11 colliders at F0** and **8 bodies and 10 colliders after the F45 deletion**. These counts supersede the aggregate 7/6 rigid-body numbers in the system table. The sensor entities on A and D each contribute one collider. Scene models and marker rails contribute zero physics handles.

`editor-receipt.json` records the actual first event steps. The mutated run checks F90 terminal positions, stale Rapier handles and Stop restoration. The separate unmutated Editor and Player runs compare exact event signatures and order at F0/F30/F60. Position error and quaternion distance, allowing equivalent quaternion signs, are each limited to 1e-5.

## Coverage

- P3D-01/02/03/06/07/09 use Inspector authoring assertions, runtime creation/attachment invariants, one-way layer repair and archive checks.
- P3D-04/05/07/10 assert sensor behavior, Layer 31, invalid geometry and scaling, the signed parent transform, Scene outline filtering and deduplicated warnings. Optional capture checks that enabling 3D outlines leaves Game pixels unchanged within the channel tolerance.
- P3D-08 covers mask heat change, actor and collider removal, rigid body detachment, reclassification and cleanup. P3D-11 covers Play/Pause/Step/Stop and cross-host results.
- P3D-12 covers the 200 px layout through the authored UI verifier, MSCENE03–08 archives and the old PBR RON sample. Optional capture adds the PBR Game draw check.
- Native visual review covers badge legibility, actual pointer picking and gizmo drag, mixed-DPI window breakpoints and old PBR image/performance checks.
