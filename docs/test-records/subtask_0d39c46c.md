# subtask_0d39c46c · 恢复 BlendDual／BlendInterrupt 历史夹具

## 变更范围

- 从 `b3e8626` 恢复 `assets/animator-blend-2d/scenes/{BlendDual,BlendInterrupt}.mscene.ron`、`Animations/{BlendDual,BlendInterrupt}.controller.ron`、`Animations/{Calm,Focus,Idle,Charge,Dash,Cancel}.anim2d.ron`、`BlendAtlas.spriteatlas.ron`、`BlendSheet.png`、`truth.json` 和 13 个配对 `.meta`。上述简写均以 `assets/animator-blend-2d/` 为根。
- 相对任务基线新增 26 个文件，相对历史包无差异。保留场景 schema 7、全部 13 个 GUID、纹理导入设置和切片 ID。旧资产 `assets/sprite-canvas-animation/` 无差异。
- 按 `docs/designs/animator-blend-2d.md` §5.2～5.4 核对真值。BlendDual 为 F0/F29/F30/F43/F44/F59/F60；BlendInterrupt 为 F14/F15/F19/F29/F45/F52/F59/F70；旧 Animator 为 F29/F30。历史真值覆盖 17 个必测帧，含 F70 触发器消费断言（历史验证器用 `queued: false` 表示），并保留 F65 重入、Locked 三个样本和六条输入事件。补录项为零。

## 单任务验证

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --exit-code b3e8626 -- assets/animator-blend-2d` | 26 个文件与历史 Git 对象一致 | 0 |
| `git diff --cached --exit-code HEAD -- assets/sprite-canvas-animation` | 旧夹具无差异 | 0 |
| `python tmp/docs-artifacts/subtask_0d39c46c/audit_fixture.py` | 13 组资产侧车、18 处 GUID／路径引用、17 个规格帧及 F65、6 条输入事件匹配 | 0 |
| `npm run check:asset-meta` | Frostbound 检查 100 项，缺失和错误均为 0；本夹具的资产配对由定向脚本验证 | 0 |
| `python scripts/check-arch.py` | 26 个包通过，45 条既有文件长度警告 | 0 |
| `cargo test -q -p me-scene --test crew_subtask_0d39c46c -- --nocapture` | 1 通过，0 失败。现行加载器恢复 2 场景及 Sprite／Canvas 绑定，解析 2 控制器、6 动画、4 个图集切片、PNG、全部侧车和 JSON | 0 |
| `git diff --cached --check` | 通过 | 0 |

本地探针及脚本位于 `tmp/docs-artifacts/subtask_0d39c46c/`。复测时临时复制 `blend_fixture_probe.rs` 到 `crates/me-scene/tests/crew_subtask_0d39c46c.rs`，运行上表 Cargo 命令后移除该临时文件。探针结果见同目录 `me-scene-probe.log`。工作树中 `truth.json` 的 SHA-256 为 `fa0803bd790a03f1bf5b0ed7776933fe0f623b1ce1340ab37383b3ab4d43509e`。

## 待批次验证

Editor／Player 无头逐帧属性、离屏像素、Stop 后作者值和 Undo 栈，以及旧 Animator 硬切的运行结果待批次验证。当前分支缺少 §5.4 所列 `--verify-animator-blend-2d` 入口，批次联调需接入或恢复对应的无头验证入口。此项不影响资产包的历史一致性。
