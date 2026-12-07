# Canvas Image 双色线性渐变与 Inspector

规格见 `eb8d1f8` 的 `docs/designs/canvas-image-linear-gradient-round3.md` §1–5。集成基线为 `19f7aa9`，包含场景归档、共享渲染、Inspector 和回放夹具四条子线。

## 变更范围

- `crates/me-scene/src/canvas.rs`、`canvas_image_gradient.rs`、`format/` 与 Prefab 覆盖逻辑保存可选渐变，将二进制归档推进到 MSCENE66，并迁移缺字段 RON 与旧 BIN。
- `crates/me-ui-bridge/src/canvas_draw/`、`crates/me-gpu/src/ordered_quad.wgsl` 与有序绘制数据在整框坐标插值线性 RGB 和直通 Alpha，乘有效 Tint。宿主与 Shadow／Outline 共用可见覆盖，模板与输入按原采样规则。
- `crates/me-editor/src/inspector_image_fill/gradient.rs`、`gradient/ui.rs`、`gradient_probe.rs` 与 `canvas_preview.rs` 接入两档 Inspector、单键事务及 Scene 草稿。另修复 `inspector_ik2d/` 的测试函数访问，以恢复 Editor 测试编译。
- `assets/canvas-image-gradient/` 提供 39 个共用场景与 Cook 输入，含纹理、图集、旧档、Prefab／Variant、事件脚本和 sidecar。`scripts/make-canvas-image-gradient-fixtures.py` 生成夹具。`scripts/replay-canvas-image-gradient.py` 调度 Editor／Player 并收集 RGBA8 PNG、事件、模板、归档与事务报告。

## 定向证据

| 范围 | 命令 | 实际结果 |
| --- | --- | --- |
| CIG-01～05 共用夹具 | `python scripts/replay-canvas-image-gradient.py --check-fixture` | 集成树退出 0，39 个，SHA-256 `31199e89e9ba0a1e3481c0c1b8016c32466914a48f45f0ad1756517f7b8c645a`。 |
| CIG-01～04 共享渲染与输入 | `cargo test -q -p me-ui-bridge --lib canvas_image_gradient -- --nocapture --test-threads=1` | 复用渲染子单回执，退出 0，6 项通过。覆盖整框、Tint、效果、软裁剪、模板、命中与捕获、Render Texture。见 [渲染记录](subtask_d768434d.md)。 |
| GLES WGSL | `cargo test -q -p me-gpu ordered_quad_fragment_shaders_translate_to_gles_with_nearest_and_linear_samplers` | 复用渲染子单回执，退出 0，1 项通过。 |
| CIG-05 归档与 Prefab | `cargo test -q -p me-scene --lib image_linear_gradient` | 复用归档子单回执，退出 0，4 项通过，含旧档、Cook 数据往返、单键 Undo／Redo、源传播及丢源物化。见 [归档记录](subtask_b2092f96.md)。 |
| CIG-05 旧档像素 | `python scripts/replay-canvas-image-gradient.py --candidate 232dd233d54e5a46aac12187694c50bfd1473d18 --run-id legacy-final-script --case legacy-ron --case legacy-bin --route player-source --backend Vulkan --player <旧版 Debug Player>` | 复用夹具子单回执，两路退出 0，192×96、F1、PNG SHA-256 同为 `2eb0dbf411aed5f8cf9d9a9297b54531ad9620e23315f959ef01696dc2069f2f`。见 [夹具记录](subtask_d6dbafde.md)。 |
| CIG-UE-01～02 Editor 离屏 | `cargo test -q -p me-editor canvas_image_gradient_authoring_offscreen -- --nocapture` | 子单实测 320／200 px 控件和草稿存档隔离通过，Scene 像素检查失败，色带／Scene／Game 变化像素为 768／0／0。集成探针已增加 Scene 聚焦、投影取样检查和相同拾色器状态的像素基线，复测已进入受管队列。见 [Inspector 记录](subtask_0ac1c68e.md)。 |
| 提交完整性 | `git diff --cached --check`、`git diff --cached --name-status -- docs`、`npm run check:asset-meta` | 退出 0，文档暂存区仅有本任务记录，资源缺失、未跟踪和错误均为 0。 |

## 候选批次回放

由 QA 冻结同一候选 Editor／Player／CLI 至 `tmp/shared-release-candidates/<shortSha>/`。在仓库根目录执行以下 PowerShell 命令。

```powershell
$candidate = git rev-parse HEAD
crew-build -- python scripts/replay-canvas-image-gradient.py --candidate $candidate --backend Vulkan --run-id shared-release
```

默认回放全部夹具及 Editor Game 源、Player 源、Player Cook、Scene 同投影和两档 Inspector。可用 `--case` 或 `--route` 定向。候选支持 Editor 加载 Cook 时追加 `--route editor-cook` 单独回放并使用新 `--run-id`。生成的 `frame.png`、`replay-report.json`、`pixel-manifest.json` 与事件／模板／事务报告位于 `tmp/docs-artifacts/task_641bd2c9/<shortSha>/shared-release/`。

待批次验证 Release 三路像素差、Scene ROI、模板深度与源输入事件逐项对账、当前 Cook 归档及 320／200 px 视觉复审。像素真值由独立校验任务消费回放清单。

## 合入 rewrite/v2

- 合并 Inspector 焦点、工作区 Tab 候选和场景归档冲突。保留渐变与 EventTrigger 的焦点逻辑。合并后的 Cook 输出为 MSCENE67，旧档读取覆盖 MSCENE65 和两条分支各自的 MSCENE66。
- 对 8 个涉及的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，退出 0。暂存区 `git diff --cached --check`，退出 0。
- `cargo check -p me-editor --message-format=short` 仍在受管队列，暂无退出码。双 MSCENE66 布局待执行 `cargo test -q -p me-scene --lib reads_both_mscene66_branch_layouts`。本次语法检查无单独产物。
