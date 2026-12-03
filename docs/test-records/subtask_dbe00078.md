# subtask_dbe00078 · RI-01～08 独立复核

候选提交 `abeccee25392194bdbf9bdd0b12f3f842fc64dca`，Windows x86_64 Release；父单记录提交 `17a5695839c7e76ad79603fb226c63b3eca2ace4`。证据根目录 P 为 `G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-abeccee/`，候选清单为 `G:/work/github/MEgine/tmp/shared-release-candidates/abeccee/candidate.json`。本单未重建或修改夹具，使用已冻结的双端和 Cook 工件。

候选清单 SHA-256 `f67978624e7559b84e9ead47515545ae198f12a0e5f00471fc84d36c0399f8e3`，Editor `fd571744e54df668f24434a1ac9be9dea2ebba768b88ce866381a33a6ad08e5e`，Player `7971503d3b549b4270f0bdc16048324b32cd6a1ad6218ff7cf64f63a0fc5ab11`；fixture.json `3e573593dea336df7c6554d020e33d0196e419e4e92730314ed2776e4c246396`。实测输入 7 项、输出 13 项 SHA-256 全部匹配 fixture.json；双端 trace 指纹与父单记录一致。

| 用例 | 判定和证据（路径相对 P） |
| --- | --- |
| RI-01 | 通过已覆盖项：32/64/128 Hz、两模式及半圈；1.5H α=0.5，显示 (1,0.5,180°)，权威 (2,1,-170°)。`editor/trace.json`、`player/trace.json`，探针真值 `crates/me-scene/src/rigidbody_2d_interpolation_probe/cases.rs`。 |
| RI-02 | 通过：2.5H 两步 α=0.5，10.5H 八步 α=0；见双端 trace。 |
| RI-03 | 通过已覆盖项：双端逐字段对齐 98 固定步、68 事件，射线权威 toi=1.75、显示列未命中；探针断言触发与 CCD 接触的事件及步序。见双端 trace、`ri-compare.log` 和 `cases.rs`。 |
| RI-04 | 通过：S3 瞬移显示／权威均 (40,20,90°)，目标射线 toi=1.75，旧位未命中；运动学目标和重置、相机 Snap 有断言。见双端 trace。 |
| RI-05 | 通过：睡眠、唤醒状态、位姿及触发事件断言；见双端 trace。 |
| RI-06 | 部分通过：层级、独立刚体、镜像仿射及 Z、相机阻尼、像素边界均有真值断言；双端 1.5H 两模式 320×180 图像差异均为零。`ri-06-frames.json`、`editor/editor-game-*-1.5H.png`、`player/player-game-*-1.5H.png`。图像中有可见目标；仅相等不能独立证明所有像素位置正确。缺 Scene 同帧碰撞线框权威对齐证据，也缺 F0、2.5H、瞬移等 Game 同帧视觉证据；这些帧的数值断言不等于画面验收。 |
| RI-07 | 通过报告覆盖项：Editor 暂停刷新、Step、Resume、Stop、再 Play、停用启用与重设父链；Player 两模式启动与重新加载。`editor/editor-ri07.json`、`player/player-ri07.json`。 |
| RI-08 | 部分通过：200px 键盘操作、锁定态、事务、Undo/Redo、保存重开及 Stop 在 `editor/ri-08-authoring.json` 有断言；`crates/me-editor/src/headless_rigidbody_2d_interpolation/author.rs:128` 仅对目标刚体和变换做保存比较。`player/ri-08-authored-archive-f0.png` 为 640×360 单色画面，Player 退出 0 仅证明命令完成，无法证明 Interpolate 和其他场景／物理字段等值。缺合入前冻结旧二进制的默认 None、旧档轨迹、全场景及 Cook 后逐字段比较证据。 |

复核命令：

```powershell
$P = 'G:/work/github/MEgine/tmp/docs-artifacts/rigidbody-2d-interpolation/task_f5178fa2/release-abeccee'
python -B "$P/compare-traces.py" $P
python -B "$P/compare-frames.py" $P
```

两命令退出 0：26 组、124 帧、98 步、68 事件；两模式双端像素差均 0。第二条命令会重新写入临时 `ri-06-frames.json`。复现 RI-08 证据缺口：`G:/work/github/MEgine/tmp/shared-release-candidates/abeccee/me-player.exe --project "$P/cooked" --scene assets/scenes/RI08.mscene.bin --frames 0 --width 640 --height 360 --headless-capture "$P/player/ri-08-authored-archive-f0.png"`，首轮 `rigidbody-commands.json` 记录退出 0；现有 PNG 实测仅 1 种 RGB 色。应补可观测场景数据断言和旧档测试，不将此单色画面视为功能失败或字段正确的证明。

未修改产品代码。RI-06/08 覆盖缺口需要程序补探针并用同一候选或修复后新候选重测；本复核不宣称完整验收通过。
