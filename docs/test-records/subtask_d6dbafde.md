# Canvas Image 渐变共用夹具与生产回放

## 变更范围

- `assets/canvas-image-gradient/` 包含 39 个清单用例、共用 RON 工程、点采样纹理及 Sprite Atlas、Render Texture、Prefab／Variant、源事件序列及对应资产 sidecar。旧 BIN 由改动前的 CLI 生产打包器从同一缺字段 RON 写出，文件魔数为 `MSCENE65`。
- `scripts/make-canvas-image-gradient-fixtures.py` 生成文本、源纹理和稳定 GUID。旧 BIN 是冻结输入，生成器只生成其配对 sidecar。
- `scripts/replay-canvas-image-gradient.py` 调用冻结 Editor／Player／CLI，导出命令、退出码、画面尺寸、后端、帧、ROI、输入／候选／Cook 指纹、指针判定及模板报告路径。生产 Cook 在源工程副本处理，Player 源路线直接读取 RON 及源资产。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/image_gradient.rs` 负责 Editor Game／Scene 无头回放、CIG-05 RON/BIN 回读对账，并注册 gradient-inspector 的 CIG-UE-01～02 探针。Inspector 探针在一次 `880×640` 运行中记录 `320 px` 和 `200 px` 栏宽，保留相同事务序列。
- CIG-05 在单独的 Prefab 源工程副本中复放生产重载、字段还原、关闭、显式回源、Undo／Redo 和丢源。每步在 `prefab-transactions.json` 记录两实例的渐变、Tint、覆盖键、源链接及历史深度。
- `crates/me-player/src/headless_capture.rs` 和 `crates/me-ui-bridge/src/canvas_stack_probe.rs` 共用生产指针样本；`hit-capture-edit` 在两帧之间应用源夹具的 Image 值，保留同一输入捕获。

## 复跑命令

`<sha>` 为冻结 Editor、Player、CLI 对应的完整候选提交。默认从 `tmp/shared-release-candidates/<shortSha>/` 取三端二进制。可用 `--editor`、`--player` 和 `--cli` 指定已冻结路径。

| 路线 | 在仓库根目录执行 |
| --- | --- |
| Editor Game 源 | `python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id editor-source --route editor-game` |
| Player 源 | `python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id player-source --route player-source` |
| Player Cook | `crew-build -- python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id player-cook --route player-cook` |
| Editor Game Cook（候选支持时） | `crew-build -- python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id editor-cook --route editor-cook` |
| Scene 同投影，关闭作者导引 | `python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id scene --route scene --case opaque` |
| Inspector 正常栏与窄栏 | `python scripts/replay-canvas-image-gradient.py --candidate <sha> --run-id inspector --route inspector-320 --route inspector-200` |
| 共享回放及像素清单 | `crew-build -- python scripts/replay-canvas-image-gradient.py --candidate <sha> --backend Vulkan` |

加 `--plan` 展开每次原生宿主调用。加 `--case CIG-04` 等可按规格 ID 定向执行。默认输出在 `tmp/docs-artifacts/task_641bd2c9/<shortSha>/replay/`，可用 `--run-id` 保留多次回执。独立校验器读取 `pixel-manifest.json`。其三条路线共用一份清单，Inspector 命中、焦点与事务序列由 `editor-gradient-authoring-report.json` 保存。CIG-02、CIG-05 的 ROI 在生产回放清单和 `replay-report.json` 中。

## 本次验证

| 范围 | 命令／证据 | 结果 |
| --- | --- | --- |
| 夹具结构 | `python scripts/replay-canvas-image-gradient.py --check-fixture` | 39 用例，退出 0。夹具 SHA-256 `31199e89e9ba0a1e3481c0c1b8016c32466914a48f45f0ad1756517f7b8c645a` |
| 暂存区完整性 | `git diff --cached --check`、`npm run check:asset-meta` | 退出 0，脚本报告 0 缺失及 0 错误 |
| 冻结旧档 | 现有 MSCENE65 CLI 对缺字段 RON 执行 `build <project> --target windows --out <cooked>` | 退出 0，BIN SHA-256 `61ae4b38815ec16001f49801d08350d86f05a71edc44c673e20e710a6bf49e46` |
| Player 旧档回放 | `python scripts/replay-canvas-image-gradient.py --candidate 232dd233d54e5a46aac12187694c50bfd1473d18 --run-id legacy-source-check --case legacy-ron --case legacy-bin --route player-source --backend Vulkan --player <现有Debug Player>` | 两路退出 0，Vulkan，192×96，F1。PNG SHA-256 同为 `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f`。回执 `tmp/docs-artifacts/task_641bd2c9/232dd23/legacy-source-check/replay-report.json`，SHA-256 `b11b8ea798a44a593bbcb266ff7e2edbe6fdafbf92cd0904e55a0e05c4cc2c6f` |
| 命令展开 | `python scripts/replay-canvas-image-gradient.py --candidate (git rev-parse 232dd23) --plan` | 三个渲染路线各 39 条，另有 Cook、Scene、双栏宽 Inspector 各 1 条 |
| Editor 探针语法 | `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_frame_debugger/camera_stack_probe/image_gradient.rs` | 解析退出 0 |
| Editor 单包快检 | `cargo check -p me-editor --message-format=short` | 首次退出 1，`canvas_stack_probe.rs` 的 `ImageFrom` 分支触发 E0505，已由源名称借用修复。修复后以同命令复查 |
| 旧档最终脚本复跑 | 同上方 Player 旧档命令，`--run-id legacy-final-script` | 两路退出 0，尺寸、后端、帧号及 PNG SHA-256 与首次一致。回执 `tmp/docs-artifacts/task_641bd2c9/232dd23/legacy-final-script/replay-report.json`，SHA-256 `103cf7f62de8bc842c5eeee074507ad791aef2ae09580263a8c1d7c73b35bdef` |

待集成批次执行当前 schema 66 的 Cook、Editor／Player 渐变像素对账、Scene ROI、模板深度、CIG-05 源事务与两档 Inspector 回放。Editor CLI 调用依赖 gradient-inspector 的 `inspector_image_fill::gradient::probe`，schema 66 和渐变覆盖键依赖 gradient-data，生产显色依赖 gradient-render。
