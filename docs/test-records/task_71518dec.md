# Sprite 双骨 IK 共享 Release 验收

**判定：已完成定向补验，提交制作人复审。** `ba47efd` 的 K1～K5 和兼容回执继续有效；含探针候选 `f6cff84` 的作者操作、三档 200 px 原帧和历史归档内部状态补验通过。原生 Alt+Tab 未实测；详细候选范围和结果见文末。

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
| IK-UE-10 | Player 零骨长、零缩放各一条对应 WARN，均退出 0、有 PNG，日志无 NaN。单关节 WARN 为 #2，双关节为 #1、#2 各一条，推进 60 固定步无新增同关节 WARN。同实体 InvalidWeights 在 Player 退出 1；Editor 有静态回退、挂起提示，运行日志无次生 InvalidJointId | 故障修复按钮的点击、结果及事务未取证 |
| IK-UE-11 | 2 by 3 下 Scene/Game view ID 与 Game Gizmos 隔离、16 对帧全等；旧 Bend、像素相机、图集及双端排序光照通过。44 份真实历史二进制样本，Editor 全部打开，Player 30 份有图、14 份因资源不足退出 | 历史归档全版本覆盖、加载后逐实体补空以及 scene_dirty 断言 |
| IK-UE-12 | 880×640、Inspector 200 px 的控件宽度、碰撞、中心命中、诊断栏及焦点快捷键隔离通过；三档窗口均有通用离屏原帧；架构与侧车门禁通过 | 三档强制 200 px、滚到链条及诊断卡后的原帧。1600×900、1024×720 下的 200 px 几何与全部文字截断 |

**IK-UE-10 告警口径。** 根据制作人返工意见，UE §5.2 的单条 WARN 按运行规格 §3.2、UE §2.2 解读为每个冲突关节一条。初验 F15 在 `compat/inject-overlap.log` 的 #1 和 #2 各一条均符合该口径。返工用独立单关节和双关节夹具复验，见下方记录。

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

## 返工补验

沿用 `7020f5a` 的双端 K1～K5、11 项作者断言及通过的兼容回执。本轮对照项目主线 `origin/rewrite/v2` 的 `d765226264f9b205f4f992c53643cf746140a93a`，按任务要求继续使用上表的 `ba47efd` 固定候选。四项冻结指纹复算相同，无 Release 构建。新增证据在 `$run/retest/lead/`，下称 `$retest`。脚本输出包含逐进程命令、工作目录、退出码和日志指纹，临时夹具均写在本单证据目录。

| 检查 | 命令和退出码 | 实测与证据 |
|---|---|---|
| IK-UE-10 单关节和双关节去重 | `python -B "$retest/verify.py" overlap`，脚本及四次 Player 均为 0 | 三关节骨架上的两条有效链仅共享 #2 时，F0 与独立进程连续推进至 F60 都只输出 #2 一次。两条链共享 #1、#2 时，F0 与 F60 均各输出一次。报告 `fixed_step` 为 0、60，四次均有 320×180 PNG。见 `overlap-summary.json` |
| Editor 光照、排序、静态回退 | `python -B "$retest/verify.py" editor`，脚本及 12 次 Editor 抓帧均为 0 | 在 880×640、2 by 3、Play 的 Game 区域 `[8,405,365,600]` 比较解码 RGBA。Gameplay 光照开启改变 1,248 像素，更换为排除层与暗图相同，SortingGroup 从 -5 改到 +5 改变 168 像素。InvalidWeights 与有效 IK 帧相差 2,186 像素，与移除 IK 和蒙皮的静态参考图零差异。日志有一条 InvalidWeights、零 InvalidJointId。见 `editor-summary.json` |
| Editor IK 挂起 | 在 `$retest/project-editor` 运行 `& "$cand/me-editor.exe" --nographics --capture-editor "$retest/editor-invalid-tall.png" --mscene assets/sprite-ik-2d/scenes/K5_TargetLifecycle.mscene.ron --select TwoJointArm --layout 2by3 --width 1600 --height 1400`，退出 0 | Inspector 原帧显示 `Suspended` 上游 Rig 校验失败横幅、原链仍在，Add IK Chain 灰置。记录在 `editor-invalid-tall.log` 与对应原帧 |
| 真实历史二进制 | `python -B "$retest/verify.py" archives`，脚本及 44 次 Editor 启动均为 0 | `--nographics --project ... --scene ... --hub-result ...` 返回 44 份 Ready，源文件和副本 SHA-256 都保持。独立 Player 渲染证据为 30 份有 PNG、14 份因资源缺失退出 1，版本号为 4、6、11、14–22、51、58。加载结果、Player 渲染退出与缺资源信息分列于 `archives-summary.json`。此前 RON v2～v61 的 60/60 Player 结果继续引用 `compat/legacy-ron-summary.json` |
| 作者端和三档原帧 | `& "$cand/me-editor.exe" --nographics --verify-sprite-ik-2d "$retest/author-replay"` 退出 0。三档 `--capture-editor --mscene ...K5_TargetMissing.mscene.ron --select TwoJointArm --layout 2by3` 均退出 0，完整参数见 `editor-summary.json` | 11 项作者断言再现。通用入口保留 1600×900、1024×720、880×640 三张 `editor-inspector-*.png` 作为静态参考；未取得强制 200 px 且滚到展开控件的三档原帧 |

### 历史缺项表（已补验，结果见文末）

| 涉及编号 | 已试入口和缺失断言 | 所需探针 |
|---|---|---|
| IK-UE-01、05 | 专用回放退出 0，证明已有挂载和选定位置命中。回放没有分别记录 U1～U3 次生诊断及全靶标命中范围 | 输出每段操作诊断计数与靶标内网格命中 |
| IK-UE-02、06、07、08、10 | 专用回放的场景和操作固定，结果只有 Game 图、数值及文本。通用离屏抓图只选实体，无法点击 Flip、镜像菜单与修复钮，无法核验撤销、Scene 弧线／虚影／扇线／缺失红标、权重标签及 Editor Console 去重 | 在专用回放添加这些点击和撤销断言，导出 Scene Paint、Inspector UI 树、命令前后状态、历史增量与 Console 计数 |
| IK-UE-12 | 专用回放只在 880×640 强制 200 px，未导出 Inspector 图和几何数据。通用入口可指定窗口宽高，缺强制 Inspector 宽度、滚动到控件与输出 UI 节点盒子的参数 | 对三档窗口固定 Inspector 200 px，展开并滚到链条和诊断卡，导出原帧与控件矩形、裁剪及命中结果 |
| IK-UE-11 归档 | Editor Ready 证明样本打开成功，启动回执缺逐实体 IK 字段与 scene_dirty。已有源码单测仅明确覆盖 v20 RON 的补空，完整历史版本缺同口径证据 | 载入后在保存前导出版本、每个实体的 IK 存在性和 scene_dirty，并对有 prefab 的样本标明协调是否触发脏标 |

| 返工证据（相对 `$retest`） | SHA-256 |
|---|---|
| verify.py | `d57ca606345c40d59897e5fe1443756af82de5228884850fb1b9427f010e5151` |
| overlap-summary.json | `ebe16b6f57564a2a8ebbd07df880b982f066cd61f825c9ec11c2af6692b46e23` |
| editor-summary.json | `324c73d298952fab122f4b9a71bbc79e38afea6d50639b6ae10308625b7d55b0` |
| archives-summary.json | `4c6455e06da24990ae83b02627ed07efa3753e9db14a01e701943515b4ff0a0f` |
| author-replay/authoring.txt | `8beec2da128651d02330c77e4c06c1b18c80dbc9b645a5301427d4c13260f485` |
| editor-invalid-tall.png | `33905477897404de7370913c19bf11c1f2c3f4967980eac362aa12d3f54ba20d` |

`task_db449359` 可在制作人签收后复用上述冻结 Editor、已通过的 Game 帧、三个静态参考画幅及 InvalidWeights 挂起原帧。当时的缺项与入口限制保留于上表；后续补验结果见文末。

### 本轮复核（主线 d2d3033）

复核 `origin/rewrite/v2` 为 `d2d30330ed773b95831e43d25a2607dee3c1aa40`；`git diff ba47efd origin/rewrite/v2 --name-only -- crates/me-editor/src/headless_ik_2d crates/me-editor/src/headless_ik_2d.rs` 退出 0 且无输出，现有专用无头回放入口未变化，未发现含上述缺项探针的同批冻结候选。按指定继续引用 `ba47efd`，不重复构建或重复执行输入未变化的测试。`Get-FileHash -Algorithm SHA256` 退出 0：候选清单 `5829f16c2fa927fb98af4420eb492a02c029ea30228e438bd1f99b14c325d892`，Editor、Player 及上述三份返工报告均与原登记指纹一致；证据路径和原测试退出码见前文。主线与固定候选不同，本记录不将旧候选结论推广至新主线。

原生 Alt+Tab（UE §5.2）：**未实测**。已通过的无头失焦取消见 IK-UE-09；原生切换需要前台窗口及系统按键，与本单后台无头、禁止抢占焦点及注入全局键鼠的约束冲突。作者操作及修复按钮、三档展开 200 px Inspector 原帧和几何、历史归档逐实体补空与脏标仍缺上述探针断言，不作为通过项；Editor InvalidWeights、排序光照及历史档案解码与渲染分项沿用前述实测结果。待制作人安排定向补证并签收后再放行 `task_db449359`。

## 含取证探针的 Release 复验（本次）

在主线 `f6cff8485d64d896aa5edf73d86227fd9cb13995` 上确认 `37e566cc` 已合入；工作树 `f6b8677d66f97d306309419c01a76571e2d1b3f5` 相对该主线仅多本单和子单 QA 文档。`994810d` 和 `ba47efd` 不含该探针。使用共享 target 增量构建：`cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`，退出 0，日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/release-f6cff848.log`。冻结清单及二进制在 `G:/work/github/MEgine/tmp/shared-release-candidates/f6cff84/`，Windows x86_64 MSVC、Release、default features、locked/offline。Editor SHA-256 `61ec6389292bc9d2e3486287ac58ac3210c221c6953e4b002becf81aee37711a`，Player `a6195d19210cfccc7fcf2387bfa8cbc9c0a04cc872525bc5be3ef1222c26ded1`，Cargo.lock `a5e11a7b5591c3b7d7ccdb863042ab4c32d47d9a00307d56a1957eb46c3f0e8e`。下述 `$c` 为该候选目录，`$o` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/f6cff84`，`$q` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/retest/lead/archives-summary.json`。

| 补验范围 | 命令、退出码与实测结果 |
| --- | --- |
| 作者操作、修复按钮、三档 Inspector | `$c/me-editor.exe --nographics --verify-sprite-ik-2d $o/replay`，退出 0；18 通过、0 失败，包括绑定、创建、保存重开、Flip 与撤销、权重与镜像、删除撤销、失焦取消、Play/Stop、故障修复与撤销。`$o/replay/authoring.txt` SHA-256 `26c9a6c2589384a689e529aa0f97f825c4046cdf88c0bae1c8a1cccea9fbd5b2`。200 px 在 1600×900、1024×720、880×640 的几何和命中均通过；原帧、裁剪、UI 跟踪及 Scene Paint 在 `$o/replay/authoring/IK-UE-12-15-1600x900/`、`IK-UE-12-16-1024x720/`、`IK-UE-12-17-880x640/`，几何汇总为 `$o/replay/geometry.json`。 |
| 历史档案解码、打开、补空及脏标 | `python -B scripts/verify-sprite-ik-archives.py --phase editor --editor $c/me-editor.exe --binary-sources $q --out $o/archives`，退出 0。RON 62/62、BIN 44/44 解码和打开成功；分别检查 312、327 个实体，IK 均为空，打开前后 scene_dirty 均为 false，源文件不变，样本无 Prefab 协调。报告 `ron/editor-load.json` SHA-256 `bc45f96d502f2b4ee0e1a11d520fe1874265483c129915cf20f77050a7c2d704`；`bin/editor-load.json` `f0395ff164ad6eb3cb781387e16ed8ed506d538a64319c248e579aab5a00fc35`。 |
| 历史档案渲染，独立于解码 | `python -B scripts/verify-sprite-ik-archives.py --phase player --player $c/me-player.exe --binary-sources $q --out $o/archives`，脚本退出 0；RON 62/62 进程退出 0 并出帧；BIN 30/44 出帧，13 份缺原资源、1 份资源路径非法，后 14 个进程退出 1。报告 `ron/player-render.json` SHA-256 `889176681a2b48115e8b3c30c8cbcfe6342b6c55d3ab0223910dbb696335ec99`，`bin/player-render.json` `ed7c6e740c83eb6305456a17b92f6fd9d7851976ba7d3c0a45748a9f796a9cfd`。 |

此前 `ba47efd` 的 K1～K5、11 项作者断言、IK-UE-10 单关节一条／双关节各一条和跨 60 固定步无重复 WARN、Editor InvalidWeights 静态回退与 IK 挂起、排序和光照及兼容回执继续有效，命令和证据见上文；这些旧候选结果不冒充 `f6cff84` 同批重测。原生 Alt+Tab 按 UE §5.2 单列为未实测：本任务禁止前台窗口和全局键鼠，无头失焦取消已通过。`task_db449359` 可在制作人签收后复用 `f6cff84` 的作者原帧与几何；跨候选的 K1～K5 回执请按上述范围使用。

## 本轮复核与缺项结案

复核 `origin/rewrite/v2` 为 `c94e7168588a7b58a38788b8dd08f0955e2f6728`。`git diff --name-only f6cff848 origin/rewrite/v2 -- crates/me-editor/src/headless_ik_2d crates/me-editor/src/headless_ik_2d.rs crates/me-render/src/sprite_ik.rs crates/me-render/src/sprite_skin.rs scripts/verify-sprite-ik-archives.py assets/sprite-ik-2d Cargo.lock Cargo.toml` 退出 0、无输出；该检查仅覆盖列出的路径，不声明两版源码完全一致。复算 `f6cff84` 清单 SHA-256 `68ff70e14679d97662b981c23ea0a1f223bfbde7dc712078c201277ccd5cb0`、Editor `61ec6389292bc9d2e3486287ac58ac3210c221c6953e4b002becf81aee37711a`、Player `a6195d19210cfccc7fcf2387bfa8cbc9c0a04cc872525bc5be3ef1222c26ded1` 均与冻结记录一致，退出 0。本轮复用已有实测回执，没有重复构建或重复执行未变的测试。

| 原缺项 | 当前实测判定与证据 |
| --- | --- |
| IK-UE-01、05 作者入口 | `f6cff84` 回放退出 0，U1～U3 与目标命中通过，见上节命令及 `replay/authoring.txt`、`replay/authoring/`。 |
| IK-UE-02、06～08、10 作者操作与修复 | `f6cff84` 回放退出 0，Flip、权重、镜像、删除、故障修复及撤销通过，原帧、Scene Paint 和跟踪在 `replay/authoring/`。Console 关节 WARN 去重由 `ba47efd` 的 `retest/lead/overlap-summary.json` 单独证明。 |
| IK-UE-12 三档展开 Inspector | `f6cff84` 回放退出 0，三档 200 px 原帧、控件几何及命中见上节路径。 |
| IK-UE-11 历史档案 | `f6cff84` Editor 解码和打开 106/106，逐实体补空且不置脏；Player 另计 92 份出帧、13 份缺资源和 1 份路径非法退出。报告和命令见上节。样本无 Prefab 协调，不能据此推断带协调的历史样本。 |
| Editor InvalidWeights、排序和光照 | `ba47efd` 的 `python -B "$retest/verify.py" editor` 退出 0，静态回退和 IK 挂起、排序与光照对照通过；证据 `retest/lead/editor-summary.json`。 |
| IK-UE-10 关节 WARN | `ba47efd` 的 `python -B "$retest/verify.py" overlap` 退出 0，单关节 #2 一条，双关节 #1、#2 各一条；F0 与推进至 F60 的独立运行均无同关节新增 WARN。证据 `retest/lead/overlap-summary.json`。 |

原生 Alt+Tab 仍未实测，无头失焦取消通过。以上不同候选的结果分别登记；制作人签收后，视觉单可复用 `f6cff84` 原帧。
