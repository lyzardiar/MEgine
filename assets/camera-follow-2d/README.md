# Camera Follow 2D acceptance fixture

The flat Canvas 2D project uses the engine's meproject.ron manifest. Its scenes, scripts and original 64×32 reticle/ruler texture have fixed GUID sidecars. Follow scenes use 320×180 at 32 PPU. The standard orthographic resize scene exercises physical target sizing without a pixel camera.

Run from the repository root with Python 3.11+ and Pillow. Supply the two release binaries built from the same committed candidate worktree.

    python assets/camera-follow-2d/generate_fixtures.py --check
    python scripts/verify-camera-follow-2d.py --candidate . --editor target/release/me-editor.exe --player target/release/me-player.exe

The driver writes the candidate commit, binary SHA256s, commands and exit codes to summary.json. It also writes samples.csv, per-process JSON, pixel differences, images and raw logs under tmp/docs-artifacts/testing-batches/camera-follow-2d/<run-id>/. A failed assertion or command produces a nonzero exit.

Direct entry points for diagnosing CF-01 at F30:

    target/release/me-editor.exe --nographics --verify-camera-follow-2d tmp/docs-artifacts/testing-batches/camera-follow-2d/editor
    target/release/me-player.exe --project assets/camera-follow-2d --scene scenes/Case01_DeadZoneDamping.mscene.ron --width 1280 --height 720 --frames 30 --headless-capture tmp/docs-artifacts/testing-batches/camera-follow-2d/player_f30.png --camera-follow-report tmp/docs-artifacts/testing-batches/camera-follow-2d/player_f30.json

The Editor verification includes both CF-04 paths. The shared fixed-step script disables and reactivates the target in both hosts. The Editor also deletes through a SceneOp after F20 and undoes it before F31. CF-06 uses the real toolbar controls and a single SceneOp to seed the two damping axes for the authored undo-stack comparison.
