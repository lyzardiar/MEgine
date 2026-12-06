# task_61c5d63f 空间音频共享候选视觉走查

按 [空间音频 UE §5](../designs/spatial-audio-authoring-ue.md) 走查，**9 项通过，3 项视觉未通过**。冻结 Editor 的自动探针复跑 12 通过、0 失败。冲突状态标题、Loop 标签和 Scene 增益读数在成像后出现裁切或遮挡，需派程序修复后用同一夹具复验。

## 候选与证据

- 继承 [QA 验收记录](task_084039e8.md)，记录提交 `79b8ca25b9f091703ead2ec8d4ea67d5129e42ee`。冻结集成提交 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`，候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/98757a0/`。本轮重算 Editor SHA-256 `b9899cafedbc5abcb38485c1337d125faa44999d4925eea93b803f59afa87996` 和 Player SHA-256 `02b01efaf5f7c04fc8364d7199c46e410db99378dc7f7f9524bf913e4815d516`，均与 QA 一致。
- QA 原始证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_084039e8/`。重算 `editor.json` SHA-256 `b4b0211a80868504d2ad2efab9f78fcf2185451d4365ba2fa7729917dffa31f5` 与 `validated.json` SHA-256 `32e2bc43e2da8af27276e450116a5e8b02366144987ed1f8c185e96d59149060`，均与 QA 一致。下表的 P01～P12 分别指 `editor.json` 内 `checks.SAAU-01`～`checks.SAAU-12`。
- 本轮目视抽检 F02、F03，原分辨率脚本读取 F01、F04、F05。补抓的 F06 来自同一冻结 Player。所有尺寸和坐标均为原帧像素。

| 帧号 | 原帧 | 尺寸 | SHA-256 |
| --- | --- | --- | --- |
| F01 | `wide.png` | 1440×900 | `79d5afa3f2f31ef98c6e713230ef18448ca73c4b0aad2373cf4a4c0bd311fd61` |
| F02 | `narrow.png` | 880×640 | `96d6809f390b1377e9e853d9fac0b1834755c09ad5af4bac67a3363ee5a7bfb6` |
| F03 | `conflict.png` | 880×640 | `140364aed83def619b9e1d992fac9417743fcfa90642c03c8d318074341f7649` |
| F04 | `scene.png` | 1440×900 | `93c09281e7851c87c0b1644d3033663025d147ec2ccb97635db45d5248a9c0c8` |
| F05 | `game.png` | 1440×900 | `31635af80fad02c6a71adc68af4c4551ab7eaa61af59bd3e5c50e03152be7519` |
| F06 | `player.png` | 880×640 | `f020641a064e6923afd062a8400a6b60bb773369a84ccbf9a94b078ce18dda0b` |

## 逐项判定

| 编号 | 判定 | 对应证据与结果 |
| --- | --- | --- |
| SAAU-01 | 通过 | P01 覆盖两条创建、两条挂载与两个折叠入口。重复挂载增加 0 笔撤销，音频资产拖入增加 1 笔，副相机无默认监听器。架构检查和资产 sidecar 检查均退出 0。 |
| SAAU-02 | 通过 | P02。Min 提高得 `25.00 / 25.01`，一次撤销恢复 `2.00 / 22.00`。Max 下限为 `2.01`，非法文本错误描边且 Esc 增加 0 笔事务。逆序档加载未置脏，净化按钮一次写回 `15.00 / 15.01`。F02 可读初始距离和曲线。 |
| SAAU-03 | 通过 | P03、SP-03g。取消空间化后距离控件隐藏，作者值 `2.00 / 22.00` 保留，重新启用恢复。非空间音源双声道峰值均为 `0.4`，声像居中。 |
| SAAU-04 | **视觉未通过** | P04 与 QA 的 L-SEL-01～10 源码真值表通过。主、待命、后备、冲突和禁用／失活均有反馈，待命切镜 0 冲突告警。F03 能辨认胜出者 `Cam_West #10`、层级顺序与四个动作，冲突标题发生裁切，见差异 A。 |
| SAAU-05 | 通过 | P05、F03。该冲突集合在本次会话去重为 1 条告警。设为主听者后由 #20 胜出，禁用其他听者后由 #10 胜出，各增加 1 笔事务。单次撤销恢复 #10 胜出及原冲突集合。 |
| SAAU-06 | 通过 | P06、SP-05b/c。回退原点与 `+X`，1 条去重告警，语音持续推进。探针验证回退横幅出现，启用既有听者后横幅消失，给活动相机挂载后由 #10 接管，两种恢复各 1 笔事务。 |
| SAAU-07 | **视觉未通过** | P07、F02、F04～F06。Scene 有内外圈、手柄、右耳轴与读数。外圈预览到 30，内圈联动到 `25.00 / 25.01`，Esc 取消增加 0 笔，松手增加 1 笔，一次撤销还原 `2.00 / 22.00`。Game 树中的空间音频节点为 0，Game／Player 像素隔离通过。F02 内圈手柄遮挡胶囊读数，见差异 C。 |
| SAAU-08 | 通过 | P08。编辑态及 Play 态平移和旋转 Scene 相机，听者 #10 和读数保持一致，Game 相机未被改变。Play 漫游前后峰值均为 `(0, 0.63639605)`，RMS 均为 `(0, 0.44999854)`。 |
| SAAU-09 | 通过 | P09、QA 的 SP-01a～f 和 SP-02a～d 固定步回执。平移、重合点有限输出与四向偏航均通过双端峰值及 RMS 对账。 |
| SAAU-10 | 通过 | P10、QA 的 SP-03d～f、SP-04a～c。远界静音期间语音 ID 连续、游标推进，回到范围恢复。Cam_West、Cam_East 和 BoomMic 顺序接管，语音连续。 |
| SAAU-11 | 通过 | P11、QA 的 SP-06。非空间试听双声道峰值均为 0.5，试听不置脏、撤销栈不变。Pause 推进 0，Step 推进 800 帧。Stop 恢复作者场景、选择和历史，语音及打开的流文件均为 0。RON 2～19、MSCENE57 与当前 RON／BIN 往返通过。 |
| SAAU-12 | **视觉未通过** | P12、F02、F03。复核 16 个音源、5 个被遮蔽听者和 3 个胜出听者的探针矩形，均在 200 px 栏宽内，同组无交叠。最小矩形 24×24，双距离框 80×24，恢复按钮 170×24，微图 184×36。三个音源滑条的按钮高度为 20 px。探针验证数字焦点拦截全局 T 键、Esc 退回，验证暂存目录已移除。标签仍发生裁切，见差异 A、B。 |

同批 QA 的 `validated.json` 记录 SP-01～05 与待命切换共 24 步，最大绝对误差 `4.510307e-7`，限值 `1.5e-3`。本轮复用该 Player 采样回执。

## 差异与定向复验

| 差异 | 帧与位置 | 复现与修复验收 |
| --- | --- | --- |
| A · 冲突标题裁切 | F03，冲突卡约 `(688,291)–(872,514)`。第一行显示 `Shadowed Duplicate Listener (Ti…`，下一行从 `0 Conflict · 2 Active)` 继续，Tier 标签不完整。 | 用 `--spatial-view conflict` 抓帧。夹具同时启用 Cam_West 和 Cam_East，选中 #20 Cam_East。按最终字体度量安排换行，确保 200 px 下完整读出冲突态、Tier 和数量，保留四个动作的热区。入口 `crates/me-editor/src/inspector_audio_spatial.rs`。 |
| B · Loop 标签裁切 | F02，约 `(688,147)–(749,171)`。复选标记后只显示 `Lo…`，右侧 `Custom Region` 可见。 | 用 `--spatial-view narrow` 抓帧。夹具选中 #100 Emitter_Beacon 且 Loop 已开启。将两个控件按窄栏堆叠或重新分配宽度，复验标签完整、各热区至少 20×20 且互不重叠。入口 `crates/me-editor/src/inspector_audio.rs`。 |
| C · Scene 手柄遮挡读数 | F02，胶囊约 `(296,401)–(529,422)`。内圈下方手柄中心约 `(426,410)`，覆盖 `G = 0.90` 的数字，同帧 Inspector 读数仍完整。 | 用 `--spatial-view narrow`，保持默认 2D Scene 相机与 #100 Emitter_Beacon 选中。给读数胶囊避开手柄的落位，复验读数完整可读、手柄仍能拖拽及撤销，Game／Player 仍无残留。入口 `crates/me-editor/src/audio_scene_gizmos.rs`。 |

## 本轮命令与实测

从仓库根目录运行。Editor 探针和两张复抓各退出 0，探针检查结果与 QA 一致，两张复抓与 F02、F03 的原文件 SHA-256 相同。Player 离屏抓帧退出 0。首试将 Player 的 `--nographics` 与 `--headless-capture` 同用时参数校验退出 1，随后使用下列 Player 离屏入口成功。架构检查退出 0，记录 45 条存量行数告警。资产 sidecar 检查退出 0，核对 119 项，缺失、未跟踪与错误均为 0。

```powershell
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/98757a0'
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_084039e8'
$out = 'tmp/docs-artifacts/spatial-audio/task_61c5d63f'
New-Item -ItemType Directory -Force -Path $out | Out-Null
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$out/editor-recheck.json" --spatial-player-reports $qa
foreach ($view in 'narrow','conflict') {
    & "$c/me-editor.exe" --nographics --capture-spatial-audio "$out/recheck-$view.png" --spatial-view $view
}
& "$c/me-player.exe" --project assets/spatial-audio-mvp --scene scenes/SpatialArena.mscene.ron --frames 1 --width 880 --height 640 --headless-capture "$out/player.png"
python scripts/check-arch.py
python scripts/check-frost-asset-meta.py
```

Pillow 逐像素检查 F05 的 Game 内部区域 `[178,1055) × [177,867)`，605,130 个像素均为 RGB `(15,20,31)`。F06 的 563,200 个像素均为同一背景色。结合 P07 的节点检查，确认该夹具在默认 Game 和 Player 中无距离圈、手柄、听者轴或读数胶囊残留。该夹具的 Player 回执显示 `draws=0`，隔离结论覆盖本次相机与场景配置。

本轮记录为纯文档交付。待制作人派程序修复差异 A～C 后，按 F02／F03 与 P04／P07／P12 定向复验，复用同批采样结论。


## 冻结修复候选复审

原走查提交 `86d31d0` 的 9 项视觉通过、3 项视觉失败及 12 项自动探针通过均保留为历史回执。本次按 [UE §5.3](../designs/spatial-audio-authoring-ue.md#53-实现后界面走查逐项验收清单saau-01saau-12) 关闭差异 A～C。沿用原表中 SAAU-01～03、05～06、08～11 的判定及帧／探针引用，以下三行更新当前判定，累计 **12 项通过**。

复用 [QA 补验记录](task_ba3586e2.md) 的 `1de25ae` 和冻结候选 `9c71bae4687ca0954293a705434e6231301cb437`（Windows x86_64 MSVC Release，含修复 `f190fef`）。候选清单及 Editor、Player、CLI SHA-256 均重算并与 QA 核对一致。Editor 为 `b5a53381706622d8612c79db6a94a489e2c000604dacf237bd0b626f72fc1526`。

| 编号 | 当前判定 | 定向证据 |
| --- | --- | --- |
| SAAU-04 | 通过 | R03／P04。200 px 栏内冲突标题分两行完整显示 `Shadowed Duplicate Listener` 和 `(Tier 0 Conflict · 2 Active)`，Cam_West #10 胜出及双方顺序可读。四个可见动作依次为 Select Active Listener、Make Primary (Disable Others)、Disable This Listener、Remove Component，各 170×24 px，互不重叠。P04 覆盖 Tier 0、Tier 1、待命零告警、禁用和失活，P05 验证主听者切换同事务消冲突并可撤销。 |
| SAAU-07 | 通过 | R02／P07／R05／R06。Scene 胶囊位于原帧约 (296,423)–(529,444)，完整显示 `d = 4.00u · G = 0.90 · Pan = +1.00`，避开中心约 (426,410) 的内圈下方手柄。外圈拖至 30，内圈联动至 25.00／25.01，松手一笔撤销，Escape 零笔，初值恢复为 2.00／22.00。Game 音频 Gizmo 节点为 0，R05 视口内部 605,130 像素均为背景色 RGB (15,20,31)。R06 非空场景两帧均为 draws=3，音频组件加入前后图像逐字节一致。 |
| SAAU-12 | 通过 | R02／R03／P12。Loop 和 Custom Loop Region 各占一行、标签完整，各 184×24 px。可见距离输入、微图和冲突卡无横向溢出或互盖。脚本复核 17 个音源、5 个被遮蔽听者、3 个胜出听者的探针矩形，各组内无交叠，均在 200 px 栏的横向边界内，最小 24×24 px。探针确认数字焦点屏蔽全局单键，验证暂存目录已移除。 |

R02 为本次 QA 的 `narrow.png`，R03 为 `conflict.png`，两帧均为 880×640，使用原像素目视复核。R05 为 QA 的 `game.png`，内部区域取 [178,1055) × [177,867)。R06 为 QA 的 `nonempty/canvas-AspectReopen.png` 与 `nonempty/canvas-WithAudio.png`，均为 800×600，SHA-256 均为 `45608bd353cd2b01c77a490a8cdf3a5f658bfb14cce3c296fc488eafff5726a6`，对应日志均记录 draws=3。复审的 P 编号指本次复跑报告中同编号的检查项。

复现差异 A 用 conflict 视图选中被遮蔽的 Cam_East。差异 B、C 用 narrow 视图选中启用 Loop 的 Emitter_Beacon，检查 Inspector 与 Scene 同帧。三个组件入口及历史故障坐标见上方差异表。本次仅补充走查记录。双端采样沿用同候选 QA 的 `validated.json`，24 步全部通过，最大绝对误差 `4.510307e-7`，低于 `1.5e-3`。

### 复审命令与证据路径

```powershell
$c = 'G:/work/github/MEgine/tmp/shared-release-candidates/9c71bae'
$q = 'G:/work/github/MEgine/tmp/docs-artifacts/spatial-audio/task_ba3586e2'
$out = 'tmp/docs-artifacts/spatial-audio/task_61c5d63f/review-9c71bae'
New-Item -ItemType Directory -Force $out | Out-Null
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$out/visual.json" --spatial-visual-fixes
& "$c/me-editor.exe" --nographics --verify-spatial-audio "$out/editor.json" --spatial-player-reports $q
foreach ($view in 'conflict','narrow') {
    & "$c/me-editor.exe" --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view
}
```

四条有效运行命令均退出 0。定向探针覆盖 3 项，完整探针 12 通过、0 失败，P01～P12 内容与 QA 逐项一致。完整报告的 `player_reports` 路径字段不同，本次报告 SHA-256 为 `8e508ce79230f794c7392dfd6353c1e5248b9ff3108a75f1de74937e2af31268`。定向报告与 QA 字节一致，SHA-256 为 `69b3d0f1ce9727bb37755696a38c1041a552e32509268bab0606a85aa84b89ad`。两张复抓均与 QA 字节一致，R02 为 `d6774d80496b49691f05c2f289c7e1f55a9bd321f1992019b1024bdfb3b20396`，R03 为 `f78b0e056929c4e16971bc4848a7701efe4c0254996ad700b47dcc62ab5a2e0c`。矩形和 Game 像素只读校验退出 0。原帧、探针及 Player 对照分别位于上述 `$q`、`$out` 与 `$q/nonempty`。本次范围无待测项。
