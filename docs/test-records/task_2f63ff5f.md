# task_2f63ff5f · RigidBody2D Inspector 与 Game 同帧视觉签收

通过。按 [固定步显示插值规格](../designs/rigidbody-2d-interpolation.md) §1、§3、RI-06 与 RI-08 检查冻结的 Windows x86_64 MSVC Release Editor。复用 `task_5aa36f53` 的离屏原始证据，本任务新增此记录。

## 候选与证据指纹

共享根目录为 `G:/work/github/MEgine/tmp/`。下表路径相对于该目录，SHA-256 均在本次签收时重新计算。

| 文件 | SHA-256 |
| --- | --- |
| `shared-release-candidates/406a21d/me-editor.exe` | `42cd8d0f719704e064e707a13acf746bc51cb79083455c00535da0179c7abc89` |
| `shared-release-candidates/406a21d/candidate.json` | `670099916b5e2948af6cb923b1e28a3b955bc6fab44f1b50365a75707b77b140` |
| `docs-artifacts/task_5aa36f53/ri06-editor/ri-06-frames.json` | `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564` |
| `docs-artifacts/task_5aa36f53/ri06-editor/trace.json` | `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4` |
| `docs-artifacts/task_5aa36f53/ri06-editor/ri-08-authoring.json` | `f226f6dbc236119c66e86a5a773865c24d968f1695095bc9f24723d900a49cfa` |
| `docs-artifacts/task_5aa36f53/composite-play/editor-play-fallback-receipt.json` | `efc8789ff947ad9221f55d1deea8b57d24f5bc3145bd14d0f27672ef61d02ff8` |

候选源码提交为 `406a21d64afc9e0463349f92b4c859afe94a4c15`。Editor SHA-256 同时匹配候选清单与复合 Play 报告。

## RI-08 · Inspector 作者态

`ri06-editor/ri-08-authoring.json` 记录 200 逻辑像素栏宽、`184×24` 逻辑像素枚举控件与 10 个检查点，退出码 `0`。逐张解码核对了七张 `880×640` 原图的 RGBA BLAKE3，全部匹配。抽检判定如下，帧名前缀为 `ri-08-`。

| 帧 | 实测判定 |
| --- | --- |
| `01-keyboard-focus` | `Interpolation` 完整显示在值控件上方、`Body Type` 后，当前值 `None` 和粉色焦点描边清晰，固定步延迟说明完整。 |
| `02-keyboard-popup` | 两项依次为 `None` 和 `Interpolate`，完整可读。勾选标记保留在 `None`，键盘高亮落在 `Interpolate`。 |
| `03-fixed-locked` | `Fixed` 保留灰显的 `Interpolate`，仅适用于可移动刚体的说明完整。 |
| `04-play-locked`、`05-pause-locked`、`06-step-locked` | 标签与保存值可辨，控件灰显且无下拉箭头。Play 有只读说明，Pause 与 Step 有单步提示。生产输入回放断言表明点击、键盘提交和 Tab 均无法编辑该行。 |
| `07-stop-restored` | `None` 与下拉箭头恢复，选中项、位姿、脏标记以及撤销／重做栈随编辑现场恢复。 |

键盘选择 `Interpolate` 产生一条事务。Esc、重选同值与只读输入不新增事务。Undo／Redo 与 RON 保存重开由同一报告记录通过。

## RI-06 · Game 与 Scene 同帧

复核 `None` 与 `Interpolate` 各 6 个帧 ID，分别为 `F0`、`1.5H`、`2.5H`、`teleport-pending`、`teleport-committed`、`teleport-resumed`。每对原图使用 `editor-game-<帧ID>.png` 与 `editor-scene-<帧ID>.png`。24 张原图指纹和 26 组轨迹对账通过，独立碰撞体线框各象限最少 10 个笔画像素。两种模式在全部 6 个对应帧的权威位姿与 Scene 线框中心一致。

| Interpolate 帧 ID | 显示帧／固定步／α | Game 提取值（世界坐标） | Scene 权威线框中心（图像像素） |
| --- | --- | --- | --- |
| `Interpolate-1.5H` | `3 / 1 / 0.5` | 目标 `(1, 0.5)`，继承子节点 `(0, 0.5, 3)`，独立刚体子节点 `(2, 5, 1)`，相机 `(4, -1.5)`。独立子节点在该帧取景外，位置由提取报告确认。 | 对齐权威 XY `(2, 1)`，中心 `(160, 90)`。 |
| `Interpolate-2.5H` | `5 / 2 / 0.5` | 目标 `(3, 1.5)`，继承子节点约 `(2.06031, 1.15798, 3)`，独立刚体子节点 `(6, 5, 1)` 并贡献 40 个像素，相机 `(6, -0.5)`。 | 对齐权威 XY `(4, 2)`，中心 `(185, 77.5)`。 |
| `Interpolate-teleport-committed` | `3 / 3 / 0` | 目标 `(40, 20)`、继承子节点 `(40, 21, 3)`、相机 `(43, 18)` 同帧到位。 | 对齐权威 XY `(40, 20)`，中心 `(147.5, 90)`。 |

补充复核同一 Editor 的 `composite-play/`。`play-f1-active` 至 `play-f6-deleted` 共 6 个固定步，覆盖启用、禁用、重新启用、构建失败、恢复和删除。21 张 PNG 的指纹及尺寸通过，独立回退线框与 Rapier 形状对齐，轮廓外及意外笔画像素均为 0。

## 校验与复现

本次运行下列共享证据审计，均退出 `0`。另对 RI-08 的七张 PNG 用 Pillow 解码后校验报告中的 `rgba_blake3`，并用 RI-06 的帧 ID、模式和显示帧索引对账三种实体与相机的实际提取结果，退出 `0`。

```powershell
$artifacts = 'G:/work/github/MEgine/tmp/docs-artifacts'
$evidence = "$artifacts/task_5aa36f53"
python -B "$artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py" "$evidence/ri06-editor"
python -B "$artifacts/composite-collider-2d/task_b5fecede/audit-play.py" "$evidence/composite-play"
```

如需再生成离屏证据，使用以下候选命令。`$fixture` 指向 `task_5aa36f53` 工作树下 `tmp/docs-artifacts/task_5aa36f53/source`。`$out` 使用当前工作树 `tmp/docs-artifacts/` 内的新目录。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/406a21d/me-editor.exe'
& $editor --nographics --project $fixture --verify-rigidbody-2d-interpolation "$out/ri06-editor"
& $editor --nographics --verify-composite-collider-2d "$out/composite-play" --composite-collider-play-scene-only
```

签收适用于上述冻结 Editor。跨包 Cook、Player 和 RI-08 旧二进制迁移与 Cook 数据等值由原 QA 单继续验收。本次复核使用共享产物，未重新构建候选。
