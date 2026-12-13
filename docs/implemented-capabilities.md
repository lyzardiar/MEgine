# MEgine 已实现能力

## 交付结果

截至 2026-12-13，下表汇总各专项在对应候选上的实测结果，未做整版联合验收。查看[验证范围与原始记录](testing-batches.md)。

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| Build Settings 和 Android 工具链 | 编辑器可折行显示 CLI 错误码和操作提示、复制日志路径。Windows 上预检与 Cargo 共用宿主库和 NDK 路径。目标绑定按 ABI 选用 r27c 头文件。editor-build 实测 ARM64 Debug 包含 2 场景、15 项资产，签名和 16 KiB 对齐通过。 | 需预置兼容的宿主 LLVM、JDK、SDK 和离线缓存。x86_64 只测参数，未连接实机。 |
| Inspector 文本与动画草稿 | Text 和 InputField 初始值可以按字形定位、拖选、剪贴及输入中文，支持多行与一步撤销。切换搜索、轨道或播放器时提交有效事件，保留无效输入。未应用的混合树可按控制器和状态恢复或放弃。 | 密码内容不允许复制，锁定、重名和外部改动时拒绝覆盖。中文预编辑使用事件回放，尚未核对桌面输入法候选窗口。 |
| 动画文档保护与同场景剪切 | 载入 2D Clip 时被过滤的轨道与事件需显式确认才允许清理。关窗和切换工程逐份处理非当前的 Clip 和 Animator 文档。粘贴剪切树可重新连接入向动画槽。 | 清理许可限当前磁盘版本，替换前复核但不锁定其他编辑器。退出中途取消会保留未落盘文档，已落盘的保存不会回滚。仅同场景首次成功粘贴恢复原断开的动画槽。 |
| 材质、拾色器和 Image 单字段操作 | 带贴图的 `.mmat` 可显式只应用参数，保留目标 UV、原贴图和场景引用。无效拾色输入可放弃并关闭。Prefab 支持仅恢复 Image 的 Preserve Aspect，保留 Raycast Target 覆盖并可撤销 | 贴图仅在预览中读取。Apply Factors Only 不替换源图，旧应用命令继续拒绝自动跳过源图。 |
| 动画帧、带图材质与着色器预览 | 动画预览按当前源图优先调度并复用同页切片，实测七张 1024² 帧直接跳至第七帧及回拖。`.mmat` 预览解析包内底色、法线、ORM 和自发光贴图。Project 与 Inspector 可分开裁剪并共用显式编译成功的 WGSL 纹理 | 动画每页 24 帧，单张仍限 2048 边和 4 MiB。材质球采用预览灯光。WGSL 仅保存最近一次显式编译，约 400 ms 周期检查外部更改，另计文件与调度延迟。 |
| Inspector 指针稳定与波形取消 | 更正 Sprite IK 叶关节移开时 At Tip 误改弯曲方向的问题。粒子贴图、碰撞尺寸和脚本锁定说明不再挤动下一行。Project 中在途的 WAV、OGG 预览可在滚走或隐藏后中断，重新查看会恢复完整波形 | 音频在容器扫描或采样分块检查时取消，不能抢占一次系统读操作。 |
| Hub 离线发布与原生编辑器点击 | Windows 离线引擎和项目目录遇短暂占用会限时重试并复核身份，替换目录不会被误删。2D、像素 2D、3D、空白模板实包创建、导入、重启打开均通过。窄 Hierarchy 拖放标记、Scrollbar 引用定位及清空、Aspect Ratio Fitter 滚动和多边形草稿切换经过实点回放 | 仅检查本机 Windows。未验证远程共享卷的文件句柄行为。 |
| 切片删除、离场及输入动作保护 | 移除切片和停用切片模式前异步核对实时与已保存引用，提示再次确认。独立相机、粒子、颜色和遮罩草稿纳入离开场景检查。Input Actions 以原文件为基线按字段更新，回读校验，保护未知数据与外部修改。 | 不解析脚本动态引用，确认断开后需要手工改绑。离场确认不能代替 Inspector 的 Apply。不能无损更新的列表拒绝写入，首写依赖硬链接，非协作写入仍有末次检查与替换间的竞争窗口。 |
| 动画剪辑、图集样本和用户色板 | Inspector 可单独播放、拖动二维动画，反映当前草稿、帧取样、颜色和采样模式。已保存图集成员可在打包前抽样预览。用户色板检查写锁和外部变更，损坏、超限时保留原文件。 | 动画仅显示首个图像轨，单页最多 24 帧，每帧最长边 256。非图像轨显示时间标记。图集样本不等于最终打包页。色板最多 96 个色样和 128 KiB。 |
| Project 真实目录滚动和源码预览 | 有界预取按滚动方向覆盖最多两行网格，整张 RGB8 缩图使用直接采样。144 张 Sun Temple JPG 三轮中位数，首次完整浏览 1.433→0.889 s，滚动即显 444→493 格（共 512），可见区就绪 P95 78.38→37.24 ms。重开零解码，完整浏览约 0.650 s。单帧离屏采集会等待源码就绪。 | Windows RTX 3050 Debug，25 次滚轮输入后逐步等待就绪。冷滚动 CPU P95 中位数 17.92→18.24 ms，重开 14.94→14.92 ms，不能换算为持续帧率。独立缩图计时不含 JPG 解码。 |
| 九宫格中心和文字渐变 | 图片 Sliced／Tiled 可关闭中心填充，调节像素密度后边框、遮罩和透明度命中同步。文字可设置横纵渐变与富文本颜色覆盖，保留链接、装饰和透明度。支持 Undo、复制、场景归档和 Prefab 逐字段还原。 | MSCENE92 保留旧图文默认行为。文字渐变不作用于输入框专用排版及行内精灵。Render Texture 维持单矩形。默认矩形射线区域不按透明像素裁剪。 |
| TGA 精灵和图集 | 从 Project 预览延伸到拖入、导入、切片选择和图集打包。保留像素透明度与派生法线。已按纹理导入的文件切换为 Sprite 并 Apply 后进入选择器，GUID 保持不变。 | 文件签名优先，无可识别签名时仅按 .tga 尝试。Windows、Web 和 Android 核对构建输入与包内条目，Web 绑定为测试替身，未用于判定设备表现。3D 网格贴图仍受独立格式限制。 |
| TypeScript 模板、HDR 和历史场景 | 新建 TypeScript 脚本引用工程 SDK，缺文件时生成声明，保留已有文件。新增 Radiance HDR 缩略图和详情预览。二进制场景缩略图可直接读取 MSCENE 88、89、90 和 91 的节点。 | 用 VS Code 所带 tsserver 与 TypeScript 6.0.3 编译器核对，未操作 IDE 窗口。HDR 支持 -Y +X，转换为 sRGB 预览。场景预览受 512 KiB、深度和实体数限制。 |
| 动画剪辑、图集与源码预览 | Project 按动画帧轨取首、中、尾画面，无法取样时用关键帧和事件刻度。精灵图集预览取至多四个真实成员，可跟随切片、GUID 移动及文件变化。Inspector 异步读取脚本和文本，按行号滚动，只构建可见行。 | 动画数据限 128 KiB。源码按 UTF-8 显示，最多读前 128 KiB、排版 8,192 行；二进制或错误输入显示状态。图集与动画为静态摘要，无法代替运行时播放。 |
| 静态 Inspector、刚体与预取偏好 | 静态模型与材质预览复用上次有效的绘制结果，资源、相机、光照等发生变化时重绘。Preferences 可以跨项目关闭预取，保留可见页加载。3D 刚体可读运行时速度、质量和休眠状态，小幅运动继续积累。 | Windows RTX 3050 Debug，1,200 PNG 三轮对照 CPU P95 中位 19.73→17.92 ms，四处预览像素相同。Sun Temple 144 JPG 首次与重开目录就绪 1.46/0.72 s，滚动就绪格 447/512 与 504/512。动画、蒙皮和调试采集等继续重绘。 |
| 项目设置、命名层与本地聊天 | 短窗口可切换设置页。网格吸附、视场和双场景 2D 重力接入编辑与运行。自定义标签和层保存在 ProjectSettings/TagManager.ron。AI Chat 支持选择保存至 Library/EditorChat，附件按会话定位，清空和停存分别确认。 | 支持 64 个自定义标签，层号 9–31，名称最多 32 字符。聊天默认不保存，开启后本地记录已发送文本与附件名，最大 4 MiB，不存草稿。内置规划器不读取文件内容。 |
| 灯光指示、2D 阴影和拖尾 | 修复近边宽角投影漏光及同一帧重挂拖尾残留。点光和方向光的指示跟随选择与方向，Game 受 Gizmos 开关控制。离屏核对法线、高度、凹角开口、纹理枢轴和瓦片门洞。 | 聚光锥仅在 Scene 显示。拖尾 TR-01 至 TR-07 的 16 项双端对照通过，TR-08 编辑行为与旧场景读取通过，缺少规定哈希的旧程序及基准帧，历史图像比较未通过。 |
| 2D 粒子发射与独立 3D 发射器 | Loop 切换立即影响预热导航。速度限制与阻尼可拖动、取消及整步撤销。3D 发射器可以从 GameObject 创建，组件菜单防重复添加并可 Reset。 | 八组发射设置使用离屏固定步长。噪声核对本地及世界空间轨迹，初始颜色核对提交几何。Play 使用独立历史，退出后还原编辑历史。 |
| Scene 命中与三视图 | 球体空角、精灵切片和网格透明孔可选到后方对象。旋转环侧视按近侧圆弧起拖。2 by 3 布局里拖动 Scene 或缩放模型预览，Game 保持原画面。 | 使用上传的网格 UV 和纹理基础层 Alpha。缺少取样数据回退几何，未模拟自定义片元着色器和远处 mip。保留 UV 每顶点增加 8 字节，变化的 Alpha 每纹素最多增加 1 字节。 |
| Canvas Renderer 与遮罩 | Image、Raw Image 和 Text 的检查器可切换 Cull Transparent Mesh 和 Maskable。全透明顶点可省略颜色绘制。关闭 Maskable 可让本图形越过祖先遮罩，同时保留后代裁剪。支持撤销、复制和逐项预制体还原。 | MSCENE91 保存显式设置。旧场景缺省两项开启。剔除不扫描纹理像素，也不改变射线命中、视口与文字自身溢出。 |
| 矩形缩放、换父级与缩略图 | 非根 Canvas 图形支持双轴和等比联动缩放、负值镜像、动画键和预制体覆盖。缩放后的手柄、吸附、枢轴及 Project 预览共用几何，换父级和预制体重建保留可表达的世界姿态。 | 单轴归零会提示折叠，等比联动拒绝归零。遇到不可逆变换或需要剪切的重挂时保留原层级。旧场景已存的非单位平面缩放会生效。 |
| 动画时钟、画质与 Canvas 缩放 | 固定步长变化保留当前动画和混合时间。画质驱动实际材质采样器，编辑器偏好与每个场景环境分开。非根 RectTransform 使用已有的 LocalTransform X/Y 缩放，绘制、裁剪、命中和拖拽预览随枢轴与镜像变换。零缩放不绘制也不响应命中。 | 已核对 Overlay、Camera、World 三种模式的 GPU 像素。旧场景中原先未生效的非单位子节点缩放会改变显示，未改写原档。 |
| 场景样例和阴影边界 | 十个内置样例通过菜单载入，物理样例失败会保留当前文档和工具。切换 2D、轴向预设和变换工具会结束互斥编辑。Scene 焦点下的数字键能切换三种显示模式。精灵投影使用实际枢轴、切片和缩放。 | Win32 离屏回读固定模型三种模式的颜色，阴影边界检查覆盖几何、诊断和恢复。保存与破坏性测试在隔离工程运行。 |
| 导航路径、瓦片和 Game 焦点 | 播放中显示从代理脚下出发的剩余路径与 Link 方向。关闭调色板仍可绘制，切换网格布局时需确认并可整笔撤销。Game 黑边和滚轮按当前窗口处理，失焦后清除脚本两套输入队列中的旧边沿。 | 验证真实编辑器事件路由、局部坐标回写和场景重开。没有覆盖多人群动态避让、障碍雕刻或操作系统任务栏交互。 |
| 精灵、音频和模型预览操作 | 切片与九宫边距支持移动、拖边角和撤销，外部改动时阻止覆盖。资产试听与混音器互斥，波形可用键盘定位。模型和材质预览分开，动画可选片段、拖进度、循环和暂停，隐藏时停播。 | MP3、FLAC、AAC、M4A 显示格式诊断，未接入解码。导入器按索引区分同名片段，场景名称绑定仍需保持唯一。 |
| 变体、录制与字体草稿 | 变体资产可定位 Base 并核对整份还原后的磁盘结果。Timeline 固定宿主时，子 Image 填充拖动录入 Clip，取消不会留下场景修改。字体集合可选择面、预览和应用，离开草稿可继续、放弃或停留。目标消失或更换时不自动提交。 | 字体测试基于已有 TTC 样本。此处时间轴范围是 2D 片段与绑定对象，不含任意音视频片段混编。 |
| 物理诊断、粒子定位与重绑 | 异常碰撞层的修复按运行时规则处理。退化诊断定位累计缩放失效的上级。粒子 Ping 会打开 Project、清除冲突筛选并定位作者切片。重绑和设置面板接管输入时清理旧按键。 | 切片丢失可定位源纹理，原引用留待明确修复。键盘和手柄走编辑器事件注入，未做外接设备验收。 |
| 相机叠加层与像素相机 | Inspector 可逐行上移、下移、拖动和移除叠加相机。切换对象、播放或排列表变化时旧行不再写入。参考宽高与 PPU 的无效输入会保留草稿，有效输入同步更新 Game 投影。核对跟随参数、约束拖动、光源创建、点光高度与衰减输入。 | 像素相机需满足正交、纯色和无 3D 绘制等条件。点光字段与传递到渲染的参数已验证，具体光照效果另测。 |
| 层级树导航与播放提示 | Hierarchy 点击折叠后，连续按方向键依据最新可见行导航，定位深层节点时自动展开和滚动。窄栏为名称预留宽度，多余状态可展开查看。播放提示固定在 Inspector 滚动区上方，Ctrl+S 不写场景，帧调试器在有焦点时按一次 F5 捕获一次。 | 在高度有限时只显示状态行。播放场景恢复不撤销独立的磁盘资产写入。快捷键已用输入路由和 GPU 离屏回放验证。 |
| Project 键盘选取和模型预览 | 键盘、框选及多选收缩到一个资产时 Inspector 跟随，未提交的修改保留原有保护。目录重排和窗口变矮时跟随当前文件夹，手动滚动后暂停跟随。模型网格与贴图版本分开，重新导入失败保留原绑定。 | 支持受限的本地 glTF 外部缓冲，拒绝父路径、重定向和非本地来源，总预算 16 MiB。Windows 实测目录联接，普通文件符号链接受系统权限限制。 |
| 跨文件引用与删除影响 | Assets 和 Project 右键的 Find References In Project 在后台检查已保存文件，可双向查直接、间接引用，按切片和目录筛选、复制结果或定位。删除确认显示当前场景受影响对象，可另查磁盘引用。引用变化要求再次确认，外部替换文件会拒绝移动。 | 按需读取支持的场景、Prefab、动画、图集、Tile 和材质字段，单文档 16 MiB、合计 384 MiB。动态查找不在图中，目录实时计数部分依赖路径提示。遇到解析错误、冲突或超限应查看 Issues。零结果不能证明删除无影响。 |
| 多设备按钮确认 | Player 在同一帧先处理键盘松开再收到手柄 South 时，同一按钮只点击一次且恢复聚焦。抬起手柄不追加点击，下一次按下与松开正常生效。按键冲突拒绝覆盖，重开项目可按保存的其他键触发 Jump。 | Windows Debug 输入回放。手柄为注入事件，未做真机验证。 |
| 2D 物理材质编辑 | Project 三处菜单创建 `.pmat2d.ron` 及侧车。Inspector 支持摩擦、弹性、两侧合成预览、独立历史和外部改动保护。Collider 及 Tilemap 支持搜索、拖放、重绑、清除和 Play 临时覆盖。 | Windows 真实控件回放。2 万个空文本文件的索引样本仅反映目录扫描和发布，不含图像解码。 |
| 2D 材质绑定、播放与构建 | 绑定及清空支持整笔撤销和 Prefab 字段级还原。Play 使用独立材质快照。Windows、Web、Android 构建路径核对启用场景、有效 Prefab 和脚本字段，拒绝缺损引用并保留旧输出。 | 三个目标验证到构建预检及材质载荷。此批未在移动设备或浏览器运行播放器。 |
| 2D 物理材质与场景兼容 | 普通和瓦片碰撞体可引用同一 GUID。Windows 验证斜坡摩擦、反弹、合成优先级、传感器、接触唤醒与丢失引用回退。MSCENE90 保留两类引用、路径和内联数值，实读旧版 88、89 归档。 | 碰撞验证使用固定步进的独立场景。损坏或重复身份不能由同路径替代。 |
| Hub 模板与调试暂停 | 新项目进入列表时定位到选中行，后续刷新保留浏览位置。列表与详情复用后台检查的默认启动场景，点击时复核文件。四模板、一次性场景、固定和窄窗口路径通过。调试心跳在同一次暂停内计数。 | 默认场景和脚本提示在刷新时更新。心跳测试要求两秒内至少十次回调，未修改运行时的 16 ms 调度目标。 |
| 模型检查器、相机和光照 | 受保护组件的删除不改变历史，旋转缩放不带动面板滚动。检查世界包围盒、屏幕相机堆叠、跟随区域、虚拟机位、六种场景着色、渲染比例、SSAO 配置与目标分配。 | 覆盖真实控件和渲染提取，未做全部后端的逐像素比对。 |
| Sprite Editor 与属性输入 | 切片删除按当前引用列表确认。新增引用时须重新确认，涵盖未命名与仅路径旧 UI。确认前侧车逐字节不变。核对碰撞体密度可用性、发射与拖尾、时间步、标签和层。 | 警告范围是当前世界的 SpriteRenderer、UI Image。确认删除后不自动改写引用。时间测试使用受控时钟。 |
| 层级、Game 与 Scene 操作 | 中文场景根标题与计数随选中、编辑和保存更新。无屏幕相机时 Overlay 可接收一次点击，切回恢复相机。整图与切片拖入后可撤销、重做、保存。网格被不透明前景遮挡。 | 网格像素检查为正交俯视，未覆盖透明和共面情况。落点回放为关闭吸附的 2D 场景。 |
| 模型 Inspector 与重导入 | 播放及暂停时禁止重导入。批量上传失败回退原网格和游标，恢复后同步场景及预览。相同蒙皮几何 32 次重导入未增加网格，改权重能替换。同名动画可按源索引独立预览。 | 变更后旧几何留至清场。场景和控制器仍使用名称绑定。 |
| Scene、Game 与帧调试器 | Game 按输出像素计算位置及位移，首次按下及重获焦点消除悬停位移。浮动视口可最大化及还原。场景冻结禁用工具并保留恢复入口。 | 拒绝布局内重复的 Scene 或 Game 实例。冻结工具测试覆盖宽度 350、480、560、1024。 |
| Hierarchy 拖放与脚本引用 | 播放中和受保护 Prefab 成员的无效重挂在悬停与释放时保持一致。方向光与 Timeline Director 播放时禁用。脚本实体引用可从层级拖放到未固定的检查器，普通点击仍选中对象，赋值支持单步撤销。 | 已覆盖拖动中更改宿主、加锁和释放，未联合验证脚本热重载与拖放。 |
| Prefab 多成员操作与动画外部冲突 | Inspector 与 Hierarchy 阻止解包受锁实例。整位置还原检查该位置的锁，其他位置可单独还原。可选绑定能在移除前留空解除，返回父草稿立即支持撤销重做。动画片段用原文件指纹检测外部写入，重新提交安全时长时撤销旧裁剪确认。 | 必填父级及要求完整替换的集合仍需有效输入。文件比较与原子替换之间仍有跨进程并发窗口，不自动合并。 |
| Project 可见图片刷新 | 原生刷新由后台索引线程核对当前页，未改动原图及切片首帧复用。1,200 图未改动时发布首帧 1,200 格、零上传，替换一张时先显示 1,199 格再补一格。普通与密集网格并行排队上限分别为 12 和 16 个图源。 | 预检至多 2,048 个可见图源，结果限定单次索引发布和一秒以内，仅文件签名一致的直接图片可复用。过期、换页及同步重建仍逐批复核。 |
| Inspector 高分辨率预览 | 选择材质、字体、场景、预制体使用独立的 512 px 纹理。抽屉依宽高自适应，支持拖高、复位、缩放、平移，窄栏保留场景操作。网格变密不再降低选中项清晰度，刷新后重新核对图片和切片，未变项复用 GPU 槽。 | 离屏 1,025 个槽位下网格 40 px，材质切换 118 ms，单张 RGBA 像素 1 MiB，另计依赖与处理中间数据。复杂场景超预算回退缩略图。 |
| 瓦片、Canvas 事件与脚本槽 | 瓦片来源翻页保留原位置并校验资产、层及组件。事件监听器目标核对弹层和实体。关闭菜单、换选或锁定后旧脚本槽命令无效。 | Windows Debug 覆盖翻页、监听器目标、脚本菜单、音频导入和预览语言。累计 750 条菜单与动态命令均关联通过的测试，关联不等于每种操作路径都已验证。 |
| 动画混合树、IK 与粒子 | 混合树剪辑行绑定工程索引、对象、控制器历史版本和状态，拒绝无效参数、行与跨图层操作。IK、线段、排序、遮罩和粒子菜单校验目标、可见页或权限。 | Windows Debug 已回放翻页、文件插入、控制器编辑、旧选择、撤销及只读路径。原生侧栏另测。 |
| 资产菜单、面板快捷键与视口 | 资源管理器收到普通盘符或 UNC 路径。Ctrl+6、Ctrl+7、Ctrl+9 将焦点交给打开的标签。继承位置可打开只读来源菜单，不写入历史。 | Windows Debug 回放顶栏和右键、Game 两种比例、Scene 着色提交。桌面文件管理器截取启动参数，未操作系统窗口。 |
| 图集、瓦片和实时预听 | 旧版本的图集、规则瓦片和法线候选失效。纯提示不再拦住相邻按钮，虚拟列表拒绝无效对象引用。音源切换输出组时继续使用原有播放位置。 | Windows Debug 覆盖 RuleTile Variant 五条离屏回放、4K 贴图突发切换和模拟音频输出。未测外接声卡。 |
| 顶栏、面板聚焦与组件命令 | 窄窗口给播放和窗口按钮留出命中空间，菜单切换后聚焦新面板。Canvas 相机、跟随和渐变菜单校验弹层所属对象，Sprite Shape 与粒子序列帧校验当前页。 | Windows Debug 覆盖控件树鼠标、快捷键、Play 历史隔离、图文布局及渐变离屏回放。 |
| 层级顺序、动画与蒙皮菜单 | 选择子级遵循树顺序和当前筛选，2D 动画、灯光层及蒙皮菜单复查资产或目标。区分蒙皮内联和弹层定位，键盘翻页和多选沿用菜单状态。 | Windows Debug 覆盖窄面板命中、草稿换代、定位、撤销及 2D 灯光离屏合成。 |
| 资产筛选和组件操作 | Project 按导入器区分 Sprite 与普通纹理，纹理筛选和收藏补齐 BMP、TGA 与 EXR。播放时禁用 2D 剪辑创建。物理菜单绑定所属组件并核对过期点击，导航代理遵守锁定与 Prefab 保护。 | 筛选只表示文件分类。HDR、EXR 等格式需分别确认解码和渲染支持。 |
| Project 返回与场景贴图刷新 | Project 短时切走保留当前图集并停止旧画面绘制。刷新索引时，场景保留已显示且 GUID 有效的贴图，单个后台线程按摘要核验，只有内容改变才重新解码。颜色字段支持光标定位、剪贴和按选区修改。 | 隐藏超过 2 s 后在下一次绘制时释放或调整图集。换工程、GPU 资源重置和超出容量需重新装载。普通刷新仍会读取被引用的文件。 |
| Project 分隔条、精灵和对象锁 | Scene 平移与分栏拖动各自持有按键到释放。Select Sprite 过滤错误类型、非普通 sidecar、重复 GUID 和切片、空矩形，允许首次导入。颜色、布局和精灵等操作提交时检查对象和父级锁。 | Inspector 固定目标仍允许编辑。未校验每张源图实际边界，选择时继续复核身份。 |
| 材质和场景缩略图 | Project、Inspector 按 GUID 追踪底色与法线。编辑器材质球、场景和 Prefab 内置几何按 UV 采样，支持裁切。Prefab 可在打开工作区前放大和拖动预览。小文件在后台按内容校验。 | 静态近似光照。依赖图片单张 ≤4 MiB、长边 ≤2048，超预算或引用冲突时回退。超过 8 KiB 的文件主要靠文件标识和更改时间失效。 |
| 材质贴图打包与加载 | 按启用场景和已展开的 Prefab 收集贴图、侧车和哈希。缺图、重复 GUID、预检后被替换或与包内用户文件冲突会中止。Windows 独立包在三种场景路径上与源工程同像素。Web 包在 Edge 156 的 WebGPU 后端实际显示底色和法线。Android 按已挂载清单解析，已测启动索引与运行中替换。 | Android ARM64 已做目标编译检查。APK 预检要求 NDK 27.2.12479018，已安装的 29.0.14206865 不能替代，未确认 APK 安装或真机首帧。Web 和 Android 对动态场景只覆盖已有世界的更新。Windows 仍可能包含全量烘焙缓存。 |
| 网格贴图与场景存取 | Base Map 与 Normal Map 保存项目相对路径和可用 GUID。编辑、撤销、整材质粘贴、Prefab 覆盖、移动和恢复按通道处理。编辑器后台解码并按帧上传，Windows Player 在替换与叠加场景前预检。三份旧二进制加载后可按 `MSCENE89` 回写。跨进程重开和带同名干扰图的移动测试中，编辑器与 Player 的五组 PNG 字节一致。 | 支持 PNG、JPEG、WebP，单图上限 32 MiB、8192 边长与 16777216 像素。GUID 缺失或冲突不按同名图替代。缺图时编辑器警告并保留可用通道，Player 报错。仅有旧图层号的场景不能还原未知来源，旧编辑器不能直接读取新格式。 |
| 材质纹理选择和短窗口 | Base Map 和 Normal Map 可按项目路径搜索、网格翻页、键盘操作、按场景引用筛选、清空和撤销。当前页共用异步缩略图缓存，确认复核目标、目录、GUID、索引版本和原材质层。Raw Image 核对宿主与来源。布局求解前合并样式修改，仅颜色和标签变化时复用布局。 | Windows Debug 测试覆盖 25 个同名文件、一万条额外索引、240×188 小窗口、GPU 浮窗裁切。材质选图支持 PNG、JPEG、WebP。选图后上传有独立的纹理数组容量限制。 |
| 本地化资产、临时对象和读屏确认 | 从本地化面板定位资产时校验项目和 GUID 并进入实际目录。Console 定位到不可存档对象后脚本检查器只读。Player 对同帧键盘和读屏确认去重，失焦时返回明确的拒绝结果。 | Windows Debug 定向验证通过。跨进程读屏回放和外部 SR-05 冻结样例待复核。 |
| Game 工具栏和弹窗退出 | 长语言标签的宽度同步到实际布局，短栏保留静音、Stats、Gizmos 和隐藏画布命中。停止播放会交付一次下拉框关闭事件，无额外值变化。骨骼调色板检查跟随所选实体。 | 本机离屏工具栏测试覆盖宽 200–1000 像素的 26 个断点、长语言标签和隐藏画布数量 0、1、100。未验证桌面多显示器缩放。 |
| 改名与拖动保护 | 按下鼠标或开始 F2 时取得文件身份和属性。释放到 Project 目录或提交名称前，重新核对源对象及元数据。拖放诊断不允许修改锁定的子图形。 | Windows。属性检查不读取整份 `.meta`。另有离屏悬停发布修正，需重跑完整拖放。跨进程并发替换仍有检查和落盘间隔。 |
| 目录跳转与换源 | 切换目录、前进或后退后自动显示当前行，左栏隐藏时推迟定位，手动滚动后不抢回。Inspector 检查图片及 `.meta` 的文件身份和变更时间。精灵切片换源和草稿确认同时复核 GUID 及编号。 | Windows 实测等长覆盖并恢复修改时间的图片和导入设置。变更时间依赖底层文件系统支持。 |
| 虚拟相机与灯光验证 | 离屏原生回放通过相机切换和 Inspector 诊断滚动，核对滚动没有更改场景。骨骼阴影检查分离直射光照并比较接收面深度。聚光灯回放在带元数据的独立场景上验证保存。 | 本机编辑器、CLI 和 Player 已构建。骨骼和聚光灯完整原生重测另计。 |
| 3D 粒子、音频与物理操作回放 | 3D 粒子沿控件实际滚轮步幅检查短窗聚焦。音频回放经过混音面板并区分监听器优先级。2D 物理回放逐层关闭组件菜单再撤销。 | 本批更新验证路径。定向用例已通过，完整原生回放待测。 |
| 动画和 Prefab 键盘导航 | 窄栏回退能同时展示标题和操作。检查了混合树编辑、动画瓦片依赖与采样，以及 Prefab 字段和组件回退。 | 已调整原生回放中的焦点路径、当前目录展示版本和暂停后的零步更新，完整命令回放待重跑。 |
| Canvas 状态图与撤销 | 按钮换图示例按受支持的 2048 像素图集页上限导入，保留 15 个切片、GUID、颜色和边距。离屏核验 Button 五态、Toggle 十种组合、200 像素检查器、撤销重做以及 RON 和 BIN。 | Windows。组件菜单和子树删除已补完整回放断言。双端逐像素对照另测。 |
| 窄视口布局反馈 | Rect Tool 放不下布局说明时交由状态栏显示。回放检查 Image、比例适配和相机组的实际焦点顺序，层级开关使用悬停后可见的图标。 | 专项已验证布局驱动、比例和拖放操作。完整原生窗口焦点与状态栏待复测。 |
| 窄栏与 Project 预览 | 资产区不足 224 像素时搜索框独占一行。分隔条支持拖动、取消、保存和复位，网格随可用宽度重排。短 Game 视口优先显示像素适配状态。下拉选项保留至少 64 像素编辑区域。 | Windows Debug、Vulkan、RTX 3050。1,200 张图片整窗滚动 220/221 帧可见项全部就绪，CPU 提交前 P95 18.83 毫秒。仅代表本机该负载。 |
| Profiler 焦点与窄栏文字 | Esc 优先关闭 Profiler 弹窗，继续按键再恢复实时跟随。Sprite IK 用文字实宽排列链序号。文本按钮保持直角细线且不截获鼠标。本地化表回放滚动到资产可见区域再操作。 | 已测焦点、几何、命中和虚拟化，联机 GPU 与完整场景回放另测。 |
| 虚拟列表和粒子编辑 | 重名文本目标禁选并提示，旧档遇到歧义保留原文。布局复用本轮诊断解析的行绑定。列表为空时提示只出现于场景视图，200 像素 Inspector 中可示例填充后撤销。上锁的粒子对象拒绝字段和预制体修改。 | Windows。两条离屏空态验证中，Scene 差异 2,905 像素，Game 差异 0 像素。全程逐步滚动另测。 |
| 顶栏 Component 与固定 Inspector | 顶栏按层级选择添加，Inspector 搜索仍按固定对象添加。旧树点击、对象上锁和清空选择均有拦截。Button、Mask 与 Raw Image 冲突时拒绝误挂，拖放可单独修复 Raw Image 的射线开关。 | Windows 鼠标、键盘和事务回归覆盖 Image、灯光、阴影、Sorting Group、IK 和脚本等代表项，未逐个实点所有插件。 |
| 资产重导入和面板命令 | 音频、glTF 使用各自的导入入口，其他类型按实际能力标为刷新索引。关闭菜单、图标和 Ctrl+W 保护固定面板与最后一个主标签。窗口菜单最大化当前焦点面板，右键作用于命中标签。 | 验证了路由、不可用情况、索引失败和窗口状态。真实模型热替换画面待复验。 |
| 键盘菜单与复制路径 | 从菜单按回车可撤销、重做、刷新和请求退出。Project 切换焦点后复制路径仍保留多选。层级路径不再截断到 32 层，异常父链和写入失败保留上次结果。 | Windows 菜单与剪贴板写入接口回归。多选和错误分支使用测试写入器，未向外部应用粘贴。 |
| 锁定对象与正在编辑的字段 | 锁定期间拒绝输入框镜像修改、旧引用重绑、过期颜色确认和 IK 链操作，撤回进行中的 IK 预览。 | 覆盖所列编辑器路径。未扩展为所有脚本写入的运行时保护。 |
| 遮罩、事件组件和网格布局 | 遮罩重绑校验原对象和本次弹窗。Event Trigger 可点击或回车添加并撤销。方向键能选中两种六边形布局。 | Windows。本批含 Event Trigger 示例和长名称离屏验证，未测现场触摸屏。 |
| 资产写入和导入编辑 | 渲染纹理、字符串表和 2D 动画片段新建时同时防护主文件和元数据。精灵导入选项可一起撤销和重做。音频导入确认后单步命令只走一帧。 | 本机文件冲突及编辑器回放，未做网络文件系统压力测试。 |
| 创建对象、层级菜单与样例切换 | 相机、方向光、两类音频组件和物理箱随对象一起重做，重名避让后仍可继续重做改名。旧层级菜单不能作用于新选择。样例切换失败或取消时保留音频导入草稿。 | Windows 编辑器和场景测试。无音频宿主时通过内置音频引用保存铃声，未测实际扬声器输出。 |
| 4K 密集预览 | 首次加载排在周期复核前，复核按等待时间排序，可见项占满缓存时暂停多余预读。3840×2160 单面板、2,160 张 16×16 PNG，旧版第 400 帧仅 672/1,682，新版第 142 帧全部显示，后续 24 帧未新增解码或上传。 | Windows Debug 异步队列及 GPU 图集实测。2.98 秒从开始调度计，不含造图、首次布局和设备创建。 |
| 物理和动画组件目标 | 顶栏添加按层级选择，Inspector 按固定对象。重复挂载、对象锁和只读状态有独立检查。 | 已测两种旧动画组件、二维刚体与碰撞体、三维关节的典型路径。 |
| Windows 启动 | 根目录 `start-fast.bat` 同步并运行已有 `target/debug/me-editor.exe`。改源码后用 `start-dev.bat` 进行增量构建，失败即停。两个入口都能透传参数。 | 无改动时单次离屏截图并退出分别用时 2.50 s 和 4.00 s，后者 Cargo 0.82 s。增量脚本只构建编辑器，关闭调试符号，默认并行度 3。 |
| Project 分栏与导航 | 目录与资源区可直接拖动分隔条。底栏显示两栏宽度，Esc 取消，双击复位。单栏和双栏都可切换网格、列表和 Ctrl+滚轮缩放，重排保留可见选项。网格长名保留编号和关键后缀，用 Alt+左、右、上导航。 | 宽度、模式与缩放按工程保存在 `Library/EditorLayouts`。窄窗口自动收起侧栏，恢复宽度后沿用原偏好。已测窗口变窄、失焦、文件占用和硬链接。 |
| Project 索引与查找 | 后台刷新可取消，切换工程时舍弃过期结果。缓存展开目录与切片索引，只创建可见行。可收藏目录和搜索条件，支持按键翻页与定位源图、子精灵。按导入器和 GUID 查找引用。 | 实测 20,005 个空文件，分派 0.059 ms、含发布 90.64 ms，原同步 85.46 ms。另测一万个目录、一万个切片和深层窄栏命中。未计纹理导入时间。 |
| Project 资产预览 | 按可见范围解码和预读。图片、精灵切片、模型、材质、波形、字体及受支持的场景与 Prefab 显示实际内容。RGBA8 先裁剪再按透明度缩小。回滚首帧就绪 16/16，重复上传由 16 降至 0。 | 四个及以上逻辑核心最多两条解码线程。字体只采样轮廓。场景静态预览不运行脚本，限 512 KiB、384 个节点、24 层及 16 个内置网格。仅支持部分 RON 和当前版本二进制，复杂内容保留图标。 |
| 预览磁盘缓存 | 较大 PNG、JPEG、WebP、TGA 整图按内容、格式、尺寸和版本缓存。第 59 批 Sun Temple 的 144 张 JPEG 首次全目录就绪 1.40 s，再开 676 ms，命中 144、写入及解码均为 0。 | 原生后台预览仍需读取源文件校验。256 个槽共约 25 MiB，不含内存中的解码临时分配。`MENGINE_PROJECT_THUMB_DISK_CACHE=0` 可关闭。 Windows 下关闭磁盘缓存仍可识别恢复过修改时间的源图和切片替换。 |
| Project 预览性能 | Windows Debug、Vulkan、RTX 3050 上离屏滚动 1,200 张不同的 160×96 PNG。整窗 1600×900、221 帧，开启预读后全部可见图就绪的帧数从 73 提高到 216。第 59 批同样回放为 216/221 帧，首屏 428 ms，CPU 至提交 P95 18.53 ms，含等待 18.88 ms。 | 预读对照的首屏全部就绪为 465 和 535 ms，CPU 至提交 P95 为 32.68 和 32.97 ms。首屏包括场景初始化。各组数据均为独立单次回放，未测桌面呈现帧率。 |
| Inspector 资产预览 | 可拖动预览高度、缩放、平移和恢复适配。大图异步读取并合并重选。纹理可直接切换 Alpha 灰度显示，保留平移和缩放。模型显示真实几何统计，Mesh、Material、线框模式与复位在窄栏可用。 | 宽度检查 144–560 像素。4096×2048 PNG 人为阻塞读取时，242 次选择只启动 2 次任务，最后 1 张得到发布。放大静态预览不增加源图分辨率。 |
| Project 选取与资产管理 | Ctrl 切换、Shift 连选、Ctrl+A 全选，Ctrl+Alt+C 复制去重路径。网格从空白处拖框可跨屏滚动和反向收缩。F2 改名和跨目录移动保留扩展名、GUID 与 `.meta`。副本保留导入设置并分配新 GUID。 | 列表用 Ctrl 和 Shift 选择。过期点击与目标冲突会被拦截。回滚遇到新文件保留恢复凭据。不改任意文本路径。批量改名、删除和复制未开放，异常退出时不保证资产和元数据跨文件原子性。 |
| 文件导入与场景放置 | Windows 支持从资源管理器拖入 PNG、JPEG、WebP、WAV、Vorbis OGG 和自包含 GLB。3D 场景可接收模型、Prefab 和音频。模型保留层级，音频按光标投影预览，松手再复核和导入。 | 已测事件路由与文件落盘，未实测桌面拖放。外部目录、依赖和 `.meta` 不随拖放导入。3D 以根枢轴放置，无表面时使用地面或视平面。 |
| 场景打开和保存 | Ctrl+O 筛选场景，最多记 12 项。Ctrl+Shift+S 另存 RON 或二进制并配对 `.meta`。保存前核对文件版本、侧车 GUID 和导入类型，冲突保留草稿。撤销到保存点还核对实际内容及脚本 ID。加载新场景失败不会丢弃原音频草稿。 | 另存和初次导出拒绝覆盖已有文件或孤立 `.meta`。无侧车的旧文件可补齐。检查和替换之间无跨进程锁。Creator 工程入口限只读预览。 |
| Hierarchy 与撤销 | 按子树剪切、复制、粘贴和撤销，保留组件、内部引用及 Prefab 覆盖。跨场景粘贴会隔离外部引用。创建空父对象保留世界姿势、UI 锚点和同级位置。激活状态可撤销。历史支持分页及跨步跳转。换选后拒绝旧菜单事件，撤销后重新解析可恢复的剪贴板引用。 | 已测同名对象、粒子槽位复用、外部关节、受保护的 Prefab、Tilemap、非均匀父缩放、失败回滚与重开。历史列表变化后旧目标失效。 |
| Scene 操作 | F 按世界包围盒取景，支持六轴、极点环绕、WASD 漫游、局部和世界变换、中心平移及等比缩放、外环绕视线旋转。右键移动 3 px 后开始拖动。相机在父级变换下可对齐与撤销。 | Rect 工具限 2D。拒绝奇异变换和无法表达的剪切。按工程记忆 0.05–1000 米的吸附步长，最多三位小数。旋转吸附为 15°，未分轴设置。 |
| Scene 选择与图标 | Hierarchy 和 Scene 可组合选择，2D 与 3D Move 变换根节点，避免父子重复位移，整组可撤销。相机和灯光标记的绘制与命中避开工具栏和正在编辑的 Rect。Scene 路径可在 Project 定位，保留未保存内容。 | 不支持成组旋转缩放或批量删除。Canvas 与受动画控制的对象有额外限制。网格拾取会排除整片不可见网格，局部透明区域仍可能命中。路径仅链接项目资产目录内有效场景。 |
| Inspector 与 Prefab | Active、Tag、Layer、Static 和按比例缩放可撤销。添加组件支持中文输入和键盘筛选。网格、渲染器和材质可分项应用或还原。覆盖列表能展开并定位相机、材质、UV 与灯光字段，右键可还原单项。关闭添加组件后释放搜索焦点。堆叠字段的还原按钮跟随标题。 | 限已登记属性。已测锁定对象、错误回退和兄弟实例隔离。静态资源可锁定只读，重命名跟随，替换同名文件后停止显示旧内容。 |
| 组件菜单和粘贴 | 展开及收起所有顶层组件，包括滚出视口的组件。Mesh Renderer 的材质、光照和附加设置可单独折叠。过期菜单拒绝操作。Transform 菜单可粘贴相机、三种 3D 灯、内置网格及部分音频源为新组件。 | 不替换已有组件，新相机默认关闭，不复制外部网格或纹理。音频粘贴限有宿主、无混音组的空片段或支持的内置片段。 |
| Inspector 排序 | 18 类已登记组件可在连续区段内上移、下移和复位。鼠标、键盘、折叠状态及重开工程均已测试。 | 按工程保存显示偏好，Transform、脚本、Canvas 和自定义面板不能跨越。不调整场景数据和执行顺序。 |
| Prefab 音频 | MSCENE88 的新实例继承音频源与监听器，跟踪组件增删和字段覆盖，撤销、保存和刷新后保留各实例差异。 | 已回读 MSCENE87。旧档缺少继承标记时保留音频快照，不可直接粘贴新音频源。显式 Revert Instance 后开始继承。 |
| 精灵和颜色选择 | 精灵支持项目和场景筛选、中文输入、四档网格、键盘导航。点击和 Enter 复核 GUID 与切片。颜色支持 RGB 0–255、0–1、HSV、十六进制、透明度、吸管及自定义色板。 | 覆盖选项过期、缺失 .meta、换选后拖动、无效数字、撤销、色板重载和批量删除。吸管只取编辑器窗口内颜色。 图源切片缓存为空时也能修复 UI 遮罩，丢失来源的 Sprite Mask 可通过可见标记找回。 |
| Canvas 和布局 | 网格与坐标轴位于 UI 下层，选框和手柄保留在上层。新建输入框用不透明背景、18 像素文字和独立占位。Image 和 Text 支持四边点击边距，显示已求解的 Layout Properties。在隔离工程验证像素对齐的保存及重开。 | 1600×900 对照中框内 67 处轴线干扰已消除，框外保留。旧样式不自动重写，命中仍受 Alpha、遮罩和裁剪约束。布局未求解时明确标出。 |
| Canvas 缩放与字形 | Scale With Screen Size 支持按宽高匹配、Expand 和 Shrink。文档预览和运行时共用求解逻辑。按正交投影的像素密度放大字形，实测 1.25 和 2 倍下占位文字边缘更清晰，1 倍和 Game 画面逐像素一致。 | 密度上限 2 倍，额外字形页按需分配，最多 16 MiB，耗尽时回退。未覆盖透视放大和多屏 DPI。 |
| Canvas 文字 | 粗斜体、下划线、删除线、0–128 逻辑像素字距参与排版。可在 1–512 范围内指定自动字号上下限。已覆盖富文本、内联图标、换行、省略和链接命中。 | 旧版默认关闭自动字号。达到下限沿用原溢出策略。装饰按组件设置，未引入行内 U/S 标签。绑定内容不直接改写，输入框使用编辑专用排版。 |
| InputField 编辑与事件 | 多行输入滚动跟随插入点和输入法预编辑。On End Edit 与 On Submit 分开绑定，覆盖确认、取消、Tab 和失焦。MSCENE87 起保存结束编辑事件，读 86 时保留旧 Submit。旧版 RON 缺省聚焦颜色可回读。 | 每项事件仅一个操作。重名文本目标跳过镜像写入，密码内容隐藏。输入法使用合成事件，未实测系统候选窗。Rust 的 set_input_focus 和 end_nav_editing 需要可变 World。 |
| 文字布局缓存 | 编辑器和 Canvas 各自最多缓存 4096 项。220 页混合文字压力对照中，每页处理 P95 从 11.35 降至 4.33 ms，三张对照图一致。 | 该次优化未观察到整窗加速，CPU 中位数 29.81→29.97 ms，P95 34.26→43.47 ms。后续整窗优化另行测量。 |
| 相机与 Game | 可预览指定 3D 相机并切回自动输出。固定分辨率下相机、画布和鼠标共用像素空间。Stats 显示网格、2D、Canvas、灯光及音频。隐藏根画布可按原因定位，停止播放后恢复原标签及编辑相机。主显示器的面板按钮与菜单分别校验。Stats 拦截面板内点击。结束文本编辑后 Esc 可分步释放 Game 捕获。 | 单边 64–4096 且总像素不超过 8,294,400，还受设备限制。缺相机只在编辑态允许补建。未提供多显示器分路输出。暂停时 Esc 可释放输入。 |
| Game 布局 | 保存或载入自定义布局时同步 Game 比例、上次自定义分辨率、Stats、Gizmos、静音和播放时最大化。重新启动后同步实际画面和音频资源。 | 兼容仅含停靠树的旧文件。无效分辨率回退 Free Aspect，不保存播放现场。 |
| Depth 视图 | 按相机前轴距离显示深度，透视和正交下 2、10、20 个场景单位的输出分别约为 71、128、191 级灰度。雾、曝光和泛光不干扰深度。 | 固定曲线，未提供自定义量程。非深度写入玻璃及透明裁剪孔显示后方深度。 |
| Lighting 与 Quality | 方向、点、聚光分开操作。点光 Inspector 解释实际阴影槽及拒绝原因，关闭太阳投影后局部光源仍有阴影。Scene 和 Game 独立统计 2D 光照。 | 已测太阳深度、预览隔离和长列表。点光为向下投影，分到槽位不保证画面能见阴影。未绘制视图不报伪数据。预览设置按项目保存，有独立历史，不写入玩家场景。 |
| 静态模型和材质 | 静态及蒙皮 glTF 使用单材质与 UV0 基础贴图，重选时复核来源及 GUID。LOD Group 支持重置和移除。渲染开关、Blinn、贴图槽和 UV 可撤销。`.mmat.ron` 支持拖放，旧 `.mmat` 显式应用常量并保留纹理和透明通道。 | 多图元按整模型恢复。支持内嵌或模型目录下的 PNG/JPEG。多材质合并会警告并显示中性材质。只处理受支持的 PBR、Toon 和 Unlit 常量。旧场景缺失来源时不推测 GPU 槽位。 |
| 粒子、拖尾和着色器 | 粒子预览与碰撞面板跟随锁定对象。2D 拖尾可预览 24 点样式和重置，支持实例覆盖、撤销与重开。可编译受限 WGSL 的 `fs_custom` 片元，失败保留上次预览。 | WGSL 限 16 KiB，不接入场景 PBR。粒子由 CPU 保持模拟状态。可选 GPU 预览在 RTX 3050 上实测单发射器 9 次计算调度，Scene 与 Game 共用间接绘制结果，遇到不支持的相机栈等条件回退。 |
| Timeline 与 Animator | 实体位移、旋转、缩放轨道及 Animator 状态、参数、转场可随场景保存。预览不覆盖作者姿势，自动录制和变换共用一次撤销。动作撤销和切换时复核目标。Prefab 刷新和重加动画能保留本地曲线和控制器。 | 两种 MSCENE80 旧布局已回读。旧对象动画嵌入场景，导出另建副本。活动的 2D 动画文档仍优先，未覆盖任意多轨绑定和全部平台。 |
| 物理与导航 | Tilemap Collider 2D 支持添加、编辑、覆写和移除。3D Collider 可绑定共享 `.physmat.ron`，缺失时使用内联值。导航烘焙有版本控制，绑定、清除和移除可撤销。区域力面板通过 Tab、Shift+Tab、逐步撤销及只读回放。 | Rapier 使用动态摩擦系数，不单独模拟静摩擦。导航已测窄面板和四种失败恢复，撤销绑定不删除网格文件，损坏文件显式修复时保留 GUID。 |
| 音频与混音 | 导入预览在后台进行，快速重选舍弃旧结果。音频选择器复用索引，检查失效行及重复 GUID。添加组件可在无音频宿主时撤销。Mixer 支持冲突保护和键盘添加快照。数值输入拒绝无效草稿。 | 未导入的 WAV、OGG 可供检查，导入后才可绑定。音高范围 0.05–4，场景值为单精度。实测宿主通知与单步配对，未验证多设备切换和实听。 |
| 脚本和 Console | 脚本错误暂停会冻结粒子、暂停音频并释放游戏输入。双击诊断可定位对象和槽位。播放、启动构建和脚本重载可分别配置清空旧日志。日志淘汰保留仍有效的选择。检查了最大化焦点、源码路径、重载状态与重试。 | 仅在已接入的本地路径自动清空旧日志。未提供远程日志源和已淘汰日志的永久检索。未实测外部 IDE。 |
| 输入动作 | 保存前核对原始字节。外部改写、删除、损坏时保留草稿。关闭、切工程和退出时检查未提交的改动。 | 文件版本核对与替换之间没有排他锁。 |
| 外部修改与 Tile | 音频、精灵、Tile 与图集保存前复核源文件或元数据，冲突保留草稿。Revert 音频会重读设置。静态和动画 Tile 共用法线强度编辑，撤销与重做复核原数据。Scene 可暂停、继续和复位瓦片动画。仅改元数据中的分片时，Rule Tile 也会更新 GPU 显示。 | 音频源文件核对身份、大小和时间戳，音频元数据另校验内容。图集新建成对发布，缺少跨进程排他锁和崩溃原子性。 |
| Profiler 与网格诊断 | CPU 面板记录六个主线程重绘阶段的实际耗时，包括 Project、布局、绘制和场景准备。GPU 按目标记录历史和在途帧。Overdraw 按片元覆盖分色。Lit 主颜色通道跳过完全被不透明内置立方体覆盖的网格。 | Windows Vulkan 离屏只有四段 CPU 计时，不含窗口呈现。无完整跨线程系统调用树或 GC 数据。Overdraw 不含 UI 和粒子。保守遮挡用例绘制从 3 次降到 2 次，像素与阴影不变。 |
| 编辑器布局与绘制 | 编辑器复用最多三种 UI 树结构，超过 4096 节点单次求解。相同滚动场景中，CPU 至提交 P95 由 34.01 降至 24.75 ms，加入渲染目标复用后为 21.56 ms。三个关键帧 PNG 一致。 | Windows Debug、RTX 3050、1600×900、1,200 张 PNG、221 帧。预热后临时目标与泛光纹理新建次数 3978→221→0。闲置目标最多 12 个共 32 MiB，另有最多 8 MiB 泛光，按需保留 64 MiB 活动大阴影。 |
| 构建列表和 Player | RON 和二进制场景均可加入、重绑和排序。Windows 构建按钮通过本机 CLI 打包至新目录，发布前检查脚本、场景、预制体和导入设置变动。实测两个启用场景的顺序、停用项排除及 480×270 画面。 | 需匹配的 CLI 和 Player。Web 和 Android 已测命令、场景归档和产物检查，未跨平台打包。APK 结构检查不替代平台签名验证。无法检测两次复核之间被完整还原的外部更改。 |
| 浮窗与内置助手 | 浮窗支持整组归位。关闭前检查隐藏页签中的 Mixer 草稿。Ask 和 Plan 只读，Edit 和 Agent 改动场景前提示确认，可中止并保留输入草稿。 | 浮窗使用停靠树和事件回放验证。助手使用本地规划器，未验证外部模型推理。已执行的修改保留在历史。 |
| 项目场景与运行切换 | 构建设置和项目设置共用可撤销的场景列表，支持排序、启用、重连和启动预检。切换失败时保留原场景。保存会保留清单外围注释、未知字段并创建备份。 | Windows Debug 场景列表 16/16。备份位置为 `tmp/docs-artifacts/builds/meproject.ron.bak`。检测到外部改写或无法安全保留的列表内扩展时拒绝覆盖。 |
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
