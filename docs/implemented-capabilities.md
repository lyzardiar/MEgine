# MEgine 已实现能力

## 交付结果

截至 2026-12-13，下表汇总各专项在对应候选上的实测结果，未做整版联合验收。查看[验证范围与原始记录](testing-batches.md)。

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 动画时间尺与蒙皮 | 以 144、196 和 260 像素分档放置轨道标题，事件与标尺对齐。拖入工程中的替代模型可恢复丢失绑定并撤销。 | 通过 2D 与 3D 编辑器输入回放。 |
| 组件键盘焦点 | 关闭 Add Component 时释放搜索焦点。区域力可逐项 Tab、反向切回及核对六级撤销重做。混音器快照工具和新增按钮均可键盘到达。 | 另核对可见窄栏的音量草稿、物理菜单和 LOD 组件历史。 |
| 相机与渲染目标 | 主显示器按钮与弹出菜单分开识别，内联按钮可直接执行，过期菜单无法作用于新选择。通过 RT 解绑、相机栈实例覆盖和跟随菜单回放。 | 另接多台物理显示器尚未实测。 |
| Inspector 窄栏与遮罩 | 缓存缺失时按所绑定的图源和有效分片修复 UI 遮罩。堆叠属性的 Prefab 标记能找到对应标题。 | 测过窄栏滚动、渐变标题、坏草稿和线条顶点恢复。 |
| Project 预览更新 | Windows 下即使关闭磁盘缓存并还原源图修改时间，替换同尺寸贴图或切片后仍能刷新文档缩略图。1,200 张 PNG 往返切页，返回首帧 16/16 就绪，无新解码和上传。 | 文件身份依赖平台文件系统，网络驱动器待测。 |
| Scene 遮罩与 Hierarchy 菜单 | 可通过可见标记找回丢失图源的 Sprite Mask。换选后旧菜单不能删除或剪切新对象。 | 仍保留隐藏和锁定的选择限制。 |
| 历史 RON 与 Tile | v10–80 的场景中，省略的输入框焦点色沿用旧默认。显式配置和二进制保持原值。修改图集切片但不改源图及色空间时，复用相同纹理，未受影响的 Tile 不重建。 | v80 手写 RON 无法区分省略字段时的创建版本，按旧色处理。半强度混合仅在相邻量化值间有差异。 |
| 场景更换和剪贴板 | 音频导入的放弃决定推迟到场景替换成功。取消、保存失败、损坏场景保留原草稿。撤销删除、重做创建时，剪贴板按同文档实体映射恢复外部脚本和拖放引用。 | 不按同名推断失效对象，跨场景继续断开外部引用。 |
| Prefab 动画保留 | Timeline 与 Animator 的本地曲线和图在组件重新添加、源端移除后继续作为实例差异保留。未修改的实例继承源端移除。 | 按组件字段比较，未按关键帧或单个状态节点合并。 |
| 纹理与网格名称 | 纹理预览可原地切换 Alpha 灰度。网格长名尽量留住末尾编号或类型，不拆开组合字符，重命名沿用完整名称。拖动分隔条把左栏从 196 调到 336 像素，右侧同步重排。 | 长名缓存最多 2048 项。1,200 张 PNG 的同景测试中，221 帧有 216 帧可见缩略图全部就绪。144 张真实 JPEG 再开全部命中缓存。 |
| Console 和视图焦点 | 清理过期日志后仍选中保留的行。最大化、脚本定位、加载状态和失败重试回归通过。相机和灯光标记避开正在编辑的控件与手柄。 | 验证覆盖窗口路由、GPU 像素及键鼠回放，未实际启动外部 IDE。 |
| Inspector 排序 | 18 类已登记组件可在连续区段内上移、下移和复位。鼠标、键盘、折叠状态及重开工程均已测试。 | 按工程保存显示偏好，Transform、脚本、Canvas 和自定义面板不能跨越。不调整场景数据和执行顺序。 |
| Depth 视图 | 按相机前轴距离显示深度，透视和正交下 2、10、20 个场景单位的输出分别约为 71、128、191 级灰度。雾、曝光和泛光不干扰深度。 | 固定曲线，未提供自定义量程。非深度写入玻璃及透明裁剪孔显示后方深度。 |
| Game 布局 | 保存或载入自定义布局时同步 Game 比例、上次自定义分辨率、Stats、Gizmos、静音和播放时最大化。重新启动后同步实际画面和音频资源。 | 兼容仅含停靠树的旧文件。无效分辨率回退 Free Aspect，不保存播放现场。 |
| 画布缩放与文字 | Scale With Screen Size 支持按宽高匹配、Expand 和 Shrink。Inspector 编辑、存盘、命中与场景文档预览共用缩放计算。正交 Scene 在放大时按投影分辨率栅格化文字，示例 1 倍与 Game 保持逐像素一致。 | 单独字形页按需分配，最多 16 MiB，密度上限 2 倍。耗尽时回退。未覆盖透视放大与所有字体。 |
| 精灵选择上下文 | Select Sprite 在鼠标和键盘提交时复核 GUID 与切片。选择器打开期间发生替换、删除或切片变化，不会污染原图和撤销记录。 | 已知身份的资产缺少 .meta 时拒绝提交。仍须处理真实并发导入。 |
| Inspector 分组与操作目标 | Mesh Renderer 的材质、光照和附加设置独立折叠，覆盖定位可展开对应栏目。Canvas 颜色拖动和三种控件的菜单按打开时的对象处理。过期操作不再改写新对象。 | 已测 Image、Text、Input Field 的换选和锁定，及 Input Field、Scroll Rect、Rect Mask 2D 的旧菜单和键盘操作。其他插件或自定义面板需单独核对。 |
| Scene 导航和吸附 | 右键位移达到 3 px 进入拖动，复位恢复编辑相机投影与视野。吸附按钮旁可编辑 0.05–1000 米的步长，按项目记忆。 | 步长最多三位小数，不记忆吸附开关，旋转仍为 15°，没有分轴设置。 |
| Game 画布警告 | 单个隐藏画布可直接定位，多个按页列出实例及原因，支持键盘选择。 | 仅根 Canvas。定位前复核目标，场景变更或对象删除后拒绝旧操作。 |
| 资产冲突处理 | 音频、精灵、Tile 和图集保存前复核对应源文件或元数据。冲突保留草稿，音频 Revert 重读设置。静态和动画 Tile 在同一面板编辑法线强度，文件撤销和重做复核原数据。图集新建成对发布。 | 已测外部替换、缺失、重试与冲突回滚。音频源文件使用身份、大小和时间戳，音频元数据另校验内容。检查与替换之间没有跨进程锁，多文件操作不保证崩溃原子性。 |
| 窄栏模型预览和 Scene 导航 | Inspector 的 Mesh、Material、两种线框模式与复位键独立可用。点击 Scene 路径可定位 Project 目录或文件，保留未保存内容。3D 按 T 不再跳到 2D。标记的绘制和命中避开工具栏。 | 预览检查范围 144–560 像素宽。路径仅链接资产目录内有效的场景，路径宽度小于 36 像素只显示标签。Rect 工具限 2D。 |
| 组件菜单和粘贴 | 打开菜单时绑定实体与组件。Transform 菜单可把相机、三种 3D 灯、内置网格或符合条件的音频源粘贴为新组件，支持撤销与实例覆盖。 | 不替换已有组件，新相机默认关闭。不复制外部网格或纹理引用。音频仅限有宿主、无混音组的空片段或支持的内置片段。 |
| Prefab 音频 | MSCENE88 的新实例继承音频源与监听器，跟踪组件增删、字段覆盖及撤销，保存和刷新保留不同实例的差异。 | 已回读 MSCENE87。旧档缺少继承标记时保留音频快照，显式 Revert Instance 后开始继承。此类旧实例不可直接粘贴新音频源。 |
| 拖尾、材质和音频 | 2D 拖尾提供 24 点样式条和 Reset。旧 JSON `.mmat` 单独打开不会改变对象，显式应用保留纹理及零透明度并可撤销。无音频宿主时也按 Inspector 锁定或菜单目标添加组件。 | 样式条不模拟物体运动。旧材质应用复制受支持的参数，不创建实时引用，不接受未知版本和外部贴图路径。 |
| 首次输出场景 | 直接导出到资产目录外的全新路径时，RON 和二进制场景与 `.meta` 成对独占创建。第二次保存保持身份。 | 不覆盖现有文件或孤立侧车。两个目录项发布之间若进程中止，仍可能留下单边文件。 |
| 相机和点光 Inspector | 点光阴影按 Scene 相机与渲染器实际分配结果说明槽位及禁用原因，可跳转阴影设置。重置相机保留正交依赖，移除 Camera Stack 支持撤销并保留叠加相机本体。 | 阴影槽位可用不保证像素投影可见。点光使用向下投影。 |
| Inspector 折叠 | 展开及收起覆盖该对象的所有顶层组件，包括滚出视口的 LOD 和画布。已测鼠标和键盘操作、锁定与过时目标。 | 保持子组、其他对象未挂载的组件类型和 Mixer 的显示偏好，折叠不进入场景历史。 |
| Project 框选与透明预览 | 网格框选沿边自动滚动，反向缩回可取消超出矩形的项。RGBA8 贴图按切片范围和透明度缩小，GPU 采样时隔离相邻图块。24 张相同内容 960×540 PNG 的双线程解码为 77–82 ms。 | 单机 Debug 样本。改变分栏宽度会取消框选。列表使用 Ctrl 和 Shift 多选。磁盘预览缓存升级后首次访问重新生成。 |
| 场景保存身份 | 已打开场景的 `.meta` 丢失、无法读取、GUID 或导入类型改变时阻止覆盖并保留草稿。重新加载后可按新身份保存。 | 原本没有侧车的旧场景允许首次补齐。身份检查与文件替换之间无排他锁。 |
| Scene 与 Inspector 渲染目标 | 交替渲染时可复用匹配的纹理。相同 221 帧内临时目标与泛光纹理的新建次数由 3,978 降至 221，保留可见视口所需的 4096² 阴影后降至 0。原版与两次优化的三个关键帧 PNG 均相同。 | 硬件 GPU 额外缓存最多 12 张闲置纹理，共 32 MiB，加一套最高 8 MiB 的泛光纹理。当前可见视口需要的 64 MiB 大阴影单独保留。统计限预热后的这两类分配。 |
| Project 分隔条反馈 | 拖动时显示两栏宽度，实测从 196 拖到 336 像素，可见项从 16 变为 12，松手恢复缩放控件。 | 资源区至少 350 像素宽时显示 Esc 提示。 |
| 编辑器布局和绘制 | 编辑器最多复用三种 UI 树结构，4096 节点以上单次求解。复用字形布局，合并 Tab 焦点和滚动范围查找。拖动前后和末页的三张 PNG 在优化前后及关掉布局复用后逐字节一致。 | Windows Debug、RTX 3050、1600×900、1,200 PNG、221 帧。整窗 CPU P95 由 34.01 降至 24.75 ms。相同程序关闭布局复用为 31.98 ms。环境变量 `MENGINE_UI_LAYOUT_REUSE=0` 可关闭。 |
| Project 大目录和缩放 | 展开一万个目录时复用可见目录列表。窄栏内深层目录仍可点，拖动分隔线、切换网格列表时保持可见选中项，Ctrl+滚轮尽量保持鼠标下的资源。按真实导入器 GUID 查找音频、精灵、模型和字体引用。 | 改搜索条件会重置定位。目录数据刷新后要重新构建列表。 |
| Game 相机选择 | Game 可切换可用的 3D 输出，画面和 Canvas 同步。停止播放后恢复原标签和编辑相机。缺相机时可在编辑态补建，不改变 Scene 工具。 | 播放期不新建相机，受管理的相机有单独限制。没有多显示器分路输出。 |
| InputField 结束编辑 | On End Edit 与 On Submit 独立绑定，确认输入法、取消、Tab、失焦的派发次序已测试。MSCENE87 起持久化回调，读取 86 时保持原有 Submit。 | 每项事件仍为单操作。重名文本目标跳过镜像写入，密码内容隐藏。Rust 的 set_input_focus 和 end_nav_editing 需要可变 World。 |
| Console 自动清空 | 播放、构建、脚本重载独立配置。只有真正接受播放、启动构建或发生脚本编译才清除旧记录，保留当前诊断。 | 脚本重载限接入的本地路径。 |
| 场景音频拖放与网格拾取 | WAV、OGG 拖入 3D 场景按光标与放置平面交点预览，松手前重新核对文件和目标。拾取跟随 LOD、视锥、背面、已上传的骨骼姿态与透明度范围。选中后禁用网格或父级会取消手柄拖动。 | 透明度范围可排除整片不可见网格，未逐像素穿透局部透明区域。 |
| Prefab 覆盖定位 | 可从覆盖列表展开对应灯光、相机、材质和 UV 控件，支持键盘定位与右键还原单字段，撤销后旧菜单失效。 | 限已登记的属性。 |
| 多选、整组移动和瓦片预览 | Hierarchy 与 Scene 支持组合选择。2D 和 3D Move 按父级变换移动根节点，父子不重复位移，可取消或一次撤销。Scene 瓦片动画可独立暂停、继续与复位。 | 暂未实现成组旋转缩放和破坏性批量命令。Canvas 及与现有动画控制冲突的对象不会强制移动。 |
| 快速切换预览与构建输入 | Inspector 后台合并大图选择，只发布当前目标。当前版本的小型二进制场景支持静态缩略图。Player 发布前复核脚本、预制体、导入设置及文件的新增删除。 | 4096×2048 PNG 阻塞读压力中 242 次选择仅发布最后 1 张。二进制输入上限 512 KiB，旧版或不支持的组合保留图标。构建快照无法捕捉两次校验间又完全还原的外部写入。 |
| Scene 辅助图标、Game 尺寸和性能分析 | 相机、2D/3D 灯光和音频图标按类型显示和命中。Game 固定分辨率下相机栈、画布和鼠标使用同一输出像素。Profiler 记录主线程实际作用域，包括 Project、布局、绘制和场景准备。 | 自定义边长 64–4096，并受设备和总像素限制。计时体现已插桩范围内的墙钟耗时，不含完整跨线程调用树。 |
| 文字装饰、LOD 与模型重选 | Canvas Text 的下划线与删除线可独立切换，适配换行、缩略、颜色及链接。LOD Group 可重置或移除并撤销。再选择已缓存模型时校验源文件并更新变动网格。 | MSCENE86 读回旧版样例，字形装饰按组件设置。未引入富文本行内 U/S 标签，未支持整组启停。网格变化在重选时检查。 |
| 跨场景复制和 Canvas 编辑 | 跨场景粘贴保留内部引用、姿态和 Prefab 覆盖，外部同名实体或重用的粒子槽位不会自动接管引用。Image 与 Text 显示已求解的 Layout Properties，多行输入滚动跟随光标和输入法预编辑。 | 已覆盖粘贴、撤销、重做与重开，布局未求解显示不可用。输入法为合成事件，系统候选窗待人工验证。 |
| Project 浏览与 Inspector 预览 | 搜索复用目录与切片索引，在网格空白处拖动可框选，支持 Ctrl、Shift 与取消。预览区可调整高度、缩放、平移和恢复适配。 | 已覆盖 2 万项索引、选择切换及失焦。框选仅覆盖当前可见网格，边缘不自动滚动。静态预览放大不增加源图分辨率。 |
| 贴图、场景与预览图集 | 贴图预览按源图与导入设置复用上传，检测外部变化且不覆盖草稿。部分 RON 场景与 Prefab 可显示内置网格。最近访问的缩略图保留图集槽位。 | 整窗回滚首帧 16/16 就绪，重复上传 16→0，三张 PNG 完全一致。静态网格预览有工作量上限，复杂内容保留图标。 |
| 网格与材质 Inspector | Lit 和 Albedo 显示当前目标，底栏使用实际上传的几何数据。Mesh Filter、渲染标记和材质字段分别支持撤销。Blinn、纹理槽、拖动预览与 UV 可独立编辑。 | 未知几何信息不推测。已测蒙皮槽位保护、过期菜单、Prefab 覆盖、拖动合并与非法数值。 |
| Windows 启动 | 根目录 `start-fast.bat` 同步并运行已有 `target/debug/me-editor.exe`。改源码后用 `start-dev.bat` 进行增量构建，失败即停。两个入口都能透传参数。 | 无改动时单次离屏截图并退出分别用时 2.50 s 和 4.00 s，后者 Cargo 0.82 s。增量脚本只构建编辑器，关闭调试符号，默认并行度 3。 |
| Project 分栏与导航 | 可拖动目录树分隔线、Esc 取消、双击复位。单栏和双栏均支持网格、列表和 Ctrl+滚轮。Alt+左、右、上负责导航。窄栏保留路径末段及可点击的上级目录。 | 宽度、模式与缩放保存在工程 `Library/EditorLayouts`。窄窗口自动折叠时保留偏好。Windows 已测文件占用及硬链接。 |
| Project 索引与收藏 | 手动刷新在后台进行，可取消。失败或切换工程时丢弃过期结果。支持收藏目录和搜索条件、方向键、翻页、源图与子精灵定位。列表和网格仅创建可见行。 | 20,005 个空文件的同步扫描 85.46 ms，异步派发 0.059 ms，含发布共 90.64 ms。另测了 12,000 文件和 10,000 切片的跳转、折叠与末行命中。未计纹理导入。 |
| Project 资产预览 | 可见项优先，沿滚动方向预读图片、子精灵、模型、材质、音频波形、字体和部分 RON 场景或 Prefab。Project 与 Inspector 共享缩略图，独立裁剪，滚回热页无需重新解码。 | 四个及以上逻辑核心最多两条解码线程。字体只采样轮廓。场景静态预览不运行脚本，限 512 KiB、384 个节点和 24 层，无法解析时保留图标。 |
| 预览磁盘缓存 | 较大的 PNG、JPEG、WebP、TGA 整图按内容、格式、尺寸和版本复用。Sun Temple 的 144 张 JPEG 再次打开全部命中，首次与再次浏览全目录分别用时 1.665 s 和 1.093 s，末页像素一致。 | 原生后台预览仍需读取源文件校验。256 个槽共约 25 MiB，不含内存中的解码临时分配。`MENGINE_PROJECT_THUMB_DISK_CACHE=0` 可关闭。 |
| 预览性能 | Windows Debug、RTX 3050、1600×900 整窗离屏滚动 1,200 张不同的 160×96 PNG。开启预读前后，全部可见图就绪的帧数从 73/221 提高到 216/221。 | CPU 至提交 P95 为 32.68 和 32.97 ms。含场景初始化的首次就绪为 465 和 535 ms。单独 1024×392 面板早期同图测得 P95 9.88 ms，后为 6.47 ms。均非实机呈现帧率。 |
| Project 选取与资产管理 | Ctrl 切换、Shift 连选、Ctrl+A 全选、Ctrl+Alt+C 复制去重路径。F2 改名和跨目录移动保留扩展名、GUID 和 `.meta`。副本保留切片与导入设置并分配新 GUID。 | 过期点击与目标冲突会被拦截。回滚遇到新文件保留恢复凭据。不改任意文本路径。资产批量改名、删除和复制尚未开放，异常退出不保证资产和元数据跨文件原子性。 |
| 文件导入与放置 | Windows 可从资源管理器拖入 PNG、JPEG、WebP、WAV、Vorbis OGG 和自包含 GLB。按落点校验和发布。3D 场景接收模型和 Prefab，保留层级，右键可在落点创建 Tilemap。 | 已测事件路由与文件落盘。未实测桌面拖入。外部文件夹、外部依赖和 `.meta` 不随拖放导入。3D 以根枢轴放置，无表面时使用地面或视平面。 |
| 场景文档与焦点 | Ctrl+O 筛选工程内的场景，最多记录 12 项。Ctrl+Shift+S 在已有目录另存为 RON 或二进制并生成配对元数据。保存前复核磁盘版本，失败保留草稿。撤销至保存点核对内容和脚本 ID。 | 另存为拒绝覆盖文件及孤立 `.meta`。版本复核不持有跨进程排他锁。Project 空选和未捕获输入的 Game 不会误删场景对象。Creator 工程入口限只读预览。 |
| Hierarchy 与历史 | 按子树剪切、复制、粘贴和撤销，保留组件和内部引用。创建空父物体保留世界姿势、UI 锚点和同级位置。激活状态可撤销。历史窗口支持分页和点击目标连续撤销或重做。 | 已测外部关节、受保护的 Prefab、Tilemap、非均匀父缩放及失败回滚。历史列表变化后旧目标失效。 |
| Scene 操作 | F 按视窗与世界包围盒取景。支持正反六轴视角、极点环绕、2D 平移、视窗放大、世界和局部变换、偏心中心、Ctrl 吸附、中心平移和等比缩放、沿视线转动的外环。 | 拾取跳过禁用与隐藏的网格。相机在父级变换下可对齐与撤销。奇异变换或无法表达的剪切会被拒绝，外环不提供任意轴球面旋转。 |
| Inspector 与 Prefab | Active、Tag、Layer、Static 及按比例缩放可撤销。添加组件支持中文输入和键盘筛选。LOD 数值切换焦点可提交。网格、渲染器和材质分项应用或还原。相机移除联动 2D 栈。 | 已测锁定对象、旧目标拦截与错误回退。静态资源可锁定只读预览，重命名跟随，替换同名文件后停止显示旧内容。未应用的导入草稿不会被锁定隐藏。 |
| 精灵和颜色选择 | 精灵支持工程与场景筛选、中文组合输入、四档网格和键盘导航。颜色支持 RGB 0–255、0–1、HSV、十六进制、透明度、吸管及自定义色板。 | 已测场景切片、无效数字、撤销、色板重载和批量删除。吸管只从编辑器窗口取色。 |
| Canvas 与 InputField | 网格与坐标轴位于 UI 下层，选框和手柄保留在上层。新输入框用不透明背景、18 像素文字和独立占位。可改光标、选区及闪烁间隔，0 表示常亮。Image 和 Text 的四边点击边距可调。 | 1600×900 对照中框内 67 处轴线干扰已消除，框外保留。旧样式不自动重写，命中仍受 Alpha、遮罩与裁剪约束。 |
| Canvas 文字 | 整段粗体、斜体、0–128 逻辑像素字距参与文字测量、绘制和链接命中。可在 1–512 范围内指定自动字号上下限，支持富文本、内联图标、换行、省略和单独的 Prefab 覆盖。 | 旧版默认关闭自动字号。达到下限后沿用溢出策略。绑定内容不直接改写，输入框保留编辑专用排版。 |
| 文字布局缓存 | 编辑器和 Canvas 各自最多缓存 4096 项。220 页混合文字压力对照中，每页处理 P95 从 11.35 降至 4.33 ms。整窗滚动三张对照图一致。 | 本轮整窗 CPU 中位数 29.81→29.97 ms，P95 34.26→43.47 ms，未观察到整窗加速。 |
| 相机和 Game | 相机可编辑投影、背景、裁剪和像素设置。取景覆盖透视、正交、Pixel Perfect、RenderTexture 和相机栈。Game 统计显示网格、2D 与 Canvas 实际绘制、灯与音频。 | 主输出相机与虚拟镜头分离，禁用的像素设置只在本次编辑保留。暂停时 Esc 可释放输入。停止后恢复最大化面板，统计面板不会透传点击。 |
| Lighting 与 Quality | 方向光、点光、聚光分开选择和操作。太阳投影开关控制阴影绘制与采样，关掉后局部光源仍有阴影。Scene 和 Game 独立显示 2D 光照统计。 | Windows 离屏已核对太阳深度图和预览隔离。未绘制视图显示不可用。预览设置按项目保存至 `Library/EditorLayouts`，有独立历史，不写入玩家场景。 |
| 静态模型和材质 | 项目静态网格按来源和 GUID 恢复。静态及蒙皮 glTF 导入单材质与 UV0 基础贴图。材质快照保留精度与可解析贴图来源，`.mmat.ron` 可拖放或在 Inspector 应用并撤销。 | 多图元按整模型恢复。支持内嵌或模型目录下的 PNG/JPEG，多材质合并会警告并显示中性材质。`.mmat.ron` 限支持的 PBR、Toon 和 Unlit 常量。旧场景缺失来源时不推测 GPU 槽位。 |
| 粒子、拖尾和着色器 | 粒子预览与碰撞面板跟随锁定对象。拖尾可随 Prefab 刷新和场景重开恢复。可显式编译受限 WGSL 的 `fs_custom` 片元，失败保留上次预览。 | WGSL 限 16 KiB，不接入场景 PBR。粒子由 CPU 保持模拟状态。可选 GPU 预览在 RTX 3050 上实测单发射器 9 次计算调度，Scene 与 Game 共用间接绘制结果，遇到不支持的相机栈等条件回退。 |
| Timeline 与 Animator | 实体位移、旋转、缩放轨道及 Animator 状态、参数、转场可随场景保存。预览不覆盖作者姿势，自动录制和变换共用一次撤销。动作撤销和切换时复核目标。 | 两种 MSCENE80 旧布局已回读。旧对象动画嵌入场景，导出另建副本。活动的 2D 动画文档仍优先，未覆盖任意多轨绑定和全部平台。 |
| 物理与导航 | Tilemap Collider 2D 支持添加、编辑、覆写和移除。3D Collider 可绑定共享 `.physmat.ron`，缺失时使用内联值。导航烘焙有版本控制，绑定、清除和移除可撤销。 | Rapier 使用动态摩擦系数，不单独模拟静摩擦。导航已测窄面板和四种失败恢复，撤销绑定不删除网格文件，损坏文件显式修复时保留 GUID。 |
| 音频与混音 | 导入预览在后台进行，快速重选舍弃旧结果。音频片段选择器复用索引，校验过期行及重复 GUID。导入设置、预听和 Mixer 处理外部冲突。窄面板可键盘添加快照。 | 未导入的 WAV、OGG 可供检查，导入后才可绑定。音高范围 0.05–4，场景值为单精度。实测宿主通知与单步配对，未验证多设备切换和实听。 |
| 脚本、Console 和输入动作 | 脚本错误暂停会冻结粒子、暂停音频宿主并释放游戏输入。双击诊断按对象和槽位定位。输入动作在保存前核对源文件字节，关闭页签、切工程或退出时检查草稿。 | 外部改写、删除或损坏时保留草稿，需明确重载或放弃。字节校验与写入之间无排他锁。外部脚本编辑器待测。 |
| Profiler 与网格诊断 | CPU 面板显示六个主线程重绘阶段的实际耗时。GPU 按目标保留历史和在途帧。Overdraw 按 1、2、3、4 次以上分色。Lit 主颜色通道能跳过完全被不透明内置立方体覆盖的网格。 | Windows Vulkan 离屏只有四段 CPU 计时，不含窗口呈现。没有逐系统调用树或 GC 数据。Overdraw 不含 UI 和粒子。保守遮挡用例绘制从 3 次降到 2 次，像素与阴影不变，未推断全场景收益。 |
| 构建列表和 Player | RON 和二进制场景均可加入、重绑和排序。Windows 构建按钮通过本机 CLI 打包到新目录。实测两份场景顺序与停用项排除，包内程序生成 480×270 画面。 | 需匹配的 CLI 和 Player。Web 和 Android 已测命令、场景归档和产物检查，未跨平台打包。APK 校验 ARM64 条目、签名块结构、解压、哈希和 CRC，不代替平台签名验证和真机运行。 |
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
