# MEngine v2 Samples (`samples-v2/`)

Native MEngine v2 AAA benchmark scenes using `.meta` GUID sidecars, full PBR `.mmat` manifests (Albedo + Normal + ORM + Emissive + Alpha Cutout + Double-Sided), equirectangular HDRI IBL, `.mscene` lighting/camera presets, and content-addressed `.mengine/cache/*.mcook` cooking via `me-asset` / `me-cli`.

## Included Benchmark Scenes

### 1. `orca-suntemple/` — UE4 Sun Temple (Epic Games / NVIDIA ORCA, CC-BY 4.0)
- **Scale**: 48 `.glb` meshes (606,376 triangles), 48 PBR `.mmat` sets (Albedo / Normal / ORM / Emissive), 19 dynamic firepit PointLights, `kloofendal_48d_partly_cloudy_puresky_2k.hdr` IBL.
- **Presets in `me-editor`**:
  - `File -> Open Sample: Sun Temple (Interior)` (`assets/scenes/Main.mscene`) — Rotunda interior with Winged Victory metallic statue & sunlit arch shadows
  - `File -> Open Sample: Sun Temple (Exterior)` (`assets/scenes/Exterior.mscene`) — Ocean balcony exterior
- **Headless Capture**:
  ```powershell
  cargo run -p me-editor -- --capture-editor tmp/docs-artifacts/v2-orca-review/suntemple-interior.png --suntemple --viewport-only --width 1280 --height 720
  ```

### 2. `orca-bistro/` — Amazon Lumberyard Bistro (NVIDIA ORCA, CC-BY 4.0)
- **Scale**: 254 `.glb` meshes (4,209,000 triangles), 254 Spec-Gloss→Metal-Rough PBR `.mmat` sets (230 unique Albedo, 119 Normal, 108 ORM, 10 Emissive), 60 dynamic street & cafe PointLights, HDRI IBL.
- **Presets in `me-editor`**:
  - `File -> Open Sample: Bistro (Daylight)` (`assets/scenes/Main.mscene`) — Crisp Parisian afternoon sunlight
  - `File -> Open Sample: Bistro (Night)` (`assets/scenes/Night.mscene`) — Warm Parisian night street & cafe glow
- **Headless Capture**:
  ```powershell
  cargo run -p me-editor -- --capture-editor tmp/docs-artifacts/v2-orca-review/bistro-day.png --bistro --viewport-only --width 1280 --height 720
  cargo run -p me-editor -- --capture-editor tmp/docs-artifacts/v2-orca-review/bistro-night.png --bistro-night --viewport-only --width 1280 --height 720
  ```
