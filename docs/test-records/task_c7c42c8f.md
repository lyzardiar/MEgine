# task_c7c42c8f · Canvas 内联精灵双端对账

验收范围为 [内联精灵规格 §4～5](../designs/canvas-text-inline-sprites.md) 的 IS-01～06 双端运行证据。本单只提交测试记录，业务源码无改动。

使用同源 Windows x64 Release 候选 `3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4`。候选清单 SHA-256 为 `98fc6554c29b80fa3663b3dde324e1f42e6f4a541d129f4f0ee74e51adbf7551`。Editor 为 `23d23b27e3352dbacd0d23b438691882f9240977b95016c24f6c05ea812d2de2`，Player 为 `02731f57a6d07c7e7549e0f4ea9129fe935529d2dbb5a03fcaa1ae18cd8e33d2`。Editor 本轮采集，Player 复用 task_b2d047ea 的同候选原生回执。

| 用例 | 320×180 与 640×360 双端结果 |
| --- | --- |
| IS-01～02 | preferred 为 `61×24`，基线 `58`，图标盒 `[75,46,16,12]`。折行宽 `30／26`，基线 `58／82`，高图标行高 `31`。 |
| IS-03 | 透明孔触发 `reward` 一次，行外点仅触发父按钮一次，按压后裁出触发一次 `ClippedOrMovedOut`。三个分支各用独立会话，父按钮计数 `0／1／0`。 |
| IS-04 | 有 alt、空 alt、切片失效的名称分别为 `中金币A`、`中A`、`中金币A`。密码节点无值。 |
| IS-05 | mixed 与 link 各用一个会话完成图集、换页、源回退、占位、恢复及错误 GUID 取证，代际均为 `1→6`，采样来源一致。 |
| IS-06 | 关闭开关后旧标记按字面保留。两端图像一致。 |

Editor 与 Player 各通过 50 个检查点，50 对完整帧最大通道差均为 **0 LSB**，实际度量、语义和事件字段一致。Editor 采集退出 `0`，复用的 Player 原生入口及驱动均退出 `0`。交叉对账脚本退出 `0`。制作人在主工作区复算已保全的帧，输出到独立回执，退出 `0` 且两个回执 SHA-256 一致。

从候选源码树使用新的输出目录复跑 Editor 采集。原交叉对账命令为 `crew-build -- python -B "$out/cross.py"`。从主工作区复跑时使用保全的 `editor-3e7508a/`，另存输出以留存原始回执。

```powershell
$commit = '3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4'
$out = 'tmp/docs-artifacts/canvas-text-inline-sprites/task_c7c42c8f'
$editor = "G:/work/github/MEgine/target/candidate-validation/$commit/windows-x64-release/me-editor.exe"
crew-build -- python -B scripts/verify-canvas-inline-sprites.py capture-editor --binary $editor --candidate $commit --output "$out/editor-3e7508a-repro"
```

主工作区证据位于 `tmp/docs-artifacts/canvas-text-inline-sprites/task_c7c42c8f/`，包含 `cross.py`、原始 `cross-3e7508a.json` 和制作人复算回执 `cross-3e7508a-producer.json`。双份回执 SHA-256 均为 `20410c4b85de452d5b055bedf12b2221a11db445e2fb0333bc42da749acab688`。Player 官方报告见 task_b2d047ea 的 `release-3e7508a/directed-recheck/player-is/player.json`，SHA-256 为 `0c6077c24b929589d38b2e56940051fdfeb463ff6b0322c1487381a525246713`。

`083da9a` 的 12 次静态零差及六次读屏证据留作历史对照。此前中断的队列请求记为未执行。独立包内图集解析和坏切片发布验证由 task_a4087fad 交付。
