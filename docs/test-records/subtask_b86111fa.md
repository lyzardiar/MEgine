# subtask_b86111fa · TR-08 旧档双端基线

## 实现范围

- `crates/me-scene/src/trail_legacy_evidence.rs` 校验冻结收据、场景原始字节及候选反序列化结果，使用候选 ECS 的 `SceneRecordId` 映射实际编码 Draw，按同宿主逐像素 RGBA 和完整 Draw 记录对照。检查枚举旧档的所有记录及实例，报告 `trail: null`、`decoded_entities` 和 `instantiated_ids`。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs` 复用标准场景打开、Game Play、实时抓帧及实际编码事件捕获。Editor 入口保留 Inspector、归档写读及生命周期回放。Player 入口复用正式场景加载、离屏会话和 Frame Debugger。两端通过 `--trail-legacy-baseline <目录>` 接入冻结证据。
- `scripts/capture-trail-legacy-baseline.py` 校验 Git 来源、锁文件、当前场景 blob 及双端可执行文件 SHA-256，逐次采集并登记命令、退出码及报告和 PNG 指纹。

## 冻结来源

冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/0bdbe0e/` 的清单指纹为 `a4b41f604a84348a926410dc012611239448666341057068041ee8797cba24d6`。真实源码为 `2b666cd50edcb3415fdb61a2ae74531ac65c7ecf`，Git tree 为 `759a9c4bc202c316f511cc2d5370f452dd3f1eef`。对 `HEAD` 与拖尾首次实现 `f22027f^` 执行 `git merge-base --is-ancestor` 均退出 0。冻结双端哈希均与清单相符。

| 宿主 | 冻结可执行文件 SHA-256 |
| --- | --- |
| Editor | `2c3c29538f71b7a6adaf21ebf2e8730801b97aaf7624a09a96eb572537095933` |
| Player | `869a746e2403ee686ad5f551afb1595d348267db61515b6d97c3928f61857df3` |

| 场景 | Git blob（冻结、HEAD、工作区一致） | 文件 SHA-256 |
| --- | --- | --- |
| `assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron` | `948abd3cd52123d11f8ed81f2ef41e80830e4c53` | `f4509e7b43c533cec6c69acc340bf764951180a5fed55187eb61551fd36f5d54` |
| `assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin` | `af860336646dfde8386a6b8a15e9ce24a7ac8294` | `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f` |

## 本次冻结基线实测

```powershell
$root = 'G:/work/github/MEgine'
$artifacts = "$root/tmp/docs-artifacts/trail-renderer-2d/subtask_b86111fa"
python scripts/capture-trail-legacy-baseline.py "$root/tmp/shared-release-candidates/0bdbe0e" "$artifacts/baseline"
```

脚本和四次原生无头采集均退出 0。两端均用 128×96、sRGB 8 位、DPI 1、零仿真步，保留旧场景自带的相机、构图和清屏色。Editor 走 `--nographics --canvas-stack-probe <project> <scene> 128 96 <no-input.ron> <out> --frame-debug-capture --no-gpu-timestamps`。Player 走 `--project <project> --scene <scene> --width 128 --height 96 --frames 0 --headless-capture <game.png> --frame-debug-capture <out> --no-gpu-timestamps`。

每行目录相对于 `tmp/docs-artifacts/trail-renderer-2d/subtask_b86111fa/`。命令与退出码在 `command.json`，日志在 `capture.log`，原始编码记录在 `report.ron`，实际实时画面为 `game.png`，另存冻结预览 `preview.png`。

| 目录 | 退出码 | `report.ron` SHA-256 | `game.png` SHA-256 |
| --- | --- | --- | --- |
| `baseline/editor/legacy_ron/` | 0 | `64f96c86d5696f444dab22d3e67f478b8db66235d90564e761e81527be5fbd4c` | `d7c37447400013a67370dd20fc830efa0b43f8c0507200a5f55b54dd4321459d` |
| `baseline/player/legacy_ron/` | 0 | `2ed75fce236fdacb59c27be0aad0d7142606272fb971174a65fffaa6279d556e` | `d7c37447400013a67370dd20fc830efa0b43f8c0507200a5f55b54dd4321459d` |
| `baseline/editor/legacy_binary/` | 0 | `f478dc410750bfb6d0428750c3870b5ff8ed2974be2cecdd3ee283a389687f96` | `45d8391c7ad9e07365da25ef1ced4157ddcb7484f66ef1fbd1e5a664e33f8b19` |
| `baseline/player/legacy_binary/` | 0 | `4f4bbd36a686d96c88030f0e5ecae31f5055e6f22c6955dfb871198e3cc3ea43` | `45d8391c7ad9e07365da25ef1ced4157ddcb7484f66ef1fbd1e5a664e33f8b19` |

两端各案的 PNG 文件哈希一致。以 Pillow 解码 RGBA 后对比，双端实时图之间、两端各自实时图与冻结末步预览之间的最大通道差均为 0，检查退出 0。两案的实际 Draw 事件均为 1。RON 的 Sprite 来源为 `21/LegacyGreen`（唯一精灵，GUID 与 slice 6 可从旧档及报告交叉核验）。二进制 Canvas 批次按 `21/Viewport → 22/Content` 两个 Solid 区间排列。冻结报告只提供进程内句柄。旧 RON 精灵在记录序号 1，v40 的两个 Canvas 来源在记录序号 3、4。冻结的生成循环按记录顺序分配，在两个宿主上分别观察到句柄偏移 −2、−3。候选绑定直接取自实际 ECS，跨端比较器不依赖原始句柄。

失败回执 `tmp/docs-artifacts/trail-renderer-2d/verdict.json` SHA-256 为 `05f51afdfe61ab06172cb112e9a78c91c68b19ef49a05e4891c0a8f2c1817e0e`。其中双端旧档帧缺失，Player 旧档 checks 缺失。其余案和 Editor 作者字段的失败由父单合流验证。

## 局部快检

- `git diff --check`、脚本 `ast.parse`、变更 Rust 源码 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 语法检查均退出 0。
- `cargo check --locked --offline -q -p me-player --message-format=short` 退出 0，覆盖 Player 入口和共享旧档取证模块。仅输出既有未用函数与常量警告。
- `cargo check --locked --offline -q -p me-editor --message-format=short` 退出 0，覆盖 Editor Game、作者回放和共享接口。仅输出 `polygon_vertices.rs` 的既有未读字段警告。

## 回交 task_150863af

```powershell
& <候选Editor.exe> --verify-trail-renderer-2d "$artifacts/editor" --trail-legacy-baseline "$artifacts/baseline"
& <候选Player.exe> --verify-trail-renderer-2d "$artifacts/player" --trail-legacy-baseline "$artifacts/baseline"
python scripts/verify-trail-renderer-2d.py --editor "$artifacts/editor/report.json" --player "$artifacts/player/report.json" --output "$artifacts/verdict.json"
```

合流候选验收时记录 `git rev-parse HEAD` 与两端候选 EXE 的 SHA-256，并保留三条指令的实际退出码。两端报告中的 `TR-08.frames` 使用 `legacy_ron_baseline`、`legacy_ron_loaded`、`legacy_binary_baseline`、`legacy_binary_loaded`。候选实时 PNG 和编码报告位于各案子目录。每帧的 Draw 来源包含 `id`（字符串稳定 ID）、`kind`、`sort_path`（层名和序号对）和 `geometry_range`。对应 `checks.legacy_ron`／`checks.legacy_binary` 下的 `evidence.baseline_sha256` 取冻结宿主二进制 SHA-256，`scene_sha256` 取原始旧档 SHA-256，`scene` 取仓库相对路径，`trail` 为 null。预期候选分别确认 2 与 12 条实例。候选实际渲染与比较器退出码留给父单合流后采集。
