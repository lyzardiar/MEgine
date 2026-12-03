# task_cc9e9ccb · Canvas 文本溢出同提交双端 Release 验收

## 判定

**冻结候选 11fda1b 暂不放行。** TO-03、06、07、08 通过。TO-01 的旧 V41 渲染见证缺少 Canvas 节点，TO-02 的 2× 指定像素超差，TO-04／05 未满足零事件要求。首次矩阵 64 次及 TO-02 限定复跑 4 次的程序均退出 0。采用复跑替换 TO-02 首轮后的 64 行中，54 行通过、10 行断言失败。四次 V41 原生见证探测均退出 1。最终汇总退出 1。

## 候选

按 [Canvas 文本溢出 §4～5](../designs/canvas-text-overflow.md#4-editor-gameplayer-共用验收)，复用冻结提交 `11fda1b15cfa39df4366abddb22c2252583338e0` 的 Windows x64 Release 双端。冻结构建执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player`，退出 0。源码树、构建前干净状态、Rust/Cargo、Release thin LTO、共享 target 和程序指纹一致。当前任务树已前进到 `37385ac`，本回执的运行结论绑定冻结提交。

| 证据 | SHA-256 |
| --- | --- |
| `candidate.json` | `392302634ad7335a31049a8f6ad9dadaa0cf2f3942cb1bc1c2a1c1a0f28c6207` |
| `me-editor.exe` | `e3870f3a60a972dac936f2735bfc69a1e2b346979c581313d70e4b62c0efe2f1` |
| `me-player.exe` | `01da4278667a9dd13c962091703283054d0c85829d4e8042adbede295c740ffa` |
| `fixture-inputs.json` | `9807e826405ed6c87d74e683ea9d3039c0a07b4456379ddbdf0d277e02c3d344` |
| `parent-reuse-audit.json` | `b529a57edc8ae51d6d3e42015af825a772325fd5ee88a0b93ce7c3849c369c75` |

程序位于 `target/candidate-validation/11fda1b15cfa39df4366abddb22c2252583338e0/windows-x64-release/`。主工作区证据根为 `tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/release-11fda1b/`。夹具源为 `assets/canvas-font-assets/`、`assets/canvas-text-inline-sprites/` 和 `crates/me-scene/tests/fixtures/canvas_text_overflow_v41.{ron,bin}`。共用临时工程和脚本位于 `parent-matrix/`。

## 逐项验收

| 用例 | 冻结双端实测 |
| --- | --- |
| TO-01 旧档等值 | **门禁未满足**。旧 RON／MSCENE41 BIN 在双端读取见证后均因 `Label has no solved Canvas node` 退出 1。原夹具缺少 Canvas 根，四份运行日志均保留。可渲染的 v33 旧 RON 与显式 Legacy 在两个宿主、两个尺寸的像素最大通道差为 0，行／链接字段、语义和事件完全一致。 |
| TO-02 中英与 Clip | **2× 固定像素门禁失败**。按规格修正测试 CJK 字形平坦区域后，用同一修订夹具在双端双尺寸限定复跑，均退出 0。Clip 内外点为白色／背景，标记盒、标签名称及宽度恢复通过。640×360 的规格点 (102,114) 两端均为 `[168,168,169,255]`，距白色最大 87 LSB。相邻内点 (103,114) 为白色。320×180 规格点通过。 |
| TO-03 组合字素 | **通过**。组合音标、ZWJ、旗帜按宽度整体保留或移除，双端两档保留完整逻辑名称，12 次退出 0。 |
| TO-04 RTL 与混排 | **零事件门禁失败**。纯 RTL 和数字混排物理顺序、标记盒及同链双分片均匹配。混排间隔 (85,52) 在两端两尺寸均无链接点击，父控件 ProbeButton 各派发一次 `button_click`。12 次进程退出 0。 |
| TO-05 精灵与跨省略链接 | **零事件门禁失败**。`48/56` 两宽度的分片、整图标、透明孔命中、缺图及恢复均对账。宽 48 的标记点 (75,52) 在两端两尺寸均无链接点击，父控件 ProbeButton 各派发一次 `button_click`。青色采用 IS 固定资产的 `[0,224,255,255]`，四次进程退出 0。 |
| TO-06 多行与裁剪 | **通过**。整行门槛、窄框零可见项目、软折行、半开裁切及旋转 Camera／WorldSpace 的祖先 Mask 内外探针均通过。16 次退出 0。 |
| TO-07 恢复与单次派发 | **通过**。收缩帧唯一 `ClippedOrMovedOut`，恢复帧图标已复现，旧释放没有链接点击和父按钮点击，新手势单次 `extra`，四次退出 0。 |
| TO-08 作者事务与重开 | **通过**。Editor 33 条作者观测退出 0，每次有效确认一笔 Undo，取消和同值零笔。保存重开及 Play／Pause／Stop 恢复通过。以同一份保存场景，双端两尺寸均退出 0，链接、语义及抓帧一致，最大通道差 0。 |

`parent-matrix/runs.json` 保存 64 次原生调用，全部退出 0。交叉核对包括归一到同一逻辑尺度的目标矩形、行与基线、字素盒、链接／精灵投影盒、事件与名称。带独立抓帧的已通过用例逐像素对照，最大通道差为 0。在测试判断中，窄框允许存在无原子及无标记的空逻辑行。

TO-04／05 的零事件按原生帧中的链接和按钮点击一并判定。两端均在固定逻辑点产生一次父按钮事件，2× 的对应物理点为 (170,104) 和 (150,104)。现有回放的父按钮承担语义标签取名；链接分片、链接点击及文本和精灵布局分别保留通过结论。逐端帧和实际事件见 `parent-matrix/zero-event-witness.json`。

## 原生回归

七个回归命令均退出 0。LK-01～10 双端通过。IS Editor 两尺寸共 50 个检查点通过，Player 原生回执通过。FA Editor 完成字体热变更及 Scene／Game 的两尺寸取证，Player 跑通 FA-05 错字退格，值为 `AB`。FA／IS 的独立包、Cook 和 WebGPU 子项超出此次原生探针的覆盖。TO-08 Editor 作者探针记录 33 条观测，确认 200 px Inspector、Clip／Ellipsis 事务、撤销、保存重开与 Stop 恢复。

命令、退出码和日志 SHA-256 在 `parent-regression/receipt.json`。TO-08 Editor 的报告及原帧位于 `parent-to08/`。字体及精灵回放使用固定可执行文件，脚本调用记录包含完整参数。

## 冻结 Editor 交接

- `final-receipt.json` SHA-256 `fd0220f830057a0fa0f35e86c8932997900debe7a6aa911d7c91e5e2ea70ffc8`。
- `handoff-task_43814a3e.json` SHA-256 `b29f43b548e385dc6094f6bb8cfd830db0f645e18b1e1c378cdf5276d4b374aa`。含冻结 Editor 路径与指纹、200 px Inspector、重开帧及双尺寸双端帧指纹。视觉走查可按该索引复用，放行状态为失败。
- `parent-matrix/zero-event-witness.json` SHA-256 `988eb5812dde9d32d06f4158222c0787cdd8817c2aa19a7f8f43a1d4cbaa2ff2`。

## 复跑

在任务工作树中执行，选用新的证据目录跑需要新鲜工程的探针。下列入口的 `receipt.json` 或 `runs.json` 提供单次失败复跑的原始 CWD、argv、退出码和指纹。

```powershell
$o = 'G:/work/github/MEgine/tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/release-11fda1b'
python -m pip --disable-pip-version-check install --quiet --only-binary=:all: --target "$o/python-deps" fonttools
crew-build -- python -X utf8 -B "$o/parent-regression.py" $o
crew-build -- python -X utf8 -B "$o/parent-matrix.py" $o
crew-build -- python -X utf8 -B "$o/parent-archive.py" $o
crew-build -- python -X utf8 -B "$o/parent-matrix-r2.py" $o
python -X utf8 -B "$o/check-parent-matrix.py" $o
python -X utf8 -B "$o/parent-finalize.py" $o
```

## 2026-12-03 集成候选复验（task_cc9e9ccb）

保留上方 11fda1b 的原判定（54 通过、10 失败），不以本次结果改写历史。当前 HEAD `6794fa9ecbbfdd9039898113f76ea7bd143555fb` 相对 `origin/rewrite/v2` `fff4dcbf4d6e621c54eaeca7e8b457111eb9f5b0` 仅有本记录差异。8da7653 之后 GPU viewport、Editor compositor、Canvas focus 等源码变化，旧候选不能当作当前主干同源；因此使用共享 target 执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player`，退出 0，耗时 8m34s（另有队列等待）。Windows x64 Release 双端冻结在 `G:/work/github/MEgine/tmp/shared-release-candidates/6794fa9/`：

- `candidate.json` SHA-256 `4e1669130fe1fa8a74a81e4f7874b7bf21e9b69f26f555c1a953e7cffaa42057`。
- `me-editor.exe` SHA-256 `c08003b60cfa5d5b514a5e75609850adf3da38342f7d8d6a74ef29c353ea28d2`；供 task_43814a3e 离屏视觉走查复用。
- `me-player.exe` SHA-256 `5e51e7f07cdb24a0966d3a676a72f5b7c3de1de48f24f1c923ae22ee6a9172a1`。

本地证据根 `tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/`，`recheck-6794-matrix/parent-matrix/assertions.json` SHA-256 `d5128dbfbd7913dc81cdb6b5804413a60a9e3daa68fbdc7113d5e43ff47661af`。矩阵 64 次双端双尺寸进程和 TO-02 四次修订夹具复跑均退出 0，汇总断言 64/64 通过，32 组跨端语义、几何、探针和事件一致；可用整帧抓图最大差 0。完整 argv、场景及输入哈希、报告、日志在 `parent-matrix/runs.json` 与 `parent-matrix-r2/runs.json`。逐项判定：

- TO-01：`scripts/verify-canvas-text-overflow-history.py` 在新候选与指定 8da7653 双端双尺寸分别运行 4 次，各退出 0；每候选 24 组旧 RON/BIN 对 Legacy 帧比较，像素最大差 0，文本、点、语义、事件及一次 claim 点击一致。新候选回执在 `recheck-6794/{editor,player}-{320,640}/receipt.json`。V41 RON SHA-256 `afe684cac97ed9cd062ee66afc6a43b90fbdde1ba3f9a5930dad8b4d6866198e`；BIN `219e1d531df90ddfd453656785ca7d5b04768b3e8def28c010a0a54ac99f3ef2`；Legacy `50428b539afbb694a41e41ad37de24f5b161a1f4dacf95ef32f4c335fadb1951`；回放 `8c00060c8ae3a61644b91ddb3278c13321a3e0bfa4effef7f87555a3c52fd695`。
- TO-02：双端两尺寸通过；2× 固定点 (102,114) 双端均 `[255,255,255,255]`，偏差 0 LSB。修订字体 Latin SHA-256 `75e58a4e01bf7394beded8e3ab6f6d51f50013dae98cc650adc5a35af41ca498`，CJK `30c047f47b3a16779c26ee33d0745e4fefeb73a29571f6c6e17e4da1ab48fa49`；它们保存在 `recheck-6794-matrix/parent-matrix-r2/project/assets/Fonts/`。
- TO-03、06：组合字素、ZWJ、旗帜、行高阈值、软折行及旋转 Camera／WorldSpace Mask 用例分别通过；跨端回执在矩阵中。
- TO-04、05：RTL／混排、分片与标记点双端两尺寸通过；间隙与标记无链接或父按钮事件，透明孔与合法链接正常。
- TO-07：收缩取消、恢复、旧释放零点击及新手势一次派发通过，双端双尺寸通过。
- TO-08：新候选 `--nographics --verify-canvas-text-overflow-authoring` 退出 0；200 px 输入事务、撤销重做、保存重开和 Stop 恢复见 `recheck-6794-author/editor-authoring-report.json`。新保存场景 SHA-256 `fa8b6bb6bc6a7c57781b5f232f93eb422df68b2648d690b095c3b599f6b188cf`；同一场景双端两尺寸四次进程退出 0，整帧最大差 0，文本、语义与事件一致，见 `recheck-6794-saved/`。
- FA／LK／IS：新候选 LK Editor／Player、FA Editor／Player 各退出 0；IS Editor 50 个检查点两尺寸零失败，IS Player 退出 0。日志在 `recheck-6794-matrix/parent-regression/` 及 `is-player.log`，IS 原始回执在 `tmp/docs-artifacts/canvas-text-inline-sprites/task_cc9e9ccb-6794-recheck/`。FA／IS 打包、Cook 与 WebGPU 不在此原生回归范围。

复现：以仓库根为 CWD，运行 `python scripts/verify-canvas-text-overflow-history.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/6794fa9/me-editor.exe --width 320 --output tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/repro-editor-320`；将 editor 替换 player、320 替换 640 覆盖其余组合。矩阵用 `python G:/work/github/MEgine/tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/release-11fda1b/parent-matrix.py tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/recheck-6794-matrix`，再运行同目录 `parent-matrix-r2.py` 与 `check-parent-matrix.py`（均传相同证据目录，并将旧证据目录 `python-deps` 加入 PYTHONPATH）；具体失败复跑参数可从 runs.json 读取。原脚本首跑缺少 fixture-inputs.json 退出 1，复制既有种子清单后复跑退出 0。回归汇总脚本首次在复制 IS 证据时触发 Windows 长路径错误退出 1；IS Editor 实际检查已通过，IS Player 和作者探针分别直接补跑退出 0。

限制：规格 §5 约定的统一入口 `scripts/verify-canvas-text-overflow.py` 当前不存在，现由旧临时矩阵脚本及专项脚本完成验证，需程序补齐可维护统一入口。视觉走查尚未执行；冻结 Editor 与原始帧已备好交 task_43814a3e。以上为机器门禁，不代替视觉结论。
