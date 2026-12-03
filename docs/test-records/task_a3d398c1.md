# task_a3d398c1｜PC-03 两档 Release 视觉签收

按 [多边形碰撞体 UE §4](../designs/polygon-collider-2d-ue.md#4-离屏布置与验收) 接续原走查 `task_a2d4f0f3`（`a644789`、`4412a0f`）。**冻结 `abeccee` 的 PC-03 两档视觉及三种重叠拾取均通过。** 原 PC-06、PC-07 和 PC-03 作者事务通过项继续有效；原 `fd2f1e9` 闭合边遮挡保留为失败对照。本次只新增本记录。

## 两档判定

| 项目 | 1280×720 主档 | 880×640 补档 |
| --- | --- | --- |
| E3 闭合边 | V3 至 V0 两端手柄之间的 106 列连续有轮廓，红轴覆盖 0 列。 | 88 列连续有轮廓，红轴覆盖 0 列。 |
| 首错及清除 | 首图 E0/E2 虚线、两个边号和四臂交点可辨，Inspector 显示 `Edges 0 and 2 intersect`。释放 V1 后错误边、交点和提示清除，编号与实线轮廓可辨。四臂红像素由 `[7,6,6,7]` 降为 `[0,0,0,0]`。 | 首错边号、虚线、交点及 Inspector 文案同样可辨，修复后清除。四臂红像素同样由 `[7,6,6,7]` 降为 `[0,0,0,0]`。 |
| 作者事务 | V1 主键捕获并释放到 `(-1,1)`，Undo 深度 `0→1→0→1`。首错仅诊断一次，点与射线从未命中恢复为命中。E3 中点命中边 3，插入后选中 V4。 | 同主档。 |
| 近者优先 | 指针 `(567.5,444.5)`，E0 中点 3 px、V0 5 px，命中 E0 中点。 | 指针 `(407.5,404.5)`，距离及命中同主档。 |
| 异类等距 | 指针 `(566.5,444.5)`，V0 和 E0 中点各 4 px，命中 V0。 | 指针 `(406.5,404.5)`，距离及命中同主档。 |
| 同类等距 | 指针 `(564.5,442.5)`，V0、V5 均为 √8 px，命中较小索引 V0。 | 指针 `(404.5,402.5)`，距离及命中同主档。 |

E3 使用原始像素，沿边中心行及其上下各 1 px 扫描，扣除两端手柄，再单独验两端，均采到 `(205,205,205)`。同一采样口径下，`fd2f1e9` 主档为 15/106 列有中性轮廓、88 列有红轴，补档为 10/88、75 列。三种重叠用 Scene 后台真实移动事件的指针、8 px 半径内全部投影候选、`hit` 和 `hovered` 对账。两种等距场景赢得同一 V0，因此各档的 `kind`、`index` 原帧分别同哈希，事件坐标及等距竞争对象各异。

## 候选与原始证据

路径相对共享仓 `G:/work/github/MEgine`。QA 候选为 Windows x64 MSVC Release `abeccee25392194bdbf9bdd0b12f3f842fc64dca`，包含 `c9a7732`。构建退出 0，QA 机器复验和两档 Editor 退出均为 0，各档作者子例 6 通过／0 失败。

| 路径或对象 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/abeccee/candidate.json` | `f67978624e7559b84e9ead47515545ae198f12a0e5f00471fc84d36c0399f8e3` |
| 同目录 `me-editor.exe` | `fd571744e54df668f24434a1ac9be9dea2ebba768b88ce866381a33a6ad08e5e` |
| 同目录 `me-player.exe` | `7971503d3b549b4270f0bdc16048324b32cd6a1ad6218ff7cf64f63a0fc5ab11` |
| 交接目录 `handoff.json` | `b61916013cdfe99c4c1f0e86532d65fa9768bc7602dcf0c94f3312690ef675dc` |
| 交接目录 `receipt.json` | `baf8743254c4c4221842ffe7c7160c685e39560e9938c5600911da48bf9644cf` |
| 交接目录 `main/editor-scene-receipt.json` | `c69bfcdc1194c11f9ddca505846fc6bb24ffd2d3ff44734c2725d5b1aaa742d9` |
| 交接目录 `narrow/editor-scene-receipt.json` | `1c36ae69360f8a2e50e5f42901ee1a0171bca42df52e7514f578201d45ae6592` |

交接目录为 `tmp/docs-artifacts/polygon-collider-2d/task_e564dd69/handoff-task_a2d4f0f3/`。两档 `main/`、`narrow/` 下各有原帧 `pc03-loaded.png`、`pc03-repaired.png`、`pc06-overlap-distance.png`、`pc06-overlap-kind.png`、`pc06-overlap-index.png` 及对应事件。两份回执的全部夹具 BLAKE3 一致，自交夹具 `crossing` 为 `e4717ced57ac07d08f19effe67df5233235903f5216453cc3f69bdd2e71b7574`。旧失败原帧及 QA 汇总仍在 `tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/`。整批验收范围沿用 [QA 记录](task_e564dd69.md)。

## 本次校验和复跑

本次运行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_a3d398c1/check-pc03-release.py`，退出 `0`。对账冻结候选、QA 主回执、两档事件和 10 张原帧，计算 E3、首错像素及拾取排序；人工抽看两张长边 1024 px 的前后对照图。首次临时探针把无抓帧事件的 `frame` 当必填，退出 `1`；按实际回执格式跳过缺省字段后，完整校验通过。结果 `tmp/docs-artifacts/polygon-collider-2d/task_a3d398c1/pc03-release-visual.json` SHA-256 `1cae84dd011e4277e8e50a9b34d2dc2831210b9e35c3df98f8aada37a5bad7c0`。本次复用 QA 原帧和作者回放，未重新构建或启动 Editor／Player。

如需重新抓两档原帧，从任务仓根执行以下离屏命令，先按上表核对冻结 Editor SHA-256。

```powershell
$pc = 'G:/work/github/MEgine/tmp/shared-release-candidates/abeccee'
$out = "tmp/docs-artifacts/polygon-collider-2d/task_a3d398c1/replay-$([guid]::NewGuid().ToString('n'))"
& "$pc/me-editor.exe" --nographics --verify-polygon-collider-2d "$out/main" --polygon-collider-capture
& "$pc/me-editor.exe" --nographics --verify-polygon-collider-2d "$out/narrow" --polygon-collider-capture --polygon-collider-narrow
```
