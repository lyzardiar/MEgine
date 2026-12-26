# Sun Temple (NVIDIA ORCA / Epic Games)

MEgine renders the imported UE4 geometry with 48 PBR materials, nine firepit point lights, cascaded sun shadows, HDR image-based lighting, SSAO, bloom and AgX tone mapping.

Open the project from the repository root. Both applications start in the rotunda. The last command opens the exterior directly.

In File → Open, choose `scenes/Main.mscene` for the rotunda or `scenes/Exterior.mscene` for the courtyard. The old three-entity `Main.mscene.ron` is preserved as a compatibility fixture in `crates/me-scene/tests/fixtures/sun-temple-v2.ron`.

```powershell
.\target\debug\me-editor.exe --project assets\orca-suntemple
.\target\debug\me-player.exe --project assets\orca-suntemple
.\target\debug\me-editor.exe --mscene assets\orca-suntemple\scenes\Exterior.mscene
```

The interior keeps its authored sun direction. The exterior aligns the sun with the HDRI. Both scenes use sun intensity `5.5`, firepit intensity `10.0` with an `8.0` range, ambient intensity `0.50` and IBL intensity `0.85`. These values were tuned for MEgine. Only the glowing coals emit light in the firepit material set.
