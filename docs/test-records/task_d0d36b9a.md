# task_d0d36b9a · 2D 拖尾视觉复审

指定画面通过。TR-02、TR-03、TR-06、TR-07 在 Editor Game 和 Player 的实际色靶通过。TR-08 的 Editor Pause／Step／Stop、作者字段恢复及撤销通过。完整 TR-08 旧档回归缺少基线，比较器退出 1。

## 候选与证据

依据 [拖尾规格 §4.2–4.3](../designs/trail-renderer-2d.md) 和 [拖尾 UE 图例](../designs/trail-renderer-2d-ue.md)。[拖尾 QA 记录](task_150863af.md) 未冻结修复后候选。其历史 `03d01d5` 候选和原报告已不在共享路径。本次复用 QA 共享 Windows x86_64 MSVC Release 默认配置 `e33fbfafbae119342aa3eb1f453bc6415e5f55e8`，从同一源码的 Editor 与 Player 新采证据。相对本任务取版 `29d799f86e16ad1bee1ffd812207091b832d67c3`，拖尾源码、测试项目 `assets/sprite-mask-2d`、根 Cargo.toml 和锁文件无差异。其余源码差异为渲染纹理、表面效应器及通用抓图的 Inspector 滚动参数。结论绑定到实际运行的共享候选。

| 文件 | 实测 SHA-256 |
| --- | --- |
| `candidate.json` | `6ec1f1e7473110dc4aceeba50ececfd7c46c7461728fbb6ae907304174e0fe10` |
| `me-editor.exe` | `70e0911095c7fdb98730aa793a22f5b97af2918f8004518260dc4a0a456c76ed` |
| `me-player.exe` | `bd3c992df4a69114b6e0aa6c508fa653e3244d3bd0c9cfbc56c697d9e590f14d` |
| `editor/report.json` | `166952ee6078f06cad52b9583e8498e495a70fb5231e633a99d68488efdab665` |
| `player/report.json` | `e138c4860a4b216f7e81e702997f32957bd32bbdb2e2081fa039e19a27efe41d` |
| `verdict.json` | `84bf30a2374bb6acedeb54f490cc750bb9526731f904550ea331082073b8740f` |

## 逐案判定

以下为直接解码对应 PNG 的实测值。K＝黑 `(0,0,0,255)`，G＝绿 `(0,255,0,255)`，M＝品红 `(255,0,255,255)`，Y＝黄 `(255,255,0,255)`，B＝蓝 `(0,0,255,255)`，W＝白 `(255,255,255,255)`。灰值为相同 RGB、Alpha 255。

| 用例 | 帧、探针与实测判定 |
| --- | --- |
| **TR-02 尖角** | 两端 `s1 (21,48)=K`。`s2 (18,48)、(21,48)、(20,45)=G`，外侧 `(22,48)=K`。直角截面 `(2,2)/(6,-2)`。锐角 `TR-02.acute/s2` 从实际三角形重算，入、出边截面均为 `(0.051650,0.640729)/(7.948350,-0.640729)`，偏移为 4 个世界单位（浮点差约 `8×10⁻⁸`）。反向 `TR-02.reversal/s2` 有四个有限三角形，入边与出边各自平头，连接三角形为 0。 |
| **TR-03 断段** | 以 `(18,47)、(25,47)、(34,47)` 为探针，两端 `s2` 为 `M,K,K`，`s3` 为 `M,K,M`。瞬移后孤点无覆盖，下一步新段出现，中间空隙仍为黑。等阈值子案通过。 |
| **TR-06 遮挡** | 两端 `s3` 的 `(16..19,47)` 为 `M,Y,G,M`，实际顺序蓝 → 拖尾 → 黄 → 绿。`TR-06.disabled_group/s3` 为 `M,Y,Y,M`，实际顺序蓝 → 绿 → 拖尾 → 黄。`TR-06.same_entity/s3` 的同键 Sprite 先于 Trail。 |
| **TR-07 冻结** | 两端 `before_trail` 的 `(16,47)=B`，实际 Draw 事件 1。`through_trail` 的 `(16,47)=(18,47)=M`，拖尾实际 Draw 事件 2。`last` 的 `(18,47)=G`，黄、绿后续来源属于事件 3。`last` 与实时 `s3`、`last_after_live_change` 的 49,152 RGBA 字节完全一致。解除冻结后 `live_after_release (16,47)=W`，每端 12 个像素改变。 |
| **TR-08 Pause／Step** | Editor 的 `paused_s2` 与 `pause_1`～`pause_3` 整靶逐字节一致，`(18,47)` 均为灰 207。报告 `pause_sample_time` 通过，会话经过时间和下一采样时刻均为 `0.375 s`，保留出生步 0、2。单步只执行 `s3`，`step_s3` 的 `(18,47)` 灰 152、`(22,47)` 灰 233。 |
| **TR-08 Stop／重播** | Editor 首个 Stop 呈现 `stopped` 与 `edit_before`、再次 Play 的 `restart` 整靶逐字节一致，`(18,47)`、`(22,47)` 均为 K。作者回放实测 11 个作者字段、实体名和脏标恢复，撤销栈恢复并可执行 `Author rename`。重播首步 `s0` 重新种点。作者恢复取证于同一次无头回放的字段和事务断言，PNG 仅包含 Game 视口，未采集 Stop 前后的 Inspector 控件画面。 |

Editor 放大对照图已抽检，覆盖上表各组关键帧。图版仅供定位，像素与整靶判定使用原始 PNG。

## 复现与未通过项

从仓库根目录运行。复跑时可调整输出目录后缀以保留原始证据。

```powershell
$root = 'G:/work/github/MEgine'
$c = "$root/tmp/shared-release-candidates/e33fbfaf"
$d = "$root/tmp/docs-artifacts/trail-renderer-2d/task_d0d36b9a"
& "$c/me-editor.exe" --verify-trail-renderer-2d "$d/editor"
& "$c/me-player.exe" --verify-trail-renderer-2d "$d/player"
python scripts/verify-trail-renderer-2d.py --editor "$d/editor/report.json" --player "$d/player/report.json" --output "$d/verdict.json"
python "$d/inspect-pixels.py" $d
python scripts/test-verify-trail-renderer-2d.py
```

- Editor 与 Player 各退出 0，各写出 17 个原始用例。独立比较器的 15 个汇总项为 14 通过、1 失败，退出 1。TR-08 的 `editor_author` 通过，11 条差异均指向旧档证据缺项。直接像素复核退出 0，比较器合成测试 17 项通过，退出 0。
- 完整 TR-08 要求旧 RON／v40 二进制的双端基线与加载后帧。历史基线候选 `0bdbe0e` 与四份基线收据目录在本机共享路径缺失，本次未传 `--trail-legacy-baseline`，因此没有对应旧档读回像素。共享 QA 恢复 [旧档基线收据](task_08bd1def.md) 后，在上述两条候选命令各追加 `--trail-legacy-baseline "$root/tmp/docs-artifacts/trail-renderer-2d/subtask_b86111fa/baseline"` 并重跑比较器。界面视觉补证可由 Editor 作者入口在同一次 Play／Stop 回放增加 Inspector 抓帧。
- 本任务只提交本记录。原始 PNG、报告、运行日志、像素复核脚本及 `editor-visual-grid.png` 保存在上述 `$d`。未构建新二进制。
