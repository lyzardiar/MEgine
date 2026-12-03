# task_690c7f0f · Scene 蒙皮权重笔刷

## 集成范围

- 依据 `origin/agentcrew/task_3ad18886@979c114` 的笔刷规格 §§1–5 和 Scene 图例 `7c23141`，核对父分支 `250130e` 同时包含 Scene 输入候选 `c0c193f` 与无头验收候选 `7fcd6a2`。
- Scene 接入绑定态投影、整笔预测和整笔提交。共用 Inspector 的 Rig GUID 草稿、四槽权重、资产历史和独立保存事务。关键入口位于 `crates/me-editor/src/inspector_skin2d/brush.rs`、`brush_math.rs`、`brush_overlay.rs` 及 Scene 输入与叠加层接线。
- 在 `crates/me-editor/src/inspector_skin2d.rs`、`inspector_skin2d/actions.rs` 与 `inspector_skin2d/brush_overlay.rs` 统一草稿等价判断。未编辑的 `NaN` 草稿保持干净，同时继续阻断保存，避免无变化编辑增加历史。
- 在 `crates/me-editor/src/headless_skinning_2d/weight_brush_replay.rs` 增加首次激活与 220 像素窄栏操作证据，并断言六类非法 Rig 在保存阻断前后均为干净状态。

## 定向验证

- `git diff --check` 退出 `0`。
- Python 独立对账脚本与 `ad4c95c` 的文件指纹一致。对原合入前报告调用 `check_projects` 和 `check_editor`，退出 `1`，定位到 `report.json.faults.nan.scene.dirty`，预期 `false`，实际 `true`。历史报告位于主工作区 `tmp/docs-artifacts/subtask_34bbcb53/replay-play-layout/report.json`。
- `python -B G:/work/github/MEgine/scripts/verify-sprite-skin-weight-brush.py --fixture-only` 退出 `0`。固定夹具覆盖 11 组资产及侧车、128 个手臂纹素和 4 个场景。模拟 F30 比对产生 2 个变动像素，20 处定向篡改均被拒绝。
- `cargo test -q -p me-editor --bin me-editor weight_brush --message-format=short --config profile.dev.package.me-asset.opt-level=1 --config profile.dev.package.me-render.opt-level=1` 退出 `0`，5 项通过，0 项失败。此后移除了 Inspector 标题处一个未使用的局部绑定。
- `cargo run -q -p me-editor --message-format=short --config profile.dev.package.me-asset.opt-level=1 --config profile.dev.package.me-render.opt-level=1 -- --nographics --verify-sprite-skin-weight-brush tmp/docs-artifacts/task_690c7f0f/integrated-debug` 退出 `0`。AMD Radeon RX 6800 XT / Vulkan 离屏回放 WB-01～03 全通过。独立脚本 `check_projects` 和 `check_editor` 均通过。包括 6 种非法权重的阻断、`NaN` 阻断前后干净、Play 路由禁写与外部改盘冲突。
- Editor Game 侧单独对账时，用独立脚本 `geometry` 对原报告检查，退出 `1`，差异位于 `before/editor-f0.json.targets[TwoJointArm].tick`。既有捕获契约写出浮点动画刻度 `0.0`，该脚本将它与整数 `0` 作类型严格比较。诊断时仅在内存将此字段改为精确数值比较，其他校验保持原样。四组 Editor 几何最大屏幕误差 `3.58e-6 px`，两张 F30 各 4 个固定 RGBA 采样均符合真值。F0 前后差异 `0` 像素，F30 前后差异 `166` 像素，首差 `(170, 72)`。

## 本地产物

- 主工作区 `tmp/docs-artifacts/task_690c7f0f/integrated-debug/` 含 `report.json`、`{before,after}/project/`、`{before,after}/editor-f{0,30}.{png,json}` 和 `scene/{enter,narrow,hover,drag,cancel,invalid}.png`。Scene 图为 `880×640`，Game 图为 `320×180`。首次进入和窄栏操作报告为 `ready`、Inspector `220 px`。
- `report.json` SHA-256 为 `9170e9c4f59802af5aff36fd32b34050ae7db933388743dcc6e2def36db45e55`。主工作区副本共 119 个文件，报告指纹与任务工作树一致。

## 待批次验证

- `task_32427295` 使用共享冻结 Release 候选，在同一适配器执行 WB-04。复用前后工程副本验证 Editor／Player 的 F0 和 F30 几何、固定采样、前后变化和同适配器 RGBA 逐像素一致性。接入前需在 `task_34b0c38d` 的对账脚本对 `targets[].tick` 接受有限且精确等值的 JSON 数字，保留 `steps` 的整数约束。
- `task_5e6e7337` 使用同一冻结候选和适配器执行 WB-05。核对 Scene 状态、窄栏操作、清晰度与 Game 叠加层隔离。
