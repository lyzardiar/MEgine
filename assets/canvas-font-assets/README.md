# Canvas 字体验收主场景

项目入口为 `meproject.ron`，启动场景为 `assets/scenes/Main.mscene.ron`。场景 GUID 为 `fbdb669b-1b4c-475d-a450-0f5e80ee87a0`，侧车 schema 为 2。画布为 Screen Space Overlay，Constant Pixel Size 的缩放为 1，DPI 1 下分别填满 1280×720 和 1024×768。下表使用以左上角为原点的目标坐标。背景为 `#141820`，正文为 `#FFFFFF`。

| ID | 实体名 | 父 ID | 初始矩形 (x, y, w, h) | 文本与字体 |
| ---: | --- | ---: | --- | --- |
| 1 | `Main Camera 2D` | | | 正交相机负责底色。 |
| 10 | `Canvas` | | `(0, 0, W, H)` | 场景画布根节点。 |
| 101 | `Label_FA01_ProjectDefault` | 10 | `(40, 40, 100, 25)` | `UI中文Test`，项目字体栈，行高倍率 1.25。 |
| 102 | `Label_FA01_TightScale` | 10 | `(200, 40, 100, 22)` | `UI中文Test`，项目字体栈，行高倍率 1.0。 |
| 201 | `Label_FA02_TtcWide` | 10 | `(40, 90, 130, 25)` | `UI中文Test`，Collection 的侧车选中字面 1，中文走项目 CJK。 |
| 301 | `Wrap_FA03_Mixed85` | 10 | `(40, 140, 85, 50)` | `Play 按钮测试 OK`，项目字体栈、固定宽 85，垂直首选尺寸。 |
| 401 | `Label_FA04_SharedSymbol` | 10 | `(40, 220, 40, 25)` | `OK！`，局部主字体 Latin，回退 CJK → Extra。 |
| 501 | `Label_FA05_MissingGlyph` | 10 | `(40, 270, 50, 25)` | `测龘试`，项目字体栈，以 Latin 的缺字形显示 `龘`。 |
| 510 | `Input_FA05_EditableNotdef` | 10 | `(200, 270, 160, 32)` | 单行文本 `A龘B`，正文显式绑定 `Entity(511)`。 |
| 511 | `Text_FA05_EditableNotdef` | 510 | `(210, 274, 140, 25)` | 输入正文使用项目字体栈，绑定源为 510。 |
| 601 | `Label_FA06_ExplicitLatin` | 10 | `(40, 330, 100, 25)` | `UI中文Test`，局部主字体 Latin，缺失时按 CJK → Extra 顺延。 |

`ProjectSettings/FontSettings.ron` 设置 Latin 为默认字体、CJK 为工程回退，`allow_system_fallback: false`。FA-04 调换回退顺序后，拉丁字母留在局部主字体，符号 `！` 从 CJK 切到 Extra，首选宽度由 40 变为 50。FA-07 复用 101 和 301，FA-08 复用整份主场景。

| 字体文件（项目相对路径） | GUID |
| --- | --- |
| `assets/Fonts/MeTestLatin.ttf` | `4cf7b9cc-372c-478e-8065-63210577aab0` |
| `assets/Fonts/MeTestCjk.ttf` | `87472ece-858e-4ebb-a9c5-0906c2fd58f0` |
| `assets/Fonts/MeTestCollection.ttc` | `4d3a8322-f69b-418f-8259-d7090164f9fc` |
| `assets/Fonts/MeTestExtra.ttf` | `65433d87-7004-45b2-bdcc-615adbd38881` |
