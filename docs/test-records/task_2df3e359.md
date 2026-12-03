# task_2df3e359 · 2D 蒙皮权重笔刷 WB-05 共享 Release 补验

## 候选与范围

- 集成提交 `cfdc9ec52ddc46cd3c1210503639fb7c7f84d0c2`，树 `89bba1cf480328d9bd7b1ec6040fca2c9bcb3c7d`。本地主工作区和远端项目集成分支 `rewrite/v2` 一致，包含修复 `b2da4caddffe00136d665bf84904db1630eda8de`。远端默认分支 `main` 为初始提交 `35136de`，项目的有效集成版本位于 `rewrite/v2`。
- 按 `docs/designs/sprite-skinning-2d-weight-brush.md` 的 WB-01～05 及 `docs/test-records/task_21cdb31c.md` 的合入后共享 Release 补验执行。范围涉及 `crates/me-editor/src/scene_skin2d_overlay.rs`、`crates/me-editor/src/inspector_skin2d/brush_overlay.rs`、`crates/me-editor/src/headless_skinning_2d/weight_brush_replay.rs` 和 `scripts/verify-sprite-skin-weight-brush.py`。本单提交此分片回执。
- 共享仓库根为 `G:/work/github/MEgine`。候选目录为 `tmp/shared-release-candidates/cfdc9ec/`，证据目录为 `tmp/docs-artifacts/task_2df3e359/cfdc9ec/`。
- 检查现有冻结候选的构建输入，未命中同源产物。相对上游 `0639652` 存在 WB-05 和渲染源码差异。使用继承的共享 `target/` 增量编译，Windows x64 MSVC Release，rustc 1.100.1。命令 `cargo build --locked --offline --release --message-format=short -p me-cli -p me-editor -p me-player` 退出 0，详见证据目录的 `build.log` 与 `build-exit.txt`。

| 文件 | SHA-256 |
| --- | --- |
| `Cargo.lock` | `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1` |
| `candidate.json` | `8660db3c360649cd9d4e2a3de58dcb4f8a70a56570326201bf43992978db18d0` |
| `me-cli.exe` | `c9e88390cedb3fcb1a4bf717e6854d6cd39e4cbbfa2bbaae7c69c74b70ad7330` |
| `me-editor.exe` | `01e4de27e768f8a044ca268ee5c2d7b1223bd0bed751255298822df8e0d94162` |
| `me-player.exe` | `5de5548da2bf9466686304a4b09b1bf6c4d1307dc98e96d033c06fb3cab1e884` |

## 无头执行

```powershell
$root = 'G:/work/github/MEgine'
$candidate = "$root/tmp/shared-release-candidates/cfdc9ec"
$out = "$root/tmp/docs-artifacts/task_2df3e359/cfdc9ec/wb"
crew-build -- python -B scripts/verify-sprite-skin-weight-brush.py --binary-dir $candidate --out $out
```

脚本退出 0。Editor `--nographics --verify-sprite-skin-weight-brush`、两次 Cook、四次 Player `--headless-capture` 均退出 0，逐条参数见 `wb/verification.json`。三个实测二进制 SHA-256 均与冻结清单一致。适配器为 Vulkan / AMD Radeon RX 6800 XT，vendor 4098，device 29631。脚本日志和退出码保存在 `verify.log`、`verify-exit.txt`。

## 实测结果

以下相对路径基于证据目录。六张 WB-05 帧均为 880×640。抽检拖动和负权重两张原始帧，并核对报告中的窄栏焦点、命中框和布局断点。

| 用例 | 判定及关键指标 | 证据 |
| --- | --- | --- |
| WB-01～03 正式门禁 | 通过。11 对夹具、128 个源纹素、4 个场景通过，笔刷状态、轨迹、编辑历史与非法输入断言通过。 | `wb/report.json`、`wb/verification.json` |
| WB-04 双端隔离与对账 | 通过。编辑前后 F0/F30 的四组 Editor Game／Player 全帧 RGBA 分别一致。编辑前后 F0 一致，F30 变化 166 像素。八份几何最大误差 0.0000035763 px，F30 采样真值通过。 | `wb/before/`、`wb/after/`、`wb/verification.json` |
| WB-05 Scene 拖动 | 通过。Forearm (#2)／Add／8 px／50%，左右圆弧各命中 11/11，上下切线各命中 19/19。两条变化读数 `v0 0 → 0.5`、`v1 0.5 → 0.75` 在同帧可读。 | `wb/scene/drag.png`、`wb/report.json` 的 `scene.drag` |
| WB-05 负权重 | 通过。Scene 两行、Inspector 三行，均完整呈现 `InvalidWeights at vertex 0 (joint Some(1)): slot 0 must have a finite nonnegative weight`，禁用入口同框。按下期间未捕获，Scene 与 Inspector 保存后的 Rig BLAKE3 与注入后基准一致，元数据哈希一致。 | `wb/scene/invalid.png`、`wb/report.json` 的 `scene.invalid` 与 `faults.negative` |
| WB-05 220 px 窄栏 | 通过。Tab 六步、Shift+Tab 五步均命中完整可见焦点。正向入口滚动 859→863，反向 Joint 滚动 965→946。 | `wb/scene/narrow-tab.png`、`wb/scene/narrow-shift-tab.png`、`wb/report.json` 的 `inspector.keyboard` |
| WB-05 239／240 px 断点 | 通过。239 px 时 Radius／Strength 上下排列，y 为 104／131。240 px 时两控件水平分列，y 均为 93。 | `wb/scene/width-239.png`、`wb/scene/width-240.png`、`wb/report.json` 的 `inspector.breakpoints` |

- `wb/report.json` SHA-256 `c123c78e4b0012486b27aea907f376ac467a9291d5afbc0101204f81c583b5b1`。
- `wb/verification.json` SHA-256 `0304052f777a3320d90d50a1d41befccee64b3a9e44d91403c0f4b43b64cba17`。

本单无失败或待测用例。单独的蒙皮、动画、图集 Editor 入口与 Camera Stack 窄栏焦点沿用 `docs/test-records/task_32427295.md` 在 `0639652` 上的历史通过记录。由于集成版本另有渲染差异，这些入口的历史结果仅覆盖原候选。本单的 WB-01～05 结论全部来自 `cfdc9ec`。
