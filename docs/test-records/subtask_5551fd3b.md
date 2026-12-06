# subtask_5551fd3b：Input Actions Release Player 真值复验

候选 `6bf8a3eece9a5ed891de11951177e576213c6b72`，复用 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-player.exe`，SHA-256 `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`，Release、x86_64-pc-windows-msvc，未重新编译。工作树 HEAD `5940614c71d524de1ecfa65b64a765ef0df99360`；回放夹具和脚本来自本工作树。证据根目录 E=`G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/player`。

## 命令和实际结果

- `python scripts/run-input-action-truth.py --player G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-player.exe --out G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/player/1280 --width 1280 --height 720`：退出 0。
- `python scripts/run-input-action-truth.py --player G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-player.exe --out G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/player/1024 --width 1024 --height 768`：退出 0。
- `python G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/player/extra.py`：退出 0。逐项实际进程命令和退出码见 E 下各尺寸 `swap.log`、`corrupt-check.log`、`f14.log`、`f15.log`、`f17.log`；完整指纹清单见 `extra-summary.log`。

两尺寸 F01–F18 均按序 PASS，F16 前置链 16/16 PASS，新进程 RB-REOPEN PASS。F14 的动作事件为空，Jump 标签 Space；F15 事件为空、Jump 标签 Space；F16 同帧动作事件为空、标签 K，快照包含 Jump 主槽 Key(K)；F17 组合输入总事件恰为 Jump Started、Released；F18 组合输入总事件恰为 Jump Started、Released，标签 Space，落盘 `overrides: []`。独立 RB-SWAP 事件为空且 Jump=E、Interact=Space；RB-CORRUPT 两尺寸退出 0、各一条 CorruptInputOverrides、原文 `broken_ron(((` 保留、Space 标签及 Started/Released 通过。源 `assets/input-action-bindings/ProjectSettings/InputActions.ron` 回放前后 SHA-256 不变，值 `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379`，运行副本也经驱动验证不变。

## 画面与覆盖界限

E 下每尺寸保存 `f14.png`、`f15.png`、`f16.png`、`f17.png`、`full.png`（F18）、`reopen.png`、`swap.png`、`corrupt-check.png` 原帧及对应日志。1280 的离屏状态帧抽查可见 F14 取消提示和 Space，F15 冲突卡及 Interact，F16 K 和 Custom 标记，F18 Space；这不是颜色、像素尺寸或持续时间的自动断言，1024 原帧已保存未目视逐项验证。所有原帧和日志 SHA-256 在 E/extra-summary.log 中逐项登记；两尺寸 F16 快照 SHA-256 均为 `768421e750646a9dfbe100ece1ee1a92575a2b8ca3e883783fbccad400fbb741`，F18 空覆盖均为 `a02f8d2c005765b736844b62495a1aeb0baef2bcbff45af1dcf674b9876ce2b9`。

IAB-07 的超时与监听动画、IAB-08 的 Unbind Other、IAB-09 的装饰几何/计时、IAB-10 的恢复首帧装饰、IAB-11 的单槽/单动作重置及 Editor Play/Stop 本轮未分别断言。F17 和 F18 将旧、新键组合在同一帧，只断言总事件；不能凭此单独证明各键来源。F15 未程序断言冲突状态字段或 Interact 未变化。未执行 Player 原生窗口事件链。以上为覆盖缺口，不将其记为通过；未发现已执行断言失败。

补充分键探针：`python G:/work/github/MEgine/tmp/docs-artifacts/task_2d90962b/player/key-separation.py` 退出 0。两尺寸从相同完整前置链分别断言 F17 松开 K 后旧 Space 零事件、新 K 恰好 Started/Released；F18 重置后旧 K 零事件、Space 恰好 Started/Released，均 PASS，补齐上文组合帧的逐键来源缺口。E 下 `1280/` 和 `1024/` 的 `f17-keys.*`、`f18-keys.*` 保存探针、日志和原帧，指纹追加于 `extra-summary.log`。
