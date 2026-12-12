# MEgine 已实现能力

## 交付结果

截至 2026-12-13，下表汇总各专项在对应候选上的实测结果，未做整版联合验收。查看[验证范围与原始记录](testing-batches.md)。

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 音频片段与视图方向 | 片段选择器从共享索引筛选和翻页，旧行失效、重复 GUID 拒绑，Project 可先找到未导入 WAV。Scene 六面视角支持正反轴与极点漫游。 | Project 音频文件可检查不代表已导入。 |
| UI 文字布局缓存 | 编辑器和 Canvas 各限 4096 项，最近使用的布局优先保留。混合压力下每页文字处理 P95 从 11.35 降至 4.33 ms，整窗滚动三个截图完全一致。 | 单次 Windows Debug 对照。整窗 CPU 中位数 29.81→29.97 ms，P95 34.26→43.47 ms，未观察到整窗加速。 |
| Inspector 焦点和播放暂停 | LOD 编辑在切换字段时提交，非法输入回退且保留提示。三类 3D 灯各自的菜单定位到对应组件。脚本错误暂停同步输入、粒子和音频宿主。 | 已测音频宿主通知和单步配对，未实听物理设备。 |
| Lighting 与 Quality 预览 | 预览参数按项目保存，可单独撤销和重做。自定义停靠、Project 偏好和预览文件均限制读取大小、检查目录并替换保存。 | 配置存于 Library/EditorLayouts，不写进玩家场景。 |
| InputField 编辑反馈 | 光标和选区可分别着色，闪烁间隔可输入和拖动，0 表示常亮。旧版场景迁移、复制与撤销已测。 | 仅聚焦编辑时绘制。 |
| 3D 操作手柄 | 中心手柄可平移与等比缩放，白色外环可沿视线旋转，支持 Ctrl 吸附和撤销。 | 外环旋转限视线轴。 |
| Scene 取景、导航与撤销 | F 取景结合视窗比例、父级世界变换、旋转与内容范围。2D 平移跟随缩放，漫游滚轮与缩放分开。撤销到保存点时再核对场景内容和磁盘版本。 | 文件变化、非历史编辑或脚本 ID 已变时保留修改标记。保存点存于当前编辑会话。 |
| Inspector 资产锁定 | 锁定模型、材质、场景、纹理和字体的只读预览。编辑器内重命名可跟踪；同名文件替换会中止预览。未应用的导入草稿不会被锁定隐藏。 | 不能锁定任意专属编辑器。场景仅在支持的预览格式下有图。 |
| Dynamic Occlusion 与 Overdraw | Lit 主颜色通道可跳过被前方不透明内置立方体完全覆盖的网格。GPU 对照中绘制从 3 次降到 2 次，整帧像素相同且阴影保留。Overdraw 图例显示叠画级别，不抢鼠标。 | 只在满足保守判定时跳过。部分遮挡、阴影通道、调试捕获仍绘制，未做全场景加速评估。 |
| Project 原生预览缓存与字体 | 较大 PNG、JPEG、WebP、TGA 按内容、格式、尺寸与版本复用缩略图，256 个槽共约 25 MiB。Sun Temple 的 144 张 JPEG 重开全部命中、零重新解码，冷读和重开末页像素相同。TTF、OTF、TTC、OTC 按文件与选定字面画字形。 | 仅后台原生整图，仍读取源文件校验。容量有限，覆盖后再解码；`MENGINE_PROJECT_THUMB_DISK_CACHE=0` 可关闭。字体预览仅采样轮廓。 |
| Project 分栏和单栏 | 单栏也能用网格、列表、滑条与 Ctrl 加滚轮。分栏拖动松手后保存，双击复位。窄坞不改偏好，文件占用时保留原值。 | 保存在项目的 `Library/EditorLayouts`。Windows 测了文件占用与硬链接。 |
| 相机和光源编辑 | 相机投影、背景、裁剪、像素设置和方向光、点光参数可撤销。拖动合并一次历史，锁定与 Prefab 覆盖独立。屏幕相机切换后旧取色器不会改到新目标。 | 禁用的像素配置只在当前编辑会话保留。 |
| 文字自动字号 | Text 可选 1–512 范围内的最小和最大字号，按完整排版测量，支持富文本、内联精灵、换行和链接命中。重复测量复用结果，Prefab 可单独覆写。 | 旧 v83 文本默认关闭，保存为 v84，RON 与二进制往返通过。输入框正文保留编辑专用的排版。到达下限仍放不下时沿用原溢出策略。 |
| Inspector 标记与 Console | Active、Tag、Layer、Static 支持历史，联动缩放保留各轴比例与符号。双击脚本诊断核对所属对象与槽位，来源已消失时不落到无关消息。 | 已测普通和锁定对象、物理 Layer、共享脚本及条目淘汰。未验证外部脚本编辑器。 |
| 音频 Inspector | 保留未保存设置，异常替换不覆盖有效预听。分列源文件、导入版和草稿，显示 44.1 kHz 等非整数采样率，滑杆和数字框的音高范围统一为 0.05–4。 | 已测边界和撤销，场景按单精度存储音高。未做音频设备切换验收。 |
| Game 与 Add Component | 暂停时 Esc 释放键盘，停止后恢复原来最大化的面板。统计面板阻挡透传，已有拖动可结束。添加组件的中文输入、键盘、点击共用筛选结果，允许添加 Spot Light。 | 已测过期目标拒绝、撤销及播放期只读。输入法和触控通过编辑器事件回放验证。 |
| Project 导航和 Scene 放置 | Alt+左/右回退或前进，Alt+上返回上级，长路径保留末段和可点省略项。Scene 为右键操作固定命中目标，隐藏、锁定、换目标和失焦时取消无效拖动。3D 模型和预制体按释放位置放置，保留子层级。 | 已验证两种 Project 布局、路径失效与草稿保护。放置使用场景命中、地面或视平面回退，按根节点枢轴放置。未做系统桌面外部拖放验收。 |
| Build Settings 与 Player | 保存场景列表保留外围注释和未知字段，遇到外部改写或无法保留的列表内扩展会拒绝保存。可加入和重绑 RON 及二进制场景。后台捕获启用场景、元数据及清单，发布前复查，Windows 包实测启动出图。 | 其他依赖资产仍由原项目读取。三种目标已验证场景归档逻辑。Android 包校验含 ARM64 条目、签名块结构、流式解压、散列及 CRC，不代替平台签名验证和真机运行。 |
| Project 滚动与 Inspector | 根据滚动方向预读相邻行，优先当前视野。Project 和 Inspector 共用缩略图缓存，浮窗分开裁剪。普通源码有限行预览。 | 在 1600×900、RTX 3050、Windows Debug 离屏完整编辑器中滚动 1,200 张不同的 160×96 PNG，可见图片全部就绪的帧由 73/221 增至 216/221。CPU 至提交 P95 由 32.68 到 32.97 ms。首次全部就绪 465 和 535 ms，包括场景初始化。未测窗口呈现帧率。 |
| 打开场景 | Ctrl+O 按工程筛选，记录最近场景并在切换和退出播放前复核目标，取消与失败保留当前场景及历史。 | 最近记录最多 12 项。外部目录和已经删除的目标不可打开。 |
| Windows 启动 | 在仓库根目录双击 `start-fast.bat` 复用已有 `target/debug/me-editor.exe`。源码改变后用 `start-dev.bat` 增量构建再打开，编译失败会中止。两者可透传编辑器参数。 | 本机无改动时单次离屏截图并退出分别用时 2.50 s 和 4.00 s，其中后者 Cargo 0.82 s。`start-dev.bat` 关闭 Debug 符号，默认 3 个任务。两脚本只负责编辑器，其他构建目标需另备。 |
| Project 场景、Prefab 与另存为 | 在后台解读 RON 中的 Sprite、Canvas 和图片依赖，生成静态缩略图。Ctrl+Shift+S 将场景写到项目已有目录，保留 RON 或二进制格式并生成配对元数据。 | 预览不运行脚本，限制 512 KiB、384 个节点和 24 层，超限或无法解释的内容保留图标。另存为拒绝覆盖已有文件。 |
| Project 索引与收藏 | 取消两万项上限。手动刷新在后台完成，取消、失败或失效时保留旧列表。收藏文件夹或完整搜索条件，重启后恢复。左树只为可见目录创建行。 | Windows Debug 的 20,005 个空文件单次刷新派发 0.059 ms，含后台索引与发布共 90.64 ms，发布 5.06 ms。首次同步扫描 85.46 ms。此项仅测索引，不含纹理导入。 |
| 内置助手 | Ask 与 Plan 保持只读，Edit 与 Agent 在修改场景前显示确认。运行中保留输入草稿，可停止操作，长会话分页。 | 使用本地内置规划器，未验证外部模型推理。已执行的场景修改保留在撤销历史。 |
| glTF 材质和 Animator | 静态与蒙皮模型导入单材质参数和 UV0 基础贴图，GPU 纹理槽重排后能重新绑定，保留手动覆盖。撤销、更换和重做动作时核对实体、控制器和状态名。 | 支持内嵌和模型目录下的 PNG/JPEG。合并多材质时显示中性材质与警告。超限、非 UV0 贴图回退到材质颜色。 |
| WGSL 和粒子预览 | Inspector 显式编译 UV 片元，活动预览编译失败保留上一次图像。RTX 3050 上单发射器实测 9 次计算调度，Scene 和 Game 共用间接绘制结果。 | 限 16 KiB、受限表达式的 `fs_custom`，不接入场景 PBR。粒子由 CPU 保持模拟状态，GPU 预览须主动开启，遇到相机堆叠等不支持条件回退。 |
| 文字 Inspector 与点击区域 | Text 支持整段加粗、斜体、字符间距和撤销。Image 与 Text 可分别设置四边点击边距，命中仍受 Alpha、遮罩与裁剪约束。旧版 v82 读入边距为零。 | 已测 Windows 场景和 Prefab 差异、绑定内容与锁定对象保护。非字面文本不直接改写。 |
| Project 多选和输入动作 | Ctrl 可加减项，Shift 按显示顺序连续选，Ctrl+A 全选，Ctrl+Alt+C 复制去重路径。已取消选择的资源不接受删除。输入动作保护覆盖关闭页签、切换工程、退出和外部冲突。 | 批量重命名、删除与复制资产未开放。输入动作冲突须重新载入或显式放弃。 |
| Canvas 富文本 | 粗体、斜体和字距参与字形测量、渲染和链接命中，包含内联图标、省略号和嵌套样式。 | 字距为 0–128 逻辑像素。已测静态字面和两种尺寸的链接回放。 |
| 播放错误、材质应用与浮窗 | 脚本异常和 Console Error Pause 统一释放游戏输入并冻结粒子。Project 的 `.mmat.ron` 可从 Inspector 或拖放应用到目标网格并撤销。浮窗整组归位，关闭窗口会检查非活动页签里的 Mixer。 | 材质限支持的 PBR、Toon、Unlit 常量，遇到无法还原的贴图绑定或着色器拒绝写入。浮窗验证为控件及停靠树回放。 |
| Prefab、虚拟相机与静态模型 | 网格、渲染器和材质能分栏应用或还原。主输出相机不会被误改成虚拟镜头，旧混合角色可恢复。静态网格以项目来源和 GUID 恢复，读回 v81 和两种 v80 场景。 | 测过 Windows 编辑器、场景格式和 glTF 插件。多图元按整模型恢复，旧文件无来源时不能猜测 GPU 槽位，项目外临时预览不保证重开。 |
| Scene 取景、Game 统计与 Overdraw | 覆盖透视、正交、Pixel Perfect、RenderTexture 与相机栈。Game 分列实际网格提交、2D 和 Canvas 绘制、上传的局部灯与音频。片元重叠按 1、2、3、4 次以上分色。 | Overdraw 测的是 3D 网格片元，不含 UI 和粒子。Windows Vulkan 离屏 `--profiler-frames 40` 有四段 CPU 计时，无交换链获取和呈现。 |
| 外部工程、音频与场景菜单 | 预览 Cocos 工程时保留原生场景，会话切换遵守未保存更改提示。音频导入预览后台处理，快速重选舍弃过期结果。场景右键多级菜单能翻向并在落点创建可撤销的 Tilemap。 | Windows 原生适配器回放及窄屏控件测试。外部工程限只读预览，未验证所有格式和音频设备。 |
| Inspector 精灵与颜色 | 精灵选择器支持项目与场景筛选、中文组合输入、四档网格和键盘导航，按可见项分配预览。取色窗口提供 RGB 0–255、0–1、HSV、十六进制与自定义色板。 | 已验场景切片、错误数字保护、撤销、带透明度的色板重载和批量删除。吸管只在编辑器窗口内采样。 |
| Input Field 与画布 | 2D 网格与坐标轴排在画布下层，保留上层选框和拖动手柄。新建输入框使用不透明底色、18 像素文字、独立占位和正文对象。Inspector 显示绑定后的实际换行设置。 | Windows Debug 对照读取 1600×900 截图，输入框内 67 处坐标轴干扰全部消除，框外轴线保留。现有场景的文字样式不自动改写。 |
| 变换手柄与组件操作 | 局部和世界坐标下可绕偏心中心旋转、按轴缩放和吸附。相机移除会联动 2D 堆栈并可整步撤销，材质和渲染器分别复制、粘贴。 | 已测镜像、非均匀父级与撤销。无法用平移、旋转和缩放表示的剪切会被拒绝。 |
| 方向光投影与环境清屏色 | Lighting 和 Inspector 的投影选项控制太阳阴影绘制和采样。关掉后仍渲染局部光源阴影和物体。清屏色绑定打开取色器时的场景相机。 | 已在 Windows Debug 验证切换和 GPU 深度图读回。未覆盖所有平台和阴影质量组合。 |
| 场景保存与编辑焦点 | 保存前核对打开时的文件版本，删除和外部修改会保留草稿。Project 内移动会更新编辑路径。Game 未捕获输入或 Project 空选时不会误删场景物体。 | Windows Debug 通过文本及二进制场景、离开和取消、粒子曲线及蒙皮面板焦点测试。文件核对不提供跨进程独占编辑。 |
| Scene 相机与选择 | 按世界包围盒和画幅聚焦，带旋转缩放的父级下可对齐相机并撤销，拾取跳过隐藏和未激活的网格。 | 已测非单位父变换、奇异变换拒绝、前后遮挡和上下文落点。未验证全部自定义渲染器。 |
| Project 资产预览与分栏 | 图片、切片、材质球、GLB 和音频波形按需加载。拖动目录树分隔线，支持 Esc 取消、双击重置和按工程记忆。1,200 项样本的滚动 CPU P95 为 6.47 ms，回滚热页零新增解码。 | Windows Debug／RTX 3050，1024×392 面板专项，未计文字排版与全编辑器负载。四个及以上逻辑核心最多两条解码线程，缓存上限不含单个解码器的临时分配。 |
| Project 键盘与外部文件 | 网格按真实行高翻页，方向键区分源图和切片，End 完整揭示末项。Windows 从资源管理器拖入 PNG、JPEG、WebP、WAV、OGG Vorbis 和自包含 GLB 时后台校验，独立发布新资产和元数据。 | 已验证鼠标落点解析与文件发布，尚未真人拖入测试。外部文件夹、外部依赖模型与 `.meta` 不随拖放导入。 |
| Project 文件及文件夹移动 | F2 改名保留复合扩展名，拖入目录时同步移动 `.meta`，目标冲突时禁止覆盖。回滚遇到新文件时保留恢复凭据。 | Windows Debug 验证真实鼠标路由与发布中断。旧启动路径及编辑中的资产会阻止移动，纯文本内的任意路径引用不会自动改写。 |
| Hierarchy 父子与激活 | 新建空父物体保留子节点世界姿势、UI 锚点和同级位置。创建、激活与反复撤销后能恢复层级。 | 已测多级祖先、非均匀缩放和失败回滚。禁止破坏 Tilemap 及预制体受保护结构。 |
| 粒子与拖尾 | 锁定的发射器拥有场景预览与碰撞编辑。2D 拖尾覆盖可随预制体刷新与场景加载恢复，曲线与序列帧面板接收焦点遍历。 | 已测 200 像素面板、拖放、禁用及 Play 保护。未实测所有触控设备。 |
| 撤销历史 | 按新到旧分页，打开时定位当前事务，支持翻页键及点选目标连续撤销或重做。防止过期列表误跳转。 | Windows Debug 覆盖历史变动、Play、当前行和独立 World 变换传播。没有跨会话历史。 |
| 混合器与材质文件编辑 | Mixer 核对外部修改，重命名、路由与重载绑定源对象。材质快照保留数值精度和可解析的贴图来源，应用可撤销，预览遵循透明和裁切设置。 | Windows Debug 通过混合器 22 项回放和材质往返。未映射的纹理层不隐式保存，未实测物理音频设备。 |
| Project 点击与浮窗遮挡 | 刷新、改名和过滤后校验列表的实际版本。切片菜单固定目标，覆盖窗口下的预览按实际可见区域绘制。 | Windows Debug 通过鼠标事件、草稿确认和 GPU 像素读回。尚未实测跨显示器拖动。 |
| 资产复制与导出 | 复合扩展名、精灵切片和导入设置跟随副本，副本分配新 GUID。场景、模板、动画导出避免占用孤立 `.meta` 和覆盖已有文件。 | Windows Debug 覆盖冲突、发布回滚、源文件保留及挂载目录限制。进程意外终止时两个文件的发布并非跨文件原子事务。 |
| Project 大目录 | 按可见行生成列表和网格。12,000 文件和 10,000 切片测试覆盖跳转到第 9,994 张、末行命中、折叠和分栏换宽。 | Windows Debug 通过可见行数与位置断言。未给大型自定义导入器或任意文件系统的耗时作保证。 |
| Lighting 面板 | 方向光、点光与聚光可独立选择。2D 编辑支持高强度值，Scene 与 Game 分开报告当前帧光照统计。 | GPU 离屏确认预览不改变 Game 像素。未绘制的视图显示数据不可用。 |
| Navigation 烘焙与恢复 | 编辑时内容变化会发布独立版本，绑定、清除和移除组件可撤销。Play 对损坏文件显式修复时保留 GUID。 | Windows Debug 窄窗交互及四类故障回放通过。撤销只切换绑定，旧网格文件保留。 |
| Build Player 与构建列表 | Windows 构建按钮调用本机 CLI，在新目录生成独立包。验证了两份启用场景的顺序、停用场景排除、包内程序启动与 480×270 画面。缺失项目可重新打开，长清单可翻页。 | Windows x64 Debug 需要匹配的 CLI 与 Player。Web 与 Android 只验证命令和产物检查，未执行跨平台打包。 |
| Input Actions 文件保护 | 保存前核对原始字节。外部改写、删除或损坏时保留草稿，允许明确重载。 | 覆盖了同长度改写和实际编辑入口。检查与写入之间没有跨进程排他锁。 |
| Profiler 计时 | CPU 显示主线程重绘的六段实际计时，GPU 按目标保留历史与在途帧。切换、冻结、跨提交读回与禁用路径已验证。 | RTX 3050／Vulkan，Windows Debug。没有逐系统 CPU 调用树和 GC 数据。 |
| Timeline 与 Animator 场景保存 | 实体 Timeline 的位移、旋转和缩放关键帧及 Animator 状态、参数和转场随 RON、MSCENE81 往返。预览不写入作者姿势，自动录制与变换共用一次撤销。独立导出避开同名文件。 | 两种 MSCENE80 布局均通过回读。旧对象动画嵌入场景，导出创建副本。活动的 2D 动画文档仍优先，未覆盖所有平台播放器和任意多轨绑定。 |
| 3D 物理材质 | Collider 3D 绑定共享 .physmat.ron，加载和 Play 解析材质，撤销移除恢复绑定，缺失时回退到内联参数。 | Windows Debug 已核对 Rapier 实际接触参数。摩擦使用动态摩擦系数，不区分独立静摩擦。 |
| Project 分栏与预览 | 支持目录和内容拖动分栏、取消与恢复宽度。图像和精灵切片按可见范围解码，波形、模型和材质可显示内容缩略图。 | Windows Debug 离屏读回及输入测试通过。1,200 张 160×96 同内容 PNG，1024×392 面板首屏 36 张，连续滚动 240 帧的 CPU P95 为 9.88 ms。此值只覆盖 Project 生成到提交，不含整窗其余视图。 |
| Hierarchy 与 Tilemap 碰撞体 | 按子树复制、粘贴和撤销，保留组件和内部关联。剪切前校验能否恢复。Tilemap Collider 2D 可在 Inspector 添加、编辑和移除。 | Windows Debug 通过剪切失败、撤销重做、外部关节引用、受锁预制体、Play 保存隔离和碰撞体覆写测试。 |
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
| 06 Canvas Inspector | 手动布局的 Rect Transform 并排编辑位置／尺寸或边距，可展开锚点。Image 显示源图预览，Text 分组编辑字体、对齐和溢出，InputField 显示文本对象名。Image 和 Sprite Renderer 可搜索项目或场景引用的精灵与切片。常用 UI 颜色支持 HSV、RGBA、十六进制和预设色。 | Windows Editor **部分**。在 200／368／424 像素面板回放布局和交互，验证切片绑定、清空与撤销、颜色拖动合并和非法输入。离屏截图用 `--capture-editor`，选中 Image 后可加 `--inspector-picker image` 或 `color`。屏幕取色、跨 DPI 原生操作待验，未覆盖完整 TMP 排版和 UI 材质编辑。[交互用例](../crates/me-editor/src/inspector_shared_controls_tests.rs) |
| 06 自动布局与滚动 | 水平／垂直／网格布局、Layout Element、Content Size Fitter、Aspect Ratio Fitter、ScrollRect、Scrollbar、CanvasGroup。组件 Inspector 配置，Game 可验证滚动和输入门控。 | Editor／Player **部分**。自动布局、内容自适应和 CanvasGroup 有双端记录；Aspect Ratio Fitter 固定 Release 见 `task_52e180ed`；Scrollbar 归档和 Prefab 绑定见 `task_889f21fb`、`task_ae36781a`，独立整单签收缺回执。[组件菜单](../crates/me-editor/src/canvas_menus.rs) · [台账](testing-batches.md) |
| 06 标准控件与焦点 | Button、Toggle、Slider、Dropdown、InputField，指针捕获、焦点导览、键盘／手柄确认与 CanvasGroup 门控。通过 Inspector 与 Game，离屏入口 `--verify-canvas-standard-controls`、`--verify-canvas-focus`。 | Editor／Player **部分**。台账批次 9、11、13 记录双端矩阵，原生 IME、DPI 与失焦按对应任务记录。[入口](../crates/me-editor/src/headless_canvas.rs) · [台账](testing-batches.md) |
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
| 12 场景、序列化和编辑循环 | 项目场景列表、RON／二进制、历史档解码及稳定引用；Hierarchy／Inspector、场景打开与保存、Play／Stop 快照、撤销／重做；Player 可从工程或发布包加载。 | Editor／Player **部分**。台账 M1.5、批次 3、各组件往返及包内用例分开验证；未找到所有当前组件的单次快照／撤销总签收。MSCENE65 编译阻断修复在 `e3eab38`。[场景操作](../crates/me-editor/src/scene_ops.rs) · [场景列表](../crates/me-project/src/scene_list.rs) · [台账](testing-batches.md) |
| 12 叠加场景（第 3 轮） | 构建场景列表、运行时叠加装卸和活动场景、Play／Stop 恢复、纹理驻留与发布依赖。脚本宿主及 `verify-additive-scene.py`。 | Editor／Player／Windows 独立包 **签收**。`b13f91f` 双端 A1～A5 每端 27 步、包内 27 步通过，原包 42 项指纹一致。见 `task_d451ba5c`。[场景切换入口](../crates/me-editor/src/play_scene_switch.rs) · [台账](testing-batches.md) |
| 12 Prefab | 实例来源、覆盖／局部还原、源 Apply、单层变体、单层嵌套及 Cook 依赖。Project Prefab 资产和实例 Inspector 有入口。 | Editor／Player／Windows 包 **部分**。实例与 Apply 见 `task_78bfcbd2`、`task_5806975d`；变体六实例双端及 Android GLES 首帧另见 `task_1437de99`。单层嵌套第三轮 **签收**专项，PN-01～04／07 与 PN-07 视觉用 `14c7e3c`，PN-05／06 沿用 `e769d1a`。[实例入口](../crates/me-editor/src/inspector_prefab.rs) · [嵌套复验](test-records/task_703948ab.md) · [视觉验收](test-records/task_5b993460.md) · [台账](testing-batches.md) |
| 12 原生编辑器浏览与检索 | [Project](../crates/me-editor/src/project_panel.rs) 目录树与资源网格间拖动分栏，双击复位，Esc 取消，松开后保存宽度。搜索和收藏复用最近一次匹配结果。按可见范围预览图片、内嵌几何的 glTF／GLB、材质参数球及 WAV／Ogg 波形。展开精灵时按切片区域复用源图缩略图。Hierarchy 支持组件组合筛选，Console 从当前可见详情复制。 | Windows Editor **待运行验证**。预览不求值外部模型资源、动画、蒙皮或材质贴图，越界、缩放后没有完整像素的切片以及超限和不支持的文件沿用类型图标。未实测滚动帧耗时。见[批次台账](testing-batches.md) E01～E03、E14～E15。 |
| 12 场景和资源变更保护 | 新建、切换场景、切换原生项目或退出时可处理未保存场景。在 Project 删除时确认后成对移入 `Library/ProjectTrash`，可从 Assets 恢复最近一次删除。按 GUID／路径／切片定位当前场景的资产引用并重新检查失效引用。 | Windows Editor **待运行验证**。清理 Library 会移除回收记录，恢复不覆盖现有文件。引用查询只列当前场景中识别出的字段，零命中无法保证删除安全。见[批次台账](testing-batches.md) E04～E06。 |
| 12 拖动、源码打开与内置助手 | 场景变换拖动记录起始对象，取消时保留独立外部编辑。Project 用文本编辑器打开源码，右键可单独附加文件到 AI Chat。复制路径写系统剪贴板。原生助手标明内置规划器，按场景事务判断修改状态。 | Windows Editor **待运行验证**。源码编辑优先使用 VS Code，Windows 回退到编辑关联或记事本。外部模型没有接入原生执行链。见[批次台账](testing-batches.md) E07～E09。 |
| 12 Inspector 锁定与 Canvas 控件 | Transform 数值、拖动、重置和粘贴绑定到 Inspector 显示的实体。Rect Transform 提供 16 个锚点预设，普通点击保持原矩形，Shift 同步枢轴，Alt 对齐并重置偏移。Image 的 Set Native Size 支持 Simple／Filled、精灵切片与 Render Texture。密码框不再将初始值同步到绑定 Text，恢复或保存时清除可识别的旧同值副本。 | 原生 Editor **待运行验证**。密码字段仍保存初始值。已断开的历史副本无法由绑定识别。焦点色按显式值参与渲染，新建字段沿用原先实际显示的浅色。见[批次台账](testing-batches.md) E10～E13。 |
| 12 编辑器工作区和输入 | Scene／Game、停靠面板、Project、Inspector、Hierarchy、Gizmo；Input Actions 支持键鼠映射、运行态重绑和焦点归属，入口为 Window > General > Input Actions。 | Editor／Player **部分**。输入 F01～F18 见 `task_19520129`，宽窗与重绑反馈见 `task_2d90962b`，原生性能门禁 `task_995926b9` 未签收。[输入面板](../crates/me-editor/src/input_actions_panel.rs) · [原生门禁](test-records/task_995926b9.md) · [台账](testing-batches.md) |
| 08 脚本创作与调试 | JS／TS 资产创建、脚本组件多槽、生命周期与字段绑定；QuickJS、DAP 断点、变量和 TypeScript 源码定位。Project Create、Inspector 槽及 Edit > Script Debugger。 | Windows Editor／Player 运行，Editor 调试 **部分**。脚本组件和双端生命周期见 `task_db13cd39`，断点与源码定位见 `task_fd2cf63a`；浏览器／Android 脚本能力按已验载荷列于发布，完整调试宿主矩阵缺回执。[资产创建](../crates/me-editor/src/context_menus.rs) · [调试菜单](../crates/me-editor/src/menus.rs) · [台账](testing-batches.md) |
| 08 Play 脚本热重载 | 依赖分组、候选 VM、原子换代、失败回滚、源码定位与调试连接。Editor Play 导入变更，离屏探针 `headless_script_hot_reload`。 | Editor **部分**。`task_e5d2b23a` 固定 Release 及 D12 修复复验，`task_f86a7a81` 补 HR-02，视觉见 `task_7b760de8`；Player 热换代缺入口及回执。[实现](../crates/me-editor/src/script_hot_reload.rs) · [台账](testing-batches.md) |

## 动画

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 05 Timeline、Animator 和蒙皮 | Timeline／Animation 与 Animator Controller 编辑窗口，2D Sprite／Canvas 动画、Sprite 骨骼和权重、3D GPU 蒙皮；双端运行，2D 骨架可共享与换装。 | Editor／Player **部分**。2D 蒙皮见 `task_156a2747`，3D 双实例 GPU 见 `subtask_f0cba481`。第 3 轮换装专项 **签收**，`14c7e3c` 的 SW-05 两档各 18 项及视觉 `task_4c4dcd7d`，Player 与 SW-01～04 沿用原回执。[窗口菜单](../crates/me-editor/src/menus.rs) · [GPU 蒙皮](../crates/me-render/src/skinning_3d.rs) · [台账](testing-batches.md) |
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
| 05 3D 渲染与 LOD | PBR、阴影、Bloom、3D GPU 蒙皮、静态网格分级与 Draw 溯源。Scene／Game、Lighting、LODGroup Inspector；默认及 Headless Player。 | Editor／Player **部分**。PBR／URP 样例见 v2 批次 5；LODGroup `task_2fbc22e6` 与 `task_01d80a6e` 有固定候选溯源和作者补验。锥形聚光灯通过 118 项检查，4 组双端离屏画面逐像素一致。[场景入口](../crates/me-editor/src/scene_ops.rs) · [聚光规格](designs/spot-light-3d.md) · [LOD 回执](test-records/task_2fbc22e6.md) · [台账](testing-batches.md) |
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
