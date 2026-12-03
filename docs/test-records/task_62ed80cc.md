# task_62ed80cc · 2D 蒙皮权重笔刷 WB-05 修复后帧面复审

**判定通过。** 原 `0639652` 上的两项差异已关闭。拖动胶囊与两项权重变化同屏可辨，Scene 与 Inspector 的禁用原因完整显示。220 px 双向焦点跟随、239／240 px 断点及同候选 Game 辅助层隔离均通过。

## 候选与范围

- 签收 [共享 Release 补验回执](task_2df3e359.md) `768b9a7e02eb02541c31b2f6173ca9f5e5daaeb1`。在 Windows x64 Release 冻结候选 `cfdc9ec52ddc46cd3c1210503639fb7c7f84d0c2` 上，按 [前次复审](task_5e6e7337.md)、[WB-05](../designs/sprite-skinning-2d-weight-brush.md#5-共用无头验收) 和 [Scene 状态图例](../designs/sprite-skinning-2d-weight-brush-ue.md) §1～4 判定。QA 报告的适配器为 Vulkan / AMD Radeon RX 6800 XT。
- 证据路径相对 `G:/work/github/MEgine`。候选位于 `tmp/shared-release-candidates/cfdc9ec/`，下表的帧和报告位于 `tmp/docs-artifacts/task_2df3e359/cfdc9ec/wb/`。重算的清单、报告 SHA-256 与 QA 回执一致，Editor、Player、CLI SHA-256 与冻结清单及运行报告一致。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `8660db3c360649cd9d4e2a3de58dcb4f8a70a56570326201bf43992978db18d0` |
| `report.json` | `c123c78e4b0012486b27aea907f376ac467a9291d5afbc0101204f81c583b5b1` |
| `verification.json` | `0304052f777a3320d90d50a1d41befccee64b3a9e44d91403c0f4b43b64cba17` |

## 逐项复审

| 验收项 | 判定及实测 | 帧与报告字段 |
| --- | --- | --- |
| 拖动胶囊与读数 | 通过。直接查看原始 `880×640` 帧，胶囊上下切线和两端圆弧均可辨，左侧明细与胶囊分开。`v0 0 → 0.5`、`v1 0.5 → 0.75` 与两枚变化菱形同屏，状态明确标示 `Forearm (#2)`。独立重算原帧轮廓像素，两侧圆弧各 11/11，上下切线各 19/19。 | `scene/drag.png`、`report.json` 的 `scene.drag.{outline_samples,readouts,observation}` |
| Scene 与 Inspector 禁用说明 | 通过。直接查看原始帧，Scene 两行、Inspector 在灰色 `Paint Weights` 入口下三行，均完整读出 `InvalidWeights at vertex 0 (joint Some(1)): slot 0 must have a finite nonnegative weight`。两处末行 `weight` 可见。报告的文本框均在裁剪区内，非法笔画未捕获，Rig 保存前后哈希一致。 | `scene/invalid.png`、`report.json` 的 `scene.invalid`、`faults.negative` |
| 220 px 双向焦点 | 通过。Tab 依次经过入口、Joint、Add、Subtract、Radius 和 Strength，Shift+Tab 逆序回到入口。逐步核算 11 个焦点控件的完整命中框均落入可视区。正向入口滚动 859 → 863，反向 Joint 滚动 965 → 946。代表帧关联的焦点分别为 Strength 和 Joint。 | `scene/narrow-tab.png`、`scene/narrow-shift-tab.png`、`report.json` 的 `scene.narrow-tab`、`scene.narrow-shift-tab`、`inspector.keyboard` |
| 239／240 px 断点 | 通过。239 px 为纵排，Radius／Strength 的 y 为 104／131。240 px 为横排，两控件 y 均为 93，x 分别为 720／834。对应帧的报告宽度与控件坐标一致。 | `scene/width-239.png`、`scene/width-240.png`、`report.json` 的 `scene.width-239`、`scene.width-240`、`inspector.breakpoints` |
| 同候选 Game 辅助层隔离 | 通过。活动笔画探针 `game_overlay_absent=true`。重新解码编辑前后各两组 `320×180` Game 帧，Editor／Player 四组全帧 RGBA 一致，编辑前后 F0 一致，F30 差 166 像素。 | `{before,after}/{editor,player}-f{0,30}.png`、`report.json` 的 `math.game_overlay_absent`、`verification.json` 的 `checks.WB-04` |

## 执行与证据

- `python -B tmp/docs-artifacts/task_62ed80cc/recheck.py` 退出 `0`。脚本、`recheck.log` 与 `recheck-exit.txt` 保存在本任务工作树的 `tmp/docs-artifacts/task_62ed80cc/`。脚本解码六张原帧并记录各帧 SHA-256。拖动和禁用两帧直接目视，另四帧通过文件与报告对应关系、焦点命中框及控件坐标复核。
- 复用 QA 同候选的七条无头命令及实际退出码，均为 `0`。需要重采时，从仓库根运行 `crew-build -- python -B scripts/verify-sprite-skin-weight-brush.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/cfdc9ec --out tmp/docs-artifacts/task_62ed80cc/wb-replay`。
- 本任务仅提交此回执。复审范围内无失败、待测或待修项。本轮未重跑 Release 构建或整批验收。
