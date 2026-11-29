# MEngine v2 Samples (`samples-v2/`)

Native MEngine v2 benchmark scenes using `.meta` GUID sidecars, `.mscene.ron` / `.mscene.bin` scenes, and content-addressed `.mengine/cache/*.mcook` (BC7/BC5 + `rkyv` + `zstd`) cooking via `me-cli`.

## Included Benchmark Scene

### `orca-suntemple/` — UE4 Sun Temple (Epic Games / NVIDIA ORCA)
- **Source & License**: Epic Games' Unreal Engine 4 Sun Temple distributed through NVIDIA Open Research Content Archive (ORCA) under Creative Commons CC-BY 4.0. All original `.glb` meshes (48 meshes, 606,376 triangles), PBR texture sets (148 textures), and `.meta` GUID sidecars are preserved directly from `v1-archive`.
- **Cook & Benchmark**:
  ```powershell
  cargo run --release -p me-cli -- cook samples-v2/orca-suntemple
  cargo run --release -p me-cli -- bench --scene samples-v2/orca-suntemple --out tmp/docs-artifacts/M5/m5_bench.json
  ```

### Optional: Restoring Amazon Lumberyard Bistro (270 MB, 4.2M triangles) from `v1-archive`
To keep the default checkout lightweight, Amazon Lumberyard Bistro (NVIDIA ORCA CC-BY 4.0) remains archived in Git tag `v1-archive` and can be materialized locally on demand:
```powershell
git archive v1-archive samples/orca-bistro/Assets/Models samples/orca-bistro/Assets/Textures | tar -x -C tmp/
```
