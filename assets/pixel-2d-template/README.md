# Pixel 2D Template

Open [Main.mscene.ron](scenes/Main.mscene.ron) from the repository to inspect the 10-entity sample. `MainCamera` uses a 320 × 180 reference target at 32 pixels per unit. The world has tiled hills and ground, a nine-sliced shrine with a child gem, and a knight. The top-left HUD uses a 280 × 48 Screen Space Overlay at constant pixel size.

The four original RGBA8 sprites use integer pixel coordinates, binary alpha, and Nearest/sRGB import settings.

| Source | Size | Fixed source GUID suffix | Sprite regions |
| --- | --- | --- | --- |
| `scenes/Main.mscene.ron` | — | 0 | — |
| `Textures/px_sky_hills.png` | 64 × 32 | 1 | `FarHills` (slice 1), `GroundPlatform` (slice 2) |
| `Textures/px_hero_knight.png` | 24 × 24 | 2 | Single |
| `Textures/px_coin_gem.png` | 16 × 16 | 3 | Single |
| `Textures/px_hud_frame.png` | 16 × 16 | 4 | Single, 4 px border on all sides |

Copy the five assets with their v2 `.meta` sidecars. The scaffold maps the scene to `assets/scenes/Main.mscene.ron` and each PNG to `assets/textures/<filename>.png`. Use the new per-project GUIDs and destination paths for all five world sprite references and the HUD frame image. Keep the two sub-sprite IDs when rewriting.

The fixed-candidate Editor and Player checks use §2.3 of the [Pixel 2D specification](../../docs/designs/native-hub-extra-templates.md) at 1280 × 720 (4×) and 1024 × 768 (3×, centered with black margins).
