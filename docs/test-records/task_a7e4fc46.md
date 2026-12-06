# task_a7e4fc46 音频混音面板与路由拾取走查

## 候选与证据

复用 `task_88eebf1e` 签收记录 `3d8dca2b0adf5b62a8c9e18e3752116cb2d31ccd` 对应的 Windows x64 MSVC Release。候选源码 `50f0525099873a342b5306f9da00a55a63283af2`，Player 与 CLI 源码 `4da3040c1008a8fc3371a42553e76da9575c8612`。两版非文档差异只有 `crates/me-editor/src/headless_canvas.rs` 和 `crates/me-editor/src/headless_canvas/sprite_swap.rs`。重新核对清单中的三个文件大小与 SHA-256，全部匹配。

| 产物 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/50f0525-audio/candidate.json` | `ee3eb6767a345c8c976bc9c9c6427272126dcd52bff275fd240e030d2bb0bcab` |
| Editor | `0b67421003513bdb29656af651dfcd4dc543dd1865f50ee555d23cfbe4a48e11` |
| Player | `9d21d332f4a9ede2da44980818779bd9e3234eeeb773fe9ddf831a420abdf789` |
| CLI | `36ea1e400e59c886cdd00d79cf3edb7557cdc5d84d36fba93b5ea3c5678452de` |

证据目录均相对主工作区 `G:/work/github/MEgine`。本单留存 `tmp/docs-artifacts/task_a7e4fc46/`，双端生产原件见 `tmp/docs-artifacts/task_88eebf1e-50f0525/`。本单只提交本文。规格依据为 `docs/designs/audio-mixer-snapshots-ue.md` §1～5 和任务转交的 `task_260698eb` 判据（三档、184 px、细条零圆角、事件冒泡）。本地知识目录和 Git 引用中未找到该任务独立回执。

## 逐项判定

冻结 Editor 探针 11/11 通过，`editor/audio-mixer-editor.json` 和 QA 留存逐字节相同，SHA-256 `42de171d1e00701ed522750f3c9eb0bc1f1ffb5d7eb74fdd92b6cf86858f8697`。下表同时记录源码与画面走查判定。

| 用例 | 结论 | 实际证据 |
| --- | --- | --- |
| AMX-01 | 通过已执行项 | 旧档打开无配置创建、场景不脏，显式创建后保存重开成功。后代成环被拒，第 8 层挡新增。冻结源码核对选中组的调父／删除／改名门控与 `Master` 禁调父。四种打开入口均有注册，画面确认 Window 菜单与 Inspector 快捷入口，其余两处查注册与路由代码。 |
| AMX-02 | 音频与历史通过，路由读数有裁切 | MX-01 三组逐帧真值通过，探针最大误差 `2.98e-8`，松手／取消分别产生 1／0 笔历史。Inspector 路径以单行显示，详见 V1。 |
| AMX-03 | 门控通过，视觉状态有缺项 | Sfx／Master 三段静音、子组独奏透传、Game 门控采样通过。源码有显式 M、继承琥珀描边、Pass-Thru 及 Game 门控文案，独奏隔离组的 Solo-Muted 标记缺失，见 V3。 |
| AMX-04 | 路由、重绑与撤销通过，选择器有裁切 | 旧 Bus 兼容，孤儿保留 ID、走 Master，WARN 去重一次，两段 PCM 误差均为 0。重绑及场景撤销、保存重开、删除及 Mixer 撤销恢复均通过。离屏确认孤儿卡和两枚恢复钮，截断见 V1。 |
| AMX-05 | 试听归属通过，运行状态有缺项 | Inspector 与 Mixer 抢占同一试听槽，双栈新增 0、双脏标为 false。Play 清槽、Pause 冻结、Step 前进 800 帧，运行显示项见 V3。 |
| AMX-06 | 快照与采样通过，过渡状态有缺项 | 增删及单组清覆盖通过。左声道五点 `0.25 / 0.3125 / 0.375 / 0.4375 / 0.50`；0 秒首样本、非法名拒绝和同帧仲裁通过。过渡进度见 V3。 |
| AMX-07 | 运行态过渡通过 | 50% 打断，最大相邻跳变 `9.12249e-5`，第 7200 帧为 `(0, +0.10)`。手动推子只解绑 Music，Weapons 继续推进。此探针使用 Play，过渡双游标采用源码核对，未获逐帧画面。 |
| AMX-08 | 通过 | MX-06 衰减比 L/R `0.312485 / 0.312527`，缓存与欠载 0。换轨 240 帧，PCM 误差 `2.98e-8`，固定步游标前进 800 帧，播放次数不增。 |
| AMX-09 | 通过 | Editor 与同一生产 Player 各 9600 帧，最大差 0。Stop 还原作者态及脏标，二次 Play 恢复，源流及烘焙流可写开和删除。双端 WAV SHA-256 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。 |
| AMX-10 | 通过 | 坏 RON、环路及高版 Editor 写锁与原文件保护通过。复用 QA 的坏档／高版 Cook 退出 3，正常／旧工程 Cook 和 Player 均退出 0。 |
| AMX-11 | 原探针通过，完整 UE 验收失败 | 200 px 原探针几何和代表键序通过。三档逐项、裁切及覆盖范围见下文。 |
| AMX-12 / AMX-DESK-01 | 物理听感与热插拔未执行 | 无头 PCM 支持采样判定。未做真实声卡交叉淡化听感、播放中拔插 USB 耳机、断开及重连蓝牙耳机。原生停靠拖拽手势未执行，200 px 布局已在无头探针自动核查。 |

## 三档布局、细条与焦点

| 档位 | 结论与依据 |
| --- | --- |
| 宽 `w >= 560` | 冻结源码按 `w - 16 >= 544` 切档。左栏 210 px，右栏 78 px 纵推子。560 px 时右栏净宽 326 px，四条及三个 4 px 间距共 324 px。条带级输出和实时读数缺项见 V2、V3。 |
| 中 `300 <= w < 560` | 冻结源码在净宽 284～543 px 渲染快照横条和单行横推子。300 px 时组名 88、M/S 各 20、推子 94、数值框 52、四个间距共 8，合计 282 px。逐行输出选择缺失，见 V2。 |
| 窄 `200 <= w < 300` | 200 px 时左右各 8 px，净宽 184 px。快照 152 + 4 + 28，时长／曲线 84 + 4 + 96，分组第二行横推子 184，底部 88 + 8 + 88。探针单独搭建 Mixer 与路由 Inspector 树，47 + 10 个启用按钮横向边界通过、两两零重叠、中心 57/57 命中。Inspector 选择器及恢复按钮为 184 px 全宽单列，文字完整性失败见 V1。 |
| 细条与冒泡 | 200 px 的现有正面积 `::` 细节点通过零圆角断言。源码共同使用 `audio_importer_ui.rs::thin` 显式置零，覆盖 4 px Track／Thumb、1 px Unity、3 px LiveBar。快照、M/S、组行及拾取项按钮内部的图标和标签用 `::`，`controls_ctx.rs::resolve_hit` 向父节点解析。中心点击经过生产命中解析。逐子节点边缘、其它菜单展开态及全部 Tab 停靠点无实测；进度细条、树导轨和告警竖条缺项见 V3。 |
| 键盘焦点 | Mixer 的 Tab → ↓ → Space 到试听片段选择并切换，Music 推子 → 增益 `0.80 → 0.81`。Inspector 从已打开的孤儿拾取进入搜索 → Master，Space 绑定 Master。源码核对筛选顺序为搜索、按分组树排列的候选，Shift+Tab／↑ 反向。未实测完整正反向遍历。 |

宽、中档结论基于冻结源码与布局预算。冻结 `--verify-audio-mixer` 的 AMX-11 固定构造 200 px，`--capture-editor` 无打开混音面板或路由拾取浮层的参数。共享验证补证目标为同配置的 Windows x64 MSVC Release，提供 Mixer 560／300／200 px、Inspector 200 px 的生产离屏 UI 树和截图，并记录全部焦点、装饰子节点命中、展开菜单和滚动裁切。此处保留为自动化覆盖缺口。

## 缺陷与复现

| 编号 | 控件及操作 | 观察与证据 |
| --- | --- | --- |
| V1 | 离屏打开夹具 `MixerVerify`，选中 `MissingGroup`，查看 `Fold_Audio` 内 `AudioOutputGroupPickBtn` 和 `AudioRouteReadout`。 | `inspector.png` 已在宽于 200 px 的停靠栏显示 `Missing 'MissingGroupI...` 和 `Path Gain 1.00 (+0.0...`。琥珀回退说明在独立卡内完整显示，Relink／Reset 可见。源码在窄栏仍构造相同的单行长标签。截图预览模式没有音频资产 backing，画面中的红色 Audio Clip 提示属于该抓帧入口，生产导入与路由以 AMX 回放为准。 |
| V2 | 宽档打开 Mixer，看 Music／Sfx／Weapons 条带顶端。切到中档查看同几行，再选择 Weapons。 | `Btn_MixerRouteOut_<gid>` 只出现在 `MixerGroupTools`，宽档位于选中组的左侧工具行，中档位于整个推子列表末尾。条带与中档各行缺少规格中的 Out，`MixerPathPreview` 仅拼组名，省略串联增益。依据 `frozen-source.txt` 的分支与构造器及冻结版 `audio_mixer_panel.rs`。 |
| V3 | 进 Play 后用 `Btn_MixerPreviewSnap_<sid>` 启动 1 秒过渡，Pause。另对 Weapons 独奏，观察 Music；打开孤儿回退卡与分组树。 | `MixerDevice` 只显示 Transitioning／Paused，缺 3 px 进度条、快照对与百分比；通道条缺活跃语音计数和 Solo-Muted。分组缩进使用字符、告警卡使用描边，缺规格列举的细导轨和 2 px 告警竖条。依据冻结版 `audio_mixer_panel.rs`、`audio_importer_ui.rs` 及 `frozen-source.txt`。 |

## 复现命令与退出码

从任务隔离工作树根运行。Editor 用临时夹具副本执行 AMX，原资产保持干净。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/50f0525-audio/me-editor.exe'
$out = 'tmp/docs-artifacts/task_a7e4fc46'
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e-50f0525'
& $editor --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer "$out/editor"
python -B scripts/verify-audio-mixer-snapshots.py --editor "$out/editor" --player "$qa/player-release.wav"
& $editor --nographics --capture-editor "$out/inspector.png" --width 1000 --height 1024 --mscene assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron --select MissingGroup
& $editor --nographics --capture-editor "$out/window-audio.png" --width 1000 --height 740 --open-menu window --submenu win-audio
```

四条命令均退出 0。对应日志为 `editor.log`、`verify.log`、`inspector.log`、`window-audio.log`。`verify.log` SHA-256 `346557c300d20df2f332467e77c54bc67f94ae1d5415be926b4be3e89397d5fe`。Inspector 帧 SHA-256 `9a9b4b0d26cf3aca5baab5c030cbaa3ed2729933b859a76cfee683b9329699d9`，窗口菜单帧 SHA-256 `dc2373c222e3bd5623eeb11b6abbcf916791438c2a54ef6c523677d615a090a8`。对两帧各抽检一次；菜单帧查看前压缩为 89,035 字节 JPEG。本单复用冻结二进制和生产包证据，未触发编译或 Cook。

## 返工复核

本轮保留 6ded70d 的原始判定及证据。共享候选目录、远端相关分支与本地 Git 历史均已复查。未找到 mixer-qa 签发的修复候选，且从 50f0525 到本任务 HEAD，Mixer 面板、路由 Inspector 和 AMX 探针源码未变。复核原清单三端文件大小与 SHA-256 均匹配，生产采样来源沿用上表。

| 项目 | 本轮判定 | 整改与重新验收范围 |
| --- | --- | --- |
| 三档整窗 | 560／300 px 仅有上文布局预算及源码检查。200 px 局部树 184 px 净宽、57/57 按钮中心命中、横向边界与零重叠通过。三档整窗未取得证据。 | 共享验证提供整窗停靠布局的 Mixer 560／300／200 px 与 Inspector 200 px，导出裁切区域、完整控件矩形及展开与滚动状态的离屏帧。 |
| V1 | 失败，冻结画面仍显示路由按钮与读数裁切。 | 在 crates/me-editor/src/inspector_audio_routing.rs 的 AudioOutputGroupPickBtn 和 AudioRouteReadout 复验孤儿长名、完整路由与增益、Relink／Reset。按上文 MissingGroup 抓帧命令复现。 |
| V2 | 失败，冻结源码仅在选中组工具行生成 Out，路径读数缺增益。 | 在 crates/me-editor/src/audio_mixer_panel.rs 的 strip、group_tools 和 MixerPathPreview，复验宽档每条条带及中档每行的 Out，并选择 Weapons 查串联增益。 |
| V3 | 失败，冻结源码缺过渡细条、快照对和百分比，缺 Solo-Muted、活跃语音计数、树导轨及告警竖条。 | 在 crates/me-editor/src/audio_mixer_panel.rs 的 MixerDevice、strip、group_row 以及 crates/me-editor/src/inspector_audio_routing.rs 的孤儿告警卡复验。按上文 1 秒过渡 → Pause、独奏 Weapons → 查看 Music、打开 MissingGroup 的顺序抓取状态。 |
| 正反焦点停靠 | 代表键序通过，全量正反遍历未执行。 | 扩展 crates/me-editor/src/headless_audio_mixer.rs 的 layout 探针，从无焦点开始记录 Tab／Shift+Tab 各站与首尾回环；打开快照、Out、孤儿拾取并筛选后，记录 ↑／↓、Space／Esc 与收起后的焦点落点。 |
| 装饰子节点命中 | 原探针的正面积细装饰节点零圆角通过，按钮中心 57/57 通过。逐装饰子节点命中未执行。 | 扩展同文件 geometry，逐个枚举可点击父控件的 :: 图标、标签和细条，验证中心及边缘经 controls_ctx.rs 的 resolve_hit 归到对应父控件。对所有厚度 ≤4 px 的装饰核验命名及圆角。 |

### 本轮可复现结果

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/50f0525-audio/me-editor.exe'
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/task_88eebf1e-50f0525'
$out = 'tmp/docs-artifacts/task_a7e4fc46-rework'
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item assets/audio-mixer-snapshots "$out/fixture" -Recurse
& $editor --project "$out/fixture" --nographics --verify-audio-mixer "$out/editor"
python -B scripts/verify-audio-mixer-snapshots.py --editor "$qa/editor" --player "$qa/player-release.wav"
```

- AMX 探针退出 0，11 通过、0 失败。新产物 $out/editor/audio-mixer-editor.json 的 SHA-256 为 42de171d1e00701ed522750f3c9eb0bc1f1ffb5d7eb74fdd92b6cf86858f8697，与原走查及 QA 一致。
- 使用 QA 留存 WAV 重跑，退出 0，MX-01～08 全通过。MX-07 两端各 9600 帧，最大差 0。V1 画面及 V2／V3 源码复现证据仍引用原记录目录。

### AMX-DESK-01

| 实测项 | 结果与执行条件 |
| --- | --- |
| 真实声卡交叉淡化听感 | 未执行。需要原生播放会话、可实际收听的物理输出及现场听测。已有离屏采样覆盖淡化曲线和双端一致性。 |
| USB 热插拔 | 未执行。需要真实 USB 音频设备，在原生会话播放中拔下并插回，记录恢复及可闻中断。 |
| 蓝牙断开／重连 | 未执行。需要已配对且可控制的蓝牙音频设备，在原生会话播放中断开并重连，记录恢复及可闻中断。 |
| 原生停靠拖拽 | 未执行。此轮运行限定无头，原生指针手势需在获准的原生会话中将停靠边界拖至 200 px 并记录停靠与尺寸。200 px 离屏几何、命中与焦点覆盖缺口分别见上表。 |

请制作人将 V1～V3 和离屏覆盖缺口派程序修复。mixer-qa 提供共享 Windows x64 MSVC Release 的候选清单、Editor 指纹及同源生产证据后，在原单按上表补齐。

## 修复候选复审 75906d7

保留 6ded70d 的缺陷定位和生产证据，以及 b5fe9e5 的旧版复核。此轮复用 task_93ca855e 签发的 Windows x64 MSVC Release，源码 `75906d70798602fddd11dd977e4b9a9b01d44d44`。确认包含 V1～V3 修复 `ca1fbf5` 和整窗探针 `3a0417e`。两项祖先检查均退出 0。

- 主工作区 `tmp/shared-release-candidates/75906d7/candidate.json` SHA-256 为 `9364c5efdb6a8df438cd085449c1bee57c568aa5a215b96b7faf2454148e052e`。三端大小和 SHA-256 复算均匹配清单。Editor 为 `3db485bc79da5f950bd6ac9fcd10aedb53a17dafb0017a1d1a9fa0a483d04bb2`，包内 Player 为 `085fe906c8d7ad93aa34b66d5480f8c87b1b7c0270260c52c3f99d0e2c13fbc8`，与候选 Player 一致。
- 主工作区证据 `tmp/docs-artifacts/task_a7e4fc46-75906d7/`，整窗见 `editor/amx-11-frames/`，完整停靠点见 `editor/audio-mixer-editor.json` 的 AMX-11。报告 SHA-256 为 `a80a3e9af001ebc7de0ba3e3e04bc3f127a4f1492a6ae9fd91a3f07cb027dc46`，与上游一致。
- 三线批次复核尚缺 task_8991cd35 签发的候选和同版本产物。检索共享清单与现有 Git 历史，未找到含 `1225ae0` 的已签发清单，远端也未返回该任务分支。75906d7 至 2dcbdcd 的非文档差异为 `crates/me-editor/src/headless_render_texture/runtime.rs`。制作人收到批次候选后按下列命令补跑 AMX-11 和同包 MX-07，正式批次判定需引用该候选的 Editor 指纹和新整窗。

| 检查 | 75906d7 判定及证据 |
| --- | --- |
| 三档整窗 | 8 帧齐全。`mixer-560.png`、`mixer-300.png`、`mixer-200.png` 分别为纵条、横行、双子行。200 px 探针核对 184 px 净宽、控件边界与裁切、零重叠、按钮中心命中及滚动显露。画面发现下列新增可读性缺陷。 |
| V1 | 原路由截断修复通过。200 px 的 `inspector-200-fallback.png` 和 `inspector-200-picker.png` 保留完整孤儿长名、Master 回退说明和 184 px 恢复按钮。搜索 Weapons 后 Space 绑定，完整读数为 Weapons → Sfx → Master、0.500（−6.02 dB）。Relink 与 Reset 各一笔场景撤销。拾取帧同时显示 Audio Clip backing 缺失红卡，Last Path 为 `clips/dc_right_pcm04.wav`。该帧对应离屏夹具，实际路由试听的 PCM 另外由 AMX-04/05 验证通过。 |
| V2 | 通过 560／300 px 条带和横行 Out、Master 固定、环或超深禁选、Space 调父与一笔 Mixer 撤销。`mixer-560-out.png` 和 `mixer-300-out.png` 记录展开态，Weapons 串联增益 0.500（−6.02 dB）。 |
| V3 | 通过。Default → CombatFocus 线性过渡暂停于 50%，模拟设备失效保持，单步 800 帧到 52%。3 px 进度、1 个活跃语音、Music Solo-Muted、Pass-Thru、树导轨和 2 px 告警竖条由 AMX-11 布局与状态断言覆盖。见 `mixer-560-paused-device-lost.png`。 |
| 正反焦点 | Mixer 三档全量 60／45／42 站，均从无焦点验证 Tab、Shift+Tab 及首尾回环。另测快照菜单、560／300 px Out 与 Inspector 拾取器的菜单正反环和方向键回环。Inspector 完整拾取环 6 站，筛选后 2 站。Space 提交和 Esc 退出的落点按 `headless_audio_mixer_ui.rs` 的对应菜单断言复验。 |
| 装饰命中 | 750 次通过，宽／中／窄 Mixer 为 276／222／201 次，Inspector 为 51 次。生产命中解析检查可见子节点中心与边缘，经 `::` 归父。对应细条厚度 ≤4 px 时圆角为 0。 |
| 窄档新增缺陷 | 200 px 整窗出现 M／S 和快照 Go 按钮省略号，影响 §3、§4.3 的状态与操作识别。复现为下方 Editor 命令后打开 `mixer-200.png`（SHA-256 `31538a36597b66d0e08be3b3e2bd86d5e716ac50bb2dd5b4c6b5a0089a48a08a`）。请程序在 `crates/me-editor/src/audio_mixer_panel.rs` 的 `button`、`strip` 与 `Btn_MixerPreviewSnap_*` 构造处检查 20／28 px 控件在 `text_btn` 内的可用字形宽度，修复后为 200 px 帧补 M、S、▶ 可读性的断言。几何、焦点和命中通过。 |

### 执行与退出码

从隔离工作树根执行。夹具使用副本，复用上游同候选包内 Player 的 WAV，未触发构建或 Cook。8 张原图已留证，按 1024 px 长边压缩抽检 `mixer-200` 与 `inspector-200-picker` 两帧。

```powershell
$g = 'G:/work/github/MEgine'
$o = 'tmp/docs-artifacts/task_a7e4fc46-75906d7'
New-Item -ItemType Directory -Force $o | Out-Null
Copy-Item assets/audio-mixer-snapshots "$o/fixture" -Recurse
& "$g/tmp/shared-release-candidates/75906d7/me-editor.exe" --project "$o/fixture" --nographics --verify-audio-mixer "$o/editor" --capture-audio-mixer-frames
python -B scripts/verify-audio-mixer-snapshots.py --editor "$o/editor" --player "$g/tmp/docs-artifacts/task_93ca855e/75906d7/player.wav"
```

Editor 退出 0，AMX-01～11 全通过。独立对账退出 0，MX-01～08 全通过。MX-07 同候选包内 Player 与 Editor 各 9600 帧，逐帧最大差 0。风险为窄档字形裁切和整窗夹具缺失提示，待批次验证范围见上表。

### AMX-DESK-01（AMX-12）

| 原生用例 | 状态及条件 |
| --- | --- |
| 真实声卡交叉淡化听感 | 未执行。需要实际声卡、原生输出会话和现场监听。已有同候选 PCM 逐帧证据。 |
| USB 热插拔 | 未执行。需要在原生播放中拔出并插回物理 USB 音频设备，记录恢复及可闻中断。 |
| 蓝牙断开与重连 | 未执行。需要可控的已配对设备，在原生播放中断开并重连。 |
| 原生拖拽停靠与 DPI | 未执行。需要获准的原生会话和指针输入，验证拖至 200 px 与 DPI 切换。无头已覆盖 200 px 停靠几何、命中和焦点。 |

## 批次冻结候选复审 a00cbf1

保留 6ded70d、b5fe9e5、a699442 的原判定与生产证据。本轮正式结论归属 task_8991cd35 签发的 Windows x64 MSVC Release `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`。`git merge-base --is-ancestor 82ccc55 a00cbf1` 退出 0。共享候选清单与 Editor、Player、CLI 的 SHA-256 均已复算，与 QA 签发记录一致。清单 SHA-256 为 `b883ce7841e8b6d5b77d4809b3c2ab0b7b2da5cf6e5ecd4d421afb80d0fe33b4`，Editor 为 `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`。历史 §1～5 完整矩阵继续按上文版本归档。

共享根为 `G:/work/github/MEgine/tmp`，清单位于 `shared-release-candidates/a00cbf1/candidate.json`，下表产物相对 `docs-artifacts/task_8991cd35/a00cbf1/mixer/`。同候选 AMX-01～11 退出 0，报告 `editor/audio-mixer-editor.json` SHA-256 为 `243e58170a0d008f3b44c265525b5add46d98868efc61e6605cea763201b1646`，8 张整窗均位于 `editor/amx-11-frames/`。

| 项目 | 复审判定 |
| --- | --- |
| 三档整窗及字形 | 560 px 纵条、300 px 横行、200 px 双子行通过。三档各 60／45／42 个按钮，边界、零重叠、中心命中及裁切后的焦点显露通过。200 px 的 184 px 净宽与 Inspector 9 个按钮通过。抽检 `mixer-200.png`，5 个 M、5 个 S、1 个 ▶ 可辨，AMX-11 原始绘制回执确认 11 个完整字形 quad。原图 SHA-256 为 `bd1e3d4c3d2496b3521462a90cc728885ad158ef3da9ad9202b0255d2b2cc3b2`。 |
| V1 | 200 px Inspector 的孤儿长名换行、Master 回退说明、Relink／Reset 和拾取列表通过。筛选 Weapons 后 Space 绑定，恢复焦点；路由读数为 Weapons → Sfx → Master，0.500（−6.02 dB）。Relink／Reset 各记一笔场景撤销。 |
| V2 | 560／300 px 的逐组 Out、Master 固定、环／超深禁选、Space 改父组与一笔 Mixer 撤销通过；整窗见 `mixer-560-out.png` 与 `mixer-300-out.png`。 |
| V3 | 暂停及模拟设备失效保持 50%，单步 800 帧到 52%。Default → CombatFocus、3 px 进度条、活跃语音 1、Music Solo-Muted、Pass-Thru、树导轨和 2 px 告警竖条通过。见 `mixer-560-paused-device-lost.png` 和 AMX-11。 |
| 正反焦点及装饰 | 复核三档 60／45／42 站的全部 Tab／Shift+Tab 与首尾回环，快照／Out／Inspector 菜单的方向键回环和提交／取消落点。Inspector 拾取完整 6 站、筛选后 2 站。装饰中心和边缘经 `::` 命中归父，共 750 次（276／222／201／51）；≤4 px 细条零圆角。 |
| 夹具音频提示 | 抽检 `inspector-200-picker.png` 仍见 Audio Clip 的红色 backing 缺失提示，Last Path 为 `clips/dc_right_pcm04.wav`，SHA-256 为 `b17a28a327cd8a17bdebd4dabf9607b4c472d2540aaa4b009ba6dc9f0a8bd526`。以 MissingGroup 打开 200 px Inspector 拾取器即可观察。提示入口是 `crates/me-editor/src/inspector_audio_actions.rs` 的 Invalid Audio 分支；若需无红卡展示帧，抓帧夹具需提供该 GUID 对应的音频 backing。V1 路由和生产音频分别以 AMX-11、AMX-04/05 与 MX 回执判定。 |

复现抓帧沿用 QA 命令，在夹具副本上运行冻结 Editor 的 `--project <夹具副本> --nographics --verify-audio-mixer <输出目录> --capture-audio-mixer-frames`。本次直接复用原始整窗与 JSON，两张抽检图按长边 1024 px 压缩后查看。未重新构建、Cook 或采集原生桌面。包内 Player 指纹沿用 QA 出包时的记录 `49e7710bb0c830f13fa9401a0706f8f526ea59bf0000b86f43e8dadeebe464ca`，已与冻结 Player 实文件指纹核对；临时 Cook 包已由 QA 清理。留存 `player.wav` 指纹复算匹配签发汇总。独立对账命令如下。

```powershell
$m = 'G:/work/github/MEgine/tmp/docs-artifacts/task_8991cd35/a00cbf1/mixer'
python -B scripts/verify-audio-mixer-snapshots.py --editor "$m/editor" --player "$m/player.wav"
```

退出 0，MX-01～08 全通过。MX-07 同候选 Editor 和包内 Player 各 9600 帧，最大逐帧差 0，二次 Play 恢复通过。复核日志及两张预览位于隔离工作树的 `tmp/docs-artifacts/task_a7e4fc46-a00cbf1/`，日志 SHA-256 为 `346557c300d20df2f332467e77c54bc67f94ae1d5415be926b4be3e89397d5fe`。

### AMX-DESK-01（AMX-12）实测状态

| 项目 | 状态与执行条件 |
| --- | --- |
| 真实声卡交叉淡化听感 | 未执行。需物理声卡输出、原生播放会话和现场监听。 |
| USB 热插拔 | 未执行。需原生播放中拔出并插回实体 USB 音频设备，记录恢复和可闻中断。 |
| 蓝牙断开／重连 | 未执行。需已配对的实体蓝牙音频设备，在原生播放中实测断开、重连及恢复。 |
| 原生拖拽停靠与 DPI | 未执行。此次验收限定无头，需获准的原生桌面会话及指针操作，实测拖至 200 px 与 DPI 切换。离屏尺寸、命中和焦点已通过。 |
