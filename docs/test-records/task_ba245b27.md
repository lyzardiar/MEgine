# Animator 二维方向混合树骨骼缺轨回退

依据 [BT2D-02 第 4～5 条和 BT2D-04](../designs/animator-blend-tree-2d-directional.md)。

## 变更路径

- `crates/me-scene/src/animation_2d/runtime/player/blend_pose.rs` 从已解析的骨骼资产读取作者绑定姿态，供 Editor 和 Player 共用混合器填补缺轨。旋转沿主导子参考角求最短弧，平移和缩放使用同一作者绑定姿态。
- `crates/me-scene/src/animation_2d/pose.rs`、`crates/me-scene/src/sprite_parts_2d.rs`、`crates/me-scene/src/sprite_parts_2d/assets.rs` 复用共享骨架目录中的关节绑定姿态进行通道解析和缺轨回退。共享配件轮换仍使用同一骨架。
- `crates/me-scene/src/animation_2d/blend_tree_tests.rs` 迁入 `task_fc0d6af8` 提交 `d48bab5` 的三项定向断言，并检查中心独占时实际发布的关节姿态。`crates/me-scene/src/sprite_parts_2d/tests.rs` 从同一测试 Rig 构造共享骨架目录。

## 定向验证

```powershell
$dir = 'G:/work/github/MEgine/tmp/docs-artifacts/task_ba245b27'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
cargo test --locked --offline -q -p me-scene --lib directional_sampling_ -- --test-threads=1 --nocapture 2>&1 | Tee-Object -FilePath (Join-Path $dir 'directional-sampling.log')
exit $LASTEXITCODE
```

实现候选 `01dce237f88d479b52587b78fe019a5d982976c7` 经受管 Cargo Debug 无头验证，退出码 `0`，3 项通过、0 项失败，测试阶段用时 0.07 s。

| 定向项 | 实测结果 |
| --- | --- |
| 30／60／120 ticks/s 共享时钟 | C／E／N 共用状态秒数，F1 raw tick 为 0.5／1／2。F8 的状态时间为 0.133333333 s，E 的 8／60 s 参考周期回环，相位为 0。切换主导子期间状态时间持续推进。 |
| 双向最短弧 | E／N 原始采样角为 +174°／−174°，分别以约 0.75 权重主导时输出 +177°／−177°。 |
| 缺轨作者角 | 先发布 N 独占的 −174°。作者绑定角为 150°，C／N 权重 0.75／0.25 时发布 159°，C 独占时发布 150°。 |

原始日志位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_ba245b27/directional-sampling.log`，SHA-256 为 `a3b08698b3073b504545a2830507cac79da4a4ee8e966583e22d3fc6d77fae3a`。Cargo 提示工作区依赖 `me-nav` 未使用。

## 静态检查

- 对 6 个修改的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，语法检查全部退出 `0`。
- `python scripts/check-arch.py` 退出 `0`，26 个 crate 通过，报告 45 条文件体积警告。原始日志位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_ba245b27/check-arch.log`。
- `git diff --cached --check` 和 `npm run check:asset-meta` 均退出 `0`，资产门禁报告 0 错误。`git diff --cached --name-status -- docs` 仅列出本任务记录。

## 待批次验证

本单验证覆盖共享运行时。Editor／Player 发布构建和场景矩阵由批次验证。候选复验应覆盖场景 Cook 绑定、运行时姿态发布及既有外层过渡和共享部件换装。
