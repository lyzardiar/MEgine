# RuleTile Variant acceptance project

This directory is a project root; scene paths refer to `assets/Tiles/...` and fixed supplied `assets/Textures/VariantSwatches.png` with GUID `4d8e4a35-4323-52b0-ae64-742038bf3b01`. The texture, its sidecar and `assets/Atlases/VariantSwatches.spriteatlas.ron` and sidecar are owned by the parallel swatch task and must be staged here before use. Do not substitute the synthetic mock used to test the isolation script.

`Main` contains the five RV-01 cells. `Seam` adds a distant `(32,0)` cell for dirty-chunk revision controls. `BaseOnly` contains only base TileRefs. `Predicates` uses separate east-neighbor predicate rows; the Main scene supplies the A/V/V2 family comparison. `truth.json` and `inputs.json` define the intended observations and mutation sequence; absolute revision counters must be captured from the engine, while equality and changed-chunk relationships are the assertions.

`tools/prepare_cases.py --source <complete staged project> --output tmp/docs-artifacts/tilemap-rule-tile-variant/<new directory> --case <case> ...` copies a project per case and records file hashes. For `atlas-missing-page`, first publish the actual atlas page into the staged source and supply its project-relative name using `--page-relative`. `atlas-repage` alters the atlas packing input; the caller must actually Cook and publish a page before checking its output. Original RuleTile §4 assets are copied from the repository into each isolated project at their original relative paths.

Outputs, logs and generated fault projects belong under `tmp/docs-artifacts/`. `assets_manifest.json` lists local asset/sidecar pairs and the required external assets; it does not assert a runtime or Cook result.
