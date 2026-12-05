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
