# 原生 Hub 与 CLI 像素 2D 及空白工程模板规格

- **任务编号**：`task_68e4f4e0`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) 原生工作流增强（四模板脚手架与跨版本工程引导闭环）
- **前置规格**：[native-hub-project-launch.md](native-hub-project-launch.md) · [native-hub-project-launch-ue.md](native-hub-project-launch-ue.md) · [native-hub-polish-ue.md](native-hub-polish-ue.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md)
- **核对源码基线**：`crates/me-project/src/{lib.rs, paths.rs, publish.rs, startup.rs}`、`crates/me-cli/src/{main.rs, scaffold.rs, build_cmd.rs}`、`crates/me-hub/src/{cli.rs, install.rs, catalog.rs, new_project_modal.rs, projects_view.rs, shell.rs}`、`crates/me-render/src/{pixel_perfect.rs, frame_2d.rs}`、`scripts/check-arch.py`

---

## 1. 统一模板标识、CLI／Hub 选项、侧车 GUID 重盐与跨版本兼容

本规格在既有 `Canvas2D`（`"2d"`）与 `Basic3D`（`"3d"`）两套模板基线上，为 `me-project`、`me-cli` 与 `me-hub` 统一新增 **`Pixel2D`（`"pixel-2d"`）** 与 **`Empty`（`"empty"`）** 两套自包含工程模板，严格遵守 `scripts/check-arch.py`（`me-project` 与 `me-hub` 物理零 ECS、零 `serde_json`、单文件 `<= 600` 行软上限）与 `npm run check:asset-meta` 门禁。

### 1.1 `me_project::ProjectTemplate` 四变体标准映射

| Rust 枚举变体 | RON 字面量 | CLI 短标识 (`flag` / `parse`) | 标准展示名 (`display_name`) | Hub 新建卡片 ID | Hub 行徽章 (`badge`) | Hub 色板令牌 (`shell.rs`) |
| --- | --- | --- | --- | --- | --- | --- |
| `ProjectTemplate::Canvas2D` | `Canvas2D` | `"2d"` | `"Canvas 2D Starter"` | `"TemplateCard_2D"` | `"2D"` | `CYAN` (`#38BDF8`) |
| `ProjectTemplate::Pixel2D` | `Pixel2D` | `"pixel-2d"` | `"Pixel 2D"` | `"TemplateCard_Pixel2D"` | `"PX"` | `MINT` (`#34D399`) |
| `ProjectTemplate::Basic3D` | `Basic3D` | `"3d"` | `"Basic 3D"` | `"TemplateCard_3D"` | `"3D"` | `PURPLE` (`#C792EA`) |
| `ProjectTemplate::Empty` | `Empty` | `"empty"` | `"Empty"` | `"TemplateCard_Empty"` | `"EMP"` | `SLATE` (`#94A3B8`) |
| `None`（旧清单缺省或未知模板降级） | `None` / 省略 | — | `"Existing project"`（详情栏） | — | `"PRJ"` | `MUTED` (`#AAA8AF`) |

- **`ProjectTemplate::parse` 严格全小写匹配**：仅接受 `"2d"`、`"pixel-2d"`、`"3d"`、`"empty"`；传入空串、大写（如 `"2D"`）、漏连字符（`"pixel2d"`）或未知值返回 `ProjectError { code: "InvalidArgument", message: "expected 2d, pixel-2d, 3d or empty, ..." }`。
- **`meproject.ron` 与 `hub_projects.ron` `schema_version: 1` 前后向兼容**：
  1. `me_project::SCHEMA_VERSION` 保持 `1` 不升版；既有省略 `template` 的四字段清单与已落盘 `2d`/`3d` 工程保持只读零字节变更。
  2. `ProjectManifest.template` 与 `me_hub::catalog::Entry.template` 统一标注 `#[serde(default, deserialize_with = "me_project::deserialize_template_opt")]`（内部通过 `#[serde(other)] Unknown` 兜底）：未来更高版本同 `schema_version: 1` 写入的未知单元枚举变体安全降级为 `None`（渲染 `"PRJ"`），不阻断 `Project::open`；而 RON 语法残缺、类型错误（如字符串 `"pixel-2d"`）或 `schema_version != 1` 照常返回 `InvalidManifest` 或 `UnsupportedProjectSchema`。

### 1.2 CLI 与 Hub 命令、响应式弹窗及错误恢复契约

1. **`me-cli new` 语法与无参默认兼容铁律**：
   ```text
   me-cli new <dir> [--template 2d|pixel-2d|3d|empty] [--name <NAME>]
   ```
   - **省略 `--template` 必须继续默认 `ProjectTemplate::Basic3D`（`"3d"`）**，省略 `--name` 继续取 `<dir>` 末级目录名，保证既有脚本与 CI 100% 零回归。
   - 成功退出 `0`；参数错误（缺失目录、未知开关、重复开关、空白名称、非法模板名）报 `InvalidArgument` 退出 `2`；路径越界、已存在冲突、暂存或自检失败退出 `3`。
2. **`me-hub project new` 语法与退出码**：
   ```text
   me-hub [--state-dir DIR] project new DIR --template 2d|pixel-2d|3d|empty --name NAME --engine DIR
   ```
   - 保持 `--template`、`--name`、`--engine` 全部显式必填；Hub 侧前置校验 `!name.trim().is_empty()`（空串报 `InvalidArgument` 退出 `2`）。
   - **跨版本旧引擎容错（`UnsupportedTemplate`）**：当所选引擎安装通过 `verify(Role::Cli)` 但其旧版 `me-cli` 子进程以退出码 `2` 返回模板参数 `InvalidArgument` 时，`install::scaffold` 将其归一映射为 **`UnsupportedTemplate`**（Hub CLI 退出码 **`4`**），磁盘与 `hub_projects.ron` 零残留；GUI `NewProjectModal` 解除 `busy`、完整保留用户草稿并红字提示切换新版引擎或改选 `2d`/`3d` 一键重试。
3. **`NewProjectModal` 响应式布局与焦点环**：
   - 打开弹窗默认选中 `TemplateCard_2D`（GUI 默认 `Canvas2D`，CLI 无参默认 `Basic3D`）。四卡片简介分别为：
     - `TemplateCard_2D`：`"Orthographic camera, 4 Sprites, Canvas HUD and script SDK"`
     - `TemplateCard_Pixel2D`：`"320x180 pixel-perfect camera, 32 PPU Nearest sprites and Tiled stage"`
     - `TemplateCard_3D`：`"Perspective camera, directional light, ground and HeroCube"`
     - `TemplateCard_Empty`：`"Clean startup scene with camera only and zero sample assets"`
   - `width >= 760.0` 采用 `2 × 2` 等宽网格（高 `52 px`）；`width < 760.0`（含 `680×560` 与最小窗 `640×480`）切换为 `1 × 4` 纵向单列（`height < 540.0` 启用紧凑卡片高 `37 px`，极端展开引擎菜单+双行报错总高 `451 px <= 480 px`），确保底部操作按钮 100% 在视口内可点。点击任意模板卡或引擎项自动清空 `state.modal_error = None`。
   - **路径与并发底线**：完整支持中文与含空格父路径／工程名；目标路径已存在（**含空文件夹**）立即拦截报 `DestinationExists`（Exit `3`）且原目录零改动；生成期一律在同卷 `.mengine-stage-<seed>` 构建，经全量读回自检通过后调用 `rename_exclusive` 原子发布；`Create & Open` 若创建成功但启动 Editor 失败，立即关闭弹窗保留已登记工程（`last_opened_at = None`）并在详情栏展示 `Retry Launch`。

### 1.3 资产 `AssetGuid` 确定性重盐与 `.meta` 侧车配对协议

1. **编译期内嵌与仓库侧车配对**：内置模板源资产与各自 `schema_version: 2` 固定源 `.meta` 成对入库并通过 `include_bytes!` / `include_str!` 编译进 `me-cli`，脱离仓库与网络独立运行。
2. **每次创建唯一盐派生**：每次 `scaffold::generate` 取 `seed = unique_id()?`，对每个落盘资产以规范化工程相对路径 `relative`（`/` 分隔）计算 `new_guid = AssetGuid::from_hash(format!("{seed}/{relative}").as_bytes())`（RFC-4122 v4 非零哈希），仅覆写 `meta.guid` 而 **100% 原样保留 `importer`、`pixels_per_unit`、`filter_mode`、`border`、`mode` 与 `slices` 稳定子图 `id`**，随后按自底向上顺序重写场景内全部 `sprite_guid / sprite_path` 引用并执行发布前全量读回核验（零源模板 GUID 残留）。

---

## 2. Pixel 2D（`pixel-2d`）工程模板规格

### 2.1 最小落盘文件集与仓库源目录

创建后的 `<project-root>` 仅生成 `assets/scenes`、`assets/textures`、`scripts/sdk` 三个子目录与 **13 个常规文件**（**严禁生成冗余 `assets/models` 目录**）：
- `meproject.ron`（`schema_version: 1, template: Some(Pixel2D), startup_scene: "assets/scenes/Main.mscene.ron", script_entry: "scripts/main.js"`）
- `assets/scenes/Main.mscene.ron` + `.meta`
- `assets/textures/{px_sky_hills, px_hero_knight, px_coin_gem, px_hud_frame}.png` 及配对 4 份 `.png.meta`
- `scripts/main.js` + `scripts/sdk/mengine.d.ts`

仓库受控源目录位于 `assets/pixel-2d-template/`（含 `README.md`、`scenes/Main.mscene.ron[.meta]` 与 `Textures/*.png[.meta]`，源固定 GUID 统一为 `((80, 73, 88, 50, 68, 0, 64, 1, 128, 0, 0, 0, 0, 0, 2, 0..=4))`）。

### 2.2 像素相机与 4 张原创确定性像素素材契约

1. **`MainCamera` 精确像素相机配置**：
   - `translation = (0.0, 0.0, 10.0)`，单位四元数无旋转，`Orthographic`，`orthographic_size = 2.8125`（精确等于 `180 / (2 * 32)`），`SolidColor` 清屏色 `(0.09, 0.11, 0.18, 1.0)`（经 `camera_clear_color` 与 sRGB 帧缓冲量化为 **`[23, 28, 46, 255]`**），挂载 `PixelPerfectCamera2D { reference_resolution: (320, 180), assets_pixels_per_unit: 32 }`。
   - 世界点 `(x, y)` 到 `320 × 180` 离屏参考 RT（左上 `(0, 0)`）精确映射为 `rx = x * 32 + 160`、`ry = 90 - y * 32`。
2. **4 张 100% 原创无抗锯齿 RGBA8 像素图（统一 `pixels_per_unit: 32.0, filter_mode: Nearest, srgb: true`，Alpha 仅取 `0` 或 `255`）**：
   - **`px_sky_hills.png`（`64 × 32`, `Multiple` 双切片）**：
     - `slice_id = 1` `"FarHills"` `(0, 0, 32, 32)`，`pivot = (0.5, 0.0)`：记 `d = min(x, 31 - x)`、山脊行 `ridge_y = 18 - (d div 2)`；`y < ridge_y` 除星点 `(4, 4), (26, 6)` 取 `[53, 80, 124, 255]` 外全透明 `[0, 0, 0, 0]`；`y == ridge_y` 取山脊高光 `[53, 80, 124, 255]`；`y > ridge_y` 取暗山体 `[30, 45, 74, 255]`。
     - `slice_id = 2` `"GroundPlatform"` `(32, 0, 32, 32)`，`pivot = (0.5, 0.0)`，`border = (4, 4, 4, 4)`：外沿 1px 描边 `[18, 21, 36, 255]`；顶草皮 `ly ∈ [1, 3)` 取 `[60, 163, 77, 255]`、`ly == 3` 暗草 `[38, 115, 57, 255]`；左右石柱与底基岩取 `[82, 48, 32, 255]`；中心 `24 × 24` 错缝泥砖底色 `[122, 75, 50, 255]`、砖缝 `[82, 48, 32, 255]`。
   - **`px_hero_knight.png`（`24 × 24`, `Single`, `pivot = (0.5, 0.0)`）**：透明底，含头冠绯红羽饰 `x ∈ [10, 14), y ∈ [2, 4)` `[224, 70, 70, 255]`、亮银蓝额甲与胸甲 `x ∈ [9, 16), y ∈ [12, 17)` `[199, 214, 232, 255]`、金腰带与竖剑 `[247, 200, 68, 255]`、双靴贴底 `y = 23` 描边 `[18, 21, 36, 255]`。
   - **`px_coin_gem.png`（`16 × 16`, `Single`, `pivot = (0.5, 0.5)`）**：曼哈顿距离八角菱形宝石，外描边 `[18, 21, 36, 255]`，中心 `6 × 6` 亮金核 `[247, 200, 68, 255]`，左上高光 `[199, 214, 232, 255]`，右下暗金 `[201, 134, 30, 255]`。
   - **`px_hud_frame.png`（`16 × 16`, `Single`, `pivot = (0.5, 0.0)`, `border = (4, 4, 4, 4)`）**：四角极点透明，外描边 `[18, 21, 36, 255]`，上／左亮金边 `y == 1 || x == 1` `[247, 200, 68, 255]`，右／下暗金边 `[201, 134, 30, 255]`，内钢边 `[123, 147, 178, 255]`，中心 `8 × 8` 深石板蓝填充 `[34, 48, 76, 255]`。

### 2.3 示例场景层级（`schema_version: 12`）与首帧多分辨率像素真值

`Main.mscene.ron` 共 **10 个实体**：`MainCamera(1)`、`Bg_FarHills(2)`（`Tiled 10×1` 于 `(0, -1.8125)` -> 参考 RT `[0, 116, 320, 148)`）、`Ground_Main(3)`（`Tiled 10×1` 于 `(0, -2.8125)` -> `[0, 148, 320, 180)`）、`Platform_Shrine(4)`（`Sliced 2.0×0.5` 于 `(1.5, -0.5)` -> `[176, 90, 240, 106)`）、`Hero_Knight(5)`（`Simple` 于 `(-1.0, -1.8125)` -> `[116, 124, 140, 148)`）、挂载于 `Platform_Shrine(4)` 下的子节点 `Prop_CoinGem(6)`（局部 `(0, 0.875)` -> 世界 `(1.5, 0.375)` -> `[200, 70, 216, 86)`），以及左上 `[12, 292) × [12, 60)` 轻量 `ScreenSpaceOverlay` `HUD_Canvas(10..13)`。

- **`1280 × 720` 输出**：整数倍率 `k = 4`，世界矩形 `(0, 0, 1280, 720)`，四周 `0 px` 黑边，每参考像素严格对应 **`4 × 4` 全同物理像素块**。
- **`1024 × 768` 输出**：整数倍率 `k = 3`，世界矩形 `(32, 114, 960, 540)`，左／右 `32 px` 与上／下 `114 px`（避开左上 Overlay 横幅，如 `(16, 384)`、`(1008, 384)`、`(512, 50)`、`(512, 710)`）精确为纯黑留边 **`[0, 0, 0, 255]`**，每参考像素严格对应 **`3 × 3` 全同物理像素块**。

| 采样目标 | 参考格 `(rx, ry)` | `1280 × 720` 物理块 | `1024 × 768` 物理块 | 预期 RGBA8（块内零方差） |
| --- | --- | --- | --- | --- |
| 夜空背景／山脊上邻格 | `(160, 20)` / `(14, 126)` | `[640,644)×[80,84)` / `[56,60)×[504,508)` | `[512,515)×[174,177)` / `[74,77)×[492,495)` | `[23, 28, 46, 255]`（`±1`） |
| 远山 1px 高光脊线／下邻山体 | `(14, 127)` / `(14, 128)` | `[56,60)×[508,512)` / `[56,60)×[512,516)` | `[74,77)×[495,498)` / `[74,77)×[498,501)` | `[53, 80, 124, 255]` / `[30, 45, 74, 255]` |
| 骑士红羽／银蓝胸甲／左下透明叠远山 | `(127, 126)` / `(128, 138)` / `(116, 144)` | `[508,512)×[504,508)` / `[512,516)×[552,556)` / `[464,468)×[576,580)` | `[413,416)×[492,495)` / `[416,419)×[528,531)` / `[380,383)×[546,549)` | `[224, 70, 70, 255]` / `[199, 214, 232, 255]` / `[30, 45, 74, 255]` |
| 台座上金边／内芯／子宝石核 | `(200, 91)` / `(208, 98)` / `(207, 77)` | `[800,804)×[364,368)` / `[832,836)×[392,396)` / `[828,832)×[308,312)` | `[632,635)×[387,390)` / `[656,659)×[408,411)` / `[653,656)×[345,348)` | `[247, 200, 68, 255]` / `[34, 48, 76, 255]` / `[247, 200, 68, 255]` |
| 平铺地面亮草皮／暖褐泥砖 | `(160, 149)` / `(10, 154)` | `[640,644)×[596,600)` / `[40,44)×[616,620)` | `[512,515)×[561,564)` / `[62,65)×[576,579)` | `[60, 163, 77, 255]` / `[122, 75, 50, 255]` |

---

## 3. Empty（`empty`）空白模板规格与四模板兼容验收矩阵

### 3.1 严格最小落盘文件集合与空脚本自洽性

`Empty` 模板仅调用 `fs::create_dir_all(dir.join("assets/scenes"))`，落盘内容**严格限定为 3 个常规文件**（**严禁生成 `assets/textures`、`assets/models`、`scripts` 或任何空目录／样板资产**）：
1. `meproject.ron`：`schema_version: 1, template: Some(Empty), startup_scene: "assets/scenes/Main.mscene.ron", script_entry: ""`（`Project::open` 与 `Project::script_warning()` 对空串 `""` 原生返回 `Ok` 与 `None`；Editor/Player 脚本会话与 `me-cli build` 自动跳过空脚本入口与不存在的 `scripts/` 目录，全链路零告警退出 `0`）。
2. `assets/scenes/Main.mscene.ron`：**仅含 1 个根级实体 `MainCamera`**（`stable_id: 1`，`translation: (0.0, 0.0, 10.0)`，`Orthographic`，`orthographic_size: 5.0`，`pixel_perfect_2d: None`，`SolidColor`，`clear_color: (0.13, 0.16, 0.20, 1.0)`，`active: true`；`0` 网格、`0` Sprite、`0` Canvas、`0` 灯光）。
3. `assets/scenes/Main.mscene.ron.meta`：`schema_version: 2, importer: Scene`，配对重盐非零 RFC-4122 v4 `AssetGuid`。

- **首帧与构建真值**：
  - Editor（窗口与 `--nographics`）不触发 `GameNoCameraWarning` 缺相机警告，顺利上报 `status: Ready`；
  - Player（含省略 `--scene` 仅传 `--project <empDir>`）严格从 `meproject.ron` 加载该单相机场景（**绝不落入 `spawn_demo`**），在 `1280×720`、`1024×768` 或任意分辨率下输出 **`draws=0`、整帧唯一色值数量 `== 1` 的全画幅纯石板蓝灰 `[33, 41, 51, 255]`（`±1`，帧内像素零方差）**；
  - `me-cli cook <empDir>` 与 `me-cli build <empDir> --out <out>` 均以 `0` 退出，`build-manifest.ron` 记录 `textures_cooked: 0, meshes_cooked: 0, total_triangles: 0`。
- **后续创作扩展**：因 `<root>/assets/scenes` 存在，`asset_mount` 固定挂载 `<root>/assets`；用户后续执行 `Add Script -> New Script` 或拖入贴图时按需自动创建 `assets/scripts/*.js[.meta]` 或图片 `.meta`，无需手工改动 `meproject.ron`。

### 3.2 四模板全景对照与无窗口验收清单

| 维度 | `2d` (`Canvas2D`) | `pixel-2d` (`Pixel2D`) | `3d` (`Basic3D`，CLI 无参默认) | `empty` (`Empty`) |
| --- | --- | --- | --- | --- |
| **初始文件数 / 目录** | `13` 文件 / `scenes, textures, models, scripts/sdk` | `13` 文件 / `scenes, textures, scripts/sdk` | `5` 文件 / `scenes, textures, models, scripts/sdk` | **`3` 文件 / 仅 `assets/scenes`** |
| **`script_entry`** | `"scripts/main.js"` | `"scripts/main.js"` | `"scripts/main.js"` | **`""`（空串）** |
| **场景实体数** | `12`（正交相机 + 4 Sprite + 7 UI 控件） | `10`（`320×180` 像素相机 + 5 Sprite + 4 HUD） | `4`（透视相机 + 方向光 + 地面 + 方块） | **`1`（仅正交 `MainCamera`）** |
| **首帧核心特征** | 精灵叠层 + 可点击按钮（`--simulate-click 640,666` -> `1`） | `720p` `4×` 满屏无黑边；`768p` `3×` + `[0,0,0,255]` 黑边 | 天空盒 + 阴影 + 橙红方块（`draws=2`） | 全画幅单一纯色 `[33, 41, 51, 255]`（`draws=0`） |

**实现阶段验证门禁**（临时产物统一写入 `tmp/docs-artifacts/testing-batches/native-hub-extra-templates/`，验证完立即清理复制的 `.exe` 大文件）：
1. 单元测试（`cargo test --offline -p me-project -p me-cli -p me-hub`）：覆盖四模板 `flag/parse/badge`、`deserialize_template_opt` 未知变体降级 `None`、无参 `me-cli new <dir>` 默认 `Basic3D`、连续两次创建 `pixel-2d` / `empty` 零 GUID 碰撞且零源模板 GUID 残留、旧版 `me-cli` 退出码 `2` 映射 `UnsupportedTemplate`（Exit `4`）。
2. 无窗口端到端验证：在含中文与空格的目录路径下通过 `me-hub` 与 `me-cli` 创建四模板，校验已存在空文件夹返回 `DestinationExists`（Exit `3`）、`Empty` 精确 3 文件集、四模板 Editor／Player 双端 `--headless` `Ready` 握手、`Pixel 2D`（`1280×720` `4×4` 块与 `1024×768` `3×3` 块+纯黑留边）和 `Empty`（全画幅零方差 `[33, 41, 51, 255]`）离屏抓图真值、`me-cli cook / build` 退出 `0`，以及 `me-hub --verify-hub-ui` 覆盖 `1120×720`（`2×2` 网格）与 `680×560` / `640×480`（`1×4` 窄窗无裁切）断言。
