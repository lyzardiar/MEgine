# task_3c07d3e9 Animator 二维对账

- 基线：`0a8a950304706719c4e796d811f61159cefa98b8`。
- 变更：`scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py`。仅 QA 脚本，未修改业务代码。
- 范围：规格 BT2D-04 主序列 F0～F9，先逐端校验独立静态真值与外部身份清单，再比较两端。输入为脚本模块说明中列出的 BT1 风格规范化 JSON；尚未与二维程序实际 trace 对接。
- 检查：`python scripts/test-verify-animator-blend-tree-2d.py -v`，退出码 0，9 项通过；包含缺步、重复步、超差、事件增减和顺序、身份及非有限数。
- 未完成：过渡、退出截断、打断、独立采样、无中心、跨缝、缺轨、异常轴完整矩阵、重复运行对比；正式夹具身份格式和真实双端 trace 的转换及候选实测。当前脚本成功只代表主序列，不能作为 BT2D-04/05 完整通过证据。
- `python -m unittest discover -s scripts -p test-verify-animator-blend-tree-2d.py -v` 不适用于带连字符的测试文件名，实际发现 0 项，不能计入通过。
- 原始证据：本次仅控制台输出；正式候选产物待共享验收写入 `tmp/docs-artifacts/`。

## 返工补充

- 新增径向与角度采样、无中心零向量、大扇区、缺轨、过渡、退出截断和打断的规格显式检查点；每例检查连续步号，不允许仅提交主序列。双端完整行仍互相比对；未列入真值检查点的变体步骤尚无逐端独立真值，不能算完整通过。
- `python scripts/test-verify-animator-blend-tree-2d.py -v`：退出码 0，11 项通过，包含缺变体拒绝和过渡位置超差。
- 当前源码 `rg -n 'blend_tree_2d_directional|2d-directional|2d_directional' crates assets -g '*.rs' -g '*.ron'` 未找到二维功能或 trace 实现，退出码 1；不能将当前规范化输入直接当作程序实际接口。
- 已检查 `G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49/candidate.json`，其源码为 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`，属于前置一维候选，不能作为二维候选；本次未进行双端运行。
- 待补：每个变体每步独立真值（含权重、时钟、事件与冻结源）、缝边近等权与异常轴矩阵、真实程序 trace 适配、固定 Release 候选及双端实测。当前输入 schema 仅是脚本暂定接口，须与程序交付逐项对齐。

## 第二次返工

- 新增 `scripts/animator_blend_tree_2d_oracle.py`：独立计算 F0 角权、半径、主导、姿态与事件；新增正负缝边、近等权、反向、负零、f32 极值及次正规样本。另按两轴分别覆盖 Missing、WrongType、NaN、Inf，核查另一轴保留。哨兵为暂定规范化接口，不代表已对接生产 trace。
- 对账要求每端输入重复运行并逐端校验后比对；增加打断 F9/F10 冻结源检查点。新增同错双端负例、异常轴、主导、冻结源及重复运行差异负例。
- `python scripts/test-verify-animator-blend-tree-2d.py -v`：退出码 0，16 项通过。样本由测试脚本构造，非生产样本。
- `git branch -a --list '*355c47ae*'` 和同级工作树目录检查未找到程序单分支或工作树；`rg --files tmp/docs-artifacts -g '*2d*trace*.json' -g '*directional*.json'` 退出码 1，未找到生产样本。尚无生产样本路径、适配执行命令或退出码。
- 未完成：过渡、退出截断、打断等变体每步的完整逐端真值；与 task_355c47ae 的真实 trace 格式对齐并使用生产样本验证。当前变体除 F0 独立样本外仍只校验规格列出的检查点，不能用于宣称全量验收通过。正式双端实测由 task_54e7af1f 承担。

## 第三次返工

- 基线 `0d09785`，规格 BT2D-04/05。改动限于 `scripts/animator_blend_tree_2d_oracle.py`、`scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py` 和本记录。
- 对账现覆盖 27 序列，每份 trace 67 行。其中过渡 F0～F12、退出截断 F0～F6、打断 F0～F10 共 31 行，逐步检查夹具 Clip GUID、树角色、方向、子权重与主导、状态与原始／回环时钟、两槽姿态、过渡启停及冻结源、实收事件的 Clip、状态、tick、函数、槽与载荷顺序。保留原用户输入以识别异常轴、负零和次正规值。每端首次和重复 trace 分别通过独立真值后才进行同端及双端比较。连续量容差为 `1e-5`，离散项和事件精确比较。
- 逐步预期使用规格给定的固定步、Clip 表和触发帧。过渡从 F8 开始，F10 的旧源 E 仍为 raw tick 10／local tick 2，目标为 D tick 2，输出 x 80.4，静默。退出截断 F6 预期 C6 → D0，打断 F9 只发 E0，F10 冻结源双槽保持 F9 捕获值，同时更新目标时钟和姿态。另补齐无中心、大扇区和缺轨的全部规范化行。
- 小范围验证 `python -B scripts/test-verify-animator-blend-tree-2d.py -v` 退出 0，20 项通过。相同坏值写入两端时，原检查点之外的 F7、F10 等帧仍能检出连续量、子时钟、权重、冻结帧、事件增减及顺序错误。F8/F9/F10/F11 及退出／打断边界有直接规格数值断言。
- 生产接口复查失败项。取远端 `rewrite/v2` 至 `e954c954b63f1b60f9aada2f079554a08e83345f` 后，`git grep -n -E 'verify-animator-blend-tree-2d|animator-blend-tree-2d-trace|blend_tree_2d_directional' FETCH_HEAD -- crates assets` 退出 1。任务 `task_355c47ae` 的工作树及远端分支未找到，`rg --files G:/work/github/MEgine/tmp/docs-artifacts -g '*directional*.json' -g '*2d*trace*.json'` 退出 1。当前仅验证暂定规范化接口，暂无生产 CLI、字段、夹具身份清单或生产样本执行结果。程序单交付上述产物后才能确认适配和补验规格中的异 tick rate／最短弧覆盖。正式 Editor／Player 与 Cook 由 `task_54e7af1f` 使用同批冻结 Release 执行。

### 离线命令行复现

原始证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_3c07d3e9/rework-3/`，包含 `self-test.log`、`cli-pass.log`、`cli-reject.log` 及两份规范化样本。样本和身份均由 Python 自测构造。

```powershell
$o='G:/work/github/MEgine/tmp/docs-artifacts/task_3c07d3e9/rework-3'
$s="$o/normalized-sample.json"
$b="$o/same-wrong-sample.json"
$i="$o/sample-identities.json"
python -B scripts/verify-animator-blend-tree-2d.py $s $s --identities $i --editor-repeat $s --player-repeat $s
python -B scripts/verify-animator-blend-tree-2d.py $b $b --identities $i --editor-repeat $b --player-repeat $b
```

第一条退出 0。第二条在四份输入均写入相同错误的情况下退出 1，定位 `editor.transition.F10.children[1].raw_tick`，预期 10、实际 9。该检查证明即使双端和复跑结果一致，仍要求每端符合独立真值。

## 第四次返工

- 基线 `b294dfe`。保留 `d3346f7` 的 31 步过渡类真值及原 20 项自测。接入主干 `scripts/animator-blend-tree-2d-directional-identities.json`，SHA-256 `f3428baf80e8791cef66579185e3b7035cce7c320c5fa4848090d10a4655a3a8`。更改 `scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py` 和本记录。
- 按实际切片逐槽取纹理 GUID，冻结源走同一映射。切片 1、4 分别匹配 CenterFrame、WestFrame，2、3、5、6 匹配 DirectionalFrames。MissingTracks 的 N 子项、主导 Clip 及其事件使用 `N-MissingTracks` 独立 GUID。事件按 Clip 有序标记表解析 `marker_index`，核对 tick、参数及动画槽 0。夹具中脚本槽 ID 1 属于实体 501，与事件的动画槽编号分别核对。
- `python -B scripts/test-verify-animator-blend-tree-2d.py -v` 退出 0，23 项通过。新增逐切片纹理、MissingTracks 子项／主导身份、事件槽／标记索引拒绝检查。原对账器配合真实清单的故障已复现，退出 1，报 `'frame_guid'`。
- 本轮生产依赖复查。远端主干 `4ea09e702d88f1530e27b051f19c3bd3427ceb53` 的程序入口检索退出 1，共享目录的二维 trace 文件检索退出 1。真实清单已通过离线 CLI 路径，实际 CLI／trace 格式、异 tick rate／最短弧没有可执行生产样本。程序单 `task_355c47ae` 提供后验证适配，正式双端和 Cook 继续由 `task_54e7af1f` 使用同批冻结 Release 验收。

### 真实清单离线复现

原始证据路径 `G:/work/github/MEgine/tmp/docs-artifacts/task_3c07d3e9/fixture-identities/`，内有自测日志、四份模拟 trace 和逐次 CLI 日志。测试样本采用主干夹具身份，由自测生成。

```powershell
$o='G:/work/github/MEgine/tmp/docs-artifacts/task_3c07d3e9/fixture-identities'
$ids='scripts/animator-blend-tree-2d-directional-identities.json'
foreach ($name in 'normalized-sample','wrong-texture','wrong-clip','wrong-event-slot') {
    $s="$o/$name.json"
    python -B scripts/verify-animator-blend-tree-2d.py $s $s --identities $ids --editor-repeat $s --player-repeat $s
}
```

| 样本 | 退出码 | 实测 |
| --- | --- | --- |
| `normalized-sample.json` | 0 | 四份输入各 27 序列、67 步，逐端及重复对账通过 |
| `wrong-texture.json` | 1 | F0 Canvas 保留切片 1，把 CenterFrame GUID 写成 DirectionalFrames GUID，拒绝于 `editor.weights.F0.channels.canvas.frame_guid` |
| `wrong-clip.json` | 1 | MissingTracks F2 把 N-MissingTracks 子项错写为普通 N，拒绝于 `editor.missing_tracks.F2.children[2].clip_guid` |
| `wrong-event-slot.json` | 1 | F0 把事件的动画槽 0 写成脚本槽 ID 1，拒绝于 `editor.weights.F0.events[0].slot` |

## 生产 trace 适配

- 基线 `c85c356`。本轮修改 `scripts/verify-animator-blend-tree-2d.py`、`scripts/test-verify-animator-blend-tree-2d.py` 和本记录。保留原 27 个规范化序列和真实身份清单。原生 schema 1 正式入口接收四个目录，要求每端首次与复跑各 10 个文件、58 步。逐端校验输入与轴回退、活跃树角色与子 Clip、权重、状态和子时钟、显示槽及纹理、外层混合与冻结姿态、实收事件序号与汇总，通过后再比较两端和复跑。缝边另检查正权重邻居，避免小权重落入容差后掩盖邻居选择错误。
- `task_355c47ae` 的程序提交 `434db1c014712a8d504dc63c5e37bacc5bd438eb`，取证回执 `3913a025b637ff0be5e13107067737c4dec704f8`。原始样本位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_355c47ae/{editor,player}/`，两端各 5 个文件、20 步、12 个实收事件。10 文件 SHA-256 均与上游回执一致。覆盖 `weights`、`partial-radius`、`fractional`、`near-boundary`、`invalid-axes`。
- 全部离线自测 **26 项通过，退出 0**。原生 schema 模拟样例覆盖其余 38 步，包括无中心、大扇区、缺轨和 31 步过渡、退出截断、打断。另验证生产子集无法通过完整目录入口。用真实 trace 的副本把两端 `near-boundary` F0 的 N 权重同时写成 0，CLI **退出 1**，定位 `editor.near-boundary.F0.children[2].weight support`。原件保留。
- 当前共享 Debug 二进制尝试补跑均退出 1。Editor 报任务根缺少 `meproject.ron`，Player 拒绝 `--animator-blend-tree-2d-directional-trace`。二进制指纹及 stderr 保存在下列证据目录。这些共享 Debug 二进制未作为候选签收，也未用于上述通过结论。
- 上游生产样本缺少其余 5 个场景和独立复跑。完整异常矩阵与额外输入边界仍只在离线真值验证中覆盖。对 `434db1c` 执行 `git grep -h -o 'ticks_per_second: [0-9]*' 434db1c -- assets/animator-blend-tree-2d-directional/Animations` 只得到 60。以 `git grep -n 'BonePose' 434db1c -- assets/animator-blend-tree-2d-directional` 检索退出 1，且取证通道迭代固定的 `TrackProperty2D::ALL`。异 tick rate 与骨骼角最短弧需要程序侧补夹具及骨骼角读数。正式同批 Release 双端、复跑和 Cook 由 `task_54e7af1f` 执行。

```powershell
$up = 'G:/work/github/MEgine/tmp/docs-artifacts/task_355c47ae'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_3c07d3e9/production-adapter'
$ids = 'scripts/animator-blend-tree-2d-directional-identities.json'
python -B scripts/test-verify-animator-blend-tree-2d.py -v
python -B scripts/verify-animator-blend-tree-2d.py "$up/editor" "$up/player" --identities $ids --upstream-samples
python -B scripts/verify-animator-blend-tree-2d.py "$out/same-wrong/editor" "$out/same-wrong/player" --identities $ids --upstream-samples
```

依次退出 `0 / 0 / 1`。证据目录包含 `self-test.log`、`upstream-reconcile.log`、`upstream-reject.log`、`upstream-traces.sha256` 和负例副本。冻结候选落地后使用完整模式，将首次和复跑的输出目录传给如下入口。

```powershell
python -B scripts/verify-animator-blend-tree-2d.py "$out/first/editor" "$out/first/player" --identities $ids --editor-repeat "$out/repeat/editor" --player-repeat "$out/repeat/player"
```

共享 Debug 错误的最小复现。两条命令均退出 1，分别报 `ManifestMissing` 和 `InvalidArgument: unknown option --animator-blend-tree-2d-directional-trace`。

```powershell
$bin = 'G:/work/github/MEgine/target/debug'
$scene = 'assets/animator-blend-tree-2d-directional/scenes/BlendTree.mscene.ron'
& "$bin/me-editor.exe" --nographics --project . --verify-animator-blend-tree-2d-directional "$out/first/editor"
& "$bin/me-player.exe" --nographics --project . --scene $scene --animator-blend-tree-2d-directional-trace "$out/first/player"
```
