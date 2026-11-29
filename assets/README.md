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
  - `File -> Open Sample Scene -> ORCA Bistro (Daylight)` (`assets/orca-bistro/scenes/Main.mscene`) — Crisp Parisian afternoon sunlight
  - `File -> Open Sample Scene -> ORCA Bistro (Night)` (`assets/orca-bistro/scenes/Night.mscene`) — Warm Parisian night street & cafe glow
- **Headless Capture**:
  ```powershell
  cargo run -p me-editor -- --capture-editor tmp/docs-artifacts/v2-orca-review/bistro-day.png --bistro --viewport-only --width 1280 --height 720
  cargo run -p me-editor -- --capture-editor tmp/docs-artifacts/v2-orca-review/bistro-night.png --bistro-night --viewport-only --width 1280 --height 720
  ```

### 3. `pbr-showcase/` — Khronos PBR Showcase & Calibration Studio (Khronos Sample Assets + Poly Haven CC0)
- **Scale**: `DamagedHelmet`, 6-material `FlightHelmet` (with transparent Fresnel glass visor), `AntiqueCamera`, `BoomBox`, `WaterBottle`, `Lantern`, and a 5×7 Gold/Chrome/Copper/Cobalt/Crimson Metallic-Roughness GGX calibration sphere matrix, paired with `royal_esplanade_2k.hdr` and `studio_small_09_2k.hdr` IBL.
- **Presets in `me-editor`**:
  - `File -> Open Sample Scene -> PBR Showcase (Gallery)` (`assets/pbr-showcase/scenes/Main.mscene`)
  - `File -> Open Sample Scene -> PBR Showcase (Calibration)` (`assets/pbr-showcase/scenes/Calibration.mscene`)
- **Headless Capture**:
  ```powershell
  cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/demos-pbr-forest/pbr-gallery.png --pbr-showcase --viewport-only --width 1280 --height 720
  cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/demos-pbr-forest/pbr-calibration.png --pbr-calibration --viewport-only --width 1280 --height 720
  ```

### 4. `pine-forest/` — Next-Gen Photogrammetry Pine Forest (Poly Haven CC0 Pine Forest Collection)
- **Scale**: Sculpted forest valley & rocky trail terrain, transparent reflective forest brook, 20 towering old-growth pine trunks with high bough crowns, 46 photoscanned fir/pine/broadleaf trees, mossy boulders, fallen logs, tree stumps, double-sided alpha-cutout ferns/grass/shrubs, real 2K forest HDRI IBL, Depth SSAO, Dual-Kawase Bloom, AgX tonemapping, and atmospheric forest mist.
- **Presets in `me-editor`**:
  - `File -> Open Sample Scene -> Pine Forest (Golden Morning)` (`assets/pine-forest/scenes/Main.mscene`) — Sunlit forest trail, creek & golden morning haze
  - `File -> Open Sample Scene -> Pine Forest (Misty Twilight)` (`assets/pine-forest/scenes/Misty.mscene`) — Deep twilight pine mist with 8-slot shadow-casting trail lanterns & fireflies
- **Headless Capture**:
  ```powershell
  cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/demos-pbr-forest/forest-morning.png --forest --viewport-only --width 1280 --height 720
  cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/demos-pbr-forest/forest-misty.png --forest-misty --viewport-only --width 1280 --height 720
  ```
