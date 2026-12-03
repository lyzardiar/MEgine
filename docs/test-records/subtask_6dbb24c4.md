# RectMask2D 柔化接通共用 Canvas 裁剪链

## 变更范围

- `crates/me-ui/src/canvas_clip.rs` 和 `crates/me-ui-bridge/src/canvas_nodes.rs` 在布局所得硬裁剪链附带有效矩形和作者柔化值，保留局部 padding／`UiImage.clip_children` 求交、旋转 AABB、空矩形和半开命中边界。
- `crates/me-ui-bridge/src/canvas_projection.rs` 和 `crates/me-ui-bridge/src/canvas_draw*` 将共有祖先参数交给 `CanvasSoftClip` 和 `ProjectedQuad`。Overlay 将绘制坐标映射回同帧逻辑像素，Camera 与 WorldSpace 使用共用平面投影。普通颜色、可见模板和最终效果颜色走同一覆盖率管线。零值沿用原提交路径，Dropdown 弹层沿用原绘制入口。
- `crates/me-ui-bridge/src/canvas_draw/softness_tests.rs` 通过共用屏幕绘制入口做离屏 RGBA8 检查，并直接回放运行时指针及滚轮。

## 定向检查

- 首轮 `cargo test -q -p me-ui-bridge --lib rect_mask_softness` 退出 `1`，离屏像素 `4` 项通过，滚动位移断言因原投影约 `0.000002` 像素尾差失败。用例改为容差核对 `24` 像素位移，并精确对账硬边与柔化两轮坐标。
- 定向复跑命令为 `cargo test -q -p me-ui-bridge --lib -- rect_mask_softness canvas_controls_mask_gpu_pixels_match_reverse_hits_in_all_three_modes dropdown_escapes_mask_skips_disabled_and_orders_confirmation`。两次直接复跑均取到缺少新 API 的共享 `me-ui` 缓存，编译报 `E0599`，退出 `101`。日志见 `tmp/docs-artifacts/subtask_6dbb24c4/bridge-tests.log` 和 `tmp/docs-artifacts/subtask_6dbb24c4/bridge-tests-rerun.log`。
- `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_6dbb24c4/verify-managed.ps1` 已提交受管队列，将在同一队列槽刷新两个包的源码入口时间戳并复跑上述单包命令，当前尚无退出码。
- `git diff --cached --check`、`python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py` 均退出 `0`。架构检查报告 33 条既有文件长度提示，资产检查错误数为 `0`。

## 待批次验证

- 同一冻结提交的原生 Release Editor／Player 基准逐像素对账，以及完整图元、滚动与模板用例和 Editor 离屏视觉走查。此轮使用共用桥接层离屏探针。零值像素对账以同一夹具的默认零值帧为参照。
- 重点覆盖不同相机和像素吸附组合、图像模板与柔化交叠、滚动后最终位置的衰减，以及 Dropdown 弹层。作者事务和历史档随对应批次验证。
