# Sprite 双骨 IK 共享 Release 验收

**判定：K1～K5 双端运行通过，完整 IK-UE 矩阵未通过。** IK-UE-10 的重叠注入与走查表的告警条数不符。部分交互和历史归档断言仍缺证据。仅提交本验收记录。

## 候选与范围

按本单固定候选要求，复用 `e7c3eef2641efdc87c8ce916be9e0a56ad47d80d` 冻结回执登记的 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/`。源码 `ba47efd9950393fcdb83a636749be2db49aec15b`、tree `505378999285799cffe390ab83f210db1e279012`，包含作者端 `5b175cb37a537c81e1b0957135b1efae1a444c17`。Windows x86_64-pc-windows-msvc Release，默认特性，冻结构建使用 locked、offline，退出 0。本任务复用冻结二进制，未重新构建 Release。

收口时项目主线 `origin/rewrite/v2` 为 `d3020d084e9156e3ad750097414e135eb0afa26d`，源码和锁文件已有后续变更。已核对列出的 `1635c51` 及相关 `02e4d92` 是其他快照，本报告运行结论限于制作人明确指定的 `ba47efd`。两套 IK 与旧蒙皮测试夹具及本单规格在候选和收口工作树之间无差异。

| 文件 | SHA-256 |
|---|---|
| candidate.json | `5829f16c2fa927fb98af4420eb492a02c029ea30228e438bd1f99b14c325d892` |
| me-editor.exe | `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e` |
| me-player.exe | `712983f11b55aad31968ccece1b1a92d0e603c4351c37786ee5f89fc9990a331` |
| me-cli.exe | `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5` |
| 候选 Cargo.lock | `236dce895a0b043aa7ff51dd739988c6b4476b01e37dcd1f83524c8029fca5f6` |
| 候选 Cargo.toml | `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3` |

## K1～K5 运行结果

按 `docs/designs/sprite-ik-2d.md` §5.1～5.4，以 `assets/sprite-ik-2d/truth.json` 为独立真值。在 AMD Radeon RX 6800 XT / Vulkan 上以 320×180 RGBA8、1/60 s 固定步运行。逐点结果及命令见 [双端运行分项](subtask_3d481614.md)。交叉复核校验了清单中的 72 项证据，从原始 JSON 和解码后的 PNG 重新计算了 16 个检查点。

| 检查点组 | 匹配帧对 | 结果 |
|---|---:|---|
| K1 可达、两种弯向、三关节自由及约束 | 4/4 | 通过 |
| K2 超距 F0/F15、锐折 F30、不等长内圈 | 4/4 | 通过。F0/F15/F30 对应目标 (0,3)、(3,0)、(0.2,0) 的真值 |
| K3 权重 0/0.5/1，动态 F15 | 4/4 | 通过。0.5 权重 F15 前臂 67.5° |
| K4 FlipX 和负 X 缩放 | 2/2 | 通过 |
| K5 目标激活和缺失回退 | 2/2 | 通过。缺失 F30 双端各一条 TargetMissing，姿态回到 (0°, 90°)，Player 退出 0 |

双端各自相对真值的全矩阵最大角度误差 `7.62939453125e-6°`、骨点 `2.384185791015625e-7`、顶点 `4.76837158203125e-7`、RGB 通道 `0`。两处接缝按独立真值免判 RGB 探针。16 对解码 RGBA8 图逐像素全等，921,600 个像素对零差异，无缺帧。

## IK-UE-01～12

作者端探针退出 0，原始回放 11 项断言通过、0 项失败，输出 18 个 Game 样本。以下判定按 `docs/designs/sprite-ik-2d-ue.md` §5.2，回放未执行的断言单独列出。[作者端分项](subtask_4214d40a.md)

| 编号 | 已核验 | 失败或缺证据 |
|---|---|---|
| IK-UE-01 | 挂载、绑定、建点和撤销、保存重开后绑定相等且 scene_dirty 为 false，K1 F0 通过 | U1～U3 零次生告警未单独取证 |
| IK-UE-02 | CCW/CW F0 角度与帧通过 | Flip 按钮、撤销与 Scene 弧线 |
| IK-UE-03 | 三关节角度、像素、旋环命中、Shift 15° 吸附和 Esc 回滚通过 | — |
| IK-UE-04 | F0/F15 超距、骨长、徽章、像素、Shift 轴锁和 Ctrl 网格通过 | — |
| IK-UE-05 | 死区、等长对照、像素和所测靶标优先命中通过 | 未穷举命中点 |
| IK-UE-06 | 三档权重 F0 和动态 F15 数值及像素通过 | 虚影、扇线、0 ULP 与界面权重读数 |
| IK-UE-07 | 两种镜像入口在 Preserve Anatomy 下数值和像素通过 | 镜像徽章、World Chirality 切换和撤销 |
| IK-UE-08 | 编辑态删除即帧回退、Missing、Undo/Redo、Inactive、克隆重绑通过。运行态 F30 删除与撤销恢复稳定 ID、新实体代际和 IK 通过 | Console 去重及 Scene 缺失红标未单独取证 |
| IK-UE-09 | 目标和权重拖拽单笔提交，Esc、无头失焦和进入 Play 取消通过；Timeline Delete、Play/Pause/Step/Stop 及 Tick 15 作者态恢复通过 | 原生 Alt+Tab 未执行 |
| IK-UE-10 | Player 零骨长、零缩放各一条对应 WARN，均退出 0、有 PNG，日志无 NaN。同实体 InvalidWeights 退出 1、无 PNG 和 InvalidJointId。旧无 IK 夹具 Editor 静态回退通过 | 两条链重叠时实得两条 WARN；同实体 InvalidWeights 的 Editor 静态回退和 IK 挂起提示、故障修复按钮未取证 |
| IK-UE-11 | 2 by 3 下 Scene/Game view ID 与 Game Gizmos 隔离、16 对帧全等；旧 Bend、像素相机、图集及 Player 排序光照检查见下 | 历史真实档案的全版本及 dirty 状态、IK 排序与光照的 Editor 组合对账 |
| IK-UE-12 | 880×640、Inspector 200 px 的控件宽度、碰撞、中心命中、诊断栏及焦点快捷键隔离通过；架构与侧车门禁通过 | 1600×900、1024×720 下的 200 px 几何与全部文字截断未取证 |

**IK-UE-10 复现。** 在仓库根执行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/compat/injections.py`。脚本在临时 K5 场景复用 root/mid 创建第二条链，调用冻结 Player 在 F15 离屏抓帧。脚本和重叠用例均退出 0，`compat/inject-overlap.log` 含两条 `OverlappingJointChain`，分别对应 joint_id 1、2。UE §5.2 写明预期一条，运行规格 §3.2 和 UE §2.2 按 joint_id 去重。实际符合后两处规则。制作人需统一告警计数口径后复验，当前按走查表计未通过。

**兼容性。** `assets/sprite-skinning-2d/scenes/Bend.mscene.ron` 候选、其父提交和工作树 SHA-256 同为 `de742b94eca39ae6551d392a14f92a5d59454129000f87cc5d13f8a0a80f41a4`。F0/F15/F30 双端 RGBA 一致，顶点最大误差分别为 0、4.67049e-5、1.78814e-7。像素相机 320×180、1280×720、1025×769 双端通过；图集 padding 2→8 重烘焙和缺页回退源纹理像素一致。Player IK 组合探针中，光照开启改变 800 像素，排除光照层后与零光图一致，SortingGroup order -5→+5 改变 100 像素，五次抓帧均退出 0。

历史归档实测覆盖：无 IK 场景以 RON v2～v61 标记运行，60/60 抓帧成功且指纹一致；真实无魔数 v2 二进制退出 0。43 个历史魔数版本的真实样本中，29 个通过抓帧，14 个进入资源预检或渲染后因缺原资源退出 1。完整版本和全量场景脏标断言尚无证据。样本及原因见 `compat/legacy-binary-summary.json`。[兼容门禁分项](subtask_3f33f761.md)

## 执行记录与复用路径

从仓库根目录运行，下述 `$cand` 为冻结候选目录，`$run` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec`。

| 实际命令或入口 | 退出码及证据 |
|---|---|
| `& "$cand/me-editor.exe" --nographics --verify-sprite-ik-2d "$run/runtime/editor"`，以及同命令独立输出 `"$run/author"` | 0、0。日志与 Game 帧见两目录 |
| `& "$cand/me-cli.exe" cook "$run/runtime/player/project"`，随后 `python "$run/runtime/compare.py"` | 0、0。16 次 Player 均退出 0。脚本保留逐点 `--project --scene --width 320 --height 180 --frames --headless-capture --sprite-skin-report` 参数 |
| `crew-build -- python` 运行 `scripts/verify-sprite-skinning-2d.py --binary-dir <冻结候选目录>`，输出目录设为本单 compat | 0，31 通过、0 失败，含 `cargo test -q --locked -p me-anim` 47 通过。报告见 `compat/run-6ea6e4c866/report.json` |
| `cargo test -q --locked -p me-scene sprite_ik_2d` | 0，7 通过。运行于分项工作树 `a0e14b9`，日志 `compat/scene-tests-retry.log`。附加 me-render 单测已取消，无结论 |
| `python -B "$run/compat/injections.py"`、`combo-probe.py`、`legacy-ron-probe.py`、`legacy-binary-probe.py` | 逐场进程退出码、渲染与诊断见 `compat/` 日志及汇总 |
| `python -B scripts/check-arch.py` | 0，收口工作树 26 crate、46 条软警告，`lead/arch.log` |
| `npm run check:asset-meta` | 0，收口工作树 142 项，缺失、未跟踪及错误均 0，`lead/asset-meta.log` |
| `python -B scripts/check-sprite-ik-2d-fixture.py --contract-root .` | 0，13 场景、16 检查点、44 文件，`lead/fixture.log` |
| `& "$cand/me-editor.exe" --nographics --capture-editor "$run/lead/ik-k1-880x640.png" --mscene assets/sprite-ik-2d/scenes/K1_ReachCcw.mscene.ron --select TwoJointArm --layout 2by3 --width 880 --height 640` | 0，有 K1 Scene/Game 静态基线，IK Inspector 控件在画面可见范围外。此图未覆盖展开窄栏或交互状态 |

`task_db449359` 可复用同一冻结 Editor、`runtime/editor/` 与 `author/` 的 Game 帧、数值和回放，以及 `lead/ik-k1-880x640.png` 的静态基线。专用 IK 回放未导出 Scene 各状态与展开的 200 px Inspector 原帧，需继续取证。原始证据仅在 `tmp/docs-artifacts/`。

| 证据 | SHA-256 |
|---|---|
| runtime/SHA256SUMS.txt | `5fa58b39c17de9939ac3d0a8b30d71ae2176dbbe81085ed3fa21349e9bac5253` |
| runtime/comparison.json | `7a5647b89773f65f2289f68138508b4e2c59dfa5d20248aa2717ee55c3e4b8aa` |
| author/authoring.txt | `8beec2da128651d02330c77e4c06c1b18c80dbc9b645a5301427d4c13260f485` |
| compat/run-6ea6e4c866/report.json | `9684f851441d770f95999b2b4287d843916c3478e97bc97c2f32240f94675b43` |
| compat/inject-overlap.log | `c4344ceced43443db545e31c8dff6313bd6da7052e5375a9c13b20104a60d19d` |
| lead/recheck.json | `91d8d2d975ec3e52f46d2e302dff594f36f825ae99685aca17ebc2278381c5a4` |
| lead/ik-k1-880x640.png | `f2ef8815f8342f0806477ca58f970ec3cef9fddf93668c92586364e43fa80a74` |
