# Animator 二维方向混合树异采样率与骨骼定向验证

依据 [BT2D-02 第 4～5 条和 BT2D-04](../designs/animator-blend-tree-2d-directional.md)。在 `crates/me-scene/src/animation_2d/blend_tree_tests.rs` 用临时项目写入 Clip、Controller 和骨骼绑定，通过 `AnimationRuntime2D` 和 `App::tick_fixed_once()` 读取运行时帧及发布到实体的 `SpriteSkinPose2D`。

## 定向验证

```powershell
cargo test --locked --offline -q -p me-scene --lib directional_sampling_ -- --test-threads=1 --nocapture
```

- C、E、N 分别采用 30、60、120 ticks/s，循环长度分别为 2、8、5 ticks。所有子在每个固定步共享状态秒数，参考周期取首方向 E 的 `8/60 s`。
- E 与 N 的角度固定为 `+174°` 与 `-174°`，各以 75% 权重依次主导，预期输出 `+177°` 与 `-177°`。
- C 缺少骨骼轨，Rig 根关节作者绑定角为 `150°`。先用 N 的 `-174°` 覆盖，再切至 C/N 权重 `0.75/0.25`，预期 C 主导并以作者角为参考合成 `159°`。C 单独生效时预期 `150°`。

受管 Cargo 以 Debug 无头执行，退出码 `101`，2 项通过、1 项失败，测试阶段耗时 `0.06 s`。

| 步 | 共享状态秒数 | 主导 | C/E/N raw tick | C/E/N local tick | Normalized time |
| --- | ---: | --- | --- | --- | ---: |
| F0 | 0 | C | 0 / 0 / 0 | 0 / 0 / 0 | 0 |
| F1 | 0.016666667 | C | 0.5 / 1 / 2 | 0.5 / 1 / 2 | 0.125 |
| F3 | 0.050000000 | N | 1.5 / 3 / 6 | 1.5 / 3 / 1 | 0.375 |
| F5 | 0.083333333 | C | 2.5 / 5 / 10 | 0.5 / 5 / 0 | 0.625 |
| F8 | 0.133333333 | E | 4 / 8 / 16 | 0 / 0 / 1 | 0 |
| F9 | 0.150000000 | E | 4.5 / 9 / 18 | 0.5 / 1 / 3 | 0.125 |

- 时钟通过。C → N → C → E 切换期间，状态时间持续推进，E 的 `8/60 s` 参考周期保持不变，F8 仅参考相位回环。
- 双向最短弧通过。E 与 N 主导时实测主导权重均为 `0.749999997`，输出分别为 `+177°`、`-177°`。
- 缺轨失败。实测 C/N 混合 `-43.5°`、C 独占 `0°`，预期分别为 `159°`、`150°`。前一固定步 N 独占的 `-174°` 断言通过。

原始日志路径为 `G:/work/github/MEgine/tmp/docs-artifacts/task_fc0d6af8/directional-sampling.log`，SHA-256 为 `3b1add17ce7f3861aaad2b8ac506fb4e6c07ef2761d4b1f5c365518fd6057682`。

## 缺轨问题与候选范围

静态检查定位到 `crates/me-scene/src/animation_2d/runtime/player/blend_pose.rs` 的 `baseline_value`。`AnimationChannel2D::read` 在 `crates/me-scene/src/animation_2d/property.rs` 对骨骼通道返回空值，混合器随后使用 `JointPose2D::default()`。这会把作者角 150° 换成 0°，也会改变缺轨主导子参与最短弧计算时的参考角。Editor 和 Player 的共同求值路径受影响。

单用例复现命令，回归断言保留启用。

```powershell
cargo test --locked --offline -q -p me-scene --lib directional_sampling_uses_the_author_angle_for_a_missing_bone_track -- --test-threads=1 --nocapture
```

本单仅提交测试输入、断言和记录。沿用首批候选 `b13f91f7b28d95376fdb42bf5d0a799d66a9a2af`。共享目录 `tmp/shared-release-candidates/b13f91f/candidate.json` 的 SHA-256 为 `1620d866c9c9b16bd57959fb0c6e4050c7c0a72a10df1adb67b4dccb8225c17f`。生产修复及候选复验范围由制作人决定。完整 Release 双端矩阵及旧控制组仍按 `task_54e7af1f` 的批次执行。

## 静态检查

`rustfmt --edition 2024 --emit stdout crates/me-scene/src/animation_2d/blend_tree_tests.rs`、`git diff --cached --check`、`python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py` 均退出 `0`。架构检查报告 45 条既有体积警告。`git diff --cached --name-status -- docs` 仅列出本任务记录。
