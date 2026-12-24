# MEgine 已实现能力

## 交付结果

截至 2026-12-24，编辑器交互更新至 `06af644`。下表汇总各专项在对应候选上的实测结果，未做整版联合验收。查看[验证范围与原始记录](testing-batches.md)。

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 实体组件 Inspector | 支持固定选区、搜索添加缺失组件、复制与粘贴组件、重置和移除。多选时显示公共属性，混合值用横线标识。可精确输入或拖动单轴，按对象保留比例和未改通道。覆盖 Transform、Rect Transform、渲染、材质、灯光、相机、物理、音频和动画。可批量指定材质与贴图、音频、Timeline 和 Animator 资产。 | Windows Debug。实测输入、批量撤销、取消、锁定和三档宽度离屏布局。各组件可编辑字段仍有差异。未逐组件与 Unity 做像素比对。[交互](../crates/me-editor/src/inspector_multi.rs) · [验证范围](testing-batches.md) |
| 2D 与 Canvas 多选 | 支持 Sprite、Image 填充与透明度命中、Text 字体栈、Button 单击事件、Canvas Group 透明度与交互开关、Raw Image 纹理、着色和 UV 矩形。可在一次撤销中恢复每个对象的原值。 | Windows Debug。验证了混合值、无效 UV、资源失效和拖动中切换选区。固定 Inspector 与顶部 Component 菜单分别使用固定对象和层级选区。 |
| Canvas 与 Canvas Scaler | 可批量增删组件、复制粘贴设置、切换渲染模式、拖入相机、调整排序、像素吸附和导航。支持按屏幕尺寸缩放与固定像素尺寸。自动分配首选控件时，各画布按层级选取自己的可聚焦子控件。任一画布没有可用目标时，整组保持原值。 | Windows Debug。粘贴保留各目标的相机与首选控件绑定。切换模式保留隐藏值。世界空间不使用缩放器与像素吸附。验证了锁定选区、批量撤销、保存重开以及 200、320、440 像素下的单选和多选布局。 |
| Canvas 像素吸附与 Raw Image | 编辑器与 Player 使用相同的绘制边界、裁剪和点击判定。旧纹理的 `.meta` 省略 `max_size` 时读取默认值 4096，保留原 GUID、颜色空间和 mip 设置。像素吸附示例的 Windows 包包含主场景、默认开启、显式关闭及无画布四个场景。 | Windows Debug。640×360 和 480×270 下，两端共有的 34 帧和 82 次点击记录逐项一致。编辑器另验 8 项撤销与重做。相机空间、世界空间和 Scene 预览与历史版 `c7eefdd` 的 20 帧逐像素一致，点击与投影记录相同。 |
| Canvas 标准控件 | 可批量添加、复制、粘贴、重置和移除 Slider、Scrollbar、Toggle、Toggle Group、Dropdown。可编辑滑杆量程和方向、滚动条轴向、互斥开关、下拉值和占位文字。多选可增删、排序下拉选项，修改图标和本地化键。Slider、Toggle 和 Dropdown 支持按类型编辑值变化事件及各五种状态色，Toggle 支持开关两组共十个图片槽。 | Windows Debug。粘贴保留各自的子节点引用，关联修改可一次撤销。绑定 Scroll Rect 的滚动条进度与大小只读。下拉列表只编辑共有行，保留较长列表的尾部。回调类型不同时需先统一类型。互斥冲突显示原因，涉及锁定对象时整体取消。 |
| 遮罩与图形效果 | Mask 支持多选切换启用、显示遮罩图形和调整透明度阈值。Rect Mask 2D 可批量修改四边补距和双轴柔化。Shadow 与 Outline 可批量修改颜色通道、阴影偏移和描边宽度。支持组件复制、粘贴和整组撤销。 | Windows Debug。验证了混合值、依赖补齐、无效输入和取消预览。单选播放中可临时调整补距，柔化只读。 |
| 滚动与输入 | Scroll Rect 可按每个视口的溢出范围定位内容。Input Field 支持批量修改文本、字符上限、输入类型、状态色、值变化及提交事件。粘贴保留各对象的绑定，修改样式时保留自定义子文本。 | Windows Debug。播放中单选可临时调整滚动位置。停止播放后恢复原值和历史。输入法验证使用合成事件，未验证系统候选窗。 |
| Canvas 预制体 | 可从覆盖列表定位折叠字段，查看标记、右键还原或写回源文件。根画布内嵌的缩放设置与独立 Canvas Scaler 可分别定位、还原和写回。支持 Canvas Group 四个属性、Image 填充方式、起点、填充量和顺时针方向，以及遮罩、图形效果、布局和标准控件的相应字段。 | Windows Debug。双实例验证了撤销、锁定保护、写回后重开及保留另一实例的覆盖与源文件 GUID。嵌套父资源与变体还原缩放设置后保留排序覆盖，子资源与基资源内容未变。Image 填充在 200、259、260、320、440 像素宽度下通过输入及还原检查。原生 Shift 拖动和 Alt+Tab 切换待验收。 |
| Canvas 自动布局 | Layout Element、水平、垂直和网格布局组、Content Size Fitter 与 Aspect Ratio Fitter 可批量编辑公共属性。切换布局时保留每个对象的设置。支持混合值、约束数量、宽高比校验、依赖补齐和整组撤销。 | Windows Debug。烘焙与对象诊断保留在单选。验证了固定目标、取消预览和停止播放后的恢复。自动布局、内容适配、宽高比创作及控件回放通过。 |
| 项目场景与运行切换 | 在构建设置和项目设置中编辑同一份场景列表。支持排序、启用、撤销、重连和启动预检。场景切换失败时保留原场景。 | Windows Debug 场景列表 16/16。保存时将上一次清单备份到 `tmp/docs-artifacts/builds/meproject.ron.bak`，重写后的清单不保留注释和未知字段。 |
| 2D 排序与物理 | 排序组覆盖层级编辑、脚本和旧场景读取。单向平台支持从下方穿过和从上方落地。 | 排序组 7/7，单向平台 12/12。Windows 无窗口验证。 |
| GPU 实时分析 | Editor 与 Player 接入 GPU 计时。RX 6800 XT／Vulkan 上，64 次读回全部收到信号，63 帧有非零时间戳。帧调试捕获与恢复、计算通道和禁用模式通过离屏验证。 | Debug 定向测试。全零计数按异常处理，未验证 Release 性能开销和原生窗口交互。 |
| Canvas 图文混排 | 两档分辨率下，编辑器和播放器各通过 50 项，50 对画面逐像素一致。文本链接两端各通过 20 项。 | Windows 冻结版本，覆盖资源替换、链接命中和事件顺序。 |
| 音频与动画编辑 | 压缩器的 6 组操作通过。动画分层面板在 200、381、409 像素宽度下均可切层、调权重和撤销。 | Release 编辑器回放，覆盖窄栏和键盘操作。 |
| 2D 物理 | 复合碰撞体通过 11 个场景，覆盖跨接缝、孔洞、离散区域和碰撞事件。区域效应器通过 13 项编辑器测试。 | 固定步和无窗口测试。复合碰撞体仍需正式双端回放。 |
| 2D 粒子拖尾 | 编辑器源场景与播放器打包场景的 95 个检查点一致。旧场景默认不产生拖尾。 | Debug 定向验证。Release 画面对照和遮挡效果待验收。 |
| 静态网格细节层级 | 12 项渲染测试和 5 项存档测试通过。新版本能读取旧版 MSCENE41 场景。 | 离屏绘制和存档兼容性测试。 |

## 分模块能力清单

**盘点基线** `rewrite/v2@dff1be3d46c21e042c8cf94fb0b6a47567439b45`。本文沿用原路线图 §2 的 01～12 编号，按使用顺序先列 Canvas／2D。原路线图保留立项时的状态。[原路线图](designs/unity-capability-roadmap.md#2-unity-6-能力对标全景矩阵) · [批次台账](testing-batches.md)

**模块概览**　Canvas 与二维创作覆盖 06、01～04 和 05 的二维渲染；横切底座和平台发布归 12，脚本归 08，动画和光照归 05，物理和静态导航归 07，帧诊断归 11，粒子归 09，Hub 归 10。音频在原矩阵 §2 无独立编号，作为 12 的项目与 Player 能力补录。

**仍影响验收的缺口**

- 第 3 轮已合入的 EventTrigger、Image 渐变、Surface Effector、Mixer 混响、单层 Animator 子状态机、Hub 置顶、静态导航及双骨 IK，仍分别有候选矩阵、作者走查或原生项待签收。胶囊扫掠本体 CC-01～08 已通过，独立查询回归仍待回填。
- 动画片段事件已验证 Windows、Edge WebGPU 与 Android x86_64 模拟器；Timeline 原生走查和 Android arm64 设备运行缺回执。刚体显示插值 RI-06／RI-08 已补验，结论适用于固定候选 `406a21d`。
- RawImage、Mixer 分组低通、SpriteShape2D 与 Canvas 悬停提示在基线只有规格或夹具证据。Editor 性能恢复已有修复和离屏回归，MIYU 原生性能门禁缺有效样本。[原生门禁](test-records/task_995926b9.md)

**判定口径**　「规格」表示只定位到规格或夹具；「合入」表示固定树存在可达代码，运行证据缺失；「部分」表示仅有定向实测、历史失败未关闭或仍有指定待项；「签收」表示所列专项和候选范围有完整回执。Editor／Player 默认指 Windows x64 原生宿主；其他平台和具体候选单列。交接清单和 `task-board.jsonl` 用于定位，源码及合入历史确定实现，台账和原回执确定验收。表中的提交可能是实现、冻结候选或验收归档，按所在句说明。历史归档可用 `git show <回执提交>:docs/test-records/<任务ID>.md` 读取。原始取证路径见各回执。

## Canvas 与 2D

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 06 Canvas 基础 | 创建 Canvas／Image／Text，通过 Rect Transform、Canvas Scaler 和渲染模式面板配置锚点、缩放、Overlay、相机空间和世界空间。Game 与 Player 走共享呈现、布局和命中。 | Editor／Player **部分**。基础、布局和焦点有批次实测；各模式的全部原生输入组合缺总签收。见台账批次 6～9，`task_071f710d`。[创建入口](../crates/me-editor/src/canvas_menus.rs) · [共享桥](../crates/me-ui-bridge/src/lib.rs) · [台账](testing-batches.md) |
| 06 自动布局与滚动 | 水平／垂直／网格布局、Layout Element、Content Size Fitter、Aspect Ratio Fitter、ScrollRect、Scrollbar、CanvasGroup。组件 Inspector 配置，Game 可验证滚动和输入门控。 | Editor／Player **部分**。自动布局、内容自适应和 CanvasGroup 有双端记录；Aspect Ratio Fitter 固定 Release 见 `task_52e180ed`；Scrollbar 归档和 Prefab 绑定见 `task_889f21fb`、`task_ae36781a`，独立整单签收缺回执。[组件菜单](../crates/me-editor/src/canvas_menus.rs) · [台账](testing-batches.md) |
| 06 标准控件与焦点 | Button、Toggle、Slider、Dropdown、InputField，指针捕获、焦点导览、键盘／手柄确认与 CanvasGroup 门控。Canvas Inspector 采用统一深色组件栏、属性列和事件参数区。Rect Transform 支持分轴编辑、折叠锚点和 4×4 锚点预设。通过 Inspector 与 Game，离屏入口 `--verify-canvas-standard-controls`、`--verify-canvas-focus`。 | Editor／Player **部分**。台账批次 9、11、13 记录双端矩阵，原生 IME、DPI 与失焦按对应任务记录。[入口](../crates/me-editor/src/headless_canvas.rs) · [台账](testing-batches.md) |
| 06 图像填充、遮罩与特效 | Image 条形／径向 Fill、Alpha 命中、RectMask2D 含软边、图像 Stencil 遮罩、Shadow／Outline。Image、Mask 与效果组件 Inspector，Game 中采样和命中；离屏入口含 `--verify-canvas-image-fill`、`--verify-canvas-image-alpha-hit`。 | Editor／Player **部分**。Image Alpha 在 `57029e4` 的 AH-01～07 双端通过，Cook 最终对账一致；图像遮罩 `task_3f81d152` 与 CGE 联验，软边及各效果验收按专项。见 `task_6cb0982d`、`task_0400124b`。[入口](../crates/me-editor/src/headless_canvas.rs) · [台账](testing-batches.md) |
| 06 Sprite Swap | Button／Toggle 各状态切片、ColorTint、图集重打包与缺图回退；Inspector 和 `--verify-canvas-sprite-swap`。 | Editor／Player／Windows Cook **签收**。运行矩阵 `4203219`，SS-04 三帧采用 `50f0525`，视觉 `task_82d5fee5` 无待项。[台账](testing-batches.md#canvas-spriteswap--release-双端与-ss-04-视觉收口) |
| 06 文本与项目字体 | 项目字体导入、字体栈回退、文本溢出、内联精灵和链接解析／命中。项目字体设置、Text Inspector、Game 及 `--verify-canvas-text-links`。 | Editor／Player **部分**。项目字体 FA-01～08 整单复审含 Web 首帧，`task_4bbc6c87`；内联精灵 Windows Release 双端与独立包见 `task_57e18577`；链接解析／命中见 `task_15412f5c`，链接与溢出缺完整联合签收。[字体入口](../crates/me-editor/src/font_settings_ui.rs) · [台账](testing-batches.md) |
| 06 读屏 | Canvas 语义树、导航与朗读事件，Windows 宿主桥和 Editor Game 可见区域裁剪；双端 `--canvas-screen-reader-script`。 | Windows Editor／Player **部分**。固定双端语义机测与 SR-05 定向补证有回执，剩余机器门禁未全部放行，Windows Narrator 原生听测未执行。见 `task_9dd47f47`、`task_06544e33`、`task_5f021b50`。[Narrator 回执](test-records/task_2ae2afaf.md) · [台账](testing-batches.md) |
| 06 本地化 | 字符串表、参数及 Float 精度、运行时同帧切换、缺键诊断。Project 新建、项目设置、绑定 Inspector 及 `--verify-localization`。 | Editor／Player／Windows Cook **部分**。`6a7eb8b` 的 LC-01～08、UE-LC-01～06 通过；`task_7344bf29` 后续候选的 200 px 精度标签 9 项通过。该回执尝试匹配当时主干的构建因 MSCENE65 编译错误失败，修复已合入 `e3eab38`，缺含修复主干的同入口复验。[作者入口](../crates/me-editor/src/localization_settings_ui.rs) · [精度标签回执](test-records/task_7344bf29.md) · [台账](testing-batches.md) |
| 06 拖放与虚拟列表 | Drag Source／Receiver、拖放失效取消和 Scene 作者状态；固定行高列表按视口复用行，可由脚本更新。Inspector 与 Game，离屏路由和列表探针可达。 | Editor／Player **签收**。拖放 DD-01～08、CDDU-01～12 分别采用 `915a81b` 与修复后 Editor `1635c51`；后者未重跑 Player 全量。虚拟列表修复后共享候选 `ef80ade`，按 `task_eb874c17` 的专项范围。[共享列表](../crates/me-ui-bridge/src/canvas_virtual_list.rs) · [台账](testing-batches.md) |
| 06 EventTrigger（第 3 轮） | 有序事件绑定、脚本槽、焦点与确认路由；Inspector 绑定、Editor Game 与 Player 无头回放，Cook 保留归档。 | **部分**。`224a33c` 合入，`e33ecd4` 修复按钮确认期间右键误消费。原 `2658920` 的 27 个运行子例通过；修复候选 `40a856f` 的 ET-04 双端、作者回放及五包 Cook 通过。200 px 遮挡、缺失槽重绑及作者复审仍待 `task_04451284`／`task_49dac797`。[共享路由](../crates/me-ui-bridge/src/canvas_event_trigger.rs) · [对账](test-records/task_02ea7c1c.md) |
| 06 Image 双色线性渐变（第 3 轮） | Image Inspector 可编辑两色与方向，绘制与 RON／BIN 归档已接线。 | Editor／Player **部分**。`d106bb4` 合入，`e3eab38` 三端已冻结，Cook、像素总签收和 200 px 走查仍由 `task_52e82d48`、`task_53da6174` 收口。[Inspector](../crates/me-editor/src/inspector_image_fill/gradient.rs) · [冻结回执](test-records/task_c6433227.md) |
| 06 RawImage、悬停提示（第 3 轮） | RawImage 的纹理与 UV 区域已有规格及独立像素材质；悬停提示的延迟显示与作者状态已有规格。基线未找到对应生产 Canvas 组件和作者注册入口。 | **规格**。RawImage `f355ceb`、`34a2c61`；提示 `task_8e2a9fe9`。两项均缺基线运行回执。[RawImage](designs/canvas-raw-image-round3.md) · [悬停提示](designs/canvas-tooltip.md) |
| 06 屏幕安全区与横竖屏适配 | 有安全区容器、平台边距和同帧布局规格。生产组件、平台内缩注入及作者入口缺证据。 | **规格**。`task_c9ee09ea`，缺设备旋转及双端布局矩阵。[安全区规格](designs/canvas-safe-area.md) |
| 01 精灵、排序与遮罩 | 纹理切片、SpriteRenderer、层／序、Sorting Group、九宫显示与 Sprite Mask。Project 选图、Place Sprite in Scene，或创建 2D Sprite／Sprite Mask 后编辑 Inspector。 | Editor／Player **部分**。图集切片与像素相机见 `task_f35859b7`；Sprite Mask 冻结双端及作者回执 `task_310a3af8`、`task_b41334c7`。排序组 Windows 双端 WT-01～07 通过，其他平台待验。[菜单](../crates/me-editor/src/canvas_menus.rs) · [台账](testing-batches.md) |
| 02 正交、像素相机及跟随 | Camera 正交投影、Pixel Perfect、目标跟随、死区、阻尼和边界。Scene／Inspector 配置，Game View 和 Player 可运行。 | Editor／Player **部分**。跟随候选 `feb9c18` 有 35 项正式双端、64 项 RGBA8 零差，原生桌面输入、DPI／IME 按 `task_f32fb2bd` 的范围另查。见 `task_180d0e5c`。[台账](testing-batches.md) |
| 02 相机堆叠与虚拟相机 | Base／Overlay 顺序及 Canvas 单次路由；虚拟相机按优先级选举并混合，Inspector 可编辑。 | Editor／Player **部分**。堆叠 `3420f5d` 的 CS-01～09 通过，CS-06 用目标分类替代用例。虚拟相机 `f7377eb` 的 VC 矩阵有失败；后续 `778d8a9` 的 VC-05 双端和 Inspector 81/81 步通过，Wasm 门控修复 `b06ef35`。缺修复后的共享 Release 全矩阵。[定向修复](test-records/task_41ac9f90.md) · [VC-05 回执](test-records/task_e26725a5.md) · [台账](testing-batches.md) |
| 02 2D 渲染纹理（第 3 轮） | 相机输出 RT、Canvas 采样、依赖闭包、自环截断及 Frame Debugger 分类。Render Texture 资产、Camera 输出与 Image 绑定入口可达。 | **签收**正向发布补验。Windows 双端、旧档与 Cook 见批次；Edge 用 `f6cff84`，Android API 36 x86_64 与 Windows 包用 `ba47efd`；arm64 设备运行缺回执。[编辑入口](../crates/me-editor/src/render_texture_actions.rs) · [平台回执](test-records/task_e42e9571.md) |
| 03 SpriteAtlas | Sprite Atlas 资产、成员管理、稳定切片绑定、打包／散图回退和法线配对。Project Create > 2D > Sprite Atlas，Inspector 重打包，CLI Cook 收集依赖。 | Editor／Player／Windows Cook **部分**。图集作者链见 `task_f35859b7`，法线驻留、旧档与 Light2D Release 见 `task_af1426a5`、`task_da4d63c0`。[图集面板](../crates/me-editor/src/sprite_atlas_ui.rs) · [台账](testing-batches.md) |
| 04 Tilemap | Tile Palette、矩形／等距网格、Scene 画笔、分块绘制、RuleTile／Variant 和矩形 AnimatedTile。Hierarchy 创建 Tilemap，Project 创建瓦片资产。 | Editor／Player **部分**。矩形批次 8、等距双端和矩形回归 `task_a866d6c9`、窄栏复验 `task_de5ac539`；RuleTile `task_0f11d7a2`、动画瓦片 `task_b6654b4e`。六边形网格、画笔、碰撞轮廓和静态分块复用已通过定向测试。原生窗口交互待验。[网格入口](../crates/me-editor/src/tile_palette_topology.rs) · [台账](testing-batches.md) |
| 05 二维光照、折线和拖尾 | Lighting 2D 面板及组件 Inspector、Sprite 法线和硬阴影、Tilemap／粒子受光；LineRenderer2D 折点编辑、TrailRenderer2D 运行轨迹。 | Editor／Player **部分**。光照见 `task_21c2b121`、`task_da4d63c0`；折线第三轮补验含 LR-05a／05b，`27b9ab4` 关闭视觉项。拖尾 `03d01d5` 双端入口各 17 个用例退出 0，正式比较器退出 1，报告字段及旧档实绘缺证据。[光照面板](../crates/me-editor/src/lighting_2d_panel.rs) · [拖尾回执](test-records/task_150863af.md) · [台账](testing-batches.md) |
| 05 SpriteShape2D（第 3 轮） | 闭合样条填充与铺边已有 UE、夹具和对拍驱动，基线未定位到生产组件和 Scene 作者入口。 | **规格**。`a83b1eb`、`ec54a54` 交付夹具及验收口径，缺生产宿主回放。[UE](designs/sprite-shape-2d-ue.md) · [夹具](test-records/task_96a18fb4.md) |

## 场景、Prefab、编辑器与脚本

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 12 场景、序列化和编辑循环 | 项目场景列表、RON／二进制、历史档解码及稳定引用；Hierarchy／Inspector、场景打开与保存、Play／Stop 快照、撤销／重做；Player 可从工程或发布包加载。 | Editor／Player **部分**。台账 M1.5、批次 3、各组件往返及包内用例分开验证；未找到所有当前组件的单次快照／撤销总签收。MSCENE81 保存 Animator 和 Timeline，MSCENE82 保存四个材质贴图引用。已验证旧档解码和 Player 重载。MSCENE65 编译阻断修复在 `e3eab38`。[场景操作](../crates/me-editor/src/scene_ops.rs) · [场景列表](../crates/me-project/src/scene_list.rs) · [台账](testing-batches.md) |
| 12 叠加场景（第 3 轮） | 构建场景列表、运行时叠加装卸和活动场景、Play／Stop 恢复、纹理驻留与发布依赖。脚本宿主及 `verify-additive-scene.py`。 | Editor／Player／Windows 独立包 **签收**。`b13f91f` 双端 A1～A5 每端 27 步、包内 27 步通过，原包 42 项指纹一致。见 `task_d451ba5c`。[场景切换入口](../crates/me-editor/src/play_scene_switch.rs) · [台账](testing-batches.md) |
| 12 Prefab | 实例来源、覆盖／局部还原、源 Apply、单层变体、单层嵌套及 Cook 依赖。Project Prefab 资产和实例 Inspector 有入口。 | Editor／Player／Windows 包 **部分**。实例与 Apply 见 `task_78bfcbd2`、`task_5806975d`；变体六实例双端及 Android GLES 首帧另见 `task_1437de99`。单层嵌套第三轮 **签收**专项，PN-01～04／07 与 PN-07 视觉用 `14c7e3c`，PN-05／06 沿用 `e769d1a`。[实例入口](../crates/me-editor/src/inspector_prefab.rs) · [嵌套复验](test-records/task_703948ab.md) · [视觉验收](test-records/task_5b993460.md) · [台账](testing-batches.md) |
| 12 编辑器工作区和输入 | Scene 与 Hierarchy 支持多选、层级剪贴板、创建父级、调整顺序和保持世界姿态。F 聚焦选区，Gizmo 支持 Pivot／Center、吸附和批量撤销。另有停靠面板、Game、Project 和 Inspector。Input Actions 支持键鼠映射、运行态重绑和焦点归属，入口为 Window > General > Input Actions。 | Editor／Player **部分**。输入 F01～F18 见 `task_19520129`，宽窗与重绑反馈见 `task_2d90962b`，原生性能门禁 `task_995926b9` 未签收。[输入面板](../crates/me-editor/src/input_actions_panel.rs) · [原生门禁](test-records/task_995926b9.md) · [台账](testing-batches.md) |
| 08 脚本创作与调试 | JS／TS 资产创建、脚本组件多槽、生命周期与字段绑定；QuickJS、DAP 断点、变量和 TypeScript 源码定位。Project Create、Inspector 槽及 Edit > Script Debugger。 | Windows Editor／Player 运行，Editor 调试 **部分**。脚本组件和双端生命周期见 `task_db13cd39`，断点与源码定位见 `task_fd2cf63a`；浏览器／Android 脚本能力按已验载荷列于发布，完整调试宿主矩阵缺回执。[资产创建](../crates/me-editor/src/context_menus.rs) · [调试菜单](../crates/me-editor/src/menus.rs) · [台账](testing-batches.md) |
| 08 Play 脚本热重载 | 依赖分组、候选 VM、原子换代、失败回滚、源码定位与调试连接。Editor Play 导入变更，离屏探针 `headless_script_hot_reload`。 | Editor **部分**。`task_e5d2b23a` 固定 Release 及 D12 修复复验，`task_f86a7a81` 补 HR-02，视觉见 `task_7b760de8`；Player 热换代缺入口及回执。[实现](../crates/me-editor/src/script_hot_reload.rs) · [台账](testing-batches.md) |

## 动画

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 05 Timeline、Animator 和蒙皮 | Timeline／Animation 与 Animator Controller 编辑窗口，2D Sprite／Canvas 动画、Sprite 骨骼和权重、3D GPU 蒙皮；双端运行，2D 骨架可共享与换装。可编辑关键帧、参数、过渡和退出时间，独立预览并保存动画资产。Scene 使用当前蒙皮姿态拾取和聚焦。本轮三处阴影固定采样未通过，详见台账。 | Editor／Player **部分**。2D 蒙皮见 `task_156a2747`，3D 双实例 GPU 见 `subtask_f0cba481`。第 3 轮换装专项 **签收**，`14c7e3c` 的 SW-05 两档各 18 项及视觉 `task_4c4dcd7d`，Player 与 SW-01～04 沿用原回执。[窗口菜单](../crates/me-editor/src/menus.rs) · [GPU 蒙皮](../crates/me-render/src/skinning_3d.rs) · [台账](testing-batches.md) |
| 05 动画片段事件 | Timeline 事件行、稳定脚本接收槽；Sprite／Canvas 固定步派发、同帧顺序、故障槽回滚和健康槽提交。Editor `--verify-animation-events`、独立 Player 与生产 Web／Android 入口。 | **部分**。`85f2bec` Windows 双端九场景 13 检查点、离屏 UE-AE-01～06 通过；`af5fca8` Windows 13/13、Edge WebGPU 10/10、Android API 36 x86_64 四后端首帧与恢复通过。arm64 已出包，设备未测；原生 Timeline `task_4a474137` 缺回执。[入口](../crates/me-editor/src/headless_anim2d_events.rs) · [双端回执](test-records/task_51e958a6.md) · [三端回执](test-records/task_e07fc2c2.md) |
| 05 一维与二维混合树（第 3 轮） | Animator 侧栏配置一维阈值和二维方向节点，运行时采样、事件与 Cook 依赖闭包。 | Editor／Player **签收**相应专项。一维双端 `task_b381e379` 与侧栏 `task_e9f6337d`；二维共享 Release 与侧栏全名补验见 `task_fe9d1c4e`、`task_0bed3f56`。[离屏入口](../crates/me-editor/src/headless_animator_blend_tree_1d.rs) · [台账](testing-batches.md) |
| 05 单层子状态机（第 3 轮） | 2D Animator 单层图、入口／退出与作者导航；`--verify-animator-sub-state-machine-2d` 和图面板探针。 | Editor／Player **部分**。`739c342` 合入，`0c1c05a` 冻结共享候选，完整矩阵 `task_483c35d1` 缺基线回执。[运行实现](../crates/me-anim/src/controller/sub_state_machine_2d.rs) · [冻结回执](test-records/task_5023da39.md) |
| 05 Sprite 双骨 IK（第 3 轮） | 共享双骨求解、目标绑定、约束／镜像、Inspector 和 Scene 手柄；旧归档与 Play 运行入口。 | Editor／Player **部分**。K1～K5 和旧档见 `task_71518dec`；后续镜像修复 `7f7288b`，共享 Release 回放 18/18 和 200 px 断言见 `task_5023da39`。原生 Alt+Tab、物理鼠标连续旋弧和独立作者复审 `task_db449359` 缺签收。[运行回执](test-records/task_71518dec.md) · [修复候选](test-records/task_5023da39.md) |

## 物理与导航

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 07 2D 刚体与碰撞 | Rapier2D 固定步、刚体、形状、传感器、层过滤、材质、单向平台、区域力；固定／铰链及距离／弹簧关节；多边形和静态复合碰撞形状。Physics 2D 的 Inspector 和 Scene 手柄，Play 与脚本查询。 | Editor／Player **部分**。固定／铰链 `task_94564d50`，多边形固定 Release `task_5c14ac13`，复合碰撞静态并集 `task_18adf617`；其余能力沿专项记录，缺本基线统一矩阵。[物理作者入口](../crates/me-editor/src/physics_2d) · [台账](testing-batches.md) |
| 07 RigidBody2D 显示插值 | 固定步之间插值显示位姿；物理权威位姿保持固定步，旧档默认 None。RigidBody2D Inspector、Game／Player 和 `--verify-rigidbody-2d-interpolation`；Scene Play 复合碰撞体线框回退另有探针。 | Editor／Player／Windows Cook **签收**指定候选。`6ea6754` 合入，`406a21d` 的 RI-06 12 对原帧、RI-08 671 字段零差异；共 26 会话、124 帧、98 步、68 事件完成双端对账。复合线框与跟随相机回归通过。见 `task_5aa36f53`、`task_cd13a4e5`。[Inspector](../crates/me-editor/src/physics_2d/interpolation.rs) · [台账](testing-batches.md) |
| 07 开放边缘与表面效应器（第 3 轮） | Edge Collider 开放折点、插删、非法恢复和 Play 只读；Surface Effector2D 的固定步传送带接触、Inspector、Scene 与双端探针。 | Editor／Player **部分**。开放边缘物理 `task_4e74c75e`、EC-07／08 修复后 `3bc2289` 离屏通过，视觉待 `task_ac4fd380`。表面效应器 `795c158` 合入，`e3eab38` 冻结，缺完整跨端与作者签收。[开放边缘回执](test-records/task_75a7cf26.md) · [表面效应器入口](../crates/me-editor/src/physics_2d/surface_effector.rs) · [冻结回执](test-records/task_c6433227.md) |
| 07 2D 脚本扫掠（第 3 轮） | 共享 Ray／Circle／旋转 Box／Capsule 查询；胶囊支持固定步、F0、层过滤和传感器，双端 `--verify-physics-2d-capsule-cast` 可达。 | Editor／Player／Windows Cook **部分**。Box 定向 `task_2736f17b`；胶囊 `2658920` 实现和候选，`task_71deac4f` 两端各 32/32、324 样本逐项匹配；射线、圆形与旋转盒独立回归 `task_cf051cc7` 待回填。[胶囊实现](../crates/me-physics/src/capsule_cast2d.rs) · [源／Cook 回执](test-records/task_71deac4f.md) |
| 07 3D 固定步、事件与关节 | Rapier3D、碰撞／传感器事件、层过滤、句柄清理、固定及铰链关节，Inspector、Scene 锚点与双端固定步入口。 | Editor／Player **部分**。P3D-01～12 四轨和抓帧校准见 `task_c63bbb57`；3D 关节 `task_38dad766` 记录双端及生产回放复验。原生拾取／混合 DPI 覆盖查各专项。[物理宿主](../crates/me-physics/src) · [台账](testing-batches.md) |
| 07 静态导航（场景关联 12，第 3 轮） | 静态几何采集、烘焙、路径与单代理、导航资产 Cook、Scene 覆盖层。Window > AI > Navigation、NavMesh Surface／Agent 与脚本接口。 | Editor／Player／Windows Cook **部分**。实现及入口 `2b34213`、`44f3bf0`、`17d000b`，`a3f0043` 补七帧取证。N4-B2 在定向工位实测 15.960769 m，按现行规格容差通过，F300／301 零速锁存。整套共享 Release 源／Cook、双分辨率像素与弧长显示仍待 `task_58e54ca2`、`task_917f016d`。[作者面板](../crates/me-editor/src/nav_panel.rs) · [定向回执](test-records/task_c295a5ff.md) |

## 渲染、诊断与粒子

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 05 3D 渲染与 LOD | PBR、阴影、Bloom、3D GPU 蒙皮、静态网格分级与 Draw 溯源。可从 Project 拖入材质和贴图，预览并保存独立材质，查看 glTF 材质槽。支持 Scene／Game、Lighting、LODGroup Inspector、默认及 Headless Player。 | Editor／Player **部分**。PBR／URP 样例见 v2 批次 5；LODGroup `task_2fbc22e6` 与 `task_01d80a6e` 有固定候选溯源和作者补验。锥形聚光灯通过 118 项检查，4 组双端离屏画面逐像素一致。[场景入口](../crates/me-editor/src/scene_ops.rs) · [聚光规格](designs/spot-light-3d.md) · [LOD 回执](test-records/task_2fbc22e6.md) · [台账](testing-batches.md) |
| 11 Frame Debugger 与渲染图 | 冻结帧、事件步进／截断预览、Pass 与编译图双向定位、资源生命周期与复用槽、CPU／GPU 可用性。Window > Analysis > Frame Debugger（Ctrl+8）、Editor `--verify-frame-debugger`、Player `--frame-debug-capture`。 | Editor／Player **部分**。固定 Release 捕获、混合 GameView 及渲染图回执 `task_3e650705`、`task_292a2bff`、`task_f5a82fa6`；原生交互覆盖按专项，纯 2D 图标记与禁用 GPU 计时有离屏证据。[菜单](../crates/me-editor/src/menus.rs) · [Player 参数](../crates/me-player/src/args.rs) · [台账](testing-batches.md) |
| 11 Profiler | 实时 CPU／GPU 帧时间、Pass 明细、GPU timestamp 能力检测和禁用回退。Editor Profiler 面板。 | Editor **部分**。`task_35205c5e` 固定 Release 采样及捕获回归，`task_87127957` 帧时间线走查；MIYU 原生性能恢复仍单独待验。[面板](../crates/me-editor/src/profiler_panel.rs) · [台账](testing-batches.md) |
| 09 2D CPU 粒子 | 发射、固定步、排序、噪声、序列帧、2D 受光／遮挡、碰撞与子发射；Inspector、Scene 独立预览、Editor Play 和 Player。 | Editor／Player／Windows Cook **部分**。序列帧 A～C **签收**，`task_ae14e91c` 98 项及 74 对零像素差；噪声 `5651798` 的 PN-01～05 与 Cook 通过；碰撞 `task_4c0ace14`，子发射 `task_d35f1849`、`task_fdf0134d` 有定向回执。[运行内核](../crates/me-vfx/src) · [噪声回执](test-records/task_eeebe6b2.md) · [台账](testing-batches.md) |
| 09 3D CPU 粒子与 2D GPU Compute | 3D CPU 世界空间发射、GPU 深度广告牌绘制、Scene 播控和 Cook 纹理闭包。Particle Inspector 和 Player 固定步报告。2D GPU Compute 支持有序间接绘制。 | Editor／Player。3D CPU **签收**固定 Release P3D-01～06 和作者视觉范围，见 `task_7f6f6a1a` 与 `task_7d98b273`。2D GPU 后端模拟、回退和十万粒子容量测试通过。尚未验证完整产品接入和帧耗。[3D GPU 绘制](../crates/me-render/src/particle_3d_frame/gpu.rs) · [3D CPU 回执](test-records/task_7f6f6a1a.md) · [2D GPU 规格](designs/particles-2d-gpu.md) |

## 音频、Hub、导入与发布

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 12 音频源、流式与空间衰减 | WAV／OGG 导入及有界流，AudioSource、活动 Listener、衰减曲线、Scene 声场导引、换场清理。Project Importer、组件 Inspector，可用 `--verify-spatial-audio` 和 WAV 报告。 | Windows Editor／Player／Cook **部分**。流式 `task_2593f37f` 双端和包验；第三轮空间音频 `98757a0`／`9c71bae` 的 SP、SAAU、Cook 和视觉专项 **签收**，见 `task_084039e8`、`task_61c5d63f`。真实设备组合按音频原生项登记。[音频实现](../crates/me-audio/src) · [台账](testing-batches.md) |
| 12 Mixer 分组与快照（第 3 轮） | 分组路由、推子、Mute／Solo、快照切换，Window > Audio > Audio Mixer，离屏 `--verify-audio-mixer` 和独立 WAV。 | Windows Editor／Player／Cook **部分**。`a00cbf1` 的 AMX-01～11、MX-01～08 和 Windows 包通过，MX-07 每端 9,600 帧零差。AMX-DESK-01 声卡、USB、蓝牙、停靠和 DPI 未执行。[Mixer 面板](../crates/me-editor/src/audio_mixer_panel.rs) · [台账](testing-batches.md) |
| 12 Mixer 单级混响、低通（第 3 轮） | 混响在分组汇流后、推子前插入，Mixer Inspector 作者事务、WAV 采样、Cook 和换场复位可达。低通有规格和独立 48 kHz PCM 参考。 | 混响 **部分**。运行 `0007e4b`、作者 `bc492c6`、Editor 换场修复 `82b9325` 已合入。修复后两策略各 4,800 帧双声道正零，待共享 Release 与视觉签收 `task_469438fb`／`task_0d5ceadf`。低通 **规格**，`8530e33`／`654e32e`，基线未找到生产 DSP／作者入口。[混响实现](../crates/me-audio/src/mixer_reverb.rs) · [返工回执](test-records/task_79ae0166.md) · [低通规格](designs/audio-mixer-group-low-pass-round3.md) |
| 10 原生 Hub | 工程建档、最近列表、版本绑定、模板、新建／启动和 Ready 诊断；缓存检查、隔离清理、可恢复重建和工程锁；离线引擎包登记。入口 `me-hub`、`me-cli new`、`--verify-hub-cache-ui`、`--verify-hub-offline-ui`。 | Windows Hub／Editor／Player／CLI **部分**。模板 `task_415f1c9f`，四程序缓存正式复验 `task_5e17ed21`，离线安装固定 Release `task_43064184`。覆盖以各候选和目录、锁及 Ready 矩阵为准。[Hub 入口](../crates/me-hub/src/main.rs) · [台账](testing-batches.md) |
| 10 工程置顶（第 3 轮） | 项目置顶／撤销置顶、仅看置顶、持久化恢复、筛选，Hub UI 与 `--verify-hub-pinning-ui`。 | Windows Hub **部分**。`5785a9f` 合入，`0c1c05a` 四件套已冻结；置顶与真实启动 `task_9457622a`，窄窗命中和键盘焦点 `task_fc98bc5b` 待回填。[入口](../crates/me-hub/src/main.rs) · [冻结回执](test-records/task_5023da39.md) |
| 12 资产导入与 Cook | Project Import／资产 Inspector，侧车身份、纹理／字体／音频／脚本资源和 glTF Scene 插件，CLI Cook 与 `build` 收集场景及资源依赖。 | Windows Editor／CLI **部分**。批次 2 的资产链、glTF 样例和 v2 批次 5 的 PBR 样例，加上字体、音频及 Prefab 生产闭包回执；导入格式全集、复杂 glTF 扩展及其他宿主缺总矩阵。[glTF 插件](../plugins/me-plugin-gltf-scene/src/lib.rs) · [Cook](../crates/me-cli/src/cook.rs) · [台账](testing-batches.md) |
| 12 Windows 发布 | Editor Build Settings、`me-cli build <project> --target windows --out <dir>`，项目依赖冻结、清单与 Player `--package`。 | Windows x64 **签收**已列用例。无源目录 Prefab 独立包 `task_78bfcbd2`，动画事件 `af5fca8` 正式预检与 F0、叠加场景 `b13f91f` 包内 27 步。平台结果按各包载荷范围使用。[CLI](../crates/me-cli/src/main.rs) · [台账](testing-batches.md) |
| 12 WebGPU 发布 | `me-cli build <project> --target web-wasm --out <dir>` 生产 WASM、浏览器宿主、清单与 VFS 启动。 | Edge WebGPU **签收**列出场景。字体首帧 `task_8c24640e`，动画事件 `af5fca8` 10/10，RT `f6cff84` 两分辨率 8 状态和 32 像素断言通过；其他浏览器或浏览器端完整模块组合缺证据。[发布入口](../crates/me-cli/src/web_build.rs) · [RT 回执](test-records/task_e42e9571.md) · [台账](testing-batches.md) |
| 12 Android 与其他平台 | `me-cli build <project> --target android-apk --out <dir>`，NativeActivity、双 ABI、签名／对齐、前后台恢复。当前生产 CLI 枚举 Windows、WebGPU、Android；其他目标缺生产发布入口。 | Android **部分**。API 36 x86_64 AVD 验证四后端首帧与动画事件、RT 恢复；arm64 验证 APK 包体，缺设备运行。Linux／macOS／iOS 缺发布与运行验收。[APK 入口](../crates/me-cli/src/android_build.rs) · [Android 宿主](../crates/me-android-player/src/lib.rs) · [三端回执](test-records/task_e07fc2c2.md) |
