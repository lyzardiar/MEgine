# subtask_a912b5f8 · SpriteShape2D Editor 无头回放

## 变更路径

- `crates/me-editor/src/main.rs` 接入 `--nographics --verify-sprite-shape-2d <sandbox_dir>`。
- `crates/me-editor/src/headless_sprite_shape_2d.rs` 汇总用例判定、渲染计数和退出状态。
- `crates/me-editor/src/headless_sprite_shape_2d/capture.rs` 通过正式 Game 合成器抓帧，检查图集刷新与缺页回源。
- `crates/me-editor/src/headless_sprite_shape_2d/replay.rs` 及 `replay/` 使用 Editor 命中盒、事件控制器与作者事务回放操作。
- `crates/me-editor/src/headless_lighting_2d.rs` 共享现有 Inspector 滚动定位方法。

## 定向复跑

从仓库根目录执行。每次运行使用新的沙箱目录。

```powershell
python scripts/check-arch.py
npm.cmd run check:asset-meta
python scripts/verify-sprite-shape-2d.py --static
python scripts/test-verify-sprite-shape-2d.py
cargo check --locked -p me-editor --message-format=short
$sandbox = "tmp/docs-artifacts/subtask_a912b5f8/editor-$([guid]::NewGuid().ToString('N'))"
cargo run --locked -q -p me-editor -- --nographics --verify-sprite-shape-2d $sandbox
```

成功运行输出 `proj_pad2/`、`proj_pad8/`、`E_s{1,2}_pad{2,8}.png`、`E_s1_fallback.png`、`inspector_normal.png`、`inspector_200px.png`、`scene_conflict.png` 和 `editor_verify_report.json`。报告保留 `atlas_sampling_verified`、`rebake_mesh_rebuilds` 和 `self_intersect_warnings`。失败打印用例 ID 并返回 `1`。

## 本次检查

| 检查 | 退出码 | 实测结果 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 0 | 26 个 crate，56 条软告警。日志 `tmp/docs-artifacts/subtask_a912b5f8/arch.log`。 |
| `npm.cmd run check:asset-meta` | 0 | 资产完整性检查通过。 |
| `python scripts/verify-sprite-shape-2d.py --static` | 0 | 5 个资产、5 个 sidecar、26 个探针。 |
| `python scripts/test-verify-sprite-shape-2d.py` | 0 | 比较器自测通过。 |
| `git diff --check` | 0 | 工作树差异空白检查通过。 |
| `cargo check --locked -p me-editor --message-format=short` | 0 | 单包类型检查通过。日志 `tmp/docs-artifacts/subtask_a912b5f8/check.log`，SHA-256 `4285a7f63c74d201e8ef8b5a473156411d7c5d8d4d95cfe7540d6a19f1d28812`。 |
| `cargo run --locked -q -p me-editor -- --nographics --verify-sprite-shape-2d tmp/docs-artifacts/subtask_a912b5f8/editor` | 1，排队请求终止 | 当前分支仍缺 Scene 手柄和 Inspector 接线。共享构建队列中止时 Editor 尚未启动。日志 `tmp/docs-artifacts/subtask_a912b5f8/run.log`。 |

`SS3-01`～`SS3-10`、`SS2U-02`～`SS2U-09` 和 `SS2U-12` 均未执行。当前沙箱尚未生成 PNG 或 JSON 证据。

## 待批次验证

- 场景手柄与 Inspector 回放依赖 `task_9b4d45a0` 下的入口、命中盒和事务接线。合入后运行 Editor 定向检查，并记录 `SS3-01`～`SS3-10`、`SS2U-02`～`SS2U-09` 和 `SS2U-12` 的判定与报告指纹。
- `task_5cab516b` 在同一共享 Release 候选执行 `scripts/verify-sprite-shape-2d.py --bin-dir <冻结二进制目录> --evidence-dir <新沙箱目录>`。双端探针和全帧对拍结果随该批次登记。
