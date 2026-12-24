# MEgine 已实现能力

## 交付结果

截至 2026-12-24，表中结果按实际验证的平台和候选版本记录（含 E01–E677 与编辑器交互 `a9eca15b` 更新）。日常查看已有 Windows 编辑器可运行 [start-fast.bat](../start-fast.bat)，修改过源码后运行 [start-dev.bat](../start-dev.bat)。[批次台账](testing-batches.md) 保留验证范围、提交和本地证据入口。

### 启动与 Project

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| Windows 启动 | 仓库根目录的 [`start-fast.bat`](../start-fast.bat) 按文件大小和修改时间将 `target/debug/me-editor.exe` 同步至 `target/editor-quick` 并启动，不调用 Cargo。新克隆或改源码后运行 [`start-dev.bat`](../start-dev.bat)。它构建编辑器再调用快速入口。两者都透传参数。 | 开发入口锁定依赖，默认 3 个编译任务并关闭调试符号。首次构建或依赖组合变化会耗时。构建失败即停止。更新正被占用的快速副本前需关闭旧窗口。修改时间和大小同时不变时，快速入口不会识别内容差异。 |
| 启动对照 | 同一场景、1600×900、交替各 3 次，快速与开发入口的离屏截图进程中位数分别为 2.77 s 和 3.62 s，Cargo 热检查中位 0.77 s。6 张 PNG 的 SHA-256 相同。 | Windows Debug，含启动、渲染一帧、保存和退出。四个目标联合构建后切回编辑器单独构建，部分依赖特性变化。本次修改创建菜单后切回单独构建用时 103 s，连同启动和截图约 111 s。切换时有其他测试并行，未测桌面首帧耗时。 |
| Project 分栏与导航 | 在左侧目录树和右侧资产网格之间拖动竖线，底栏显示两侧宽度。松手重排，Esc 取消，双击复位。单栏和双栏都支持列表、网格及 Ctrl+滚轮缩放。Alt+左、右、上导航。选项和当前目录在重排后保持可见。资产区不足 224 px 时搜索框独占一行。 | 宽度、视图和缩放按工程保存在 `Library/EditorLayouts`。窄窗口自动收起目录树，恢复后沿用原偏好。已测窗口缩窄、失焦、文件占用、硬链接、Scene 平移与分栏拖动互不抢占。手动滚动目录后暂停自动跟随。 |
| Project 索引与查找 | 后台刷新可取消，切换工程时丢弃旧结果。缓存展开目录与切片索引，按可见范围创建行。可收藏目录和搜索条件，支持按键翻页、定位源图和子精灵。右键收藏会核对菜单来源与目录身份，拒绝换选和同路径替换，重开后可从星标菜单进入目录。 | 实测 20,005 个空文件，原同步 86.06 ms，后台分派 0.094 ms、含发布 98.94 ms。另测 10,000 个目录、10,000 个切片和深层窄栏命中。未计纹理导入时间。 |
| Project 资产预览 | 优先解码可见内容，沿滚动方向预读至多两行。Preferences 可关闭预读。支持图片、切片、模型、材质、音频波形、字体轮廓、动画、精灵图集、场景和 Prefab。RGBA8 先裁剪再按透明度缩小。切走时停止绘制，短时返回复用图集。 | 普通网格在四个及以上逻辑核心最多使用两条解码线程。普通与密集网格分别允许 12 和 16 个在途图源。缓存按 48 MiB 像素和 1,024 项目标回收，可见项不主动淘汰。隐藏超过 2 秒后，在下次绘制时释放或调整图集。 |
| 缩略图缓存与真实目录 | 整图按内容、格式、尺寸和版本缓存。144 张 Sun Temple JPEG 合计约 1.49 亿像素，三轮首次浏览就绪中位数从 1.433 s 降至 0.889 s，滚动即显从 444/512 提升到 493/512。重开约 0.65 s，命中 144 次、无解码和写入。 | 冷滚动 CPU P95 17.92→18.24 ms，停稳阶段 78.38→37.24 ms。原生读取仍会校验源文件。PNG、JPEG、WebP 和 TGA 缓存共 256 槽、约 25 MiB，可用 `MENGINE_PROJECT_THUMB_DISK_CACHE=0` 关闭。 |
| 整窗滚动与分栏实测 | 1,200 张不同的 160×96 PNG，221 帧中有 220 帧的可见内容全部就绪。返回首屏 16/16，新增解码与上传均为 0。目录拖宽 140 px 后可见 12 项，拖动时分隔线由 1 px 灰线变为 3 px 蓝线，松手保留宽度。对 Debug 中的 me-ui 和 taffy 分别采用 1 级和 2 级优化，三轮 P95 的中位数由 17.24 降到 15.60 ms（CPU 至提交），UI 部分由 10.03 降到 8.29 ms。 | Windows Debug、Vulkan、RTX 3050、1600×900 整窗离屏。交替各 3 轮，4 组画面哈希一致。当前配置单次复测首屏 410 ms，CPU 至提交 P50 为 13.62 ms、P95 为 15.49 ms，含等待 P95 为 15.70 ms。未测桌面呈现帧率。 |
| 4K 密集网格与刷新 | 3840×2160 单面板，2,160 张 16×16 PNG，第 107 帧显示完整 1,682 格，调度起计约 2.19 s。另测 1,200 张，切回和重建索引时首帧全就绪，零上传。单张替换首帧保留 1,199 格，下一帧只补传 1 张。 | 优先加载缺图，再按上次复核时间排队。后台预检至多 2,048 个可见图源，结果限单次索引发布和一秒以内。签名失效、换页或重建时重新复核。计时不含造图、首次布局和设备创建。 |
| Inspector 高清预览 | 拖动预览下方手柄调高，支持缩放、平移和恢复适配。纹理可看 Alpha 和 Radiance HDR（-Y +X 转 sRGB）。模型显示几何统计、Mesh、Material、线框和复位。选中项使用独立解码队列和纹理，密集网格不降低选中项分辨率。 | 144–560 像素栏宽验证。1,025 个槽位时网格 40 px，选中材质 512 px、像素 1 MiB，切换约 116 ms，隐藏后释放。阻塞大图读取、连续 242 次换选只启动 2 次任务，最终只发布最后一项。 |
| 动画和图集预览 | Project 显示首、中、尾帧或事件刻度，图集按 GUID 抽样至多四个成员。Inspector 可播放或拖动当前二维动画，反映草稿、颜色和采样模式，优先解码当前帧并复用同页切片。已测七张 1024² 帧跳至第七帧再回拖，Nearest 放大 8 倍核对 10,880 个不透明像素，无差异。 | 仅首个图像轨，非图像轨为标记。每页 24 帧。动画数据限 128 KiB，单张源图最长边 2,048 px、4 MiB。图集抽样不能预测打包后的位置。 |
| 材质、场景和着色器预览 | 按 GUID 追踪贴图，材质球、场景与 Prefab 内置几何按 UV 取样。`.mmat` 读取包内底色、法线、ORM 和自发光。Project 与 Inspector 共用最近一次手动编译成功的 WGSL 纹理，分别裁剪。相机、资源等未变时静态预览复用上次绘制结果。已对照 MSCENE88–93 的 7 份归档，缩略图数据和完整场景记录一致。 | 近似灯光。依赖图单张 ≤4 MiB、长边 ≤2,048 px。超过 8 KiB 的文件主要靠文件标识和修改时间失效。场景限 512 KiB，并限制层数和实体数。WGSL 约 400 ms 检查一次外部更改。动画、蒙皮和调试采集会重绘。 |
| 源码、声音和模型预览 | 脚本与文本异步读取，按行号滚动，只排版可见区。WAV 和 Vorbis OGG 支持波形、键盘定位与试听，和混音器试听互斥，滚走或隐藏会取消后台解码。模型按源索引选动画，支持进度、循环与暂停，隐藏时停播。 | 文本按 UTF-8 读取前 128 KiB，最多 8,192 行。取消会等当前读取或采样块结束。MP3、FLAC、AAC、M4A 仅显示格式诊断。控制器中的同名片段需另行消歧。 |
| Project 选取与资产管理 | Ctrl 切换、Shift 连选、Ctrl+A 全选，Ctrl+Alt+C 复制去重路径。网格从空白处拖框可跨屏滚动和反向收缩。F2 改名和跨目录移动保留扩展名、GUID 与 `.meta`。副本保留导入设置并分配新 GUID。可从切片回到源图，单选变化同步 Inspector。 | 列表用 Ctrl 和 Shift 选择。过期点击与目标冲突会被拦截。回滚遇到新文件保留恢复凭据。不改任意文本路径。批量改名、删除和复制未开放，异常退出时不保证资产和元数据跨文件原子性。 |
| 跨文件引用与删除影响 | Assets 和 Project 右键的 Find References In Project 在后台检查已保存文件，可双向查直接、间接引用，按切片和目录筛选、复制结果或定位。删除确认显示当前场景受影响对象，可另查磁盘引用。引用变化要求再次确认，外部替换文件会拒绝移动。 | 按需读取支持的场景、Prefab、动画、图集、Tile 和材质字段，单文档 16 MiB、合计 384 MiB。动态查找不在图中，目录实时计数部分依赖路径提示。遇到解析错误、冲突或超限应查看 Issues。零结果不能证明删除无影响。 |
| 文件导入与场景放置 | Windows 支持从资源管理器拖入 PNG、JPEG、WebP、WAV、Vorbis OGG 和自包含 GLB。3D 场景可接收模型、Prefab 和音频。模型保留层级，音频按光标投影预览，松手再复核和导入。 | 已测事件路由与文件落盘，未实测桌面拖放。外部目录、依赖和 `.meta` 不随拖放导入。3D 以根枢轴放置，无表面时使用地面或视平面。 |
| TGA 精灵和图集 | 从 Project 预览延伸到拖入、导入、切片选择和图集打包。保留像素透明度与派生法线。已按纹理导入的文件切换为 Sprite 并 Apply 后进入选择器，GUID 保持不变。 | 文件签名优先，无可识别签名时仅按 .tga 尝试。Windows、Web 和 Android 核对构建输入与包内条目，Web 绑定为测试替身，未用于判定设备表现。3D 网格贴图仍受独立格式限制。 |
| 导入与重载 | 音频和 glTF 使用专用导入入口，其他类型按实际能力标为刷新索引。精灵导入选项可整组撤销。模型导入失败时保留原网格与播放位置。相同蒙皮几何重导 32 次未增加网格，调整权重后能替换。场景贴图后台比对内容，未变的保留原 GPU 槽。 | 模型重导在播放、暂停时禁用。旧几何保留至清场。glTF 外部缓冲仅限本地相对依赖，合计 16 MiB，拒绝父路径及重定向。未测普通文件符号链接。 |
| Creator 工程迁入原生编辑器 | 在 Windows 主编辑器选 `File > Import Creator Project / Assets…`，用 `package.json` 扫描场景，或选 `.scene`、`.prefab`。一组文档、字体、内置资产及脚本映射可用可信的 `.meimport.json`，依次选源工程和工程外的输出父目录。`builtinAssets` 可指向配方旁的子目录，按 `Builtins/assets/...` 保留内置资产及 `.meta`。输出新工程、场景、Prefab、资源及 `.meta`。`Migration/cocos-import.json` 和各文档映射列出源引用、组件与限制。在新工程的 `Migration/Recipe` 可复核原配方。 | 实测 Creator 3.8.5。单向导入，保留原工程，不与已编辑工程合并。嵌套实例按已支持的覆盖展开。支持部分 Widget 锚点、Canvas、图片、文字、遮罩、按钮含子图点击区、正交相机全屏纯色清屏。引用可解析仍可能遇到未实现组件。叠层或透视相机、复杂布局、材质、3D 和自定义行为须逐项核对。 |
| 原生编辑、Play 与 Windows 包 | 从 Project 打开场景，在 Hierarchy 选节点，用 Inspector 改实例，或 `Open Prefab` 改源并保存。Game 切场景时标题与层级随运行文档变化，停止后回到原文档。`File > Build Settings > Windows x64 (Standalone) > Build Player` 构建后可复制路径或定位目录。保留整个 `Player` 目录，运行 `me-player.exe`。 | Windows x64 主编辑器与独立包已验证 Debug 和 Release。代表工程的 3 个场景和 12 个 Prefab 生成 15 个可构建场景。已核对源 Prefab、实例覆盖和脚本修改在重开及包内生效。无需 Creator、联动插件、预览服务器或 Creator 构建工具。其他平台未验。 |
| 原生脚本和按钮迁移 | 可信配方可按源组件、控件编号、场景引用与单个匹配的按钮事件绑定本地脚本和可编辑字段。同名节点分别绑定。按钮 Inspector 中 `Show` 跳转脚本槽。脚本可操作节点、UI、精灵、按钮、时间、场景会话和持久数据。 | 桌面持久数据按工程或包的规范路径、Editor 或 Player 宿主隔离。移到新目录会获得独立数据。外部账号、服务器状态与跨设备存档不在此范围。 |
| TypeScript 业务源码与调试 | 在仓库用 Node.js ≥18.17 执行 `npm ci --prefix tools/creator-compat`，使用锁定的 TypeScript 5.5.4。`CreatorScripts/` 保存源码，`ProjectSettings/CreatorScripts.json` 配置入口、别名、类成员、声明及静态表键。Play、桌面 Build 和开发版 Player 直接运行工程前按依赖增量编译。选 `assets/scripts/creator/` 下的脚本，用 `Edit TypeScript` 或 `Find TypeScript in Bundle` 搜类、方法、字段或粘贴 `脚本.js:行:列`。回车打开，Ctrl+Enter 复制位置。 | 仅运行可信项目。MEngine 用内嵌 QuickJS 运行生成的 JS。项目中的 TS 修改会覆盖生成脚本。行号定位依赖对应版本的上次编译结果。发行包不需要 Node，不附 TS 源码与映射。只选部分声明时，未被选中的方法不进入运行包。 |
| 业务脚本依赖审查 | 在仓库运行 `node tools/creator-compat/cli.mjs --audit "迁入工程" --source "原工程"`。逐字节比较可达的 `assets/` 下 TS 和 `.meta`，列出整文件和部分编译的入口、实际采用的重定向和遗漏的直接调用、字段及声明。省略 `--source` 可单独审查本地依赖。`followThisCalls` 递归选取同类直接调用，`hostMethods` 明确保留给宿主的方法，`strictProjectionImports` 检查导出和静态表键。 | 审查不会执行游戏代码。`hostProvided` 表示配置指定由宿主实现，仍计入原方法遗漏数。实际执行、反射、动态加载和注入的实现需单独验证。 |
| 构建脚本核对 | 执行 `node tools/creator-compat/cli.mjs --verify "迁入工程" --player "包的 Player 目录"`，按当前 TS 和配置在内存编译，逐入口对照工程、包内 JS 和双方 JS 元数据。省略 `--player` 仅核对工程 JS。返回 0 表示匹配，2 表示有缺失或差异，1 表示检查未完成。 | 不启动游戏、不写缓存、不改文件。按字节核对，换行差异也会报告。仅覆盖配置中的脚本，不验证可执行程序、场景或其余资产。 |
| 脚本导入错误 | 适配器从 `@mengine/creator` 导入 `RetryableImportError`，可在组件构造前明确要求重读模块。最多尝试三次，每次使用新的模块实例和队列，失败会记录警告。 | 仅适合没有外部副作用的模块初始化。发起本地存储写入后、组件构造及后续回调均不重试。资源缺失和普通异常直接上报。 |
| 迁入脚本的帧预算 | 宿主可用 `bridge.runSteps({maxSteps, budgetMs}, advance)` 做固定步长演算。一次回调执行完整逻辑步，达到时间片或步数上限后返回已执行数，剩余步由调用方保存。Windows 大型迁入模块的 `onUpdate` 到 50 ms 后结合线程 CPU 计时，最迟在经过 100 ms 后的下一次可中断检查超时。 | 普通回调保持 50 ms。冷加载和调试器求值单独计时。时钟读取失败沿用原限制。无法抢占正在阻塞的原生函数，返回时会核对时限。 |
| 脚本图集与骨骼资源 | `ProjectSettings/CreatorResources.json` 声明动态资源。可解析含目录、旋转、裁切和偏移的 plist 帧。支持 Spine 3.8 部分皮肤、槽位、骨骼约束、网格变形及裁剪的离线采样，按静态肖像或序列帧交给原生精灵。 | 真实工程配置 961 个资源键，96 种敌人中 50 种有采样动作，46 种只取姿态。采样不保留完整的骨骼运行时能力。旧工程使用 `Migration/script-resources.json` 时须连同清单一起复制。 |
| 组件、资源和音频兼容 | `cc` 兼容层支持注册组件挂载与销毁、节点事件、按钮改绑、画布尺寸、平面旋转、帧时钟、部分 Promise 与 Tween。声明的按钮可路由至挂载组件。回调抛错时解绑该实例。按配方加载单项或数组，`resources.get` 复用已加载对象。挂载前可用 `bridge.spriteFrames(paths)` 解析带空槽的序列化图片数组。原生 AudioSource 提供时长和二维单次播放。 | 列表复用已导入的固定数量子节点。显式引用归零不触发底层资源卸载。导入 WAV、OGG、MP3 需显式路径与 UUID。未覆盖通用动态 Prefab、完整音频或所有 Creator API。 |
| 塔防工程离线实测 | 主页换章、编队和本地保存、图鉴、宝箱展示、本地匹配、布阵、升星、倍速、战斗、胜负结算、重试及记录恢复。7 个入口依赖 170 份与源工程一致的 TS，126 份至少有一个入口整文件编译，44 份仅选取部分声明。在独立测试副本中记录到 102 个源文件内的 913 个具名函数或方法实际执行，包含原匹配请求、战斗循环、英雄工厂、投射物和结算逻辑。缩短原 TS 的弹道距离会减少命中和伤害。 | 69 份适配脚本提供 MEngine 宿主、离线响应、部分规则和表现。练习阵容限 4 名英雄，含 16 个音频文件。登录、联网匹配、正式发奖和经济、完整技能与装备、部分侧栏和演出仍待迁移。模拟宿主用 24 种站位顺序测试 400 章，固定练习强度下最高胜到第 19 章。项目专用配方、业务源码和素材仅在本机。 |
| Creator 大工程只读检查 | Windows 编辑器可用 `start-fast.bat --external-project "<工程>" --creator-engine "<Creator 安装目录>" --external-scene "assets/相对路径.prefab"` 打开 Creator 3.8.5 工程。支持按路径搜索、双击场景和预制体、目录与层级滚动。首次打开和刷新显示扫描和复核进度，切换预制体复用项目索引。点击层级的眼睛临时隐藏分支，使用 `Show all` 恢复。静止画面等待窗口事件，刷新和重绘期间继续更新。无窗口检查可增加 `--nographics --external-out "<源目录外的全新子目录>"`，并重复传入 `--external-scene`。追加 `--external-audit-prefabs` 逐份检查保存的预制体，输出 `prefab-audit.json`，该步骤不展开实例或绘图。只分析项目资产、配置和显式指定引擎的内置资产，复用索引并按需核验贴图。 | 校验 9,844 个项目条目、3 个场景和 6 个预制体样本，另检查全部 1,063 个预制体的序列化结构。报告区分源文件、展开层级、引用和静态画面。仅读取保存时的数据，不运行 TypeScript、服务端或生成可玩的原生工程。 |
| Creator 联动开发 | 保留 Creator 3.8.5 工程格式、UUID、`.scene`、`.prefab` 和脚本。在 Windows 运行 [`start-creator.bat`](../start-creator.bat)，示例为 `start-creator.bat "<工程>" "<Creator 安装目录>" "assets/start.scene" ["assets/Panel.prefab"]`，可将编辑文档与游戏启动场景分开。首次启动会在所选工程安装 `extensions/mengine-link` 并启动两个编辑器。末尾可选 `--check` 只检查、`--install-only` 只安装或 `--play` 自动运行。从只读视图切换时，需在启动时指定 Creator 安装目录，工程中需已有匹配版本的扩展。点击 `Link & Edit…` 后可为预制体另选启动场景，核对工程、安装目录及两个文档后确认。 | Windows、Node.js 22+、现有 MEngine Debug 编辑器及完整的 Creator 3.8.5 安装。只应在信任的工程使用，Creator 会执行脚本并导入资产。无法识别或改过的同名扩展拒绝覆盖。建议先在副本验证。 |
| Creator 节点编辑与同步 | 在层级或布局中点选可见节点，Edit 面板支持名称、启用、位置、旋转、缩放、UI 尺寸和锚点，以及可识别的 Label 文本、字号、Label 或 Sprite 的 RGBA。点击色块可用色环和透明度滑条，确认后进入本地草稿。`Apply` 更新 Creator 文档，`Revert` 丢弃本地草稿，`Ctrl+S` 通过 Creator 保存。Undo 和 Redo 使用 Creator 的历史。Sync 读回 Creator 当前文档与选中节点。保存后复核文件并局部重载。 | 布局图以已保存的静态内容为基础。`Partial preview` 表示静态图未完整绘制，联动状态请看顶部的 `Linked`，实际效果用 Play 验证。切换文档和运行前需处理草稿或未保存状态。检测到旧文件、原生撤销或无法确认节点身份时需重新保存、同步或选取。完整组件编辑、动画、层级结构修改及复杂布局请用 `Open in Creator`。 |
| Creator 布局拖动 | 左键拖动已选节点的可见图像，松开后预览整个子树的新位置，Inspector 同步本地 XY 草稿，保留 Z 轴。拖动中按 Esc 取消，中键拖动画布。 | 需能确认已保存节点的身份、父级坐标变换及预览对应关系。由启用的 Widget 或父级 Layout 定位的节点、画布根和无法可靠换算的位置不支持直接拖动。 |
| Creator 运行与脚本 | 初次打开时可用 `Play when ready` 或 `Ctrl+P` 排队，`Cancel Play` 只取消排队。`Ctrl+P` 运行指定启动场景，`Ctrl+Shift+P` 运行当前场景，`Restart` 重开，`Ctrl+.` 停止。游戏在独立的 Edge 窗口里运行 Creator 的本地 Web 版本。默认使用 InPrivate。启动时可加 `--keep-player-data` 保存该工程的游戏浏览器数据，可与 `--play` 同用。选择脚本或可定位的脚本组件可用 `Edit Script`。修改 JS 或 TS 后使用 Sync 或再次运行，等待 Creator 刷新资产、复核脚本编译清单。 | 已在 CustomCreator 3.8.5 验证，运行及编译由 Creator 负责。Stop 仅请求关闭可确认属于当前会话的游戏窗口。保留模式使用 `%LOCALAPPDATA%\MEngine\CreatorPlayers\Saved` 下的工程专用目录。游戏能否自动恢复取决于其本地存储逻辑和预览站点地址。业务后端须另行提供。未覆盖原生平台构建、生产服务、所有脚本语义错误和第三方 SDK。 |
| Creator 引用核对 | 识别精确匹配的 FBX 网格、材质和预制体子资源，以及粒子、TTF 和位图字体。全量检查另输出 `unresolved-references.jsonl`，逐项列出文档、字段、对象、UUID 和可用的位置线索。缺失脚本类声明单独统计，孤立元数据仅作提示。 | 实测 39 份预制体含 1,293 条未解析字段，另有 2 处脚本类未定位，合计涉及 40 份。未解析表示当前输入中找不到对应资产，不能直接判断为工程损坏。模型容器只定位引用，未生成三维场景。 |
| Creator 静态画面 | 展开嵌套预制体、应用支持的实例覆盖并保留原始对象表。支持按层序绘制系统字体标签、单页 Spine 3.8 JSON 图集的初始姿势、区域和加权网格。主界面实例从 176 个节点展开为 341 个，加载页可见 3 个标签和 247 层骨骼图像。 | 字体替代、网格、透明度和姿势按静态近似处理。未执行动态布局、动画或脚本。9 份样本中 5 份能导出可见画面，另 4 份保留层级和不可预览原因。跨实例目标过期或不适用时保留诊断。 |

### 场景、Hierarchy 与 Inspector

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 场景打开和保存 | Ctrl+O 筛选场景，最多记 12 项。Ctrl+Shift+S 另存 RON 或二进制并配对 `.meta`。保存前核对文件版本、侧车 GUID 和导入类型，冲突保留草稿。撤销到保存点还核对实际内容及脚本 ID。加载新场景失败不会丢弃原音频草稿。切换工程、运行或退出前检查相机、粒子、颜色、遮罩和动画草稿，取消时保留编辑与历史。 | 另存和初次导出拒绝覆盖已有文件或孤立 `.meta`。无侧车的旧文件可补齐。检查和替换之间无跨进程锁。Creator 工程入口限只读预览。离开前的确认不会代替组件的 Apply。 |
| Hierarchy 与撤销 | 按子树剪切、复制、粘贴和撤销，保留组件、内部引用及 Prefab 覆盖。跨场景粘贴会隔离外部引用。创建空父对象保留世界姿势、UI 锚点和同级位置。激活状态可撤销。历史支持分页及跨步跳转。换选后拒绝旧菜单事件，撤销后重新解析可恢复的剪贴板引用。同文档剪切后首次成功粘贴，仅接回这次断开且未手工改绑的外部动画槽。 | 已测同名对象、粒子槽位复用、外部关节、受保护的 Prefab、Tilemap、非均匀父缩放、失败回滚与重开。历史列表变化后旧目标失效。重复粘贴不接管原引用。 |
| 创建对象 | GameObject、Hierarchy 加号和单选右键共用创建命令。加号可创建空父级，保留对象在同级中的顺序。三处的 Animation → Timeline Director 都能创建可撤销的根对象。切换选择后旧菜单不能再改写父子关系。 | 空白右键会清空选择，多选右键仅显示选区命令。播放时空父级、空子级、方向光及 Timeline Director 禁用。已测鼠标、方向键、Enter 和撤销。 |
| 层级树导航与播放提示 | Hierarchy 长列表可拖动滑块、点击轨道翻页或滚轮滚动。折叠和筛选后更新范围，方向键定位深层节点时自动展开，只为可见行和预留行准备图标与徽标。窄栏为名称预留宽度。读屏树只发布根节点可达的控件，已脱离的焦点回退到根。播放提示固定在 Inspector 滚动区上方，Ctrl+S 不写场景，帧调试器在有焦点时按一次 F5 捕获一次。 | Windows 原生 Debug 已验证 160 个实体的首尾拖动、翻页、折叠和重新展开，以及 AccessKit 初次激活与后续树更新。播放场景恢复不撤销独立的磁盘资产写入。高度有限时只显示状态行。 |
| Scene 操作 | F 按世界包围盒取景，支持六轴、极点环绕、WASD 漫游、局部和世界变换、中心平移及等比缩放、外环绕视线旋转。右键移动 3 px 后开始拖动。相机在父级变换下可对齐与撤销。 | Rect 工具限 2D。拒绝奇异变换和无法表达的剪切。按工程记忆 0.05–1000 米的吸附步长，最多三位小数。旋转吸附为 15°，未分轴设置。 |
| Scene 选择与图标 | Hierarchy 和 Scene 可组合选择，2D 与 3D Move 变换根节点，避免父子重复位移，整组可撤销。相机和灯光标记的绘制与命中避开工具栏和正在编辑的 Rect。Scene 路径可在 Project 定位，保留未保存内容。 | 不支持成组旋转缩放或批量删除。Canvas 与受动画控制的对象有额外限制。路径仅链接项目资产目录内有效场景。 |
| Scene 命中与三视图 | 球体空角、精灵切片和网格透明孔可选到后方对象。旋转环侧视按近侧圆弧起拖。2 by 3 布局里拖动 Scene 或缩放模型预览，Game 保持原画面。 | 使用上传的网格 UV 和纹理基础层 Alpha。缺少取样数据回退几何，未模拟自定义片元着色器和远处 mip。保留 UV 每顶点增加 8 字节，变化的 Alpha 每纹素最多增加 1 字节。 |
| Inspector 与 Prefab | Active、Tag、Layer、Static 和按比例缩放可撤销。添加组件支持中文输入和键盘筛选。对象改变或资产目录刷新后，旧菜单不能修改新目标。网格、渲染器和材质可分项应用或还原。覆盖标记与还原按钮能跟随字段换行。覆盖列表能展开并定位相机、材质、UV 与灯光字段，右键可还原单项。关闭添加组件后释放搜索焦点。变体可定位 Base 并核对整份还原后的磁盘结果，受锁实例拒绝解包。可单独还原 Image 的 Preserve Aspect 并保留 Raycast Target 覆盖。 | 限已登记属性。已测锁定对象、错误回退和兄弟实例隔离。静态资源可锁定只读，重命名跟随，替换同名文件后停止显示旧内容。 |
| 组件菜单和粘贴 | 展开及收起所有顶层组件，包括滚出视口的组件。Mesh Renderer 的材质、光照和附加设置可单独折叠。过期菜单拒绝操作。Transform 菜单可粘贴相机、三种 3D 灯、内置网格、音频监听器及部分音频源为新组件。顶栏操作 Hierarchy 当前选择，Inspector 菜单操作固定对象。两个入口添加 Mesh Filter 和 Mesh Renderer 都只需一次撤销。 | 不替换已有组件，新相机默认关闭，不复制外部网格或纹理。音频源粘贴限有宿主、无混音组的空片段或支持的内置片段。播放、锁定和重复添加分别提示。 |
| Inspector 排序 | 18 类已登记组件可在连续区段内上移、下移和复位。鼠标、键盘、折叠状态及重开工程均已测试。窄窗以实际字宽计算标题空间，顶部保留播放、窗口按钮和快捷键。关闭弹窗后焦点回到所在面板。 | 按工程保存显示偏好，Transform、脚本、Canvas 和自定义面板不能跨越。不调整场景数据和执行顺序。 |
| Prefab 音频 | MSCENE88 的新实例继承音频源与监听器，跟踪组件增删和字段覆盖，撤销、保存和刷新后保留各实例差异。写回音频源后焦点回到对应组件菜单。重绑已丢失的片段可撤销到原引用。 | 已回读 MSCENE87。旧档缺少继承标记时保留音频快照，不可直接粘贴新音频源。显式 Revert Instance 后开始继承。 |
| 精灵和颜色选择 | 精灵支持项目和场景筛选、中文输入、四档网格、键盘导航。Image 和 Sprite Renderer 都在点击和 Enter 时复核 GUID 与切片。同路径换源、切片改变或重复 ID 时保留原值和历史。颜色支持 RGB 0–255、0–1、HSV、十六进制、透明度、吸管及自定义色板。颜色数值可按选区编辑，错误输入可明确放弃。用户色板支持增删、批量删除、重载与冲突保护。 | 候选过滤类型不符、重复或失效的 GUID 及切片。吸管限本窗口。色板检查外部修改和写锁，最多 96 个色样、128 KiB，内容损坏时保留原文件。 |
| 切片和图集修改 | Sprite Editor 支持拖动切片边角、九宫格边距和撤销。删除切片或关闭切片模式前异步核对当前场景及磁盘引用。切片和图集发生外部修改时不覆盖。点击色板、遮罩、监听对象前复查弹窗、对象和父级锁。 | 含仅保存路径的旧对象。确认移除后需手工重绑，脚本中的动态引用无法静态判断。选择时复核身份，无法预先保证每个切片在新源图内。 |

### Canvas 组件和输入

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| Canvas 和布局 | 网格与坐标轴位于 UI 下层，选框和手柄保留在上层。新建输入框用不透明背景、18 像素文字和独立占位。Image 和 Text 支持四边点击边距，显示已求解的 Layout Properties。在隔离工程验证像素对齐的保存及重开。支持 16 个锚点预设，普通点击保持原矩形，Shift 调整枢轴，Alt 重置偏移。 | 1600×900 对照中框内 67 处轴线干扰已消除，框外保留。旧样式不自动重写，命中仍受 Alpha、遮罩和裁剪约束。布局未求解时明确标出。 |
| Canvas Renderer 与遮罩 | Image、Raw Image 和 Text 的检查器可切换 Cull Transparent Mesh 和 Maskable。全透明顶点可省略颜色绘制。关闭 Maskable 可让本图形越过祖先遮罩，同时保留后代裁剪。支持撤销、复制和逐项预制体还原。 | MSCENE91 保存显式设置。旧场景缺省两项开启。剔除不扫描纹理像素，也不改变射线命中、视口与文字自身溢出。画布 Image 尚无独立 UI 材质槽或模板测试参数。 |
| 矩形缩放、换父级与缩略图 | 非根 Canvas 图形支持双轴和等比联动缩放、负值镜像、动画键和预制体覆盖。缩放后的手柄、吸附、枢轴及 Project 预览共用几何，换父级和预制体重建保留可表达的世界姿态。 | 单轴归零会提示折叠，等比联动拒绝归零。遇到不可逆变换或需要剪切的重挂时保留原层级。旧场景已存的非单位平面缩放会生效。 |
| 九宫格中心和文字渐变 | 图片 Sliced／Tiled 可关闭中心填充，调节像素密度后边框、遮罩和透明度命中同步。文字可设置横纵渐变与富文本颜色覆盖，保留链接、装饰和透明度。支持 Undo、复制、场景归档和 Prefab 逐字段还原。字体集合支持选面、预览和应用。 | MSCENE92 保留旧图文默认行为。文字渐变不作用于输入框专用排版及行内精灵。Render Texture 维持单矩形。默认矩形射线区域不按透明像素裁剪。 |
| Canvas 缩放与字形 | Scale With Screen Size 支持按宽高匹配、Expand 和 Shrink。文档预览和运行时共用求解逻辑。按正交投影的像素密度放大字形，实测 1.25 和 2 倍下占位文字边缘更清晰，1 倍和 Game 画面逐像素一致。 | 密度上限 2 倍，额外字形页按需分配，最多 16 MiB，耗尽时回退。未覆盖透视放大和多屏 DPI。 |
| Canvas 文字 | 粗斜体、下划线、删除线、0–128 逻辑像素字距参与排版。可在 1–512 范围内指定自动字号上下限。已覆盖富文本、内联图标、换行、省略和链接命中。 | 旧版默认关闭自动字号。达到下限沿用原溢出策略。装饰按组件设置，未引入行内 U/S 标签。绑定内容不直接改写，输入框使用编辑专用排版。Text (UI) 暂不支持 TMP 字体资产、独立 RTL 编辑器、词距或段距设置。 |
| Inspector 文字编辑 | Text 和 InputField 初始值可按实际字形定位、拖选、复制、剪切和粘贴。支持 Shift+Enter、中文预编辑、失焦提交、Esc 取消和一次撤销。拒绝的输入保留原选区，密码不写入剪贴板。 | 纯文本可超过 4,096 字。初始值遵从运行时行数、内容和长度限制。过期、锁定、提交失败均保留草稿。中文输入用合成事件回放，尚未逐个核对桌面输入法候选窗。 |
| InputField 编辑与事件 | 可编辑光标宽度（1–5 px）、颜色、闪烁间隔及选区颜色。间隔为 0 时常亮。已验证 1.5 倍缩放下的遮罩、长文本滚动及输入法定位。多行输入跟随插入点和预编辑。On End Edit 与 On Submit 分开绑定，覆盖确认、取消、Tab 和失焦。MSCENE87 起保存结束编辑事件，读 86 时保留旧 Submit。旧版 RON 缺省聚焦颜色可回读。 | MSCENE93 保存光标宽度，读旧档时默认 2 px。新版二进制场景需配套更新 Editor 和 Player。每项事件仅一个操作。重名文本目标跳过镜像写入，密码内容隐藏。输入法使用合成事件，未实测系统候选窗。Rust 的 set_input_focus 和 end_nav_editing 需要可变 World。 |
| 文字布局缓存 | 编辑器和 Canvas 各自最多缓存 4096 项。220 页混合文字压力对照中，每页处理 P95 从 11.35 降至 4.33 ms，三张对照图一致。 | 该次优化未观察到整窗加速，CPU 中位数 29.81→29.97 ms，P95 34.26→43.47 ms。后续整窗优化另行测量。 |
| Canvas 事件和选取 | 拖放诊断可添加 Image 或启用已有图片和文字的 Raycast Target。宿主或上级停用、目标图形锁定时不覆盖已有图片。Event Trigger 可点击或回车添加并撤销，监听器重新校验绑定。列表行重名时阻止写错目标，旧档遇歧义保留原文。无屏幕相机时 Overlay 仍可接收点击。同帧键盘松开和手柄确认只触发一次。 | Windows Debug 回放覆盖虚拟列表 85,671 次布局与命中检查。未测试所有外接手柄和多显示器。 |

### 视图、光照和渲染

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 相机与 Game | 可预览指定 3D 相机并切回自动输出，已测 66 台同名相机的分组和末页。Game 与 Canvas 按相同的左上包含、右下排除规则映射像素，已捕获的拖动可移出画面。Stats 显示网格、2D、Canvas、灯光及音频。隐藏根画布可按原因定位，停止播放后恢复原标签及编辑相机。主显示器的面板按钮与菜单分别校验。Stats 拦截面板内点击。结束文本编辑后 Esc 可分步释放 Game 捕获。重获焦点时清零相对位移，失焦后释放输入。 | 单边 64–4096 且总像素不超过 8,294,400，还受设备限制。缺相机只在编辑态允许补建。未提供多显示器分路输出。暂停时 Esc 可释放输入。 |
| Game 布局 | 保存或载入自定义布局时同步 Game 比例、上次自定义分辨率、Stats、Gizmos、静音和播放时最大化。重新启动后同步实际画面和音频资源。窄窗口保留静音、Stats、Gizmos 和画布操作。 | 兼容仅含停靠树的旧文件。无效分辨率回退 Free Aspect，不保存播放现场。 |
| 相机叠加层与像素相机 | Inspector 可逐行上移、下移、拖动和移除叠加相机。切换对象、播放或排列表变化时旧行不再写入。向基底或叠加相机粘贴参数时拒绝无效正交尺寸与裁剪范围，保留原栈及遮罩。参考宽高与 PPU 的无效输入会保留草稿，有效输入同步更新 Game 投影。核对跟随参数、约束拖动、光源创建、点光高度与衰减输入。 | 像素相机需满足正交、纯色和无 3D 绘制等条件。点光字段与传递到渲染的参数已验证，具体光照效果另测。 |
| Depth 视图 | 按相机前轴距离显示深度，透视和正交下 2、10、20 个场景单位的输出分别约为 71、128、191 级灰度。雾、曝光和泛光不干扰深度。 | 固定曲线，未提供自定义量程。非深度写入玻璃及透明裁剪孔显示后方深度。 |
| Lighting 与 Quality | 方向、点、聚光分开操作。三维灯光按 RGB 取色，主灯切换后旧行与旧取色器不再改写新灯。点光 Inspector 解释实际阴影槽及拒绝原因，关闭太阳投影后局部光源仍有阴影。Scene 和 Game 独立统计 2D 光照。运行时使用画质选项指定的材质采样器。近边宽角漏光已修复。 | 已测太阳深度、预览隔离和长列表。点光为向下投影，分到槽位不保证画面能见阴影。未绘制视图不报伪数据。预览设置按项目保存，有独立历史，不写入玩家场景。 |
| 静态模型和材质 | 静态及蒙皮 glTF 使用单材质与 UV0 基础贴图，重选时复核来源及 GUID。上传顶点空间不足会保留原网格和历史。切换对象后旧 Shader 和阴影菜单不写入新对象，失焦取消未提交的 UV 拖动。Mesh Filter 按可选模型分页，窄窗或列表缩短后自动调整，键盘可翻页和选择。LOD Group 支持 Tab 提交、撤销、重置和移除。右键创建对象的落点已对照两层 LOD 与两个蒙皮姿势。渲染开关、Blinn、贴图槽和 UV 可撤销。`.mmat.ron` 支持拖放，带贴图的 `.mmat` 用 Apply Factors Only 仅替换参数，保留原贴图、UV 和引用。Base Map 和 Normal Map 支持按项目路径搜索及场景筛选。 | 多图元按整模型恢复。支持内嵌或模型目录下的 PNG/JPEG。多材质合并会警告并显示中性材质。只处理受支持的 PBR、Toon 和 Unlit 常量。旧场景缺失来源时不推测 GPU 槽位。 |
| 网格贴图与场景存取 | Base Map 与 Normal Map 保存项目相对路径和可用 GUID。编辑、撤销、整材质粘贴、Prefab 覆盖、移动和恢复按通道处理。编辑器后台解码并按帧上传，Windows Player 在替换与叠加场景前预检。自 MSCENE89 起保存对应字段，已验证三份旧二进制加载回写。跨进程重开和带同名干扰图的移动测试中，编辑器与 Player 的五组 PNG 字节一致。 | 支持 PNG、JPEG、WebP，单图上限 32 MiB、8192 边长与 16777216 像素。GUID 缺失或冲突不按同名图替代。缺图时编辑器警告并保留可用通道，Player 报错。仅有旧图层号的场景不能还原未知来源，旧编辑器不能直接读取新格式。 |
| 粒子、拖尾和着色器 | 粒子预览与碰撞面板跟随锁定对象。2D 拖尾可预览 24 点样式和重置，支持实例覆盖、撤销与重开。可编译受限 WGSL 的 `fs_custom` 片元，失败保留上次预览。2D 发射器有速度限制和阻尼拖动预览，整次可撤销。独立 3D 发射器可从 GameObject 新建和复位。 | WGSL 限 16 KiB，不接入场景 PBR。粒子由 CPU 保持模拟状态。可选 GPU 预览在 RTX 3050 上实测单发射器 9 次计算调度，Scene 与 Game 共用间接绘制结果，遇到不支持的相机栈等条件回退。 |
| 拖尾与阴影 | 同帧重挂不会遗留拖尾。点光和方向光的指示跟随选择与方向，Game 受 Gizmos 控制。法线、高度、凹角开口与纹理枢轴已有离屏检查。 | 聚光锥仅在 Scene 显示。拖尾 TR-01 至 TR-07 的 14 项双端对照通过，TR-08 的两种重挂顺序和旧场景读取通过，缺少规定哈希的旧程序及基准帧，历史图像比较未通过。 |

### 动画、物理和工具

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| Timeline 与 Animator | 实体位移、旋转、缩放轨道及 Animator 状态、参数、转场可随场景保存。预览不覆盖作者姿势，自动录制和变换共用一次撤销。动作撤销和切换时复核目标。Prefab 刷新和重加动画能保留本地曲线和控制器。固定步长变化时保持动画和混合时间。录制锁定宿主时可写入子 Image 填充曲线，取消不改场景。 | 旧版两种 MSCENE80 布局可回读。旧对象动画嵌入场景，导出另建副本。2D 动画文档优先。未实现通用多片段重叠、裁剪、音频及激活轨编排。 |
| 动画编辑与退出保护 | 事件文本按剪辑和事件归属保存。切换轨道或搜索时自动提交有效值，无效时间可回访，同帧重排、移动和删除不串到其他事件。按控制器和唯一状态找回未应用的 1D、2D 混合树及未完成子项。可回访或明确放弃，场景切换及退出时提示。 | 覆盖筛掉的轨道和事件需确认。外部改动、歧义名称、失效或受锁目标会阻止覆盖。草稿仅保留至当前会话结束，无法在崩溃后恢复。 |
| 物理与导航 | Tilemap Collider 2D 支持添加、编辑、覆写和移除。启停及切回矩形后已核对碰撞几何和物理射线命中。3D Collider 可绑定共享 `.physmat.ron`，缺失时使用内联值。导航烘焙有版本控制，绑定、清除和移除可撤销。区域力面板通过 Tab、Shift+Tab、逐步撤销及只读回放。3D 刚体可读速度、质量和休眠状态。播放时显示剩余路径与 Link 方向。 | Rapier 使用动态摩擦系数，不单独模拟静摩擦。导航已测窄面板和四种失败恢复，撤销绑定不删除网格文件，损坏文件显式修复时保留 GUID。尚无完整多人群动态避让和障碍雕刻编辑入口。 |
| 2D 物理材质 | Project 三处菜单创建 `.pmat2d.ron` 及侧车。Inspector 支持摩擦、弹性、两侧合成预览、独立历史和外部改动保护。Collider 及 Tilemap 支持搜索、拖放、重绑、清除和 Play 临时覆盖。绑定与清空可撤销和按 Prefab 字段还原，播放使用独立快照。Windows 回放覆盖复合碰撞 11 项、多边形 7 项。 | MSCENE90 起保留普通与瓦片碰撞体绑定，已回读 88、89。实测斜坡摩擦、弹性、合成优先级和接触唤醒。三种目标检查构建引用和 MEPMAT01 载荷，破损及重复身份不以同路径代替。 |
| 音频与混音 | 导入预览在后台进行，快速重选舍弃旧结果。音频选择器复用索引，检查失效行及重复 GUID。添加组件可在无音频宿主时撤销。锁定的音源不再响应旧图标，半径拖动期间锁定会回滚预览。Mixer 支持冲突保护。200 px 窄栏可用键盘添加、切换和试听快照，编辑态按 Esc 或取消按钮恢复所选快照的最新增益，保留试听音源。数值输入拒绝无效草稿。更换输出组时保留播放位置。 | 未导入的 WAV、OGG 可供检查，导入后才可绑定。音高范围 0.05–4，场景值为单精度。实测宿主通知与单步配对，未验证多设备切换和实听。 |
| 脚本和 Console | 脚本错误暂停会冻结粒子、暂停音频并释放游戏输入。双击诊断可定位对象和槽位。播放、启动构建和脚本重载可分别配置清空旧日志。日志淘汰保留仍有效的选择。点击旧日志行或旧详情按钮时复核消息序号，避免定位到替代消息。检查了最大化焦点、源码路径、重载状态与重试。脚本实体引用可从层级拖入，过期或上锁后拒绝写入。新建 TypeScript 引用工程 SDK 并保留已有声明。 | 仅在已接入的本地路径自动清空旧日志。未提供远程日志源和已淘汰日志的永久检索。未实测外部 IDE。通过 tsserver 及 TypeScript 6.0.3 验证声明。调试心跳已测，非 Windows 宿主、窗口最小化和重连仍待覆盖。 |
| 输入动作 | Input Actions 核对原始字节、按字段写回并重新读取验证，保留未知数据。外部改写、删除或损坏时保留草稿。检测按键冲突，换键保存重开后可触发 Jump。关闭、切工程和退出时检查未提交的改动。 | 不能无损更新的列表拒绝写入。首写依赖硬链接，外部非协作写入仍有最后检查和替换之间的竞争窗口。 |
| 外部修改与 Tile | 音频、精灵、Tile 与图集保存前复核源文件或元数据，冲突保留草稿。Revert 音频会重读设置。静态和动画 Tile 共用法线强度编辑，撤销与重做复核原数据。Scene 可暂停、继续和复位瓦片动画。仅改元数据中的分片时，Rule Tile 也会更新 GPU 显示。播放时点击禁用的刷新索引按钮不会切换焦点或资产。关闭调色板后仍能绘制，改变网格布局时需确认，整笔可撤销。 | 音频源文件核对身份、大小和时间戳，音频元数据另校验内容。图集新建成对发布，缺少跨进程排他锁和崩溃原子性。 |
| Profiler 与网格诊断 | CPU 面板记录六个主线程重绘阶段的实际耗时，包括 Project、布局、绘制和场景准备。高度不足 176 px 时可切换时间线和明细，避免 CPU 记录无处显示。GPU 按目标记录历史和在途帧。Overdraw 按片元覆盖分色。Lit 主颜色通道跳过完全被不透明内置立方体覆盖的网格。Esc 优先关闭弹窗和恢复实时跟随，帧调试器聚焦时 F5 单次捕获。 | Windows Vulkan 离屏只有四段 CPU 计时，不含窗口呈现。无完整跨线程系统调用树或 GC 数据。Overdraw 不含 UI 和粒子。保守遮挡用例绘制从 3 次降到 2 次，像素与阴影不变。 |
| 编辑器布局与绘制 | 编辑器复用最多三种 UI 树结构，超过 4096 节点单次求解。相同滚动场景中，CPU 至提交 P95 由 34.01 降至 24.75 ms，加入渲染目标复用后为 21.56 ms。三个关键帧 PNG 一致。 | Windows Debug、RTX 3050、1600×900、1,200 张 PNG、221 帧。预热后临时目标与泛光纹理新建次数 3978→221→0。闲置目标最多 12 个共 32 MiB，另有最多 8 MiB 泛光，按需保留 64 MiB 活动大阴影。 |
| 项目设置、命名层与本地聊天 | 短窗口可切换设置页。网格吸附、视场和双场景 2D 重力接入编辑与运行。自定义标签和层保存在 ProjectSettings/TagManager.ron。AI Chat 支持选择保存至 Library/EditorChat，附件按会话定位，清空和停存分别确认。 | 支持 64 个自定义标签，层号 9–31，名称最多 32 字符。聊天默认不保存，开启后本地记录已发送文本与附件名，最大 4 MiB，不存草稿。内置规划器不读取文件内容。 |
| 原生 Dock 窗口 | 把标签拖出编辑器客户区，或在标签菜单选 “Float Window”。浮窗能独立移动、缩放、最小化，支持跨窗合组、拖回停靠、右键 “Dock Window to Main” 或系统关闭归位。窗口关闭会保留标签，主动关闭标签时仍执行草稿保护。保存布局会记录桌面位置和客户区尺寸，兼容原来只有相对坐标的布局。 | Windows 原生 Debug 验证了 Scene、Game、Hierarchy、Project、两个同时存在的浮窗和布局重启。跨显示器负坐标做了逻辑测试。未实机覆盖混合 DPI、多显示器、非 Windows 及脚本断点暂停期间的副窗交互。离屏回放保留内嵌浮窗模式。 |
| 内置助手 | Ask 和 Plan 只读，Edit 和 Agent 改动场景前提示确认，可中止并保留输入草稿。 | 使用本地规划器，未验证外部模型推理。已执行的修改保留在历史。 |

### 构建与发布

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 构建列表和 Player | RON 和二进制场景均可加入、重绑和排序。Windows 构建按钮通过本机 CLI 打包至新目录，发布前检查脚本、场景、预制体和导入设置变动。实测两个启用场景的顺序、停用项排除及 480×270 画面。开启 Clear on Build 后，取消选目录和未保存拦截时保留旧日志，启动 CLI 后才清理。场景损坏会保留新诊断，修复后可重试。 | Windows 构建需要匹配的 CLI 和 Player。无法检测两次复核之间被完整还原的外部更改。场景快照与依赖检查不提供跨进程写锁。 |
| Build Settings 诊断 | Build Settings 和 Console 分开显示 CLI 错误码与操作提示。短窗口可滚动，窄窗折行，标题栏可复制日志路径。实测 360 px 宽度和长中文路径。Android 摘要分别统计场景数、包内资产和烘焙纹理。 | 需与支持错误记录的 CLI 配套。异常退出、无对应记录时显示通用排查提示，原始工具诊断保存在完整日志。 |
| 跨平台纹理载荷 | 按启用的场景和展开后的 Prefab 收集贴图、侧车和哈希。缺失、重复 GUID、预检后替换或与包内其他文件冲突时中止。Windows 独立包三种场景路径与源工程同像素。Edge WebGPU 实际加载 WASM 包并渲染底色及法线。 | 640×360 的三组 Web 包在浏览器后端加载完成。相对无贴图的基线，只加底色后 2,840 像素变化，再加法线后 2,670 像素变化。未覆盖其他浏览器、硬件和全部场景。 |
| Android 工具链和打包 | Windows 下按 ABI 设置 QuickJS 所需的 NDK 目标、API 26 和头文件。预检与编译共用宿主 LLVM 和 NDK 的 DLL 搜索路径。缺库时在生成 Gradle 工程前返回 4。通过 editor-build 生成 ARM64 Debug APK，核对 2 个启用场景、15 项资产、v1 与 v2 签名、16 KiB 对齐。 | 隔离缓存，需 SDK 35、NDK r27c、Gradle 8.10.2、AGP 8.7.2 与宿主 libclang。实测 `LIBCLANG_PATH` 指向 NDK 29 的宿主 DLL，目标仍用 r27c。AGP 元数据有 v1 签名警告。x86_64 只复核参数，本次未装机或测发布签名。 |
| Windows Hub | Windows 离线发布 21 项检查通过，涵盖四个模板、创建、导入、重启和中断恢复。后台核对默认场景，点击前再次校验。新项目定位到选中行，刷新保留滚动。目录短暂占用限时重试，替换后不误删。 | 仅测本机卷。未验证网络共享卷、远程更新和真实设备的文件占用。 |

### 组件 Inspector 与 Canvas 交互（`hub_32826711`）

截至 2026-12-24，编辑器交互更新至 `a9eca15b`。下表汇总各专项在对应候选上的实测结果，未做整版联合验收。查看[验证范围与原始记录](testing-batches.md)。

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 组件布局与状态 | 组件标题高 28 px，分组高 24 px，长标题可换为两行，高 40 px。窄栏按可用宽度将标签、轴值、引用和按钮分行。粉色表示焦点、选中与滑条进度，蓝色标记 Prefab 覆盖。单击滑杆圆柄保留原值，水平拖动或点击轨道可调值。勾选框区分开启、关闭、混合与只读。 | Windows Debug。核心 44 组、扩展 20 组和 Canvas 多选与预制体 10 组各检查 200、320、440 px 三档布局，另查添加组件菜单、150% 缩放下的网格面板和聚光灯面板的中文预编辑。未与 Unity 或 Cocos PinK 逐像素比对。[共享控件](../crates/me-editor/src/insp_widgets.rs) · [样式](../crates/me-editor/src/inspector_style.rs) |
| 实体组件 Inspector | 支持固定选区、搜索添加缺失组件、复制与粘贴组件、重置和移除。多选时显示公共属性，混合值用横线标识。可精确输入或拖动单轴，按对象保留比例和未改通道。Transform 锁定比例时，缩放保留各轴的相对正负号。部分轴为零时不能从零轴联动，三轴全为零时可同时恢复。覆盖 Transform、Rect Transform、渲染、材质、灯光、相机、物理、音频和动画。可批量指定材质与贴图、音频、Timeline 和 Animator 资产。删除活动对象后，层级和固定选区各自保留仍存在的对象。 | Windows Debug。实测输入、批量撤销、取消、锁定和三档宽度离屏布局。各组件可编辑字段仍有差异。[交互](../crates/me-editor/src/inspector_multi.rs) · [验证范围](testing-batches.md) |
| 2D 与 Canvas 多选 | 支持 Sprite、Image 填充与透明度命中、Text 字体栈、Button 单击事件、Canvas Group 透明度与交互开关、Raw Image 纹理、着色和 UV 矩形。混合颜色可单独调整 HSV 通道。一次撤销可恢复每个对象的原值。 | Windows Debug。验证了混合值、无效 UV、资源失效和拖动中切换选区。固定 Inspector 与顶部 Component 菜单分别使用固定对象和层级选区。 |
| Canvas 与 Canvas Scaler | 可批量增删组件、复制粘贴设置、切换渲染模式、拖入相机、调整排序、像素吸附和导航。支持按屏幕尺寸缩放与固定像素尺寸。自动分配首选控件时，各画布按层级选取自己的可聚焦子控件。任一画布没有可用目标时，整组保持原值。 | Windows Debug。粘贴保留各目标的相机与首选控件绑定。切换模式保留隐藏值。世界空间不使用缩放器与像素吸附。验证了锁定选区、批量撤销、保存重开以及 200、320、440 像素下的单选和多选布局。 |
| Canvas 像素吸附与 Raw Image | 编辑器与 Player 使用相同的绘制边界、裁剪和点击判定。旧纹理的 `.meta` 省略 `max_size` 时读取默认值 4096，保留原 GUID、颜色空间和 mip 设置。像素吸附示例的 Windows 包包含主场景、默认开启、显式关闭及无画布四个场景。 | Windows Debug。640×360 和 480×270 下，两端共有的 34 帧和 82 次点击记录逐项一致。编辑器另验 8 项撤销与重做。相机空间、世界空间和 Scene 预览与历史版 `c7eefdd` 的 20 帧逐像素一致，点击与投影记录相同。 |
| Canvas 标准控件 | 可批量添加、复制、粘贴、重置和移除 Slider、Scrollbar、Toggle、Toggle Group、Dropdown。可编辑滑杆量程和方向、滚动条轴向、互斥开关、下拉值和占位文字。多选可增删、排序下拉选项，修改图标和本地化键。Slider、Toggle 和 Dropdown 支持按类型编辑值变化事件及各五种状态色，Toggle 支持开关两组共十个图片槽。 | Windows Debug。粘贴保留各自的子节点引用，关联修改可一次撤销。绑定 Scroll Rect 的滚动条进度与大小只读。下拉列表只编辑共有行，保留较长列表的尾部。回调类型不同时需先统一类型。互斥冲突显示原因，涉及锁定对象时整体取消。 |
| 遮罩与图形效果 | Mask 支持多选切换启用、显示遮罩图形和调整透明度阈值。Rect Mask 2D 可批量修改四边补距和双轴柔化。Shadow 与 Outline 可批量修改颜色通道、阴影偏移和描边宽度。支持组件复制、粘贴和整组撤销。 | Windows Debug。验证了混合值、依赖补齐、无效输入和取消预览。单选播放中可临时调整补距，柔化只读。 |
| 滚动与输入 | Scroll Rect 可按每个视口的溢出范围定位内容。Input Field 支持批量修改文本、字符上限、输入类型、状态色、值变化、提交及结束编辑事件。粘贴保留各对象的绑定，修改样式时保留自定义子文本。 | Windows Debug。播放中单选可临时调整滚动位置。停止播放后恢复原值和历史。输入法验证使用合成事件，未验证系统候选窗。 |
| Canvas 预制体 | 可从覆盖列表定位折叠字段，查看标记、右键还原或写回源文件。根画布内嵌的缩放设置与独立 Canvas Scaler 可分别定位、还原和写回。支持 Canvas Group 四个属性、Image 填充方式、起点、填充量和顺时针方向，以及遮罩、图形效果、布局和标准控件的相应字段。 | Windows Debug。双实例验证了撤销、锁定保护、写回后重开及保留另一实例的覆盖与源文件 GUID。嵌套父资源与变体还原缩放设置后保留排序覆盖，子资源与基资源内容未变。Image 填充在 200、259、260、320、440 像素宽度下通过输入及还原检查。原生 Shift 拖动和 Alt+Tab 切换待验收。 |
| Canvas 自动布局 | Layout Element、水平、垂直和网格布局组、Content Size Fitter 与 Aspect Ratio Fitter 可批量编辑公共属性。切换布局时保留每个对象的设置。支持混合值、约束数量、宽高比校验、依赖补齐和整组撤销。 | Windows Debug。烘焙与对象诊断保留在单选。验证了固定目标、取消预览和停止播放后的恢复。自动布局、内容适配、宽高比创作及控件回放通过。 |

### 其他专项结果

| 能力 | 已确认的结果 | 验证边界 |
| --- | --- | --- |
| 项目场景与运行切换 | 构建设置和项目设置共用可撤销的场景列表，支持排序、启用、撤销、重连和启动预检。切换失败时保留原场景。保存时将上一次清单备份到 `tmp/docs-artifacts/builds/meproject.ron.bak`；`origin/rewrite/v2` 记录保留外围注释、未知字段并拒绝无法安全保留的扩展或外部改写，`hub_32826711` 阶段验证记录重写清单不保留注释和未知字段。 | Windows Debug 场景列表 16/16。 |
| 2D 排序与物理 | 排序组覆盖层级编辑、脚本和旧场景读取。单向平台支持从下方穿过和从上方落地。 | 排序组 7/7，单向平台 12/12。Windows 无窗口验证。 |
| GPU 实时分析 | Editor 与 Player 接入 GPU 计时，16 槽异步时间戳环与版本缓存历史。RX 6800 XT／Vulkan 上，64 次读回全部收到信号，63 帧有非零时间戳；Release `--benchmark-overhead` 7/7 全部通过（稳态丢帧 0/1500、直接 CPU P50 20.3 μs / P95 35.7 μs、稳态分配 0）。帧调试捕获与恢复、计算通道和禁用模式通过离屏验证。 | Windows x64 Debug／Release 定向与门禁实测。全零计数按异常处理，未覆盖非 Windows 平台。 |
| Canvas 图文混排 | 两档分辨率下，编辑器和播放器各通过 50 项，50 对画面逐像素一致。文本链接两端各通过 20 项。 | Windows 冻结版本，覆盖资源替换、链接命中和事件顺序。 |
| 音频与动画编辑 | 压缩器的 6 组操作通过。动画分层面板在 200、381、409 像素宽度下均可切层、调权重和撤销。 | Release 编辑器回放，覆盖窄栏和键盘操作。 |
| 2D 物理 | 复合碰撞体通过 11 个场景，覆盖跨接缝、孔洞、离散区域和碰撞事件。区域效应器通过 13 项编辑器测试。 | 固定步和无窗口测试。复合碰撞体仍需正式双端回放。 |
| 2D 粒子拖尾 | 编辑器源场景与播放器打包场景的 95 个检查点一致。旧场景默认不产生拖尾。 | Debug 定向验证。Release 画面对照和遮挡效果待验收。 |
| 静态网格细节层级 | 12 项渲染测试和 5 项存档测试通过。新版本能读取旧版 MSCENE41 场景。 | 离屏绘制和存档兼容性测试。 |

## 分模块能力清单

**历史盘点基线** `rewrite/v2@dff1be3d46c21e042c8cf94fb0b6a47567439b45`。更新后的能力及适用范围见[交付结果](#交付结果)。本文沿用原路线图 §2 的 01～12 编号，按使用顺序先列 Canvas／2D。原路线图保留立项时的状态。[原路线图](designs/unity-capability-roadmap.md#2-unity-6-能力对标全景矩阵) · [批次台账](testing-batches.md)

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
| 06 Canvas Inspector | 手动布局的 Rect Transform 并排编辑位置／尺寸或边距，可展开锚点。Image 显示源图预览，Text 分组编辑字体、对齐和溢出，InputField 显示文本对象名。Image 和 Sprite Renderer 可搜索项目或场景引用的精灵与切片。常用 UI 颜色支持 HSV、RGBA、十六进制、预设色与系统 IME 输入。共享组件标题、正文和数值输入底色分别为 `#353537`、`#252526` 和 `#1A1A1B`。 | Windows Editor **部分**。核心、扩展与 Canvas 离屏回放通过，验证切片绑定、清空与撤销、颜色拖动合并、IME 预编辑下划线与非法输入。屏幕取色、跨屏动态 DPI 切换与完整 TMP 排版仍待验。[交互用例](../crates/me-editor/src/inspector_shared_controls_tests.rs) · [扩展矩阵](../crates/me-editor/src/headless_canvas/component_inspectors_extended.rs) |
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
| 12 原生编辑器浏览与检索 | [Project](../crates/me-editor/src/project_panel.rs) 支持拖动分栏、双击复位、Esc 取消、搜索、收藏、虚拟化网格和独立 Inspector 预览。Hierarchy 支持组件组合筛选，Console 可从可见详情复制。 | Windows Debug 已验证分栏、滚动、重开目录和变更失效。测量范围见[启动与 Project](#启动与-project)。超出解码预算或格式不支持的内容回退为图标及诊断。详见[批次台账](testing-batches.md)。 |
| 12 场景和资源变更保护 | 新建、切换场景、切换原生项目或退出时可处理未保存场景。在 Project 删除时确认后成对移入 `Library/ProjectTrash`，可从 Assets 恢复最近一次删除。按 GUID／路径／切片定位当前场景的资产引用并重新检查失效引用。 | Windows Editor 已验证保存冲突、回收与恢复。清理 Library 会移除回收记录，恢复不覆盖现有文件。项目级查询另查已保存文件中的静态依赖，无法覆盖动态路径。见[批次台账](testing-batches.md) E04～E06。 |
| 12 拖动、源码打开与内置助手 | 场景变换拖动记录起始对象，取消时保留独立外部编辑。Project 用文本编辑器打开源码，右键可单独附加文件到 AI Chat。复制路径写系统剪贴板。原生助手标明内置规划器，按场景事务判断修改状态。 | Windows Editor 已验证拖动取消、菜单路由和本地会话。外部编辑器窗口待实测。源码编辑优先使用 VS Code，Windows 回退到编辑关联或记事本。外部模型没有接入原生执行链。见[批次台账](testing-batches.md) E07～E09。 |
| 12 Inspector 锁定与 Canvas 控件 | Transform 数值、拖动、重置和粘贴绑定到 Inspector 显示的实体。Rect Transform 提供 16 个锚点预设，普通点击保持原矩形，Shift 同步枢轴，Alt 对齐并重置偏移。Image 的 Set Native Size 支持 Simple／Filled、精灵切片与 Render Texture。密码框不再将初始值同步到绑定 Text，恢复或保存时清除可识别的旧同值副本。 | Windows Editor 已验证对象锁、锚点、输入初始值和失效目标。密码字段仍保存初始值。已断开的历史副本无法由绑定识别。焦点色按显式值参与渲染，新建字段沿用原先实际显示的浅色。见[批次台账](testing-batches.md) E10～E13。 |
| 12 编辑器工作区和输入 | Scene 与 Hierarchy 支持多选、层级剪贴板、创建父级、调整顺序和保持世界姿态。F 聚焦选区，Gizmo 支持 Pivot／Center、吸附和批量撤销。另有停靠面板、Game、Project 和 Inspector，全管线接入窗口 `scale_factor` 高 DPI 缩放、全量 `FocusedInput`／拾色器系统 IME 候选框锚定与预编辑下划线、单 Pass UI 合成、按需延迟扫描与事件驱动空闲休眠（默认 Fifo，`MEGINE_UNCAP_FPS=1` 可解限）。Input Actions 支持键鼠映射、运行态重绑和焦点归属，入口为 Window > General > Input Actions。 | Editor／Player **部分**。输入 F01～F18 见 `task_19520129`，宽窗与重绑反馈见 `task_2d90962b`。Windows x64 Release 原生 Win32 实窗（150% / 144 DPI、`2400×1350` 交换链，RX 6800 XT）完成 8/8 交互验收与空闲功耗验证（编辑态静止 CPU 0.39%–0.78% 单核 / 整机 0.02%–0.04%）；Release 1440p `--verify-m3` 达 437.1 FPS（2.288 ms），10k Play 快照／恢复 6.59 ms／5.21 ms（相对 709.8／655.5 ms 提速 108x／126x），Editor／Player 启动中位数 1616.7 ms／1222.8 ms；跨屏动态 DPI 切换、系统原生候选窗跨进程实测及非 Windows 平台仍待验。[高 DPI 渲染](../crates/me-ui/src/paint.rs) · [IME 锚定](../crates/me-editor/src/game_input/anchor.rs) · [输入面板](../crates/me-editor/src/input_actions_panel.rs) · [台账](testing-batches.md) |
| 08 脚本创作与调试 | JS／TS 资产创建、脚本组件多槽、生命周期与字段绑定；QuickJS、DAP 断点、变量和 TypeScript 源码定位。Project Create、Inspector 槽及 Edit > Script Debugger。 | Windows Editor／Player 运行，Editor 调试 **部分**。脚本组件和双端生命周期见 `task_db13cd39`，断点与源码定位见 `task_fd2cf63a`；浏览器／Android 脚本能力按已验载荷列于发布，完整调试宿主矩阵缺回执。[资产创建](../crates/me-editor/src/context_menus.rs) · [调试菜单](../crates/me-editor/src/menus.rs) · [台账](testing-batches.md) |
| 08 Play 脚本热重载 | 依赖分组、候选 VM、原子换代、失败回滚、源码定位与调试连接。Editor Play 导入变更，离屏探针 `headless_script_hot_reload`。 | Editor **部分**。`task_e5d2b23a` 固定 Release 及 D12 修复复验，`task_f86a7a81` 补 HR-02，视觉见 `task_7b760de8`；Player 热换代缺入口及回执。[实现](../crates/me-editor/src/script_hot_reload.rs) · [台账](testing-batches.md) |

## 动画

| 索引与能力 | 基线范围与可达入口 | 宿主、验收与证据 |
| --- | --- | --- |
| 05 Timeline、Animator 和蒙皮 | Timeline／Animation 与 Animator Controller 编辑窗口，2D Sprite／Canvas 动画、Sprite 骨骼和权重、3D GPU 蒙皮；双端运行，2D 骨架可共享与换装。可编辑关键帧、参数、过渡和退出时间，独立预览并保存动画资产。Scene 使用当前蒙皮姿态拾取和聚焦。 | Editor／Player **部分**。2D 蒙皮见 `task_156a2747`，3D 双实例 GPU 蒙皮与阴影复验（`scripts/verify-gpu-skinning-3d.py` Release 双端，RX 6800 XT Vulkan）**22/22 全部通过**（Editor 51/51、Player 7/7 含三处阴影采样探针、F0／F30 像素差为 0），已关闭历史 `skin-dual-05` 失败项。第 3 轮换装专项 **签收**，`14c7e3c` 的 SW-05 两档各 18 项及视觉 `task_4c4dcd7d`。[窗口菜单](../crates/me-editor/src/menus.rs) · [GPU 蒙皮](../crates/me-render/src/skinning_3d.rs) · [台账](testing-batches.md) |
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
