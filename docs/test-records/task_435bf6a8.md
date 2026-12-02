# task_435bf6a8 · Canvas 内联精灵 IS-03 与 LK 固定字体夹具

按 `docs/designs/canvas-text-inline-sprites.md` §5 和 `docs/designs/canvas-text-links.md` §1.3、§3、§4.2 修订 `assets/canvas-text-inline-sprites/truth.json`、场景资产和 `scripts/verify-canvas-inline-sprites.py`。IS-03 的三个输入从独立会话开始。活跃 `LinkMatrix.mscene.ron` 写 v34，原 GUID 保留。LK-09 使用新侧车登记的 `LinkMatrixLegacy33.mscene.ron`，场景原始字节与变更前 v33 完全一致。准备 LK 副本时同时复制两场景及侧车。

| 检查 | 实际结果 |
| --- | --- |
| `python -B scripts/verify-canvas-inline-sprites.py check-inputs` | 退出 0，16 个用例、54 个检查点、11 个侧车。IS、LK 隔离副本准备均退出 0。 |
| 冻结 Player，IS-03，320×180／640×360 | 6 次进程均退出 0。行外点 1 次父按钮、0 链接；透明孔 1 次 `reward`、0 父按钮；按压后通过缩窄隔离遮罩裁出，恰 1 次 `ClippedOrMovedOut`、0 点击。 |
| 冻结 Editor Game 与 Player，LK，1280×720／960×540 | 活跃场景的两点正常色均为 `[61,185,255,255]`。v33 对照保留字面量标签，双端链接正常色像素数均为 0，Player 点击无链接事件。指定像素由 Editor 正常发布固定字体的离屏 Game 区域取样。 |
| 严格对账 | 两档合计接受 6 条期望、拒绝 6 条反例。保留通用 Editor 探针缺少固定字体时的取样和完整帧差异，LK 本轮门禁为指定像素及 v33 零链接。 |

只复用原测试版本 `72995a9` 的 Windows x64 Release Editor／Player，复核两端二进制 SHA-256。相对该候选，关键 Canvas、Player 输入和场景升级代码无差异。实际 argv、退出码、帧指纹、原失败回执指纹和复现脚本见主工作区 `tmp/docs-artifacts/canvas-text-inline-sprites/task_435bf6a8/run-ba1819da/retest-index.json`。索引 SHA-256 为 `b9522cd727e18d9db7d3bb51fe91ccdc62453d1ffd331087967cacc13f1e8d79`。完整三端回归及 Cook 待原批次，业务源码未改。
