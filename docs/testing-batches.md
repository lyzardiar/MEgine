# 批次测试台账

优先阅读[引擎交付结果](implemented-capabilities.md)。本页供复核测试范围、候选版本和未通过项使用。

## 2026-12-13　原生编辑器交互审查

- `E309`、`E310`、`E311` 对应 `c0319fac39..50c657e7f5`（含首尾）。Windows Debug 105 项通过，含四条新增层级鼠标回放和保护路径。证据在本地 `tmp/docs-artifacts/editor-wave2/batch99-*`。

- `E306`、`E307`、`E308` 对应 `68fe9a58ed..854c413c5f`（含首尾）。Windows Debug 首轮 42 项编辑器与 3 项场景集成通过。4 项旧 Prefab 用例确认样例已入库并恢复常规执行。补测发现父草稿返回瞬间快捷键引用了子页按钮，修复后 14 项专项全过，包含上述 4 项。证据在本地 `tmp/docs-artifacts/editor-wave2/batch98-*`。

- `E303`、`E304`、`E305` 对应 `ab10ce798d..5f95ec1ba5`（含首尾）。Windows Debug 初验 121 项通过，调整排队策略后复验 38 项及 4 个 GPU 回放通过。12 与 16 上限同版交替各三轮，普通滚动 CPU P95 中位数分别 18.88 与 19.54 ms，全部 220/221 帧就绪，早期另四轮波动至 25–28 ms。自适应版整窗 P95 18.76 ms，4K 1,682 格 142→107 帧（2.85→2.13 秒）。原生刷新含扫描到整页 76.6/92.3 ms，未提供当前页校验的逐帧回退仍约 1.4 秒。证据在本地 `tmp/docs-artifacts/editor-wave2/batch97-*`。

- `E300`、`E301`、`E302` 对应 `de27858748..bec0d91f2e`（含首尾）。Windows Debug 85 项通过，5 项离屏回放单跑通过。修正图集失效、依赖开销、透明棋盘格的断言后，实测 1,200 图刷新 0 张与 1 张更改分别上传 0 和 1 次，逐帧复验仍需 1.87 和 1.85 秒。RTX 3050 整窗回放 220/221 帧可见格全就绪，CPU P95 18.72 ms，4K 密集 1,682 格冷启 2.85 秒全就绪。证据在本地 `tmp/docs-artifacts/editor-wave2/batch96-*`。

- `E297`、`E298`、`E299` 对应 `4f4931f4a7..87d52babb1`（含首尾）。Windows Debug 68 项通过（退出 0）。瓦片二级来源菜单保留位置、缩页回退、监听器换选、脚本锁定、音频烘焙及 Play 语言恢复均有匹配记录。证据在本地 `tmp/docs-artifacts/editor-wave2/batch95-*`。

- `E294`、`E295`、`E296` 对应 `b5b2a3c901..9ddde93594`（含首尾）。Windows Debug 首轮 49 过 1 失败，按真实分页操作后 10 项复测通过。再运行混合树和时间线 23 项通过（退出 0），新回归在资源行换位和控制器编辑后保持原值与撤销栈。证据在本地 `tmp/docs-artifacts/editor-wave2/batch94-*`。

- `E291`、`E292`、`E293` 对应 `e4a98ddb88..d1873c9d23`（含首尾）。Windows Debug 修正命名子模块路径后 80 项通过（退出 0），包括中文空格路径及失效选择、刷新、取消删除后文件和元数据字节不变、Console 和 Animator 右键、快捷键、预制体和视口提交。证据在本地 `tmp/docs-artifacts/editor-wave2/batch93-*`。

- `E288`、`E289`、`E290` 对应 `3adea31ba3..cbe194de18`（含首尾）。Windows Debug 首次 80 项通过、两项排序前提错误，修正排序后 25 项复测通过。单跑 4K 贴图压力通过，242 次选择对应 2 请求、1 发布。额外 RuleTile Variant 离屏回放发现提示拦截下一格点击，修复后 42 项关联测试、5/5 条离屏路径通过（各退出 0）。证据在本地 `tmp/docs-artifacts/editor-wave2/batch92-*`。

- `E285`、`E286`、`E287` 对应 `918bd7305a..be9b4bf709`（含首尾）。Windows Debug 补齐测试的类型和菜单路径后 192 项通过、1 项失败。修正 Play 期间仍预期编辑标签的断言，顶栏 23 项复测通过（退出 0），与首轮合计 193 个不同用例。证据在本地 `tmp/docs-artifacts/editor-wave2/batch91-*`。

- `E282`、`E283`、`E284` 对应 `f3164aeea1..02a62a668d`（含首尾）。Windows Debug 先修正借用冲突及四处未命中，识别同名按钮冲突，重跑 142 项通过（退出 0）。默认忽略的 2D 灯光合成离屏单测另跑 1 项通过（退出 0）。证据在本地 `tmp/docs-artifacts/editor-wave2/batch90-*`。

- `E279`、`E280`、`E281` 对应 `7ad6832319..3e83ccf58e`（含首尾）。Windows Debug 首轮 125 通过。补齐 3D 物理后复查 141 通过。覆盖 26 条 Project 真实菜单回放、重复组件与固定目标、物理锁定与过期弹层、场景撤销。证据在本地 `tmp/docs-artifacts/editor-wave2/batch89-*`。

- `E276`、`E277`、`E278` 对应 `6119419a1f..99bb54a357`（含首尾）。Windows Debug 182 通过、10 默认跳过，另跑 4 项。1,200 格原生渲染探针切回时无检查器 16 → 1,200、有检查器 0 → 1,200，上传 1,200 → 0。改无关文件前两层归零，修复后 3 次刷新层号保持，换图更新，删除清空。4K 首次齐全 2.81 s。另一整窗滚动回放就绪 220/221 帧，CPU P95 19.63 ms，首屏齐全 609 ms。证据在本地 `tmp/docs-artifacts/editor-wave2/batch88-*`。

- `E273`、`E274`、`E275` 对应 `fa63056896..c2aa4d7137`（含首尾）。Windows Debug 258 通过、11 默认跳过（含两项下一批对照用的独立探针）。验证两种按键释放顺序、取消、失焦、错误导入类型、重复引用、选择器已打开后锁定和中途撤回颜色。证据在本地 `tmp/docs-artifacts/editor-wave2/batch87-*`。

- `E270`、`E271`、`E272` 对应 `02478217dd..0e1f20d9c2`（含首尾）。Windows Debug 首轮两项旧断言失败，复测发现同刻度改写漏检，补测又发现专用 Prefab 面板缺图。修复后 164 通过，9 默认跳过。另测同大小改写 34/50 → 50/50，4K 1682/1682，整窗滚动就绪 220/221 帧，CPU P95 18.90 ms。原生构建成功，按相同位置比对 RON 与 BIN 预览像素一致，见 `ship3b-build.log`、`gallery-*.png`。证据在本地 `tmp/docs-artifacts/editor-wave2/batch86-*`。

- `E267`、`E268`、`E269` 对应 `9e8e15e368..274406df92`（含首尾）。Windows Debug 联测 55 项通过、3 项跳过。另跑一次冷启动工程导出。独立打包首次同名 RON/BIN 被归档冲突检查拒绝，CLI 退出 3。修正对照工程后 7 次进程验证符合预期，原图与 `.meta` 哈希一致，未引用原图和禁用场景未发布。移走包内图时 Player 报具体缺图，退出 1，见 `map-package2/summary.json`。Wasm 初次检查遇到原生 QuickJS 引用，Android 初次检查缺 libclang，均退出 101。隔离原生转换、使用临时工具链和本机 NDK 29 后两目标含测试代码检查通过，原生脚本排序 4 项通过。Rust 1.100.1 真实构建三个 Web 包，Edge 156 WebGPU 均报告 Ready，640×360 底色、法线变化 2840、2670 像素，见 `compare85/result.json`。APK 预检因 NDK 版本不符退出 4，尚未做设备验证。原生回放共 133 个入口，91 直接通过、41 复测通过、1 子进程随拖放覆盖，见 `export/native-runs.tsv`。蒙皮 39 项编辑器检查和 20 项双端检查通过，读屏 13 项含跨端对照通过，未覆盖 SR-05 冻结样本与系统读屏。成功操作均退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch85-*`。

- `E264`、`E265`、`E266` 对应 `59bc98c177..11ffb7660b`（含首尾）。Windows Debug 七包首轮 136 项通过、2 项失败、2 项跳过。修复材质读盘诊断、用规范路径重建切场用例，中间一次编译错误，诊断复现均退出 101。受影响的 4 项复测通过，常规共 138 项通过。另选跑两项专用探针，导出新场景并读取三份实存 `MSCENE88` 文件。首次跨进程探针用了不兼容的统计参数，退出 1，移除该参数后 12 次启动符合预期，均按 640×360 对比。底色和法线分别改变 2839、2673 个像素（通道差大于 5），RON、BIN、改名后原路径放入其他图均零差异。编辑器与 Player 五组图的 SHA-256 一致。联合构建与成功探针退出 0，见 `ship2-build.log`、`map-reopen2/summary.json`。独立打包验证转下一批。证据在本地 `tmp/docs-artifacts/editor-wave2/batch84-*`。

- `E261`、`E262`、`E263` 对应 `47908b2561..6674f6c512`（含首尾）。Windows Debug 首次编译测试模块路径和探针参数不匹配，退出 101。修正后定向 91 项通过，3 项测试选错遍历顺序，7 项跳过。保留第 12 项之后的前提改取实际最后一张，复测 3 项通过。其余 Editor 和 UI 分别 993、89 项通过，27 项跳过。唯一失败的 E40 相机测试复用了旧输出，退出 101。改为隔离目录后连续两次通过。常规合计 1177 项通过，34 项跳过，另选跑其中 3 项离屏检查通过，成功均退出 0。GPU 读回验证浮窗裁切和透明边缘。布局修改前后 1600×900 整窗滚动 1200 张 PNG 均为 220/221 帧全部可见图就绪，CPU 至提交 P95 为 18.82 和 18.83 ms，4 张截图哈希一致。操作系统窗口交互和其余专用探针未在本批执行。前测见 `batch82-prelayout.log`。证据在本地 `tmp/docs-artifacts/editor-wave2/batch83-*`。

- `E258`、`E259`、`E260` 对应 `2750856b5d..1c4c63d4e7`（含首尾）。Windows Debug 首轮 35 项通过、1 项失败、1 项跳过，退出 101。将测试的首选焦点对齐原生场景后，复测 5 项通过，退出 0。仅缺外部 SR-05 冻结样例，双端回放待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch82-*`。

- `E255`、`E256`、`E257` 对应 `a390cec527..8b3e42c9c9`（含首尾）。Windows Debug 首轮 35 过 1 失败，800 像素下长语言组越界，初修后在 200 像素下发现告警按钮过窄（退出 101）。修复后覆盖 468 组配置等 17 项重测通过，退出 0。骨骼校验脚本语法通过。待原生及双端复跑。证据在本地 `tmp/docs-artifacts/editor-wave2/batch81-*`。

- `E252`、`E253`、`E254` 对应 `7d8c58146f..4944f820db`（含首尾）。Windows Debug 61 项编辑器和 4 项场景测试通过，退出 0。8 MiB 元数据下 32 轮操作身份取得及复核共 11.35 ms。完整拖放待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch80-*`。

- `E249`、`E250`、`E251` 对应 `52e4a34fce..5cfd64f1a7`（含首尾）。Windows Debug 定向通过 24 项。另启用大图压力用例通过，均退出 0。阻塞后台读取后 242 次选择合并为 2 个请求，解码及发布各 1 张，保留 RGBA 32 MiB。证据在本地 `tmp/docs-artifacts/editor-wave2/batch79-*`。

- `E246`、`E247`、`E248` 对应 `50bbcae66c..6e7d459da6`（含首尾）。Windows Debug 13 项定向、2 项虚拟相机专项及 2 份 Python 脚本语法检查通过。三程序构建成功（153 秒），快速启动与 Debug 哈希一致。两条虚拟相机原生回放通过，均退出 0。聚光灯与蒙皮回放列入联合复测。另见 `ship-build.log`、`ship-identities.tsv` 和 `runs/supp-retry/summary.tsv`。证据在本地 `tmp/docs-artifacts/editor-wave2/batch78-*`。

- `E243`、`E244`、`E245` 对应 `8a78964dce..8db503f6dd`（含首尾）。Windows Debug 粒子、音频、物理与场景定向测试 31 项通过，退出 0。三组原生回放随下一次构建复测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch77-*`。

- `E240`、`E241`、`E242` 对应 `dcf0c8baff..4266ee2cad`（含首尾）。Windows Debug 两组定向测试分别通过 24 和 26 项。额外启用 4 项默认跳过的 Prefab 界面测试，全通过，退出 0。完整原生回放待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch76-*`。

- `E237`、`E238`、`E239` 对应 `887aafb051..304ca5a539`（含首尾）。Windows Debug 含 `E231` 测试清理。70 项通过，另 1 项离屏 Inspector 通过，退出 0。15 个状态槽、原色、切片矩形和 Git 元数据均通过，`npm run check:asset-meta` 检查 162 个资产，0 缺失。修正样例后旧程序隔离回放 `runs/swap-stage` 退出 0。完整菜单和拖动复跑另测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch75-*`。

- `E234`、`E235`、`E236` 对应 `c1a0418eac..6598319a6a`（含首尾）。Windows Debug 编辑器 15、场景 5、UI 桥接 6 项通过，合计 26 项，退出 0。完整焦点、层级悬停与小视口状态栏回放待新版。证据在本地 `tmp/docs-artifacts/editor-wave2/batch74-*`。

- `E231`、`E232`、`E233` 对应 `d85d60cc9a..b62fb2591a`（含首尾）。Windows Debug 布局、输入和持久化 12 项，另 2 项 GPU 预览通过，退出 0。1600×900、RTX 3050，首屏 427.7 毫秒，220/221 帧全可见项就绪，CPU P95 18.83 毫秒，含提交等待 19.20 毫秒。Sun Temple 重开 144/144 命中磁盘缓存，0 次解码和写入，目录走完约 685 毫秒。图在 `tmp/docs-artifacts/editor-wave2/narrow-scroll-shots/`。其他 GPU 和平台待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch73-*`。

- `E228`、`E229`、`E230` 对应 `159322860e..faa0949c80`（含首尾）。Windows Debug 编辑器 13、UI 桥接 4 项通过，退出 0。完整 Profiler GPU、Sprite IK 与本地化原生回放待新版程序复测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch72-*`。

- `E225`、`E226`、`E227` 对应 `b1e4516f20..3683343f8e`（含首尾）。Windows Debug 首轮 73 项通过，另 8 项运行时集成和 2 项默认跳过的离屏空态验证均通过，合计 83 项，退出 0。原生虚拟列表长滚动首轮 450 秒超时，补进度和复用后待复跑。证据在本地 `tmp/docs-artifacts/editor-wave2/batch71-*`。

- `E222`、`E223`、`E224` 对应 `7f87a1a4f6..867d39381f`（含首尾）。Windows Debug 首测 26 过。扩大测试后非空间脚本对象被拦截，退出 101。拆开编辑锁和空间对象判定后编辑器 41、场景 2 项通过，退出 0。第三方插件待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch70-*`。

- `E219`、`E220`、`E221` 对应 `cd3b7532f6..3f7fcbd7c1`（含首尾）。Windows Debug 编辑器 16、UI 5 项通过，合计 21 项，退出 0。模型实时重导入画面待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch69-*`。

- `E216`、`E217`、`E218` 对应 `8932b37eea..0a698be55f`（含首尾）。Windows Debug 55 项通过，退出 0。包含未保存退出确认、单次事务、刷新次数、跨焦点多选和异常父链。外部应用粘贴待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch68-*`。

- `E213`、`E214`、`E215` 对应 `a281ebed73..a4ef00911d`（含首尾）。Windows Debug 编辑器 20、场景 8、UI 桥接 6 项通过，合计 34 项，退出 0。实机多窗口操作待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch67-*`。

- `E210`、`E211`、`E212` 对应 `c157cb0680..743552c99e`（含首尾）。Windows Debug 编辑器 9、场景 10 项通过。另用离屏 GPU 运行默认跳过的 Event Trigger Inspector，作者场景与长名称均通过，合计 20 项，退出 0。触控硬件待测。截图保存在本地 `tmp/docs-artifacts/task_04451284/`。证据在本地 `tmp/docs-artifacts/editor-wave2/batch66-*`。

- `E207`、`E208`、`E209` 对应 `acd07c0579..ab61e609a1`（含首尾）。Windows Debug 20 项通过，退出 0。保留已占用资产对，检查导入设置撤销和单步播放。网络盘待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch65-*`。

- `E204`、`E205`、`E206` 对应 `052b2841b4..e56262903e`（含首尾）。Windows Debug 首测 13 过、1 失败，退出 101。无音频宿主时错误写入了运行期 clip_id，改为内置音频引用后复测编辑器 26、场景 1 项全部通过，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch64-*`。真机音频播放待测。

- `E201`、`E202`、`E203` 对应 `2f54646062..809d0fc75d`（含首尾）。4K 网格窄图大量可见时旧调度在第 400 帧仍缺 1,010 张，复现退出 101。修复后 22 项通过、1 项独立吞吐检查默认跳过，4K 实测和另 2 项整窗探针均退出 0。RTX 3050 Vulkan 1600×900，1,200 张 160×96 PNG，220/221 帧全部就绪，首屏 417 ms，CPU 至提交 P95 19.21 ms，含等待 19.51 ms。真实 JPEG 回访 144 命中。证据在本地 `tmp/docs-artifacts/editor-wave2/dense-{before,after}.log`、`batch63-integrated.log`、`fair-scroll.log`。

- `E200` 对应 `edd713f05c`。本组提前复验集成失败项，Windows Debug 中 Game 焦点、统计面板的输入边界、画布缩放及隔离工程保存重开 19 项通过，退出 0。对 `ecdaf932d2` 上七个包初跑 2,137 项（2,078 过、25 失败、34 默认跳过，退出 101）的全部 25 个失败项，在 `edd713f05c` 上精确重跑，25/25 通过，退出 0。按用例合并后 2,103 通过、34 默认跳过，未整套重跑，独立 GPU 和原生程序回放另计。证据在本地 `tmp/docs-artifacts/editor-wave2/final-editor-suite.log`、`batch62-*.log` 及 `export/suite-retests.tsv`。

- `E197`、`E198`、`E199` 及 `E196` 补充对应 `648f9d3059..4938ef582b`（含首尾）。初跑 10 过 1 失败，退出 101。区域力修复前两次复现或追踪仍各有一项失败，分别 2、24 项通过，退出 101。修正搜索框残留焦点和菜单分层退出后，受影响的 8 项全过。另测 Prefab 双实例 3 过 1 失败，退出 101。按标题和数值两行分别核对布局及点击，恢复步进按钮宽度，针对性 2 项及原失败项 1 项均退出 0。跨模块初跑尚余 3 项待复验。证据在本地 `tmp/docs-artifacts/editor-wave2/batch61-*`、`ignored-prefab/run-*/result.log`。

- `E194`、`E195`、`E196` 对应 `3e2f050e6b..c9b1808014`（含首尾）。`batch60-integrated` 通过 15 项，退出 0。复验原失败项 8 个，含改为按实际菜单和滚动命中回放的用例。跨模块初跑的 25 项失败中还有 11 项待查。证据在本地 `tmp/docs-artifacts/editor-wave2/batch60-integrated.log` 和 `export/suite-retests.tsv`。

- `E191`、`E192`、`E193` 对应 `04fbdcd2aa..7a4584867b`（含首尾）。Windows Debug 的 `batch59-integrated` 通过 40 项，跳过 2 项独立吞吐探针。`stable-scroll` 另过 2 项，均退出 0。RTX 3050 Vulkan 1600×900，1,200 张 PNG 滚动 216/221 帧可见项全就绪，首屏 428 ms，CPU 至提交 P95 18.53 ms。Sun Temple 144 张 JPEG 首轮全目录 1.40 s，回访 676 ms，144 命中、无重解码。证据在本地 `tmp/docs-artifacts/editor-wave2/` 同名日志及 `stable-scroll-shots/`。这是单机测量，非帧率保证。

- `E188`、`E189`、`E190` 对应 `a58d714d55..fba8e07580`（含首尾）。Windows Debug 31 项通过（0），含原联合回归的资产、场景、渲染共 5 项失败。图集测试改读 catalog.ron，v11 二进制和旧 RON 对照恢复一致。RuleTile 保留精确的两块重建断言，GPU 半强度通道限定 sRGB 187 或 188、Alpha 127 或 128，Editor 和 Player 同设备逐字节一致。证据在本地 `tmp/docs-artifacts/editor-wave2/batch58-integrated.log` 及 `export/suite-retests.tsv`。余下 20 项编辑器失败继续跟进。

- `E185`、`E186`、`E187` 对应 `ff68c06a7b..001e7f173b`（含首尾）。Windows Debug 首编遇到测试文件末尾多余文本（101），修正后 21 项通过（0）。覆盖切场景的草稿保留、Prefabs 动画重新添加与源端移除、剪贴板外部引用回绑。证据在本地 `tmp/docs-artifacts/editor-wave2/batch57-*.{log,txt}`。
- `ecdaf932d2` 七个包联合回归首轮 2,078 项通过、25 项失败、34 项默认跳过（101）。失败分布为编辑器 20、渲染 3、资产与场景各 1。保留原始证据 `tmp/docs-artifacts/editor-wave2/final-editor-suite.{log,txt}`，后续按失败项及其关联路径复测。

- `E182`、`E183`、`E184` 及 `E123` 避让补充对应 `8c19cfe8cf..14b9b37bc7`（含首尾）。Windows Debug 专项 23、GLES 着色器转译 1、整窗滚动 2、文字回放 2 通过（0）。三档图标遮挡像素均由 43 降到 0。RTX 3050 Vulkan、1600×900、1,200 PNG、221 帧，216 帧全可见项就绪，CPU 至提交 P95 19.55 ms，含等待 19.90 ms。回滚 16/16 就绪、零再解码和上传。144 JPEG 初次 1.48 s、再开 0.69 s，后者 144 命中和零写入、零解码。证据在本地 `tmp/docs-artifacts/editor-wave2/batch56-*`、`final-scroll.log` 和 `final-scroll-shots/`。未测交互桌面帧率与真机 GLES。

- `E179`、`E180`、`E181` 对应 `dd6119ed4a..e9f77e2606`（含首尾）。Windows Debug 首轮编译遇到排序命令可见性和测试依赖问题（101）。修复后重跑 24 项全部通过（0）。覆盖组件移动与保存失败、旧布局回读、设备尺寸限制和音频静音，另用两种投影回读 96×96 GPU 像素，切回 Lit 后逐像素一致。证据在本地 `tmp/docs-artifacts/editor-wave2/batch55-*.{log,txt}`。待多窗口和跨设备还原。

- `E175`、`E176`、`E177` 与验证 `E178` 对应 `a45dd47a25..3c35bad652`（含首尾）。Windows Debug 专项 26 项、独立原生回放 5 项、字形对照 2 次均通过（0）。1600×900 的 InputField 在 1.25 和 2 倍时变化 689 和 623 像素，均限占位文字内，边缘梯度 P95 从 88、91 提升至 104.75、125。1 倍和 Game 零差异。证据在本地 `tmp/docs-artifacts/editor-wave2/batch54-*.{log,txt}` 与 `raster-auto-74632-metrics.json`。待透视放大、多屏 DPI 及多字体压力验证。

- `E172`、`E173`、`E174` 对应 `281c574f97..0ec06efa93`（含首尾）。Windows Debug 初次编译遇到测试文件多余文本（101）。修正后首测 21 通过，2 失败（101），补齐控件菜单键盘导航和网格测试上下文后 28 项通过（0）。覆盖 Prefab 分项还原和应用、单独折叠、拖动换选、键盘及旧面板。证据在本地 `tmp/docs-artifacts/editor-wave2/batch53-*.{log,txt}`，最终为 `batch53-menu.log`。待真实多窗口焦点切换。

- `E169`、`E170`、`E171` 对应 `4a87b0529b..390c9e01a1`（含首尾）。Windows Debug 编辑器回放 21 项通过（0），覆盖右键边界和滚轮、复位、画布警告、步长输入及单选多选拖动、场景路径和遮挡。证据在本地 `tmp/docs-artifacts/editor-wave2/batch52-integrated.log`。待实机高 DPI 鼠标与多窗口交互。

- `E166`、`E167`、`E168` 对应 `91cfa34d05..fbe5f7265f`（含首尾）。Windows Debug 前两次编译缺失音频缓存函数、夹具依赖和拖入引用（101），已修。首轮 65 通过、1 失败（101），旧法线面板与 Tile 完整面板竞争输入。合并面板后受影响的 12 项回归通过（0），含静态瓦片、动画、Sprite 与图集保护。其余通过结果沿用。证据在本地 `tmp/docs-artifacts/editor-wave2/batch51-*.{log,txt}`，主要为 `batch51-publish` 和 `batch51-tile`。待实际磁盘中断、跨进程锁竞争。

- `E163`、`E164`、`E165` 及 `E123` 补充对应 `65e8433bd5..8215c0e030`（含首尾）。Windows Debug 在 `b7aed1015a` 定向 17 项通过，退出 0。末次仅移除未用导入。已核对工具栏与标记的绘制、点击、旧场景路径及分栏实拍。1,200 张 PNG 全部可见项就绪 216/221 帧，首屏 444 ms，CPU P95 21.41 ms，提交并等待 GPU P95 21.80 ms。证据在本地 `tmp/docs-artifacts/editor-wave2/batch50-*`。待高 DPI 窗口操作。

- `E160`、`E161`、`E162` 对应 `fae841cf0e..c36f712dc7`（含首尾）。Windows Debug 单元和菜单回放 30 项通过，退出 0。另对双实例 Prefab 隔离回放 4 项，3 过 1 失败，退出 101。200×640 面板的排序字段起始 y=648，回放先走原生焦点定位后重测该项通过，退出 0。保留原点击、布局与还原断言。证据在本地 `tmp/docs-artifacts/editor-wave2/batch49-*` 及 `ignored-prefab/run-*/result.log`。待音频设备实听及外部绑定粘贴。

- `E157`、`E158`、`E159` 与 `E152` 补充对应 `e223888f99..1292ecd300`（含首尾）。Windows Debug 初测 8 过 1 失败。修正临时创建第二个拖尾导致存档基线不一致后，场景保存点 3 项通过，扩大回放暴露首次输出误报侧车冲突，两轮均退出 101。改用成对独占创建后 13 项通过，含拖尾 9 个子场景、RON 与二进制初存、复存和外部冲突，退出 0。本地 `tmp/docs-artifacts/editor-wave2/batch48-*`。待真实音频设备切换和渲染实拍。

- `E154`、`E155`、`E156` 对应 `d12fb753d5..effe886df4`（含首尾）。点光诊断、2D 相机重置、叠加栈和菜单初测 10 过 1 失败，退出 101。扁平菜单未注册键盘导航，修复后实际 End、上箭头、Enter 路径等 3 项及级联菜单与 Prefab 定位 6 项通过，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch47-*`。待多窗口焦点切换验证。

- `E151`、`E152`、`E153` 对应 `ba2744c6d0..26c8d8627c`（含首尾）。Windows Debug 定向 41 项通过，退出 0。实际 GPU 相邻切片采样通过。三个 1600×900 截图相对上批分别改变 232、163、232 像素，均在 Project 网格内。1,200 图滚动 216/221 帧可见项全就绪，CPU P95 23.57 ms，首屏 542 ms。Sun Temple 144 张 JPEG 再开命中 144 次、解码为零，25 次滚动总计 1.43→0.80 s。另测 24 张相同 PNG，单线程 149–152 ms，双线程 77–82 ms。证据在本地 `tmp/docs-artifacts/editor-wave2/batch46-*`。待多屏 DPI 和网络盘复测。

- `E148`、`E149`、`E150` 对应 `71ba22ebcf..50f7ebf1c2`（含首尾）。Windows Debug 纹理和泛光两轮各 2/2、物理槽隔离 1/1、整窗与本地编辑回归 10/10，退出 0。三张对照图 SHA-256 相同后加入分隔条反馈，实测 221 帧中 216 帧全部就绪，整窗 CPU P50/P95 18.75/20.67 ms，含等待 P95 21.01 ms。额外 GPU 测试 31/32，16×16 空清屏时间戳相同，原用例和两次定向复现退出 101。换成实际混合绘制后 2/2，另起进程 3 次均通过，退出 0。未改生产计时器。旧 `--verify-m3` 回放错误地期待只读模式产生可撤销创建，修正回放，独立程序待重建。证据在本地 `tmp/docs-artifacts/editor-wave2/batch45-*` 和 `runs/m3-prechange`。

- `E145`、`E146`、`E147` 对应 `8000e0bc74..c59ae9b3ef`（含首尾）。Windows Debug 14/14，关闭布局复用单独回放 1/1，均退出 0。沿用 E143 全窗探针，初次布局 P95 由 7.21 降至 0.98 ms，收尾和绘制收集降至 1.96、6.30 ms。UI P95 12.50 ms，整窗 CPU P50/P95 21.63/24.75 ms，提交并等待 P95 25.16 ms。相同程序关闭布局复用时初次布局 7.05 ms、整窗 CPU 31.98 ms（均 P95）。3 个关键帧 PNG 在三次运行中 SHA-256 均相同，216/221 帧可见项就绪，回滚新增解码和上传均 0。各一次运行，未测真实显示帧率。证据在本地 `tmp/docs-artifacts/editor-wave2/batch44-*`。

- `E141`、`E142`、`E143` 对应 `b768979f6f..7131d07ee3`（含首尾）。Windows Debug 首次 10/11，缺少 CanvasRuntime 的空 App 在释放鼠标时退出 101。按完整编辑器初始化后，分栏、缩放和引用复测 9/9，退出 0。首次整窗探针独立通过，1,200 张 PNG、1600×900、221 帧，216 帧可见项全部就绪。CPU P95 34.01 ms，UI P95 21.97 ms。初次布局、收尾、绘制收集 P95 各 7.21、3.30、7.31 ms。回滚无新增解码与上传。实机高 DPI 拖放待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch43-*`。

- `E139`、`E140`、`E144` 对应 `ed66820a1b..32bbf61d70`（含首尾）。Windows Debug 旧 Job 测试遗漏新增字段导致编译退出 101，补齐后 Editor 13、Scene 2、UI Bridge 4，合计 19/19，退出 0。含 Game 输出截图、IME 与 Tab、MSCENE86 兼容、构建重复启动保护。系统输入法实机交互和多屏待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch42-*`。

- `E135`、`E137`、`E138` 对应 `abdf3ed119..7292a9a866`（含首尾）。Windows Debug 首次音频模块路径与测试类型编译失败，修正后 17/18，均退出 101。修复已禁用网格的残留手柄后，拾取、拖动与撤销复测 22/22，退出 0。局部透明穿透与外部音频设备待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch41-*`。

- `E133`、`E136`、`E134` 对应 `008b8a34e9..fa475db742`（含首尾）。Windows Debug 初测 11/12，定向重现 0/1，均退出 101。修复 2D 组平移轴线拦截鼠标后 6/6，退出 0，覆盖中心和双轴真实按下、Esc、右键、瓦片时钟。大场景多选性能待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch40-*`。

- `E130`、`E131`、`E132` 对应 `adb13e3090..5164e8cf19`（含首尾）。Windows Debug 14/14，退出 0。三张 4096×2048 测试 PNG 首个读取人为挂起，242 次选择产生 2 次工作请求，最终只发布 1 张。中间切换循环 1.05 ms，含放行和等待 48.92 ms，非整窗帧耗时。核对二进制/文本画面、损坏降级以及构建输入的增删与等长替换。最新 CLI 和真机打包待合并验证。证据在本地 `tmp/docs-artifacts/editor-wave2/batch39-integrated.log`。

- `E123`、`E124`、`E127` 对应 `62fdb2aac4..cb060bd03e`（含首尾）。Windows Debug 初测 16/17，退出 101。重叠光源用例遗漏同位置的默认 Sun，补验证命中下层、两层锁定后无命中，复测 1/1，退出 0。包含固定尺寸相机栈 GPU 读回、输入和计时嵌套。真机多屏 DPI 切换待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch38-*`。

- `E122`、`E125`、`E129` 对应 `8dec29b47d..eeafbd1b54`（含首尾）。Windows Debug 编辑器 13、场景 7、UI 桥接 5 项全过，退出 0，包含模型 GPU 重选、LOD 历史、MSCENE85 样本迁移与 Scene/Game 文字绘制流。系统字体大范围组合待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch37-integrated.log`。

- `E121`、`E128`、`E126` 对应 `7bc1c746df..3fcdedcb24`（含首尾）。Windows Debug 编辑器 11、场景 3、UI 1、桥接 4 项全过，退出 0。覆盖跨文档同名、粒子槽、预制体重开、布局尺寸和 UTF-8 预编辑。系统输入法候选窗待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch36-integrated.log`。

- `E118`、`E119`、`E120` 对应 `f9c0996ea9..60e9b5f496`（含首尾）。Windows Debug 通过 27/27，退出 0。覆盖两万项筛选、展开切片、反向及组合框选、预览区拖动与失焦。实际大目录连续输入延迟待测。证据在本地 `tmp/docs-artifacts/editor-wave2/batch35-integrated.log`。

- `E115`、`E116`、`E117` 对应 `bcb6c756fe..8c13f56636`（含首尾）。Windows Debug，基线 8/8、图集复用 4/4，均退出 0。RTX 3050 上最近两页往返各从 16 次上传降至 0，返回首帧 16/16 就绪，三张截图 SHA-256 一致。1,200 张不同 PNG 整窗滚动就绪帧均为 216/221，CPU P95 33.90→33.39 ms。两视口仍有每帧重复纹理分配。证据在本地 `tmp/docs-artifacts/editor-wave2/batch34-*`，待多尺寸资源复用验证。

- `E112`、`E113`、`E114` 对应 `d36a62a552..5c29454d9f`（含首尾）。Windows Debug 编辑器 18/18 退出 0，覆盖真实网格预览与计数、Mesh Filter 和独立渲染标记、材质和预制体历史、固定菜单目标、灯光复测。E111 导入清理已随批复编。证据在本地 `tmp/docs-artifacts/editor-wave2/batch33-integrated.log`。自定义 GPU 专有网格待测。

- `E109`、`E110`、`E111` 对应 `6b8b128b34..a39c902c51`（含首尾）。Windows Debug 首次缺音频测试模块路径和旧回放接口，修正后原生测试 8/9、文字基线 1/1。改用收藏夹实际点击路由后复测及布局回归合计 17/17，退出 0。`4ec247def6` 记录压力对照 220 页 × 24 个新标签每页 P95 11.35→4.33 ms，1,200 PNG 整窗就绪帧均 216/221，CPU P95 34.26→43.47 ms，三张截图 SHA-256 一致。末次只清理无用导入，随下批复编。证据在本地 `tmp/docs-artifacts/editor-wave2/batch32-*`，待原生设备体验。

- `E106`、`E107`、`E108` 对应 `1f4c308d39..7ea37e92e3`（含首尾）。Windows Debug 编辑器 13/13，退出 0。覆盖 LOD 失焦、Tab、非法值与撤销，多灯同宿主、过期菜单、聚光灯 Prefab 覆盖和播放自动暂停。证据在本地 `tmp/docs-artifacts/editor-wave2/batch31-integrated.log`，多设备音频实听待测。

- `E103`、`E104`、`E105` 对应 `abd74bb7f5..3554198d7a`（含首尾）。Windows Debug 首两轮因旧版归档序列化和 Quality 命令位置错误中止，修复后通过场景 1、UI Bridge 2、编辑器 24/25。修正光标间隔输入追加旧值后，同组编辑器回归 10/10 退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch30-*`。待原生输入法及高 DPI 手柄联测。

- `E100`、`E101`、`E102` 对应 `5422be72b3..06fd4973eb`（含首尾）。Windows Debug 12/12 通过，退出 0。覆盖 2D Sprite、Overlay、透视与等轴取景、导航及焦点、另存为和历史分支、未入历史编辑及外部冲突。证据在本地 `tmp/docs-artifacts/editor-wave2/batch29-integrated.*`。待高 DPI 实窗与长场景延迟。

- `E97`、`E98`、`E99` 对应 `919180f502..7e189b01fa`（含首尾）。Windows Debug 首编发现 Overdraw 与辅助线的借用冲突，调整后编辑器 9/9、渲染 2/2 通过，退出 0。含锁定切换、同名替换、导入草稿、Prefab 与主颜色剔除 GPU 像素对比。证据在本地 `tmp/docs-artifacts/editor-wave2/batch28-*`。待复杂真实场景与其他驱动。

- `E94`、`E95`、`E96` 对应 `8ee5638f57..e8110d3f2b`（含首尾）。Windows Debug 初测 8/8，针对槽位冲突、硬链接与重开复测 5/5，均退出 0。RTX 3050 Vulkan 1600×900 离屏，Sun Temple 144 张 JPEG 共 29,441,468 字节、100 种内容。初版重开命中 106 张；改后冷读/重开首屏 16 张出齐 512/338 ms，逐行等待齐图滚完 25 步合计 1.665/1.093 s，重开命中 144 张，重新解码和写盘均为 0，末页全图 SHA-256 一致。首次冷读含同内容复用，非纯解码或窗口帧率。证据在本地 `tmp/docs-artifacts/editor-wave2/batch27-*`。待慢盘、跨会话实窗和其他平台。

- `E91`、`E92`、`E93` 对应 `b353788429..547782699f`（含首尾）。Windows Debug 初次编译缺方向光类型引用，补齐后 65/66 通过，略过两个独立性能探针。修复相机改为纹理输出后旧 Game 计划遮住新相机，复测相关 10/10，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch26-*`。待真实鼠标与跨平台复核。

## 2026-12-12　原生编辑器交互审查

- `E88`、`E89`、`E90` 对应 `dac81883ff..1037c84088`（含首尾）。Windows Debug 编辑器 8/8、场景 3/3、UI 1/1、桥接层 4/4，退出 0。覆盖 v82/v83 兼容、v84 写回、Prefab 自动字号、富文本链接、同名脚本来源与数字输入撤销。证据在本地 `tmp/docs-artifacts/editor-wave2/batch25-integrated.log`。待多字体与多 DPI 原生验收。

- `E85`、`E86`、`E87` 对应 `42106b878b..df49b8626e`（含首尾）。Windows Debug 首轮 14/15，音高下限把保存后的单精度扩展值与双精度字面量直接比较。按实际字段精度修正并追加数字输入、滑杆一致性及撤销，复测 1/1，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch24-*`。待系统输入法、物理触屏和音频硬件复核。

- `E82`、`E83`、`E84` 对应 `975771314d..5334c5ab26`（含首尾）。修正初编时图标库缺少的向上常量后，Project 路径、目录缓存、键盘定位、菜单命中、拖动撤销和 3D 放置 16/16，Windows Debug 退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch23-*`。待原生多屏和不同 DPI 手动拖放。

- `E79`、`E80`、`E81` 对应 `4f8bc924ca..0d118391c2`（含首尾）。Windows Debug 联编 Editor、CLI 和 Player 退出 0，构建按钮、回收站、清单、归档与输入保护测试 21+1+6 通过。实包仅含已启用的 Second、First，按顺序从 Second 启动，Player 157,067,776 字节并输出非空 480×270 图像。补二进制候选及禁用文案后 6+1 通过，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch22-*`、`player-7b957efccb5134fb90f50fb3364be87e/`。Web 目标浏览器运行和 Android 真机未测。

- `E76`、`E77`、`E78` 对应 `cd87ffa6fe..db345c5f54`（含首尾）。Windows Debug 首次测试编译缺少缓存类型限定，修正后 11/11。开启预读后 19/19，均退出 0。1600×900 整窗离屏、1,200 张不同 PNG，输入回放拖动 140 px 后可见 16→12 张，复原再滚动。前后 221 帧全部就绪 73→216 帧，CPU 至提交 P95 32.68→32.97 ms，含 GPU 等待 P95 33.07→33.33 ms。两轮返回上一页后均未新增解码。证据在本地 `tmp/docs-artifacts/editor-wave2/batch21-*`。待原生桌面连续拖动及呈现验收。

- `E73`、`E74`、`E75` 对应 `b4b67eb603..e0dec4f7b2`（含首尾）。Windows Debug 62/62，原生截图与两个脚本正常启动退出 0。模拟缺少 Debug 和无效构建清单分别预期退出 1、101。三次截图散列一致，两处 EXE 哈希相同。无变更的 `start-dev.bat` 和 `start-fast.bat` 生成 1600×900 PNG 并退出分别用时 4.00 s 和 2.50 s，首次有改动含等待构建锁，未作启动性能比较。证据 `tmp/docs-artifacts/editor-wave2/batch20-*` 与 `docpreview-batch20.png`。未测桌面窗口可交互时间。

- `E70`、`E71`、`E72` 对应 `cca0862356..de9e5e8ff3`（含首尾）。修复窄版刷新按钮作用域后，Windows Debug 本地规划器 3/3、编辑器 13/14。20,005 个文件索引完整，后台刷新保留旧查询到发布。目录行计数原先包含标签和图标，改为逐行匹配 244 px 高度内的末尾 11 个目录，目录、拖放、书签复测 5/5，退出 0。证据 `tmp/docs-artifacts/editor-wave2/batch19-{retest,folder}.log`。未测网络磁盘和大量真实导入器并发。

- `E67`、`E68`、`E69` 对应 `19fe3bfce1..3c5d1e6473`（含首尾）。Windows Debug 修复单相机类型推断后共 37/39，通过模型材质读回、Sun Temple 插件、着色器热更及双视口间接绘制。蒙皮控制回放和拖放失败，改用滚动后控件及真实 Project 网格，修复撤销清空选中状态后重测编辑器 7/7、场景 3/3，退出 0。证据 `tmp/docs-artifacts/editor-wave2/batch18-{retest,history}.log`。未验证多 GPU 和全部 glTF 扩展。

- `E64`、`E65`、`E66` 对应 `da5ea657f4..dbaf9a7ca1`（含首尾）。Windows Debug 初次测试编译缺少旧内联文本反序列化及两处类型导入，修正后编辑器 6、场景 78、UI 6、桥接 4 项全部通过，退出 0。验证文字与点击边距、v80–v82 读回及暂未生效的动态遮挡偏好只读保护。证据 `tmp/docs-artifacts/editor-wave2/batch17-retest2.log`。未覆盖全部字体与多点触控设备。

- `E61`、`E62`、`E63` 对应 `2a8b05dd84..370222e103`（含首尾）。Windows Debug 编辑器 42/42，UI 8/8，Canvas 桥接 3/3，退出 0。含离开冲突与取消、Ctrl/Shift 加减选与清空后防误删、链接绘制和命中。证据 `tmp/docs-artifacts/editor-wave2/batch16-integrated.log`。未验证系统剪贴板与第三方程序间的所有格式。

- `E58`、`E59`、`E60` 对应 `8b0b635b16..d022f15c94`（含首尾）。Windows Debug 编辑器 11/11，停靠树 2/2，退出 0。包含无效材质拒绝、应用撤销、脚本暂停、非活动页签草稿保护与非法拖放，证据 `tmp/docs-artifacts/editor-wave2/batch15-integrated.log`。未测多显示器系统窗口。

- `E55`、`E56`、`E57` 对应 `a8d650ac85..5f87fd8968`（含首尾）。Windows Debug 编辑器 10/10，场景 38/38，Sun Temple glTF 插件 1/1，退出 0。包含同级实例隔离、陈旧菜单、切换加载顺序、失效来源不误画、v81 和两种 v80 读取。证据 `tmp/docs-artifacts/editor-wave2/batch14-integrated.log`，未做项目外资产跨机器迁移。

- `E52`、`E53`、`E54` 对应 `7818c69e3a..a482511c00`（含首尾）。Windows Debug 编辑器 8/8，过绘实测 1/1，渲染初轮 2/4，修正预览自带补光及已关闭 SSAO 的测试前提后 3/3 退出 0。RTX 3050 帧调试器最终像素最大通道差 0，粒子 HDR 最大误差 1/255。离屏 40 帧结束后在途查询为 0。证据 `tmp/docs-artifacts/editor-wave2/batch13-*` 与同目录 `profiler-final.png`、`overdraw-final.png`。未测其他 GPU。

- `E49`、`E50`、`E51` 对应 `c46a44cd3b..ae4ee82ae0`（含首尾）。Windows Debug 编译及外部工程适配器回放退出 0。音频资源 13/13，编辑器初轮 39/42。按真实 Profiler 总线、输出组控件和可见滚动区修正旧用例，修正测试访问私有字段后复测 7/8，最后窄屏 1/1 退出 0，含异步重选和音量一次撤销。证据在 `tmp/docs-artifacts/editor-wave2/batch12-*`。未测实际多声卡切换。

- `E46`、`E47`、`E48` 对应 `d7b4fb0e1e..5572309f2c`（含首尾）。Windows Debug 先因滑块旧测试少传缩放值退出 101。修正后编辑器 30/30、UI 桥接 15/15。检查截图发现网格盖住文字，调整后再测编辑器 25/25，构建及前后像素核对退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch11-*`、`input-final.png` 和各 Inspector 截图。桌面级跨窗口取色未实现。

- `E43`、`E44`、`E45` 对应 `001d8f92ed..78103b34a6`（含首尾）。Windows Debug 编辑器 30/31、渲染 8/8、场景 10/10，退出 101，离屏链接用例缺少独立字体工程。使用固定中英文字体工程复测 1/1，两个分辨率共 20 个检查点及缺字库反例通过，退出 0。证据见本地 `tmp/docs-artifacts/editor-wave2/batch10-{integrated,lk}.log`。其他后端待测。

- `E40`、`E41`、`E42` 对应 `671c14b431..91f37a849f`（含首尾）。Windows Debug 首轮编辑器通过 47/50、场景通过 3/3，退出 101。修正工程挂载夹具、曲线焦点和蒙皮按钮顺序后复测 15/15，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch9-{integrated,focus}.log`。多进程同时写入和非标准渲染器待测。

- `E37`、`E38`、`E39` 对应 `2ba42a91da..45f00777fc`（含首尾）。Windows Debug 修复行高作用域和选择借用错误后 45/46，末行裁切失败。改用行跨度及缓存位置后键盘、命中、分栏 10/10，退出 0。原生离屏截图核对混合资产及 196、336 像素目录树的换列结果。Windows OLE 人工拖放待测。
- `E37` 24 份相同内容不同路径的 960×540 PNG 解至 160×90，单／双／双／单工作线程总耗时 189.08／103.41／112.30／183.11 ms。1,200 项探针同 `E26` 条件，36 项首屏就绪 78.93 ms，240 帧滚动 CPU P50/P95 为 5.05/6.47 ms，含等待 GPU 的 P95 为 6.62 ms，峰值上传 9 张，CPU 像素峰值 50,319,360 字节，回看无新增解码。证据在本地 `tmp/docs-artifacts/editor-wave2/batch8-*`、`project-final.png`、`mixed-final.png` 和 `project-wide.png`。

- `E34`、`E35`、`E36` 对应 `60834d2efc..a994d19e7a`（含首尾）。Windows Debug 初次编辑器 93/97、场景 8/8。修复粒子焦点被其他面板截走、失效的折叠区索引与禁用复选框用例，复测 31/31，退出 0。覆盖资产配对移动、元数据后发冲突、父子姿势与历史、粒子及拖尾。证据在本地 `tmp/docs-artifacts/editor-wave2/batch7-*`。跨应用拖入、跨设备操作和断电恢复演练待测。

- `E31`、`E32`、`E33` 对应 `2756c6cdb6..899d25d216`（含首尾）。修复历史事务类型错误后，首次编辑器 15/16、项目混合器 5/5、场景 2/3。修复当前页顺序及独立 World 变换写回对线程池的隐式依赖后，编辑器 16/16、变换 2/2、场景 3/3，退出 0。混合器专项原生回放 22/22，退出 0，使用历史修正前已编译的 E32 代码。证据在本地 `tmp/docs-artifacts/editor-wave2/batch6-*` 及 `mixer-replay/audio-mixer-editor.json`。实际声卡、非 Windows 文件系统及跨进程并发保存待测。

- `E28`、`E29`、`E30` 对应 `3f3491e616..b674a0a65d`（含首尾）。Windows Debug 首轮 54/57，浮窗遮挡读回通过。修正两个输入用例缺少 Canvas 运行时、Windows 规范化折叠父目录片段后，加入动画共用配对创建及项目挂载检查。受影响范围复测 28/28，退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/batch5-assets*.log`。未重复上一批的持续滚动探针。

- `E21`、`E23`、`E27` 对应 `b30c93a9ea..6bcd262223`（含首尾）。Windows Debug 联合测试首轮编辑器 31/32、场景 31/31，网格计数误含行内图标和文字，改用实际可视高度核对直接子行，复测大目录、切片和 GPU 光照隔离 3/3。导航 UI 与故障回放均退出 0。首次故障回放把重新规划和移动误定为同一步，按 `navmesh-link-3d.md` 第 3.2 节分开断言后，缺失、热删除、校验和及版本错误均通过。离屏复看了灯光页。证据在本地 `tmp/docs-artifacts/editor-wave2/batch4-*`、`lighting-final.png` 和 `nav-ui/`。Player 对照、长期滚动待测。

- `E18`、`E19`、`E20` 对应 `2b40f9f9e5..1f50f61ae5`（含首尾）。Windows Debug 修复 GPU 测试缺少 Debug 实现后，编辑器 33/33 通过。渲染层首轮 9/11，开启录制并使用实际绘制和像素读回后复测 2/2，构建窗口和打包复测 9/9。场景切换样例改为全局脚本入口，保留原有元数据，场景清单 10 项和样例、损坏校验 2 项通过，未再出现脚本错误。以上复测退出 0。证据在本地 `tmp/docs-artifacts/editor-wave2/` 下的 `batch3-integrated*.log`、`batch3-scenes3.out`、`gpu3/editor-smoke.json`、`build-final.png`、`player-final.png`。Web、Android 实包及其他硬件待测。

- `E17`、`E24`、`E25` 对应 `5285fab7eb..f9095a9b0e`（含首尾）。Windows Debug 场景读写、旧布局、蒙皮、场景切换 5+75 项通过。修复导出路径的类型错误后，编辑器 34 项通过 33 项，余下一项用旧布局比例建立窄栏。修正为 181 像素的画布与分隔线预留宽度，保留 200 像素断言，复测窄栏及动画权重回放 4/4，退出 0。涵盖场景保存、复制重做、自动录制、独立导出、碰撞材质绑定与实际 Rapier 参数。证据位于本地 `tmp/docs-artifacts/editor-wave2/batch2-*.log` 及同名命令记录。真实窗口手势、跨平台播放器与所有历史场景文件仍待验证。

- `E26`、`E16`、`E22` 对应 `84daf4d360..436bb1622f`（含首尾和 E12 用例参数修复）。Windows Debug 首次编译发现旧用例签名已变，修复后 63 项通过 62 项。创建对象重名使 Play 保存隔离用例中断，修复后重测场景退出、剪贴板与滚动探针 11/11，退出 0。合计 64 个不同用例通过。分栏输入、恢复宽度、离屏 GPU 读回、删除恢复、引用、Console、Canvas 和 Tilemap 覆写均有覆盖。新版 `start-fast.bat` 与混合资源离屏截图退出 0。仍待真实整窗手动长时滚动及不同硬件验证。
- `E26` 的 `project_thumbnail_scroll_probe` 在 Windows Debug 走异步窗口路径，1,200 个不同路径同内容 PNG，首屏 36 张就绪用时 153.25 ms。240 帧滚动 CPU P50/P95 为 6.81/9.88 ms，含等待 GPU 的 P95 为 10.20 ms，单帧最多上传 9 张，CPU 像素峰值 50,319,360 字节，热页回滚无新解码。证据在本地 `tmp/docs-artifacts/editor-wave2/` 下的 `batch1-attempt1.log` 至 `batch1-attempt3.log`、同名命令记录、`project-first.png` 和 `mixed-first.png`。

- `E01`、`E03`、`E02` 对应 `01d04dc5a9..15af6c5628`（含首尾）。Hierarchy 组件检索、Console 可见记录复制、Project 分栏与异步预览共 36 份 Rust 文件通过 rustfmt 语法解析，`git diff --check` 退出 0。
- Windows 在已有 Debug 上运行 `start-fast.bat --nographics --capture-editor tmp/docs-artifacts/editor-audit/quick-project.png --width 1440 --height 900 --layout default --project-dir canvas-2d-mvp/Textures --project-zoom 72 --hier-search t:MeshRenderer` 退出 0。旧版可复现四张 PNG 显示同一图标及组件检索漏项。首次构建报顶点缓冲布局类型错误，已修正对应源码。按用户要求中止后续编译，未核验最终二进制。新增用例、原生分栏拖动、剪贴板、GPU 首帧和大目录冷／热滚动性能均待测。证据见本地 `tmp/docs-artifacts/editor-audit/` 下的 `quick-project.png`、`build1.log`、`E01-03-static.log` 与 `drafts/perf/`。

- `E04`、`E06`、`E05` 对应 `11c6ffa49f..d7481ec8bc`（含首尾）。44 个 Rust 文件通过语法解析，差异检查退出 0。已静查确认窗输入分派与保存失败路径。未编译或运行新增用例，场景切换和退出、音频导入草稿、成对移动及冲突回滚、引用结果定位待测。复核入口为 `scene_leave`、`asset_db::trash::tests` 和 `asset_db::scene_refs::tests`，本地记录见 `tmp/docs-artifacts/editor-audit/E04-06-static.log`。

- `E07`～`E09` 对应 `364005e747..fac3d929ce`（含首尾）。17 个 Rust 文件通过语法解析，差异检查退出 0。未编译，Gizmo 中途切换选择与撤销、Windows 文件编辑和剪贴板、助手只读查询及中文截断待运行。记录见 `tmp/docs-artifacts/editor-audit/E07-09-static.log`。

- `E10`～`E12` 对应 `fe9ee0d335..5a4bdbfc05`（含首尾）。30 个 Rust 文件通过语法解析，差异检查退出 0。锁定后的输入、拖动、撤销与重做，密码旧场景往返和聚焦，以及切片、PPU、Render Texture 原生尺寸仍待运行验证。记录见 `tmp/docs-artifacts/editor-audit/E10-12-static.log`。

- `E13`～`E15` 对应 `ffbfab9e0e..381c77bf44`（含首尾及 E14 的快捷键补充提交）。20 个 Rust 文件通过语法解析，差异检查退出 0。16 个预设的矩形保持和撤销、搜索结果刷新、切片取样与点选、连续滚动时的后台任务数和 GPU 上传仍待运行。证据见 `tmp/docs-artifacts/editor-audit/E13-15-static.log`。Windows 旧版通过 `start-fast.bat` 离屏截图退出 0，`quick-input.png` 仅作旧版输入框基线。

- 本次静查按面板和入口整理 683 条操作记录、28 个菜单和工作区分组、722 条菜单入口及动态命令组。700 条可追到处理代码，22 条固定禁用。各入口有交叉，数量不代表已通过的用例。明细及复验方法见本地 `tmp/docs-artifacts/editor-audit/index.html` 和 `export/editor-audit.tsv`。待优先复核普通层级剪切遗漏子树、旧 Timeline 和 AnimatorController 随场景保存不全、Build Player 只写清单和 CPU 分项耗时按比例估算。

## 2026-12-12　v2 专项集成

`hub_32826711` 覆盖 `ba8912b..b794e72`，共 19 个源分支。按变更范围复用批内未受影响的结果。

- Windows Debug，9 个 Rust 包定向测试去重后 199 项通过。覆盖六边形网格与碰撞、脚本事务、历史存档读取和 GPU 绘制。RX 6800 XT／Vulkan 离屏粒子测试 5 项通过。
- 项目场景列表 16/16，单向平台 12/12，聚光灯 118/118，排序组 7/7。以上验收无失败或跳过。聚光灯 4 组双端画面逐像素一致，排序组与旧版 Player 对照通过。
- 未执行整库回归、Release 性能测试、原生窗口交互及跨平台验收。
- 本地证据位于 `tmp/docs-artifacts/v2-finish/`，见 `tested.tsv`、`scene8.log`、`ow-summary2.log`、`spot6.log`、`sorting8.log`、`acceptance/` 和 `cleanup.tsv`。
- 来源任务　`subtask_01df72fc`、`subtask_0cca4456`、`subtask_2a28acbe`、`subtask_36ae356a`、`subtask_397aa54d`、`subtask_54eec3be`、`subtask_66b6902f`、`subtask_694facbe`、`subtask_6ce1c2f4`、`subtask_7d59fc86`、`subtask_7d59fc86_v21`、`subtask_7fbdf28a`、`subtask_8758a06e`、`subtask_8ee67015`、`subtask_a3200916`、`subtask_aa53196b`、`subtask_b4c181e2`、`subtask_f3ddc635`、`task_5efb96bd`

## 历史任务查询

2026-12-12 归档基线为 `c5654b2bff3ff432c81c0aeac4f3995df773d748`。该提交的 `docs/test-records/` 是本批台账按任务 ID 索引的明细，共 952 条。主干移除 866 份独立文件，保留 86 份有引用或依赖的记录。每项的提交历史、验证范围、结果、待测项和本地证据路径以对应版本的原文为准。归档只确认记录已合入，缺少回执的项目仍待验收。

在仓库根目录执行以下命令。将示例 ID 替换成需要复核的任务或子任务 ID。

```powershell
$baseline = 'c5654b2bff3ff432c81c0aeac4f3995df773d748'
$id = 'task_3031ecea'
git log --oneline $baseline -- "docs/test-records/$id.md"
git show "${baseline}:docs/test-records/$id.md"
git grep -l '粒子拖尾' $baseline -- docs/test-records
```

交付结果对应的专项为图文混排 `task_57e18577`、音频与动画 `task_3031ecea`、复合碰撞体 `task_18adf617`、区域效应器 `task_bf0f7be8`、拖尾 `task_62eb44d8` 和静态网格 `task_7e3c5f0d`。双端和视觉待验项继续按下方批次跟进。

## 批次记录

### 2026-12-12 · v2 历史任务整合 `hub_32826711`

`d1b9349..d2146d3` 合入实时 GPU 计时，修复 Windows 打包带入未引用动画资源的问题，并补充粒子预览和打包测试。最终定向测试 102 项通过，0 项失败。CLI 27、Editor 36、Player 23、渲染 10、GPU 时间戳 3，另单独执行 Editor 离屏与 GPU 读回硬件测试 3 项。首帧可能返回全零计数，稳定态测试先预热一帧。未执行整库回归、Release 性能基准和原生窗口走查。

本地证据位于 `tmp/docs-artifacts/v2-integrate-1212/`，包括 `repeat-cli`、`final-editor`、`test-player`、`test-render`、`test-timestamp`、`smoke-editor`、`gpu-heap`、`gpu-gp07`。

Author: MiYu。2026-10-23起执行，规则入口为[AGENTS.md](../AGENTS.md)。

任务完成时提交代码、必要资产和待测记录，默认累计3个功能／修复任务后合并验证。原始日志、截图、性能采样等写入`tmp/docs-artifacts/testing-batches/<批次号>/`；本文件只保留范围、状态和精简结论。

## 2D 复合碰撞体｜静态并集与固定步运行时（`task_18adf617`）

- `95f223a` 随 `443f42b` 合入，包含并集 `30c1565`、固定步 `5638745` 和定向用例 `ec7fdf0`。试合并后的物理源码及锁文件与实测候选一致。
- `cargo test --locked --offline -q -p me-physics --lib --message-format=short -- world2d::composite_tests::composite_fixed_step_co_01_through_06 --exact --ignored --nocapture` 首轮退出 101，10 场景通过、1 失败，CO-06 固定步 3 缺少 Tilemap Exit。修正末步传感器复核后同命令退出 0，1 个测试内的 11 个场景通过。覆盖 210 步过缝、空凹域及孔、离散岛去重、双向掩码、换代清除旧句柄，以及矩形块和轮廓块与复合组之间的同一步 Enter／Exit。 [首轮失败](../tmp/docs-artifacts/composite-collider-2d/task_18adf617/co-01-06-initial.log) · [通过日志](../tmp/docs-artifacts/composite-collider-2d/task_18adf617/co-01-06.log)
- 追加的制作人几何定向检查在排队时取消。正式 Release Editor／Player、CO-07 作者及旧档对照和受影响的独立 Collider、Polygon、Tilemap 回归待 `task_acd90f7f` 合入后交 `task_a8ed49a2`。 [复合碰撞体规格 §5～6](designs/composite-collider-2d.md#5-共用双端固定步验收)

## 静态网格 LODGroup｜计数夹具与旧档基线（`task_6a27efd2`）

- `75c69eea4` 随 `2e8fc51` 合入。`python -B scripts/generate-static-mesh-lod.py` 退出 0，三档 GLB 及 sidecar 的指纹一致，实有 120／48／12 三角和 360／144／36 索引。LD-01～04 的公式对账为 23 帧、25 个视图样本，覆盖双视口反序、精确阈值、镜像与 Resize。QA 的 `cargo test --locked --offline -q -p me-asset --test static_mesh_lod_fixtures --message-format=short` 退出 0，1 通过、0 失败。 [夹具校验](../tmp/docs-artifacts/static-mesh-lod-group/task_6a27efd2/fixtures.log) · [相机输入](../assets/static-mesh-lod-group/camera-script.json)
- 历史 BIN 由 `cf3a4ca902a9881d3e0381d671e3e6c7791ff267` 的原归档入口生成，魔数为 `MSCENE41`，与历史 RON 和内建 Cube 的指纹均已复算。`cargo test --locked --offline -q -p me-scene --test lod_legacy41 --message-format=short` 退出 0，1 通过、0 失败。历史 Player 两份报告各有 2 个 Draw，PNG 指纹一致。 [旧档生成与对照](test-records/subtask_81e1a308.md) · [历史 Player 证据](../tmp/docs-artifacts/static-mesh-lod-group/subtask_81e1a308/)
- 实际 DrawIndexed、CSM、冻结回放及旧档同宿主画面对照未执行，交 `task_8737babd` 按同提交双端候选运行 LD-01～07。 [LODGroup §4～5](designs/static-mesh-lod-group.md#4-可执行双端真值)

## 静态网格 LODGroup｜共享选级、归档与 Draw 取证（`task_7e3c5f0d`）

- `aefbc9d5` 随 `500e0f3` 合入。实测基线 `83f494c2` 包含 `5d6153b`、`dd20b9f` 和 `e909c4d`。`cargo test -q -p me-render --lib lod -- --test-threads=1` 退出 0，12 通过、0 失败，包含 LD-01～06 的离屏实际索引提交。LD-04 窄视口 Forward／主光为 0／48 三角，LD-06 冻结末步保留 144 个 Forward 索引，与实时帧最大通道差为 0。 [渲染日志](../tmp/docs-artifacts/task_7e3c5f0d/me-render-lod.log)
- `cargo test -q -p me-scene --lib lod_archive_` 退出 0，4 通过、0 失败。`cargo test -q -p me-scene --test lod_legacy41` 使用已签收夹具，退出 0，1 通过、0 失败。新档写 MSCENE42，冻结 MSCENE41 和等价 RON 均可读。 [归档日志](../tmp/docs-artifacts/task_7e3c5f0d/me-scene-lod.log) · [旧档日志](../tmp/docs-artifacts/task_7e3c5f0d/lod-legacy41.log)
- 同提交 Release Editor／Player、LD-07 作者输入、旧档画面等值和完整跨包回归待 `task_bb566e72` 合入后由 `task_8737babd` 执行。 [LODGroup §4～5](designs/static-mesh-lod-group.md#4-可执行双端真值)

## Canvas 内联精灵｜Release 双端与 Windows 独立包（`task_57e18577`）

- 冻结 Windows x64 Release Editor／Player／CLI 源码 `3e7508a`。已合入的候选和补验记录为 `task_b2d047ea`／`1471586`、`task_e2e29152`／`e30740f`、`task_c7c42c8f`／`02b5355` 和 `task_a4087fad`／`a8ea443`。总验收记录 `45d6b27` 已由 `73d0eca` 合入。三程序、夹具及编译配置见 [冻结候选清单](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_b2d047ea/release-3e7508a/candidate.json)。
- **IS-01～06 通过。** 320×180、640×360 两档，Editor Game 与普通 Player 各 50 项通过，50 对全帧最大差 0 LSB，度量、事件和语义一致。IS-05 的两条同会话资源链均为代际 1→6，覆盖重打包、源回退、占位及恢复。三方对账使用 `python -B scripts/verify-canvas-inline-sprites.py verify --profile IS --editor <绝对回执路径> --player <绝对回执路径> --standalone <绝对回执路径>`，交付运行及制作人复算均退出 0。独立包 24 个实际 BIN 检查点及两档严格 Cook 判定通过，20 个 Atlas 采样页与发布页指纹一致。正例 Cook／Build／包内 Player 均退出 0，两个坏切片副本的 Cook／Build 均退出 1，定位 `InlineMixed` 实体 21、`coin`、切片 1。 [双端对账](../tmp/docs-artifacts/canvas-text-inline-sprites/task_c7c42c8f/cross-3e7508a.json) · [独立包回执](../tmp/docs-artifacts/canvas-text-inline-sprites/a4087fad-r1/acceptance.json)
- **LK-01～10 通过。** 同一冻结双端各用 `--nographics --verify-canvas-text-links <RON>` 执行 1280×720 与 960×540，每端 20 项通过，退出 0。26 条事件顺序和 RON 字节一致。另复用并复核 LK-01／05 固定字体的两档离屏采样，20 对帧最大差 0 LSB，半裁命中为 1／0／0，缺 CJK 负控退出 1。总汇总脚本首轮误读计数字段退出 1，修正后退出 0。 [总回执及实际命令](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/aggregate-3e7508a-final/acceptance.json) · [定向审计](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_e2e29152/audit-3e7508a.json)
- 保留 `72995a9` 的 IS-03 原失败和覆盖缺口，以及 `083da9a` 的 Editor Game 50 项原回执、LK 原 20 通过／4 失败和旧整帧 127／154 LSB 回执。 [旧 IS 回执](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-72995a9/acceptance.json) · [旧 LK 日志](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-083da9a/lk/editor-font-verify.log)
- **作者走查通过。** `task_a708c34d` 的 `5286527` 已由 `2615441` 合入。复用同指纹 `3e7508a` Editor，运行 `--nographics --verify-inline-sprite-inspector <新输出目录>` 退出 0。8 个检查点、42 条中心探针覆盖切片选择、标记和绑定单笔撤销、替代文本、断链、重绑、清空及 Play／Pause 只读、Stop 恢复。880×640 离屏窗口的 200 px Inspector 内八种控件共 17 次编辑态中心命中，最大宽 184 px。制作人复算 IS-04／05 的 34 张 Game 帧指纹和两档真值，核对 alt 前后帧一致、缺片白色占位、同切片恢复青色及链接命中保持。 [作者回执](../tmp/docs-artifacts/canvas-text-inline-sprites/task_a708c34d/authoring-3e7508a/inline-sprite-inspector.json) · [执行记录](../tmp/docs-artifacts/canvas-text-inline-sprites/task_a708c34d/authoring-3e7508a/run.json) · [视觉交接](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/aggregate-3e7508a-final/handoff-a708c34d.json)

## Sprite Mask｜冻结双端与作者走查（`task_310a3af8`、`task_b41334c7`）

- `d27aeb8` 随 `426d4b9` 合入，`1052bd1` 与 `76f8dee` 随 `81c8fe8` 合入。Windows x64 Release Editor／Player／CLI 固定为 `c555e6f`，受管构建及三程序身份检查均退出 0。`76f8dee` 新增翻转定向测试和测试接入，作者与渲染生产路径沿用冻结候选。 [候选清单](../tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/release-c555e6f/candidate.json)
- **SM-01～07 通过。** 两档静态矩阵 144 帧／260 点差值为 0 LSB，12 帧蒙皮覆盖分割误差为 0。双端两档完成同会话排序赢家、图集换页与复原、冻结回放、光照和 Canvas 图像遮罩回归。16 组旧档对照全帧为 0 LSB，MSCENE33 的颜色对照为空场景，内容颜色由旧 RON 绿色探针覆盖。独立 Cook 的 38 条操作均退出 0，复核 41 个包载荷，两档从空目录启动退出 0。原 SM-05 核验脚本对缺片诊断计数的断言退出 1，修正后用原始证据复验退出 0。驱动 `run-headless.ps1` 与 `verify-final.py` 均退出 0。 [逐项总回执](../tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/release-c555e6f/acceptance.json) · [Cook 命令与退出码](../tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/release-c555e6f/sm05/run-04/commands.json)
- **作者离屏走查通过。** 冻结 Editor 执行 `--nographics --verify-sprite-mask-authoring <输出目录> --no-gpu-timestamps` 退出 0，6 组通过、0 失败，含 200 px Inspector 的 22 次中心命中、失效诊断、单笔撤销和 Scene／Game 隔离。纵向翻转由冻结 Editor 补拍两帧，退出均为 0。`cargo test --locked --offline -p me-editor sprite_mask_flip_centers_update_scene_and_undo -- --nocapture` 退出 0，1 通过、0 失败。定向测试走生产输入路径，Flip X／Flip Y 实际中心命中，单次撤销后四点 RGBA 与 Flip X 后一致。交互式 Windows 桌面操作未执行。 [作者回执](../tmp/docs-artifacts/sprite-mask-2d/task_b41334c7/release-c555e6f/authoring-report.json) · [翻转回执](../tmp/docs-artifacts/sprite-mask-2d/task_b41334c7/release-c555e6f/flip-centers-source-test/frame-check.json)

## Sprite Mask｜Scene 与 Inspector 作者入口（`task_18df3e53`）

- 合入作者事务 `c4233f7`、Scene 工具 `8801b7c` 和无头回放 `49ad30c`，同步 `rewrite/v2@72995a9`。合流保留内联精灵 Picker 和相机堆叠草稿清理。入口为 `crates/me-editor/src/{canvas_menus.rs,canvas_ops.rs,inspector_sprite_mask.rs,inspector_sprite_mask/ui.rs,scene_sprite_mask_overlay.rs,scene_2d_gizmo_input.rs,canvas_preview.rs}`，复用 `crates/me-render/src/sprite_mask.rs` 的几何、阈值和采样。Inspector 通过共享采样状态区分图集、源图、回退、缺片和待解析。
- 受管单包 `cargo check --locked --offline -q -p me-editor --message-format=short` 退出 0。定向复现命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- headless_frame_debugger::sprite_mask_authoring::sprite_mask_authoring_replay --exact --nocapture`。入口在 `crates/me-editor/src/headless_frame_debugger.rs` 和 `headless_frame_debugger/sprite_mask_authoring{.rs,/cases.rs}`。
- 首轮无头回放 5 组通过、1 组失败。Scene 点选成功，回放取用了排除辅助层的正式抓帧树，无法读取实时范围标签。回放已改用实时 Scene 树验证轮廓和孔径，并单独断言正式抓帧树没有范围标签。首轮记录为 `replay-first.log` 与 `replay-first.json`。
- 复跑定向测试 **1/1、6/6 组**，退出 0。Vulkan／AMD Radeon RX 6800 XT 上验证 22 个 200 px Inspector 中心命中和 54 个 Game 像素比较。Scene 轮廓、覆盖内区和孔边缘分别变化 35、25、21 像素，孔内与 Game 合成区均变化 0 像素。选中前后的 `320×180` 和 `640×360` Game 成品逐字节一致。事务覆盖创建、挂载、上下界修复、缺片重绑与接收模式 Undo／Redo，以及阈值松手单笔、Esc／失焦／换选／进 Play 零笔和 Play／Pause／Stop。`authoring-report.json` BLAKE3 `ee698d2ee1ce250036eae7e6cd73807f385164c99595e16e440a9f70fbe8abf0`，`replay.log` SHA-256 `18cb9d5455a8fc46353cb5f5b227ae48859ffade48e3979d274f29aa2554b2fe`。
- 下游 `task_310a3af8` 固定同源 Editor／Player／CLI 执行 §5 的 SM-01～07、双端像素、独立 Cook、图集热换页、冻结回放与 Canvas 共帧回归。签收后由 `task_b41334c7` 使用同一 Editor 和回执复查作者体验。证据目录为主工作区 `tmp/docs-artifacts/sprite-mask-2d/task_18df3e53/`。 [Sprite Mask 规格](designs/sprite-mask-2d.md)

## Sprite Mask Scene 选取、孔径和范围预览（`subtask_321bc1d6`）

- `crates/me-editor/src/scene_sprite_mask_overlay.rs` 和 `scene_2d_gizmo_input.rs` 接入定位标记、投影几何选取和选中预览。透明孔保留 Scene 底图，标签显示有效闭区间、全范围或失效原因。Scene 隐藏来源时仍可用定位标记选中，锁定条目沿用 Scene 的选取限制。
- `crates/me-editor/src/canvas_preview.rs` 为 Inspector 提供 `state.sprite_mask_samples.feedback(&mask.reference())`。返回 `Resolved` 中的 `SpriteSampling`（Atlas、SourceFallback 或直接源图），或 `Missing`、`Unresolved`。`crates/me-render/src/sprite_mask.rs` 复用运行时几何和 Alpha 判定，Scene 叠层只由实时编辑器工作区构建。
- 共享 `target/` 的单包无头测试 1/1 通过，退出 0。复现 `cargo test -q -p me-editor --bin me-editor --message-format=short -- scene_sprite_mask_overlay::tests::sprite_mask_scene_authoring_samples_picks_and_stays_out_of_capture --exact`。覆盖无 SpriteRenderer 选取、孔径、127／128 阈值、负缩放叠加翻转、Atlas／源回退／缺片、无效范围与变换、父节点失活和隐藏来源定位。选取前后 Game 与 Frame Debugger 末步的 RGBA 字节分别一致。正式编辑器抓帧工作区与冻结 Scene 的 UI 树中无辅助层。常规投影按屏幕像素采样，超大投影或高频图形的孔径预览受采样和节点预算约束。
- 集成批次由 `task_b41334c7` 在 `task_18df3e53` 合流后走查 Scene 与 Inspector 的联动、缩放下孔径辨识和缺片诊断。`task_310a3af8` 复验正式双端抓帧与 Frame Debugger 成品。批次证据写入 `tmp/docs-artifacts/sprite-mask-2d/`。

## Canvas 内联精灵｜Inspector 合流候选（`task_a0eb0274`）

- 合入作者表单 `5d85192`、稳定切片与采样反馈 `b77967b`、无头输入 `8f6c1c6`，同步 `rewrite/v2@2b68222`。主要入口为 `crates/me-editor/src/inspector_2d/inline_sprites.rs`、`inspector_2d/inline_sprites/`、`inspector_inline_sprite_assets.rs` 与 `headless_canvas/inline_sprite_authoring/`。插入标记和新绑定共一笔，尺寸、alt、重绑和清空逐次提交，失效时保留原引用，Play／Pause 禁止作者写入。
- 沿用子单 200 px 无头输入回放，原始报告退出 0，8 个检查点通过，42 次控件中心输入。已比对 9 个作者入口源码指纹，回放源码和内联精灵夹具 Git 差异为空。报告存于主工作区 `tmp/docs-artifacts/canvas-text-inline-sprites/subtask_4212d23a/debug-retry/replay/inline-sprite-inspector.json`，SHA-256 `6845aa16b6d34184f7a5d991fd1328334279828d5686b27eeecdb895c742b002`。
- 合流提交 `4a0fb29` 在共享缓存上通过 Editor 定向 **5/5**，退出 0。运行 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- inspector_2d::inline_sprites::tests inspector_inline_sprite_assets::tests --test-threads=1`。覆盖 200 px 布局、事务往返、非法零笔、Play／Stop、稳定切片移动或替换重验和实际离屏采样反馈。主工作区回执为 `tmp/docs-artifacts/testing-batches/task_a0eb0274/editor-tests.log`，SHA-256 `6ac62f80fa887a1a6fecc74545be397ef014527d14049cb8739099fc7a3e4c33`。
- 正式批次由 `task_57e18577` 固定同源 Release Editor／Player／CLI，执行两档 IS-01～06、LK-01～10 和独立 Cook 包。重点核对图集热换页、源回退、占位与恢复时的像素、几何及语义，再将回执与同一 Editor 交给 `task_a708c34d`。

## Canvas 内联精灵｜Inspector 表单与作者事务（`subtask_7d353316`）

- `crates/me-editor/src/inspector_2d/inline_sprites.rs` 和 `inline_sprites/` 接入纵向绑定表、稳定切片 Picker 和 `InspectorCanvas` 草稿。单笔 `CanvasComponentEdit::Text` 同时插入标记和绑定。尺寸、alt、重绑和清空按 `UiText::validate_inline_sprite_bindings` 校验后提交，清空保留槽和文本，Play／Pause 禁用作者入口。
- 候选 `5d85192` 的 `cargo check --locked --offline -q -p me-editor --tests --message-format=short` 退出 0，差异、架构和资产配对检查通过。定向命令 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- inspector_2d::inline_sprites::tests --test-threads=1` 首轮命中缺少内联精灵导出的共享缓存，退出 101。在受管队列内用 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_7d353316/verify-managed.ps1` 刷新包入口时间戳并复跑同命令，**3 项通过、0 项失败，退出 0**。覆盖 200 px 控件中心命中、长名及错误换行、稳定切片拾取、单笔历史、非法／同值／取消零笔及 Play／Pause／Stop。日志 `tmp/docs-artifacts/subtask_7d353316/authoring-tests-retry.log` 的 SHA-256 为 `5262e33a725492a44d951fcda20c68339ee2fae223113cc30715da33814ee318`。
- **待批次验证。** 使用 `subtask_4212d23a` 的同批无头探针复跑 200 px 栏、实际采样诊断与屏幕输入，重点复核失效／恢复、跨滚动区定位和 Play／Stop。证据写入 `tmp/docs-artifacts/canvas-text-inline-sprites/`。 [作者入口规格](designs/canvas-text-inline-sprites.md#3-朗读语义与作者入口)

## Sprite Mask 共享世界裁剪集成候选（`task_3820c1dd`）

- 合流世界渲染／冻结回放、场景归档、资源／Cook 三线。前一候选 `ebcceb8` 的 `MSCENE37` 同时保存世界遮罩与 Canvas 文本链接。当前接续主线相机堆叠与内联精灵的 `MSCENE38`，写入 `MSCENE39`。兼容入口为 `crates/me-scene/src/format/{binary.rs,legacy/v31.rs,legacy/v33.rs}`，保留 `MSCENE33` 固定见证、`MSCENE35` 和主线 `MSCENE38`，通过逐字节复编码区分 `MSCENE34`、`MSCENE36` 各两种布局及 `MSCENE37` 三种布局。
- `crates/me-render/src/{sprite_mask.rs,sprite_mask/,frame_2d.rs,frame_debugger/,sprite_assets/world_mask.rs}` 维护只读接收与独立 R8 覆盖。Editor 和 Player 共用稳定切片绑定，Cook 由 `crates/me-cli/src/sprite_normals/authored/sprite_masks.rs` 收集场景与 Prefab 图集和源载荷。
- `scripts/generate-sprite-mask-2d-fixture.py` 与 `assets/sprite-mask-2d/assets/scenes/` 对齐 `lower/upper` 归档字段。夹具 `check` 确认 25 个文件与生成结果逐字节相同，7 例每档 99 探针。资产侧车检查 59 项，缺失、未跟踪和错误均为 0。
- 前一集成提交 `661e998` 的场景格式测试通过 156 项，覆盖旧 BIN、作者字段往返和七个验收场景读取。离屏命令 `cargo test --locked --offline -q -p me-render --lib --message-format=short -- sprite_mask canvas_stencil8 world_mask_stable` 通过 5 项，含闭区间、同序、透明孔、镜像、图集换页与失效恢复、Light2D／Canvas 隔离。旧采样回放末步与常规帧最大通道差为 0。日志见 `tmp/docs-artifacts/sprite-mask-2d/task_3820c1dd/`。
- `661e998` 的 `cargo test --locked --offline -q -p me-cli --bin me-cli --message-format=short -- world_mask_sprites_stage_scene_and_prefab_atlases_and_source_slices` 通过 1 项，验证场景和 Prefab 都可以从包内按稳定身份读取图集页和源切片。
- 前一候选 `7c25769` 用 `cargo test --locked --offline -q -p me-scene --lib --message-format=short -- format:: --test-threads=1` 复验 161 项，退出 0。含 `MSCENE35` 多边形及子发射器迁移、`MSCENE36` 往返和正式读取器加载七个验收场景。
- 前一候选的 Editor／Player／CLI 类型检查退出 0。常规快检曾读取旧依赖元数据，使用共享 `target/` 以包级配置重建受影响元数据后通过。复现为 `cargo check --locked --offline -q -p me-editor -p me-player -p me-cli --message-format=short --config profile.dev.package.me-render.opt-level=1 --config profile.dev.package.me-scene.opt-level=1 --config profile.dev.package.me-physics.opt-level=1`。日志为 `hosts-verified.log`，原失败记录为 `final-hosts.log`。
- 本次合入在同一共享缓存上复跑上述离屏渲染命令，5/5 通过。上述类型检查以 `-p me-editor` 单包执行，退出 0。
- 归档测试初次在依赖编译中遇到共享缓存的 `hashbrown`、`indexmap`、`windows-core` 元数据缺失。同一共享缓存队列复跑 `cargo test --locked --offline -q -p me-scene --lib --message-format=short --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-script.debug=0 -- format:: --test-threads=1`，168/168 通过。含两种 `MSCENE36` 读入、遮罩与文本链接同存 `MSCENE37`、旧格式缺省值及七个验收场景读取。
- 后续同步 `rewrite/v2@9ee3cdd` 的 Canvas 读屏和 Prefab 变体验收更新，试合并无冲突。对比归档实现、渲染代码和 Sprite Mask 夹具与已测的 `ebcceb8` 逐字节一致。
- 复审保留 `7290aeb`，同步含多边形 Inspector／Scene 验收的 `rewrite/v2@bac06a2`，合并冲突仅在本台账，并保留双方记录。归档、渲染实现和夹具对应的 Git 改动为空，沿用渲染 5/5 和 Cook 1/1 原始回执。夹具复核 25 个生成文件逐字节一致。
- 历史台账所记 168 项完整归档测试的原始日志未找到。按复审范围执行 `cargo test --locked --offline -q -p me-scene --lib --message-format=short --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-script.debug=0 -- sprite_mask_and_canvas_links_read_both_v36_archives --test-threads=1`，退出 0、1 项通过。同一用例读取两种 `MSCENE36` 布局，并验证遮罩及链接同存 `MSCENE37` 往返。证据为 `tmp/docs-artifacts/sprite-mask-2d/task_3820c1dd/review-7290aeb/archive.log`，SHA-256 `86711a837d000bd5a162e355a68a0046bcc1fcec7b65935625be7b3bdbce9266`。
- 在主线 `bac06a2` 合流完成后，受管队列执行 `cargo check --locked --offline -p me-editor --message-format=short --config profile.dev.package.me-render.opt-level=1 --config profile.dev.package.me-scene.opt-level=1 --config profile.dev.package.me-physics.opt-level=1`，退出 0。日志 `tmp/docs-artifacts/sprite-mask-2d/task_3820c1dd/review-7290aeb/editor-retry.log` 的 SHA-256 为 `2de90b9b94a91b26a7f8d9d13ac54df2b680c614696eafc1ec14044478244d2f`。首轮共享缓存缺少第三方依赖中间文件，退出 101，原始日志为同目录 `editor.log`。
- 保留 `7290aeb`，用 `git merge -X ignore-cr-at-eol rewrite/v2` 对齐 `c7e8a6a`。Player 同时初始化相机堆叠和稳定遮罩绑定。堆叠逐相机过滤遮罩与接收者，接收段读取前一相机的累积颜色，Frame Debugger 同时冻结堆叠计划和 Sprite 采样。Editor 资源重载刷新内联精灵代际，保留持有冻结采样的会话。Cook 共用 Prefab 枚举，并收集两类依赖。
- 同步当前 `rewrite/v2@0c108ec` 的 Canvas 读屏修复。相对 `c7e8a6a` 的已复验归档、渲染、Cook 与夹具源码无变动。
- 受管队列离屏渲染定向 3/3、Cook 定向 2/2，退出均为 0。渲染覆盖相机层筛选、累积颜色、冻结回放及两类精灵稳定采样；Cook 覆盖 Sprite Mask 与内联精灵的场景和 Prefab 资产闭包。原始命令和输出见主工作区 `tmp/docs-artifacts/testing-batches/task_3820c1dd/review-c7e8a6a/` 下的 `render.log` 和 `cook.log`，SHA-256 分别为 `2a803d5d0445ee30dbd7fb89ca79baba694e530f0786a376757a7c7e0f79adba` 和 `e764b13f2ceefee5e665cd3a890b8b8fb2a47bdcf61d4750071836e89ec3ae7d`。同目录 `fixture.log` 记录夹具复核退出 0，真值 SHA-256 `fbcb8cf39b438d6372104ffb12239badefce2719f04df9fe3c9d80ba1265a919`。
- `0c108ec` 合流后的 Editor 受管快检执行 `cargo check --locked --offline --message-format=short -p me-editor --config profile.dev.package.me-render.opt-level=1 --config profile.dev.package.me-scene.opt-level=1 --config profile.dev.package.me-physics.opt-level=1`，退出 0，耗时 1m 06s。日志为上述共享目录的 `editor.log`，SHA-256 `388689074aea5ea0b9e676f014968dd180b97975dac8332b44b173d61da6c43f`。
- 最终归档定向执行 `cargo test -q --locked --offline --message-format=short -p me-scene --lib --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-script.debug=0 -- sprite_mask_and_canvas_links_read_both_v36_archives sprite_mask_reads_three_v37_layouts_and_mainline_v38 --test-threads=1`，退出 0、2/2 通过。读入两种 `MSCENE36`、三种 `MSCENE37` 和主线 `MSCENE38`，并核对遮罩、链接、相机堆叠和内联精灵共同写入 `MSCENE39` 后等值读回。日志为上述共享目录的 `archive.log`，SHA-256 `0a97ae8ecfdacc6690f52586d933977555aed464b9af6926f47394f9e43f9b35`。
- 待 `task_310a3af8` 使用同提交 Release 双端候选按规范 §5 运行 SM-01～07、独立 Cook 包、资产重烘焙前后冻结回放及 Canvas 共帧回归。夹具真值为 `assets/sprite-mask-2d/repros/sm-truth.json`，产物目录为 `tmp/docs-artifacts/sprite-mask-2d/`。

## Sprite Mask｜创建、Inspector 与作者事务（`subtask_1cdcb5c0`）

- `crates/me-editor/src/inspector_sprite_mask.rs` 与 `inspector_sprite_mask/ui.rs` 提供作者控件及命令。`canvas_menus.rs`、`canvas_ops.rs`、`inspector_2d{,_actions}.rs` 接入创建、挂载、SpriteRenderer 接收模式和共享切片选择。`controls.rs`、`controls/window.rs`、`inspector_canvas_control_actions/drag.rs`、`inspector_canvas_controls/appearance.rs`、`keyboard.rs`、`scene_document.rs`、`workspace.rs` 接入拖动、焦点、换选和 Play 生命周期，`main.rs` 注册模块。规格见 [Sprite Mask §1、§2.1、§4](designs/sprite-mask-2d.md)。
- 批次待测。走生产 2D Object → Sprite Mask 和 Add Component → Rendering 2D → Sprite Mask，验证独立遮罩创建、给现有实体挂载、组件移除和 Undo／Redo。用 `CanvasPick_SpriteMask2D_Source_<asset_index>-<slice_id>` 绑定非零稳定切片，删片后确认作者引用仍在，再显式重绑。编辑范围、上下层及层内序、镜像和接收模式，每项有效编辑核对一笔事务。使用未知层和倒序边界验证诊断与显式 Swap Bounds，200 px 面板检查纵向布局和控件中心命中。
- 输入待测。阈值拖动移动时检查历史不增长，松手只新增一笔。分别以 Esc、窗口失焦、换选和进入 Play 中断，随后松手应保持作者值和历史。数值框以 Enter 提交。确认 Play／Pause 只读，Stop 恢复作者值。跨层端点和缺片重导入与 Scene 作者入口联验时需保留原作者数据。
- 快检通过。`cargo check -p me-editor --message-format=short` 退出 0，沿用 `polygon_vertices.rs` 的未使用字段告警。静态检查确认 9 个约定节点、切片选项 ID、窄栏布局条件和 4 条取消入口。生产界面命中及实际事务计数留待批次验证。

## Canvas 内联精灵｜共享布局、语义与 Cook（`task_1c04e70d`）

- 同步相机堆叠前的 `44478e0` 已包含链接基线 `d9362db`、作者数据与归档 `664a5a4`、解析与排版 `1323cec`、共享绘制与朗读 `da32a71`、稳定切片与 Cook `374feb3`。实现涉及 `crates/me-{scene,ui,ui-bridge,render,cli}/src/` 和 Editor／Player 的 Canvas 接线，共用图集夹具位于 `assets/canvas-text-inline-sprites/`。
- `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short canvas_inline_sprites -- --nocapture` 退出 0，3 项通过。两档离屏尺寸均得到首选尺寸 61×24／61×48、基线偏移 18／42／25 px，透明孔每手势派发一次。覆盖原子折行、替代文本和装饰项、密码／输入／预编辑／镜像隔离，以及掉页、源回退、缺片、恢复后布局与链接几何一致。日志 `tmp/docs-artifacts/canvas-text-inline-sprites/task_1c04e70d/bridge.log` 的 SHA-256 为 `568f43e3f8966ab73ed86a6285cb55bf8cebdca617793e0be12c971588721ef3`。
- `python -B scripts/verify-canvas-inline-sprites.py check-inputs` 核对 16 个用例、54 个检查点、10 个侧车。`npm run check:asset-meta` 退出 0。归档子单在 `664a5a4` 已通过 167 项。Cook 和 Sprite 解析代码与 `374feb3` 一致，沿用子单 Cook 2/2（含隔离暂存载荷与坏切片定位）及切片解析 1/1 回执。
- 同步主线 `rewrite/v2@05a3a49` 的相机堆叠，双端共用同一绘制流和相机分段。归档写入 `MSCENE38`，为两条功能线各自写出的 `MSCENE37` 冻结布局，按字节回编码区分。保留 36 及更早的读取路径。两种 37 版的实体字段（63／62）和文本字段（11／13）按原写入器逐项核对，字段名称、类型和顺序一致。
- 合流后 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short -- canvas_inline_sprites canvas_text_links camera_stack --nocapture` 退出 0，10 项通过，两档内联精灵像素与几何断言全部通过。日志 `bridge-merged.log` 的 SHA-256 为 `81e8eb6fd4a49db464c7f733ce07055acc1e0d42638730731e775a350da7281b`，与前述日志同目录。
- 合流后 `cargo test --locked --offline -q -p me-scene --lib --message-format=short -- canvas_inline_sprites canvas_text_links camera_stack` 退出 0，19 项通过，覆盖两种 37 版 BIN、36 及 33 版兼容、38 版混合往返与旧字面 RON。日志 `scene-merged.log` 的 SHA-256 为 `4437d8d33494be66fa89711212460e88aaccd7eff9bacde9d6daf67db231b640`，与前述日志同目录。
- 合流后 `cargo check --locked --offline -q -p me-editor --message-format=short` 和 `cargo check --locked --offline -q -p me-player --message-format=short` 均退出 0。Editor 保留主线 `polygon_vertices.rs` 的未使用字段告警。合流日志同步至主工作区同一 `tmp/docs-artifacts/` 路径。
- 固定候选仍由 `task_57e18577` 按规格 §4～5 验证 Editor Game、Player 和隔离发布包。重点覆盖图集重打包、热换页和恢复时的采样与几何一致性、独立包 IS-06 和正式宿主 LK-01～10。Inspector 作者操作由 `task_a0eb0274` 接续。 [内联精灵规格](designs/canvas-text-inline-sprites.md)

## Canvas 内联精灵｜共享富文本布局（`subtask_1f426e9e`）

- `crates/me-ui/src/{lib,rich_text,text}.rs` 和 `crates/me-ui/src/text/{canvas,rich,inline,inline_tests}.rs` 提供同源解析、原子折行、基线、链接分片和替代朗读。单包定向命令为 `cargo test -q -p me-ui --lib -- inline_sprites canvas_text_links`。
- **待集成批次验证。** 按[内联精灵规格](designs/canvas-text-inline-sprites.md)联验 IS-01～06 与 LK-01～10。关注 Bridge 裁剪后透明孔命中、掉页／回退恢复时几何与读屏名称、Editor Game／Player／独立包一致性。证据目录为 `tmp/docs-artifacts/canvas-text-inline-sprites/`。

## 2D 相机堆叠｜共享呈现、输入与归档（`task_b3456b51`）

- 合入三份子单 `4b7bbb2`、`415e089`、`060cb58`，同步多边形碰撞体 `fce6b82` 、Canvas 文本链接 `20f1e0c` 及读屏边界 `88b7753` 基线。最终写入 `MSCENE37`。 `crates/me-scene/src/format/legacy/v36.rs` 冻结基线 36 版布局，场景头 5 个字段及实体 62 个字段的名称、类型和顺序均已比对。35 版多边形及 34 版粒子和早期链接布局由基线 `v33.rs` 解码，旧档补空堆叠配置。中间候选的临时堆叠归档编号由最终编号取代。
- `crates/me-render/src/camera_stack_2d/`、`camera_stack_2d.rs` 和 `frame_debugger.rs` 共用成员顺序、相机身份、掩码和附件操作。`crates/me-ui-bridge/src/canvas_screen.rs`、`canvas_input.rs` 以同一计划处理绘制与命中。`crates/me-scene/src/camera_stack_transaction.rs` 和 `format/` 提供稳定绑定、场景事务、Prefab 与迁移。作者入口使用 `TransactionBatch::set_camera_stack_2d`、`camera_stack_overlay_binding` 及 `CameraStackPlan2D::diagnostics`。
- **首轮场景定向检查 13 项通过、0 项失败。** `cargo test --locked --offline -q -p me-scene --lib --message-format=short -- camera_stack pre_polygon_v34 polygon_collider archive_and_play_stop_keep_authored_ids`。覆盖 CS-04 的删除和撤销重绑、CS-08 的旧 RON／BIN 读取、35 版多边形迁移、34 版粒子记录及 36 版共同往返。冻结布局与基线逐字段核对一致（场景头 5 项、实体 61 项）。
- **渲染定向检查 4 项通过、0 项失败。** `cargo test --locked --offline -q -p me-render --lib --message-format=short camera_stack`。覆盖 CS-01、03、04、06、09 的组合、过滤、停用恢复、两档尺寸、辅助目标排除、附件操作和末步回放。离屏中心像素按规格容差校验，普通帧与末步回放逐通道最大差为 0。
- **首轮 Canvas 定向检查 4 项通过、0 项失败。** `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short camera_stack`。覆盖 CS-03、05、06、09 的重排与 Resize 捕获、零尺寸及相机归属变化只取消一次、辅助目标屏蔽、指针及键盘单次派发、绘制与命中顺序及末步像素一致。首跑共享缓存中的渲染产物缺少堆叠导出（E0432）。复跑在同一受管队列槽刷新 `me-render`、`me-scene`、`me-ui-bridge` 的 `src/lib.rs` 时间戳后用 PATH 中的 Cargo 执行，退出 0。
- 首轮合流代码 `a9711c20b184d9db6af58647a55f89cf227d5925` 共 21 项通过。与 Canvas 链接基线同步后，新增 36 版迁移及相机画布链接捕获回归，并重新检查与归档和输入相关的两个单包。
- **同步文本链接和读屏基线后，Canvas 7 项通过、0 项失败。** `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short -- camera_stack canvas_text_links`。新增混合用例验证相机画布局部坐标投影、重排及 Resize 后释放、归属变化只取消一次，原链接回归也通过。
- **最终场景复跑 19 项通过、0 项失败。** 代码 `a9e040f` 包含 Prefab 变体基线 `9ee3cdd`。执行 `cargo test --locked --offline -q -p me-scene --lib --message-format=short -- camera_stack canvas_text_links pre_polygon_v34 polygon_collider archive_and_play_stop_keep_authored_ids`。首次两处失败分别来自混合夹具漏写恢复会补齐的 `RectTransform`、旧版测试写死目标 36，修正后通过。验证 36 版链接、粒子及多边形迁移、37 版混合往返和 Prefab 覆盖。
- 交接覆盖 CS-01、03～06、08～09 的共享层检查。场景 19 项和 Canvas 7 项复测通过，复用渲染离屏 4 项通过结果。Prefab 变体同步仅改动场景实例化状态和 Editor Prefab 入口，无需复跑 Canvas 定向用例。架构门禁、资产 sidecar 及合入预检通过。
- **制作人复审回执。** 在干净源码 `28f20004f77d7bdd04a3a4a81bb984bca2e3918d` 上通过受管队列复跑上述两条定向命令，场景 19/19、Canvas 7/7，退出码均为 0。复跑的原始输出与机器可读回执保存在主工作区 `tmp/docs-artifacts/testing-batches/task_b3456b51/20261202T134634Z/` 的 `me-scene.log`、`me-ui-bridge.log` 和 `receipt.json`。回执列出实际参数、退出码、源码提交、源码树及逐日志 SHA-256。回执 SHA-256 为 `ee141a39ff454afca702d98c6bfed316223185d33fed8b76d8b326e6d32a5478`。沿用渲染 4 项离屏回执。
- 同步 `rewrite/v2@bac06a2` 的多边形编辑器提交并保留双方台账。定向检查涉及的包、运行依赖源码及锁文件与 `28f2000` 一致。基线写入 `MSCENE36`，本候选写入 `MSCENE37`。制作人复审通过且平台合入后放行 `task_7647a467`。
- **下游批次待测。** `task_4667393c` 同提交双端 Release 跑 CS-01～09，包含旧单相机的双端同适配器像素、指针与 Pixel Perfect 基线。Editor 入口为 `--nographics --canvas-stack-probe <project> <scene> <width> <height> <script> <output directory>`。Player 入口使用 `--headless-capture`、`--canvas-event-script`、`--frame-debug-capture`、`--replay-step`。两端探针数据契约在 `crates/me-ui-bridge/src/canvas_stack_probe.rs`。约定的 `scripts/verify-camera-stack-2d.py` 和双端真值夹具由 QA 批次补齐。CS-06 本候选覆盖辅助目标分类隔离，命名 RT 生产与主屏首帧采样随生产模块验证。留存路径为 `tmp/docs-artifacts/camera-stack-2d/`。

## 2D 相机堆叠｜场景引用、事务与归档（`subtask_ac2e0676`）

- 合入父分支 `74f567d` 后，`cargo test --locked --offline -q -p me-scene --lib --message-format=short camera_stack` 通过 7 项，退出 0。受管复跑使用共享 `target/`，日志位于 `tmp/docs-artifacts/subtask_ac2e0676/parent-merge/me-scene.log`。同步父分支 `1aaa2ad` 时核对了场景 crate、相机堆叠模块和锁文件，沿用这 7 项实测。双端输入接线验证见 `subtask_b78f5e08`。
- 相机数据契约由 `crates/me-render/src/camera_stack_2d.rs` 提供，场景与主屏呈现共用同一组组件类型。场景存盘、快照及旧档读取位于 `crates/me-scene/src/format/`。复制与 Prefab 复用文档 ID 和第二遍解析，涉及 `scene_copy.rs`、`record_keys.rs`、`prefab_instance/references.rs`、`prefab_diff/fields.rs`、`prefab_variant.rs` 和 `prefab_transaction.rs`。删除记录保存在 `removed_entity.rs`，仅 Undo 显式重连由该操作断开的行。
- 给 `task_7647a467` 的入口为 `TransactionBatch::set_camera_stack_2d(base: Entity, stack: Option<me_render::CameraStack2D>) -> TransactionBatch`，对应 `SceneOp::SetCameraStack2D { entity_bits: u64, stack: Option<CameraStack2D> }`。用 `camera_stack_overlay_binding(world: &World, base: Entity, target: Entity) -> Option<RuntimeEntityBinding>` 取得拾取绑定，释放时由 `TransactionLog::apply` 复核当前绑定和资格。整栈更新、移除均为一笔，同值返回 `NOOP_TRANSACTION_ID`。参考 [稳定引用及 Inspector 规格](designs/camera-stack-2d.md#4-inspector快照与归档)。
- 以 `ea11309759b1e479e95fe4d8cbbfa17f7fad14cf` 为集成基线。粒子子发射已使用 schema 34，本单写 schema **35**／`MSCENE35`。`format/legacy/v34.rs` 的 61 个记录字段与该基线的顺序一致，33 及更早格式沿用旧解码器。旧档的相机堆叠默认为空缺。
- CS-08 的 `crates/me-scene/src/format/fixtures/camera_stack_v33.{ron,bin}` 使用基线 `30992639b0c35141be859bb88f6ec7cdd6036357` 的场景写入器。一次性 `cs08_baseline` 示例断言 `SCENE_SCHEMA_VERSION == 33`，用 `load_scene_ron` 读取固定 RON，再以 `save_scene_bin` 写入同名 BIN。执行命令为 `cargo run --locked --offline -q -p me-scene --example cs08_baseline -- crates/me-scene/src/format/fixtures/camera_stack_v33.ron`，退出 0。提交版 RON 行尾使用 LF。SHA-256 为 RON `23348811fc0d5ec5edece7a5ff0032999cc2736db5638f3666dbb0428c41ea21`，BIN `975ab845871c7a24333c03168b8de0af9cd95fe1fedd5e6fee9e81a1da31990e`。
- **定向检查共 12 项通过。** `cargo test --locked --offline -q -p me-scene --lib --message-format=short -- camera_stack old_collision_archives_and_ron_default_to_no_subemitters canvas_mask_reads canvas_mask_roundtrips_new_scene` 首轮 11 通过，覆盖历史 RON／BIN、新档往返、丢失 ID、同场景和跨场景粘贴及 Prefab 覆盖。删除／撤销／重做用例改为等待 Bevy 实际复用索引后，`cargo test --locked --offline -q -p me-scene --lib --message-format=short camera_stack_delete_undo_redo_only_rebinds_rows_detached_by_the_transaction` 复跑 1 通过，退出 0。受管任务刷新本工作树相关包入口后复用共享 `target/`。证据为 `tmp/docs-artifacts/subtask_ac2e0676/{me-scene-tests.log,me-scene-reuse-index.log}`。待同提交双端批次验证 CS-08 像素和指针派发，以及 RT 目标分类接入后对 Inspector 拾取的影响。

## 多边形碰撞体 Inspector 与 Scene 顶点事务（`task_895ce8e9`）

- 合入 Inspector `c4d7736`、Scene 顶点工具 `d9cfc80` 和正式无头探针 `ad9d383`，基线为 `rewrite/v2@9ee3cdd`。`crates/me-editor/src/physics_2d.rs` 和 `physics_2d/form.rs` 复用 Collider2D 菜单与事务；`polygon_vertices.rs`、`polygon_vertices/overlay.rs` 及 Scene 输入钩子实现预览、手柄优先级与一次性提交。
- `crates/me-editor/src/headless_polygon_collider_2d.rs` 和 `headless_polygon_collider_2d/replay/` 通过正式输入路由读取作者快照。合流后直接注册顶点模块与探针，移除子单暂用的构建条件，避免正式构建误走占位入口。
- `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-polygon-collider-2d tmp/docs-artifacts/polygon-collider-2d/task_895ce8e9/replay-20261202-212130` 退出 0，6 组、58 个检查点通过。覆盖 E0／E2 修复、合法 V5 一笔、E1／E4 非法释放零笔、取消及迟到释放、手柄命中排序，以及重开、Play 与 Stop 恢复。该目录的 `editor-scene-receipt.json` SHA-256 为 `8512de918a1975b48e476f952f5dd42c41a54897988d73893d8744a80d9084c8`。
- `cargo test --locked --offline -q -p me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 --bin me-editor -- polygon_collider_ polygon_vertices --test-threads=1` 退出 0，8 项通过。覆盖组件菜单、切换及撤销、160／360 px Inspector 动作与反馈，以及 Scene 事务和 Play／Pause。日志为 `tmp/docs-artifacts/polygon-collider-2d/task_895ce8e9/unit.log`。
- 待 `task_5c14ac13` 使用固定 Release Editor／Player 验证 PC-01～08。按 UE §4 的主／补档离屏尺寸，用 `--nographics --verify-polygon-collider-2d <新证据目录> --polygon-collider-capture` 并在补档追加 `--polygon-collider-narrow`。视觉节点 `task_a2d4f0f3` 复用 PC-03／06／07 取证，重点检查首错索引、窄栏和模态切换反馈。

## 组件脚本热重载｜Editor 接线集成候选（`task_c2a3081a`）

- 在 `rewrite/v2@9c2f9e3` 上确认四个子单均已合流，涵盖 `crates/me-editor/src/{script_hot_reload,script_debug_ui,script_ui_state,inspector_script,headless_script_hot_reload}*`、Play／Stop 与 Console 接线，以及 `crates/me-script/src/{hot_reload,debug_control,debug_hook,debug_protocol,diagnostics,lib}.rs`。集成 Editor 直接注册 `--verify-script-hot-reload`。
- `crates/me-script/src/loader/revision.rs` 在冻结探测中保留 QuickJS 解析器转成文本前的编译诊断，按入口隔离故障。覆盖共享 TS 依赖和导入 JS 的原文件行列。`cargo test --locked --offline -q -p me-script --lib -- source_revision hr_fixed_boundary_transaction_and_event_dispatch` 退出 0，9 项通过。日志及回执在 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_c2a3081a/`。
- `cargo run --locked --offline -q -p me-editor -- --nographics --verify-script-hot-reload tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_c2a3081a/verify` 退出 0。37 条回执无失败，HR-02 共享错误落在 `assets/script-play-hot-reload/Scripts/step.ts:2:21`。DAP 挂栈及单步期间保留旧代和原断点，继续后首个合格固定步提交一次并重绑，Pending Stop 提交零次并恢复作者快照。`verify/run-7d96a62d73bb0b989fb22ec67b6e9f02/steps.jsonl` 的 SHA-256 为 `b393e7e00fca5921701ffab1fa8470a2f41a860ec8b8e792e2216d246a4c5ae3`。
- 合入 `rewrite/v2@4162981` 并保留两侧台账。相对 `3f48d05`，Editor、脚本运行时和热重载夹具字节一致，`me-script`／`me-editor` 的 350／494 条锁定记录及依赖边一致。主线的共享 `me-project` 更新经 `cargo check --locked --offline -q -p me-editor --message-format=short` 检查，退出 0。沿用 `3f48d05` 的定向单测和 Debug 无头回执。
- 最终合流核对 `rewrite/v2@40c6e08`，试合并退出 0，保留相机堆叠设计和测试台账。相对已快检的 `1b2362e`，Cargo 清单、锁文件、各 crate 和热重载夹具一致。现场复核了 9 项定向单测日志和 37 条无头记录的指纹，末条为 `complete/passed`。
- 待 `task_e5d2b23a` 固定同源 Release Editor，按规格 §4 运行 HR-01～06、生命周期、DAP 和动画事件回归，并核查受影响的 Player 入口。`task_7b760de8` 复用同一候选走查暂停、失败定位和重试反馈。重点验证真实保存通知、挂栈门控、首个合格固定步和 Stop 快照恢复。

## 热重载 HR-02｜宿主拒绝的作者源码定位（`task_de535925`）

- `crates/me-script/src/diagnostics.rs` 在选择 QuickJS 故障的主位置时跳过 `eval_script` 包装帧，沿用作者帧和现有 SourceMap。Console 与 Inspector 共用拒绝诊断；`crates/me-editor/src/{inspector_script_input.rs,script_debug_ui.rs,script_debug_ui/}` 的导航入口由 `headless_script_hot_reload.rs` 捕获实际 `--goto` 参数。
- 对照 `task_7b760de8/steps.jsonl` 的 `replay-rejected/rejected_f4`，原主位置为 `eval_script:111:82`，作者栈已包含 `B.ts:12:63`。定向回放还核对直接初始化异常 `B.ts:12:49`、TS 语法位置 `step.ts:2:21` 与 F4 的旧代、生命周期、宿主写入、日志及动画零半提交。
- `cargo run --locked --offline -q -p me-editor --message-format=short --config profile.dev.package.me-editor.debug=1 --bin me-editor -- --nographics --verify-script-hot-reload <输出目录>` 退出 0，39 条记录通过。三种拒绝的 Inspector 和 Console 参数逐项一致，分别定位 `B.ts:12:63`、`B.ts:12:49`、`step.ts:2:21`。Console 与运行时诊断的整段堆栈一致，并与旧回执逐字相等。三种 F4 均为 `x=22, counter=4, generation=[1,1,0]`，候选写入、日志和动画请求零发布。
- `python -B <证据目录>/verify-navigation.py` 退出 0。命令、退出码、原始堆栈、逐步回执和导航实参见主工作区 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_de535925/receipt.json`。`comparison.json` SHA-256 为 `d49c49a369a980fdabc4a171f6acfcd1477e08f5ddbe3bebaa6a70fdd0cb830c`。**Debug 定向验证通过，固定 Release 随批次复验。**

## 组件脚本热重载｜Editor 文件观测、固定步与 Stop（`subtask_03f59cde`）

- `crates/me-editor/src/script_hot_reload.rs` 用每次 Play 独立的后台线程和有界邮箱合并定时观测、窗口焦点和显式重试。复用 hr-core 的 50 ms 双读、最多 6 次重试和内容去重。主线程交接票据、处理待处理状态并同步门控。收到 `SourceChanged` 或 `SlotsChanged` 后要求重新采集。hr-core 执行起始基线和发布前最终指纹复核。
- `main.rs`、`scene_ops.rs`、`state.rs` 和 `script_debug_ui/native.rs` 接入正常 Play、普通暂停、Frame Debugger 冻结、手动 Step、DAP keep-alive 和 Stop。Stop 关闭观测并沿既有路径失效会话和恢复作者状态。`build.rs` 在独立提交含配套离屏验证器源码时启用 `main.rs` 的 `--verify-script-hot-reload` 入口。
- 单包检查 `cargo check --locked --offline -q -p me-editor --message-format=short` 退出 0。定向回放 `cargo test --locked --offline -q -p me-editor --bin me-editor editor_script_reload_` 通过 2 项，退出 0。实测同内容焦点重查及零固定步保持旧代，暂停、冻结门控和手动 Step 保留旧代，同帧两个子步只发布一次。删除及手动重试均产生拒绝，新建文件进入 Pending。Stop 后旧票据失效，作者值、选中项、脏标和撤销记录恢复，下一次 Play 使用磁盘新代码。隔离工程位于 `tmp/docs-artifacts/` 并由测试自动清理。
- **待固定候选验证。** 按 §4 用同源 Release Editor 执行 `--nographics --verify-script-hot-reload <证据目录>`，复核实际捕获冻结、TCP DAP、编译错误定位和动画队列跨代。风险集中于配套 DAP 接线与夹具合入后的组合行为。 [脚本热重载规格](designs/script-play-hot-reload.md)

## Canvas 内联精灵｜共享绘制、朗读与双端接线（`subtask_a02ccacc`）

- `crates/me-ui-bridge/src/{canvas.rs,canvas_content_fit.rs,canvas_font.rs,canvas_text_links.rs,canvas_draw.rs,canvas_draw/stream.rs,canvas_a11y/semantics.rs,canvas_inline_sprites.rs}` 共用作者解析和塑形。导出 `CanvasFrame::inline_sprite_probes`、`text_semantics`，配合已有 `text_command_metrics`、`text_link_segments` 核对精灵盒、来源、代际、基线、首选尺寸和链接分片。
- `crates/me-editor/src/{canvas_preview.rs,canvas_clip_ghost.rs}` 与 `crates/me-player/src/presentation.rs` 发布实际采样。Editor 随现有 Sprite 资产代际换代，Player 轮询切片、源和图集页。沿 Canvas 实际绘制流复用裁剪、遮罩和采样器，精灵继承文字与组 Alpha，缺片为透明中心和白色边框。
- `cargo check --locked --offline -q -p me-editor --bin me-editor --message-format=short` 和同参数的 `-p me-player --bin me-player` 均退出 0。夹具静态检查覆盖 16 个用例、54 个检查点和 10 个侧车。类型检查与夹具回执的 SHA-256 为 `d6b90515b41fc1e0aead4e6517b4949fc7ce15a677dd4404fc4e9f40060fd991`。
- 共用夹具 `assets/canvas-text-inline-sprites/assets/Sprites/Inline.spriteatlas.ron` 改用打包器支持的 2048 px 上限，沿用原切片、像素和侧车 GUID。
- `b98d529` 定向无头复跑 7 项通过、0 失败，覆盖两档 IS-01～05、LK-01～10、富文本开关和输入／读屏隔离。两档拟合结果为 `61×24`、`61×48`，基线偏移为 `18／42／25 px`，Alpha 合成像素为 `[16,122,140,255]`。掉页、源回退、缺片、错误 GUID、恢复、遮罩和单次链接派发均通过。临时日志 `tmp/docs-artifacts/canvas-inline-bridge/bridge-final.log` 的 SHA-256 为 `6d2c05dab8fd198409d1521afa4ec97aab8fb30bd813bac6bee993c244f395e2`。
- 复跑命令为 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short -- canvas_inline_sprites canvas_text_links a11y_tree_order_names_roles_bounds_and_host_composition a11y_text_uses_editor_state_machine_and_never_publishes_password_data --nocapture`。共享 Debug 缓存出现跨工作树旧依赖时，在同一受管作业内刷新 `me-ui`、`me-render`、`me-scene` 和 `me-ui-bridge` 的 `src/lib.rs` 修改时间后复跑。
- **待固定候选验证。** `task_57e18577` 在同源 Release Editor Game、Player、隔离发布包上对账两个分辨率。重点复跑图集重打包、增量资源观察、独立包及 IS-06／LK-01～10 的宿主行为。规格见 [Canvas 内联精灵 §2～5](designs/canvas-text-inline-sprites.md)。

## Canvas 内联精灵｜共用夹具与逐项真值（`task_74912547`）

- `assets/canvas-text-inline-sprites/` 提供两档 IS 场景和 LK 原始矩阵、配对侧车、几何精灵图集及 54 个检查点。IS 复用 FA 几何字体。LK 副本补齐专用字符及空格推进。覆盖折行、行宽和基线、切片像素、半开命中、取消、控件名称、独立发布包及严格 Cook。
- `python -B scripts/verify-canvas-inline-sprites.py check-inputs` 与 `npm run check:asset-meta` 通过。IS、LK 副本的字体推进符合规格，10 个侧车均有唯一 GUID。模拟报告对账正例及 8 个反例通过，五项隔离文件操作通过且夹具原件未改。准备、隔离变异及报告命令见 [夹具说明](../assets/canvas-text-inline-sprites/README.md)。证据目录为 `tmp/docs-artifacts/canvas-text-inline-sprites/`。
- **待固定候选离屏验证。** 当前检出 `40474d1` 缺少内联精灵和链接运行接口。集成两条运行线后由 `task_57e18577` 校准序列化字段并采集 Editor Game、Player 与独立包报告，IS 固定像素坐标、LK 两档缩放和三份报告统一通过对账后结批。

## Canvas 内联精灵｜稳定切片解析与 Cook 闭包（`subtask_52b0e6d7`）

- `crates/me-render/src/sprite_assets.rs` 和 `sprite_assets/inline.rs` 复用 Sprite 的源切片、图集页、UV 和源回退。`resolve_inline_sprite` 向 Bridge 提供采样或缺失原因及单资源代际，`resolve_canvas_inline_sample` 提供既有采样类型，供集中发布 epoch 的调用方使用。旧提示路径由另一 GUID 占用时仍优先使用可解析的原 GUID，原 GUID 缺失时拒绝误绑。文件、侧车、图集索引与页变动走现有刷新入口。
- `crates/me-cli/src/sprite_normals/authored/{inline_sprites.rs,inline_sprites/tests.rs}` 接入启用场景和 Prefab 的实际作者数据，含未激活实体和当前译文未引用的键。按规范化 GUID 与切片去重，沿 `SpritePayload` 保留 atlas 作者文件与侧车、发布索引、manifest、页和源图片与侧车。启用的坏绑定在 Cook 和严格发布前报告场景或 Prefab、稳定实体、键及切片。`package_scenes.rs` 与 `font_pack.rs` 共享 Prefab 文件枚举。归档依赖为 `f65e6ba`。
- 定向复跑命令为 `cargo test --locked --offline -q -p me-render --lib --message-format=short canvas_inline_sprite_tracks_atlas_pages_fallback_and_stable_identity -- --test-threads=1` 和 `cargo test --locked --offline -q -p me-cli --bin me-cli --message-format=short canvas_inline_sprite_cook_ -- --test-threads=1`。架构检查 `python scripts/check-arch.py` 已通过，25 个 crate，21 项行数软告警。
- `me-render` 离屏定向 1/1 通过，实测同图集换页 `0 → 1`、缺页源回退、删片 Missing、同 GUID 同切片恢复、拒绝占位路径上的其他 GUID，以及资源代际递增。CLI 坏引用定位用例首轮通过。包载荷用例首轮因夹具路径 `PathOutsideRoot` 失败，规范化夹具根路径后用过滤器 `canvas_inline_sprite_cook_stages_atlas_metadata_and_source_closure` 复跑，退出 `0`，1/1 通过。暂存包验证了两个唯一切片、作者与源侧车、atlas 索引及页，实际解码的图集像素和源切片像素均为 `[0,224,255,255]`。停用场景的坏切片和旧路径上的替代资产均未进入闭包。
- **待固定候选验证。** `task_57e18577` 按 `docs/designs/canvas-text-inline-sprites.md` §4、IS-05～06 核对运行中的换页、缺页、占位及恢复，验证布局、链接和语义稳定，并从隔离独立包采样图集像素和对账坏切片 Cook。回执写入 `tmp/docs-artifacts/canvas-text-inline-sprites/`。

## Canvas 内联精灵｜作者数据、事务与归档（`subtask_5bae5294`）

- `crates/me-scene/src/{canvas.rs,canvas_inline_sprites.rs,canvas_transaction.rs,format/,prefab_diff.rs,prefab_diff/fields.rs,prefab_variant.rs,transaction.rs,transaction/dry_run.rs}` 接入内联开关、绑定表、Sprite 引用转换、作者校验和 Prefab 字段。插入标记与绑定可经同一个 `SceneOp::SetCanvasComponent`／`CanvasComponentEdit::Text` 事务提交。
- 以 `d9362db` 的 `MSCENE36` 为基线，冻结旧文本并写入 `MSCENE37`。读取 `MSCENE33` 及历史链接布局。共用 v33 RON 有显式内联数据时保留其富文本和链接字段，LK-09 旧字面场景继续使用 Editor 原路径零差异保存。
- 定向命令为 `cargo test -q --locked -p me-scene --lib format::`，覆盖 RON／BIN、旧档、Prefab 字段、跨 World 复制粘贴、Play 快照、Undo／Redo 与非法输入零事务。实测 167 通过、0 失败，含共用 `InlineLink` 读回和 LK-09 旧 RON 字节一致。日志 `tmp/docs-artifacts/canvas-text-inline-sprites/scene-format-tests.log` 的 SHA-256 为 `e15167903b5cc58dbc0d09a2d5b6f95cb101baef516ba449ec3be1838eb1353b`。
- **待固定候选离屏验证。** 由后续任务完成 Inspector、共享布局、读屏语义与 Cook 接线，合流后在固定 Editor、Player 和隔离包复核 IS-06 与 LK-01～10。原始证据存 `tmp/docs-artifacts/canvas-text-inline-sprites/`。

## Canvas 内联精灵｜200 px Inspector 无头输入验收（`subtask_4212d23a`）

- 入口位于 `crates/me-editor/src/headless_canvas.rs`，回放与报告位于 `headless_canvas/inline_sprite_authoring.rs` 及其 `replay.rs`。按 [作者入口规格 §3](designs/canvas-text-inline-sprites.md#3-朗读语义与作者入口) 用真实布局、滚轮、鼠标按放、IME 和快捷键回放。覆盖切片定位与选取、插入及字段的单笔 Undo／Redo、非法及同值零笔、删片后诊断换行与原引用保留、重绑／清空、Play／Pause 只读与 Stop 恢复。
- 本地复跑用新目录执行 `cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-inline-sprite-inspector tmp/docs-artifacts/canvas-text-inline-sprites/subtask_4212d23a/<run>`。探针复制 `assets/canvas-text-inline-sprites/`，仅变异输出目录内的工程侧车，报告 `inline-sprite-inspector.json` 记录退出码、检查点和命中坐标。需配套 Inspector 表单、命令及资源反馈合流。
- **Debug 通过**。与作者表单 `5d85192` 联编，退出 0，实测 Inspector 宽 200 px，8 个检查点通过，42 次中心输入含 Play／Pause 各 8 次只读点击。隔离工程删片后实际采样为 Missing，原 GUID／路径／切片未变，Locate 回退源 Sprite。共享夹具侧车指纹一致。
- 首轮共享 Debug 旧依赖产物触发 E0432／E0609，退出 101。复跑临时为 `me-ui`、`me-render`、`me-scene`、`me-ui-bridge` 各加空 feature `inline-inspector-check-4212`，用 `--features me-ui/inline-inspector-check-4212,me-render/inline-inspector-check-4212,me-scene/inline-inspector-check-4212,me-ui-bridge/inline-inspector-check-4212` 区分共享缓存产物，临时清单已还原。
- 成功报告 `tmp/docs-artifacts/canvas-text-inline-sprites/subtask_4212d23a/debug-retry/replay/inline-sprite-inspector.json` 的 SHA-256 为 `6845aa16b6d34184f7a5d991fd1328334279828d5686b27eeecdb895c742b002`。两轮日志与联编源码指纹已同步主工作区同名目录。固定同源 Release 的 Editor Game／Player／独立包由 `task_57e18577` 验收。

## 2D 多边形碰撞体顶点编辑 UE（`task_433d9451`）

[Inspector／Scene 状态与离屏布置](designs/polygon-collider-2d-ue.md)已交付。按系统规格 §3、PC-03／06 校对首错索引、命中优先级与单笔事务，PC-07 补看 Play／Stop。待作者入口与固定 Release 候选就绪后，按系统 §6 的后台驱动复验，证据存 `tmp/docs-artifacts/polygon-collider-2d/`。本条随多边形碰撞体登记。

## 多边形碰撞体 Scene 自交点标记（`task_914e9172`）

- `09cf3ee` 随 `f458be6` 合入，变更为 `crates/me-editor/src/polygon_vertices/{overlay,tests}.rs`。Scene 自交交点显示带衬底的「×」，冲突边号保留。非法释放恢复作者轮廓，在被拒草稿位置保留标记，错误清除后无残留。
- `cargo test -q -p me-editor polygon_vertices -- --test-threads=1` 首轮断言误计提示文字，退出 101。修订测试断言后定向 6/6 通过，退出 0。冻结同一 Debug Editor 跑 `--nographics --verify-polygon-collider-2d <新输出目录> --polygon-collider-capture`，窄档加 `--polygon-collider-narrow`。1280×720／880×640 各 6/6 组、58 个检查点、21 帧，均退出 0。
- 原始证据保留在主工作区 `tmp/docs-artifacts/polygon-collider-2d/` 的 `task_914e9172-main`、`task_914e9172-narrow`。同目录运行 `python -B task_914e9172-check-pixels.py task_914e9172-main task_914e9172-narrow`，复核退出 0，E0／E2 和 E1／E4 像素各 5/5，合法与修复样本 0/5，非法释放保持提交前脏标和 Undo／Redo。待 `task_74e4f801` 合入后由 `task_5c14ac13` 执行正式 Release 双端验收，`task_a2d4f0f3` 复用该候选走查。

## 2D 多边形碰撞体｜组件菜单与 Inspector（`subtask_475968f0`）

- 变更在 `crates/me-editor/src/{controls,physics_2d,physics_2d/form,physics_2d/focus,physics_2d/polygon_tests}.rs`。两种添加菜单共用 `Collider2D` 槽，Shape 切换沿用组件事务。Inspector 通过 `polygon_vertices::inspector_status` 显示作者顶点数、首错、当前工具状态与锁定原因。
- 单包定向命令为 `cargo test --locked --offline -q -p me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 --bin me-editor polygon_collider_`。覆盖两种菜单分别命中选中及锁定检查对象、切换和撤销完整字段、160 px 换行与按钮命中、360 px 并排计数，以及作者首错、映射退化与 Play／Pause 锁定。
- 当前单包验证临时载入配套 Scene 模块快照，使用共享目标目录，退出 0，2 项通过。日志 `tmp/docs-artifacts/polygon-collider-2d/subtask_475968f0/me-editor.log` 的 SHA-256 为 `36481ce432de7120997bdb625e9245a49e7fa74c83453ca02ae23f023b78d723`，同目录 `companion-source.sha256` 记录联编文件指纹。与已合入正式后台探针的父分支 `e05572c` 试合并通过。
- **待固定候选验证。** 合流后由 `task_895ce8e9` 复验 Inspector 与正式 Scene 输入的反馈同步。按 [UE §4](designs/polygon-collider-2d-ue.md#4-离屏布置与验收) 检查 PC-03／06／07 的读档修复、草稿／拒绝反馈和 Play／Pause／Stop，覆盖普通栏与窄栏。

## 2D 多边形碰撞体｜共享几何（`subtask_9bb1c19e`）

- 路径为 `crates/me-physics/src/{components2d,lib,polygon2d,colliders2d,transforms2d,world2d,world2d/step}.rs` 及 `crates/me-physics/src/{polygon2d,queries2d_sweep}/tests.rs`。单包快检命令为 `cargo test -q -p me-physics --lib polygon2d::tests`，覆盖 PC-02／03 的共享几何与变换。
- **待集成批次验证。** 按[系统规格 §6](designs/polygon-collider-2d.md)复跑双端 PC-02／03，检查镜像附属体的偏移、退化诊断与恢复，以及 Inspector 诊断的作者边索引。归档迁移与实际碰撞注册由下游接入。

## 多边形碰撞体｜Scene 顶点工具（`subtask_6b11ad7d`）

- `crates/me-editor/src/polygon_vertices.rs` 与 `polygon_vertices/{overlay,tests}.rs` 提供顶点工具、只读 Inspector 状态、屏幕手柄和草稿快照。Scene 覆盖层接在 `viewport_tabs.rs`，由 `controls.rs`、`scene_2d_gizmo_input.rs`、`controls/window.rs` 和 `keyboard.rs` 路由，场景、历史和 Play 钩子清理捕获。合法提交沿用 `Collider2D` 组件事务。
- 定向复现命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor polygon_vertices -- --test-threads=1`。探针子单在 `main.rs` 注册模块，Inspector 使用 `toggle`、`inspector_status`，后台事件探针可从 `snapshot` 取得手柄坐标、当前草稿、首错与拒绝位置。
- **单包无头通过。** 在本工作树临时注册同一模块，执行定向命令，6 通过、0 失败。PC-03 识别 E0／E2 并完成一笔修复。PC-06 经真实鼠标与键盘路由验证拖动、插入、删除各一笔，非法拖动定位 E1／E4，回滚、无变化与取消均零写入。实际重叠的缩放 Gizmo 没有获得命中。Play／Pause 隐藏手柄，Stop 恢复作者轮廓、脏标与撤销深度。临时模块声明已撤除，正式注册随探针交付。
- **待固定候选离屏验证。** `task_5c14ac13` 按 [UE §4](designs/polygon-collider-2d-ue.md#4-离屏布置与验收) 复验 PC-03／06／07，重点检查 Inspector 按钮与 Scene 工具联动、两档视口的首错索引排布和 Play／Stop 恢复。证据目录为 `tmp/docs-artifacts/polygon-collider-2d/`。

## 多边形碰撞体场景归档（`subtask_5463fc63`）

- 变更集中在 `crates/me-scene/src/format.rs` 和 `crates/me-scene/src/format/`。冻结 `MSCENE33` 的实体布局，历史归档统一使用四变体碰撞体。最终写入编号见下方模块合流记录。
- 夹具位于 `crates/me-scene/tests/fixtures/`，魔数均为 `MSCENE33`。`polygon-collider-pc08-v33.mscene.bin` 的 SHA-256 为 `8cb3611549c972abe0b6433f01f69c4128431071543fb34b2b1ca0c781998e43`。`polygon-collider-fields-v33.mscene.bin` 的 SHA-256 为 `ffe53145423564ccf6d92a91c739f65b6d8398ec188391bc2898a3038c62753b`。
- 生成源为 `a6e3eccaeb9a6273b1c63d89103fe0dccef26e13`。在该提交用临时 `me-scene` 测试调用 `load_scene_ron` 读取同名 `.mscene.ron`，继而调用 `save_scene_bin` 输出同名 `.mscene.bin`。实际生成命令为 `cargo test -q -p me-scene --test generate_pc08_original`。
- 定向命令为 `cargo test -q -p me-scene --lib format::`。归档回归覆盖 PC-08 第 0 帧射线、两组旧夹具、Prefab payload 和覆盖值、历史读取、当前格式往返及损坏输入。独立归档分支实测 148 通过，基线求解包缺少 `Polygon`，新版轮廓用例解析失败。使用求解提交 `bbab53d8d8a87d5996be047f3d3a8a58eeed6c83` 联测，149 通过、0 失败。PC-08 的 TOI 为 `[2.5, 2.5, 2.5, 2.0]`。实际联测命令为 `cargo test -q --locked -p me-scene --features me-physics/polygon-archive-validation --lib format::`。临时空 feature 隔离共享增量缓存中的求解库，联测后已移除。日志 `tmp/docs-artifacts/polygon-collider-2d/archive-final-format-tests.log` 的 SHA-256 为 `312de574aea4b47699ca312634bd640f636fcdb1cde039ce74a4d8d99f6c560e`。
- **待固定候选离屏验证。** 合流后按规格 §6 对同一提交的 Editor／Player 执行 PC-08，并核对组合版本的写入编号和历史分支可读性。证据目录为 `tmp/docs-artifacts/polygon-collider-2d/`。

## 2D 多边形碰撞体｜求解、查询与逐步采样（`subtask_45137b19`）

- `crates/me-physics/src/{colliders2d,events2d,lib,queries2d,transforms2d,world2d}.rs` 与 `world2d/{one_way,polygon,report,step}.rs` 接入有符号凸片缓存、约束前内边过滤、轮廓查询、动态质量和实体事件。定向夹具在 `crates/me-physics/src/world2d/polygon/tests.rs`。
- **单包无头通过。** `cargo test --locked --offline -p me-physics --lib polygon -- --nocapture` 共 12 通过、0 失败，覆盖 PC-01～05 及 CCD、传感器分类切换、祖先失活与移除。PC-04 在 210 步后 `x=3.749986`，全程 `y=[2.149813,2.149986]`、`vx=1.000000`，最低支撑法线 Y 分量为 `1.000000`，仅 F1 发出一次碰撞 Enter。PC-05 双向掩码开放时 F2 Enter、F38 Exit，停用分支 F11 补发一条 Exit，任一侧遮罩拒绝时事件为零。
- QA 在同一套 Editor／Player 候选先完成 `sync_bodies_and_colliders_2d`，逐个 `tick_fixed_once` 后调用 `me_physics::world2d::sample_physics_2d`。报告返回步号、步长、射线、点查询、刚体状态、求解接触、当前多边形诊断与帧事件。
- **待集成批次验证。** 由 `task_5c14ac13` 按[系统规格 §6](designs/polygon-collider-2d.md)执行 PC-01～08。重点对账双端 F0、PC-04 支撑法线与跨缝、PC-05 事件时序，以及 PC-03 的手写 RON 恢复。宿主证据目录为 `tmp/docs-artifacts/polygon-collider-2d/`。

## 多边形碰撞体求解与归档合流（`task_a77f2499`）

- 合入共享几何 `bbab53d`、求解与报告 `057aac5`、归档及回执 `d693f09`／`7d1e9d8`，并同步 `rewrite/v2@6da5723`。该主线已用 `MSCENE34` 保存粒子子发射，当前候选写 `MSCENE35`。`format/legacy/v31.rs` 的历史记录沿用四变体碰撞体，分别读取 `MSCENE33` 的碰撞配置和 `MSCENE34` 的粒子子发射引用。新增构造回归把预变更夹具中的四种碰撞体与子发射引用组入旧布局，核对迁移字段和稳定 ID。Sprite Mask 后续合流以实际发布布局顺延。
- 共享作者接口为 `me_physics::polygon2d::{validate_polygon, PolygonMapping}`。宿主同步后可在 F0 调用 `me_physics::world2d::sample_physics_2d`，随后每个固定步重新采样。现有 Editor 碰撞体调用和 Scene 线框已适配带顶点数组的组件。顶点作者交互由 `task_895ce8e9` 承接。
- 局部复现命令为 `cargo test --locked --offline -q -p me-physics --lib --message-format=short -- polygon --nocapture`、`cargo test --locked --offline -q -p me-scene --lib --message-format=short -- format::` 和 `cargo check --locked --offline -q -p me-editor --bin me-editor --message-format=short`。证据目录为 `tmp/docs-artifacts/polygon-collider-2d/integrated/`。固定 Release 双端 PC-01～08 及离屏走查仍由对应验收任务执行。
- 三项最终均退出 0。物理 12 通过，覆盖 PC-01～05。PC-04 的 F210 为 `x=3.749986`，最低支撑法线 Y 分量为 `1.000000`，接触只在 F1 发出一次 Enter。场景归档 156 通过，PC-08 的 F0 TOI 为 `[2.5, 2.5, 2.5, 2.0]`，四种形状全字段等值。Editor 首轮命中旧 ECS／VFX 元数据，刷新当前工作树的包入口时间戳后复检通过。物理与场景日志 SHA-256 分别为 `4afe428ee706c8a7477fecc352e568bb38e327ed06ef1de2db09b7f4f15666fd`、`83be3afd7bffb4a2d1460d713a9fa9de86a6efc00276fe9b41d0c5e04464c2a4`。

## 2D 多边形碰撞体｜正式 Scene 输入探针（`subtask_6520d5b3`）

- `crates/me-editor/build.rs`、`crates/me-editor/src/main.rs` 和 `crates/me-editor/src/headless_polygon_collider_2d{.rs,/}` 注册正式工具和 PC-03／06／07。隔离工程以手写 RON 打开，指针、键盘和失焦事件走 `EditorInputController`；报告采集生产快照、作者点序、脏标、Undo／Redo、命中、首错和 F0 物理。PC-07 仅在 Play 世界注入规格要求的运行时变化，检查 Stop 恢复及磁盘字节等值。
- 联编首轮 `cargo check --locked --offline -q -p me-editor --bin me-editor --message-format=short` 在 Scene 接线 `keyboard.rs:91` 命中 `E0599`。验证副本改用 `Modifiers.super_key` 字段后，`cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-polygon-collider-2d tmp/docs-artifacts/polygon-collider-2d/replay-main --polygon-collider-capture` 退出 0。用同一 Debug 二进制追加 `--polygon-collider-narrow` 复跑也退出 0。两档各 6 组通过、58 个检查点、21 帧，文件均齐全。该字段访问已在 Scene 子单工作树中修正，待合流复核。
- `tmp/docs-artifacts/polygon-collider-2d/{replay-main,replay-narrow}/editor-scene-receipt.json` 记录逐步作者数据和产物路径。主档 SHA-256 为 `1570cd5119dad58af4b1cb3c58e3671bc45a3c12515e07b866e48c81339c504a`，补档为 `21e4ad49897fa27150ccc68a650c598b6c620b91b17fe14b47873fb24e9f063e`。E0/E2 修复一笔，V5 合法释放一笔，E1/E4 非法释放零笔。重开、Play F0、运行时试改及再入 Play 的 TOI 依次为 `3.75 / 3.75 / 4 / 3.75`，Stop 恢复作者轮廓及入场的 Redo 记录。
- **待固定候选验收。** `task_5c14ac13` 用同一固定候选的 `me-editor.exe --nographics --verify-polygon-collider-2d <新证据子目录> --polygon-collider-capture` 留取 1280×720 整窗，另用新目录追加 `--polygon-collider-narrow` 留取 880×640 整窗。复核 PC-03 首错与修复、PC-06 零笔回滚和输入排序、PC-07 只读与重开后的材质／过滤字段。按系统 §6 对账同候选 Player 的 F0 射线与归档。

## 组件脚本热重载｜依赖分组与原子换代（`task_c1204d56`）

- 汇合四个子单至 `558bad4`，接续 `rewrite/v2` 的 `1120b5a`。`crates/me-script/src/{loader.rs,loader/revision/,watcher.rs}` 冻结源码并按实际导入图分组，`vm_runtime/reload.rs` 校验新行为和作者快照并迁移受限标量，`host_api/reload.rs` 暂存整组宿主写入，`hot_reload.rs` 与 `lifecycle/reload.rs` 在固定步前复核并发布补丁及槽表。合入保留 `loader/vfs.rs` 和 Player 启动故障检查。
- 合并候选执行 `cargo check --locked --offline -q -p me-script --message-format=short`，退出 `0`。`cargo test --locked --offline -q -p me-script --lib hr_fixed_boundary_transaction_and_event_dispatch` 退出 `0`，1 通过、0 失败。用例覆盖共享 JS／TS 依赖同一步换代、无关槽续跑、语法和初始化失败回滚、禁止的动画重播、失败去重与重试、修复后仅最新修订生效、标量迁移、只读退休、延迟初始化及暂停／Stop。F2／F3 动画各派发一次，命中第 0／1 代，作者字段 `speed` 保持 `7`。冻结源码、宿主事务、候选 VM 各自的 7、8、4 项定向结果复用相应子单回执。
- `9a8214a` 同步 `rewrite/v2@8d4456f`，保留热重载记录与 Prefab 复验条目。对照 `dede3c7`，从两版 `Cargo.lock` 遍历 `me-script` 全目标传递依赖，347 条记录的包名、版本、来源、校验和与依赖边一致，归一化 SHA-256 均为 `3fd0a2bac97d428de38be5dc1df0c76565aaa9401d12ee1d7560b0d760b9ee96`。工作区依赖的唯一源码变化位于 `crates/me-asset/src/prefab_index.rs`，脚本索引、热重载源码和定向夹具一致。沿用 `dede3c7` 的综合 1/1 和子单 19 项通过回执。
- `task_c2a3081a` 通过 `script_reload_watch` 取得会话票据，用 `observe`、`retry` 和 `set_gate` 接入文件观测及暂停／单步。`poll_script_reload` 刷新待处理状态，`script_reload_status` 读取当前状态，`drain_script_reload_receipts` 取修订指纹、固定步号、代际、槽和失败源码定位。收到 `SourceChanged` 或 `SlotsChanged` 时重新采集。Stop 使旧票据失效。
- **待固定候选离屏验证。** `task_e5d2b23a` 在 Editor 接线与夹具合入后按工程规格 `docs/designs/script-play-hot-reload.md` §4 执行 HR-01～06，重点核对真实文件事件、DAP 恢复、动画队列扫掠及作者快照恢复，并回归 Player 启动和事件入口。原始证据写入 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/`。

## 脚本热重载｜Inspector 与 Console 状态及重试（`subtask_bb2e8f4f`）

- `crates/me-editor/src/{script_ui_state,inspector_script,inspector_script_input,console_panel}.rs` 使用共享回执展示待处理门控、受影响槽、活动代与失败阶段。失败日志沿既有 Console 源导航打开原始 JS／TS 位置，显式 Retry Hot Reload 交给 Editor 观测桥。Stop 清空当前回执。
- `crates/me-editor/src/script_debug_ui/{console,view,native/windows}.rs` 在断点保活视图读取桥接队列，队列可用性变化触发刷新。组合工作区执行 `cargo check --locked -p me-editor --message-format=short` 通过。首轮测试编译发现验证副本缺少桥接测试模块，且共享缓存命中旧版 `me-script`。补齐测试模块并调整目标包的测试调试信息设置后，沿用共享 `target/`。
- `cargo test --locked --offline -q -p me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 hot_reload_feedback_tracks_active_generation_mapped_failure_and_retry` 退出 0，1 项通过。覆盖暂停回执、活动代、TS 原始定位、同指纹自动提示一次、显式重试、200 px Inspector 动作命中、DAP 队列待处理及 Stop 清空。回执目录为 `tmp/docs-artifacts/script-play-hot-reload/subtask_bb2e8f4f/`，成功日志 SHA-256 为 `6c1c4c85366252d24c71e96d07acc80fde1c832ae2fbb016a3439c72d66a5843`。
- 合并父分支 `2887b52` 后，Game、Inspector 与 Console 共用 DAP Pending 判定，读取断点锁存、桥接队列及核心回执。以 `cargo test --locked --offline -q -p me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- hot_reload_feedback viewport_console_and_inspector_geometry_and_bindings` 定向复验，退出 0、3 项通过。覆盖锁存提示、419／620 px 暂停条、Inspector／Console 布局与原反馈流程。日志为 `tmp/docs-artifacts/script-play-hot-reload/subtask_bb2e8f4f/merge-2887b52/me-editor.log`，SHA-256 为 `fdd4d649d0e91909527c28ea56d3545c8c9946fa38af771b38c75925b8088e98`。
- 继续合并父分支 `0d92014` 时保留两侧台账。新增无头验证入口随 `cargo check --locked --offline -q -p me-editor --message-format=short` 通过编译，退出 0。日志位于 `tmp/docs-artifacts/script-play-hot-reload/subtask_bb2e8f4f/merge-0d92014/me-editor-check.log`。
- **待固定候选批次验证。** 在 HR-02／03／04／06 中合并核对真实保存和调试继续时的回执顺序，并按暂停与失败反馈走查单检查窄视图布局、重试入口和源导航命中。

## 组件脚本热重载｜无头验证入口与逐步回执（`subtask_c8d2096b`）

- `crates/me-editor/src/{headless_script_hot_reload.rs,headless_script_hot_reload/debugger.rs,headless_script_debugger.rs,headless_script_debugger/client.rs}` 复用生产 Play、手动 Step、Stop、热重载观察和 TCP DAP。由 `subtask_03f59cde` 声明模块并以 `if headless_script_hot_reload::run_if_requested(&args) { return; }` 接入入口。
- 从仓库根目录执行 `me-editor --nographics --verify-script-hot-reload <output-dir>`，Debug 快检使用 `cargo run --locked --offline -q -p me-editor -- --nographics --verify-script-hot-reload tmp/docs-artifacts/subtask_c8d2096b/verify`。每轮创建 `run-<id>/` 并复制固定夹具，`steps.jsonl` 按场景记录世界值、源码修订、代际、提交指纹、失败源码坐标、动画派发、DAP 栈与变量和作者快照。最后一行 `complete` 表示所有断言通过。
- 覆盖 HR-02～06 的三类回滚、失败与相同字节去重、保存合并、共享依赖移除／恢复／新增、全局入口门控、动画对照、手动 Step、DAP Pending／单步／重绑、Pending Stop 与磁盘新版本重启。重点核对冻结快照与恢复后的合格固定步时序。固定候选全矩阵由 `task_e5d2b23a` 执行。
- 本次共享 `target/` 联调 Debug 单包编译成功，无头执行完成 37 条回执，退出 `1`，唯一失败为 HR-02 `syntax-error` 的 TS 原始定位。F4 保留 Rev2，A 的 X 为 22、计数为 4。共享 `step.ts` 的 TS 错误经模块解析后降为 `ModuleEval`，`failure.original` 为空且 `source` 指向导入者 A。合流后用上述命令复测 `loader.rs` 模块解析与冻结源码探测的结构化诊断传递。
- 实测其余断言通过。三条失败路径回滚后均在 F5 恢复，重复指纹零换代。HR-05 对照和换代的 F2／F3 各派发一次，动画回滚数为 0。DAP 在 B.ts 原行 14 暂停、单步到 15，F3 唯一提交后原行 14 重绑且行 16 命中新局部变量。Pending Stop 零提交并恢复 X=0、三槽 `speed=7`、选择 A、脏标及撤销／重做各 1 条，下一次 Play 的 Rev2 F1 为 X=10。
- 原始证据为 `tmp/docs-artifacts/subtask_c8d2096b/verify/run-96e79d696bb3c81d523e9c8fa044606f/steps.jsonl`，SHA-256 `389603b7e4a2ec56dab11c132b12b28c59f13c7321bb955b5ae36e4c46e5bfab`。联调时直接接入约定的 `bool` 入口。父分支 `2887b52` 仍有 bridge 临时 `script_hot_reload_verifier` 编译门控，合流时需撤除该门控，使标准命令直接可运行。

## 组件脚本热重载 · 宿主事务（`subtask_ea5c00f6`）

- `crates/me-script/src/host_api/reload.rs` 向 hr-swap 提供 `ReloadHostBatch::new → run_module / run_callback → prepare → publish`，以及提交后使用的 `retire_read_only`。`prepare` 复查世界身份、脚本时间和宿主可见基线，`publish` 在同一独占世界借用下先应用宿主补丁，再通过调用方闭包发布槽表，随后按原回调来源释放日志。调用方在 `prepare` 前复核会话、修订与槽成员，在发布槽表时失效相关 VM 的宿主快照缓存。
- `crates/me-script/src/host_api.rs`、`host_api/`、`host_api.js` 和 `sdk_behavior.d.ts` 接入覆盖层、只读守卫及 `getSpriteColor`，`runtime_api.rs` 与 `session.rs` 分别复用快照比较和日志限流，`crates/me-scene/src/script_host.rs` 读取真实 Sprite 色值。每组至多暂存 4096 条操作与日志，文本及日志共 1 MiB，每条文本或日志至多 16 KiB。
- `cargo check --locked --offline -q -p me-scene --message-format=short` 和 `node --check crates/me-script/src/host_api.js` 均退出 0。
- `cargo test --locked -q -p me-script --lib reload_host_` 通过 8 项，退出 0。覆盖变换、文本和 Sprite 的顺序读回、后槽抛错和基线失效时整组零写入／零日志、无效写入、容量、Promise 与微任务拒绝、模块和退休只读，以及既有 Canvas 通知和动画队列保留。
- **待合入批次。** 用固定 Release 候选验证 HR-01、HR-02 和 HR-05，包含后槽初始化抛错、世界基线变化、只读退休、动画与 Canvas 队列连续。通过生产固定步入口同时复核会话与源码修订检查、相关 VM 快照失效和旧代继续运行。既有 Canvas 回调、动画事件、调试器和 Player 共用宿主路径按影响去重回归。规格见 [脚本热重载 §2.3～2.4](designs/script-play-hot-reload.md)。

## 组件脚本热重载｜冻结源码与依赖组（`subtask_513d2503`）

- 范围为 `crates/me-script/src/{loader.rs,loader/cache.rs,loader/revision.rs,loader/revision/,watcher.rs,vm_runtime.rs,lib.rs}`。源码工作线程用 `watcher::ScriptRevisionWatcher::poll` 合并通知与处理显式重试。Play 建立基线后，后续对照已生效的修订。每次候选编译与求值把同一 `Arc<source_revision::ScriptSourceSnapshot>` 作为 `ScriptSourceLoader`。发现依赖时复用 QuickJS 模块解析，冻结导入使用内存字节与现有 TS 转译、SourceMap。
- hr-vm 通过 `QuickJsVm::dependency_graph()` 取实际边，使用 `ScriptDependencyGraph::extend` 汇总各活跃 VM。hr-swap 用 `affected_groups` 选出受影响入口并纳入每个入口的全部槽，按 `entry_fault` 和 `stop_then_play` 门控。用 `group_fingerprint` 与 `should_report_failure` 合并重复错误反馈。发布边界调用 `is_current` 比对最新活跃图与当前盘上观测，失效时调用 watcher 的 `invalidate` 重新排队。
- **定向无头检查 7 项通过。** 候选 `fa257e038c129b7a94688723c47006fd4ddfb659` 执行 `cargo test --locked --offline -q -p me-script --lib source_revision` 退出 `0`。覆盖 50 ms 双读、最多 6 次重试、同内容去重、GUID 侧车移动、新 TS 依赖冻结、旧／新图分组、全局入口门控和提交前复核。隔离工程位于 `tmp/docs-artifacts/subtask_513d2503/`，单测结束后清理各自的工程子目录。待母任务验证 Editor 通知到提交队列、独立组发布、暂停与 Stop。集成风险是接线方需要保留已生效的基线并在安全步边界复核。

## 2D CPU 粒子碰撞 Inspector 与轨迹走查（`task_7609bf88`）

复核 `1d6d721` 冻结双端和 T1～T6／T5b 签收回执。四次隔离启动 Ready，固定 Editor 离屏五组轨迹两轮逐字节一致。同源 Inspector 专项 2/2 通过，覆盖层 31、单笔撤销、200 px 下五个控件中心命中。签收 `a57246c` 的窄栏夹具修正，P2DC-10 单项 1/1、Scene 预览 15/15 均退出 `0`，保留原退出 `101` 证据。已复算冻结 Editor 指纹及两套隔离工程的 28 项文件指纹。原生复核待交互式 Windows 桌面，范围含实际窗口与 DPI、层与预算、F2 Scrub 往返和障碍快照换代、预脏六要素恢复。逐项判定及复现命令见原视觉单。本条随碰撞母任务登记。 [原视觉单](designs/particles-2d-collision-ue.md#54-固定候选走查回填task_7609bf88) · [隔离工程与证据索引](../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_7609bf88/evidence-index.json)

## v2 · 矩形动画瓦片夹具与双端逐帧对账（`subtask_144ebaaa`）

- 范围为 `assets/tilemap-animated-tiles/` 和 `scripts/verify-animated-tiles.py`。九对资产及侧车与 `77419ec` 字节一致。`python scripts/verify-animated-tiles.py --fixture-only`、`--self-test`、`npm run check:asset-meta` 均通过。自测覆盖 61 步正例及 14 类拒绝，其中包括缺步、重步、未知层／块、上传越预算、冷抓计数和像素误差。
- `task_75a6d39a` 接入 [系统 §5.4](designs/tilemap-animated-tiles.md#54-当前接线与固定候选判据task_2f7bd767) 连续报告。两个输出目录各写 `frames.json` 和 `frames/F00.png` 至 `frames/F60.png`。报告根对象含 `host`（`editor` 或 `tile_player`）、`mode: "continuous"` 和 `frames`。按顺序写入 `step`（0～60）及 `layers` 对象，层名固定为 `AnimLayer`、`ConveyorLayer`。各层记录 `visible_chunks`、`culled_chunks`、`uploaded_chunks`、`uploaded_bytes` 和 `uploads`，其中 `uploads` 是 `{"chunk":[x,y],"bytes":n}` 的逐块数组，数据取自该帧实际上传点，包含零上传帧。字节统计为实际块实例数据（128 B／格），F00 共 10 块，AnimLayer 为 8 块／1408 B、ConveyorLayer 为 2 块／512 B。两端从各自空缓存开始，以同一缓存连续渲染；主轨迹采集每步一次，重复步零上传在独立探针中核验。
- **待集成候选验证。** `task_b6654b4e` 固定同一提交的 Release Editor、Player 和 CLI 后运行 `python scripts/verify-animated-tiles.py --binary-dir target/release --candidate <集成SHA>`。脚本按序执行 Editor `--nographics --verify-animated-tiles <out>/editor` 与 Player `--project <out>/editor/project --scene assets/tilemap-animated-tiles/scenes/Main.mscene.ron --width 320 --height 180 --frames 60 --nographics --out <out>/tile_player --animated-tiles-report <out>/tile_player`。可用 `--editor-report <Editor frames.json> --player-report <Player frames.json>` 单独复验主轨迹。风险为两端的真实上传遥测和连续报告仍需集成；同候选还需跑缺帧、缺基底、重烘焙、图集回源和 §5.4 的物理／阴影回归。证据目录为 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/`。

## Canvas 项目字体 Importer 与字体栈走查（`task_fdf19896`）

固定 `ef9ce8a` Release Editor 离屏控件走查退出 `0`，22 个隔离夹具文件指纹一致。真 TTC Apply 保持 GUID，失败保留侧车。200 px 下 Importer 7 个和 UiText 11 个控件中心命中，横向溢出 `0 px`。局部字体单笔撤销及热更光标通过，同源 `me-project` 字体配置定向测试 2/2。FA-01～08 复用已签收回执。实体输入、错误卡及四态页面逐键、混合 DPI 下实际栏宽与 IME 候选定位待交互式桌面补验。本条随字体母任务登记。 [原视觉单](designs/canvas-font-assets-ue.md#63-importer-与字体栈走查回填task_fdf19896) · [证据索引](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/evidence-index.json)

## 3D 关节 Inspector 与 Scene 锚点走查（`task_90092a0b`）

复核 `d2dfd15` 冻结双端和 QA 十对零差帧，按原视觉单回填 J3DUE-01～10 的离屏证据及差额。四工位隔离副本的 Main／BrokenRef 由同候选 Editor 无窗口打开，两次退出 `0` 且返回 Ready，9 个文件指纹保持。实际刚体绑定和手柄拖拽、窗口失焦与迟到松手、200 px 原生命中和键盘返焦、Scene 3D 选中态隔离及实际 DPI 待独立 Windows 桌面验证。本条随关节母任务登记。 [原视觉单](designs/physics-3d-joints-ue.md#53-inspector-与-scene-锚点走查回填task_90092a0b) · [证据索引](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_90092a0b/evidence-index.json)

## Hub 缓存诊断与恢复走查（`task_a11ee928`）

复核 `b8b7438` 冻结四程序与正式矩阵，HCU-01～10 逐项沿用离屏通过回执。另以同候选准备隔离工程，直接执行重建、检视及后台 Player Ready，三项退出 `0`。重建保持 14 个受保护文件和原时间戳，匹配 Ready 后才更新 `last_opened_at`。首次队列包装超时记录已留档。HCU-DESK-01 的资源管理器定位、真实窗口持锁、窄窗键盘返焦及混合 DPI 未执行，待独立 Windows 桌面复验。本条随 Hub 母任务登记。 [原视觉单](designs/native-hub-project-cache-ue.md#61-缓存诊断与恢复走查回填task_a11ee928) · [证据索引](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_a11ee928/evidence-index.json)

## Hub 离线安装 ZIP 预览与核验（subtask_09d46dc0）

变更范围为 `crates/me-hub/src/engine_package.rs`、`engine_package/`、`install.rs`、`install_probe*.rs`、模块接线及 Cargo 依赖。发行清单沿用 `path`、`size`、`blake3`，预览与目录复核使用发行工具的排序载荷指纹。受管暂存的路径及链接核验、流式解压、来源摘要、可取消的无窗口角色探测由本单提供。

定向测试实测 13 通过、0 失败。用发行工具候选 aa12f2d 的已构建程序生成 A、B，并把 A 改为 Stored 和反序条目。三包的 Hub 预览、暂存目录和工具载荷指纹一致，全部声明角色通过无窗口探测。样本及原始回执位于 `tmp/docs-artifacts/testing-batches/hub-offline-package/subtask_09d46dc0/packager-dgt320ct/report.json`。以该回执设置 ME_HUB_OFFLINE_FIXTURES、ME_HUB_OFFLINE_FIXTURE_A_HASH、ME_HUB_OFFLINE_FIXTURE_B_HASH 后运行 `cargo test --locked -q -p me-hub --bin me-hub -- engine_package install::probe::tests --include-ignored`。覆盖 HI-04 的路径冲突、重解析点、缺件与多件、等长损坏、限额、角色错配、超时、取消及重压缩。

**待批次验证。** 合流后使用固定 Release Hub 和两套发行包，复核错误回执、登记字节与旧安装指纹保持，以及写入失败或取消后的暂存回收。

## Hub 离线安装 CLI 与阶段控制（`subtask_afd00499`）

- 变更 `crates/me-hub/src/{cli.rs,cli/offline.rs,main.rs,state/retry_tests.rs}`。`engine import <package>` 输出一份 RON，成功及重复为 `0`，参数为 `2`，校验、冲突、事务或恢复失败为 `4`，受理取消为 `6`。`engine recover` 可独立运行恢复并输出 RON。`engine add` 在注册锁内核对安装身份。两处 Ready 重试夹具通过显式路径使用不完整的旧引擎，随后实际登记同构建的完整版本。
- 本次快检通过。接入包与事务源码后的 `cargo check --locked --offline -p me-hub --message-format=short` 退出 `0`。包含实际离屏入口的联调快照执行 `cargo test --locked --offline -q -p me-hub -- cli::offline::tests retry_reverify_accepts_only_current_snapshots_for_the_failed_role retry_late_engine_failure_uses_accepted_verification`，4 通过、0 失败。孤立子分支需要先合入包、事务和离屏验证源码，初次快检报 `E0583`／`E0425`。固定候选随 `task_43064184` 验证，重点核对暂停时事务日志、目录重命名和注册替换的顺序，以及已提交安装收到迟到取消的结果。
- HI-05／06 每次使用新的控制目录，保留其父目录和隔离状态目录。运行 `me-hub --state-dir <state> engine import <package> --phase-control <control> --pause-at <phase>`。省略 `--pause-at` 可只记录阶段。等 `<control>/<phase>.ron` 出现后核对其中的 `pid`、`cancellable` 和读字节数。创建同目录下的 `<phase>.continue` 可放行，创建 `<phase>.cancel` 可设置取消标志并放行。连接控制台的 Windows 实例也接收 Ctrl+C 或 Ctrl+Break。stdout 用于最终回执，阶段控制 I/O 诊断写入 stderr。
- HI-05 在 `Extracting`、`Verified` 暂停时发取消，核对 `Cancelled`、退出 `6`，并比对操作前后的注册和旧安装指纹。在 `Registered` 发迟到取消，核对 `Installed`、退出 `0`，且登记存在。HI-06 分别等 `Extracting`、`Renamed`、`Registered` 标记后按 `pid` 终止原进程，两次执行 `me-hub --state-dir <state> engine recover`。核对前两处注册原字节保持且孤立目录被清理，`Registered` 保留一次合法登记，随后重试导入并验证匹配 Ready。
- HI-07 运行 `me-hub --state-dir <state> --verify-hub-offline-ui <package> <output-dir>`，将控制目录、标准输出、退出码、离屏回执和指纹放在 `tmp/docs-artifacts/testing-batches/hub-offline-install/`。

## Hub 离线安装界面与离屏入口（`subtask_9af8b646`）

- `crates/me-hub/src/{installs_view.rs,installs_view/,state.rs,state/offline.rs,state/offline_tx.rs,input.rs,new_project_modal.rs,window.rs,headless_ui.rs,headless_offline.rs}` 接入文件预览、显式确认、字节进度、角色核验、提交区取消门禁、错误定位和恢复重试。State 直接绑定包与事务模块，并把 `Event`、`Report` 和恢复回执送回 Hub 线程。CLI 已接线 `headless_ui::verify_offline(store, package, output)`。
- `cargo test --locked --offline -q -p me-hub --message-format=short offline_installs_ui_routes_and_headless_states` 定向通过 1/1。联合候选对真实 ZIP 元数据执行 `--verify-hub-offline-ui`，离屏 10/10，200 px 下目标路径分为 4 行。短相位、取消、恢复和双构建卡片由受控事务事件驱动。联合回执 `tmp/docs-artifacts/subtask_9af8b646/combined/hub-offline-ui.ron` 的 SHA-256 为 `80b9ae07931b1e91bf592791d6e9a8804cbdb9f9b5a4cce4919da52f06a4b8ce`。
- 固定候选从已登记 A／B 的隔离 `state-dir` 运行 `me-hub --state-dir <dir> --verify-hub-offline-ui <package> <output>`。回执需满足 `registered_cards: true`、`real_preview: true`，并保留 200 px 路径换行。真实双包安装、中断恢复及 Ready 字段由 `task_43064184` 随 HI-01～07 验证。联调主要关注已登记卡片在发布短提交区的可浏览性，以及界面与 CLI 的诊断路径一致性。

## Hub 离线安装模块合流（`task_c5fa73e8`）

- `crates/me-hub/src/{engine_package*,offline_install*,catalog.rs,install*,cli*,installs_view*,state/offline*,headless_offline.rs}` 合流 ZIP 预览、受管导入与恢复、Installs 和 CLI。`crates/me-project/src/{lib.rs,paths.rs,publish*}` 提供原子写入、文件 ID 和无跟随访问。GUI 确认时复核身份、角色、载荷指纹及目标后，直接消费同一个只读 ZIP 句柄。失败回执的 `path` 指向出错文件或目录。
- `hub_projects.ron` 原子替换是正式提交点。恢复只使用已发布的日志和登记文件，受管写入区内能识别的原子写入暂存可清理。登记前取消或失败保持原登记与旧安装，已完成登记的中断只保留一次安装。项目启动继续使用已有 Ready 验证和最近时间更新。
- Windows 共享缓存单包快检 `cargo test --locked --offline -q -p me-hub --message-format=short -- engine_package offline_install cli::offline install_probe offline_installs_ui_routes_and_headless_states` 通过 26 项、失败 0 项。1 项子进程入口由中断用例单独调用。覆盖路径边界、等长损坏、角色错配、冲突、重压缩幂等、提交失败、取消、三处进程中断及原子写入残留。
- 首次 CLI 烟测在重复导入时遇到 Windows 拒绝访问，本次暂存回滚。原子替换现对 Windows 拒绝访问、共享冲突及锁冲突做有界重试。短时占用时继续原事务，超过重试窗口仍报失败并还原本次发布。两种占用场景均已通过回归。
- `cargo build --locked --offline -q -p me-hub --message-format=short` 产出 Debug Hub，SHA-256 为 `13a593ad588c4ad6fe65a3beff871b4ce5056150a5b09be4a2b87074b700da21`。在主工作区运行 `python -B tmp/docs-artifacts/testing-batches/hub-offline-install/task_c5fa73e8/smoke.py <冻结的 Debug Hub>`，使用两份已生成的无窗口角色夹具包，20 个场景通过。实际 CLI 核对退出 `0/2/4/6`、重压缩幂等、两处取消和三处进程中断后的重复恢复。旧登记及旧安装通过字节或指纹核对。夹具工程仅在匹配 Player Ready 后更新最近时间。`--verify-hub-offline-ui` 通过 10 项，读取真实 ZIP 预览与两张已登记构建卡，200 px 路径折成 4 行。产物位于 `tmp/docs-artifacts/testing-batches/hub-offline-install/task_c5fa73e8/integrated-aknszfx5/`，`summary.json` SHA-256 为 `b35dd4bcd4820b84ad70d4d401c0964dec5303743340ff34d508071c414371db`，`hub-offline-ui.ron` SHA-256 为 `bff5970a0b2abed35c2c95779d5b2cba313cbc82d3cfbdaede8f3c0937124703`。
- 固定 Release 双构建 HI-01～07 交 `task_43064184`，Installs 恢复反馈与视觉核对交 `task_40a99dea`。使用同版本不同 build ID 的正式引擎 A／B 包，核对角色、各阶段退出码、登记与旧安装指纹、锁定构建的 Ready 及 `--verify-hub-offline-ui` 回执。

## 矩形动画瓦片 Inspector 与 Palette 走查（`task_11c9133c`）

本轮复核 `e44e3e4` 冻结 Release Editor、复用的 `aa7a412` Player／CLI 和 25 个隔离夹具文件。AT-01～12 沿用 QA 签收的后台回执，覆盖创建、帧表、逐帧预览、混排保层、跨块笔刷、缺帧恢复、三档布局与 200 px 逻辑栏命中。DESK-AT-01～04 的真实拖放和自动滚动、窗口化双预览、中文 IME、混合 DPI 迁移未执行，待独立 Windows 桌面补验并登记实际窗口与 DPI。本条随既有母任务登记。 [原视觉单](designs/tilemap-animated-tiles-ue.md#64-inspector-与-palette-走查回填task_11c9133c) · [QA 台账](https://github.com/lyzardiar/MEgine/commit/6752400efeee154f5bad0ff8bea1379c152cea82) · [证据索引](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/evidence-index.json)

## 组件脚本热重载｜槽位代际与固定步原子提交（`subtask_46e5b4cc`）

- 范围为 `crates/me-script/src/{lib.rs,session.rs,lifecycle.rs,lifecycle/reload.rs,hot_reload.rs,anim_events.rs}` 及定向用例。Editor Play 以会话票据接收冻结修订。在常规固定步前复核源图、指纹、槽成员和活动状态，将可验证宿主补丁及槽 VM 代际一起发布。回调保留原调度和 Canvas 队列，动画派发回执记录槽代际。
- `task_c2a3081a` 在文件通知、焦点复核和显式重试时取 `script_reload_watch` 票据。工作线程用 `capture` 或 `ScriptRevisionWatcher::poll` 得到冻结修订，然后调用 `observe`／`retry`。DAP 暂停期间可由当前票据调用 `next_observation` 和 `has_queued_observation`。在暂停、Frame Debugger 冻结、手动 Step、DAP Step 前设相应 `ScriptReloadGate`，恢复常规固定步时设 `Running`。通过 `poll_script_reload`、`script_reload_status`、`drain_script_reload_receipts` 更新反馈。若收到 `SourceChanged` 或 `SlotsChanged`，使 watcher 失效并刷新票据及快照。Stop 自动关闭当前会话票据。
- 定向复现命令为 `cargo test --locked --offline -q -p me-script --lib hr_fixed_boundary_transaction_and_event_dispatch`，包级检查用 `cargo check -p me-script --message-format=short`。待批次验证涵盖真实 Editor 观测与调试门控、物理与动画队列宿主接线、玩家现有生命周期和事件入口。固定 Release 离屏验收按 `docs/designs/script-play-hot-reload.md` §4 执行 HR-01～06。
- 本次包级检查退出 `0`。以父分支 `ac40316` 的源码、宿主和候选 VM 实现验证本单，定向单测退出 `0`，1 通过、0 失败。通过项包括事务回滚、JS／TS 依赖组同时换代、状态白名单、失败去重与重试、最新修订、只读退休、延迟初始化、暂停与 Stop、动画跨代派发和作者字段保留。

## 组件脚本热重载｜DAP 暂停门控与断点重绑（`subtask_293f9602`）

- 范围为 `crates/me-editor/src/script_debug_ui.rs`、`crates/me-editor/src/script_debug_ui/{dap.rs,native.rs,native/windows.rs,view.rs}` 及 `crates/me-script/src/{debug_control.rs,debug_hook.rs,debug_protocol.rs,diagnostics.rs,hot_reload.rs,hot_reload_tests.rs,lib.rs}`。暂停通知早于 DAP `stopped` 事件，保活通过 Play 会话的 `ScriptReloadWatch` 读取排队观测。bridge 可用 `ScriptDebugUiState::reload_gate()` 取得暂停或单步门控，通过 `set_reload_watch` 传当前会话票据。提交仍由脚本固定步边界判断，DAP Stop 优先失效未提交修订。
- `cargo test --locked --offline -q -p me-script --lib hr_` 退出 `0`，2 通过、0 失败。定向用例从旧栈查询原始位置、断点和局部变量，StepOut 跨固定步继续旧代，Continue 后在下一合格步将断点从 `4:5` 重绑到 `5:7`，位置轨迹为 `1 → 2 → 12`，后续 Stop 使挂起票据失效。`cargo test --locked --offline -q -p me-script --lib reload_candidate_debugger_stays_quiet_until_new_source_map_is_published` 退出 `0`，1 通过、0 失败，确认初始化失败时旧映射仍可查询。`python scripts/check-arch.py` 通过，25 个 crate，20 项既有文件行数软告警。
- Editor 快检 `cargo check --locked --offline -q -p me-editor --message-format=short --config profile.dev.package.me-script.debug=1` 退出 `0`。默认参数的两次尝试分别遇到共享 `me-ecs` 指纹目录缺失、旧 `me-script` 元数据缺少热重载 API。单包配置在共享 target 生成当前工作树的 `me-script` 元数据后通过。
- **待固定候选验证。** 合入 Editor 文件监听与夹具后，按 `docs/designs/script-play-hot-reload.md` §3、§4 的 HR-06 通过生产无头 Editor 和 TCP DAP 复核 F2 暂停保存、旧栈和变量、Step 与 Continue、重绑断点事件及失败映射保留。覆盖断开后重新附加、从 Pending 执行 Stop、作者快照恢复和再次 Play 读取磁盘修订。既有 DAP 可用 `--nographics --verify-script-debugger tmp/docs-artifacts/testing-batches/script-play-hot-reload/dap-regression` 复验。风险集中在工作线程票据交接、同帧多固定步和 Play 代际切换。

## WAV／OGG 导入与 Inspector 原生走查（`task_b5dee2bf`）

复核 `72379da` 冻结三程序与 QA 的 AUD-01～12 回执，从 `native-fixture` 按原字节准备隔离夹具。`DESK-AUD-03` 的真实跨窗口拖拽、资源管理器替换／重命名，以及 `DESK-AUD-04` 的 `150%`／`200%` DPI 及 `200 px` 原生命中均未执行，待人工桌面。Mock 48 kHz 的草稿、试听、播控与离屏布局证据沿用 `task_2593f37f`（QA 台账提交 `31ee149`）。物理听测／热拔插由 `task_5f9e0128` 负责。本条随既有母任务登记。 [逐项走查](designs/audio-streaming-ue.md#importerinspector-走查回填task_b5dee2bf) · [证据索引](../tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/evidence-index.json)

### WAV／OGG 物理听测与热拔插（`task_5f9e0128`）

复核 `72379da` 冻结三程序、QA 音频回执及隔离副本，枚举到 USB 音频、S/PDIF 和显示器音频端点。`DESK-AUD-01` 的 WAV／OGG 接缝、Seek 和声像听感，以及 `DESK-AUD-02` 的物理拔出、Mock 徽章与重连 Retry 后实际出声均未执行。需人工在交互式 Windows 桌面监听并操作可断开的物理输出设备，记录实际端点、DPI、游标和结果。本条随已有母任务登记。 [物理设备回执](designs/audio-streaming-ue.md#物理听测与热拔插回执task_5f9e0128) · [证据索引](../tmp/docs-artifacts/testing-batches/audio-streaming/task_5f9e0128/evidence-index.json)

## v2 · 2D 单向平台物理内核交接（`task_aafc201b`）

物理实现位于 `crates/me-physics/src/{lib.rs,one_way2d.rs,world2d.rs,world2d/one_way.rs,world2d/step.rs}`，定向测试位于 `one_way2d_tests.rs`。按 [物理规格](designs/physics-2d-one-way-platform.md) 和 [编辑器规格](designs/physics-2d-one-way-platform-ue.md) 衔接 QuickJS（`subtask_7fbdf28a`）、Scene（`subtask_6ce1c2f4`）和双端夹具（`subtask_8ee67015`）。

- **QuickJS**。先以关联函数 `PhysicsWorld2D::can_allow_one_way_pass_through(world, actor, platform, duration_sec)` 做只读校验，回调成功后按顺序执行 `allow_one_way_pass_through(&mut self, world, actor, platform, duration_sec)` 或 `clear_one_way_pass_through(&mut self, actor)`。注册可在同步前执行，应用时再读实时 ECS。固定步脚本提交须先于 `PhysicsFixedUpdate`。
- **Scene**。从 `me_physics` 导入 `OneWayPlatform2D`、`effective_one_way_normal_2d(&platform, &local, &world_transform) -> Vec2`。使用 `sanitized()` 和 `has_valid_local_up()` 校验作者参数。运行期遥测用 `one_way_platform_has_active_hooks(platform)`、`one_way_pass_through_actor_count(platform)`。
- **夹具**。用 `is_one_way_pass_through_active(platform, actor)`、`one_way_pass_through_count()`、`body_is_sleeping(actor)` 与实体事件读取固定步结果。顺序为同步几何与钩子、推送姿态、唤醒、Rapier 过滤与求解、计时与几何保持回收、事件汇总、回写姿态。零步同步仅刷新对象与查询几何，`reset_physics_2d` 清空会话状态。

**后台内核检查通过。** `cargo test --locked --offline -q -p me-physics --lib` 退出 `0`，34 通过、0 失败，其中 13 项为单向平台定向测试。涵盖正面支撑、逆向轨迹、侧擦及跳高不足、CCD 双侧、旋转镜像、休眠首步下穿及重入、通配收敛、传感器、目标移除、双平台合取、瓦片换块事件连续性、热编辑与旧双向碰撞。首次逆向对照暴露 Rapier 自动 CCD 的位移夹停。修复后由配对钩子过滤扫掠，并在步末以实际几何距离判定重叠保持。架构检查和资产配对检查均退出 `0`。

**待双端批次验证。** 由 `task_24da8d85` 合并后，按夹具任务的 Editor `--nographics --verify-physics-2d-one-way` 与 Player 无窗口报告入口跑 S1～S8，同步核对 QuickJS 提交顺序、Scene 归档、Play/Pause/Step/Stop 与事件序列。作者态和视觉验收由 `task_d1d34dc3` 跟进。跨端签名接线和联编是当前集成风险。本条随双端母任务汇总功能计数。

## MEngine v2（`rewrite/v2` 分支）

批次 4、批次 5 已结算通过，Canvas 2D 进入下一批。详见 [v2 批次 4 验证记录](#v2-批次-4-验证记录2026-11-30)。

| 里程碑 / 任务 | 变更路径 | 验证范围与命令 | 实机结论与产物路径（Ultra 7 265K / RX 6800 XT, Release） | 状态 |
| --- | --- | --- | --- | --- |
| M0 底座与 M0.1 ECS Spike | `Cargo.toml`、`package.json`、`.gitignore`、`.githooks/pre-commit`、`scripts/check-arch.py`、`crates/{me-base,me-jobs,me-ecs,me-app,me-platform}/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-ecs --example m0_ecs_spike` | `check-arch` 5 crate 0 告警通过；`clippy -D warnings` 0 告警通过；单测 13/13 全通；M0.1 Spike 全项达标：100k 静止 `0.0880ms`（<0.10）、100k 层级并行 Transform `0.8148ms`（<1.00）、10k 安全 Pod 打包 `0.0269ms`（<0.05）/ 写回 `0.0439ms`、100k `SpaceGrid2D` + 10k `RingDiffuse` `1.2256ms`（<1.50）；锁定 `bevy_ecs 0.20.1` + `bevy_tasks 0.20.1`。本地产物：`tmp/docs-artifacts/M0/m0_ecs_spike.json` | **M0 里程碑验收通过** |
| M1 资产管线、无 ECS `me-gpu`、`me-render` 与 `me-player` | `Cargo.toml`、`crates/{me-asset,me-gpu,me-render,me-player}/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-gpu --example m1_gpu_verify`；`cargo run --release -p me-player -- --headless-capture tmp/docs-artifacts/M1/player_pbr.png` | 9 crate 架构红线通过、`clippy -D warnings` 0 告警、单测全通（含真 GPU PBR 与 BC7/rkyv/RenderGraph）；上游 `wgpu 30.0.2` RX 6800 XT `Bindless(4096)`/`BC7`/`MDI` 全开且 `CoreRenderBundle` 释放回归通过；200k `QuadInstance` @1440p `1.069ms`（**935.4 FPS**）；100×512 BC7 并发烘焙 `0.18s`（**540.9 MB/s**），热 `rkyv+mmap` 加载 **`15.91ms`**；`me-player` 离屏出图 `mean_luma=0.763`。本地产物：`tmp/docs-artifacts/M1/` | **M1 里程碑验收通过** |
| M1.5 统一事务场景 `me-scene` 与无头 `me-agent` | `Cargo.toml`、`crates/{me-scene,me-agent}/**` | `python scripts/check-arch.py`；`cargo clippy -p me-scene -p me-agent --all-targets -- -D warnings`；`cargo test -p me-scene -p me-agent --lib` | 11 crate 架构红线通过；`me-scene` 原子 `TransactionLog` 失败回滚与单步 `Ctrl+Z` Undo/Redo 通过；`me-agent` 真机 GPU 无头 MCP 端到端闭环（建景 → `spatial.ground_snap` → `Lit`/`Depth` 确定性截帧 → `ReadOnly` 沙箱拦截 → `tx.rollback` + `127.0.0.1` Bearer/Origin 校验）全通 | **M1.5 里程碑验收通过** |
| M2 / M2.5 物理零 ECS `me-ui` 与独立 `me-ui-bridge` | `Cargo.toml`、`crates/{me-ui,me-ui-bridge}/**` | `python scripts/check-arch.py`；`cargo clippy -p me-ui -p me-ui-bridge --all-targets -- -D warnings`；`cargo test -p me-ui -p me-ui-bridge --lib` | 13 crate 架构红线通过（`me-ui` 物理零 ECS 依赖强制验证）；`taffy` 嵌套 Flex 布局与命中测试、`cosmic-text` 中英文混排、`DockWorkspace` 单窗分屏 + 多窗浮动分离、10 万行 O(1) `VirtualList`、`me-agent` 通过 `UiAutomationToolProvider` + AccessKit 快照查询与命中测试全部通过 | **M2 / M2.5 里程碑验收通过** |
| M3 纯 Rust 原生编辑器 `me-editor`、Copilot 与 IBL/Bloom/SSAO | `Cargo.toml`、`crates/me-render/src/{post_fx,gizmo,lib}.rs`、`crates/me-editor/**` | `python scripts/check-arch.py`；`cargo clippy -p me-render -p me-editor --all-targets -- -D warnings`；`cargo test -p me-render --lib post_fx`；`cargo run --release -p me-editor -- --verify-m3` | 14 crate 架构红线通过、`clippy -D warnings` 0 告警；RX 6800 XT Compute Cubemap IBL + Dual-Kawase Bloom + 半分辨率 SSAO 实机调度通过；3 视口（Scene/Game/Camera）零拷贝 @1440p **`2.394ms`（417.6 FPS，目标 ≥120）**；10k 实体 Play Mode 快照 **`0.933ms`（目标 <5ms）** / 恢复 `4.565ms`；Copilot + AccessKit + 统一 `TransactionLog` Undo 全部通过。本地产物：`tmp/docs-artifacts/M3/m3_editor_verify.json` | **M3 里程碑验收通过** |
| M4 运行时全功能：`me-script` / `me-physics` / `me-audio` / `me-anim` | `Cargo.toml`、`crates/{me-script,me-physics,me-audio,me-anim}/**` | `python scripts/check-arch.py`；`cargo clippy -p me-script -p me-physics -p me-audio -p me-anim --all-targets -- -D warnings`；`cargo test -p me-script -p me-physics -p me-audio -p me-anim --lib`；`cargo run --release -p me-script --example m4_script_bench` | 18 crate 架构红线通过（`me-script` 零 `serde_json` 强制通过）、`clippy -D warnings` 0 告警、单测 5/5 全通（QuickJS-NG 热重载 + `@mengine/sdk` `.d.ts` 生成、Rapier 3D 落地与射线 + 2D 重力、Kira 无头空间音频与 LRU 驱逐、GPU 骨骼调色板交叉淡入 + Timeline）；10k 实体 QuickJS-NG POD 批处理 **`4.719ms`（211.9 FPS，目标 ≥120）**（打包 `0.031ms` / JS `4.643ms` / 回写 `0.045ms`），单实体回调基线 `1.138ms`。本地产物：`tmp/docs-artifacts/M4/m4_script_bench.json` | **M4 里程碑验收通过** |
| M5 `me-cli`、外部插件 SDK、`samples-v2/` 与全栈基准 | `Cargo.toml`、`crates/me-cli/**`、`crates/me-render/src/{lib,passes,pbr_pipeline}.rs`、`crates/me-asset/src/cooker.rs`、`plugins/me-plugin-sample/**`、`samples-v2/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`me-cli new`/`build` + 独立 `me-player.exe`；`me-cli agent-serve --stdio`；`me-cli bench --scene samples-v2/orca-suntemple --out tmp/docs-artifacts/M5/m5_bench.json` | 全工作区 19 个核心 crate `check-arch.py` **0 错 0 警**、20 crate `clippy -D warnings` **0 告警**、全库单测 **31/31 全通**（含 `plugins/me-plugin-sample` 零内核耦合反射+MCP 扩展验证）；`me-cli build` 独立 Windows Player 打包出图通过；`agent-serve --stdio` MCP `2025-03-26`（11 工具）通过；AAA UE4 Sun Temple（147 张 PBR 贴图 BC7/BC5 + 48 个 GLB 共 606,376 面）冷烘焙 **`0.66s`（140.3 MB/s）**、全量热 `rkyv+mmap` 加载 **`127.41ms`**；RX 6800 XT 1440p PBR 256 物体 **`0.779ms`（1283.3 FPS）**；全栈 1k 联动（ECS+QuickJS+Rapier3D+Kira+Anim）**`0.601ms`（1663.2 FPS）**。本地产物：`tmp/docs-artifacts/M5/` | **M5 里程碑验收通过（v2 全里程碑闭环）** |
| M6 60.6 万面真实 GPU 渲染、编辑器交互、紧凑脚本提速、跨端导出与 glTF 外部插件 | `Cargo.toml`、`crates/{me-ecs,me-script,me-render,me-editor,me-cli}/**`、`plugins/me-plugin-gltf-scene/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-script --example m4_script_bench`；`me-cli build --target web-wasm/android`；`me-cli bench --scene samples-v2/orca-suntemple --out tmp/docs-artifacts/M6/m6_bench.json` | 19 核心 crate `check-arch.py` 0 错 0 警、21 crate `clippy -D warnings` 0 告警、全库单测 **32/32 全通**（`plugins/me-plugin-gltf-scene` 通过 MCP 0.34s 导入 48 个 Sun Temple GLB / 606,376 面）；QuickJS-NG 10k 实体紧凑 28B 位置批处理 **`2.181ms`（458.5 FPS，较全量提速 1.97x）**；`me-editor` 补齐 `W/E/R` Gizmo、`1/2/3` 调试视图、`Space` Play Mode、`Ctrl+Z/Y` 统一撤销、`WASD+QE` 漫游与 BVH 拾取；`me-cli build` 实测通过 `web-wasm`（BLAKE3 清单）与 `android`（Gradle/NDK 壳）导出；RX 6800 XT 实机渲染真实 **48 网格 / 606,376 三角形 Sun Temple @1440p 仅 `1.813ms`（551.7 FPS，`mean_luma=0.658`）**。本地产物：`tmp/docs-artifacts/M6/` | **M6 里程碑验收通过** |
| M7 VS Code 级 AI Agent、贴图+TBN PBR、`UiTextRenderer`/零拷贝视口合成与整窗视觉精修 | `crates/{me-agent,me-gpu,me-ui,me-render,me-scene,me-editor,me-cli}/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --verify-m3`；`cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/M7/editor_full_ui.png`；`cargo run --release -p me-cli -- bench --scene samples-v2/orca-suntemple --out tmp/docs-artifacts/M7/m7_bench.json` | 19 核心 crate `check-arch.py` **0 错 0 警**、21 crate `clippy -D warnings` **0 警**、全库单测 **33/33 全通**（新增 `vscode_agent_sessions_modes_mid_task_steering_and_checkpoint_undo` 覆盖多会话持久化、`Ask` 只读拦截、任务中途 FIFO 转向队列、上下文芯片解析与按轮次事务撤销点）；`me-gpu` 补齐 `UiTextRenderer`（sRGB 线性校准）与零拷贝 `ViewportBlitRenderer`；`me-editor` 1600×900 整窗实图（含 VS Code 图 1 同款 Agent 面板 + 3D 视口合成 + `cosmic-text` 字形）肉眼 2 轮精修通过，3 视口+SDF+字形 @1440p **`1.530ms`（653.8 FPS）**、10k Play 快照 **`1.313ms`**；`me-render` 接入 64 层 2D 纹理数组 Albedo+TBN 法线贴图，606,376 面贴图版 UE4 Sun Temple @1440p **`1.909ms`（523.7 FPS）**。本地产物：`tmp/docs-artifacts/M7/` | **M7 里程碑验收通过** |
| M8 编辑器实用化大改：排版缓存提速 27x、3D 网格/Gizmo/轨道相机、全可编辑 Inspector 与真打字 IME | `crates/me-ui/src/text.rs`、`crates/me-render/src/{overlay,lib}.rs`、`crates/me-editor/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --verify-m3`；`cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/M8/editor_upgraded.png` | 19 核心 crate `check-arch.py` **0 错 0 警**、21 crate `clippy -D warnings` **0 警**、33/33 单测全通；`TextEngine` 增加排版结果缓存后，含 `UiTree` 重建 + 文本 + 3D 无限网格/XYZ Gizmo 完整实时帧耗时从 `30.66ms`（32.6 FPS）暴降至 **`1.130ms`（884.7 FPS，提速 27x）**；补齐 RMB 轨道/MMB 平移/滚轮缩放/`F` 聚焦、Hierarchy 搜索/增删复制、可拖拽 Scrub + 色板 + 滑块的 Inspector、`Assets` 真实磁盘浏览/`Console`/`Profiler` 实时柱图/`Undo History` 多标签底栏、一键加载 60.6 万面 Sun Temple 以及全键盘打字与中文 IME 路由。本地产物：`tmp/docs-artifacts/M8/editor_upgraded.png` | **M8 编辑器实用化验收通过** |
| M9 Cocos PinK × Unity 旗舰 IDE 重构、独立 Overlay 图层与桌面真 FPS 修复 | `crates/me-ui/src/{tree,paint}.rs`、`crates/me-render/src/shaders/tonemap_agx.wgsl`、`crates/me-editor/src/**` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --verify-m3`；`cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/M9/editor_pink_unity.png`；`--open-menu gameobject` 浮层验证 | 19 核心 crate `check-arch.py` **0 错 0 警**、21 crate `clippy -D warnings` **0 警**、33/33 单测全通；新增 `me-ui` Overlay Z 层与绝对定位/左对齐按钮文本，`EditorCompositor` 分离基础与 Overlay 独立缓冲消除同编码器写入覆盖；重构 40px 旗舰顶栏（`File/Edit/GameObject/Window` 真下拉菜单 + 居中场景/播放胶囊 + `PinK/Cobalt/Mint` 主题切换）、44px 左侧 Activity Rail、4 条可拖拽分栏条、多标签中心工作区（`Scene/Game/Animator/Timeline` + 磨砂 3D HUD + `+X/+Y/+Z/3D` 视角预设）、Unity×PinK 可折叠 Inspector（红绿蓝竖条 Vec3 槽位 + 细轨圆点滑块 + Albedo 预览条 + `+ Add Component` 浮层）、双栏类型色带资产浏览器与 24px 底部状态栏；桌面窗口改用 `Mailbox`/`Immediate`/`AutoNoVsync` 并分离 swapchain 等待与 CPU 耗时且默认选中 `HeroSphere`；1440p 完整实时帧 **`1.054ms`（948.7 FPS，`text_quads=1037`）**，10k Play 快照 **`1.495ms`**。本地产物：`tmp/docs-artifacts/M9/` | **M9 PinK × Unity 旗舰重构验收通过** |
| M10 参考图级专业 IDE 节点树、平铺紧凑属性面板与实时 GPU 3D 材质球 Preview | `crates/me-render/src/{extract,lib}.rs`、`crates/me-editor/src/{compositor,console_panel,controls,inspector_panel,main,panels,state,theme_ext,viewport_tabs,workspace}.rs` | `python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --capture-editor tmp/docs-artifacts/M10/editor_default.png`；`--suntemple`；`--agent-tab`；`--verify-m3` | 19 核心 crate `check-arch.py` **0 错 0 警**、21 crate `clippy -D warnings` **0 警**、33/33 单测全通；保留 OLED + PinK 主体配色，重构双层顶栏（28px 菜单栏 + 32px 工具条）、38px 侧边导轨、左列上下拆分树（Hierarchy 分组折叠树 + Assets 目录树）、2px 顶部 PinK 标签指示条与停靠式 28px 视口子工具栏、Console 过滤胶囊与时间戳日志、右侧 `Inspector | Agent` 标签页（含 `Transform` Position/Rotation/Scale、`Mesh Filter`、`Mesh Renderer`、`Surface Inputs` 行内细轨滑块配右侧数值框）以及底部第二路真实 GPU 3D 材质球 `Preview` 视口（`EditorCompositor` 拆分双 `ViewportBlitRenderer` 消除同编码器 uniform 覆盖，支持 SunTemple 大理石贴图实时球面预览）；1440p 完整实时帧 **`0.981ms`（1,019.0 FPS，`text_quads=1105`）**，10k Play 快照 **`1.010ms`**。本地产物：`tmp/docs-artifacts/M10/` | **M10 参考图级专业 IDE 验收通过** |
| M11 编辑器按 Cocos PinK 工作区重设计（树形 Assets + Unity 式 Project 面板）| `crates/me-ui/{assets/fonts/{lucide.ttf,LUCIDE-LICENSE.txt},src/{icons,text,tree,paint,lib}.rs}`、`crates/me-agent/src/session.rs`、`crates/me-editor/src/{kit,asset_db,control_actions,project_panel,workspace,panels,viewport_tabs,inspector_panel,agent_panel,console_panel,controls,state,theme_ext,main}.rs` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy -p me-ui -p me-agent -p me-editor --all-targets -- -D warnings`；`cargo test -p me-ui -p me-agent -p me-editor`；`cargo run --release -p me-editor -- --verify-m3`；`--capture-editor` 默认 / `--open-menu edit` / `--project-dir Models --chat-tab` / `--project-dir Textures --project-zoom 32` / `--bottom console --open-menu mesh` / `--suntemple`。待批次：全工作区 clippy/test；桌面实机交互（无边框标题栏拖动/双击最大化/边缘缩放、悬停、滚轮分区滚动、树与网格双击打开、分栏拖拽、IME 输入、Play/Stop）；与 M10 的 1440p 帧耗时同机对比 | 快速检查：check-arch 19 crate 0 警、clippy 0 警、me-ui 6/6 + me-agent 2/2 通过，`--verify-m3` PASS（1440p 完整帧 `1.149ms`，`text_quads=586`）。改动：`me-ui` 内嵌 Lucide 图标字体（ISC）与 `Icon` 控件、Sans/Semibold/Mono/Icon 字体角色、显式对齐与单行省略、align/justify/分边 padding，并修复整块越界子树被视为“不裁剪”的绘制缺陷；编辑器改为 PinK 结构（自绘标题栏 + 居中 Play/Stop、Activity Bar、GAME SIDEBAR 真实父子 Hierarchy 与资源树、场景浮动工具条与随相机实时的方向球、INSPECTOR/CHAT、PROJECT/CONSOLE 底部面板、错误/警告状态栏），新增 Unity 式 Project 面板（Favorites、文件夹树、面包屑、范围搜索、缩略图网格/列表与缩放滑条）；移除 Activity Rail 文字按钮、SunTemple/主题按钮、Animator/Timeline 假内容、Tag/Layer/色板、全局阴影开关、无效 Pivot/Space/Snap 开关、固定时间戳与写死后端、Agent 默认 main.rs 附件。本地产物：`tmp/docs-artifacts/editor-redesign/` | **已提交，待批次验证**（v2 批次计数 1/3） |
| UNITY-01 Unity 顶栏菜单、`Play/Pause/Step` 仿真闭环、三层 Popup 合成与 4 套工作区布局 | `crates/me-app/src/lib.rs`、`crates/me-scene/src/transaction.rs`、`crates/me-ui/src/{tree,paint}.rs`、`crates/me-editor/{Cargo.toml,src/{compositor,control_actions,controls,inspector_panel,kit,main,menus,panels,project_panel,scene_ops,state,theme_ext,viewport_tabs,workspace}.rs}` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy -p me-ui -p me-app -p me-scene -p me-editor --all-targets -- -D warnings`；`cargo test -p me-ui -p me-app -p me-scene --lib`；`--capture-editor`（Default / GameObject 菜单 / Wide + Playing）。待批次：全工作区 clippy/test、`--verify-m3`、桌面实机 Play/Pause/Step 与 4 套布局交互 | `check-arch` 19 crate 0 错 0 警、`clippy -D warnings` 0 警、`me-ui`(6/6)+`me-app`(1/1)+`me-scene`(1/1) 全通；接入 `me-physics`/`me-audio`/`me-anim`/`me-script` 运行时与编辑态零漂移 `tick_edit_only`；实现完整 Unity 7 顶栏菜单（`File/Edit/Assets/GameObject/Component/Window/Help`）、居中 `Play/Pause/Step` 传输条与 Play 态顶/底栏着色、4 套 Layout（`Default/2 by 3/Tall/Wide`）及独立 Popup 顶层合成消除 HUD 图标穿透。本地产物：`tmp/docs-artifacts/unity-align/01_*.png` | **已提交，待批次验证**（v2 批次计数 2/3） |
| UNITY-02 `Scene \| Game` 独立双视口、可拖拽 3D Gizmo（移动/旋转/缩放/局部世界/网格吸附）与灯光/相机线框 | `crates/me-render/src/{extract,gizmo,overlay,lib}.rs`、`crates/me-editor/src/{asset_import,compositor,control_actions,controls,gizmo_drag,headless,main,scene_camera,scene_ops,state,theme_ext,viewport_tabs}.rs` | 批次 1 合并验证（M11 + UNITY-01 + UNITY-02）：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --verify-m3`；`--capture-editor`（Translate / Rotate / MainCamera Frustum+Scale / Game 16:9+Stats） | **批次 1 全项验收通过**：19 crate `check-arch` 0 错 0 警、21 crate `clippy -D warnings` 0 警、全工作区单测 **34/34 全通**；RX 6800 XT 1440p 完整帧 **`1.143 ms`（875.2 FPS，`text_quads=602`）**，10k Play 快照 **`1.664 ms`**（<5ms 目标）/ 恢复 `4.669 ms`。Scene 独立编辑器相机与 `MainCamera` 解耦，支持 Q/W/E/R 3D Gizmo 拖拽（Global/Local + Grid Snap + 原子 Undo）、灯光/相机线框及 Game 5 宽高比/Stats 浮层。本地产物：`tmp/docs-artifacts/unity-align/02_*.png` | **批次 1 验收通过**（M11/UNITY-01/UNITY-02 结算） |
| UNITY-03 Unity 级 Hierarchy（`SceneActive/Layer/Static`、眼睛可见性/拾取锁定、右键菜单、`F2` 内联重命名、拖拽重挂父子与 `t:` 类型搜索） | `crates/me-scene/src/{format,transaction,lib}.rs`、`crates/me-editor/src/{control_actions,controls,headless,keyboard,main,menus,panels,scene_ops,state,theme_ext}.rs` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy -p me-scene -p me-editor --all-targets -- -D warnings`；`cargo test -p me-scene --lib`；`--capture-editor`（右键菜单 / `F2` 内联重命名 / `t:light` 类型搜索）。待批次：全工作区 clippy/test 与桌面拖拽重挂/键盘导航实操 | `check-arch` 19 crate 0 错 0 警、`clippy -D warnings` 0 警、`me-scene` 单测通过；新增可序列化 `SceneActive`/`SceneLayer`/`SceneStatic` 与 `SetParent` 环路防护；Hierarchy 新增行首可见性（Eye）与拾取锁（Lock）、失活节点置灰、场景脏标记 `*` 与数量徽标、右键菜单、行内 `F2` 重命名、拖拽重挂父子、`t:` 类型搜索及方向键导航，并拆分 `keyboard.rs` 保持全文件 <600 行。本地产物：`tmp/docs-artifacts/unity-align/03_*.png` | **已提交，待批次验证**（v2 批次 2 计数 1/3） |
| UNITY-04 Unity 全量 Inspector（Active/Static/Tag/Layer/Lock、数值可输入、交互拾色器、物理/音频/动画组件、资产检视器与实时 3D 材质预览球） | `crates/me-editor/src/{color_picker,control_actions,controls,headless,insp_widgets,inspector_actions,inspector_components,inspector_panel,keyboard,main,menus,scene_ops,state,theme_ext,workspace}.rs` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy -p me-editor --all-targets -- -D warnings`；`--capture-editor`（Color Picker + 实时 3D 材质预览球 / Rigidbody+Collider+Audio 组件 / HDR 资产检视器）。待批次：全工作区 clippy/test、`--verify-m3` 与桌面实时数值输入/拾色/组件删改实操 | `check-arch` 19 crate 0 错 0 警、`clippy -D warnings` 0 警；实现 Unity 顶栏 Lock 锁、Active/Static/Tag/Layer 头、名称与 Transform 点击数字输入+等比缩放锁、Popup 层 RGBA+12 色板拾色器、全量真实组件面板（MeshRenderer/DirLight/PointLight/Camera/Rigidbody3D/Collider3D/AudioSource/AudioListener/TimelinePlayer 含组件删除）、资产检视器以及底部第二视口（`view_id: 1`）实时 GPU 3D 材质球预览。本地产物：`tmp/docs-artifacts/unity-align/04_*.png` | **已提交，待批次验证**（v2 批次 2 计数 2/3） |
| UNITY-05 Unity 级 Project 浏览器（`+` 新建/类型筛选/单双栏切换/右键菜单/扩展 Favorites）与 Unity Console（独立开关/折叠 `xN`/Play清屏/Error Pause/详情栏） | `crates/me-editor/src/{asset_db,console_panel,control_actions,controls,headless,menus,project_panel,scene_ops,state,theme_ext}.rs` | 批次 2 合并验证（UNITY-03 + UNITY-04 + UNITY-05）：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`cargo run --release -p me-editor -- --verify-m3`；`--capture-editor`（Project Models + Type 筛选 / Console Collapse `x3` + 详情栏） | **批次 2 全项验收通过**：19 crate `check-arch` 0 错 0 警、21 crate `clippy -D warnings` 0 警、全工作区单测 **34/34 全通**；RX 6800 XT 1440p 完整帧 **`1.254 ms`（797.3 FPS，`text_quads=707`）**，10k Play 快照 **`1.172 ms`** / 恢复 `4.968 ms`。Project 新增 `+` 新建资产菜单、7 类 Type 筛选、单/双栏切换、右键复制/删除/定位与全量 Favorites；Console 对齐 Unity 独立开关/折叠 `xN`/Play 清屏/Error Pause/详情栏。本地产物：`tmp/docs-artifacts/unity-align/05_*.png` | **批次 2 验收通过**（UNITY-03/04/05 结算） |
| UNITY-06 Unity 工具窗口全补齐：Profiler 实时帧图、Timeline 关键帧轨道、Lighting 面板及 Project Settings / Build Settings / Undo History 模态窗 | `crates/me-editor/src/{color_picker,control_actions,headless,inspector_panel,keyboard,lighting_panel,main,menus,modal_windows,profiler_panel,project_panel,state,theme_ext,timeline_panel,tool_actions,viewport_tabs,workspace}.rs` | 最终全量验收：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace --lib`；`.\target\release\me-editor.exe --verify-m3`；`--capture-editor`（`06_profiler` / `06_timeline` / `06_lighting` / `06_project_settings` / `06_build_settings` / `06_undo_history`）。待人工桌面交互：多屏实机键鼠连续操作体验 | **最终全量验收通过**：19 crate `check-arch` **0 错 0 警**、21 crate `clippy -D warnings` **0 警**、全工作区单测 **34/34 全通**；RX 6800 XT 1440p 完整帧 **`1.251 ms`（799.3 FPS，`text_quads=707`）**，10k Play 快照 **`1.164 ms`**（<5ms 目标）/ 恢复 `4.453 ms`。新增 Profiler（Record/Clear/60&120FPS 预算线 + 真实 ECS/Render/Physics/Audio KPI + 柱状帧图）、Timeline（直连 `me_anim::TimelinePlayer` 播控/步进/增删关键帧/标尺与位置旋转双轨）、Lighting（Sky/Shading/Sun 方向光仰角方位角强度阴影 + PointLight 列表）以及 Popup 顶层三大模态窗（Project Settings / Build Settings / Undo History），全部 6 张截图目视复检通过。本地产物：`tmp/docs-artifacts/unity-align/06_*.png` | **最终全量验收通过（Unity 编辑器对齐闭环）** |
| UNITY-07 Unity 编辑器真对齐重构（Phase 1）：递归动态 `DockWorkspace`、多级级联右键菜单、Project 全区域右键/`F2` 重命名、三段式 Mesh 检视器+双模 3D 预览与深度遮挡网格 | `docs/designs/unity-editor-alignment.md`、`docs/images/unity-{dock-workspace,cascading-menus,mesh-inspector}-spec.svg`、`crates/me-ui/src/{dock,dock_presets,icons,lib}.rs`、`crates/me-render/src/{extract,gizmo,lib,overlay,passes,pbr_pipeline,primitives,shaders/{pbr_forward,shadow}.wgsl}`、`crates/me-scene/src/format.rs`、`crates/me-editor/{Cargo.toml,src/{asset_db,asset_import,compositor,context_menus,control_actions,controls,controls_ctx,dock_host,headless,insp_widgets,inspector_actions,inspector_components,inspector_panel,keyboard,kit,main,menu_engine,menus,mesh_inspector,panels,project_panel,scene_ops,state,theme_ext,viewport_tabs,workspace}.rs}` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test -p me-ui -p me-render -p me-scene -p me-editor --lib --bins`；`cargo run --release -p me-editor -- --verify-m3`；7 组 `--capture-editor` 实机 GPU 截图目视复核。待批次：全工作区 `cargo test --workspace` 与桌面窗口键鼠连续拖拽分屏/悬浮窗缩放/级联悬停/3D 预览旋转实操 | `check-arch` 19 crate **0 错 0 警**（全文件 <600 行）、全工作区 `clippy -D warnings` **0 警**、定向单测 **14/14 全通**；RX 6800 XT 1440p 完整帧 **`1.388 ms`（720.4 FPS，`text_quads=1259`）**，10k Play 快照 **`1.484 ms`** / 恢复 `4.681 ms`；落地全量 10 面板递归动态 Dock（五向拖拽分屏/合并、`FloatingDockWindow`、`Shift+Space` 最大化、`2 by 3` `Scene+Game+Preview` 三视口同屏、`.mengine/layouts/custom.ron` 持久化）、二级级联菜单引擎与六大右键菜单（修复 `ProjectGrid::row_0` 吞右键并补齐 `F2` 同步 `.meta` 重命名与 8 模板创建）、6 内置图元+三段式 `Mesh Filter/Renderer/Material`+`ShadedWireframe`+GLB `Model Importer` 实时 3D 预览，以及复用 `Depth32Float` 的硬件深度遮挡地面网格与橙色真实 AABB。本地产物：`tmp/docs-artifacts/unity-realign/01..07_*.png` | **已提交，待批次验证**（v2 批次 3 计数 1/3） |
| UNITY-08 Unity 专业工具窗深度对齐（Phase 2）：Profiler 五模块堆叠帧图/单帧冻结/调用树、Timeline 自动录制 K 帧与 `Curves` 曲线编辑器、可停靠 `Animator` 状态机节点图及三页签 `Lighting/Post-FX` | `docs/designs/unity-editor-alignment.md`、`crates/me-anim/{Cargo.toml,src/{clip,controller,lib}.rs}`、`crates/me-editor/src/{animator_panel,color_picker,context_menus,control_actions,controls,controls_ctx,dock_host,headless,inspector_actions,inspector_components,keyboard,lighting_panel,main,menus,profiler_panel,scene_ops,state,theme_ext,timeline_curves,timeline_panel,tool_actions,tool_state}.rs` | 本次快速检查：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test -p me-anim -p me-ui -p me-render -p me-scene -p me-editor --lib --bins`；`.\target\release\me-editor.exe --verify-m3`；4 组 `--capture-editor`（`--prof-freeze` / `--timeline-demo` / `--curves-demo` / `--animator-demo --lighting-post`）实机复核。待批次：全工作区 `cargo test --workspace` 及桌面实机连续关键帧拖拽、状态机拉线过渡与单帧冻结交互 | `check-arch` 19 crate **0 错 0 警**（全文件 <600 行）、全工作区 `clippy -D warnings` **0 警**、定向单测 **17/17 全通**（新增 `AnimatorController` 条件/触发器转移测试、Profiler 点击冻结测试与 `tl_auto_key` 自动 K 帧测试）；RX 6800 XT 1440p 完整帧 **`1.505 ms`（664.2 FPS，`text_quads=1190`）**，10k Play 快照 **`1.486 ms`** / 恢复 `4.306 ms`。落地 Profiler 64 帧五维堆叠图+单帧冻结+可排序折叠调用树、Timeline `🔴 Auto-Key ON`+`Position.x/y/z`+`Scale`+136 段三色 Hermite 曲线画布、第 11 个可停靠窗口 `Animator` 蓝图状态机（7 节点+防重叠条件连线+实时参数/进度条）以及三页签 `Lighting`（含指数雾效与 IBL/Bloom/SSAO/Exposure 后处理）。本地产物：`tmp/docs-artifacts/unity-realign/08..11_*.png` | **已提交，待批次验证**（v2 批次 3 计数 2/3） |
| UNITY-09 编辑器与渲染管线全链路检修：WGSL 雾效/IBL/SSAO/Bloom/曝光真打通、Play/Stop 全组件保留、模态窗 ID 与 `.ron` 资产双击闭环及 Animator 边缘端口连线 | `crates/me-anim/src/{clip,controller}.rs`、`crates/me-render/src/{extract,lib,passes,pbr_pipeline,shaders/{pbr_forward,shadow,tonemap_agx}.wgsl}`、`crates/me-editor/src/{animator_panel,asset_db,controls_ctx,headless,lighting_panel,main,scene_ops,state,tool_actions,tool_state,workspace}.rs` | 批次 3 合并验证（UNITY-07 + UNITY-08 + UNITY-09）：`python scripts/check-arch.py`；`cargo clippy --workspace --all-targets -- -D warnings`；`cargo test --workspace`；`cargo test --release -p me-editor batch3_release_verify_and_captures -- --ignored --nocapture`（含 `--verify-m3` 与 `11..13_*.png` 实机截图目视复核）。未执行人工项：桌面窗口连续键鼠拖拽分屏/关键帧/状态机拉线手工交互 | **批次 3 全项验收通过**：19 crate `check-arch` **0 错 0 警**（全文件 ≤600 行）、21 crate `clippy -D warnings` **0 警**、全工作区单测 **41/41 全通**（新增 GPU 曝光/指数雾像素亮度验证、Play/Stop 保留 `RigidBody3D/Collider3D/AudioSource/TimelinePlayer/AnimatorController` 与选中态、Project/Build 模态窗按钮与 `.mat/.timeline/.prefab.ron` 双击打开往返、Inspector 溢出滚动与切换归零）；RX 6800 XT 1440p 完整帧 **`1.246 ms`（802.3 FPS，`text_quads=1190`）**，10k Play 快照 **`1.505 ms`**（<5ms 目标）/ 恢复 `4.944 ms`；`SceneEnvironment` 全参数直通 WGSL，Animator 双车道边缘端口连线零贴框。本地产物：`tmp/docs-artifacts/unity-realign/11..13_*.png` | **批次 3 验收通过**（UNITY-07/08/09 结算） |
| V2-ORCA-01 ORCA Sun Temple & Bistro 接入 v2 与 PBR 渲染画质深度升级（真实 UV 切线 / 1024 ORM+Emissive 纹理数组 / GGX 卷积 HDRI IBL / 透明玻璃 Pass / 5 级 Dual-Kawase Bloom / 半分辨率 Depth SSAO / AgX 单次 Gamma 校正） | `Cargo.toml`、`crates/me-asset/src/cooker.rs`、`crates/me-gpu/src/{device,resources}.rs`、`crates/me-render/src/{extract,passes,pbr_pipeline,textures}.rs`、`crates/me-render/src/shaders/{pbr_forward,shadow,post_bloom_ssao,tonemap_agx}.wgsl`、`crates/me-editor/src/{asset_import,compositor,control_actions,headless,menus,scene_ops}.rs`、`samples-v2/{README.md,orca-suntemple/**,orca-bistro/**}` | 本次快速检查：`python scripts/check-arch.py`；`cargo test -p me-render --lib`；`cargo build -p me-editor`；`cargo check --workspace`；`--capture-editor` 离屏抓取 Sun Temple 室内/室外/雕像特写与 Bistro 日/夜实机对比验收。待批次：全工作区 `cargo test --workspace`、`clippy -D warnings` 及桌面交互切换 4 个预设与实时帧率验证 | `check-arch` 19 crate **0 错**（6 个超 600 行软警告留待后续拆分）；`me-render` 真 GPU 单测 **4/4 通过**；全工作区 21 crate `cargo check` **0 错 0 警**；修复 `cook_gltf_mesh` 固定切线导致的雕像脏斑块、AgX 二次 Gamma、不透明玻璃遮死 350 强度路灯灯泡、8 瓣星芒 Bloom 及缺少 Depth SSAO 接触阴影；Sun Temple（60.6 万面/48 材质/19 点光，~1.2s）与 Bistro（420.9 万面/254 材质/60 点光，~3.5–4.5s）4 组实机图已与参考图对齐通过。本地产物：`tmp/docs-artifacts/v2-orca-review/` | **批次 4 已结算通过** |
| V2-ORCA-02 胜利女神切线/法线极性修复、Bistro 日夜画质与 4 路夜景局部阴影数组及加载 6× 提速 | `Cargo.toml`、`crates/me-asset/src/{cooker,lib}.rs`、`crates/me-render/src/{lib,passes,pbr_pipeline,pbr_resources,textures}.rs`、`crates/me-render/src/shaders/{pbr_forward,shadow,post_bloom_ssao,tonemap_agx}.wgsl`、`crates/me-editor/{Cargo.toml,src/{asset_cache,asset_import,headless,main,scene_ops}.rs}` | 本次快速检查：`python scripts/check-arch.py`；`cargo test -p me-render --lib`；`cargo check --workspace`；`--capture-editor` 实机核验 `v4-{suntemple,statue-closeup,bistro-day,bistro-night}.png` 与冷/温缓存加载耗时。待批次：全工作区 `cargo test --workspace`、`clippy -D warnings`、GUI 交互式 Bistro 日↔夜复用秒切与实机帧率回归 | `check-arch` 19 crate **0 错**（拆分 `pbr_resources.rs` 消除 1000 行红线）；`me-render` 真 GPU 单测 **4/4 通过**；全工作区 21 crate `cargo check` **0 错 0 警**；修复 OpenGL `+Y` 法线翻转与未焊接网格切线接缝，胜利女神胸口彻底洁净；Bloom 每级 `0.50` 衰减并校准日景曝光/对比度对齐参考原图；新增 4 路 `1024×1024` 局部阴影数组为 Bistro 夜景补齐路灯/月光真实投影；新增 `asset_cache.rs` 多线程预缩放/预 Mipmap 磁盘快缓存与同工程 GPU 复用，温加载提速至 SunTemple **`0.67s`** / Bistro **`1.38s`**（5.5–5.8×）。本地产物：`tmp/docs-artifacts/v2-orca-review/v4-*.png` | **批次 4 已结算通过** |
| V2-ORCA-03 Bistro 阴影/Bloom/8 路夜景局部阴影、Diffuse IBL 物理配比、精确射线-三角形点选、Unity 级 3D 实体 Gizmos + 抗锯齿无限网格、Unity 视口键鼠操作、根目录 `assets/` 与 `Library/` 迁移及 Play/Stop 贴图快照修复 | `.gitignore`、`assets/{orca-bistro,orca-suntemple}/**`、`crates/me-scene/src/format.rs`、`crates/me-render/src/{gizmo,gizmo_mesh,lib,overlay,passes,pbr_pipeline,pbr_resources}.rs`、`crates/me-render/src/shaders/{editor_overlay,pbr_forward,post_bloom_ssao,tonemap_agx}.wgsl`、`crates/me-editor/src/{asset_db,asset_import,compositor,control_actions,controls,controls_ctx,gizmo_drag,keyboard,main,menus,mesh_inspector,project_panel,scene_camera,scene_ops,state}.rs`、`crates/me-cli/src/{bench,build_cmd,cook,main}.rs`、`plugins/me-plugin-gltf-scene/src/lib.rs` | 本次快速检查：`python scripts/check-arch.py`；`cargo check --workspace --tests`；`cargo test -p me-render --lib`（5/5）；`cargo test -p me-scene --lib`（1/1）；`cargo test -p me-editor`（6/6，含 Play/Stop 8 项贴图/表面字段往返断言）；`--capture-editor` 实机核验 `v5..v7-*.png` 及 Bistro 日景像素均值对齐参考图。待批次：全工作区 `cargo test --workspace`、`clippy -D warnings` 与桌面实机键鼠连续交互（左键点选 Bistro/SunTemple 任意物体、Unity 视口导航、3D Gizmo 三轴/三平面/中心均匀缩放拖拽、Play/Stop 无损恢复、`assets/` 树与网格双击各类资产） | `check-arch` 19 crate **0 错**（7 软警告）；全工作区 `--tests` 零报错零警告；`me-render` 5/5 + `me-scene` 1/1 + `me-editor` 6/6 全通；移除 `ibl_diffuse` 多余 `INV_PI` 并将 Bistro 日景恢复物理漫反射/高光配比（`ambient=1.45`、`ibl=0.42`、`dir=0.88`、`ev=+0.06`），右侧人行道阴影均值由 `32/255` 提升至 **`71/255`**（与左路阴影 `83/255` 比值 `0.86` 严格对齐参考图 `86/99=0.86`）；局部阴影扩展至 **8 路 `1024×1024`**；新增 `pick_entity_ray_exact` 修复烘焙网格左键点选并自动对齐 Gizmo 中心；补齐 `SerializedMeshRenderer` 8 个贴图/表面字段修复 Play→Stop 退出变白；所有资产通过 `git mv` 统一迁入根目录 `assets/`，全部 `.mengine` 缓存与布局统一迁入根目录 `Library/Cache` 与 `Library/EditorLayouts`（已写入 `.gitignore`，Bistro 温加载 `1.25s`）。本地产物：`tmp/docs-artifacts/{v5,v6,v7}/` | **批次 4 已结算通过** |
| V2-SAMPLES-04 接入 Khronos PBR 展厅/金属粗糙度校准矩阵（`assets/pbr-showcase`）与 Poly Haven 次世代摄影测量松林日景/迷雾提灯示例（`assets/pine-forest`）及编辑器菜单/雾效联动 | `assets/README.md`、`assets/pbr-showcase/**`、`assets/pine-forest/**`、`crates/me-editor/src/{asset_import,control_actions,headless,menus,scene_ops}.rs` | 本次快速检查：`python scripts/check-arch.py`；`npm.cmd run check:asset-meta` + 260 个新增示例资产 `.meta` 配对校验；`cargo clippy -p me-editor --no-deps --all-targets -- -D warnings`；`cargo check --workspace --tests`；`cargo test -p me-editor`（6/6）；Release `me-editor --capture-editor` 实机 GPU 离屏渲染 5 组截图目视验收（`--pbr-showcase` / `--pbr-calibration` / `--forest` / `--forest-misty` / `File -> Open Sample Scene`）。待批次：合并全工作区 `cargo test --workspace`、`clippy -D warnings` 及桌面交互式切换 8 组内置示例场景与视口漫游回归 | `check-arch` 19 crate **0 错**（7 既有软警告）、`me-editor` `clippy -D warnings` **0 警**、全工作区 `--tests` 零报错、260/260 资产与 `.meta` 校验 **0 错**、`me-editor` 单测 **6/6 全通**；新增 `assets/pbr-showcase`（28.2 MB，含 `DamagedHelmet`、带透明镜片的 6 材质 `FlightHelmet`、复古相机/音箱/提灯及 5×7 GGX 金属粗糙度校准球阵，RX 6800 XT 加载 `439ms`/`183ms`）与 `assets/pine-forest`（83.0 MB，582.9 万面摄影测量古松/冷杉/青苔巨石/倒木横桥/双面蕨类草甸/溪流与晨曦金光 + 迷雾 8 路局部阴影提灯萤火双预设，冷加载 `847ms` / 温加载 `521ms`）；打通 `.mscene` `EnvironmentLight` 数据驱动雾效/IBL 覆盖与 `File -> Open Sample Scene` 级联入口。本地产物：`tmp/docs-artifacts/demos-pbr-forest/` | **批次 5 合并验证通过** |
| V2-URP-05 对齐 Unity URP 的 `RenderPipelineAsset` 渲染管线配置与 Ultra 4K 默认画质升级（`1.25x` 超采样+整数像素对齐 Blit、`FidelityFX CAS`+`FXAA`、`2048` 材质数组+`16x` 各向异性+`-0.35` Mip 偏置、`2048×1024` 11-Mip HDRI 天空盒、`4096` 主光源阴影、全分辩率 16-bit 深度双边 SSAO 仅遮蔽间接光、`AgX Punchy` 与双面板 UI） | `assets/{pbr-showcase,pine-forest}/scenes/*.mscene`、`crates/me-render/src/{extract,lib,passes,pbr_pipeline,pbr_resources,pipeline_asset,textures}.rs`、`crates/me-render/src/shaders/{pbr_forward,post_bloom_ssao,tonemap_agx}.wgsl`、`crates/me-editor/src/{asset_cache,asset_import,compositor,controls_ctx,lighting_panel,main,modal_windows,state,theme_ext,tool_actions,tool_state,urp_settings}.rs` | 本次快速检查：`python scripts/check-arch.py`；`npm.cmd run check:asset-meta`；`cargo clippy -p me-editor --no-deps --all-targets -- -D warnings`；`cargo test -p me-render --lib`（5/5）；`cargo test -p me-editor`（6/6，新增 URP 档位切换与 CAS 锐度滑条断言）；Release `--capture-editor` 实机核验 1080p/超采样 PBR 展厅、晨曦松林、Bistro 日景、`2 by 3` `Scene+Game+Lighting(URP)` 同屏及 `Project Settings > Quality (URP)` 模态窗。待批次：全工作区 `cargo test --workspace`、`clippy -D warnings` 及桌面 4K 窗口实时切换 `Low/Medium/High/Ultra 4K` 四档帧率与视觉交互回归 | `check-arch` 19 crate **0 错**（维持既有 7 软警告，新增 `pipeline_asset.rs` 与 `urp_settings.rs` 均 <300 行）、`me-editor` `clippy -D warnings` **0 警**、`me-render` 真 GPU 单测 **5/5** + `me-editor` 单测 **6/6** 全通；彻底消除 SceneView/GameView 亚像素错位糊化、半分辨率 SSAO 噪斑污染直射光、低阈值 Bloom 乳白雾与 `512×256` 马赛克天空盒，全部高画质建议已固化为 `RenderPipelineAsset::default()`（`UrpQualityTier::Ultra`）。本地产物：`tmp/docs-artifacts/urp-4k-upgrade/` | **批次 5 已结算通过** |

### v2 批次 6 子模块快检：Canvas 布局与按钮运行时（`subtask_a6b63391`）

- 范围：`crates/me-ui/src/{lib,pointer,rect_layout,text}.rs`、`crates/me-ui-bridge/{Cargo.toml,src/*.rs}`、`crates/me-script/src/vm.rs` 和桥接库的锁文件依赖。覆盖坐标换算、父子裁剪、图元保序、按钮捕获、样例计数与 Sprite 换层、QuickJS 回调。
- 定向无窗口检查：`cargo test --locked -p me-ui -p me-ui-bridge -p me-script --lib` 18 通过、0 失败。`cargo clippy --locked -p me-ui -p me-ui-bridge -p me-script --lib --tests --no-deps -- -D warnings` 通过。`python scripts/check-arch.py` 通过并确认 `me-ui` 的 ECS 隔离。
- 样例 Player 离屏：`cargo build --locked -p me-player` 后用 `target/debug/me-player.exe --project . --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width <宽> --height <高> --headless-capture <PNG>`。1280×720 使用 `--simulate-click 640,666`，1024×768 使用 `--simulate-click 512,717`。每次触发计数 1，Sprite 重叠采样均由 RGB `(6,182,212)` 变为 `(245,158,11)`，状态文本像素变化，徽章区域逐像素一致。本地产物位于 `tmp/docs-artifacts/canvas-2d-mvp/subtask_a6b63391/`。
- 待批次验证：在同一集成版本上按规格 §7 验证 Editor 离屏 Game 视口的不同宽高比与渲染倍率、Play／Pause／Stop 状态恢复和现有 3D 场景兼容。重点风险为视口黑边输入、场景切换残留交互状态和透明图元混排。

### Frame Debugger Editor 面板与冻结视口（`subtask_5d2093b2`）

- 范围为 `crates/me-editor/src/frame_debugger_*.rs`、同 crate 的 Dock、菜单、键鼠、Compositor、视口、场景／Play／资产生命周期接线，以及 `crates/me-gpu/src/viewport_blit.rs` 和 `crates/me-ui/src/paint.rs` 的预览合成接线。此项随 `task_4ace28ed` 合并计数。
- 快检 `cargo test --locked -p me-editor frame_debugger_ -- --nocapture` 为 5 通过、0 失败，覆盖三档布局与命中、自动暂停和恢复、附件偏好与重捕、物理像素裁剪、同一 GPU 预览双路贴图。架构和差异检查通过。后台入口在 RX 6800 XT / Vulkan 已走到三档冷态布局、菜单与捕获按钮命中，随后因共享捕获后端未注册退出 1。日志见 `tmp/docs-artifacts/testing-batches/frame-debugger/subtask_5d2093b2/headless.log`。
- 待集成后按 [UE 验收 §5](designs/frame-debugger-ue.md#5-可复现后台走查步骤与实现后界面验收清单) 运行 `me-editor --nographics --verify-frame-debugger <输出目录>` 与 `--no-gpu-timestamps`，按实际 Pass 地址核验 FD-01～FD-12。关注共享冻结会话接入、非目标实时刷新、浮动层级、128 Pass 无计时尾部和资源重导入。证据写入 `tmp/docs-artifacts/testing-batches/frame-debugger/`。

### Frame Debugger 视口预览参数补充（`task_b2edc260`）

- 固定候选 `db72546`，基线 `e3f22e5`。变更为 `crates/me-gpu/src/viewport_blit.rs`、`crates/me-editor/src/frame_debugger_view.rs`。`blit_preview` 接收 `me_gpu::viewport_blit::BlitPreviewOptions { scissor, checker }`，常规合成沿用 `blit`。本项随 `task_4ace28ed` 集成，沿用该任务批次计数。
- `cargo test --offline --locked -p me-editor --bin me-editor debugger -- --nocapture` 通过 5 项，失败 0。GPU 读回覆盖同一附件双路合成、普通 `blit`、实际裁剪边界及直接显示、纯黑、棋盘格三种预览背景。`python scripts/check-arch.py` 通过硬门禁，现有 8 个文件尺寸软告警。
- `cargo clippy --offline --locked -p me-gpu --all-targets --no-deps -- -D warnings` 基线报 `viewport_blit.rs` 两条 `too_many_arguments`，固定候选通过。联合检查 `cargo clippy --offline --locked -p me-gpu -p me-editor --all-targets --no-deps -- -D warnings` 中 `me-editor` 的 13 条不同诊断与基线逐项一致，现有捕获接线未使用和 `compositor.rs`、`frame_debugger_panel.rs`、`frame_debugger_input.rs`、`workspace.rs` 诊断仍阻塞整 crate。包含依赖的联合检查还受 `me-render` 四处参数数量诊断阻塞。完整冻结捕获预览随集成任务复验。
- 可应用补丁、固定测试程序校验值及原始日志位于 `tmp/docs-artifacts/testing-batches/frame-debugger/task_b2edc260/`。

## 当前批次 B001

- 计数起点：`f90ccb1ac6fede47ff1b7a4909ecc93babed7d95`之后的新功能／修复任务。
- 已登记：3 / 3。
- 状态：B001-02／03 已完成验证；B001-01 原版行为对照待补，保留本批，不开始下一批。
- 此前已执行的验证沿用各阶段记录；本次规则更新不增加计数。
- B001-01 补充：`load-frost-warcraft-map.py` 直接接收真实地图，地面法线改按实际三角形累积；Booty Bay 直接加载、两个法线用例及原生全景／近景检查通过，52网格的位置／UV／索引保持一致。截图 `B001/booty-bay-lighting-*.png`，生成项目及几何对照在 `tmp/docs-artifacts/warcraft-map-tests/booty-bay-lighting/`。Amazonia 更新法线后的原生近景已通过，报告 `B001/amazonia-lighting.json`。原版同视角、完整创建／动画调度仍待测；沿用已有通过项，不重跑全库或重建引擎。
- B001-01 生命分类修复：`build-frost-original-doodads.py` 只对源可破坏物应用死亡状态；`probe-frost-rea-doodads.mjs --life` 3组新增证据、`probe-frost-rea-doodad-life-cpu.py` 1,024组限定原DLL执行、初版三放置真实生成夹具均通过。修复不改变两张原地图现有放置的状态，不重复生成或运行全图。
- B001-01 flags分流补充：`warcraft_doodads.py`、生成器及完整性检查按类别与flags保存kind，仅suppressed父实体inactive。`probe-frost-rea-doodads.mjs --flags` 2组证据、`probe-frost-rea-doodad-flags-cpu.py` 1,024组限定原DLL执行、扩展八对象生成及完整性／回调检查通过。`qa-frost-doodad-state.mjs` 原生定向验证通过：普通life=0风车动态、死亡树末帧、暂停像素、flags模型贡献与抑制、恢复及控制台0 error；报告 `B001/doodad-state-1792725155040.json`，生成证据 `tmp/docs-artifacts/warcraft-map-tests/life-fixture-79t499fs/result.json`。复用本批EXE；源码分流不等于完整创建／碰撞／寻路已实现，原版模式初始化、完整调度与画面对照继续待测。本补充不增加任务计数。
- B001-01 命名死亡动画补充：`warcraft_doodads.py`、`build-frost-original-doodads.py` 按完整Death名称选择首个匹配，缺失时保留初始动画与播放；`probe-frost-rea-doodad-sequence-cpu.py` 的75组限定原DLL执行／生产选择对照通过，证据 `tmp/docs-artifacts/warcraft-map-tests/doodad-runtime/sequence-cpu.json`。两张已验收图的零生命放置均不触发缺失Death路径，复用其结果；缺失Death的原生展示、Stand候选／随机调度及原版同视角仍待补。此为本批补充，不增加任务计数，不重复全图、全库或构建。
- B001-01 初始Stand补充：`warcraft_doodads.py`、生成器与地图入口接入源64标签评分、MDX rarity权重和可复现MSVCR120随机流；`--animation-seed`默认1，网格／发射器共享选择，收据保留种子与clip。`probe-frost-rea-doodads.mjs --stand` 3组证据、`probe-frost-rea-doodad-stand-cpu.py` 265组选择／60组范围／17组rarity／256次C rand对照及受影响的75组死亡边界通过。`test-frost-doodad-stand.py` 生成24放置／3模型夹具，完整性和回调通过；`qa-frost-doodad-stand.mjs` 原生选择、像素贡献、动画、暂停、恢复及0 error通过，复用EXE，报告 `B001/doodad-stand-1792726999821.json`。首轮错误的墓碑差异断言失败保留在 `B001/doodad-stand-1792726862114.json`，据源静态轨道修正后通过。未重跑全图／全库／构建；原版随机流初始化与调用顺序、结束后重选、缺失Death原生展示和同视角画面对照继续待补。本补充不增加计数。

| 任务标识 | 变更路径／提交 | 待测场景与预期 | 执行命令／人工操作 | 已做快速检查 | 状态 |
| --- | --- | --- | --- | --- | --- |
| B001-01 原版装饰场景 | `4bf357b`：`scripts/build-frost-original-doodads.py`、`scripts/frost-original-doodads-client.js`、`scripts/test-frost-original-doodads.mjs`；生成资产复用已提交的转换库，验证项目保留本地 | 两图全部放置／变换／摘要／资源引用；原生父子变换、网格与纯粒子、透明／billboard、暂停重开；原版 flags／life／动画语义对照；数千实体加载、空闲、Play 性能 | 按[场景说明的批次命令与操作](designs/frostbound-realms/original-doodad-scene.md#生成与批次验证)执行；B001-02 已更新客户端，两图按最终脚本重新生成到新目录；同一新二进制对比地形与装饰项目，按累计影响合并 Frostbound 回归 | Booty Bay 生成冒烟成功：2,011 放置、67 模型、5,541 实体；Python／生成 JS 语法及定向回调检查通过；数量来自 `4bf357b` | 生成完整性与 MEngine 原生验证通过；原版行为对照与画面修复未完成 |
| B001-02 脚本命令跨桥批次 | `crates/mengine-script/src/{bridge.rs,engine_api.js,vm_v8.rs,vm_quickjs.rs,command_batch_tests.rs}`；CLI／共享脚本声明；装饰客户端与定向用例 | 双 VM 有序提交、精确整数、非法整批拒绝、空批次、单命令／精灵命令交错、失败帧清理和宿主隔离；新旧 Host 客户端命令一致；1／32／256／1024 条命令的跨桥性能；生成项目真实 Play | 下节批次命令；双 VM 库用例及手动基准；一次 SDK／原生构建供 B001-01／02 共用，装饰项目用新脚本重新生成后做原生验收；原 Frostbound Play／Pause／Step／Stop 回归一次 | 两种 VM `cargo check --lib`、JS 语法及客户端单条／批量输出对照通过；CLI 类型检查结果见第二十四阶段 | 双 VM 行为与基准、SDK／EXE 构建及原生验证通过；性能限制见下方结论 |
| B001-03 嵌入视图根筛选 | `crates/mengine-runtime/src/frame_compiler.rs`、`frame_mesh_cache_tests.rs` | 共享父链距离复用、128层包含边界、深层查询不污染较浅候选、循环、旧generation、重设父级、主相机／UI-only、对象顺序及相机副本隔离；浅层成本与深层收益 | `cargo test -p mengine-runtime --release --lib frame_compiler -- --test-threads=1`；另以 `benchmark_cached_render_root_filter -- --ignored --nocapture --test-threads=1` 运行同进程对照；与 B001-01／02 共用最终 SDK／EXE 和一次 Frostbound 原生回归 | `cargo check -p mengine-runtime --lib`；结果见第二十五阶段 | 行为、基准与原生验证通过；浅层成本增加约0.02ms |

## 待入批队列（架构重构与编辑器美化 Phase 1）

> 说明：B001 尚未结算，以下任务暂登记在待入批队列中，待接入含 Rust/Cargo 工具链的构建环境后与原生回归统一验证。

| 任务标识 | 变更路径 | 待测场景与预期 | 执行命令／人工操作 | 已做快速检查 | 状态 |
| --- | --- | --- | --- | --- | --- |
| ARCH-P1-01 编辑器设计系统、工程入口与壳层重构 | `packages/editor/src/{theme/index.ts,i18n/index.ts,styles/tokens.css,components/ui/{BrandMark,ToastHost,DraftNumberInput,CommandPalette}.tsx,DesktopProjectGate.tsx,main.tsx,App.tsx,panels/{ToolBar,StatusBar,DockWorkspace,Inspector}.tsx}`、`packages/editor/tests/designSystemAndDraftInput.test.mjs` | Dark/Light 主题切换、中英双语切换（默认中文）、Project Hub 双栏模板向导/搜索/置顶/实时校验、Toolbar Undo/Redo/Save/Ctrl+K 命令面板、StatusBar 告警跳转、Dock `Settings` 标签去重与 Lucide 图标、Inspector 按需 scrub 零闲置全局监听 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,agentBridge}.test.mjs`；原生 Tauri 窗口人工/后台截图目视检查 Dark/Light 与中英切换 | `tsc -b && vite build`（2.49s）通过；新增单测 2/2、既有定向测试 19/19 通过（`editorSemantics.test.mjs` 存在 1 项未改动文件的既有 `Viewport.tsx` 正则失败） | 前端编译与单测通过；原生 Tauri 视觉与完整批次待测 |
| ARCH-P1-02 引擎高危修复、Warcraft 插件化与跨平台基座 | `Cargo.toml`、`crates/mengine-warcraft/{Cargo.toml,src/lib.rs}`、`crates/mengine-assets/{Cargo.toml,src/{lib,texture}.rs}`、`crates/mengine-editor-host/{Cargo.toml,src/{lib,play_runtime}.rs}`、`crates/mengine-jobs/src/profiler.rs`、`crates/mengine-rhi/src/{lib,headless_context,renderer}.rs`、`crates/mengine-runtime/src/main.rs`、`crates/mengine-effekseer/build.rs`、`crates/mengine-scene/Cargo.toml`、`crates/mengine-platform/{Cargo.toml,src/{lib,adapter,lifecycle,vfs,input}.rs}` | 无锁嵌套/并行 `profile_scope` 不死锁；粒子存在时 3D 网格保持 Instancing；`on_uncaptured_error` 与 Swapchain `Lost/Outdated` 自动重建；最小化 `ControlFlow::Wait`；`play_runtime` 物理子步上限 8；`mengine-assets --no-default-features` 无 StormLib/MPQ 编译通过；`mengine-platform` 生命周期/VFS/触控与平台能力矩阵通过 | `cargo test -p mengine-jobs -p mengine-platform -p mengine-warcraft -p mengine-assets -p mengine-scene --lib -- --test-threads=1`；`cargo check -p mengine-platform --no-default-features`；`cargo check -p mengine-assets --no-default-features`；`cargo check -p mengine-editor-host --no-default-features --features quickjs-runtime --lib`；`cargo check -p mengine-effekseer`；`cargo test -p mengine-rhi --lib headless_context -- --test-threads=1` | 本机 MSVC 14.44 + Cargo 1.100.1 + CMake 4.5.1 实测全通：`jobs` 2/2、`platform` 6/6、`assets` 195/195、`scene` 32/32、`rhi headless_context` 8/8、无默认特性解耦与 `effekseer` 均通过（顺手修正 `mengine-warcraft` 导出名 `Archive` 与 `is_lost` 告警） | **Rust 编译、解耦门控与单测通过**；原生编辑器交互回归待测 |
| ARCH-P2-01 Hierarchy/Inspector/Project 交互深改 | `packages/editor/src/{components/ui/ColorPickerPopover.tsx,panels/{Hierarchy,Inspector,RectTransformEditor,uiFieldEditors,Project}.tsx,styles/tokens.css}`、`packages/editor/tests/designSystemAndDraftInput.test.mjs` | Hierarchy 场景头/引导线/方向键同步选中/Roving tabIndex/`+` 键盘导航；Inspector/RectTransform/ColorField 算式草稿输入与按需零泄漏 scrub；自研 HSV/Hex/Alpha 拾色器；Add Component 键盘导航；Project 类型筛选胶囊与缩略图缩放滑块 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,agentBridge,hierarchyCreateMenu}.test.mjs`；原生编辑器交互目视验收 | 已合并到本批前端一次构建与批量单测 | 前端构建与单测通过；原生交互待批次验证 |
| ARCH-P2-02 统一 SimulationSubsystems、高危 unwrap 清零与有界音频缓存 | `crates/mengine-runtime/src/{lib,main,simulation,panic_hook}.rs`、`crates/mengine-editor-host/src/play_runtime.rs`、`crates/mengine-assets/src/{mesh_patch,terrain_mesh,gltf_pose,gltf_mdx}.rs`、`crates/mengine-script/src/v8_limits.rs`、`crates/mengine-core/src/world.rs`、`crates/mengine-audio/src/lib.rs` | `compute_fixed_substeps` 共享钳制与 NaN/卡顿防护；全局结构化 panic hook；外部资产解析/V8 锁毒化/World 索引无 panic 退化；`world.rs` 补齐 10 个新 IDL 组件规范名；`AudioEngine` 128MiB/256 Clip LRU 淘汰与 `clear_unused_clips` | `cargo test -p mengine-core -p mengine-audio -p mengine-assets --lib -- --test-threads=1`；`cargo test -p mengine-runtime --no-default-features --features quickjs-runtime --lib simulation -- --test-threads=1`；`cargo check -p mengine-runtime`；`cargo check -p mengine-editor-host --lib` | 本机实测全通：`core` 43/43、`audio` 4/4、`assets` 195/195、`runtime simulation` 1/1、V8/QuickJS 双路线 `runtime` 与 `editor-host` 编译通过 | **Rust 编译与单测通过**；原生长时间运行回归待测 |
| ARCH-P3-01 高性能内核：SparseSet ECS、并行 Schedule、AsyncAssetLoader、DAG RenderGraph 与零 eval 脚本桥 | `crates/mengine-core/src/{sparse_set,schedule,lib}.rs`、`crates/mengine-assets/src/{async_loader,lib}.rs`、`crates/mengine-rhi/src/render_graph.rs`、`crates/mengine-script/src/{vm_v8,vm_quickjs,bridge,web_host,lib}.rs` | `SparseSet<T>` / `ComponentColumns` O(1) 增删改与紧凑遍历；`Schedule::plan_batches` 读写冲突分组；`AsyncAssetLoader` 后台流式解码去重与 `drain_completed`；`RenderGraph::compile` 死通道裁剪、拓扑排序、环检测与瞬态别名复用；V8/QuickJS 预编译事件分发句柄（消除每帧 `eval()`）与 `WebCommandBridge` | `cargo test -p mengine-core -p mengine-assets --lib`；`cargo test -p mengine-rhi --lib render_graph -- --test-threads=1`；`cargo test -p mengine-script --lib -- --test-threads=1`（V8）；`cargo test -p mengine-script --no-default-features --features quickjs-runtime --lib -- --test-threads=1`（QuickJS） | 本机实测全通：`core` 43/43、`assets` 195/195（含 `async_loader`）、`rhi render_graph` 2/2（修正用例 `p3_write_b` 读依赖后通过）、`script` V8 51/51 + QuickJS 51/51 双 VM 全通 | **Rust 双 VM 编译与单测全通** |
| ARCH-P4-01 全平台适配壳：Android JNI/Gradle、Web/WASM 轻快原生 JS 宿主、iOS/Desktop 预留适配器与 CLI 目标表 | `crates/mengine-runtime/src/{android_entry,lib}.rs`、`platforms/android/**`、`platforms/web/**`、`platforms/ios/{bridging/mengine_ios.h,MEnginePlayer/MEngineBridge.swift,README.md}`、`platforms/desktop/README.md`、`packages/cli/src/platforms.ts` | Android `mengine_android_*` 生命周期/Surface/多点触控门禁与 Gradle/Kotlin 工程壳；Web `WebEngineHost` 零 VM 包体原生 JS 宿主、WebGPU→WebGL2 探测、WebAudio 与路径越权防线；iOS/macOS/Linux 预留适配器；CLI 多目标构建清单与 `packages/cli` 编译校验 | `npm.cmd --prefix packages/cli run build`；`node --test packages/cli/tests/platforms.test.mjs`；`cargo test -p mengine-runtime --no-default-features --features quickjs-runtime --lib android_entry -- --test-threads=1`；真机 Android `cargo-ndk` 与 Web 浏览器冒烟 | 本机实测通过：CLI 编译 + 单测 2/2；`mengine-runtime android_entry` 1/1 通过 | CLI 与 Rust `android_entry` 单测通过；真机 Android `cargo-ndk` 与浏览器冒烟待测 |
| ARCH-P5-01 编辑器细节打磨：Preferences 窗口、SchemaField/NumField 统一草稿输入、弹窗焦点陷阱、Console 复制与 Dock 布局预设 | `packages/editor/src/{theme/index.ts,styles/tokens.css,EditorDialogHost.tsx,editorWindow/{index.ts,windows/PreferencesWindow.tsx},panels/{SchemaFieldEditor,Inspector,Console,DockWorkspace}.tsx}` | `Edit/Preferences...` 主题/双语/密度/字号持久化与快捷键速查；`SchemaFieldEditor` 与 `Inspector.NumField` 算式草稿输入与零泄漏按需 scrub、16 类标准资产拾取；模态弹窗 Tab/Shift+Tab 焦点陷阱；Console 详情一键复制与 Toast 提示；`Window/Layout/{Tall,Wide,Viewport Focus}` 预设切换且不丢面板 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；原生 Tauri 视觉与快捷键人工验收 | 见本批集中前端检查结果 | 前端构建与单测通过；原生桌面交互待批次验证 |
| ARCH-P5-02 引擎热路径串联与 CLI Web 打包导出 | `crates/mengine-core/src/{world,transform_hierarchy}.rs`、`crates/mengine-rhi/src/{headless_context,renderer}.rs`、`crates/mengine-runtime/src/textures.rs`、`packages/cli/src/{webPackage,cli}.ts`、`packages/cli/tests/platforms.test.mjs` | `World::dense_transforms` (`SparseSet<Transform>`) 与 `TransformHierarchy::resolve_node` 热路径零漂移一致性（含 `get_component_mut` 失活回退与 `sync_dense_transforms`）；`Renderer::is_device_lost` 与 `compiled_render_graph`；`RuntimeTextureCache` 4096 项上限保护；`mengine targets` 与 `mengine build --target web-wasm` 输出含 SHA-256 `mengine-web-manifest.json` | `npm.cmd --prefix packages/cli run build`；`node --test packages/cli/tests/platforms.test.mjs`；`cargo test -p mengine-core --lib`；`cargo test -p mengine-rhi --lib render_graph`；`cargo check -p mengine-runtime` | 本机实测通过：CLI 2/2、`core` 43/43、`rhi` `render_graph` 2/2 + `headless_context` 8/8、`runtime` V8/QuickJS 编译通过 | **CLI 与 Rust 编译/单测全通** |
| ARCH-P6-01 Viewport 浮层工具栏 / Animator 状态机图 / Timeline & Sequencer 视觉精修 | `packages/editor/src/{styles/panels-polish.css,main.tsx}` | Dark/Light 双主题下 Viewport 顶部工具栏分段胶囊/磨砂浮层（Snap/Align/Issues）/方向轴 HUD 胶囊；Animator 蓝图双层网格/圆角悬浮节点卡片/运行态绿光与连线高亮；Timeline 传输胶囊/录音脉动/等宽时间码/三角头播放头/钻石关键帧/曲线区与 Sequencer 多轨圆角片段 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；原生 Tauri 窗口 Dark/Light 目视验收 | 见本批前端构建与单测结果 | 前端构建与单测通过；原生视觉待批次验收 |
| ARCH-P7-01 BuildSettings 多平台目标矩阵与剩余 8 个子面板双主题美化 | `packages/editor/src/{panels/BuildSettings.tsx,styles/subpanels-polish.css,main.tsx}` | BuildSettings 6 平台能力矩阵卡片（Windows/Android/Web 活跃 + macOS/Linux/iOS 预留）、Script VM/图形后端展示与非宿主目标一键复制 CLI 导出命令；BuildSettings / ProjectSettings / Material / SurfaceShader / Profiler / Sprite / SpriteAtlas / Effekseer / EditorWindow 全面 Dark/Light 语义化美化 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；原生 Tauri 窗口 Dark/Light 目视验收 | 见本批前端构建与单测结果 | 前端构建与单测通过；原生视觉待批次验收 |
| ARCH-P7-02 编辑器按钮状态优先级修复、Project/Inspector 布局修正与主入口 ErrorBoundary 防黑屏 | `packages/editor/src/{components/ui/EditorErrorBoundary.tsx,main.tsx,panels/{StatusBar,Viewport}.tsx,styles/{tokens,panels-polish,subpanels-polish}.css}` | Project Hub 按钮去青色与侧栏两列对齐、ToolBar/Dock/Viewport/Project/BuildSettings 悬停/按下/选中/禁用态一致性、Hierarchy 选中行高亮与 Inspector `Layer` 单行对齐、Project 面板过滤条 4 行网格去空白、主入口 `EditorErrorBoundary` 诊断防护、以及修复桌面开发模式下 `Viewport.tsx` 对冻结 React `props` 原型执行 `Object.assign` 导致的打开工程黑屏崩溃 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{viewportPendingPaint,nativeGameCompletionScheduling,designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；原生 Tauri 打开真实工程复测 | 经 `EditorErrorBoundary` 实机堆栈定位 `Viewport.tsx:1822` 并改用 `Object.create(requestedProps, descriptors)` 修复；前端构建与定向单测全通 | 前端构建与定向单测通过；原生 Tauri 实机打开工程待用户刷新确认 |
| ARCH-P8-01 PinK 级旗舰 IDE 界面重写（单层顶栏 / 左侧 Activity Rail / 悬浮毛玻璃视口 HUD / AI Copilot 侧栏 / 多主题色引擎） | `packages/editor/src/{theme/index.ts,components/ui/BrandMark.tsx,editorWindow/windows/PreferencesWindow.tsx,panels/{IdeTopBar,ActivityRail,AiAgentSidebar,Viewport}.tsx,App.tsx,main.tsx,styles/pink-ide.css}`、`packages/editor/tests/designSystemAndDraftInput.test.mjs` | 单层 42px 一体化顶栏（内嵌 MenuBar、居中场景/命令胶囊与播放胶囊、布局预设与 PinK/Cobalt/Emerald 主题色切换、AI 开关）零重叠；44px 左侧浮窗导航轨；圆角 OLED 黑曜石浮窗面板与留白槽；视口满画布悬浮毛玻璃 Gizmo HUD；右侧可折叠 AI Copilot 侧栏（宽屏停靠 / 窄屏磨砂覆盖不挤压工作区，支持场景诊断与快捷实体操作）；消除 `<select>` 双箭头并统一圆角复选框/滑块；补齐全站 `<select>` 单行省略防溢出、Game 工具栏顶部停靠换行不遮挡画布及 Hierarchy 窄面板搜索框自适应 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；浏览器实时截屏与原生 Tauri Dark/Light/三强调色实机验收 | 前端 `tsc -b && vite build`（2.83s）、20/20 单元测试与浏览器实机 3 轮截屏验收通过（含 Game 页签 `Portrait Full HD (1080 x 1920)` 零换行溢出与 Hierarchy 窄宽搜索框自适应） | 前端构建、单测与浏览器截屏验收通过；原生 Tauri 窗口待用户实机体验 |
| ARCH-P8-02 Release GPU+CPU 多对象/多光照/多粒子压力基准套件 | `crates/mengine-runtime/examples/benchmark_stress_suite.rs` | 1280×720 离屏真实硬件 GPU Timestamp + CPU 分段压测：1k/5k/10k 实例化对象、32 材质、500 动态移动对象、平行光 2048 阴影 + 4P/4S 及 64 光源溢出、5k/25k/100k 3D 粒子发射器及综合重负载场景（本地原始报告位于 `tmp/docs-artifacts/perf-bench/stress-suite-report.json`，不入库） | `cargo run --release -p mengine-runtime --no-default-features --features quickjs-runtime --example benchmark_stress_suite` | 已在本机 Intel Core Ultra 7 265K + AMD Radeon RX 6800 XT 完整实测通过：10k 对象 1 draw call / ~269 FPS，4P+4S 阴影 2k 对象 ~863 FPS，定位 100k 粒子 CPU 瓶颈（75.84ms CPU vs 0.90ms GPU）与 4+4 光源硬上限 | **本机 Release GPU+CPU 压测已完成** |
| ARCH-P8-03 AI Copilot 供应商配置 / 底部模型选择器、多会话历史与新会话、全量编辑器工具调用与浮窗白屏修复 | `packages/editor/{index.html,src/{ai/{copilotProviders,copilotTools,copilotSessions}.ts,editorWindow/{nativeEditorWindow.ts,windows/AgentSetupWindow.css},panels/AiAgentSidebar.tsx,styles/pink-ide.css},tests/copilotProviders.test.mjs}` | 浏览器模式下注册窗口统一走深色应用内 `EditorWindowHost` 浮窗（修复点击机器人按钮弹出白屏小窗，`index.html` 预置深色底防闪白）；AI Copilot 新增 10 家主流/本地供应商配置面板与底部双层模型选择器；新增持久化多会话历史记录（本地保存最多 40 个会话、首问自动命名、搜索过滤、切换恢复、单条删除/清空）与顶栏「新建会话 (`+`)」按钮；接入 11 个高频场景快捷工具 + 3 个 `AgentBridge` 全量桥接工具（覆盖全部 171 项编辑器能力），兼容 OpenAI / DeepSeek / Anthropic / Gemini 全协议异步多轮工具循环 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{copilotProviders,designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；浏览器实机与真实 API Key 联调 | 前端 `tsc -b && vite build` 与 25/25 单元测试全通（含多会话持久化、自动命名、新建/切换/删除回退及 171 项工具桥接） | 前端构建、单测与浏览器截屏验收通过；原生 Tauri 与用户真实 API Key 全能力实操待体验 |
| ARCH-P8-04 亮色主题全量修复与 Unity/PinK 节点属性交互升级（统一单条拾色器 / Transform 等比缩放锁 / 组件快捷重置 / RectTransform 快捷布局） | `packages/editor/src/{components/ui/ColorPickerPopover.tsx,panels/{uiFieldEditors,Inspector,RectTransformEditor,Material,MaterialInstance}.tsx,styles/pink-ide.css}` | 全量清零亮色主题下遗留的深色底/黑分割线/高对比度断层（Project 底栏与活动场景卡、RectTransform 锚点块与弹窗、Inspector `.comp` 卡片/`.insp-header`/搜索框/输入框、复选框、底栏、视口方向胶囊及浮动窗口）并统一全站 24/26/34px `<select>` 垂直居中；将全站 Color 属性（`Inspector`/`SchemaFieldEditor`/`Material`/`MaterialInstance`）从「颜色块 + 外部 Alpha 输入框」统一收口为单条 Unity/PinK 拾色栏（双半预览 + 底部 Alpha 进度条 + 单弹窗内置 SV/彩虹 Hue/透明 Alpha/吸管/`0–255` 与 `0–1` 切换/HEX+RGBA/色板）；新增 Transform XYZ 等比缩放锁与双击行/轴重置、全组件头一键快捷 Reset、RectTransform `Center/Fill/Pos 0/W↔H` 快捷布局条 | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{copilotProviders,designSystemAndDraftInput,defaultDockLayout,playbackToolbar,hierarchyCreateMenu,agentBridge}.test.mjs`；浏览器亮色模式实机截屏验收与原生 Tauri Dark/Light 切换回归 | 前端 `tsc -b && vite build`、24/24 单元测试与浏览器亮色模式 2 轮实机截屏验收通过（零 React 错误、全站 `<select>` 垂直居中、7 处颜色字段均收口为单条拾色栏） | 前端构建、单测与浏览器亮色模式验收通过；原生 Tauri Dark/Light 实机回归待批次验证 |
| RHI-P9-01 3D 渲染管线全盘重写（Multi-Scattering PBR / 卡渲 Toon / 标准 Blinn-Phong / Unlit / 4 级 CSM / 真 Cubemap IBL / 64+64 动态光源 / SSAO + Dual-Kawase Bloom + AgX） | `crates/mengine-rhi/src/{lib,renderer,shadows,ibl,sky,post_process}.rs`、`crates/mengine-rhi/src/shaders/*.wgsl`、`crates/mengine-assets/src/material.rs`、`crates/mengine-runtime/src/{frame_compiler,materials}.rs`、`crates/mengine-runtime/examples/render_pipeline_showcase.rs` | 4 级联 CSM 2048×2048×4 16 点泊松 PCF 软阴影（含 Alpha Cutout 与负缩放镜像）；GPU Compute 6 面 Cubemap IBL（FIS 镜面预滤波 + 余弦漫反射辐照度）；PBR / Toon / Standard / Unlit 四着色模型；64 点光 + 64 聚光 Storage Buffer；后不透明天空盒 + 指数高度雾；单采样 HDR 后处理栈（Depth Resolve → 半分辨率 SSAO + 双边模糊 → 5 级 Dual-Kawase Bloom → AgX/ACES/Neutral + FXAA + 严格 sRGB OETF）；旧示例与编辑器原生桌面回归 | `cargo test -p mengine-rhi --lib -- valid csm energy_conserving indexed_object`；`cargo check -p mengine-rhi -p mengine-assets -p mengine-runtime -p mengine-editor-host`；`cargo run -p mengine-runtime --example render_pipeline_showcase`；整库 `cargo test --workspace` 与编辑器交互回归 | 本机 DX12 实测通过：`mengine-rhi` 定向 18/18（含 8 份 WGSL Naga 校验、CSM 分割及真 GPU 12 阶段 96 帧像素一致性）、4 个核心 crate 零报错通过、`render_pipeline_showcase` 7 张 1280×720 离屏截图（本地 `tmp/docs-artifacts/pipeline-review/`）视觉验收通过 | 定向 GPU 测试与实机离屏画质验收通过；整库测试与桌面编辑器回归待批次验证 |
| RHI-P9-02 大型免费 3D 森林/城市 1:1 导入示例与鹈鹕环岛骑行示例 | `samples/{verdant-forest,metro-city,pelican-island-ride}/**`、`samples/README.md`、`scripts/{import-verdant-forest,import-metro-city,create-pelican-island-ride}.py` | `verdant-forest`（Poly Haven CC0 真实扫描树种/苔岩/倒木/蕨类 + PBR 林地 + 32-bit HDRI，809 实体）、`metro-city`（Kenney CC0 34 套城市/道路/车辆模型 + 完整 `colormap.png` + 32-bit 日落 HDRI + 25 盏实时路灯 + 16 辆动态车流，725 实体）与 `pelican-island-ride`（海岛骑行 98 实体，已修海岛地形绕序）的 1:1 渲染还原度、按键 1/2/3 PBR/Toon/Standard 热切换、自由漫游与编辑器打开/PC 打包回归 | `node scripts/build-samples.js`；`cargo run -p mengine-runtime --example render_pipeline_showcase`；在桌面编辑器与 Player 中实操验证按键切换、相机漫游与打包 | 全部示例 TS 编译通过、3 个工程 `.meta` 缺失数为 0、7 张 DX12 离屏实机截图（森林 13.4–16.8ms / 城市 10.7–11.6ms）均已肉眼验收通过 | TS 编译、`.meta` 核对与离屏出图验收通过；交互运行与打包待批次验证 |
| RHI-P9-03 NVIDIA ORCA AAA 级 Bistro / UE4 Sun Temple 1:1 导入（日夜/室内外光照对齐）与编辑器前端 `toon`/`standard` 材质支持 | `samples/{orca-bistro,orca-suntemple}/**`、`samples/README.md`、`scripts/{import-orca-bistro,import-orca-suntemple,import-gltf-showcase}.py`、`packages/editor/src/{materialAsset.ts,panels/Material.tsx}`、`crates/mengine-runtime/examples/render_pipeline_showcase.rs` | `orca-bistro`（420.9 万面、254 套 Spec-Gloss→Metal-Rough PBR 材质、60 盏动态暖色点光、`Main.mscene` 日间烈日 ↔ `Night.mscene` 巴黎夜景及 `[L]` 实时切换、`[1/2/3]` 着色切换）、`orca-suntemple`（60.6 万面、48 套 PBR 材质、15+ 处火盆点光、`Main.mscene` 室内圆厅拱门强光女神剪影 ↔ `Exterior.mscene` 室外阳台）与编辑器前端 `parseMaterialAsset` / `Material.tsx` 对 `toon`、`standard` 及 `toon_*` 参数的解析/保存；桌面编辑器交互打开、Play 日夜切换与 PC 打包回归 | `npm.cmd --prefix packages/editor run build`；`node scripts/build-samples.js`；`cargo run --release -p mengine-runtime --example render_pipeline_showcase`；桌面编辑器打开 `orca-bistro` / `orca-suntemple` 验证场景切换与 Play | 编辑器前端 `tsc -b && vite build`（2.85s）通过；Rust `ProjectSession::open` + `open_main_scene` + 全量 `load_material_asset` 对 5 个示例全通（0 错误）；Release DX12 实机离屏出图（Bistro 日/夜、Sun Temple 室内/室外 + PBR/Toon/Standard，本地 `tmp/docs-artifacts/pipeline-review/`）与原版参考图视觉验收通过；3,676 文件 `.meta` 缺失为 0 | 编译、宿主加载、前端构建与 DX12 实机参考图对齐验收通过；桌面编辑器交互与打包待批次验证 |
| RHI-P9-04 工程打开预加载进度条、多核并行贴图/网格解码、LUT Mipmap 加速与三视口零拷贝显存共享 | `Cargo.toml`、`Cargo.lock`、`crates/mengine-rhi/src/{lib,ibl,renderer}.rs`、`crates/mengine-runtime/{Cargo.toml,src/{textures,meshes}.rs}`、`crates/mengine-editor-host/src/{lib,viewport}.rs`、`packages/editor/src-tauri/src/lib.rs`、`packages/editor/src/{DesktopProjectGate.tsx,nativeViewportTransport.ts,styles/pink-ide.css}` | 桌面端打开/创建/恢复工程时展示全屏实时预加载进度条，加载完成再进入编辑器，消除大场景首帧 `Native viewport shared frame timed out`；`Cargo.toml` 为资产/解码依赖开启 Debug `opt-level = 2`；`build_material_mip_chain` LUT + 2×2 快路径去 `powf`；`rayon` 多核并发解码/生成 Mipmap 与静态 GLB（修复分批预热误驱逐旧贴图）；Scene/Game/Camera Preview 三视口零拷贝共享 GPU 纹理、静态网格与预滤波 IBL；`nativeViewportTransport` 超时放宽至 90s | `npm.cmd --prefix packages/editor run build`；`node --test packages/editor/tests/{designSystemAndDraftInput,agentBridge,defaultDockLayout,playbackToolbar}.test.mjs`；`cargo test -p mengine-rhi --lib shared_material`；`cargo test -p mengine-runtime --lib textures`；`cargo check -p mengine-editor-tauri`；桌面端实测打开 `orca-suntemple` / `orca-bistro` 加载耗时与切场景 | 前端 `tsc -b && vite build` 通过；编辑器前端单测 19/19 通过；`mengine-rhi` 共享材质单测 4/4 通过；`mengine-runtime` 贴图同步单测 16/16 通过；4 个核心 Rust crate `cargo check` 0 错误通过 | **已提交，待批次验证**（桌面端大场景实机加载耗时与切场景留待批次验收） |

### B001-01 Stand结束重选补充

变更为 `scripts/{warcraft_doodads.py,build-frost-original-doodads.py,frost-original-doodads-client.js}` 及对应探针／夹具／QA。源整数毫秒时钟驱动Stand结束重选、seek归零和下一步跳过；多候选对象共享候选资源、各自计时，单候选动态组共享更新，固定Death／suppressed排除。网格与发射器同步，提交成功才确认已发布帧。放置收据索引保持源顺序，分别统计网格部件、发射器和独立调度对象。

本补充不增加3/3计数。针对新增调度风险已执行：

- `node scripts/probe-frost-rea-doodads.mjs --cycle`：3组REA证据通过；首次callback组预期了本组未读取的Stand字符串，改用实际状态字段／调用地址后通过，原始运行记录保留于会话。
- `python scripts/probe-frost-rea-doodad-cycle-cpu.py`：28步原DLL时钟／结束分派／seek通过；`node scripts/test-frost-doodad-cycles.mjs` 对照该结果，并通过同clip重选、固定非循环重启、零／单位权重、批量一致及拒绝恢复检查。
- `python scripts/test-frost-doodad-stand.py --cycles` 和 `test-frost-original-doodads.mjs --project <project>`：26放置／5模型／96实体生成、来源顺序、资源摘要及回调检查通过。`test-frost-doodad-life.py` 八对象生成检查通过，Death和suppressed不加入调度。
- `node scripts/qa-frost-doodad-cycles.mjs <project>`：6个检查点与独立MSVCR120后续选择一致，覆盖clip／pose／材质／颜色／active、鱼的附属发射器和两个纯发射器；纯发射器结束重启后的像素贡献、暂停、重新Play／Stop恢复通过，0 error，测试进程正常退出。报告 `B001/doodad-cycles-1792728436649.json`，项目 `tmp/docs-artifacts/warcraft-map-tests/stand-fixture-mcuebye8/project`；生命夹具为同目录下 `life-fixture-bk90s45t/`。

复用本批EXE，没有全图生成、整库测试或构建；无整图性能改善结论。B001-01继续保留原版共享RNG初始化／调用顺序、隐藏／离屏更新、特殊状态队列、完整创建／模式、缺失Death原生展示、粒子求解器和同视角画面待测项。按[场景说明](designs/frostbound-realms/original-doodad-scene.md#stand结束重选验证)复现本补充；后续只验证上述剩余项与新增修复影响范围。

B001-01 地表图集采样补充：`build-frost-original-terrain.py` 生成64像素对齐图集和逐级边界约束Shader，防止缩小时混入其他地表图块；原地图位置／法线／索引、纹理层和基础像素不变。`test-frost-terrain-atlas.py` 与 `qa-frost-terrain-atlas.mjs` 的六色GPU对照通过：7种LOD下区域与各自中心基准最大差0，整图mip对照在LOD3／6的最大差201／205。Amazonia 26网格／1,502图块对比、原生远近景、重开／恢复与0 error通过，EXE复用，图集基础像素量减少约11.4%，未宣称整帧提速。证据 `B001/terrain-atlas-1792729576774.json`，GPU截图复用 `terrain-atlas-1792729481847.json`；测试入口修正前的失败记录均保留。新项目 `tmp/docs-artifacts/warcraft-map-tests/amazonia-atlas/project/`；其余既有完整装饰项目保留原版本。此为B001-01修复，不增加3/3计数，不重跑全库／全地图或构建。新Shader同场景性能对照和水面采样见下节，原版同视角验收仍待补；具体命令见[地表采样说明](designs/frostbound-realms/original-terrain-scene.md#地表缩小采样隔离)。

### B001-01 水面采样与图集性能补充

变更为 `scripts/build-frost-original-terrain.py`、`test-frost-water-atlas.py`、`qa-frost-water-atlas.mjs`、`qa-frost-atlas-performance.mjs`。水面按源帧对齐，逐级帧内repeat双线性与相邻mip插值；源45帧RGBA、26个GLB、场景／时钟／地表／深度纹理保持一致，基础像素量约减少6%。Python／JS语法与差异检查通过。

原生16组帧／LOD对照通过：色调映射前RGBA误差≤1/256，映射后平均通道差≤0.00311、最大13；旧路径LOD7最大差63。真实Amazonia水动画、Pause、Stop恢复、重新Play像素与0 error通过，报告 `B001/water-atlas-1792730970604.json`。复用 `1792730626971` 的固定／参考截图和 `1792730892027` 的线性比较截图；原始像素断言失败和项目切换失败记录保留。新地形项目 `tmp/docs-artifacts/warcraft-map-tests/amazonia-water-atlas-v2/project/`，不含装饰、单位或对局接入。

同Editor相同场景交替旧／新采样，每视角每模式18帧硬件timestamp：地表GPU pass全景1.08268→1.10280ms、近景1.30742→1.32826ms；水面全景1.10208→1.21182ms、近景1.32942→1.44512ms。报告分别为 `B001/atlas-performance-ground-1792730050507.json`、`B001/atlas-performance-water-1792730993831.json`。已补地表Shader成本与水面采样检查，未证明FPS提升。继续保留原版同视角、粒子求解器、完整创建／共享调度语义和主游戏接入待测；B001仍3/3，未重建引擎、重跑全库或全地图。

### B001-01 原版单位放置数据补充

原地图接入继续使用B001：`warcraft_units.py` 接入 `warcraft_map.py`、导出器与地图加载入口，保留经典7/9、8/11的单位／物品／金矿／起点、四种随机模式及全部配置字段；额外保留W3U／W3T／W3A覆盖原件，尚未应用。新增Python布局及导出测试、固定上游读取器对照、JASS字面量审计，REA探针增加WorldEdit `--units`。

5组单位检查与受影响导入器9组检查通过；8夹具及两图159条记录的独立字段／字节对照通过。两图155条CreateUnit、4个起点、10处资源量匹配；REA2组文件名／脚本生成引用通过。单次unittest discover因连字符模块名发现0项，不计通过；新增导出用例随后用importlib显式执行1项通过。产物 `tmp/docs-artifacts/warcraft-map-tests/unit-placements/` 与 `tmp/docs-artifacts/frost-original-maps/unit-evidence/`，命令和字段范围见[单位说明](designs/frostbound-realms/original-map-import.md#单位与物品放置)。未构建、重跑原生QA、遍历全地图或全库。

这些是开局数据与源文本对照；单位尚未实例化、JASS未执行。原尺寸坐标／寻路、对象覆盖、随机表求值、单位资源与出生流程、保存／联机及原版对局验收继续待测。B001保持3/3，02／03已通过，01未结算。

### B001-01 原版单位视觉补充

`build-frost-original-units.py`、共享模型资源类和地图加载入口把源模型、缩放、颜色、移动高度、采样Stand及PREM模型粒子接入独立场景；复用已有地形／装饰项目，`sloc`仅保留记录。Amazonia新增96个视觉对象／561实体，复用基础28实体，33模型、148更新组、338单位资产。2组变换／拒绝边界测试、生成资源摘要和基础网格／实体一致性通过；REA1组外观字段字符串证据通过。

`B001/original-units-1792732411819.json` 的全部变换／父子关系、动画、暂停、Stop恢复、金矿／石头人／飞羊像素贡献与重开一致通过，末尾待机羽毛断言失败；源轨道表明羽毛仅Death发射。失败项改为手动采样Death0.5秒后，定向 `--effects-only` 报告 `B001/original-units-1792732541325.json`通过，模型粒子有像素贡献、重开一致、0 error。原失败完整保留，不把手动采样当作死亡玩法。复用EXE，无全库／全地图／构建；未重新运行已通过目标。

新项目 `tmp/docs-artifacts/warcraft-map-tests/amazonia-units/project/` 只含地形与单位。完整装饰＋单位组合入口、其他地图、实际Unit创建／JASS／寻路／保存联机、原版同视角继续待测，B001仍3/3。复现命令见[单位视觉场景](designs/frostbound-realms/original-map-import.md#单位视觉场景)。

### B001-01 原地图组合入口验收

完整入口生成Amazonia地形／水面／装饰／单位项目：`tmp/docs-artifacts/warcraft-map-tests/amazonia-complete-visuals/project/`，2,452装饰放置、96单位视觉对象、7,403实体。新增`qa-frost-original-map-composition.mjs`，加载入口按项目内容返回组合或单位检查命令；本补充不增加任务计数。

原生定向报告`B001/original-map-composition-1792733463253.json`通过：合并后的放置名称与父引用、三层动画同时推进、暂停像素、Stop全部恢复、重开状态与像素一致，控制台0 error。单位资产与基础6,842实体／地形网格完整性检查通过。复用EXE，未运行旧单层QA、全库或构建；打开加快照5.01秒和截图耗时仅为观察值。全景／金矿周边截图保留本地，Editor正常退出，WebView锁缓存保留。

B001仍3/3，02／03已通过；01剩余原版行为／同视角、对象覆盖及主玩法接入未结算。复现入口见[合并地图说明](designs/frostbound-realms/original-map-import.md#合并原地图测试项目)。

### B001-01 大图绘制状态复用

变更：`crates/mengine-rhi/src/{renderer.rs,material_submission_tests.rs}`。shadow／forward pass内部复用未变化的纹理和网格绑定，forward同时复用管线、阴影采样及环境绑定；保留逐物体动态uniform、绘制次数与排序。该项处理组合原地图暴露的重复绘制准备，计入B001-01补充，不增加3/3计数。

已做定向验证：`cargo check -p mengine-rhi --lib`；材质提交2项GPU用例、独立嵌入视图1项通过；共享资源和混合资源各1次交替基准通过，像素与重复绑定基准逐字节一致。4,096共享物体世界通道3.299325→2.454825ms，混合输入4.879525→4.351100ms，均为CPU编码耗时。完整数值和命令见[第二十六阶段](performance-risk-todo.md#第二十六阶段大图绘制状态复用)，日志`tmp/docs-artifacts/testing-batches/B001-draw-bindings-*.log`。

状态：实现及定向GPU验证完成，**原生集成待批次执行**。下一次相关构建只做一次Editor构建，在Amazonia组合项目验证Scene／Game切换、不同相机／材质下绘制、Play／Pause／Stop与错误日志；涉及嵌入视图的原生场景一并验证。需要性能结论时固定相机／世界状态并对齐轮询帧做新旧比较。未重建原生EXE、未重跑地图QA或全库；上一版截图不作为此次修改的运行证明。B001-01其余原版行为与主玩法待测项继续保留。

### B001-01 原始WPM运行时

新增`game/warcraft-pathing.js`、`install-frost-original-pathing.py`、`test-frost-original-pathing.mjs`、`probe-frost-pathing-cpu.py`，地图入口自动安装；REA探针增加`--pathing`。原尺寸／原点／轴向的基础格查询、可变标志和独立快照接入生成项目脚本。此为地图接入补充，不增加3/3计数。

已完成定向检查：REA2组入口／类型／修改证据、原DLL259组掩码和4,608组标志写入、对应JS组合及矩形边界／畸形数据；Amazonia147,456格、Booty Bay294,912格在生成脚本中逐格匹配原WPM，Node VM重建恢复原值；重复安装和不同地图拒绝且原脚本保持。证据`tmp/docs-artifacts/frost-original-maps/pathing-evidence/`，Booty脚本夹具`tmp/docs-artifacts/warcraft-map-tests/pathing-runtime/booty-bay/`。新增来源摘要的首次断言因CRLF归一化失败；修复后只复测CRLF／LF字节保留、摘要、相同网格及生成脚本，结果见`pathing-evidence/installer.json`。容量拒绝及语法已检查，沿用不受影响的逐格结果。

**待合并原生验证**：与绘制状态修复共用下一次Editor构建，检查原地图项目加载及Play／Stop，核对新增`originalMapPathing`状态和场景恢复。尚未接入主模拟的移动／视野／保存、动态阻挡、路径搜索或JASS；静态网格查询不作为原版完整寻路行为验收。本次没有原生QA／全库／全地图或构建，B001-01继续保留。

### B001-01 同工程地图目录与场景生命周期

变更：`game/{client,map-session}.js`、脚本拼装／安装／缩略图导出工具、`Assets/Maps/amazonia/`、目录与项目构建场景。地图通过同一游戏选图菜单加载，返回／重载重建实体缓存、动画与 WPM 状态；原文件、转换来源和资产摘要随包保留。本项属于主玩法接入基础设施补充，不增加3/3计数。

已验证：`node scripts/test-frost-map-session.mjs` 的真实生成脚本菜单点击、场景替换、失败重试、旧遭遇战再开、WPM 隔离及摘要；安装器完整安装／非法和重复 ID 拒绝。Editor 共用一次 `cargo build -p mengine-editor-tauri --release --features custom-protocol`，日志 `B001/map-session-build.log`，EXE SHA-256 `8a6268d41aefb3d3fbac9a19c9cb69244b3c329c167c4d555abf6184f3dfcc63`，同时包含绘制状态复用和 WPM。

`qa-frost-map-session.mjs` 原生行为断言全部完成：菜单选原图、地形／装饰／单位动画、暂停像素、移动视角、重载、鼠标和键盘返回、再开原有遭遇战、Stop 恢复主场景和重开标题。报告 `map-session-1792743004654.json` 的最终日志查询因 limit=400 超过300上限而失败，保留失败状态。修正后用 `--logs-only` 仅补加载与日志检查，`map-session-1792743134396.json` 通过；原版缩略图及空白／无效控件隐藏的最后定向检查为 `map-session-1792743303829.json`，通过且0 error。未重复全库、性能基准、原地图全量遍历或构建。测试进程正常退出，WebView锁缓存保留。

仍待：独立 Player 打包后的场景加载、其他尺寸地图、多图间切换、原生嵌入视图，以及原版行为和完整对局接入。Amazonia 仅登记场景运行，主模拟任意尺寸、出生／资源／单位、动态寻路／视野／保存／网络和 JASS 继续留在 B001-01；原地图可见和动画正确不作为对局规则验收。此原生场景覆盖新 RHI 的实际地图绘制与生命周期，但没有新的整帧性能结论。

### B001-02 执行命令

```powershell
cargo test -p mengine-script --release --lib -- --test-threads=1
cargo test -p mengine-script --release --lib --no-default-features --features quickjs-runtime -- --test-threads=1
cargo test -p mengine-script --release --lib benchmark_command_batch_transport -- --ignored --nocapture --test-threads=1
cargo test -p mengine-script --release --lib --no-default-features --features quickjs-runtime benchmark_command_batch_transport -- --ignored --nocapture --test-threads=1
node scripts/test-frost-original-doodads.mjs --callback-smoke
node scripts/prepare-editor-build-sdk.mjs
cargo build -p mengine-editor-tauri --release --features custom-protocol
```

基准在同一进程交错比较逐条／批量 JSON 提交，先核对命令值和顺序；不含世界应用、绘制及 IPC。原生 SDK 与 EXE 一次构建后供本批所有集成场景使用。保留单命令路径的对照产物；相同最终二进制及场景无需因不同任务重复验收。

## 登记要求

1. 每项功能或修复使用稳定任务标识，提交前补充一行待测记录。提交尚未产生时记录准确路径，批次执行时根据Git历史补齐提交范围。一个任务的补充提交更新同一行。
2. 写明受影响行为、验收预期和可执行的命令／人工步骤；覆盖所需的关联模块和数据。仅写“全部回归”或“后续测试”不能作为测试计划。
3. 区分已经执行的快速检查和待执行的测试。新编写但未运行的用例标为待测；保留本次未执行的性能对照、真实运行和多客户端验收要求。
4. 在同一批内合并相同测试，并保留每个任务到测试的对应关系。记录所用代码、二进制、SDK和输入资产版本，确保结果覆盖本批集成状态。

## 批次执行

达到3个任务，或用户要求提前验证时，先汇总本批的变更和覆盖需求，再执行合并后的测试。按需要选择针对性用例、受影响模块测试、集成／原生运行和性能采样；全量仓库或全量地图／资产测试只有在累计影响需要时才加入。

同一构建与相同测试场景只执行一次，结果可同时覆盖多项任务。已有结果的代码和输入未变化时直接引用。测试过程中出现失败，记录原始错误和受影响任务；修复后重测失败项及修复影响范围。

发布或打包交付前完成相关待测项。只因批次未满而结束一次对话时，保留当前计数和台账，下一次接续，不自动把每轮对话当成完整验证批次。

## 结算记录

每批结束追加：批次号、实际提交范围、任务列表、合并后的执行项、通过／失败及未执行原因、证据目录、遗留问题。已通过的任务归入结算；失败或未执行的任务继续保留并关联后续修复，不能清零隐藏。当前批次所需覆盖全部完成后建立下一批。

### v2 批次 4 验证记录（2026-11-30）

验证任务 `task_b4d9287d` 覆盖 V2-ORCA-01～03，提交范围 `f34ae3c..9652b3d`，共 `3566c90`、`9652b3d` 两个实现提交。01 由 `3566c90` 引入，02 的切线、阴影与缓存变更随 03 一同进入 `9652b3d`。测试固定在干净的分离工作树 `9652b3de0291fe0b68d40540a0b6e1bc3add2419`，使用该提交的 `Cargo.lock` 与 `assets/`。环境为 Windows 10 19045、Ultra 7 265K、RX 6800 XT/Vulkan、rustc 1.100.1 与 Clippy 0.1.100。下列产物均相对于 `tmp/docs-artifacts/testing-batches/v2-batch-4/`。提交、资产树、锁文件与 Release EXE 摘要见 `integration.json`。

| 合并执行项 | 实际结果 | 证据 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 19 crate，0 错误，7 条文件长度软警告 | `architecture.log` |
| `cargo test --locked --workspace` | 46 通过，0 失败，1 忽略（批次 3 手动 Release 抓图）。含 GPU PBR/阴影/AgX、IBL/Bloom/SSAO、烘焙网格拾取、Gizmo 三模式选轴与 Play→Stop 字段恢复 | `workspace-test.log` |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | **失败**，退出 101，首个错误在 `me-asset`。用 `cargo clippy --locked --workspace --all-targets` 补采完整诊断，退出 0，去重后为 `me-asset` 1、`me-render` 12、`me-editor` 1 条警告 | `clippy.log`、`clippy-diagnostic.log`、`repro-orca02-clippy.log` |
| `cargo build --locked --release -p me-editor` | 一次构建通过，所有离屏采集和原生启动共用此 EXE | `editor-build.log`、`cargo-exits.json` |
| `me-editor.exe --capture-editor <输出.png> <预设> --viewport-only --width 1280 --height 720` | `--suntemple`、`--suntemple-ext`、`--bistro`、`--bistro-night` 退出 0 且出图。两套 Sun Temple 均 48 绘制包，两套 Bistro 均 254。目视核对室内外阴影、Bistro 日景立面与夜景街灯和暗部 | `captures.json`、`orca-contact.png`、各预设同名 PNG/日志 |
| Sun Temple 室内和 Bistro 日景的磁盘缓存复采，沿用上一行命令 | 采用独立进程与同一工作树的 `Library/Cache/fast_v4`，首次→磁盘温缓存的场景加载采样分别为 1,206→853 ms、3,031→1,673 ms。Bistro 夜景在已建立磁盘缓存后为 1,594 ms。两组冷温图逐像素一致 | `*-warm.log`、`warm-captures.json`、`pixel-check.log` |
| `me-editor.exe --capture-editor <输出.png> --open-menu file --width 1600 --height 900`，以及直接启动该 EXE | 固定版的 File 菜单确实缺少四个预设入口。原生窗口已启动，Windows 会话处于 `Disc`，普通及强制重绘后的窗口采集均为纯黑，点击尝试无可核对的加载记录 | `file-menu.png`、`file-menu.log`、`gui-session.txt`、`gui-*.png`、`gui-stdout.log`、`gui-actions.jsonl` |

| 任务 | 已验证 | 失败与待执行 |
| --- | --- | --- |
| V2-ORCA-01 | Sun Temple 室内外、Bistro 日夜的 GPU 离屏和固定版 Project 打开均通过，均有原生窗口 FPS 点采样。包含菜单修复的候选版通过四预设 File 菜单实测 | 固定版缺少 File 入口，候选版原生入口已回归通过 |
| V2-ORCA-02 | 胜利女神躯干近景目视通过。复现沿用室内命令，加 `--cam-pos 0.1,2.8,-13.5 --cam-target 0.0,4.0,-18.5`，见 `suntemple-statue-torso.png` 与日志。两套磁盘温缓存、Bistro 日→夜→日原生同进程复用和窗口 FPS 点采样完成 | 切线代码触发严格 Clippy。持续帧率对照待测 |
| V2-ORCA-03 | 烘焙网格拾取、Gizmo 选轴、Play→Stop 恢复 8 个表面/贴图字段的用例通过。Bistro 原生拾取与 Play→Stop 画面恢复通过，Sun Temple 原生拾取及右键加 W 漫游、中心均匀缩放、Project 树导航及场景/GLB/材质/贴图网格双击通过 | Bistro Gizmo 的 Y 轴平移把网格中心写入位置，产生 X/Z 跳变。修复后回归平移三轴、三平面和父级变换。严格 Clippy 余项见完整诊断 |

**阻断复现与派修**

- 严格 Clippy：在 `9652b3d` 运行 `cargo clippy --locked -p me-asset --lib -- -D clippy::chunks_exact_to_as_chunks`，退出 101，报 `crates/me-asset/src/cooker.rs:568:24`。该文件在队列候选 `6278548` 上内容一致。派修同时查看 `clippy-diagnostic.log` 中的 `gizmo.rs`、`gizmo_mesh.rs`、`overlay.rs`、`textures.rs` 和 `asset_import.rs`。修复后重跑严格 Clippy，并回归受影响的切线、拾取和纹理用例。
- ORCA 菜单：在 `9652b3d` 运行上表 File 菜单抓图命令。预期出现 `assets/README.md` 列出的四项，实际仅有 New Scene、Save Scene、Build Settings 和 Exit。`caf1956` 在 `crates/me-editor/src/menus.rs` 加回四个入口。候选版离屏命令 `me-editor.exe --capture-editor <输出.png> --open-menu file --submenu file-samples --width 1600 --height 900` 和活动桌面原生点击均验证通过，见 `desktop-candidate-file-samples.png` 及下方控制台补测。
- Gizmo 平移：在 `9652b3d` 启动 Release 编辑器，Project 打开 `assets/orca-bistro/scenes/Main.mscene`，在 Scene 左键点选蓝色摩托车 `Bistro/LMBR_00000c2_vespa`。保持 Move / Global，在 1600×900 客户区将绿色 Y 轴从 `(655,396)` 向上拖到 `(655,343)`。预期只有 Y 变化，实际 Inspector 位置从 `(0,0,0)` 变为 `(-15.878,1.794,12.515)`，摩托车车身跳离两轮。见 `desktop-baseline-12-stopped.png`、`desktop-baseline-13-gizmo-y.png`。定位到 `crates/me-editor/src/gizmo_drag.rs:164`、`:169`：平面和轴分支都把网格的世界 Gizmo 原点加偏移写入局部位置，该文件到 `6278548` 内容一致。修复后使用同一摩托车验证三轴、三平面，再补带父级变换的平移。

#### 批次 4 桌面补测（2026-11-30）

- 复用 `9652b3d` 的原 Release EXE，以 Windows 活动会话和 `gui-window.ps1` 向该测试窗口发送鼠标消息。Project 树进入 `orca-bistro/scenes`，选择日景后从 Assets > Open / Import 打开，再双击夜景与日景。场景日志为 1,697→15→16 ms，后两次 GPU 上传均为 0 ms。1600×900 窗口状态栏三次点采样为 112 / 96 / 158 FPS。证据为 `desktop-baseline-stdout.log`、`desktop-baseline-07-day.png` 至 `desktop-baseline-09-day-return.png` 和 `gui-actions.jsonl`。
- 左键点中摩托车，Inspector 选中正确实体，Gizmo 显示在网格中心。点击 Play 与 Stop 后，场景视口采样区域 `(286,135)-(1228,604)` 与 Play 前逐像素相同。证据为 `desktop-baseline-10-bistro-pick.png` 至 `desktop-baseline-12-stopped.png`、`desktop-play-pixels.log`。
- 后续会话再次变为 `Disc`，视口飞行与切 Sun Temple 的尝试只得到纯黑画面，见 `desktop-reconnect-session.txt` 和 `desktop-baseline-14-*.png`、`desktop-baseline-15-*.png`。同一轮的 `desktop-baseline-stderr.log` 保留 Kira/CPAL 停止音频流 panic，此处为单次观测。尚无活动桌面上的独立复现。
- 菜单恢复探针使用 `4700dcb` 的 Release EXE。该提交的引擎、依赖和资产与 `6278548` 一致。共享构建目录下 `cargo build --locked --release -p me-editor` 通过并复用缓存，EXE 摘要和版本见 `desktop-candidate-exe.json`、`desktop-candidate-sha.txt`。固定版既有 workspace 测试和离屏场景结果继续沿用。

#### 批次 4 Windows 控制台补测（2026-11-30）

复用既有固定版 `9652b3d` 和候选版 `4700dcb` 的 Release EXE，候选版 SHA-256 与 `desktop-candidate-exe.json` 一致，验证时 `1624711` 的运行输入与候选版一致。依次直接启动两份 EXE，使用 `gui-window.ps1` 按指定进程发送窗口消息和截取客户端。真实画面由 RX 6800 XT/Vulkan 输出，客户区 2400×1350。证据位于 `console-follow-up/`，操作坐标见 `gui-actions.jsonl`。

- **候选版 File 菜单**：从 File > Open Sample Scene 逐一打开 Sun Temple 室内、室外、Bistro 日景、夜景，四项标题、画面和加载日志相符。日志加载依次为 952 / 15 / 2,278 / 27 ms。窗口状态栏依次为 138 / 140 / 109 / 69 FPS，均为点采样。见 `candidate-01-file-menu.png` 至 `candidate-05-bistro-night.png`、`candidate-stdout.log`、`desktop-scenes-contact.png`。批次 5 若采用相同构建与输入，四个 ORCA 菜单场景可引用本结果。
- **固定版 Sun Temple**：从 Project 资产入口打开室内和室外，加载日志为 727 / 4 ms，窗口分别采到 133 / 146 FPS。室内点击胜利女神正确选中 `M_Statue_Inst`，按住右键加 W 后相机前移，选中保持。见 `baseline-04-interior.png`、`baseline-05-statue-picked.png`、`baseline-06-rmb-w-fly.png`、`baseline-08-exterior-open.png` 与 `baseline-stdout.log`。
- **固定版资产与中心缩放**：Project 网格双击导入 `suntemple_m00.glb`（56,576 三角面）、应用 `st_m00_pbr.mmat`、给选中网格赋 `st_m00_base.jpg`，均获得对应状态反馈。默认场景 `HeroSphere` 的 Scale 中心拖拽将三轴同步从 1 调到 1.4，位置仍为 `(0.4,0.75,0)`。见 `baseline-10-glb-open.png`、`baseline-12-material-open.png`、`baseline-14-texture-open.png`、`baseline-16-uniform-scale.png`。两个验证进程均经窗口关闭，stderr 为空。

#### 批次 4 阻断修复（`task_0129afd4` / `task_b4d9287d`）

- 平移手柄保留实际网格中心用于画面和拾取，将世界位移转换为父级局部向量后叠加拖拽前局部位置。Local 平移手柄包含祖先旋转，平面吸附在手柄基底内完成。不可逆父级拒绝开始平移。修改 `crates/me-editor/src/{gizmo_drag,scene_camera}.rs`。
- 严格 Clippy 整理 `crates/me-asset/src/cooker.rs` 和 `crates/me-render/src/{gizmo,gizmo_mesh,overlay,textures}.rs`，保持切线累加、拾取、网格绘制和有效尺寸采样规则。原诊断中编辑器旧版 `asset_import.rs` 的循环在现行 URP 候选源码中已移除。
- `cargo clippy --locked --workspace --all-targets -- -D warnings` 退出 0，`cargo test --locked --workspace` 48 通过、0 失败、1 忽略，`cargo build --locked --release -p me-editor` 退出 0。新增两项定向测试走屏幕射线和拖拽入口。以 Bistro Vespa 偏心 AABB 为夹具，覆盖根实体与两层旋转及非均匀缩放父级、Global/Local 三轴及三平面，有无吸附均验证世界位移，另验证零缩放父级。原始结果位于 `task_0129afd4/` 的 `cargo-exits.json`、`clippy.log`、`workspace-test.log` 与 `gizmo-tests.log`。

修复提交 `727bfc3ec02ad1a161502e2a2839f16ff71ca1d9` 为两个任务的共同集成版本。二进制、旧候选 `4700dcb` 与输入资产树摘要见 `task_0129afd4/integration.json`，锁文件与资产相同。复用 `c872875` 已通过的菜单、点选、操作及缩放记录，定向复测如下。

- **Bistro 原生复验**：从 File 加载日景，Scene 点选蓝色 Vespa，2400×1350 客户区沿绿色 Y 轴从 `(973,580)` 拖到 `(973,523)`。Inspector 位置为 `(0,0,0) → (0,0.608,0)`，Edit > Undo 后恢复 `(0,0,0)`。Gizmo 和车身随 Y 移动，车轮由独立网格组成。三轴、三平面、偏心和父级组合均由定向用例覆盖。证据 `task_0129afd4/vespa-transform-check.png` 及三张原图。
- **持续窗口帧率对照**：依次用修复前后 EXE，在同一 Windows 控制台、RX 6800 XT/Vulkan、2400×1350、Ultra 默认档和 Bistro 固定机位运行。每预设等待约 5 秒，读状态栏 FPS 7 次，相邻取样间隔约 1 秒。日景中位数 109→108 FPS，范围 108–109→106–109。夜景中位数 69→69 FPS，范围 60–70→69–70。证据 `task_0129afd4/fps-samples.json`、`fps-groups.png`、`{pre,post}-{day,night}-*.png` 及两份加载日志。本项为窗口 FPS 采样，记录未显示可分辨的持续下降。

**批次 4 已结算通过，进入批次 5。**

#### v2 批次 5 队列（3/3）

| 任务与提交 | 沿用的已有证据 | 合并验证余项 |
| --- | --- | --- |
| V2-SAMPLES-04 · `caf1956` | `tmp/docs-artifacts/demos-pbr-forest/` 五张快检图和 260 组资产侧车配对记录对应原提交。到 `6278548` 仅三份样例 `.mscene` 内容变化，未变化的资产与侧车沿用配对证据，运行画面按原版本引用 | 在统一的 Release EXE 上核对 PBR 展厅、校准矩阵、松林日景与迷雾的四组菜单切换和漫游。ORCA 四组菜单场景与批次 4 共用证据，开批时按构建和输入差异确定是否补测 |
| V2-URP-05 · `ff43f7b` | `tmp/docs-artifacts/urp-4k-upgrade/` 的五组 RX 6800 XT 画面及定向用例沿用。到 `6278548`，URP 渲染代码、锁文件与这些样例输入相同，编辑器另有原生场景按钮改动 | 原生 4K 窗口实测 Low/Medium/High/Ultra 4K 切换，记录 FPS 和视觉结果，覆盖 Scene/Game、Lighting 和 Quality |
| 深海花园 · `6278548`（`task_ec5169d7`） | 沿用同提交的 51 个资产及六项故障注入、四个 1080p 机位、Project/Inspector Open Scene、穿拱入洞的 Windows Vulkan 实测，见文末场景验收记录 | 与 URP 共用构建，补低档或软件适配器下的透明层和纹理降采样。已通过的四机位、静态资产与高档漫游无需再跑 |

深海花园原“原生样例场景批次 1/3”计入第三项，沿用四机位、静态资产完整性和高档漫游实测。

#### v2 批次 5 合并验证（2026-11-30）

本批功能提交 `caf1956`、`ff43f7b`、`6278548`，固定集成版为 `727bfc3`。共用上一节退出均为 0 的 Workspace 测试、严格 Clippy、Release EXE 和构建摘要。主窗口为 Windows 10 / RX 6800 XT / Vulkan。新增证据根目录为 `tmp/docs-artifacts/testing-batches/v2-batch-5/`，窗口操作使用批次 4 的 `gui-window.ps1`，消息序列见该批的 `gui-actions.jsonl`。

| 任务 | 执行与结果 | 证据 |
| --- | --- | --- |
| V2-SAMPLES-04 | 2400×1350 窗口从 File > Open Sample Scene 打开 PBR 展厅、校准矩阵、松林晨景、迷雾，加载分别为 1,025 / 23 / 1,666 / 1,559 ms，逐项检查画面与右键加 W 漫游。四组通过，另外四组 ORCA 菜单沿用 `c872875` 与本次 Bistro 证据 | `native-editor-stdout.log`、`{pbr-gallery,pbr-calibration,forest-morning,forest-misty}*.png`、`viewport-fly.log` |
| V2-URP-05 | 在 3840×2160 客户区打开 PBR 展厅，从 Edit > Project Settings > Quality (URP) 切换 Low / Medium / High / Ultra，面板状态随档位变化，三个相邻档的场景采样区域均有画面变化，窗口 FPS 点采样为 121 / 127 / 122 / 123。切到 2 by 3 后同时显示 Scene、Game 和 Lighting。档位交互通过，材质纹理上限失败 | `urp-tier-*.png`、`urp-tiers-contact.png`、`urp-scene-game-lighting.png`、`visual-final-check.log` |
| 深海花园 | 复制资产包到空验证工程，103 个资产及侧车文件摘要一致。启动同一 EXE，选择 Low 后从 Project/Inspector 打开 `Main.mscene`，1,784 ms 加载，其中 GPU 上传 420 ms。原生出生和前进视角可见透明光束，Low 新缓存的材质纹理为 10×2048 和 4×1024，超出面板 MaxTex 1024。透明层通过、纹理降采样失败，软件适配器未执行 | `abyssal-fixture.log`、`abyssal-stdout.log`、`abyssal-low-loaded.png`、`abyssal-low-final.png`、`abyssal-low-confirmed.png`、`abyssal-low-cache-dimensions.json` |

**派修复现**：用 `727bfc3` 的 Release EXE，在仅含 `assets/abyssal-garden/` 且没有 `Library/` 的工程中启动，进入 Quality (URP) 切 Low，再从 Inspector 打开 `assets/abyssal-garden/scenes/Main.mscene`。检查新建的 `Library/Cache/fast_v4/t_*.bin`，`METEX005` 后偏移 8 的 little-endian `u32` 为目标尺寸。实际有 10 个 2048，预期所有材质纹理不超过 1024。HDRI 单独缓存。调用链见 `abyssal-urp-texture-call-chain.log`：`RenderPipelineAsset.max_texture_size` 在设置界面回显，`crates/me-editor/src/asset_import.rs` 的烘焙与 `crates/me-render/src/pbr_pipeline.rs` 的纹理库仍使用默认 2048 上限。复测需覆盖以 Low 首次载入，以及切档后重新载入，核对 CPU mip 缓存与 GPU 纹理库采用一致策略。

#### 批次 5 URP 纹理上限修复

修复任务 `task_cecd2bc4` 计入批次 5 补充。固定候选为 `5138928e006f63b74e9de6e862cfb1dc06be5946`，EXE SHA-256、资产树及锁文件标识见 `urp-cap-fix/integration.json`。

场景导入使用当前 `RenderPipelineAsset.max_texture_size` 计算一次材质尺寸，烘焙、磁盘缓存和 GPU 纹理库使用同一计划。GPU 尺寸与计划一致时才复用显存资源，磁盘缓存按目标尺寸区分并校验缓存头。HDRI 使用原有独立策略。新增 `--nographics` 与离屏复验命令，在调用窗口事件循环前退出。

- `cargo clippy --locked --workspace --all-targets -- -D warnings` 退出 0。`cargo test --locked -p me-render -p me-editor` 13 通过、0 失败、1 忽略。一次 `cargo build --locked --release -p me-editor` 通过。架构、原批次合并结果与本批 4K 界面、样例导航证据继续沿用。
- 在两个新建的深海花园验证工程中运行 `me-editor.exe --nographics --verify-urp-materials <输出目录> --mscene assets/abyssal-garden/scenes/Main.mscene --urp-tiers <序列>`，序列分别为 `low` 与 `ultra,low,ultra`。使用 RX 6800 XT/Vulkan，两个工程的 103 个资产及侧车逐文件与原件一致，运行前无 `Library/`。
- Low 冷加载产生 11 个 1024 材质缓存，GPU 的 Albedo/Normal/ORM/Emissive 均为 1024。Ultra→Low→Ultra 为 `2048/2048/2048/1024 → 1024/1024/1024/1024 → 2048/2048/2048/1024`，磁盘合计 11 个 1024、10 个 2048。两个 Ultra 截图逐字节一致，Low 冷加载与 Low 重载截图也逐字节一致。
- 各次均为 452 个绘制包，其中透明 24 个。与禁用透明包的离屏对照中，Low 与 Ultra 分别有 203,031 和 218,969 个 RGB 像素变化。GPU HDRI 始终为 2048×1024、11 级，每个验证目录只生成一份 HDRI 缓存。
- 原始证据位于 `tmp/docs-artifacts/testing-batches/v2-batch-5/urp-cap-fix/`，包含 `cache-check.json`、`cold-low-output/report.json`、`tier-reload-output/report.json`、离屏截图、构建与测试日志。软件适配器未执行，本项按 Low 档硬件路径验收。

**批次 5 已结算通过。** 原始失败记录保留。Canvas 2D 进入下一批。

#### v2 批次 6 · Canvas 2D

| 任务 | 变更路径 | 快速检查 | 待批次验证 | 风险与状态 |
| --- | --- | --- | --- | --- |
| `subtask_aa236e72` 正交相机、精灵排序与保序 Quad | `crates/me-render/`、`crates/me-gpu/`、`crates/me-ecs/src/{lib,scene_hierarchy}.rs`、`crates/me-scene/src/format.rs`、`crates/me-editor/src/asset_import.rs`、`Cargo.lock` | `cargo test -p me-render --test canvas_2d`、`cargo test -p me-gpu --test ordered_quad`、`cargo test -p me-render --lib` 共 9 通过。覆盖跨层、负序、Z 量化与层级决胜、祖先失活、纯正交清屏与 URP 混合、两种采样、裁剪和同帧重复编码。两 crate 严格 Clippy 和架构检查通过。Player 640×360 离屏单击换序，交叠像素由 `(6,182,212)` 切到 `(255,196,97)`，清屏像素保持 `(20,26,38)`。产物位于 `tmp/docs-artifacts/testing-batches/canvas-2d-render/` | 集成版本用 Editor 无窗口捕获复测 Game 与 Player 的同尺寸输出、多视口重复绘制、重排后保存重载，并复验批次 5 纹理上限 | 已纳入 MVP 集成验证。不同适配器与更多透明图元组合保留在批次队列 |
| `subtask_18518a73` Canvas 场景数据与 Sprite 导入 | `crates/me-asset/src/{meta,lib,cooker}.rs`、`crates/me-asset/src/cooker/sprite.rs`、`crates/me-ecs/src/{hierarchy,lib}.rs`、`crates/me-scene/src/{canvas,format,hierarchy,lib}.rs`、`crates/me-scene/src/format/`、渲染组件序列化和 GPU 线性色彩格式接口 | `cargo test --locked --offline -p me-asset -p me-scene` 9 通过、0 失败。覆盖 v3 RON／二进制往返、快照恢复、v2 RON／二进制兼容、同级排序和样例中 4 组 Sprite GUID。两 crate 严格 Clippy、架构和 Player／UI Bridge 编译检查通过。日志位于 `tmp/docs-artifacts/testing-batches/v2-batch-6/scene-sprite/` | 在集成编辑器中打开 Canvas 样例，重排同级实体后保存重开，核对 Sprite 与 Canvas 遮挡顺序、Play／Stop 还原和旧 3D 场景加载 | 已纳入 MVP 集成交付。旧版二进制兼容依赖 v2 归档字段布局 |
| `subtask_c8c8c13f` 独立 Player 与原创样例 · `b3f968a` | `crates/me-player/`、`assets/canvas-2d-mvp/`、`Cargo.lock` | `cargo build --locked --release -p me-player`、Player 严格 Clippy 通过。按[样例命令](../assets/canvas-2d-mvp/README.md)在 RX 6800 XT / Vulkan 后台运行 Release Player，1280×720 与 1024×768 各通过初始、单击、双击和框外点击检查。计数 0→1→2，交叠采样 `#06B6D4 → #F59E0B → #06B6D4`，金色前景采样一致。5 组侧车与引用 GUID、3D 演示离屏抓图通过。`me-editor --capture-editor <PNG> --mscene assets/canvas-2d-mvp/scenes/Main.mscene.ron --game-tab --aspect 16:9 --width 1280 --height 720` 通过菜单共用的样例加载入口，Game 出图且状态栏显示打开路径 | 原生菜单点击、Play／Stop、悬停与移出取消、窗口尺寸调整及旧 3D 场景回归 | Player 与编辑器后台联调通过，活动桌面交互及其他适配器待批次验证。截图和日志位于 `tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-2d-mvp/` |
| `subtask_36e37335` Canvas 编辑器工作流与 Play／Stop | `crates/me-editor/src/`、`crates/me-scene/src/{canvas_transaction,transaction}.rs`、`crates/me-gpu/src/{ordered_quad,resources}.rs`、`crates/me-render/src/frame_2d.rs` | `cargo test -p me-editor -p me-scene` 14 通过、0 失败、1 忽略，四个受影响 crate 严格 Clippy 通过，架构检查 0 错、7 项软行数提示。运行 `cargo run -p me-editor -- --verify-canvas-editor tmp/docs-artifacts/canvas-editor`，在 RX 6800 XT / Vulkan 离屏验证菜单、自动建 Canvas、拖放与同级重排、RectTool 撤销重做、Sprite 导入保留 GUID、RON 原路径保存重开、Play／Pause／Stop 及旧 3D JSON 样例进入 Play。单击后计数为 1、木箱顺序 2→10，重叠区域 529 像素变化。普通 `--nographics` 与附带样例路径均退出 0 | 批次在同一提交验证其他适配器、更多 DPI／渲染倍率和多 Canvas 案例 | 已完成定向验证。实际运行证据见 `tmp/docs-artifacts/canvas-editor/`，验收使用输入模拟，不占用前台 |

##### 首个 Canvas 2D MVP 集成交付（`task_d224b4ba`）

集成范围为数据与资源导入、层序与 GPU 绘制、共用 Canvas 运行时、原生 Editor 和独立 Player。合入 `6176964`、`124e36a`、`b3f968a`、`992fcff` 及本次提交中的 Sprite 导入和 SceneAsset v3。运行期数据与资源改动集中在 `crates/me-{asset,ecs,scene,render,gpu,ui,ui-bridge,script}/`，应用入口位于 `crates/me-{editor,player}/`，样例位于 `assets/canvas-2d-mvp/`。同一 MVP 记作批次 6 的 1/3。下列结果为集成后的实际验收。

| 检查 | 结果与证据 |
| --- | --- |
| 架构、编译、测试 | `python scripts/check-arch.py` 0 错、7 条软行数提示。`cargo clippy --locked --offline --workspace --all-targets -- -D warnings` 退出 0，`cargo build --locked --offline --release -p me-editor -p me-player` 退出 0。初轮 10 个受影响 crate 定向测试为 50 通过、0 失败、1 忽略。层级联调修正后复验 `cargo test --locked --offline -p me-scene -p me-render -p me-ui-bridge -p me-editor -p me-player` 为 27 通过、0 失败、1 忽略，复用其余无代码变动的测试结果。 |
| 原生 Editor 后台冒烟 | `me-editor.exe --nographics --verify-canvas-editor <输出目录>` 调用真实菜单和窗口输入处理逻辑，覆盖创建和打开样例、编辑同级序、拖放、RectTool 撤销重做、保存重开、Play／Pause／Stop 和旧 PBR Calibration 场景进入 Play。点击改变 529 个重叠区域像素，Stop 恢复快照及选中项。用 `--nographics --capture-editor` 抓取 1280×720 的 16:9 和 1024×768 的 4:3 编辑器画面。 |
| 独立 Player、样例及侧车 | 按样例 README 双分辨率运行 `--headless-capture` 与 `--simulate-click`。两种分辨率各通过初始、单击、两次点击和框外点击检查。计数为 0→1→2，重叠像素为 `#06B6D4 → #F59E0B → #06B6D4`，前景盾徽与框外点击结果保持一致。4 张原创 RGBA 位图及场景的 5 组侧车均已跟踪，样例脚本核验 GUID 唯一及引用匹配。 |
| 旧 3D 兼容性 | 初轮深海花园 Ultra 重载与批次 5 输出有像素差异。精灵先序写入使纯 3D 实体发生 ECS 架构迁移，改变了遍历顺序。本次在 `crates/me-scene/src/hierarchy.rs` 限制先序组件只写入 Sprite 实体，计算仍包含完整层级。用同一深海花园夹具、RX 6800 XT/Vulkan 和 `--verify-urp-materials` 复验，Ultra→Low→Ultra 的三张 PNG 全部与批次 5 已验收截图逐字节一致，纹理档位和透明绘制均通过。 |

证据根目录为 `tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-2d-mvp/integration/`。最终候选提交和双 EXE SHA-256 见 `final/integration.json`，Editor 和 Player 证据分别在 `final/editor/` 和 `final/player/`，旧 3D 对照在 `final/urp-against-batch-5.json`。架构、Clippy、定向测试和两次 Release 构建日志同目录保留。后台验收通过。活动桌面物理输入、其他适配器和更广的 DPI、渲染倍率组合继续留待批次验证。

##### Canvas 样例首帧 HUD 补验（`task_22737b39`）

修复提交 `a847f155112a063066b576e92bf1fbaa656501e1`，计入首个 Canvas 2D MVP，批次 6 仍为 1/3。依照 `task_e0f2a180` 回执，用 `8da98d5` 的 Player 加载保存副本，复现木箱层序为 2、首帧 HUD 显示 1。`crates/me-ui-bridge/src/{canvas,canvas_actions,canvas_tests}.rs` 在启动 Play 会话时从按钮绑定的 SpriteRenderer 初始化 HUD。Editor 在保存编辑态快照后初始化，独立 Player 在载入场景后初始化。入口和后台断言位于 `crates/me-editor/src/{scene_ops,headless_canvas}.rs` 和 `crates/me-player/src/main.rs`。

- `cargo test --locked --offline -p me-ui-bridge -p me-editor -p me-player` 为 14 通过、0 失败、1 忽略。`cargo clippy --locked --offline -p me-ui-bridge -p me-editor -p me-player --all-targets -- -D warnings`、`cargo build --locked --offline --release -p me-editor -p me-player` 和 `python scripts/check-arch.py` 均退出 0，架构检查保留 7 条软行数提示。
- RX 6800 XT／Vulkan 后台运行 Editor，从菜单编辑木箱层序 1→2，保存并重开。进入 Play 首帧为 `Clicks: 0 | Crate Order: 2 (Behind)`，两次点击依次为 `Clicks: 1 | Crate Order: 10 (Front)`、`Clicks: 2 | Crate Order: 2 (Behind)`。Stop 恢复编辑快照和选中项。场景和侧车的保存字节检查与旧 PBR Calibration 进入 Play 冒烟通过。
- 独立 Player 加载同一保存副本，1280×720 和 1024×768 的首帧、一次点击、两次点击共六张截图均与参考图的 RGB 像素一致。参考图由旧 Player 运行仅校正序列化 HUD 文案的临时副本生成。旧 Player 直接加载原保存副本时，首帧与参考图只在层序数字所在区域有差异。全部原始命令及退出码见 `player/checks.json`。

在仓库根目录复现。Player 的点击坐标使用保存后按钮的位置，分别为 `755,661` 和 `626,713`。比较脚本分别运行 0、1、2 次 `--simulate-click`。

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-hud-order'
& target/release/me-editor.exe --nographics --verify-canvas-editor "$proof/editor"
python "$proof/verify-player.py" tmp/docs-artifacts/task_e0f2a180/bin/me-player.exe target/release/me-player.exe "$proof/editor/project" "$proof/player"
```

`$proof` 下的 `integration.json` 记录候选和 Release 二进制 SHA-256，`editor.log`、`editor/`、`player/` 保存后台实测结果。活动桌面物理输入、其他适配器及更多 DPI／渲染倍率沿用批次队列。

##### Canvas 2D 实现后 UE 走查（`task_fe2879b3`）

固定候选为 `a847f155112a063066b576e92bf1fbaa656501e1`。复用集成、HUD 修复以及独立 QA 的输入模拟与保存重开证据。新增 21 张离屏截图，覆盖菜单、Hierarchy／Inspector、Scene／Game、1024×720 与 880×640 的 Default／2 by 3 和异常状态。菜单与编辑运行主链路通过。完整 UE 验收待整改，优先处理 P1 无激活相机时 Game 仍绘制回退透视场景并缺少恢复入口，以及 P2 窄窗控件裁切和缺失 Sprite 错误态。逐项结果、优先级和复现脚本位于 `tmp/docs-artifacts/task_fe2879b3/receipt.md` 与同目录 `capture.py`。真实键鼠、系统焦点、中文 IME、拖边缩放与未覆盖的交互登记在回执，后续在独立会话验证。此项为审核记录，批次 6 仍计 1/3。

##### Canvas 无相机预览与 Sprite 缺图反馈补验（`task_f3def53b`）

修复提交 `81438b9612f8a89c580684b290b42b1f8ebe5c6e`，处理 Canvas UE E-01／E-05 和走查 UE-01／UE-03，计入首版补充，批次 6 仍为 1/3。涉及 `crates/me-editor/src/` 的 Game 视口、合成、Sprite 缓存、Inspector、RectTool 和后台验收，及 `crates/me-render/src/{extract,sprite_pass}.rs`、`crates/me-gpu/src/ordered_quad.{rs,wgsl}`、`crates/me-ui-bridge/src/{canvas_draw,canvas_tests}.rs`。

- **相机恢复**。Game 使用渲染提取确认是否有激活相机。无相机时清除世界绘制并保留 Overlay Canvas，告警在独立区域。后台停用唯一相机、点击 `GameCreateCam2DBtn`，Game 中心抽样的世界精灵像素为 669→0→669，无相机帧的 HUD 标题仍有 81 个亮色像素。创建相机可撤销，停用相机实体也能触发告警。
- **Sprite 恢复**。未解析引用使用洋红棋盘及红色错误状态，复用 Inspector 资产拾取器。Game 中心抽样捕获 222 个洋红像素。连续帧及撤销后的同一缺失引用只产生 1 条 Console `WARN`。选 `None` 显示纯色方块，重绑 `prop_crate.png` 后中心 RGB 区域恢复到有效参考帧。Overlay UiImage 的缺图与空引用分支也有定向单测。
- **定向回归**。Editor 与 UI Bridge 14 通过、1 忽略，Ordered Quad 与 2D 渲染集成测试 4 通过，合计 18 通过、0 失败、1 忽略。严格 Clippy、Release 构建及架构检查通过，架构检查有 8 条软行数提示。PBR Calibration 保持透视并进入 Play。独立 Player 用同一保存副本在 1280×720 和 1024×768 各单击一次，两个 PNG 均与走查候选逐字节一致。其他适配器、DPI、物理输入及此次范围外的 UE 走查项仍在后续队列。

在仓库根目录复现，输出目录与临时样例副本均在 `tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-preview-feedback/`。`editor.log` 和 `editor/07-*.png` 至 `editor/15-*.png` 为主要后台证据，`integration.json` 保存候选、二进制及 PNG SHA-256。

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-preview-feedback'
cargo test --locked --offline -p me-editor -p me-ui-bridge --bin me-editor --lib
cargo test --locked --offline -p me-gpu -p me-render --test ordered_quad --test canvas_2d
cargo clippy --locked --offline -p me-editor -p me-render -p me-gpu -p me-ui-bridge -p me-player --all-targets -- -D warnings
python scripts/check-arch.py
cargo build --locked --offline --release -p me-editor -p me-player
& target/release/me-editor.exe --nographics --verify-canvas-editor "$proof/editor"
& target/release/me-player.exe --project "$proof/editor/project" --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --simulate-click '755,661' --headless-capture "$proof/player-1280x720.png"
& target/release/me-player.exe --project "$proof/editor/project" --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1024 --height 768 --simulate-click '626,713' --headless-capture "$proof/player-1024x768.png"
```

##### Canvas UE-01／UE-03 独立复验（`task_29356364`）

固定 `a847f155112a063066b576e92bf1fbaa656501e1` 与 `81438b9612f8a89c580684b290b42b1f8ebe5c6e` 的 Release Editor，SHA-256 与交付清单一致。执行 `python tmp/docs-artifacts/task_29356364/retest.py`，5 次离屏命令退出 0。UE-01 告警与 Overlay HUD 分区，模拟创建正交相机后世界像素 **669→0→669**，撤销后恢复入口。UE-03 缺图由白块变为洋红棋盘，Console 在下一帧显示单条缺图 WARN，模拟清空、撤销与重绑后恢复原 GUID、路径和参考像素。1600×900 双视口的 Inspector、Console 文本仍有截断，告警帧状态栏可见完整路径。回执、逐命令记录和 PNG 位于 `tmp/docs-artifacts/task_29356364/`。两项后台复验通过，物理输入仍待独立会话。批次 6 保持 1/3。

##### Canvas 窄窗与编辑器交互独立复验（`task_91e2c756`）

修复树 `tmp/task-43fee63a/` 的 27 个变更文件已冻结为本地候选 `dbab9dc22df0a9b41a2504b852e3997e2033586a`。在 AMD Radeon RX 6800 XT / Vulkan 上，1024×720 和 880×640 的 Default／2 by 3 布局通过 UE-02、UE-04～UE-08 的后台复验。检查覆盖关键控件命中、锚点修饰键及边距往返、零宽拖动恢复、空态快捷操作、实际批次统计和 Game 捕获期快捷键。执行 `python tmp/docs-artifacts/task_91e2c756/retest.py`，8 个离屏进程退出 0，补充探针 1 通过、0 失败，合计 41 张 PNG 通过校验。逐项判定和命令见 `tmp/docs-artifacts/task_91e2c756/receipt.md`。

独立会话待测队列为 NATIVE-01 窗口拖边／Dock 调整及系统 DPI、NATIVE-02 真实锚点修饰键和跨视口拖动恢复、NATIVE-03 Windows 中文 IME 与焦点、NATIVE-04 实际 Game 捕获、系统键盘重复和跨窗焦点切换。此项为复验记录。

##### Sprite 图集、切片与像素相机（`task_ca428ff9`）

实现候选 `3007ddb4bf490169f9f818d1b7476aaf7d83317a`。新增图集页确定性烘焙、原子发布与按条目回退，场景用源 GUID 和稳定子图 ID 引用。世界 Sprite 与 Canvas Image 共用九宫分块及采样边界规则。Editor 的 Sprite Editor、Project Inspector 和 Game 接入图集、切片及像素相机，Player 复用世界整数合成，Canvas 仍使用输出槽布局与命中。场景写入 v4，兼容 v2／v3 RON 与冻结归档。实现分布在 `crates/me-{asset,base,cli,editor,gpu,player,render,scene,ui-bridge}/`，固定夹具及 9 组资产侧车位于 [assets/sprite-atlas-pixel-perfect](../assets/sprite-atlas-pixel-perfect/README.md)。本项为独立功能，批次 6 累计 **2/3**。

| 检查 | 结果 |
| --- | --- |
| 编译、迁移与几何 | Release Editor／CLI／Player 构建通过。资产、基础几何、Editor、场景与 Canvas Bridge 定向测试及三组 GPU 集成测试合计 **42 通过、0 失败、1 忽略**。严格 Clippy 通过，架构检查 19 个 crate、0 错、8 条文件行数提示。 |
| Editor 制作与保存 | 用正常菜单创建图集及侧车、添加目录、Pack 并重新加载。Sprite Editor 应用切片改名，保留 GUID、ID 和矩形。两类组件的子图引用与绘制模式保存重开，覆盖撤销／重做，以及相机编辑、Play／Pause／Stop。 |
| 图集烘焙与故障 | 两次冷烘焙与热烘焙的三页清单和载荷哈希一致。实际纹理页提交为 `0→1→0`，Quad 数为 `1→1→9`。图集、散图与缺页回退截图逐像素一致。源图连同侧车移动后仍命中原 GUID 与内容键。无效 Padding 拒绝发布且旧缓存哈希一致，删除引用切片后 Player 返回非零并诊断原键。 |
| Editor／Player 画面与输入 | 960×540、1280×720、1025×769 和 240×135 的世界采样区逐像素一致。倍率依次为 3、4、3、1，后两项验证奇数留边及 1:1 居中裁切。Editor 另以模拟 150% DPI 和 Render Scale 1.25 验证。世界 Sprite 和 Canvas Image 的 31×21 Tiled 区块在两端一致，四角和尾块采样通过。世界黑边上的 HUD 点击命中，按钮外点按保持原画面。 |
| 旧 Canvas 回归 | `--verify-canvas-editor` 退出 0。以固定旧 Player 加载同一 v3 保存副本作对照，1280×720 与 1024×768 单击后的输出 RGBA 逐像素一致。 |

在仓库根目录执行。候选在 AMD Radeon RX 6800 XT／Vulkan 上后台运行，冻结的 Release EXE 位于 `tmp/docs-artifacts/task_ca428ff9/bin/`。脚本使用 Pillow，旧 Canvas 对照复用 `tmp/docs-artifacts/task_fe2879b3/bin/me-player.exe` 与 `tmp/docs-artifacts/task_e0f2a180/editor/project`。

```powershell
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli
python tmp/docs-artifacts/task_ca428ff9/verify-release.py
```

`tmp/docs-artifacts/task_ca428ff9/final/integration.json` 记录候选、三个 EXE 的 SHA-256、23 条命令及退出码、缓存哈希、实际页绑定与像素断言。原始截图及日志与清单同目录，定向测试和架构日志位于 `tmp/docs-artifacts/testing-batches/sprite-atlas-pixel-perfect/`。本任务后台定向验收通过。批次继续跟踪完整 UE 故障矩阵、窄栏与键盘焦点、原生拖拽及跨屏 DPI、其他适配器。

##### Canvas 窄窗整改集成（`task_5396ff2f`）

在 `rewrite/v2` 的图集基线 `3007ddb` 上合入 `task_43fee63a` 已验收的 `dbab9dc`。集成提交 `791b7dd`，固定验证候选 `c74d42790917c838c12d27a4f554a994e6e1c5c1`。编辑器输入、Inspector、RectTool、视口和后台入口位于 `crates/me-editor/src/`。`crates/me-gpu/src/ordered_quad.rs` 与 `crates/me-render/src/frame_2d.rs` 向 Game Stats 提供实际 world／overlay 提交数，保留图集页和像素整倍合成。`crates/me-gpu/tests/ordered_quad.rs` 覆盖图集 UV clamp 夹具的 4 次提交／7 个 Quad。此项计入 Canvas 首版整改补充，批次 6 保持 **2/3**。

| 定向检查 | 结果 |
| --- | --- |
| Canvas 窄窗 | AMD Radeon RX 6800 XT／Vulkan 上，1024×720 和 880×640 各自通过 Default／2 by 3。四种组合均覆盖锚点网格、Shift／Alt、边距往返与撤销、零宽拖动恢复，以及 Game 捕获中的 Shift+Space、Ctrl+1–5、重复／释放和 Esc。四组 Stats 均为世界 1 批／4 Quad、UI 1 批／65 primitive。离屏脚本 5 个进程均退出 0，校验 39 张 PNG，含 4:3／9:16／Free，另完成原 Canvas 后台回归。 |
| 图集、切片与像素相机 | Editor 作业验证图集创建、Pack、切片重绑与撤销／重做及保存重开。CLI 烘焙与 Player 页回退、九宫格和像素相机通过 18 条检查，含 2 次预期错误退出。7 张输出和图集基线逐像素一致。四种物理目标验证整数倍、奇数留边和 1:1 裁切。880×640 的 2 by 3 Game 离屏捕获同时验证了像素相机在 380×217 目标上的 1× 合成和 world／UI Stats。 |
| 编译与定向测试 | Editor／Player／CLI Release 构建通过。严格 Clippy 退出 0，Editor、OrderedQuad、Canvas 渲染和像素相机测试合计 **20 通过、0 失败、1 忽略**。 |

在仓库根目录执行，`$proof/bin-c74d427/manifest.json` 记录固定 Release EXE 的 SHA-256。

```powershell
$proof = 'tmp/docs-artifacts/task_5396ff2f'
cargo clippy --locked --offline -p me-editor -p me-player -p me-cli -p me-render -p me-gpu --all-targets -- -D warnings
cargo test --locked --offline -p me-editor --bin me-editor
cargo test --locked --offline -p me-gpu --test ordered_quad -p me-render --test canvas_2d --test pixel_perfect_frame
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli
python "$proof/verify-narrow.py" --bin "$proof/bin-c74d427" --candidate c74d427
python "$proof/verify-atlas.py" --bin "$proof/bin-c74d427" --candidate c74d427
```

证据位于 `tmp/docs-artifacts/task_5396ff2f/` 的 `narrow-20261130-052753-077893/integration.json`、`atlas-20261130-052753-100356/integration.json`、`*-final.log`。窄窗像素相机叠加 Stats 的捕获和日志为后者目录下的 `pixel-editor-narrow-stats.{png,log}`，在其中的 `editor/project` 运行固定 Editor，参数为 `--nographics --capture-editor <输出.png> --mscene assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron --width 880 --height 640 --layout 2by3 --game-tab --aspect free --stats`，使用 `RUST_LOG=info,me_render::frame_2d=trace` 记录整数合成。

后台定向验收通过。原生待测沿用 NATIVE-01 窗口拖边、Dock 调整和系统 DPI，NATIVE-02 实际锚点修饰键、跨视口拖动恢复及图集拖放，NATIVE-03 Windows 中文 IME 与系统焦点，以及 NATIVE-04 实际 Game 捕获、系统键盘重复和跨窗焦点切换。

##### Sprite 图集预览与九宫格引导线补验（`task_126ce689`）

UA-01／UA-02 局部验证候选为 `0bd02c10f26620cde3e08dcbda253cb6f5e42587`。改动位于 `crates/me-editor/src/{control_actions,controls_ctx,headless,sprite_atlas_ui,sprite_slice_editor}.rs` 和 `headless_canvas/atlas.rs`。Project 选中与 `--inspect-asset` 共用发布清单加载。标记使用直角绘制，选中小条目使用以原矩形中心定位的最小四像素选框，Slice Editor 显示对应边长标注。

AMD Radeon RX 6800 XT／Vulkan 上，首次选中已发布图集即显示三页，第一页存在实际纹理像素。切片 #3 选框在截图中新增 12 个高亮像素，Repack 保留选择和页码。九宫格四条引导线均有实际像素，L／B／R／T 标注节点齐全。CLI 冷烘焙后，分别用 1600×900 和 880×640 的 2 by 3 布局执行 `--capture-editor --mscene assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron --inspect-asset sprite-atlas-pixel-perfect/Fixture.spriteatlas.ron`，两次退出 0。图集回归的 18 条命令达到预期，含两次预期错误退出，缺页源图回退逐像素一致。Canvas 窄窗回归的 5 个进程均退出 0，校验 39 张 PNG。

```powershell
$proof = 'tmp/docs-artifacts/task_126ce689'
cargo clippy --locked --offline -p me-editor --all-targets -- -D warnings
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli
python "$proof/verify-atlas.py" --bin "$proof/bin-0bd02c1" --candidate 0bd02c1
python "$proof/verify-narrow.py" --bin "$proof/bin-0bd02c1" --candidate 0bd02c1
```

局部证据位于 `tmp/docs-artifacts/task_126ce689/` 的 `bin-0bd02c1/manifest.json`、`atlas-20261130-054524-619351/integration.json`、其 `editor/atlas-*.png` 与 `editor/01-sprite-editor.png`，以及 `narrow-20261130-054524-594622/integration.json` 和 `cli-cold-*.{log,png}`。

**UA-01～UA-03 集成候选**为 `a1eb00a6134725ea19034de2ac46d599fa718cf2`。`690c962` 合入 UA-03，`e82c701` 让左键独占当前拖放。变更位于 `crates/me-editor/src/` 的 `asset_db.rs`、`project_panel.rs`、`state.rs`、`controls.rs`、`keyboard.rs`、`main.rs`、`inspector_2d_actions.rs`、`sprite_atlas_ui.rs` 和 `headless_canvas{.rs,/atlas.rs,/atlas/project_slices.rs}`。Project 列表和网格读取已 Apply 的 Multiple 子图，按源 GUID 记住展开状态。按下保留 Inspector 对象，释放时校验 GUID、相对路径和子图 ID，再走现有场景事务或图集成员编辑。

| 定向检查 | 固定候选实测 |
| --- | --- |
| 冷选中与像素 | 三页发布图集首次选中即显示纹理，Repack 保留选中键及页码。切片 #3 新增 12 个高亮像素，四条九宫格引导线均可见，四边标注齐全。CLI 冷烘焙后 1600×900、880×640 两张捕获与 UA-01／UA-02 局部证据逐像素一致。 |
| 缺页与渲染回归 | Editor／CLI／Player 的图集与像素相机共 18 条命令达到预期，含无效图集、失效子图两次预期错误。缺页的源图回退像素一致，七张基准图通过对照。 |
| Project 与窄窗 | 正式 UiTree 和指针入口验证 Scene、Hierarchy、SpriteRenderer、UiImage、Sprite Atlas 五个目标均保存相同源 GUID、路径和 ID #4。覆盖 Inspector Undo／Redo、图集 Apply 去重、单次拖放事务、Esc、右键干扰、失效键和 880×640 列表展开。Canvas 窄窗脚本五个进程退出 0，校验 39 张 PNG，覆盖两尺寸和两种布局。 |
| 编译与测试 | Editor／Player／CLI Release 构建及 Editor 严格 Clippy 退出 0。Editor 测试 13 通过、0 失败、1 忽略，含 Gizmo 平移两项。 |

```powershell
$proof = 'tmp/docs-artifacts/task_126ce689'
$bin = "$proof/bin-a1eb00a"
cargo clippy --locked --offline -p me-editor --all-targets -- -D warnings
cargo test --locked --offline -p me-editor --bin me-editor
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli
& "$bin/me-editor.exe" --nographics --verify-project-sprite-slices "$bin/project-slices"
python "$proof/verify-atlas.py" --bin $bin --candidate a1eb00a
python "$proof/verify-narrow.py" --bin $bin --candidate a1eb00a
```

二进制摘要、命令日志和 CLI 冷选中捕获在 `bin-a1eb00a/`。图集像素证据在 `atlas-20261130-060603-213406/` 的 `integration.json`、`editor.log`、`editor/atlas-small-entry-{unselected,selected}.png`、`editor/01-sprite-editor.png`，窄窗报告在 `narrow-20261130-060603-192826/integration.json`。以上路径均相对于 `tmp/docs-artifacts/task_126ce689/`。

进阶 Canvas 联调在 `tmp/task-126ce689-canvas-joint/` 把 `6ec7592` 的场景契约和 `42179f1` 的渲染契约叠加到固定候选。源码和夹具应用通过，台账同区段的合并冲突待正式集成时合并记录。`cargo check --locked --offline -p me-editor -p me-player` 退出 0，`cargo test --locked --offline -p me-scene --lib` 13 通过、0 失败。运行 `cargo test --locked --offline -p me-render --test pixel_perfect_frame` 时，默认 DX12 路径 3 通过、1 失败，FXC 对 PBR 着色器报 X3511。用隔离工作树的 `canvas-joint-vulkan-probe.patch` 选用 Vulkan 后复测 4 通过、0 失败，包含最终像素目标的整数留边和 1:1 裁切。探针已从源码撤回，两种后端的日志均保存在 `bin-a1eb00a/canvas-joint-*.log`。

本项纳入批次 6 的图集补充，计数 **2/3**。原生拖放继续排队。

##### 进阶 Canvas 投影、裁剪与输入（`task_1b3d126a`）

- 变更位于 `crates/me-{scene,render,gpu,ui,ui-bridge,editor,player}/`、`Cargo.lock`、`crates/me-scene/tests/fixtures/legacy-v4.*` 和 `assets/canvas-render-modes/scenes/Main.mscene.ron{,.meta}`。场景写入 v5，兼容读取 v2／v3／v4。共享运行时以同帧出图相机计算 World／Camera／Overlay 并保序绘制，按绘制逆序处理有向裁剪和指针命中。相机绑定随保存、删除撤销及 Play／Stop 恢复。
- 固定实现与 Release 候选为 `c85a7648413821287e6f19ed6ef47bf6539fd408`。批次 6 达 **3/3，后台合并验证通过**，覆盖 Canvas 2D MVP、Sprite 图集／切片与像素相机、进阶 Canvas 三项，以及 HUD、窄窗和 Project 切片补充。

| 验收项 | 固定候选实测 |
| --- | --- |
| 三模式绘制、命中及状态 | AMD Radeon RX 6800 XT／Vulkan、`Rgba8UnormSrgb`。1280×720 与 1024×768 的 Editor Game／Player 首帧 RGBA 逐像素一致。14 组实色取样及点击均匹配规格，Player 检查每次点击只改变对应标记。Editor 另覆盖 World 排序／深度决胜、旋转和多级 Clip、文字绘制顺序、透视近远裁面。 |
| 相机、宿主与事务 | Editor 完成 M1–M12 后台验证。保存重开核对 v5 的 19 条记录，133 字节侧车完全一致。覆盖改绑、删除／撤销、Play／Pause／Stop、模拟 DPI=2、非零 Resize 保留捕获，以及零尺寸、暂停、Esc、失焦和断相机取消。缺失相机副本在两端同点为黄色并命中 Center，Player 仅记录一次 `CameraMissing`。Player Resize 脚本输出一次 Camera 点击和一次 `ZeroViewport` 取消。 |
| 旧功能回归 | 旧 Overlay 与像素相机的 11 张 Player RGBA 与 `c74d427` 逐像素一致。Editor 原 Canvas、两尺寸双布局窄窗及五个 Project 切片拖放目标通过。图集复验 18 条命令达到预期，含两条预期错误退出，7 张图与 Phase 2A 基准逐像素一致。 |
| 构建、检查与测试 | Editor／Player／CLI Release 及受影响 crate 严格 Clippy 通过。七个 crate 定向串行测试 **68 通过、0 失败、1 忽略**，包括 Gizmo 平移的轴／平面和不可逆父级用例。并发首轮的旧 DX12／FXC PBR `X3511` 见 `integration-tests.log`，串行复验通过。架构检查 19 个 crate、0 错、11 条行数软提示。 |

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/canvas-render-modes'
$bin = "$proof/bin-c85a764"
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli
cargo clippy --locked --offline -p me-scene -p me-render -p me-gpu -p me-ui -p me-ui-bridge -p me-editor -p me-player -p me-cli --all-targets -- -D warnings
cargo test --locked --offline --no-fail-fast -p me-scene -p me-ui -p me-ui-bridge -p me-editor -p me-player -p me-render -p me-gpu --lib --bins --tests -- --test-threads=1
python "$proof/verify-integration.py" --bin $bin --candidate c85a764 --reference "$proof/run-20261130-053330-504936/integration.json"
python "$proof/../../task_126ce689/verify-atlas.py" --bin $bin --candidate c85a764
```

`$proof/run-20261130-064431-316240/integration.json` 记录 33 次后台命令、双端二进制与画面 SHA-256、采样及侧车摘要。同目录含抓图、事件脚本、Editor 保存副本和日志。`$proof/final-{build,clippy,tests}.log` 保存编译和测试输出。图集日志与图像对照位于 `tmp/docs-artifacts/task_126ce689/atlas-20261130-064603-555965/integration.json`。

沿用 NATIVE-01～04 队列验证实际焦点、跨屏 DPI、窗口／Dock 拖动、物理键鼠及 IME。DX12／FXC 旧 PBR 路径保留在相应后端验证队列。

##### 进阶 Canvas 走查整改（`task_8f695fda`）

按 UE 提交 `7347712` 实现，固定 Release 候选为 `3a77ebe83c27ce112c7e8918abe2bc483d8ac512`。涉及 `crates/me-editor/src/{rect_tool,viewport_tabs,inspector_2d,canvas_binding_ui}.rs` 与 `headless_canvas/{modes,modes_observations}.rs`。此项计入进阶 Canvas 补充，已结算的批次 6 保持 3/3。

| 验收项 | 固定候选实测 |
| --- | --- |
| M13／OBS-01 | 5 个根标签全部位于 Scene 内缩 4 px 的安全区且两两无交集。覆盖三根共投影起点、选中 `OuterClip` 时的所属根高亮、所选失效根和撤销。 |
| M14／OBS-02 | 1024×720、880×640 各测 Default／2 by 3，再叠加 Pixel Perfect，共 8 组。诊断入口点击定位 `CameraCanvas` 并展开警告，Gizmos 点击有效且右边距均为 8 px。另测 Game 逻辑宽 639／640／719／720，确认双状态在 640 至小于 720 px 使用紧凑档。 |
| M15／OBS-03 | 202 px Inspector 内验证 World 根普通裁剪、根或子节点零尺寸、关闭裁剪、恢复正尺寸、滚动与撤销。提示文案完整且位于组件正文内。 |
| OBS-04 | 通过点击正式 `Scene2DBtn` 进入 Scene 3D，核对正交到透视变化及 3D 网格启用。抓图采样区域有 3,600 个饱和青色像素。2D 旋转拖动与撤销通过。 |

AMD Radeon RX 6800 XT／Vulkan 的 Editor M1–M15 全通过。Player 在 1280×720、1024×768 的首帧 RGBA 均与 `c85a764` 逐像素一致。两端 Release 构建、差异检查及架构门禁通过。验证产物位于 `tmp/docs-artifacts/task_8f695fda/`，`manifest-3a77ebe.json` 记录固定提交、EXE SHA-256、命令与退出码，`editor-3a77ebe/` 存放截图。从仓库根目录复现，并使用同一候选的源和夹具。

```powershell
$proof = (Resolve-Path 'tmp/docs-artifacts/task_8f695fda').Path
cargo build --locked --offline --release -p me-editor -p me-player
& "$proof/bin-3a77ebe/me-editor.exe" --nographics --verify-canvas-render-modes "$proof/editor-3a77ebe" *> "$proof/editor-3a77ebe.log"
if ($LASTEXITCODE -ne 0) { throw "Editor Canvas verification failed ($LASTEXITCODE)" }
python "$proof/verify-player.py" 3a77ebe
```

Windows 原生 Dock 拖动、物理键鼠、跨屏 DPI 与焦点继续沿用批次 6 的 NATIVE 队列。

### v2 批次 7 · 原生 Hub 工程管理与启动（`task_d874b949`）

- 实现候选 `9e0cef104c1bb05abfe23456b66d5e16c357cc69`，Windows x64 构建 ID `hub-d874b949-win64-r1`。变更位于 `crates/me-hub/`、`crates/me-project/`、`crates/me-cli/src/`、`crates/me-editor/src/`、`crates/me-player/src/` 及 `crates/me-asset/src/sprite_index.rs`。切片索引与 Editor 资产树接入旧工程平铺挂载。引擎清单由同构建的 `me-hub engine describe` 生成。
- 四个 Release 程序构建成功，五个相关 crate 的严格 Clippy 退出 0。55 次外部命令的退出码和内容均符合预期，7 组断言通过，Hub 原生 UiTree 输出 20 张离屏截图。素材侧车提交门禁和架构检查通过，Hub 依赖图无 ECS。

| 验收范围 | 固定候选实测 |
| --- | --- |
| 工程管理 | 中文含空格的 2D／3D 模板、四组 Sprite 及场景侧车、两份 2D 工程独立 GUID、并发创建仅一项成功。扫描、目录／清单／大小写／Junction 去重，路径迁移后保留原登记，清单、场景和侧车摘要一致。 |
| 实际启动 | 两种模板分别由 Editor 和 Player 返回匹配的 `Ready`。Player 两组 1280×720 抓图保留 Canvas HUD 和按钮层序变化，基础 3D 提交 2 个 draw。中文场景覆盖和旧 v2 平铺默认场景加载通过。 |
| 失败与恢复 | 缺场景、根外路径、目标格式及版本预检在创建启动尝试前阻断。两端的损坏 RON 返回结构化 `SceneLoadFailed`。替身覆盖身份不符、同版本多构建、早退及 100 ms 超时。失败保持最近访问时间，修复后重试返回 `Ready`。 |
| 离屏界面 | UiTree 实际命中覆盖空态及坏状态备份、两个模板、引擎角色徽章、导入与重定位、启动失败重试及「创建并打开」半成功恢复。核对 1120×720、840×600、680×560、640×480 与模拟 150% DPI。 |

```powershell
$env:MENGINE_BUILD_ID = 'hub-d874b949-win64-r1'
cargo build --locked --offline --release -p me-hub -p me-cli -p me-editor -p me-player
cargo clippy --locked --offline -p me-hub -p me-project -p me-cli -p me-editor -p me-player --all-targets -- -D warnings
python tmp/docs-artifacts/testing-batches/native-hub/verify.py
```

四个程序的 SHA-256、逐命令退出码、启动回执、日志和截图存于 `tmp/docs-artifacts/testing-batches/native-hub/run-977a34a5ce29/`，摘要为 `summary.json`，构建和 Clippy 日志存于上一级。批次 7 累计 **1/3**。Windows 原生文件选择器、物理键鼠、跨屏 DPI／IME 及窗口模式就绪留待独立桌面会话复验。工程发现、安装核验和启动服务由本次后台验证覆盖。

### v2 批次 7 · 2D 物理与场景持久化（`task_36cdc9e9`）

基于 `0290e70` 集成到固定候选 `0ae2d55856b4908d9b06e9a25f285ef1f2e12937`。变更涉及 `crates/{me-app,me-physics,me-scene,me-editor,me-player}/`、`Cargo.lock` 和 `assets/physics-2d-mvp/scenes/Main.mscene.ron` 及其侧车。引擎以 60 Hz 固定步进运行 Rapier2D，提供同步查询、32 层双向过滤、实体级事件及清理。Tilemap 分块按坐标和修订号更新碰撞句柄。场景写出 `MSCENE06`，保留 v2～v5 冻结解码和 RON 往返。Inspector、重力与线框遵循 [Physics 2D UE](designs/physics-2d-ue.md)。冻结的 Frame Debugger 视口保持其捕获内容，场景切换同时复位物理表单和调试器。

| 验证 | 固定候选实测 |
| --- | --- |
| Rust | `cargo test --locked --offline -p me-app -p me-physics -p me-scene -p me-editor -p me-player`，57 通过、0 失败、1 个既有手动用例忽略。涵盖 3D 物理回归、Tilemap 跨块接触和单块句柄更新，以及 v2～v5 旧归档和 v6 往返。 |
| Editor | `me-editor --nographics --verify-physics-2d <输出目录>` 退出 0，12 张离屏截图。0 步为 5 刚体、6 碰撞体，射线过滤通过。36 步木箱 Y=1.222、触发一次 Enter。90 步木箱 Y=-2.500、运动学滑块 X=3.500、受推滑块 X=4.500。停用、重启用、删除依次触发 Exit、Enter、Exit。另覆盖保存重开、侧车字节、旧 JSON 重力复位、Play／Pause／Step／Stop、撤销和 200 px Inspector。 |
| Player | `me-player --frames {0,36,90} --headless-capture <PNG>` 等 11 次 RX 6800 XT／Vulkan 抓图，21 项断言通过。重力和固定步数符合预期，三组旧 Canvas 画面与批次 6 逐像素一致。用 Editor 产出的工程再次抓图，3 帧 RGB 与固定夹具一致。Player 读取 Editor 输出的 `MSCENE06`，与 `--frames` 合用的 Hub 就绪回执通过。交叉检查共 12 项通过。 |

双端 Release 构建与架构门禁通过。物理相关的 App、Physics、Scene 和 Player 严格 Clippy 通过。含 Editor 的严格 Clippy 在共享基线 `me-gpu/src/viewport_blit.rs` 的两处 `too_many_arguments` 退出 101。固定二进制和场景 SHA-256、复现命令、离屏截图及日志位于 `tmp/docs-artifacts/task_36cdc9e9/integration-final/`。提交已配对场景及侧车，验证产物保存在本地。

本任务计为批次 7 的一项，累计 **2/3**。后台验收已通过。真实窗口帧推进、窗外鼠标捕获、系统 IME 与混合 DPI 仍在桌面验证队列。

### v2 批次 7 · 合并验收结论（`task_36acf132`／`task_93d935cc`）

固定候选 `b781698cf6a07121b14c004e64c9776ff72fa735`。Windows x64 Release 构建 `batch7-b781698-win64-qa1` 退出 0。后台合并验收 **27 通过／0 失败**，定向 Rust 测试 **55 通过／0 失败／0 忽略**（Anim 15、Physics 14、Player 1、Scene 25）。批次 7 的三项功能（**3/3**）后台验收已结算。此次台账登记的功能计数为 0。

| 范围 | 固定候选实测 |
| --- | --- |
| 原生 Hub · `9e0cef1^..9e0cef1` | 中文含空格的 2D／3D 工程分别后台启动 Editor 和 Player，四份 `Ready` 的工程、场景、角色与构建 ID 均匹配。两次 Player 启动均产出 1280×720 抓图。 |
| 2D 物理 · `0290e70..0ae2d55`，经 `14e44d1` 合入 | 双端验证 0／36／90 固定步，木箱 Y 为 `3.000 → 1.222 → −2.500`。Editor 保存重开及侧车字节保持通过。Hub Player 回读冻结 `MSCENE06` 及新写 `MSCENE07` 均返回 `Ready`，v6 RON 与二进制 F36 的 320×180 RGBA 最大通道差为 0。 |
| Sprite／Canvas 动画 · `6741828..5e69046`，`b781698` 补台账 | Loop、Once、Animator、MissingTarget 共 12 对 320×180 固定帧的 RGBA 最大通道差为 0。六项 Stop 恢复、再次 Play 的 F0、移动后命中及 `MSCENE07` 缺失目标 `Missing(9999)` 和切片 `#7` 回读通过。 |

QA 从 `git archive b781698` 导出源码，使用隔离的 `CARGO_TARGET_DIR` 与临时目录。工具链为 Rust／Cargo 1.100.1，离屏设备为 RX 6800 XT／Vulkan。构建和验收实际使用以下命令，完整参数、工作目录及退出码见逐项结果。

```powershell
$env:MENGINE_BUILD_ID = 'batch7-b781698-win64-qa1'
cargo build --locked --offline --release --message-format=short -j 8 -p me-hub -p me-cli -p me-editor -p me-player
cargo test --locked --offline --release -q -j 6 -p me-scene -p me-physics -p me-anim -p me-player
me-hub --state-dir <state> engine describe
me-hub --state-dir <state> engine add <install>
me-hub --state-dir <state> project new <project> --template <2d-or-3d> --name <name> --engine <install>
me-hub --state-dir <state> project open <project> --target <editor-or-player> --headless
me-hub --state-dir <state> project open <project> --target player --scene <relative-bin> --headless
me-cli --engine-info
me-editor --engine-info
me-player --engine-info
me-editor --nographics --verify-physics-2d <out>
me-editor --nographics --verify-animation-2d-editor <out>
me-player --project <project> --scene <scene> --width <w> --height <h> --frames <N> --headless-capture <png>
```

| Release 程序 | SHA-256 |
| --- | --- |
| `me-hub.exe` | `19f244e54a6f4557959f33fa81882a5c0cc4335e185cd1f06cf05b03369f416b` |
| `me-cli.exe` | `0f6b0198e57f23a89be00b6423a733306937e784887150b09d0aef608d45f343` |
| `me-editor.exe` | `3bd78dbc77ee4870f0700c50c4d44c3dcb355bfdd81e0ec0d54a5b452a743a94` |
| `me-player.exe` | `2daa707dc22f816da80f2a4c0867966fc56737da40187f1a84fa1a234015a15c` |

首轮 v6 冻结夹具因缺少 `assets/Legacy.png` 返回 `CaptureFailed`（Hub 退出 5）。补齐隔离工程的 Sprite 和侧车后，原归档字节保持且复验返回 `Ready`。Windows 扩展路径、颜色阈值和 F36 受推动木箱参考值造成的首轮脚本判定失败，在同一构建上只复核了受影响项。首次和复核记录均保留。

`5e69046..b781698` 仅修改台账，复用动画专项的图集缺页／旧代际回退、缺切片拒绝启动、旧 Canvas 输入脚本结论。早期 Hub 工程登记、去重、重定位和故障矩阵及早期物理专项可按各自候选追溯。历史原始日志在台账所记路径不可用，复用依据为正式台账和提交差异。共享宿主的启动、固定步和场景归档风险由本候选补测。

原生桌面继续待测，包括 Windows 系统文件选择器、IME、跨屏混合 DPI、物理键鼠及窗外捕获、窗口模式 `Ready`、窗口实时固定步和动画时钟。QA 环境只确认到共享控制台。

证据目录为 `tmp/docs-artifacts/task_36acf132-batch7-b781698/`。`build.log`、`targeted-tests.log` 和 `provenance.log` 记录构建、测试和提交树。`results-first-pass.json`、`results-retry-pass.json` 分别保留首轮和复核，`verify.py`、`retry.py`、`finalize.py` 可复现。 [QA 回执](../tmp/docs-artifacts/task_36acf132-batch7-b781698/receipt.md) · [逐项结果](../tmp/docs-artifacts/task_36acf132-batch7-b781698/results.json)

### B001 合并验证进度（2026-10-23）

实现提交为 `4bf357b`、`9183cbf`、`a750f1b`；批次期间的解析性能修正、TCP测试夹具修正与验收脚本为同批补充，不增加任务数。原始证据位于 `tmp/docs-artifacts/testing-batches/B001/`；早期脚本库日志位于上一级 `B001-script-v8-tests.log`。原生编辑器报告为 `tmp/docs-artifacts/editor-performance-risk/b001-editor.json`，地形对照为 `tmp/docs-artifacts/frost-original-terrain/b001-booty-terrain.json`。

- B001-01：两图4,463条放置的完整生成／资源／变换校验通过；原生父子关系、动画、暂停／Stop／重开、控制台和纯发射器像素贡献通过。原版 flags／life／动画调度实际对照尚未执行，继续待测；地表层边界与原版粒子求解器一致性也未确认，不将独立预览交付写成主游戏完成。
- B001-02：V8整库初次43通过、4忽略；QuickJS初次42通过、1个TCP夹具失败、4忽略。接收socket改为显式阻塞后，失败项在两种VM下各1通过。最终批次解析5个行为用例加1个基准在两种VM下各6通过，完整保留初次失败记录。CLI、共享API、SDK及真实Play通过；Booty Bay单条／批量5组截图逐字节一致。V8微基准接近持平，QuickJS大批次约快9%，没有原生整帧加速结论。
- B001-03：frame_compiler 10通过、4手动基准忽略；共享祖先基准单独1通过，4,096候选在1／16／64层与原函数结果逐项相同。深层共享链耗时下降，浅层增加约0.02ms；同批Frostbound真实编辑、undo／redo、持久恢复、资产监听、Play／Pause／Step／Stop及热更新检查通过。

SDK与原生EXE只为本批统一构建一次，版本摘要见 `sdk-binaries.json`；EXE SHA-256 为 `cd7954d86ce37b651cc8c09b7a44d5364951523d600a4479911d925f7ad27820`。所有测试编辑器正常退出，部分WebView缓存锁保留；主样例源文件保持不变。已通过项目不重复执行，接下来仅补 B001-01 剩余原版对照，失败时再重测修复影响范围。本批尚未全部结算。


### B001-01 任意地图文件入口

变更：runtime 内容导入任务／脚本 API／Editor Play 与 Player 接口，`game/{client,map-session}.js`、MapSelection prefab／Main 场景与脚本、项目导入器配置，`runtime-import-frost-map.py`、`prepare-frost-map-import.py`、包安装器运行时模式及两项定向 QA。游戏文件选择框选择任意路径的 `.w3m/.w3x`，后台转换、取消、失败提示、摘要缓存与同次 Play 切换；此为同一地图接入任务补充，B001 保持 3/3。

快速检查：Rust 内容导入 3 通过（成功／失败／Drop 子进程清理、取消后迟到结果、路径约束），脚本桥接 1 通过；生成脚本任意地图菜单测试通过。Echo Isles 原文件 SHA256 为 `081cf08ec48ace39670cc786a896ee1ede6c5bab0bab3f9fe3232160d1b5bf9a`，未加入 catalog，冷转换与缓存摘要检查通过。夹具首轮的 UI 刷新间隔／PowerShell 扩展路径错误保留在日志；修正后只复测本项。

本任务一次 Editor 构建：`arbitrary-map-build.log`，EXE SHA256 `604ac3e46f7eb559cf310568da80a311c2fac69429bedf9c84c78176e3670fcf`；原生报告 `arbitrary-map-1792745402307.json` 全部通过、0 error，7,221 个场景实体。验证文件框启动／取消；实际选择路径由 QA 注入同一 API，未自动点击文件框内部。冷转换期间菜单响应、无 Play 重启的场景切换、返回和缓存复用、Stop 恢复均通过。源码 Main SHA256 `d0b682f32a7bbd990b4bcd419b6f201d134b78de6bd92161b1912dff1b25e7a5`。所有原始输出在 `tmp/docs-artifacts/testing-batches/B001/`。

复验命令：`cargo test -p mengine-runtime --lib content_import::tests -- --test-threads=1`、`cargo test -p mengine-script --lib scripts_request_content_import_and_receive_result -- --test-threads=1`；先用 `runtime-import-frost-map.py --project samples/frostbound-realms --source <map> --result <tmp/result.json>` 转换 catalog 外地图，再运行 `node scripts/test-frost-map-import.mjs <tmp/result.json>`；设置 `MENGINE_EDITOR_EXECUTABLE` 后运行 `node scripts/qa-frost-map-import.mjs <map.w3x>`。

待测：文件框内人工选中文件并确认、跨盘作业发布／取消残留清理、新机器转换器准备及独立 Player 分发。完整地图格式／JASS／对局兼容性仍属 B001-01 未完成项；本次不重复其他玩法、全库回归或性能基准，不据此宣称完整 War3 地图兼容。

补充缓存完整性检查：`python scripts/test-frost-map-cache.py` 4 通过，覆盖有效缓存、原图被修改、资产被修改／缺失和跨包路径拒绝；最终 Echo Isles 缓存摘要复验通过。证据 `B001/map-cache-tests.log` 与 `B001/arbitrary-echo/final-cache-result.json`。


### B001-01 跨地图资源共享

变更：`warcraft_resource_cache.py`，地形／装饰／单位构建器的可选缓存参数，`frost-shared-map-assets.mjs`、地图安装器、运行时导入器 v2 与三个窄测试。公共 MPQ 成员和纯转换结果持久缓存；最终依赖按内容摘要发布到 `Assets/WarcraftShared/v1/`，地图覆盖资源保持档案优先级，损坏缓存禁止来源降级。整图缓存身份包含游戏档案、reader、工具和实际生成输入；成功作业只清理本次独占创建的中间目录。属于 B001-01 接入补充，计数仍为 3/3。

已执行：`python scripts/test-warcraft-resource-cache.py` 6 通过，`python scripts/test-frost-map-cache.py` 5 通过；`node scripts/test-frost-shared-map-assets.mjs` 的递归依赖、跨图共用、同名不同内容、GLB片段／二进制、循环／缺失引用和不可变发布通过。独立只读审核发现并修复缺失blob误降级、遗漏缓存失效输入和复用既有stage后误清理问题，修复后复核通过。实际生成脚本的菜单切换测试通过。

两图定向导入：最终 Amazonia／Echo Isles 在 `shared-maps/amazonia-final` 与 `shared-maps/echo-final`；共享 298 个文件、56,854,680 字节，清理成功作业的中间文件；统计 `shared-maps/sharing-summary.json`。首轮 Amazonia 失败由本机旧 sentinel 转换器缺少粒子模型字段引起，保留 `shared-amazonia.log`，运行准备脚本后恢复；相关 `.NET` 构建只用于更新实际转换工具，没有重建 Editor 或扩大到全库测试。

原生 `arbitrary-map-1792746961699.json` 通过，0 error、7,221实体；复用 EXE SHA256 `604ac3e46f7eb559cf310568da80a311c2fac69429bedf9c84c78176e3670fcf`。验证共享资源的实际渲染、转换期间菜单响应、同次Play切图／返回、整图缓存和Stop恢复。重新生成地图包时 225 次公共成员读取全命中，120 次纹理解码、79 次节点解析、183 次网格标注、183 次动画变化分析、19 次特效转换均命中缓存，0 新成员解包／0 新派生构建。所有日志、报告、截图仍存 `tmp/docs-artifacts/testing-batches/B001/`。

待批次：共享包独立 Player 分发、跨盘发布、旧预装／v1缓存迁移与历史空间回收；旧包本次保持兼容，未删除。未新增完整War3对局、JASS、全部地图格式或性能帧率结论，不重复已通过的B001-02／03及无关玩法测试。

### B001-01 地图加载进度条

变更：`content_import.rs` 的工作线程进度转发和项目脚本类型；运行时地图导入器／装饰物／单位构建器的步骤与数量快照；`game/{client,map-session}.js`、MapSelection prefab、Main 场景／生成脚本及构建源。转换条按实际步骤和数量推进；缓存校验、取消和失败状态可见。场景切换前先提交加载界面，等待 `onSceneLoaded`；同步场景加载期间不估算百分比。本项为地图入口补充，B001 仍为 3/3。

本次快速检查：`cargo test -p mengine-runtime --lib content_import::tests -- --test-threads=1` 4 通过，包含真实子进程进度转发、取消与迟到结果、异常快照；`python scripts/test-frost-map-cache.py` 7 通过，包含数量回调、原子快照和节流；Python 语法检查通过。`node scripts/test-frost-map-import.mjs tmp/docs-artifacts/testing-batches/B001/shared-maps/echo-final/result.json` 与 `node scripts/test-frost-map-session.mjs` 通过，覆盖真实生成脚本／UI实体、进度不随时间虚增、进入提示先于场景请求、失败重试、取消收起、预装与动态地图入口。Rust日志为 `tmp/docs-artifacts/testing-batches/B001/map-progress/runtime-tests.log`。

待批次验证：在同一次集成 Editor／Player 构建上运行 `qa-frost-map-import.mjs <map.w3x>`，观察冷转换各阶段及数量、热缓存校验、取消／失败恢复、预装地图直接进入和不同窗口尺寸的进度条布局。验收须确认界面在同步场景加载前已实际呈现，并记录首次资源绘制期间的停顿；脚本夹具不能替代该原生验收。本次不执行全量地图转换、Editor发布构建、无关玩法或已通过批次项目回归。

2026-10-23 原生补验：一次集成 Editor 构建，EXE SHA256 `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`。`arbitrary-map-1792757158153.json` 通过：原版 Echo Isles 冷转换／缓存导入、转换期间菜单响应、进入前实际截图、7,221实体和0 error。冷流程收取62条进度事件，含2,491装饰、97单位和496资源校验；此处数量包含起点记录。截图发现进入时按钮、说明和选中地图信息更新未与加载条同步，已让状态文字每次轻量更新、目录替换只强制一次菜单刷新。最终 `arbitrary-map-1792757510780.json` 仅复测缓存进入，地图标题、按钮、说明、加载条与场景请求一致，返回收起，0 error；没有重复冷转换或重建。中间视觉检查记录 `arbitrary-map-1792757417165.json` 保留。

QA增加 `--cache-project <前次隔离项目>`，校验源地图和共享文件摘要后复用已完成地图包；进度采样、截图、两份JSON、构建和日志均在 `tmp/docs-artifacts/testing-batches/B001/`，构建日志在 `map-progress/native-build.log`。两个复验进程正常退出，WebView锁缓存保留。不同窗口尺寸、独立Player以及同步场景阶段的持续响应仍待测，B001未结算。

### B001-01 原版界面资源与布局

同一原版内容接入任务的界面补充，B001保持3/3。涉及 `import-frost-{warcraft-ui,menu-background}.py`、`restore-frost-warcraft-ui.mjs`、`sync-frost-ui.mjs`、UI prefab、Main场景／脚本与 `game/{client,hud}.js`。保留原FDF、字体、纹理、背景和两侧装饰来源摘要；主菜单／单人／选项分类／暂停／选图布局按原定义，布局与点击统一960×720等比坐标。完整逐屏待办见 `docs/designs/frostbound-realms/warcraft-ui-fidelity.md`。

快速检查：BLP解码及边框7项通过；新UI脚本检查两个窗口比例下的点击、禁用入口、音量和暂停选项返回通过；既有地图场景切换和任意地图进度检查通过。加载条断言使用当前prefab宽度，保留进度随实际工作推进的断言。独立只读审核核对既有实体ID无变化、prefab／scene一致、引用无悬空，并发现和修正F10返回重置对局、Pause换肤覆盖、透明点击区与快捷键遗漏。

原生展示复用 EXE SHA256 `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`，没有构建引擎。`native-1792758842790.json` 六张截图／导航检查通过、0 error；主菜单、单人、选图、声音、竖屏主菜单、暂停均有实际画面。初次QA参数错误在 `native-1792758749372.json` 保留。截图发现背景透明处透出对局地形，加独立黑底后仅主菜单复验，`native-1792759005361.json` 通过。后续两侧装饰视觉复验单独记录，不重复整库或玩法回归。

待批次：原客户端／REA对照两侧层投影、背景摄像机FOV解释、粒子／billboard／光照、各页装饰和全部控件细节；图像与游戏性设置、档案／战役／录像、联网页和各族暂停皮肤继续待实现。不得将本轮菜单导航检查写成所有界面1:1验收或完整War3兼容。

两侧装饰接入后仅复验主菜单，`native-1792759323736.json` 通过、0 error；截图确认链条、面板与源按钮位置对齐，模型专用4:3正交视口没有拉伸。来源动画／材质状态及依赖检查通过，原生进程正常退出。完整主菜单与原客户端的逐像素对照仍待执行。

### B001-01 原版选项控件与设置

界面接入补充，计数仍3/3。变更：选项FDF提取器、控件纹理导入器、源布局JSON、Options prefab及生成场景／脚本，`frost-warcraft-options.mjs`、`restore-frost-warcraft-options.mjs` 与 `game/warcraft-options.js`。三页88节点；原滑条、复选框、输入框和下拉底座；音量／静音、滚屏、生命条、高级提示及确定／取消事务。来源记录保留50个原始成员与168个文件hash；4个布局输入摘要、88项锚点约束通过。既有4045个实体ID均保留，场景现4252实体。

快速检查：提取器6项、BLP／控件导入9项通过。`node scripts/test-frost-warcraft-ui.mjs` 两个长宽比下的点击与滑条拖拽、越界钳制、捕获释放、静音恢复、取消回滚／确定持久化、非法存档值、保存失败恢复、实际键盘滚屏和暂停返回通过。仅检查相关JS语法与差异，未构建引擎或运行全库／玩法／地图回归。

原生针对性检查复用现有EXE（SHA256 `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`），命令 `node scripts/qa-frost-warcraft-ui.mjs --options-only`。报告 `tmp/docs-artifacts/war3-ui/native-1792760716663.json` 三页及960×900声音页共4张截图，0 error；最终 `native-1792760888302.json` 复验原输入框切片参数和禁用文本，4张截图、0 error，进程正常退出。截图确认原字体的破折号字形不适合作为空值占位，禁用值明确显示不可用。

待批次：原客户端文字度量／焦点导航对照，真实音频听感、生命条与高级提示的实机交互，导入地图独立运行脚本的设置绑定；未支持的图像、设备／音频、录像及队形设置保持禁用。摄像机与原客户端构图对照、动画、光照、粒子与billboard继续来源核对。不得将菜单控件验收等同于所有界面1:1完成。

选项页同阶段的菜单相机修正：`import-frost-menu-background.py` 使用固定Warsmash提交的菜单FOV×0.6约定；catalog、MenuBackdrop prefab、场景／脚本同步。定向静态检查确认35.97808429078253度一致。`qa-frost-warcraft-ui.mjs --main-only` 复用同EXE，`tmp/docs-artifacts/war3-ui/native-1792761287966.json` 单张主菜单复验通过、0 error，海面覆盖底缘，进程正常退出。未重跑选项交互、全量地图或引擎构建；原Game.dll公式与完整动态视觉仍待对照。

### B001-01 大图绘制绑定原生补验

第二十六阶段的定向GPU验证继续有效。本轮扩展 `qa-frost-original-map-composition.mjs`，可按 `MENGINE_MAP_PROFILE_FRAMES` 记录最多60次固定Game采样及像素摘要，并记录Scene截图／独立profiler数据；默认仍保留原来的短流程。来源场景、脚本和实际EXE摘要进入报告。

复用现有EXE `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`，没有重建。`MENGINE_MAP_PROFILE_FRAMES=12 node scripts/qa-frost-original-map-composition.mjs tmp/docs-artifacts/warcraft-map-tests/amazonia-complete-visuals/project` 通过：7403实体，Scene/Game、三层动画、12次固定Game像素一致、Stop完整恢复、确定性重启，0 error。报告 `B001/original-map-composition-1792762023404.json`，统计 `B001/draw-bindings-native-summary.json`；首次Scene参数错误记录保留于 `original-map-composition-1792761964519.json`。两次测试进程均正常退出，锁定WebView缓存保留。

该EXE在第二十六阶段提交之后构建；已通过的同EXE菜单／选项报告复用为嵌入视图证据。完整性能口径见 `docs/performance-risk-todo.md`：固定截图样本不代表实时FPS，也未新增原生前后提速结论。仍待独立Player分发、原客户端完整视觉和JASS／对局兼容性，B001保持3/3未结算，不重新运行已通过的02／03。


### B001-01 原版局域网浏览页

变更：LAN FDF保留／布局提取／prefab恢复脚本、NetworkDialog prefab、Main场景／脚本和client浏览流程。25个源节点（含4个按钮文字定义），51个源成员、171个文件摘要；4252个既有场景ID保留，当前4308实体。原输入框与镜像按钮底座、房间刷新／选择／翻页、玩家名持久化与握手、满员禁入、断线／地址／取消恢复；多人存档装载禁用。为同一界面接入补充，B001仍3/3未结算。

快速检查：`extract-frost-warcraft-options.py --self-test` 6通过；`test-frost-warcraft-lan.mjs` 通过，覆盖两个比例、21个独立源框几何、全部布局输入摘要、玩家名输入保护、选择／翻页／满员禁入、刷新、创建返回、迟到事件取消和断线。源资源171项摘要与既有实体ID检查通过，相关JS语法／差异检查通过。生成选项页只更新提取器摘要，88节点内容保持一致。

原生定向验证：复用EXE SHA256 `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`，未构建引擎或执行全库／玩法回归。`qa-frost-warcraft-ui.mjs --lan-only` 最终报告 `tmp/docs-artifacts/war3-ui/native-1792763499711.json`，3张截图、0 error，真实TCP浏览和加入通过。QA隔离副本仅覆盖随机TCP端口，记录源／实际脚本摘要；960×900截图设置真实游戏渲染分辨率，检查了页首和底部按钮完整可见。测试进程正常退出，WebView锁定缓存保留。

最初原生截图暴露文字裁剪及颜色标记显示问题；修复后定向复看。`native-1792763270883.json`、`native-1792763397275.json` 保留为过程证据；后者仅改变输入尺寸的竖屏截图不作为分辨率验收依据。日志为 `lan-client-test.log`、`lan-import.log`、`lan-native-resolution.log`，均位于同一临时目录。

待批次：原客户端逐像素与原动态列表／滚动条／缩略图／高级选项对照，中文IME实机输入、Tab焦点、多人创建／等待房间源布局、原LAN发现协议。原旧 `qa-frost-menu-network.mjs` 及 `qa-frostbound.mjs` 菜单分支仍使用旧按钮路径和坐标，应更新后再纳入两端完整对局验收；本轮独立LAN入口已覆盖当前菜单真实浏览／加入，不据此宣称原版所有界面或Warcraft网络兼容。


### B001-01 来源校验设备路径优化

变更：`mengine-assets/src/gltf_pose/{file_metadata,shared}.rs`。共享来源加载时仅在DOS／标准卷设备路径的卷内组件完全一致时记录规范化NT路径；顺序查询混合名称、挂载目录前缀差异及未知设备保留DOS回退。匹配绝对DOS组件的后续轮询由同一新文件handle验证设备路径和metadata；别名／UNC及不支持设备路径时继续原DOS校验。无跨帧结果缓存、不改变轮询间隔与新姿态即时检查。属于大图性能补充，B001仍3/3未结算。

快速检查：shared收尾复验9通过、0失败、1项手动基准忽略，包含混合名称拒绝；Runtime来源校验3通过、旧手动基准1忽略。新增用例覆盖canonical目录被替换成junction、文件名大小写改名、硬链接别名和设备信息缺失回退。263文件同进程交替基准由13.26196ms降至9.34456ms（29.54%），只代表来源校验CPU／文件系统开销；细节见性能todo第二十七阶段。没有Editor构建、全库测试、全量地图转换或重复原生UI验收。

待批次：下次相关SDK／Editor构建后，在同一集成版本验证原地图Scene／Game／RawImage、主文件与依赖热更新、目录重新指向、Play暂停／Stop恢复，记录同输入原生来源校验和整帧指标；当前EXE仍是此前版本，不能用其截图证明本项已集成。UNC／网络盘、实际卷挂载变化及非Windows回退路径仍待对应环境验证。证据均在 `tmp/docs-artifacts/editor-performance-risk/metadata-*`，不提交原始产物。


### B001-01 原版创建游戏页

变更：LocalMultiplayerCreate源FDF／两张BLP及PNG、创建页布局提取／恢复脚本、NetworkDialog prefab、Main场景／脚本和client选图流程。21个源节点、54个公共UI源成员、178个文件摘要；保留4308个既有实体ID，当前4340实体。选择地图后按创建才发出请求，取消返回浏览，断线回到选图；固定速度与高级选项禁用。界面补充，B001保持3/3未结算。

快速检查：`test-frost-warcraft-create.mjs` 与LAN入口集成检查通过；来源摘要、布局、两个长宽比、点击／键盘、创建载荷、断线／返回和禁用控件均覆盖；相关JS语法、差异与资源摘要通过。原生只执行 `qa-frost-warcraft-ui.mjs --create-only`，复用EXE SHA256 `03e55ada83c9a26a2c194bc84ec529c01d82260ea86d7c3bfa3fa5357318ff7c`，没有引擎构建、全库或全地图回归。

最终 `tmp/docs-artifacts/war3-ui/native-1792765684295.json`：实际TCP创建moba房间、1280×720与960×900两张截图、0 error，正常退出；WebView锁定缓存保留。首次QA误读room.mode字段的报告1792765608846保留，已改为检查服务端实际room.map.mode后复验。原生源脚本SHA256为13f7744feaf7d6b3c449b6c1ca4f2e786021166660072af6591a6a78eff9ecd7，隔离副本仅修改随机TCP端口。

待批次：原目录／地图列表行与缩略图、源地图动态详情、等待大厅玩家槽、原速度／高级选项运行语义和原客户端逐像素／焦点对照；旧双客户端QA需从直接点击地图创建改为选择后点击createStart，再纳入完整对局验证。当前EXE不含第二十七阶段来源校验优化，本次UI检查不能作为该性能项集成证据。


### B001-01 网格对象输出分配

变更：`frame_compiler.rs`先收集本次提取的合格借用输入，再一次分配大型RenderObject数组；材质和对象仍各自拥有输出，不增加跨帧缓存。`frame_mesh_cache_tests.rs`增加手动分段诊断与旧实现对照。属于B001-01性能补充，批次保持3/3未结算。

快速检查：frame_compiler相关10通过、0失败、6手动忽略；最终同进程交替基准2747对象，3.353525→2.515425ms，24.99%，完整输出一致。最终容量4096→2747；该输出数组节省不等于进程总内存。详见performance-risk-todo第二十八阶段，证据 `tmp/docs-artifacts/editor-performance-risk/mesh-output-*`。

待批次：与来源设备路径优化共同构建一次原生Editor，再验证原地图Scene／Game、嵌入视图、动画／暂停／Stop恢复、主文件／依赖热更新并采样实际帧成本；不能用既有EXE宣称本项已集成。


### B001-01 来源校验与输出分配原生合并验证

0b9c6f4与30eb1a2共用一次原生构建，EXE `544fb7fc2ee301653197ab39153814e0d83f168d8f5432c96a23e402ecf243fa`。`MENGINE_MAP_PROFILE_FRAMES=12 node scripts/qa-frost-original-map-composition.mjs tmp/docs-artifacts/warcraft-map-tests/amazonia-complete-visuals/project` 与 `node scripts/qa-frost-warcraft-ui.mjs --main-only` 通过，原地图Scene／Game、动画／暂停／Stop恢复／确定性重启、主菜单嵌入视图均覆盖。两份报告0 error、正常退出；输入与旧固定画面像素摘要一致。

原生报告 `B001/original-map-composition-1792767053644.json`、`war3-ui/native-1792767119833.json`。固定Game后10帧总耗时中位27.7694ms、来源校验8.30915ms、对象／材质3.80875ms；历史同输入样本仅供对照，非严格交替EXE基准或实时FPS。原始日志与汇总入口见性能todo。本次关闭这两项的常规原生集成待测；真实编辑器主文件／外部依赖热更新、目录重定向与跨平台边界仍待专门场景验证，底层定向测试保持已有通过结果。B001仍3/3未结算，不重复02／03或完整玩法回归。


### B001-01 等待大厅来源准备

UI导入器增加GameChatroom、TeamSetup、AdvancedOptionsDisplay与MiscUI原件，58源成员／182文件摘要全部核对。REA lobby脚本四组注册／工厂／构造／初始化探针通过，确认聊天字体存在MiscUI运行时覆盖。仅源证据与维护入口补充，不计新功能，不重跑已有UI截图，也不宣称大厅已还原。待接入原大厅布局／玩家槽／聊天／配置覆盖，并核对原运行时行排列和队伍语义；验证入口与边界见warcraft-ui-fidelity文档。


### B001-01 编辑器顺序、地图镜头、聚焦与快照性能

变更：Inspector单选/多选组件按类型稳定排序，UI分组内也使用同一规则；Hierarchy标准双击与空格聚焦，App先立即定位再异步细化模型包围盒，运行快照刷新不取消仍有效的聚焦，用户换场景/模式/选择或移动镜头时取消旧细化；Play搜索使用运行世界。普通Edit刷新复用已有快照，预览期间保留原始编辑值独立副本。地图转换器与Amazonia接入原MiscData斜视镜头和控制，来源原件/摘要随地图保留。属于同批编辑器/原图补充，B001保持3/3未结算。

快速检查：Inspector顺序、App异步聚焦与sceneNavigation共11项通过；新增authoredPresentation 1项与nativePlayOwnership中hierarchy定向1项通过；相机脚本、map-session功能/资产摘要检查通过，4个相关Python文件编译通过。没有全库回归或全地图重导。性能复制环节数据与边界见performance-risk-todo第二十九阶段。

原生前端与Release构建通过（既有world_from_snapshot未使用告警），EXE SHA256 `4ca390526edd5f48329efd990b9667850ddb170a70ac66385c947fc67b5131d3`。`qa-frost-map-session.mjs --editor-feedback` 的报告 `B001/map-session-1792770198151.json` 已验证运行地图搜索、真实双击/空格聚焦两个不同根节点、三层动画、暂停像素稳定、镜头移动及重新加载；后段再次进入地图时QA观察实体尚未更新，故该整份报告标记失败。统一等待地图状态就绪后，复用同EXE仅补测 `--return-only`，`B001/map-session-1792770298806.json` 通过返回/重入/键盘返回/既有skirmish/Stop还原，0 error。两个原生进程均正常退出；WebView锁缓存保留。运行截图已目视核对斜视构图。构建与原生日志位于 `tmp/docs-artifacts/war3-ui/editor-issues-*`。待后续批次：编辑器持续操作延迟/完整性能基准、原客户端FOV与构图对照、边缘滚屏和完整对局控制；不得把当前定向检查等同完整Warcraft运行兼容。


### B001-01 层级展开与场景刷新分离

变更：App新增独立层级呈现刷新，Hierarchy工具栏/右键/箭头/键盘展开与折叠不再走完整场景刷新；普通选择不重建树，Ping和选中后代显式刷新祖先展开；Play展开全部使用当前运行世界ID。代码路径为App.tsx、panels/Hierarchy.tsx、store.ts，测试为hierarchyRefresh.test.mjs及nativePlayOwnership.test.mjs。属于B001-01性能补充，不另增批次计数。

快速检查：`node --test packages/editor/tests/hierarchyRefresh.test.mjs packages/editor/tests/sceneSelectionRefresh.test.mjs` 5通过；`node --test --test-name-pattern='expand all follows' packages/editor/tests/nativePlayOwnership.test.mjs` 1通过。hierarchyRefresh补充Ping/左右键后仅重测该项通过。`node node_modules/typescript/bin/tsc -b` 在packages/editor通过，独立只读审核通过。实际Amazonia输入的局部快照/树构建对照均值14.649→0.742ms；口径及证据见performance-risk-todo第三十阶段。无全库测试、原生构建或重复地图QA。

待合并验证：原生Hierarchy展开/折叠/搜索、Ping定位并滚动到隐藏后代、双击/空格聚焦、地图切换后Play展开全部、独立Hierarchy窗口、自动恢复定时与内容编辑/撤销。下次相关前端/原生合并构建运行这些路径；当前已生成EXE仍为dd883f6版本，不能作为本项集成通过证据。


### B001-01 原版普通游戏相机投影

变更：warcraft_camera.py按原Game.dll的角度归一化和普通游戏逻辑区域16/9生成垂直角；保留原FOV=70，Camera3D约34.3183度。Amazonia场景/脚本、任意地图地形转换和来源收据同步，更新器可替换已有末尾控制器且重复执行字节稳定。源逻辑比例不随窗口像素尺寸变化。新增REA六组探针和原矩阵CPU探针；本项是既有地图镜头补充，B001计数不增加。

快速检查：REA字段/矩阵/调用/逻辑坐标/锚点/root六组通过，Game.dll摘要一致且未修改；原矩阵30个隔离CPU用例通过。test-frost-original-camera.mjs与test-frost-map-session.mjs通过，覆盖角度、控制、缩放窗口不改变源逻辑投影、切图/返回和资产摘要。增量更新连续执行文件摘要不变；相关Python编译、JS语法和diff检查通过。没有全库回归、全地图转换或原生重建。

复用EXE SHA256 `4ca390526edd5f48329efd990b9667850ddb170a70ac66385c947fc67b5131d3`执行`qa-frost-map-session.mjs --camera-only`，报告`tmp/docs-artifacts/testing-batches/B001/map-session-1792772651285.json`通过。验证源投影、WASD移动、档位缩放、1280×720/960×900渲染和Stop恢复；0 error，正常退出，两张镜头截图已目视检查，锁定WebView缓存保留。原始来源/CPU/运行日志在`tmp/docs-artifacts/war3-ui/camera-source/`。

待批次：原HUD区域裁剪/宽屏显示与原客户端逐像素对照、电影/隐藏UI后续重定位，以及上一项层级独立刷新在新Editor构建中的集成验证。该EXE不包含9b39d0f层级优化，本次数据驱动镜头检查不能代替该项验收；Amazonia持续性能与编辑器操作延迟仍按性能todo待测。


### B001-01 层级搜索与刷新原生合并验证

变更：hierarchySearch.ts一次解析查询并合并命中/祖先结果，Hierarchy复用同一匹配结果；测试补充共享祖先、命中标记、原地元数据更新、缺失父节点/循环与空查询边界。qa-frost-map-session.mjs增加--hierarchy-only，只验证相关层级操作。属于B001-01编辑器性能补充，不增加任务计数。

快速检查：hierarchySearch和hierarchyRefresh共5项通过；实际Amazonia四组查询的新旧完整结果一致，局部合计均值28.6767→11.6985ms，口径见performance-risk-todo第三十一阶段。TypeScript/Vite构建通过，diff/JS语法检查通过，没有全库回归或地图重导。

与9b39d0f层级独立刷新共用一次原生构建，cargo release耗时1分08秒，仅既有world_from_snapshot未使用警告。EXE SHA256 `9cb87294569f0e5e8d71666f38583eb0df5e59185874fa9583a9ccacfb52a93a`。`qa-frost-map-session.mjs --hierarchy-only`报告`tmp/docs-artifacts/testing-batches/B001/map-session-1792773300710.json`通过，0 error，进程正常退出。覆盖真实按钮展开/折叠、selection.reveal后代定位、左右键、运行地图搜索、双击/空格聚焦不同根节点、重载地图后再次操作与Stop恢复；折叠操作前后实体内容一致。WebView锁缓存保留，构建/运行日志位于`tmp/docs-artifacts/editor-performance-risk/hierarchy-search/`。

此EXE已包含第三十、三十一阶段；关闭两项常规主窗口层级集成待测。脱离Hierarchy窗口同步、独立Ping事件滚动、自动恢复计时/内容撤销，以及持续操作延迟/实际FPS仍待对应场景，不能把局部搜索提速当成整图卡顿已解决。

### B001-01 编辑选择跨窗口薄消息

变更：App.tsx的Edit选择发送节点ID和同步版本，接收端复用已有实体快照；完整场景与选择分别统一排序，内容排队、场景替换和Play/Pause保留同步边界。新增workspaceSelectionSync.test.mjs，更新sceneSelectionRefresh.test.mjs。属于现有编辑器性能修复补充，不新增批次计数。

快速检查：`node --test packages/editor/tests/workspaceSelectionSync.test.mjs packages/editor/tests/sceneSelectionRefresh.test.mjs` 10通过、0失败；`node node_modules/typescript/bin/tsc -b`在packages/editor通过，diff检查通过。三窗口并发发送、相反递送顺序、延迟重复消息均覆盖。Amazonia局部路径测量与口径见performance-risk-todo第三十二阶段，原始产物在`tmp/docs-artifacts/editor-performance-risk/selection-sync/`。没有完整前端/原生构建或全量QA，现有EXE不包含本项。

待合并验证：新Editor中实际脱离Hierarchy/Inspector窗口并连续点击/多选/清空，三个窗口同时操作；内容编辑/撤销、同名场景重载、Play/Stop和重新打开面板；测量真实输入延迟及IPC。Agent selection.set单独执行不能代替UI薄消息路径验证。状态为实现及快速检查完成，原生集成待测。

### B001-01 连续呈现基线与特效文件检查

变更：`sampled_effects.rs`复用平台文件stamp接口，保留逐次收集的检查频率及mtime/长度失效；强化共享特效同mtime长度变更和删除恢复测试，增加手动37文件对照。`qa-frost-map-session.mjs`新增`--continuous-profile`，10秒内不轮询Agent。属于既有性能修复补充，不增加批次计数。

快速检查：最终SampledEffect定向6通过、0失败、1手动忽略，手动CPU基准单独通过（37文件0.82789→0.15752ms）；JS语法和diff检查通过。复用原EXE执行一次连续采样，报告`B001/map-session-1792774425728.json`通过、0 error、正常退出。完成呈现约50.15次/秒仅是850×478旧EXE保留240帧的基线；详细采样范围与日志入口见performance-risk-todo第三十三阶段。

待合并验证：与e46f049共同构建原生Editor，验证Amazonia特效动画／暂停／Stop恢复、特效文件修改/损坏/删除恢复及相同视口的连续呈现；已有跨窗口选择验收项一并执行。未执行全库测试、地图重导或原生重建，旧EXE不含两项优化。


### B001-01 脱离窗口操作与选择／特效原生合并验证

变更：AgentBridge的window.ui_*只观察目标窗口已处理的状态，避免主窗重复发布旧世界；新增agentWindowUiOwnership.test.mjs和qa-editor-selection-sync.mjs。map-session QA增加--effect-reload，在连续采样后通过游戏输入移至原火焰区域，验证真实文件修改与恢复。属于既有编辑器性能补充，不增加批次计数。

快速检查：窗口操作归属与playback输入成本共2项通过；JS语法及diff检查通过。与e46f049、44cde9a合并构建前端和原生Editor，最终EXE `40f8e9048c975dcc6273b99e0dee3765aa51471f29af1aff71e2e230acad9710`；只因集成发现的Agent广播问题补做相关增量构建及失败路径重测，没有全库回归或地图重导。

`node scripts/qa-editor-selection-sync.mjs`报告`B001/selection-sync-1792775727537.json`通过：主窗到脱离Inspector、三窗口顺序选择/多选/清空与键盘导航、内容/脏状态保持、脱离编辑及发起窗口Undo、同名重载、Play/Step/Stop恢复与面板重开。QA在隔离副本中使用空启动脚本测试编辑状态恢复，不作为完整游戏脚本兼容验收。

`node scripts/qa-frost-map-session.mjs --continuous-profile --effect-reload`报告`B001/map-session-1792776070367.json`通过：原脚本连续运行10秒、37份原特效文件修改后可见像素及图元变化、恢复后暂停像素精确还原且场景实体不变。两个报告均0 error、进程正常退出，锁定WebView缓存保留。连续呈现保留240帧，48.475次/秒，完整采样口径见performance-risk-todo第三十四阶段；本次没有证明整体FPS提升。

以上关闭三十二、三十三阶段已列出的常规脱离窗口选择/编辑/发起窗口Undo、同名重载/Play/Stop/重开面板、原生特效修改/恢复及连续采样待测。三窗口同时并发、真实输入延迟与IPC成本、独立Ping滚动、自动恢复计时、原生特效损坏/删除恢复、跨平台仍保留待测；不是跨窗口全局Undo或全地图不卡顿保证。B001整体保持未结算，其余既有功能待测不因本项通过关闭。


### B001-01 层级结果表预留容量

变更：`crates/mengine-core/src/transform_hierarchy.rs`完整构建按活动请求收集ID，子集构建按迭代器容量下界预留HashMap；新增`transform_hierarchy_capacity_tests.rs`。保留解析顺序和每帧重建，减少数千条变换结果逐级扩容搬运。归属既有编辑器性能补充，不另增功能计数。

快速检查：`cargo test -p mengine-core --release --lib transform_hierarchy -- --test-threads=1` 7通过、0失败、1手动基准忽略；单独执行`benchmark_hierarchy_capacity -- --ignored --nocapture --test-threads=1`通过。真实Amazonia和主菜单旧/新输出逐项一致，构建CPU中位分别1.11017→0.97115ms、0.18387→0.15269ms。采样口径与本地证据见performance-risk-todo第三十五阶段；diff检查通过。

待合并验证：下次相关原生构建后验证Scene/Game加载、父级/活动状态编辑及Undo、Play/Stop、Amazonia连续呈现；目标是结果一致与实际帧耗时，不能以局部CPU基准宣布整体不卡顿。未执行全库测试、原生重建、全地图遍历或重复已通过的多窗口/特效QA。现有c90e966 EXE不包含本项。


### B001-01 网格提取借用层级结果

变更：TransformHierarchy增加只读get_ref，frame_compiler的中间网格输入借用当前层级聚合；最终对象仍拥有独立矩阵/材质。新增手动benchmark_mesh_transform_borrows，与原值复制提取逐项对照。属于既有编辑器性能补充，不新增批次计数。

快速检查：层级定向7通过、1手动忽略；mesh_cache_tests 6通过、7手动忽略，均0失败；新手动基准单独通过。Amazonia2,747对象的有效临时输入字节351,616→65,928，完整输出相等。CPU样本有场景差异，不作为稳定提速结论。证据与口径见performance-risk-todo第三十六阶段；diff检查通过。

待合并验证：与2e8c4be共同构建后核对Scene/Game、父级/活动状态编辑、Undo、Play/Stop、原地图连续呈现。未执行全库回归、原生重建、重复多窗口/特效QA；现有Editor EXE不包含这两项。既有材质热更新定向测试通过不替代新EXE的运行验收。


### B001-01 对象材质覆盖就地更新

变更：materials.rs增加内部就地覆盖入口，既有按值API调用同一实现；frame_compiler直接更新其私有材质。新增benchmark_material_override_moves比较等价值传递／就地提取，保留完整输出核对。属于既有编辑器性能补充，不另增功能计数。

快速检查：属性覆盖边界1通过，mesh_cache_tests 6通过、8手动忽略，均0失败；新手动基准单独通过。Amazonia2,747对象中位1.62840→1.58706ms，主菜单219对象0.22755→0.20856ms；CPU局部口径见performance-risk-todo第三十七阶段。diff检查通过。

与2e8c4be和3fd5b17共用一次Rust Release构建通过，EXE `4e429e11e48deacb53be7bb8509fd40de71bd21708dec72e757820c576a74faa`。`qa-frost-map-session.mjs --continuous-profile --effect-reload`报告`B001/map-session-1792777658238.json`通过Amazonia加载、原动画连续呈现、暂停特效修改/恢复、场景不变及Stop快照还原，0 error、正常退出。锁定WebView缓存保留，原生Game画面已核对；脚本增加Stop后显式快照断言。

关闭这三项常规Game加载/连续呈现/暂停恢复/Stop待测。父级/活动状态编辑、Undo及Scene视图仍保留；未重跑不相关窗口同步或全库回归。连续采样仅保留末尾240帧，46.979次完成呈现/秒，未证明整体流畅度提高；完整口径与日志见performance-risk-todo第三十七阶段。


### B001-01 Game 完成校验与原生时序查询

变更：editorProfiler、AgentBridge/querySchemas、MCP server 增加按需轻量原生时序；map-session QA 增加 --transport-profile。Viewport 的有效 Game 帧完成回调复用一次新鲜快照，并记录请求前准备/完成回调两个分段；新增 agentProfilerTimings 与 viewportGameCompletion 定向测试，校正 nativePlayOwnership 完整快照的既有会话时钟断言。属于现有性能修复补充，不新增批次计数。

诊断查询版本已完成一次前端/原生构建和 `--continuous-profile --transport-profile`，报告 `B001/map-session-1792778305733.json` 通过、0 error、正常退出，Stop 快照恢复通过。EXE `e869302c07b4edf5cd96d5cd22bd450a7a15f058ead7c230f32cfd6293f2e214`，47.132 次完成呈现/秒；时序、范围和本地日志见 performance-risk-todo 第三十八阶段。该 EXE 不含随后新增的 Game 快照复用与前端分段字段。

最终快速检查：agentProfilerTimings、viewportGameCompletion、nativePlayOwnership、nativeViewportFrame 共 29 通过、0 失败；TypeScript、JS 语法及 diff 检查通过。未重复原生构建、地图全量导入或全库回归。

待合并验证：下一次相关原生构建运行 `node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile`，验证 frontendPrepareMs/frontendCompleteMs 字段及相同视口的实际耗时；增加请求进行中 Game/Scene 切换、调整分辨率、重载地图、Stop 后过期帧拒绝。既有父级/活动状态编辑与 Undo 的 Scene 原生待测项继续保留。状态：实现及快速检查完成，最终 Game 优化的原生验证待批次执行。


### B001-01 Scene 完成校验与视口合并验证

变更：Viewport 的 Scene 和相机预览完成回调只读一次当前运行时快照；新增 viewportSceneCompletion 定向检查。map-session QA 增加 --viewport-transitions 和 --viewport-transitions-only，支持合并采样后验证及只重跑切换阶段。属于编辑器性能补充，不新增功能计数。

快速检查：Scene/预览共 22 组输入加 Game 回调，共 2 个测试通过、0 失败；前端 TypeScript/Vite 构建及 JS/diff 检查通过。与 507c149 一次原生构建，EXE `1f0c9f8f44581de0cd3a1654cde768c216ad7e84e0f620f514200d8408dea4d6`。连续时序报告 `B001/map-session-1792779146027.json` 的时序断言通过（240帧、50.313 次完成呈现/秒，前端准备 1.8363ms、完成 2.0304ms），随后 QA 模式错误导致整份报告失败，详细口径见 performance-risk-todo 第三十九阶段。

修正 QA 后只执行 `node scripts/qa-frost-map-session.mjs --viewport-transitions-only`，报告 `B001/map-session-1792779242868.json` 通过、0 error、正常退出；实际 Scene/Game/选中相机预览、环绕相机、Game 分辨率切换、实体不变与 Stop 恢复通过。已核对 Scene 截图。没有重复性能采样、原生构建或全库回归。

待测：强制请求在途的面板/地图切换与 Stop 竞态，编辑模式隐藏节点、父级/活动状态编辑与 Undo，真实交互延迟与持续帧率。保留这些风险，不以回调测试或独立单次 50.313 次/秒宣布整体性能达标。


### B001-01 运行时归属读取与内容校验分离

变更：App 提供实时会话读取；Viewport 的 Game/Scene 返回帧、截图返回、UI命中与异常归属改用轻量归属读取。新请求的数据校验、相机预览的数据校验不变。新增 viewportOwnership 集成测试，更新 Game/Scene 回调测试。属于现有性能优化补充，不新增功能计数。

快速检查：16个相关定向测试通过；最终回退调整及实际 App 接线补充分别重测相关3项/1项通过，TypeScript与diff检查通过。真实7,409实体局部对照覆盖私有世界和公共数组暴露两种状态；暴露状态旧归属检查2.801755ms，新路径低于0.001ms，正确性断言通过。完整口径及本地证据见 performance-risk-todo 第四十阶段，不能当作原生提速或FPS验收。

待合并验证：下次相关原生构建后执行 `node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile --viewport-transitions`，核对 frontendCompleteMs；追加请求在途 Stop/重启/切换地图、截图返回与 UI 命中拒绝旧会话、脱离窗口新会话、直接实体编辑和相机预览。当前 EXE 不包含本项，本轮没有原生构建/QA或全库回归。


### B001-01 等待原生请求的 Game 重复唤醒

变更：Viewport 在满足请求/调度均无法推进且原生 Game 画面完全未变时，提前跳过世界内容校验；共用画面失效状态生成逻辑。新增 viewportPendingPaint 生产路径检查，并将 nativeViewportRequests 的旧请求键断言同步到当前参数签名。属于现有性能优化补充，不新增功能计数。

快速检查：相关20项最终通过，其中失败项定向重测8项通过；TypeScript/diff通过。验证等待路径不读世界，到期/新帧恢复读取，浏览器动画与交互不被抑制。原始日志与边界见 performance-risk-todo 第四十一阶段。本轮没有原生构建、地图QA或独立微基准，不能报告实际FPS收益。

待合并验证：与8421aa4共同构建后执行连续时序和视口切换QA；覆盖队列饱和/重试恢复、隐藏窗口的请求/捕获结束唤醒、实际输入/resize/环境热更新、直接引用编辑及新帧显示。现有全世界读取与归属拆分待测项继续保留。

### B001-01 归属与等待路径合并验证结果

8421aa4与73b74de已完成一次前端/原生构建，EXE `4ee10a4afa086e07ec1865048c612334439b2ad2c064b47c7de2902f8c9d6d54`。`node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile --viewport-transitions --effect-reload` 报告 `B001/map-session-1792780821762.json` 通过，0 error，正常退出；未重复全库测试或全量地图导入。

连续呈现、Scene/Game与相机预览、环绕、960×900/1280×720截图、37个特效原件热更新及像素精确恢复、实体不变、Stop还原通过。850×478、7,410实体、末尾240帧为53.0997次完成呈现/秒，完成回调均值0.5867ms；独立采样不证明稳定60 FPS或受控提速。口径、日志与缓存保留原因见performance-risk-todo第四十二阶段。

上两项的正常集成待测已完成；强制在途竞态、脱离窗口、饱和/重试/隐藏恢复、Edit状态变更及Undo、直接引用编辑和实际输入延迟继续待测，不将整个B001标记完成。

### B001-03 等待大厅动态布局依据

`probe-frost-rea-lobby.mjs` 增加TeamSetup工厂/构造/初始化、变更处理、PlayerSlot创建、分组布局和标题高度探针；共12组通过，原DLL哈希及未修改、输出完整性、MiscUI字体与PlayerSlot高度断言通过。字符串读取使用Rizin的显式UTF-8命令；前两次探针失败分别为自动编码判断和不支持的psz命令，最终日志 `tmp/docs-artifacts/war3-ui/lobby-source/team-probe-verified.log` 正常退出。仅静态依据与维护工具补充，不增加功能计数，不重复原生构建。完整队伍策略、槽位交互和大厅实际布局仍待实现/验证，见warcraft-ui-fidelity文档。

### B001-01 模拟增量共享序列化

变更：mengine-editor-host的PlaySnapshotStream/PlayWorldUpdate保留共享实体，新增advance_shared_update；Tauri step_editor_play调用共享入口。既有advance_update保留独占数据接口，JSON格式不变。属于现有编辑器性能补充，不新增功能计数。

快速检查：play_runtime最终25项通过/4项手动忽略，新增测试ID映射断言修正后仅重跑失败项；定向序列化基准1项通过，Tauri release接口编译检查通过。Amazonia前64/全7,409实体的局部序列化耗时与边界见performance-risk-todo第四十三阶段。未重建EXE、运行原生地图QA或全库回归。

待合并验证：下一相关原生构建执行 `node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile --viewport-transitions --effect-reload`，核对共享响应的实际连续模拟/呈现与模拟请求耗时；追加直接编辑触发reset、Stop/重启/换图/退出时共享响应归属。当前EXE尚未包含本项，原有强制竞态与交互延迟待测继续保留。

### B001-01 空增量实体索引复用

变更：playWorldSync的空patch复用冻结实体数组、原生基线按需复制；store的认证私有空增量保留可编辑数组。新增基线写时复制、连续空帧时钟/颜色、后续修改隔离、重复ID和异步曝光编辑检查。属于现有性能补充，不新增功能计数。

快速检查：playWorldSync/nativePlayOwnership共32项通过，Play增量与nativeViewportFrame相关17项检查通过，TypeScript与diff通过。实际7,409实体配合模拟空增量，100帧整表slice300→0，前端采样中位0.543986→0.209788ms；非原生FPS结论。范围与临时证据见performance-risk-todo第四十四阶段。

待合并验证：与c694440共同构建后核对连续模拟/动画/水面、帧版本与时钟、Inspector直接修改完整上传、Stop/重启/换图、跨窗口版本传播。当前EXE不含本项，本轮未重建Editor或重复地图QA；真实空增量分布和输入延迟尚未测量。

### B001-01 共享增量与空帧索引集成结果

c694440与8679fcb完成一次前端/原生构建，EXE `ff659f5a318a9c15e2ddc9b3abec8b26631da5c245a55a69180f861cf4a1e281`。QA新增真实Inspector运行中修改检查及独立重测入口。`B001/map-session-1792782700435.json` 连续时序、特效修改/精确恢复、Scene/Game/相机预览/环绕和分辨率切换通过，新增Inspector测试的步长输入不合法使整份报告失败；修正测试后只跑 `--runtime-edits-only`，`B001/map-session-1792782801041.json` 通过，0 error、正常退出。

真实Inspector高度0→3.2经30个模拟步仍保留，三层动画和地图时钟推进；恢复0经后续模拟保持，Stop还原作者场景。完整采样52.3915次呈现/秒、模拟请求9.6704ms，未证明整体稳定提速。详细范围、失败原因及日志见performance-risk-todo第四十五阶段。仅关闭阶段43/44上述正常集成待测；强制在途竞态、脱离窗口、隐藏/重试、Edit状态及Undo、真实输入延迟继续待测。


### B001-01 渲染对象共享材质

变更：mengine-rhi的RenderObject.material使用SharedRenderMaterial；mengine-runtime/frame_compiler按本次提取共享基础材质和纯颜色覆盖，写入时分离；同步runtime与editor-host构造/预览/预热调用及测试。Rust构造调用需要.into()，数据格式不变。属于现有编辑器性能补充，不新增功能计数。

快速检查：提取7项、RHI材质提交2项、纹理同步1项通过；手动局部基准1项通过。runtime/editor-host/rhi tests/examples和Tauri release编译通过。Amazonia提取中位1.731245→1.022065ms，输出值一致；不作为整帧、总内存或FPS结论。完整边界及本地日志见performance-risk-todo第四十六阶段。

待合并验证：下一相关原生构建后执行map-session的continuous-profile、transport-profile、viewport-transitions、effect-reload、runtime-edits；另覆盖材质预览与单对象编辑隔离、材质/纹理/着色器热更新、透明/自定义材质和阴影。重点核对共享载荷是否影响实际Game/Scene及相机视图，记录真实连续性能。当前EXE不包含本项，本轮未重复原生地图QA、全库测试或全量构建；原有强制竞态/脱离窗口/Edit状态及Undo/真实延迟待测继续保留。


### B001-01 模拟请求分段计时与材质共享集成

变更：host PlayWorldUpdate增加可选timing，Tauri补命令计时，playRuntime/store保存成功会话/版本的不可变样本，Viewport/Profiler传递并展示分段；playStepTiming测试覆盖嵌套范围、缺失/非法值、采样副本隔离、Stop/重启/过期返回。map-session新增--simulation-profile，校验去重版本及真实嵌套范围。属于既有编辑器性能补充，不增加功能计数。

快速检查：前端21项通过，Stop清空补充后计时/视口/归属5项通过（含2项重测），原生计时1项通过，TypeScript/Tauri编译通过。首次原生测试编译缺少既有内部Request的queued_at，修正后定向通过。完整口径见performance-risk-todo第四十七阶段。

与c12e856共用一次前端/原生构建，EXE aa67609c2f6c6b2b3cd975d0cbb54b797793cebfbf1d3b282f61a68c81c4686b。命令 `node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile --simulation-profile --viewport-transitions --effect-reload --runtime-edits` 的B001/map-session-1792784239971.json通过，0 error、正常退出。225个去重模拟样本完整，Scene/Game/相机预览、分辨率、Inspector编辑/动画推进、特效修改和精确恢复、Stop还原通过。正常材质共享地图路径已集成，未执行全库测试或全量地图导入。

最新呈现51.6562次/秒，独立运行不证明整体提速；模拟请求去重平均11.0116ms，原生排队0.01135ms，invoke减命令5.41515ms（含编码/投递/解码/回调等待）。继续分解前端准备和该剩余范围。待测保留原生材质/纹理/着色器专项热更新、材质预览及特殊透明/自定义材质；强制在途竞态、脱离窗口、隐藏/重试、Edit状态/Undo和真实输入延迟不关闭。Profiler新增表格尚未单独目视验收，真实采样传递已由原生QA验证。


### B001-01 菜单只读可用性查询

变更：store.hasVisibleHierarchyRows只读检查根节点，MenuBar“全选”disabled使用该查询；避免关闭的菜单构造整棵可见树并暴露运行世界的可编辑记录。实际全选逻辑不变。新增menuReadOwnership真实React渲染与native driver/store测试。属于现有编辑器性能补充，不增加功能计数。

快速检查：相关6项最终通过，TypeScript/diff通过；两次初始失败分别修正getter逗号和测试API名，已只重测失败项。Amazonia 7,409实体模拟空增量局部对照，菜单可编辑行读取2,577→0，准备耗时中位1.052660→0.010140ms，HTML/实体内容相同。完整口径及临时证据见performance-risk-todo第四十八阶段。

待合并验证：下一相关前端/原生构建复用map-session --continuous-profile --transport-profile --simulation-profile --runtime-edits，确认prepareMs/acceptMs及输入表现；增加关闭/展开菜单、Ctrl+A、空/折叠层级、换图后的菜单状态。当前aa67609c EXE尚不含本项，本轮未重复原生构建、地图QA或整库测试。原有特殊材质和生命周期风险继续待测。


### B001-01 稳定结构的原生世界同步

变更：mengine-scene/snapshot_world在源ID顺序及父级稳定时，仅应用变化记录和元数据；保留完整结构更新入口处理增删/重排/父级及引用变化。新增snapshot_world_stability_tests保存6370937完整实现用于结果/局部性能对照。属于现有编辑器性能补充，不增加功能计数。

快速检查：既有5项、新增等价1项、Play运行时集成26项通过；手动基准1项通过，4项其他手动基准忽略。初次对照的本地槽位差异与基准的部分Transform字段假设已修正，仅定向重测。Amazonia时钟/64 Transform局部同步中位0.675540→0.144000ms、0.864505→0.358015ms；每份mirror多保留约116 KiB顺序表。详细口径和证据见performance-risk-todo第四十九阶段。

待合并验证：与6370937菜单修复共用下一次前端/原生构建及map-session连续simulation-profile、viewport-transitions、runtime-edits；核对worldSyncMs、prepareMs、真实动画/编辑/镜头、Stop/重启/换图，补重排和父级修改。当前EXE不含两项，本轮未重建原生Editor、运行地图QA或全库测试。原有特殊材质与交互/生命周期待测不关闭。


### B001-01 节点选择只读访问与三项性能集成

变更：store内部范围/全选/子节点/方向导航使用只读查询；新增hierarchyReadOwnership测试；map-session新增--hierarchy-interactions，覆盖菜单、Ctrl+A、范围选择、聚焦和换图。属于现有性能补充，不新增功能计数。

快速检查：29项通过，前端构建通过。新测试确认连续内部选择不暴露可编辑记录，显式公共引用修改仍上传。与6370937/c8902a0共用一次原生构建，运行continuous-profile、transport-profile、simulation-profile、viewport-transitions、runtime-edits、hierarchy-interactions。待记录结果；全库测试和全量地图导入不在本次范围，原有特殊材质与交互生命周期风险保留。


本批已完成一次前端/原生构建，EXE f00c7f2e53e6b59257b80270cb0d5ee5bcef7abea35f288cf544b7d0bf94757c。首次QA的连续模拟计时、Scene/Game/预览、Inspector编辑与动画、双击/空格聚焦通过；新增菜单测试空名称异常、后续范围测试锚点准备错误分别修正，仅重测hierarchy-only。保留失败报告1792785972914/1792786047637，不把整次失败报告记为通过。性能采样55.1382次呈现/秒、模拟准备0.02720ms/世界同步1.26488ms，口径及局限见performance-risk-todo第五十阶段。


最终定向报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792786117908.json` 通过：折叠Ctrl+A、展开菜单全选、Shift范围选择、展开/折叠/左右键、双击/空格聚焦、换图后重复操作和Stop作者场景恢复全部通过，编辑器正常退出。结合首次采样已通过的阶段，本批关闭三项优化的上述正常集成覆盖；其余专项待测保持开放。


### B001-01 密集层级按槽存储

变更：mengine-core/transform_hierarchy为完整密集世界使用带generation校验的槽数组；稀疏世界和子集查询保留哈希存储。独立旧解析器对照与边界测试随实现提交，既有容量基准保持仅比较哈希容量策略。属于现有性能补充，不新增功能计数。

快速检查：层级9项、渲染11项、物理5项、音频1项通过；新增密度边界单项重测通过；手动局部基准1项通过。Amazonia层级构建中位1.023467→0.636240ms，菜单稀疏场景基本持平；结果一致，不代表整帧收益。完整口径及日志见performance-risk-todo第五十一阶段。

待合并验证：下一相关前端/原生批次覆盖真实Game/Scene/相机预览、动画/失活复活、父级和Undo/Redo、换图/Stop，采集连续TransformHierarchy.build与呈现耗时。当前f00c7f2e EXE未包含本项，本轮未重复原生构建、完整地图QA、全库测试或全量导入。其他专项和生命周期待测不关闭。


### B001-01 密集层级原生集成

3af0a3d与大厅文本提交共用一次前端／原生Release构建，EXE SHA256 `3371f8fc2dfb46bf16bf871569bbc570e7feecd594d45ae4934339b261ae1054`。`node scripts/qa-frost-map-session.mjs --continuous-profile --transport-profile --simulation-profile --viewport-transitions --runtime-edits` 报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792788103376.json` 通过，0 error、正常退出。覆盖Scene/Game、相机预览／轨道、两种分辨率、Inspector高度0→3.2经30步保留及恢复、三层动画／时钟推进与Stop还原。

7,410实体、850×478的末尾240次呈现平均54.4452次/秒，间隔18.3671ms/P95 27.7ms，原生渲染12.4069ms／世界同步1.3059ms。与前次55.1382次/秒属于独立运行，不能据此宣称整帧提升或稳定60 FPS。单帧TransformHierarchy.build 1.4908ms不是平均值。父级编辑／Undo、失活复活、强制在途切换、脱离窗口、特殊材质和真实操作延迟继续待测。

### B001-03 等待大厅与真实文本提交

变更：GameChatroom布局提取／还原脚本、NetworkDialog prefab及生成场景／脚本，client/server房间聊天与房主直接开始；Editor PlayInput/store/Viewport/App及mengine-script增加帧内InputField提交，脚本声明与运行文档同步。属于既有界面还原补充，不增加新任务计数。

定向检查：创建／LAN／大厅脚本通过；TCP聊天隔离、Unicode界限、身份、历史、重连、选英雄后无需重新准备及权限通过；提交队列1项、原生脚本提交1项通过；前端／原生Release构建通过。既有test-frostbound的准备门槛断言同步为房主直接开始，仅语法检查，完整规则套件未重跑。TCP补充测试曾误消费旧room事件，断言加入所选heroClass后定向通过；产品逻辑未因此调整。

`node scripts/qa-frost-warcraft-ui.mjs --lobby-only` 最终报告 `tmp/docs-artifacts/war3-ui/native-1792788057530.json` 通过，0 error、正常退出。真实DOM文本代理、Enter→原生脚本→TCP回显、两人大厅开始通过；4张截图覆盖草稿与消息、1280×720及960×900，已目视检查。此前失败报告7194319、7666811、7734988、7788538、7872551、7952363（文件名前缀native-179278）保留在war3-ui目录，原因与边界见warcraft-ui-fidelity。最终测试使用实时Play保持心跳，未延长产品超时。锁定WebView缓存保留，原始报告／截图不提交。

待测／待实现：中文IME实机、emoji字形回退、独立Player文本输入、旧原生QA大厅入口迁移、完整规则套件；原版12槽／队伍／观察者、种族颜色让步菜单、滚动条／斜杠命令、动态地图详情与逐像素对照。其余界面和编辑器性能待测保持开放。


### B001-01 普通材质复用与颜色覆盖去重

变更：mengine-runtime的materials/frame_compiler及两组对应测试。普通源材质按不可变来源身份复用渲染载荷；同色覆盖直接复用、其他颜色在帧内按载荷身份去重。保留文件轮询、自定义shader与实例解析、旧帧隔离和可编辑resolve API。属于既有性能任务补充，不新增计数。

快速检查：材质19项、网格提取8项通过，固定9d3e983旧实现的局部对照基准1项通过。Amazonia提取1.008140→0.788635ms，菜单0.176265→0.153020ms，输出相等；不等同整帧提升。过程与本地产物见performance-risk-todo第五十二阶段。首次新增shader测试断言修正末尾换行，错误过滤名未计作测试通过。

待合并验证：下一相关原生构建执行Game/Scene／相机预览、连续性能、材质及纹理／shader热更新、普通材质与自定义材质互换、属性覆盖编辑及旧帧隔离；覆盖资源删除恢复和项目切换，测量缓存保留内存。当前EXE3371f8fc仍为上一原生批次，未重跑前端构建、完整地图QA或全库测试。既有父级／Undo、竞态、脱离窗口与真实输入延迟待测保持开放。

原生集成检查 `cargo check -p mengine-editor-tauri --release --features custom-protocol` 通过，耗时13.34秒，仅既有world_from_snapshot未使用告警；日志 `tmp/docs-artifacts/editor-performance-risk/prepared-material-integration-check.log`。该检查不生成本次可验收的Editor EXE。


### B001-01 网格同步提前去重

变更：mengine-runtime/meshes.rs及mesh_sync_dedup_tests.rs。主视图和嵌套视图按完整GPU键在解析前去重，减少重复姿势解析、路径分配与缓存使用帧更新。每个相机专属billboard键仍独立同步，轮询／失败重试／淘汰不变。属于现有性能任务补充，不新增功能计数。

快速检查：18项网格测试通过，固定0a7f7d2旧实现的局部对照基准1项通过。实际Amazonia作者网格列表的非轮询热缓存遍历中位0.460216→0.133081ms，菜单0.039481→0.037798ms；缓存状态一致。此数据不包含billboard准备、源加载、GPU上传和IPC，不能推算实际FPS。完整口径及本地产物见performance-risk-todo第五十三阶段。

待合并验证：与第五十二阶段普通材质复用共用下一相关原生构建，覆盖连续Amazonia性能、Game／Scene／多相机预览、姿势及billboard、资源热更新／删除恢复、缓存淘汰和地图切换／Stop。当前EXE3371f8fc不含这两阶段代码；未重复前端构建、全库测试或完整地图QA。既有材质专项、父级／Undo、竞态、脱离窗口与真实操作延迟待测保持开放。


### B001-01 同视图普通姿势键复用判定

变更：mengine-runtime/meshes.rs及mesh_billboard_prepare_tests.rs。每个视图借用不需要billboard的键并复用判定，真正需要相机朝向的对象仍逐个计算变换；写回延后到同次调用末尾，保留各视图源检查与文件轮询。属于现有性能任务补充，不新增计数。

快速检查：19项网格测试及1项固定旧实现对照基准通过。Amazonia局部暖源准备0.351219→0.144535ms，菜单0.023742→0.036900ms；后者增加约0.013ms，结果与取舍见performance-risk-todo第五十四阶段。

本次合并验收范围：第五十二阶段普通材质及颜色覆盖、第五十三阶段网格去重、本阶段billboard准备，共用一次原生Release构建，检查连续Amazonia、Game／Scene／预览与动画、编辑恢复及资源热更新。结果下附；未列出的专项保持待测。


### B001-01 三项渲染优化的原生集成

普通材质／颜色覆盖、同步入口去重和同视图普通姿势键判定共用一次Release构建（1分14秒），EXE `c49946ba87fdad37899dfeb3feb7607f7f72944c16a1c79cce7aebc022d896aa`。报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792790439071.json` 通过，0 error、正常退出；真实Game／Scene／多相机预览、轨道和分辨率、Inspector修改与恢复、三层动画／模拟时钟、Stop恢复均通过，运行截图已检查。

连续Amazonia 7,410实体／850×478，末尾240次呈现54.1908次/秒，平均18.4533ms／P95 27.3ms，原生渲染11.4695ms，世界同步1.2987ms。240个模拟版本计时完整。与此前54.4452次/秒为独立运行，不作整体FPS提升结论；完整口径与本地产物见performance-risk-todo第五十四阶段。


同一EXE执行 `node scripts/qa-editor-performance-risk.mjs`，最终报告 `tmp/docs-artifacts/editor-performance-risk/render-cache-resources-final.json` 通过，0 error、正常退出。覆盖改名／Undo／Redo、持久恢复点、原生资产监听新增／修改／删除、Play暂停／恢复／逐步／Stop、稳定世界与像素；Ground.mmat、ClassicGround.mshader、UI图标、队伍颜色纹理、TownHall动画glTF均热更新可见并精确恢复原像素，原项目文件摘要不变。截图已目视检查。上述普通材质／shader／纹理／模型热更新正常路径关闭待测；父级变更与Undo、失活复活、强制竞态、独立窗口、资源删除恢复、完整项目切换、缓存总内存及真实操作延迟仍未完成。

首次资源报告 `render-cache-native.json` 在启动连接阶段失败，未执行业务检查；QA脚本改为按error.name识别BridgeConnectionError，并保留前台冲突直接失败。脚本语法检查通过，再使用同一EXE重跑上述资源专项成功；失败报告和日志render-cache-resources-qa.log保留。首次／重测原生进程均正常退出，仍被WebView锁定的临时缓存保留。原始截图／JSON／日志均在tmp/docs-artifacts下，未纳入提交。


### B001-01 原生视口按实际提交节拍续帧

变更：nativeViewportRequests、Viewport及Game／Scene调度测试。接受ticket后才推进lastRequestAt，重复／满容量请求不延后截止时间；Game到期完成立即续帧，重复请求等待完成或新版本通知，保留重试间隔、所有权、并发上限与截图排空。

快速检查：56项请求／Game／Scene调度测试通过，前端及原生Release构建通过（1分07秒）。已有测试环境与当前视口归属接口同步，首次失败和修复后的日志保留；测试初始可变容量设置改为构造时配置，未修改产品容量。此处实时计时风险需要定向原生验收，范围限定为连续Amazonia、Scene／Game／相机预览／分辨率与Stop；不重复上一批已通过的资源热更新等专项。


原生定向报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792791223023.json` 通过，0 error、正常退出。EXE SHA256 `46eecf10edec16a1fa35e82ee3ff675d18626f7383fd66a1f26d2e1d825d1887`；覆盖连续Amazonia、Scene／Game／相机预览／轨道、分辨率、Stop还原，截图已检查。7,410实体，末尾240次呈现55.0269次/秒，平均18.1729ms／P95 27.0ms；239个模拟版本计时完整。请求间隔18.1778ms、相对上一完成平均2.0226ms，仅与上一独立运行作观察对照，不宣称稳定FPS提升。完整口径和本地产物见performance-risk-todo第五十五阶段。

资源热更新和Inspector修改复用上批结果；本次没有新增这些路径的验收结论。真实操作延迟、强制竞态、独立窗口、父级Undo／激活等既有待测项保持开放。


### B001-01 原脚本 CreateAllUnits 初始化

变更：新增 game/warcraft-jass.js、warcraft-unit-initialization.js，map-session 工厂建立独立单位／触发器状态；地图安装器、既有包升级器、缓存身份及生成脚本保留来源与模块摘要。Amazonia 数据由原 CreateAllUnits 执行产生，96 单位／26 触发器登记；未驱动视觉实体，也未执行完整启动、掉落、战斗、AI 或对局。

快速检查：JASS 类型／求值／指令／深度／数组／文本边界、源 SHA 与幂等打包、旧脚本边界、菜单重载隔离及两图动态导入通过。Amazonia 初始化通过；Echo Isles 的 IssueImmediateOrder 明确 unsupported，空状态、场景仍可加载。原脚本的 Unit 编号按放置序号核对，ItemTable 编号按共享表核对。首次测试将放置序号误写为 creationNumber 导致断言失败，修正后独立二进制对照通过，失败日志保留。REA 探针仅验证 native 名称，不作为执行语义证明。

命令：node scripts/test-frost-jass.mjs；node scripts/test-frost-unit-initialization-package.mjs；node scripts/test-frost-map-session.mjs；node scripts/test-frost-map-import.mjs <Amazonia或EchoIsles的entry.json> --unit-initialization。日志位于 tmp/docs-artifacts/frost-original-maps/unit-init-{jass,package,session,dynamic-amazonia,dynamic-echo}.log。只验证本次初始化范围，无全库／全地图遍历或性能重跑；原生定向验收复用当前 Editor。

待测／未实现：完整启动与 common.j／Blizzard.j、单位状态与视觉实体关联、原客户端 native 语义对照、事件实际触发、战斗／移动／AI、跨地图存档及联网；独立 Player 分发继续待验收。现有 editor 性能专项的真实输入延迟、强制竞态、独立窗口、父级 Undo／激活待测项不受本项结论替代。本项属于原地图接入补充，不新增批次计数。

原生定向命令 `node scripts/qa-frost-map-session.mjs --unit-initialization-only` 通过，报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792792615135.json`：96 单位／26 触发器登记、连续帧、重载、返回清空、重新进入及 Stop 恢复通过，0 error，进程正常退出。复用 EXE SHA256 `46eecf10edec16a1fa35e82ee3ff675d18626f7383fd66a1f26d2e1d825d1887`，未重新构建；启动脚本摘要 `03a809825e618507fd470bddf1e747a9162990b819ce62507203889a1df5fe99`。WebView 锁缓存保留。此结果证明 MEngine 内执行本入口，不表示原 Warcraft 完整对局兼容或新增性能收益。

维护链补充：refresh-frost-map-camera.py 验证并保留 JASS 数据段，镜头控制器更新仍拒绝未知边界。包测试包含真实 Amazonia 脚本尾部分离与无损拼接、非法尾部拒绝；实际已安装地图升级器重复执行三个输出文件摘要一致。Python AST、修改的 JS 工具语法及 git diff --check 通过。


### B001 编辑器 Play 编译大小校验

变更：packages/editor/src-tauri/src/play_compiler.rs、lib.rs。16 MiB 限制作用于解码后的 UTF-8 源码，编码信封另设界限；拥有型反序列化后直接交付 String。原来有效的 15,993,429 字节脚本被 16,795,948 字节 JSON 输出误拒绝；失败原生报告 map-session-1792794010926.json 保留。

必要快速检查：play_compiler::source_tests 两项通过，覆盖 JSON 转义／中文边界、真实超限与非法信封。因本项阻断本批 Play，复用最终原生构建进行单位选择专项验收；不扩大到已通过的连续帧、资源热更和所有编辑器功能。风险及源码大小口径见 performance-risk-todo 第五十六阶段。


Release 构建通过，耗时1分06秒，仅既有 world_from_snapshot 未使用警告。EXE SHA256 `7e8e4e9b2f32cec3c8a75342ba0bf5932d2c7a12856bd778718cd670ee87f93a`。原生报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792794409250.json` 确认大入口脚本能进入 Play、进行地图交互并 Stop 恢复，0 error、进程正常退出；该报告的选择圈组件断言不代替视觉验收，后续贴图修复与截图结论另记。源码 LF 规范化发生在构建后，未改变 Rust 语义。没有重跑完整编辑器回归或帧率基准。


### B001 原地图单位绑定、选择反馈与贴图透明度

变更：warcraft-map-units.js、map-session.js、单位绑定导出／升级／地形裁切工具、单位导入／打包／缓存链、BLP1 解码器、Amazonia 绑定数据及选择资产。96 个单位连接原脚本状态和实际视觉根节点，按当前透视相机点击包围盒，显示源名称／生命／魔法／金矿资源；三张原圈纹理修正 mip alpha，初始放置使用由地形三角形裁切的选择网格。原场景只新增一个非激活实体。

快速检查：test-frost-map-units.mjs 通过（96 绑定、64位实体、斜视／方形点击、源尺寸颜色、Inspector 位移和失活、清除／重载／原子失败、600空闲帧无查询写入）；test-warcraft-unit-bindings.py 5 项通过；test-warcraft-texture-alpha.py 5 项通过；test-frost-unit-initialization-package.mjs 与 test-frost-map-session.mjs 通过。贴地新增案例验证裁切面积、UV、平面高度插值、空区域和 GLB 读取。108 个输出幂等，96 贴地网格来自9个 Ground GLB，全部选择资产 227,656 字节。Python AST／JS 语法／差异检查通过。首次 0/-0 测试期望纠正，失败日志保留。

定向原生命令：`node scripts/qa-frost-map-session.mjs --unit-selection-only`，MENGINE_EDITOR_EXECUTABLE 指向当前 release EXE。报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792795243536.json` 通过，0 error、正常退出；1280×720 和 960×900 选择金矿、源尺寸／中立黄／12500黄金、空白清除、重载／返回／Stop 恢复。两张截图已人工查看，完整贴地圈可见。EXE SHA256 `7e8e4e9b2f32cec3c8a75342ba0bf5932d2c7a12856bd778718cd670ee87f93a`，本次没有再构建。此前 1792794409250 仅状态通过但圈不可见，1792794698569 alpha 修复后仍局部沉入地面；均保留作诊断，不计为最终视觉验收。

证据：tmp/docs-artifacts/frost-original-maps/unit-bindings-*，最终 ground-native.log、ground-checks.json、ground-package.log；REA unit-selection-evidence 只提供名称证据。未重跑整库、全地图或 FPS 基准。本项为原地图接入补充，不另增批次数。

待测／未实现：移动单位的动态贴地、悬崖／水面／可行走装饰、地形编辑、原客户端精确拾取与遮挡、框选多选、原联盟语义、完整HUD与高窗口状态条布局、完整原图启动／移动战斗AI。共享资源新地图完整转换及其他 BLP 资产迁移待相关批次验证。现有编辑器实际输入延迟、强制竞态、独立窗口、父级 Undo／激活、缓存内存待测项继续保留；本次不替代这些结果。


### B001 编辑器变换层级缓存

变更：mengine-core 的 transform_hierarchy_cache、World.hierarchy_revision，以及 editor-host 的 EditorViewportRenderer。返回各帧独立层级数据，依赖局部输入和父级版本复用；稀疏场景使用原 resolver。Transform／Parent／active 失效与其他组件变更分开，自定义投影逐次读取，跨 World 和 generation 隔离。

快速检查：核心库34项通过、6项手动基准忽略；新增局部基准1项通过，三类变更×两真实场景输出对照一致。基准细节、额外缓存容量及全变换更新时的代价见 performance-risk-todo 第五十七阶段。只有相关核心库检查，没有运行全仓测试。

原生定向计划：复用本次唯一构建，运行 `qa-frost-map-session.mjs --continuous-profile --transport-profile --simulation-profile --viewport-transitions --runtime-edits`，检查连续模拟、实际Inspector修改／恢复、Scene/Game/相机预览／轨道／分辨率和Stop。原生父级Undo、激活UI、强制竞态／独立窗口、缓存总内存与真实操作延迟仍需后续相关批次验收；核心值对照不替代这些实际交互。


原生Release构建1分26秒通过，仅既有 world_from_snapshot 未使用告警；EXE SHA256 `b09afab0956b20576c023ac697a01324a699a7fb468023ca8393221f85aded54`。原生报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792796299328.json` 通过连续模拟、Game／Scene／相机预览／轨道／分辨率、Inspector高度0→3.2经30步保留与恢复、三层动画和Stop还原，0 error、正常退出，截图已目视查看。此次不重复资源热更和全库测试。

7,411实体／850×478，末尾240次呈现平均54.9388次/秒，间隔18.2021ms／P95 27.9ms，原生渲染11.0336ms、世界同步1.2703ms，239个不同模拟版本。与此前独立运行55.0269次/秒相比，仍无稳定整体FPS收益或60 FPS结论。最新单帧TransformHierarchy.build为0.4897ms，仅用于定位，不充当平均或严格原生前后对照。摘要为 tmp/docs-artifacts/editor-performance-risk/hierarchy-cache-native-summary.json。


补充像素验收复用同EXE，仅运行 `qa-frost-map-session.mjs --runtime-edits-only`，报告 `B001/map-session-1792796459914.json` 通过，0 error、正常退出。QA将Scene相机对准受测岩石根节点，在截图前清除选择，避免选中框／gizmo变化代替实际网格变化；暂停时修改Inspector高度使原生像素变化，还原后图像SHA256与修改前完全一致。前后截图已目视确认岩石升起。随后30步的修改保留、动画／时钟、恢复和Stop也通过。测试脚本记录三张图的摘要；没有再次构建或重跑连续性能采样。WebView锁缓存按既有约定保留。


### B001 模拟与视口固定时间轴

变更：frameCadence.ts、App.tsx的Play循环、nativeViewportRequests.ts及Viewport.tsx的Game／Scene节拍；对应调度和生产视口测试。沿60Hz时间轴恢复相位，跳过错过时隙，相邻启动至少8.33ms；模拟保持串行／dt≤0.25秒，视口容量、归属、截图和错误退避继续保留。

快速检查：调度71项、生产视口3项通过；记录、命令、首次旧计时期望及测试环境修正见performance-risk-todo第五十八阶段。前端和原生一次构建后，仅运行连续Amazonia／transport／simulation／viewport-transitions原生专项。不重跑上一阶段Inspector像素恢复、资源热更或全库；原生实测结果见下。

剩余专项：实际输入延迟、强制在途竞态、独立窗口、父级Undo／激活UI、进程缓存内存及跨机器长期帧率；确定性调度测试不代替这些运行验收。


原生定向结果：前端构建3.14秒、Release构建1分04秒通过，仅既有 world_from_snapshot 未使用告警。报告 `tmp/docs-artifacts/testing-batches/B001/map-session-1792797179807.json` 通过连续模拟、Game／Scene切换、相机预览／轨道、宽高分辨率及Stop还原，0 error、正常退出，截图已目视查看。EXE SHA256 `457b1b5c4c977ef9cc5585cea21ea49ca8cb4f87cf29d5e19e5c9da31e5dd55a`。测试临时WebView缓存因EPERM保留在本报告对应native-qa/runtime目录，发现文件已清理。

10秒采样窗口，7,411实体／850×478；末尾240次呈现平均59.9970次/秒、间隔16.6675ms／P95 24.6ms，原生渲染10.8891ms、世界同步1.2092ms，237个不同模拟版本。239个推算请求起点间隔平均16.6686ms，完成至下一起点平均1.4653ms。上一独立运行54.9388次/秒仅作为同场景参考；当前短窗口平均接近60，不代表长期无抖动或跨机器稳定60 FPS。摘要为 tmp/docs-artifacts/editor-performance-risk/frame-cadence-native-summary.json。


### B001 跨窗口紧凑会话与实体JSON复用

变更：store.ts、sessionSceneSerialization.ts和对应测试。会话采用紧凑JSON，复用冻结实体的序列化片段；实时直接编辑回退，作者场景落盘格式保持不变。Node局部结果15.9624→4.9892ms／消息6,062,161→3,347,805字节，范围与内存口径见performance-risk-todo第五十九阶段。

快速检查：相关31项与TypeScript通过。现已与第六十／六十一阶段合并完成正常原生多窗口覆盖，见后续验收结果。原定验证范围：同时打开独立Scene、Game和Inspector，持续Play／Pause／Step／Stop，主窗口和独立窗口分别编辑组件，切换地图／重开，核对选择、相机、动画、原生session/revision及停止恢复；记录主窗口输入延迟、BroadcastChannel传输与接收端重建、窗口关闭后的内存。测试不重复无关地图转换／全库资源遍历。


### B001 独立窗口运行副本复用

变更：store.ts远端运行加载与私有副本复用；App接收发布保留的面板快照；remoteRuntimeReuse及workspaceSelectionSync定向测试。相关36项与TypeScript通过，Node接收链路的静态／单Transform／全Transform对照见performance-risk-todo第六十阶段。

状态：已与第五十九／六十一阶段合并完成正常原生多窗口覆盖。合并验收同时覆盖独立Scene／Game／Inspector的持续播放、双向组件编辑后下一消息覆盖、展开状态／选择／冻结旧帧、换图／重开／Stop后再次编辑、原生session/revision、收到乱序旧消息、关闭窗口与内存；记录发送、接收、指纹及真实输入延迟。完整JSON解析／规范化、作者指纹与跨窗口原生竞态尚未优化或验收，不重复无关资源热更和全库。


### B001 远端作者指纹与跨窗口运行修改

第三项：远端冻结作者镜像的规范化指纹复用；原生主窗口收到运行修改后强制上传，丢弃旧在途结果，保留作者场景及撤销历史。相关38项定向检查通过。与51890a5、ec60762合并执行原生多窗口专项，命令qa-frost-map-session.mjs --detached-only；本次不扩大为全库QA。

验收覆盖独立Inspector修改→主窗口→原生步骤、主窗口恢复→独立Inspector、Scene／Game持续呈现、暂停／单步、地图重载及Inspector重开、Stop完整作者实体恢复、停止后继续编辑及回收窗口。长期运行、输入延迟分布、总内存、强制原生竞态和跨机器性能仍需后续专项；确定性在途测试不替代原生强制竞态。


最终合并原生验收通过：B001/map-session-1792799928856.json，EXE f4b4b4d323fc70630932d4aa7a73e7797b90d75d4aec03786a7f8a37b8845bf0，0 error、正常退出。上述正常同步／播放／恢复覆盖全部通过，新增真实独立Game播放快捷键验收。晚到窗口启动回复复活Pause的问题已通过主窗口模式归属与重新同步修复；确定性消息乱序测试及最终原生Stop后编辑均通过。失败报告及QA修正范围见performance-risk-todo第六十一阶段。

本批关闭上述三项的正常集成验证，性能目标仍开放：三独立窗口5秒实测Scene5.97／Game4.90次呈现/秒，完整同步及请求等待仍需优化；Game最新profile缺worldRevision需定位。保留输入延迟、总内存、长期运行、跨机器和强制原生竞态专项。截图／原始JSON仅存tmp/docs-artifacts，未纳入docs提交。

### 下一批任务1/3：原生运行世界跨窗口增量传输

变更：`sessionSceneSerialization.ts`、`store.ts`、`App.tsx`，以及 `sessionSceneDelta.test.mjs`、`workspaceSelectionSync.test.mjs`。主窗口发布带状态基线的实体增量，独立窗口缺失基线时请求完整检查点；启动／补齐只由主窗口响应。编辑模式及未上传修改仍完整同步。

快速检查完成：19项相关测试、TypeScript检查通过；7,410实体Amazonia载荷重建与完整JSON逐项相等。命令为 `node --test packages/editor/tests/sessionSceneDelta.test.mjs packages/editor/tests/sessionSceneSerialization.test.mjs packages/editor/tests/workspaceSelectionSync.test.mjs` 和 `pnpm --dir packages/editor exec tsc --noEmit -p tsconfig.json`。最后新增的自定义序列化用例用 `--test-name-pattern="custom serialization"` 单独执行，未重复前18项。证据和载荷数字见performance-risk-todo第六十二阶段及tmp/docs-artifacts/editor-performance-risk/session-delta-*。

状态：实现完成，原生集成待本批累计3项后合并执行。合并构建后运行 `node scripts/qa-frost-map-session.mjs --detached-only`，检查三窗口呈现、双向Inspector修改与原生步骤、Pause／Step、主窗口播放归属、地图重载／窗口重开、Stop与停止后编辑。补测正在运行时新窗口加入及缺基线补齐，采样Game／Scene呈现间隔、worldRevision／回退情况和输入延迟。风险：漏收或乱序恢复、检查点竞争、密集变化载荷略增，接收端完整解析仍可能主导卡顿。本次没有新的原生FPS结论。

### 下一批任务2/3：增量消息解析与规范化复用

变更：`sessionSceneSerialization.ts`、`store.ts`、`playWorldSync.ts`、`App.tsx` 和新增 `sessionSceneReception.test.mjs`。当前版本的已认证实体解析结果与规范化记录跨帧复用；脚本实体引用字段变化及位置默认索引正确失效。可编辑对象与冻结消息隔离，旧版迁移和完整JSON兼容。

快速检查完成：46项相关测试最终通过，初次两项夹具错误修正后定向复查；TypeScript通过。命令：`node --test packages/editor/tests/sessionSceneReception.test.mjs packages/editor/tests/sessionSceneDelta.test.mjs packages/editor/tests/workspaceSelectionSync.test.mjs packages/editor/tests/remoteRuntimeReuse.test.mjs packages/editor/tests/playWorldSync.test.mjs`；两项补测用 `--test-name-pattern="runtime store|behavior entity"`，追加版本断言用 `--test-name-pattern="runtime store"`。局部Amazonia CPU对照及证据见performance-risk-todo第六十三阶段。

状态：实现完成，与任务1合并待原生验证；当前累计2/3，本次未构建Release或重复原生QA。合并覆盖任务1场景，追加相机聚焦／操控、运行组件编辑后后续帧不回退、行为字段更新、窗口关闭重开与地图往返后的总内存观察。确认视口版本引用与显示帧一致；局部CPU下降不替代真实多窗口帧率和输入延迟验收。

### 当前批次任务3/3：原生视口世界请求观测

变更：nativeViewportTransport／nativeViewportFrame／editorProfiler，传输测试，以及qa-frost-map-session和sample-native-qa-memory.ps1。worldRequest明确指定版本、直接快照、过期回退、尝试次数和请求耗时。18项传输／步骤观测检查通过，QA语法通过。命令：`node --test packages/editor/tests/nativeViewportTransport.test.mjs packages/editor/tests/playStepTiming.test.mjs`。

三项实现已累计，提交后合并执行前端及原生Release构建，再运行 `node scripts/qa-frost-map-session.mjs --detached-only`。验收覆盖三窗口编辑／播放／重载／Stop，Play中新窗口加入、请求版本／回退采样和进程树内存。脚本操作至主窗口观察时间仅作为自动化链路指标；真实输入到显示延迟、强制原生乱序和长期回收另保留。结果待补记。

本批常规集成覆盖已完成，性能目标继续开放。0752409、a5b9c95及世界请求观测合并构建；18项观测测试通过，上传实体数补充断言单独复查通过。原生 `1792801709656` 的Inspector双向编辑及原生步骤保留通过，后续数量断言失败；`1792801839175` 同样在数量口径检查处失败，不能称为整份通过。修正为使用实际帧上传数量后，`node scripts/qa-frost-map-session.mjs --detached-profile-only` 报告 `1792802023180` 全部通过、0 error、正常退出，覆盖后续播放、重载、Stop和作者编辑；此模式保留菜单→地图初始化并跳过已通过的Inspector前置编辑。相机画面已截图核对，行为字段热更新仅定向测试覆盖，尚未原生验证。

本次三窗口Scene10.27／Game14.85次呈现每秒，Scene13/49帧过期回退而Game0/74；最新profile的实体数与请求内容一致，回退历史尚未逐一比对渲染实体数量。短时内存采样完成，尚不代表长期回收验收。原始结果／图片仅在tmp/docs-artifacts，详细限制及EXE哈希见performance-risk-todo第六十四阶段。下一批应围绕Scene版本过期回退和实际请求等待优化；不重复本批已通过的无关范围。

### 新批次任务1/3：实时Scene版本过期限次重试

变更：nativeViewportRequests／nativeViewportTransport／Viewport／App／editorProfiler，相关请求及Scene调度测试、qa-frost-map-session。实时Scene共享两次过期重试预算，成功发布／所有者变更重置；暂停、截图和相机预览保持精确快照回退。timings增加延期次数与渲染实体数，QA按每个成功帧核对实际上传数量。

快速检查：`node --test packages/editor/tests/nativeViewportRequests.test.mjs packages/editor/tests/nativeSceneCompletionScheduling.test.mjs packages/editor/tests/nativeViewportTransport.test.mjs packages/editor/tests/viewportSceneCompletion.test.mjs` 初轮54项通过；新增Stop检查随4项受影响用例补测通过，合计55项不同用例；新增timings字段断言单独复查已有world-request-telemetry用例通过；`pnpm --dir packages/editor exec tsc --noEmit -p tsconfig.json` 与QA语法检查通过。日志及机制见performance-risk-todo第六十五阶段。

状态：实现完成，原生验收待本批累计3项后合并。合并构建后执行 `qa-frost-map-session.mjs --detached-profile-only`，核对Scene延期／回退次数、呈现间隔、逐帧实体数量，以及Pause／Step、截图、新开窗口、地图重载、Stop。增加原生持续过期时仍能呈现与暂停／截图立即回退的针对性验证；保留真实输入到显示延迟和长期内存专项。当前没有新的FPS结论。


### 新批次任务2/3：独立窗口运行面板合并刷新

变更：App的远端scene-state接收、remotePanelRefresh调度器及workspaceSelectionSync／remotePanelRefresh测试。运行增量立即进入Store和视口，常规面板发布合并到100ms；选择、场景／会话／模式变化与完整检查点立即发布，取消和清理阻止旧回调覆盖新状态。

快速检查：`node --test packages/editor/tests/remotePanelRefresh.test.mjs packages/editor/tests/workspaceSelectionSync.test.mjs` 16项通过；`pnpm --dir packages/editor exec tsc --noEmit -p tsconfig.json` 通过。证据、发布次数及限制见performance-risk-todo第六十六阶段。

状态：实现完成，待累计第3项后合并前端和原生Release构建。执行 `node scripts/qa-frost-map-session.mjs --detached-only`，覆盖三窗口运行与Inspector双向编辑、Play中新开窗口、选择／可见性、Pause／Step／Stop、地图重载和窗口重开；合并检查第六十五阶段Scene重试及逐帧实体数量，并记录呈现间隔和进程内存。真实输入延迟、长期运行及强制原生竞态仍需专项，不扩大到无关全库或资源热更测试。


### 新批次任务3/3：运行接收端编辑指纹按需计算

变更：App运行接收路径、workspaceSelectionSync测试及qa-frost-map-session原生dirty断言。独立窗口Play／Pause采用主窗口dirty字段，编辑检查点恢复指纹基线；主窗口比较和打开／保存逻辑继续保留。15项同步测试、TypeScript和QA语法检查通过，日志见performance-risk-todo第六十七阶段。

累计三项：cb20d61、51dab64及本项。提交后执行一次 `pnpm --dir packages/editor build`、`cargo build -p mengine-editor-tauri --release --features custom-protocol`，然后 `node scripts/qa-frost-map-session.mjs --detached-only`。检查三窗口运行、Inspector双向修改／还原、Pause／Step、窗口重开与地图重载、Stop作者实体及dirty恢复；合并采样Scene延期／回退、每帧实体数量、呈现间隔和进程内存。实际结果待补记，尚未关闭本批。


本批正常原生集成已通过并关闭：报告 `B001/map-session-1792803627596.json`，0 error、正常退出，EXE `506e871e825fafc1fe462ab63f24d2c448d8060fd3377550ed7cac637bdcd77b`。前端和Release各构建一次；三窗口Inspector双向修改／原生步骤保留、Play中新窗口、Pause／Step、快捷键、地图重载、Stop作者集合与dirty恢复及停靠通过，截图已目视核对。每个成功profile的实体数对照通过，包含一次Scene回退5,410实体。

Scene17.71／Game18.51次呈现每秒，Scene1/89完整回退、72次已记录延期，Game0/93回退。结果为5秒单次采样，仍未达到流畅目标；真实输入延迟、长期内存／跨机器、强制原生竞态、可见性交互及字段热更新保留专项。详细计时、内存和限制见performance-risk-todo第六十七阶段，产物仅存tmp/docs-artifacts。下一批从0/3开始，不重复本批已通过的正常集成范围。


### 新批次任务1/3：场景加载ID扫描合并

变更：store、selectionRestore及remoteRuntimeReuse测试。一次加载共用ID数组／集合，按需建立祖先索引，空交互列表无需扫描实体。相关18项测试和TypeScript通过，Amazonia局部CPU与语义对照见performance-risk-todo第六十八阶段及load-index-*产物。

状态：实现完成，原生验证待累计3项后合并构建。覆盖地图加载／重载，运行中节点选择、展开／折叠与隐藏／不可选，Stop后新增节点ID及三窗口呈现。保留前端paint采样、消息接收和请求调度等待数据，再判断多窗口收益；不重复无关资产转换和全库测试。


### 新批次任务2/3：后台视口前端绘制采样

变更：Viewport、editorProfiler采样器、viewportPaintProfiling测试及qa-frost-map-session。记录所有实际完成的绘制，跳过无变化帧，测量与唤醒时钟分离；隐藏／切换来源重置测量窗口。原生专项报告保留前端汇总和样本，避免只凭原生请求耗时推断前端瓶颈。

快速检查：19项不同用例最终通过，TypeScript及QA语法通过；首轮边界失败、修复及受影响复查见performance-risk-todo第六十九阶段。当前2/3，原生待合并。下一次验证检查后台Scene／Game均有前端样本、正常绘制和新帧呈现，分别报告paint耗时与native呈现间隔；同时覆盖第六十八阶段场景加载／选择／隐藏／新节点ID。此项改善观测完整性，不作为帧率提升。


### 新批次任务3/3：远端作者副本延迟可编辑化

变更：store远端加载和回到Edit边界、remoteRuntimeReuse测试、qa-frost-map-session的Stop后创建／undo／redo检查。作者镜像复用冻结数据，可编辑运行副本独立；主窗口原作者及撤销保持不变。31项测试、TypeScript及QA语法通过；密集变更收益和直接Store Stop复制成本见performance-risk-todo第七十阶段。

累计4ce6f62、1c4badf及本项，提交后合并一次前端与原生Release构建，执行 `node scripts/qa-frost-map-session.mjs --detached-only`。覆盖运行编辑保留、窗口重开／地图重载、Pause／Step、Stop作者恢复及后续编辑／ID分配／undo／redo；采集前端paint与原生呈现／回退。节点展开和隐藏列表已做定向Store检查，其真实UI交互继续保留专项，尚不声明本批已覆盖。原生结果待补记。


本批正常集成已通过：报告 `B001/map-session-1792804951765.json`，0 error、正常退出；前端和Release各构建一次，EXE `6af47b8deffce238c92d201470c2ee4e515d2a78c29a8d596a0319b198a6a849`。三窗口编辑／播放／重载／Stop／作者dirty恢复、新实体ID与undo／redo通过，前端paint样本有效，全部成功profile实体数一致；截图已目视核对。剩余隐藏／不可选UI、长期性能与内存、实际输入显示延迟和强制竞态不计为完成。

Scene24.01／Game19.87次呈现每秒；Scene0/121完整回退、81次已记录延期，Game0/100回退。前端paint加权平均7.56／1.90ms；短时进程内存已采样。指标口径及限制见performance-risk-todo第七十阶段和remote-author-native-summary.json。下一批0/3，不重复本批正常集成范围；优先复现Scene延期完成后的旧图像重复绘制，并继续定位Game请求间等待。


### 新批次任务1/3：跳过Scene完成回调的未变化绘制

变更：Viewport完成绘制判断及nativeSceneCompletionScheduling测试。延期／未产生新图像的完成回调可跳过Canvas重画，请求调度、新图像和交互变化继续执行，截图与编辑动画保持绘制。实际判断先复现失败后修复；相关38项和TypeScript通过，证据见performance-risk-todo第七十一阶段。

状态：实现完成，待累计3项后合并原生构建。采集前端paint、原生成功帧和延期次数，验证隐藏Scene持续呈现、相机／选择／截图及Pause／Step／Stop；不以旧采样推算FPS，不重复无关资产与全库检查。


### 新批次任务2/3：跨窗口发送间隔复用

变更：App的broadcastScene计时及workspaceSelectionSync测试。常规发布等待上次发送后的剩余33ms，保持单计时器／最新世界合并；立即同步取消待发送并重置间隔。实际处理器复现由960ms内19次恢复为29次，17项同步测试和TypeScript通过，日志见performance-risk-todo第七十二阶段。

状态：当前2/3，原生待合并。下一项完成后验证三窗口Play／Pause／Step／Stop、检查点与重开、Inspector编辑和最新原生版本；比较Game呈现及消息处理负载，合并第七十一阶段Scene绘制／延期与截图检查。发送次数是确定性调度测试，暂不宣称真实FPS提高。


### 新批次任务3/3：Scene交互呈现与隐藏页签停绘

变更：nativeSceneFrame、Viewport、DockWorkspace、panelVisibility及定向测试。保留尺寸变化期间的完整画面、连续相机帧按序显示，隐藏Dock页签停止rAF／重试及通知绘制。41项定向测试、TypeScript通过。提交后合并e468673、5df28a8构建一次，执行多窗口原生QA；补查Scene持续旋转、尺寸变化、切走页签后原生请求停止与切回恢复，避免截图强制绘制干扰隐藏采样。真实鼠标手感与持续满帧不据单元测试判定。


本批原生验证完成：e468673、5df28a8、c274d2e；Release构建1分26秒，EXE SHA256 1d22aaaa8cb680c5e02cb16014dd4f27ca4f72076ad66ef33823a2af25fa34d2。Scene专项报告B001/map-session-1792806256160.json通过：连续相机输入期间呈现14帧、分隔条尺寸拖动、隐藏900ms内0原生帧／0paint、恢复后33帧，Scene/Game切换、分辨率和Stop内容恢复通过。已目视检查Scene尺寸变化与旋转截图。

多窗口报告B001/map-session-1792806323286.json通过，0error、正常退出，覆盖Inspector双向编辑、运行三步保留、重开／重载、Pause／Step、Stop作者数据／dirty／新ID／undo恢复。两个隔离WebView缓存因EPERM保留，发现文件已清理。5秒样本Scene22.17／Game27.70次呈现每秒、完整回退均0；前端paint加权17.08／2.05ms。该采样与独立地图转换复现并行，存在CPU争用，不能用于与上批做性能收益比较；后续性能专项应在无转换任务时采集。正常功能集成关闭，新批0/3。日志／报告／截图仅在tmp/docs-artifacts，长期流畅、真实输入延迟和完整地图功能仍待处理。


### 新批次任务1/3：Game滚轮与原地图距离限制

变更包括编辑器／ScriptInput／独立运行输入、原地图相机脚本及Amazonia资产。8项输入测试、相机脚本测试和TypeScript通过；合并执行Rust输入桥定向测试、Release构建及qa-frost-map-session --camera-only，覆盖canvas真实滚轮、上下界、停止后作者数据恢复与独立Game输入转发。当前1/3，原生待测。


### 新批次任务2/3：地图父子层级

frost-map-hierarchy、安装与刷新工具、运行导入配方及Amazonia场景／摘要已更新。2项定向检查通过；当前2/3，合并覆盖新层级展开／折叠／双击／空格、单位拾取、运行修改、地图重载、Stop恢复及新增ID。分组使用恒等变换，不改变地图坐标或声称提升帧率。


### 第七十六阶段：自定义地图资源别名与单位／物品定义

用用户Maps目录复现WarChasers：先因Cliff1.tga被错误追加.blp失败；修复后又因war3map.w3u被整表拒绝而停止。现在贴图候选按地图、补丁、游戏档案优先级解析，每个档案先精确路径、再TGA／BLP别名；保留实际读取路径与源摘要。腐坏数据仍报错，不能用低优先级资源掩盖。

新增经典v1/v2单位／物品对象解析；按UnitMetaData把原对象修改和自定义继承应用到UnitUI／UnitData／UnitBalance／ItemData，模型、缩放、颜色、名称、生命和选择数据使用解析后的表，地图字符串解引用。放置物品生成源模型；原ItemStrings中的无赋值说明行允许保留。其他玩法／技能字段仍在源档案与覆盖记录中保存，不宣称执行；v3对象、装饰物修改表、随机放置和完整RPG逻辑仍有限制。

4项贴图、5项对象数据、5项单位绑定检查通过，含优先级、缓存路径、腐坏不回退、类型／边界／继承／兄弟隔离／物品及非有限数。WarChasers已完成完整转换：342个放置记录、147条对象定义／修改，生成1558资源记录；源SHA2e20cc37f939bac5341520d6d1d10bf30dfbd57ac25c0b0a949d80d100b401c6。日志和结果在tmp/docs-artifacts/map-loading-repro/war-chasers-complete*，各阶段失败证据保留。资源包存本地临时验证工程，不提交生成验证资产。

此前Booty Bay原生冷导入／缓存命中／返回／进度UI已通过（B001/arbitrary-map-1792806641566.json，5896实体，冷9.70秒／缓存2.00秒，0error，正常退出）。这不代表所有自定义地图兼容。当前3/3，合并原生构建验证滚轮、地图层级及WarChasers菜单导入；FPS在无资源转换并发时专项采样。


### 第七十七阶段：启动脚本同步地图相机

实际 Game 画布 wheelDelta=-1 已到达脚本输入，但注册地图的启动脚本仍嵌入旧相机代码。相机刷新工具现在同步已注册地图的启动 bundle；新增相机包／启动 bundle 一致性检查。同步只更新地图运行脚本，不重新生成场景或共享资源。

原生报告 B001/map-session-1792807989852.json 已通过主窗口滚轮、上下界与分离 Game 滚轮转发；该报告随后在层级 QA 的虚拟列表定位失败，不计整套通过。分组后展开全部需先 reveal 目标行，QA 已补充，层级验证继续执行。相机脚本定向检查通过；本次修复仅脚本资产，无需重复原生构建。当前集成 EXE SHA256 6839481621593ca37119e6b0461695713e0f657ebb7d926195baacc373dce13c。


### 第七十八阶段：DotA_v6.83d 地图场景导入

目标源文件为用户 Maps/Download/DotA_v6.83d.w3x，SHA256 c06547206849f7931ad61509e21b76d22d63ae38d05fe7f35dab48c3dff56ddf。支持完整 forces 后明确省略的 W3I 编辑器尾表并保留诊断，其他截断仍拒绝；读取 Scripts/war3map.j 并记录实际档案路径。经典装饰／可破坏物对象覆盖按源元数据解析，缺失模型变体可读取同源基础模型，损坏数据不回退。没有编辑器单位表时生成空静态单位收据，界面说明及 manifest 标明能力边界。

27项定向检查通过（地图10、对象6、装饰6、绑定5），语法与差异检查通过。最终完整转换约10秒：14,437实体、5,198装饰、111源模型、43覆盖、461资产；保留完整原地图和3,026,043字节JASS。结果 tmp/docs-artifacts/map-loading-repro/dota-final/result.json，失败阶段日志与最终摘要均在同目录。完整 DotA 脚本、动态单位生成和对局规则尚未接入，不能以场景加载通过表示可玩 DotA。

原生菜单缓存载入通过：B001/arbitrary-map-1792808418421.json，14,437实体，缓存载入2.724秒，进度／进入提示先于场景切换、返回菜单清除进度、Stop恢复作者场景，0 error、正常退出；已目视确认原生场景截图。测试缓存保留原地图标题，验证按源能力区分有／无静态单位；原生冷转换入口本次未重复，完整转换使用同一导入器独立执行。首轮原生QA仅因缓存标题断言写死而失败，证据保留。源说明、档案成员路径、哈希和能力信息随地图包保存，临时资源包不入库。


### 本批集成结论：滚轮、地图层级与自定义地图

范围 a8ff432、9ddbdda、d67cb8f、0e974f7、48090bb；前端和原生Release仅构建一次。Rust输入桥 `cargo test -p mengine-script --release --lib script_reads_world_and_input_edges_and_reports_failed_ticks` 1通过／0失败；首次遗漏 --lib 的命令触发无关QuickJS集成配置错误，修正后通过。EXE SHA256 6839481621593ca37119e6b0461695713e0f657ebb7d926195baacc373dce13c。

滚轮主窗口／分离窗口和源距离边界通过（B001/map-session-1792807989852.json的已完成子检查）；层级单独复测B001/map-session-1792808154384.json整体通过、0error，覆盖折叠／展开、隐藏子节点、左右键、Ctrl+A／菜单全选／Shift范围、搜索后双击／空格聚焦、重载和Stop恢复。虚拟列表QA在展开后先清空再选择目标，以触发选中滚动；不依赖同一已选项的重复选择。DotA转换及原生缓存菜单见第七十八阶段；WarChasers已通过转换，未追加原生菜单重复验证。

无转换／构建并发的5秒多窗口采样B001/map-session-1792808229345.json通过、0error、正常退出，Pause／Step、分离窗口快捷键、Stop及后续实体ID／undo／redo通过。Scene24.88／Game28.10次呈现每秒，平均间隔40.19／35.59ms，P95 67.0／49.2ms；原生渲染11.98／14.08ms，前端paint加权17.65／2.47ms，完整回退均0。摘要 tmp/docs-artifacts/editor-performance-risk/grouped-detached-native-summary.json。采样时间和系统负载有限，不据此声称稳定满帧或整体性能收益。

八叉树已参与相机和阴影视锥查询：2746渲染对象，Scene相机137／阴影602／实际提交607，Game相机82／阴影559／提交561。没有增加新LOD；阴影对象多于相机可见物有独立光源视锥依据，不能直接按相机列表删除。持续60FPS仍待解决：跨窗口世界发布33ms上限及Scene前端准备／绘制是下一步重点，需分别测量后优化。隐藏页签0刷新与连续相机／尺寸呈现已由上一批验证。本批正常功能集成已覆盖上述范围，长期内存／真实输入延迟／独立运行窗口滚轮／完整DotA玩法保持待测或未实现状态，不重跑无关全库测试。


### 第七十九阶段／新批次任务1/3：浏览器八叉树增量更新

Scene前端每帧计算对象包围盒并更新viewportSpatial；此前任一包围盒变化都会复制全部边界并重建八叉树。现在保持固定空间分区，对分区内变化只更新精确边界，跨分区对象移到能够完整包含它的最深已有节点；无边界项继续保守保留。长度变化、对象超出整体范围或节点迁入数量比建树时增加超过32项时重建，避免迁移持续堆积成线性列表。根区域留5%余量吸收边缘动画，最终查询仍逐项使用精确对象边界，不改变可见性判定，也不改变原生渲染或模拟。

6项定向测试和TypeScript通过：动态包围盒、跨区移动、未知／已知切换、重排、增删、聚集、原地修改、空场景与线性穷举结果一致，所有索引恰好出现一次；同时检查小幅动画不会为了重新建树反复读取静态边界。局部7400项／300动画索引、30帧预热＋120帧测量，索引更新加查询平均3.282→1.837ms，P95 5.006→2.219ms。该结果仅为本地空间索引样本，不能作为真实Scene帧率提升；脚本和汇总在tmp/docs-artifacts/editor-performance-risk/spatial-animation-bench.mjs、spatial-incremental-summary.json，测试与类型检查日志同目录。

本项代码与测试为packages/editor/src/viewportSpatial.ts及tests/viewportSpatial.test.mjs。当前1/3，待累计3项后统一构建和原生采样：覆盖Amazonia与DotA的持续动画、Scene移动／旋转、选择和框选、显隐、资源热加载、地图切换；检查拾取不漏项、Scene paint及呈现间隔。当前不重跑全库／原生QA，不将局部计时写成稳定满帧。


### 第八十阶段／新批次任务2/3：已显示帧世界包围盒复用

Viewport的原生帧拥有固定实体记录，worldTransform已有父变换身份缓存。空间剔除现在进一步按固定世界变换与模型局部边界身份复用world AABB；模型加载／热替换、动画网格切换、父变换变化分别使用新边界或新变换重新计算。缓存为WeakMap，不按实体ID跨项目复用；编辑态可变浏览器数据继续直接计算。未加载模型的立方体局部边界作为固定对象复用，仍在实际模型到达时失效；选择、粒子与轨迹保守不剔除规则保持不变。

相关7项空间检查与TypeScript通过，包含固定输入重复读取、移动后的新变换、模型边界替换、旧帧读取、非法变换和编辑态原地修改。局部4746网格／200变化变换、30帧预热＋120帧测量，仅world AABB转换平均1.054→0.380ms，P95 2.573→0.439ms，结果校验和一致。脚本／摘要在tmp/docs-artifacts/editor-performance-risk/spatial-owned-bounds-bench.mjs和spatial-owned-bounds-summary.json。此样本不代表完整渲染或FPS；没有重复原生构建。

变更：viewportSpatial、Viewport及viewportSpatial.test。当前2/3，待第三项后与第七十九阶段统一验证Scene动画与相机交互、父节点移动、资源热加载、选择／框选、显隐和Stop／地图切换；观察实际paint与呈现间隔，不把待测项写成通过。


### 第八十一阶段／新批次任务3/3：独立运行视口发布节奏

主窗口运行时，存在心跳有效的独立Scene或Game接收窗口，常规世界发布最短间隔改为16ms，与60Hz模拟完成节奏匹配；发布仍由完成通知触发，只保留一个计时器并在发送时读取最新世界。编辑／暂停、普通属性窗口及失效视口保持33ms合并。立即同步、选择顺序、会话／版本验证及接收端10Hz属性刷新边界保持不变，不增加空闲轮询。

19项实际App同步处理器与Store测试、TypeScript通过：16ms模拟输入960ms内向活跃视口发送60个世界，停止完成通知后不继续发送；1ms密集通知合并为一个最新版本，暂停及视口心跳失效恢复33ms。日志tmp/docs-artifacts/editor-performance-risk/viewport-cadence-tests.log和viewport-cadence-types.log。该检查证明调度上限解除，不保证实际FPS；更频繁的增量收发可能增加主线程负载，须用原生采样判断。

累计99498c9、76c5e1e及本项达到3/3，开始合并构建与原生验证。主工作区另有并发Unity包／粒子改动，本批复用干净验证worktree，仅构建本批已提交版本。合并检查多窗口Play／Pause／Step／Stop、Inspector编辑与重开、Scene选择／旋转／尺寸／隐藏、模型热加载及运行世界一致性，报告FPS和浏览器paint，逐项保留未覆盖范围。


### Unitypackage 导入批次：任务 1/3，导入基础

新增 mengine-unity-import 分析/导入 API 与 CLI、固定版本和 SHA256 校验的 FBX2glTF 准备脚本。校验包指纹、GUID/fileID、路径和依赖后，在独立目录暂存并发布；保存源文件、Unity meta、对象映射及产物哈希。重复导入检查实际内容，已有冲突保持不动。Prefab 变换反射 Z 轴，粒子明确记录 Unity 坐标及 sharedMesh 来源；转换 GLB 保持原件，源纹理色彩空间和每轴采样设置写入粒子数据。

必要检查：`cargo test -p mengine-unity-import --lib` 15 通过／0 失败。真实包转换：53 资产、15 节点、11 粒子系统、4 模型、9 运行材质，无缺失运行依赖。FBX 与现有 Unity Editor Mesh 比对，位置/UV/法线误差小于 1.1e-7，Color32 量化后顶点色误差小于 3e-8。17 张实际绑定纹理均双线性且无 mipmap，采样包含 Repeat、Clamp 和混合轴。预览关闭源雾，保留非运行依赖诊断。

证据：`tmp/docs-artifacts/unity-import-samplers/`、`tmp/docs-artifacts/unity-import-inspect/mesh-attribute-fidelity.json`。桌面菜单、模型/材质/Prefab 回归、停止重播、父级变换和渲染在三项任务完成后合并验证。导入通过不代表播放或视觉对照通过。

### 第八十二阶段：偏移网格鼠标选取修复（本批回归修复）

真实原生模型热更新复现中，模型从视口外移入后画面正确，但鼠标选取区域仍以Transform原点为中心。导入网格现在按可见三角形的投影边界确定选取中心；通过空间视锥的网格不再因为原点在相机后面而跳过选取准备。原生延迟选取和浏览器预览使用同一边界语义。

变更math3d.ts、Viewport.tsx及nativeSceneMeshSelection.test.mjs；新增scripts/qa-viewport-spatial-picking.mjs，覆盖资源热替换、父节点位移和原点位于相机后的实际Scene画布选取，失败画面与诊断写入tmp/docs-artifacts/testing-batches/B001。12项相关投影／选取缓存测试通过，日志editor-performance-risk/offset-mesh-picking-tests.log；原生修复验证待构建。此项属于第七十九至八十一阶段集成发现的修复，仅重测受影响选取及本批尚未执行范围。


### Unitypackage 导入批次：任务 2/3，粒子运行时与世界空间渲染

新增版本化 `.mparticle`、ParticleEmitter3D.definition、确定性模拟和世界空间 Mesh/Billboard/Stretch 绘制，旧粒子保持原路径。源 Hermite 曲线、Burst、CustomData、局部/世界空间、完整层级矩阵和序列帧进入模拟。Unity 模式按 20ms 固定步长处理，CustomData 使用前一步年龄；粒子颜色按 Unity Color32/Linear 规则转换。Mesh 读取 sharedMesh 原始几何，保留所有 primitive，修正 X、UV V 和顶点色量化。Billboard Euler、旋转方向、Stretch U 轴及端点锚定来自现有 Editor 的 BakeMesh 数据。

VFX 适配器以共享 WGSL 和参数数据实现本包启用的主纹理、遮罩、扰动、副贴图和溶解；保留各纹理采样、CustomData 通道、HDR、Alpha、双面、Less 深度与关闭深度写入。透明排序读取源 sortingFudge，材质共享独立于单个发射器重播的时钟；定义和网格修改会刷新缓存。非层级缩放模式和未覆盖的启用模块明确诊断，未知 Shader/关键字标为近似。

必要检查：粒子运行时 13/13、资产解析 3/3、WGSL/GPU 2/2 通过。GPU 实测覆盖顶点色×粒子色、Alpha、CustomData、透明排序偏移及普通网格深度遮挡；运行时覆盖首帧 seek、停止/重播、父级非激活、变换、曲线、生命周期、多个 primitive 与 UV。真实技能已生成生命周期帧，最终视觉与桌面交互在第 3 项后统一验证。证据写入 `tmp/docs-artifacts/unitypackage/`。

### 第七十九至八十二阶段集成结论

实现提交99498c9、76c5e1e、9d275fc及选取修复66a2739已推送。隔离工作区完成前端TypeScript/Vite及原生Release构建；修复版EXE SHA256为4a46e8ecba81e5aae64519876d1a03981ca4cee9c83fa3c28074070e0751d1f9，仅含本批编辑器变更，不含并发Unity导入／粒子改动。前期7项空间、19项同步检查与本次12项投影／缓存测试通过，未执行整库测试。

多窗口报告B001/map-session-1792809672118.json通过：Inspector编辑／恢复、独立Game重开、版本追赶、Pause／Step／快捷键、Stop作者数据恢复及后续undo／redo，0error且正常退出。5秒样本Scene41.37／Game51.00FPS，平均呈现间隔24.17／19.61ms，P95 40.0／30.7ms；Scene浏览器paint加权10.32ms。上一份相同QA样本24.88／28.10FPS；短时独立采样受系统负载影响，不能作为严格A/B或稳定60保证。

修复版B001/map-session-1792810463601.json整体通过、0error、正常退出。连续相机变化13帧；隐藏Scene原生0帧、浏览器0次绘制；恢复30帧，实际拖动分隔条调整尺寸。原始特效资源修改／恢复像素一致；运行中父节点Inspector变换、原生步进与三层动画、双击／Space聚焦、树显隐／展开／选择、地图重载、Stop恢复通过。单Game连续采样10.01秒，保留最近240个原生帧间隔平均16.645ms（60.08FPS）、P95 26.3ms；浏览器平均帧间隔17.18ms、paint3.35ms。原生保留窗口不是全部10秒帧统计，不外推为全程稳定满帧。

原生选取报告B001/spatial-picking-1792810589579.json整体通过、0error、正常退出：模型热更新后画布选取、父节点移动后选取、物体原点位于相机后方但几何可见时的选取均通过。脚本保存自有临时场景后关闭，并在退出失败时将报告标记失败。测试窗口均独立，未关闭用户编辑器；WebView缓存EPERM按规则保留。

本批未覆盖：长时间内存趋势、物理鼠标输入端到端延迟、DotA持续运行性能、3D精确框选及独立Player。已实现八叉树增量与世界边界缓存，未添加LOD；多窗口稳定60FPS和完整DotA脚本／玩法仍未完成。原始日志／图片留在tmp/docs-artifacts/editor-performance-risk/与testing-batches/B001。


Unitypackage 同任务收尾补充：导入器 1.3.0 将原始资产移至工程级 `SourceAssets/UnityPackages/`，暂存目录也置于 Assets 外，采用两目录发布与本次文件回滚。所有运行资产生成独立 MEngine JSON meta，纳入 manifest；20 项导入测试通过。真实注册表连续重建两次，49 个原生 GUID 与 Unity GUID 无重叠，sidecar 字节不变，再次导入复用成功；清单为 runtime 97 项及 source 163 项。证据 `tmp/docs-artifacts/unity-import-v1-3-metadata/`。材质顶点流按实际序列解码并校验，不匹配的 CustomData 排布阻断。寿命精确端点浮点残留补充测试 1/1 通过；未知 Shader 显示紫色棋盘预览。以上均为前两任务补充，不增加批次计数。

### 第八十三阶段／新批次任务1/3：显示帧层级激活索引复用

原生显示帧现在复用层级激活索引：实体顺序、ID、父节点及启用状态相同时，Transform或其他组件动画不重新建立索引和遍历祖先。只接入拥有固定实体记录的显示帧；作者态可变查询保留原行为。层级变化时生成只含ID／parent／active的索引记录，旧显示帧查询不会被新帧污染，也不会额外保留整份旧组件数据。

变更packages/editor/src/hierarchyActivation.ts、nativeViewportPresentation.ts及对应两份测试。17项定向检查和TypeScript通过，覆盖原生delta复用、父节点显隐／重挂、重复ID顺序、缺失父节点、循环、增删与旧帧回读；日志tmp/docs-artifacts/editor-performance-risk/owned-activation-tests.log和owned-activation-types.log。

局部7434实体／每帧200个组件变换更新，3组交替先后顺序、每组30帧预热＋120帧测量，完整显示数据准备（含世界变换、条目、overlay分类）均值2.242→1.403ms；每组结果校验和一致。三组P95分别3.637／3.965／3.974→1.537／2.021／2.441ms。此数据仅证明局部准备成本，不作为原生FPS或稳定满帧结论；脚本及摘要owned-activation-bench.mjs／json留在上述本地目录。

当前1/3；累计三项后统一构建与原生验证。待测Amazonia／DotA持续动画、Scene显隐与层级编辑、地图切换、独立窗口、旧帧呈现及Stop恢复，观察Scene paint和呈现间隔。频繁改变层级仍重建索引，需在后续原生样本中检查其峰值；本项不重跑整库或原生QA。


### Unitypackage 导入批次：任务 3/3，桌面入口与预览 sample

桌面 Assets 菜单增加 Unity Package 分析/导入，支持文件选择或直接输入路径，锁定目标工程并校验指纹，完成后统一刷新和定位结果。组件目录和 Inspector 增加 `.mparticle` 资产引用；Project 双击定义打开带 revision/工程守卫的 JSON 编辑器。资产重命名引用扫描与 Player 打包追踪定义、模型及材质纹理。构建 SDK 部署固定转换器与许可。

`samples/unity-package-preview` 提供中性 3D 场景、HUD、播放/停止/重播、相机环绕/缩放及背景切换。`prepare-preview.mjs` 将已有导入复制到忽略的 LocalPreview 工程，保留独立源资产目录；专有特效不入 Git。增加 native QA 脚本与 GPU 截图示例，所有产物写入 tmp/docs-artifacts。

快速检查：前端 production build、Tauri cargo check 通过；导入模型与 Player 依赖检查 7/7 通过。三项任务已齐，统一原生验证正在执行：真实指定路径的分析/导入、刷新后复导、Prefab 实例化、播放与 X/R、相机、JSON 参数保存/非法拒绝、保存重开和控制台检查。GPU/Unity 同条件对照另行记录；不将成功播放计为视觉还原通过。

### 第八十四阶段／新批次任务2/3：显示帧包围盒来源复用

Viewport的包围盒准备提取到viewportEntityBounds：固定显示帧按components对象身份复用组件分类、模型路径判断及精灵局部范围，避免每帧对所有实体重复检查22种保守组件。模型预览仍每次读取，模型到达、热替换、卸载或路径变化立即重新选择局部范围；世界变换变化使用现有world AABB失效规则。作者态可变数据直接重新分类和计算。选中实体、粒子与轨迹继续保守纳入，不改变八叉树查询或模拟。

变更packages/editor/src/viewportEntityBounds.ts、panels/Viewport.tsx及tests/viewportEntityBounds.test.mjs。6项定向测试与TypeScript通过，覆盖模型加载／替换／卸载、非法几何、父变换、精灵偏心／负缩放、编辑态原地修改、全部22种保守组件，以及实际Viewport提交空间索引时的选择与显示帧边界。日志tmp/docs-artifacts/editor-performance-risk/entity-bounds-tests.log、entity-bounds-types.log。

7434实体（4746模型、354精灵、100灯光）、每帧200模型组件／变换变化，3组交替先后顺序、30帧预热＋120帧测量，包围盒准备均值1.401→0.687ms；结果校验和一致。三组P95分别2.325／2.218／1.398→0.793／0.915／0.774ms。仅为局部准备计时，不代表整个Scene帧率；脚本／摘要entity-bounds-bench.mjs／json留在上述本地目录。

本批累计e1ac036及本项为2/3，原生构建和集成继续合并到第三项后。待测同一集成版本上的模型热更新选取、父变换、Scene隐藏／恢复、Amazonia与DotA持续动画、地图切换、多窗口以及Stop恢复；不追加整库测试。

### 第八十五阶段／新批次任务3/3：八叉树固定输入与平面检查

空间索引为固定显示帧保留输入包围盒身份，跳过未变化对象的逐坐标比较；编辑态默认继续复制边界并比较坐标，模式切换会清除身份缓存。视锥平面检查直接计算正顶点距离，移除每个对象／平面的临时三维数组；保留边界容差和非有限数据的保守行为。树分区、迁移、重建和结果顺序保持原规则。

变更viewportSpatial、Viewport及对应空间／包围盒测试。16项相关检查和TypeScript通过，覆盖固定输入不重复读取、坐标模式切换、迁移、未知范围、重排、增删、整体越界、聚集重建、旧帧回读，以及八角点独立几何判定和非有限数据。日志tmp/docs-artifacts/editor-performance-risk/owned-index-tests.log、owned-index-types.log。

7400范围／300变化项的3组局部样本，更新加查询均值1.975→0.297ms，3组校验和一致；三组P95分别3.171／3.276／2.605→0.381／0.480／0.557ms。脚本与摘要owned-index-bench.mjs／json留在上述本地目录；局部数据不代表整体FPS。

本批e1ac036、e484572及本项达到3/3，统一构建和原生验证开始。复用隔离工作区，仅纳入本批生产文件；检查Amazonia持续帧、Scene尺寸／旋转／隐藏、模型热更新选取、父变换、层级显隐、地图切换、多窗口和Stop，补充DotA场景持续采样，区分实际场景性能与完整脚本玩法。

### Unitypackage 导入批次：集成验证结论

实现范围为提交 9349e60、f1fb4aa、dcf9bd1、4ecf99b 及本次同任务收尾。导入器 1.4.0 按 Shader 和 6 个项目 HLSL 的原始字节签名选择适配器，相同内容更换 GUID 仍复用；修改或缺失任一已核验源码则降为近似。原包及 5 个变体均完成真实导入和无转换器重复导入校验，证据为 `tmp/docs-artifacts/unity-import-shader-signature/verification.json`。包外 URP 版本保持未核验，适配基线为本地参考工程 14.0.11。

收尾修复非循环连续发射在 duration 终点多生粒子、预览首次绘制丢失已推进时间及 HUD 根布局。预览脚本显式传递采样时间与重播代次，隐藏窗口或跳过中间显示帧也能清空和重播；世界空间粒子重播后重新捕获出生变换；残余步已显示粒子的出生矩阵保留至完整步提交，覆盖暂停父移动、倒退及 rate/Burst 混合发射。定向检查通过：导入 24、粒子定义 3、导入粒子运行时 17、视口时钟 2、粒子 GPU 2、前端导入及依赖 7；常规材质 13、Prefab 2、旧粒子 6、普通排序及材质管线状态各 1 通过。前端 production build、sample 实际 TypeScript 消费编译通过。原始日志保存在 `tmp/docs-artifacts/unitypackage/`。

最终 Windows 原生报告 `tmp/docs-artifacts/unity-import/native-1792812257761/report.json` 通过：真实指定包的路径分析/导入、资产刷新后复导、错误指纹和过期工程拒绝、定义资产引用、JSON 非法拒写/合法保存、Prefab 实例化、相机和背景、停止/重播及保存关闭重开。原生 readback 的首次播放对象数 40、清空 0、重播 38、3 秒结束 0；Shader 拒绝 0，Console 错误 0。截图中效果可见、HUD 无重叠。自有测试实例隐藏且正常退出，原用户 Editor 保持运行。系统文件选择器未执行；路径输入入口实际执行。

本次原生编译和链接完成，最终复制到被运行进程占用的 target/debug EXE 时失败；已从新链接的 deps 产物复制到独立 `tmp/docs-artifacts/unitypackage/native-bin-verified/mengine-editor-tauri.exe` 并完成上述 QA，SHA256 为 `7a37c652041512872de1ba5fe04516e3b18098fb618a0e8b2e7ef0d641e6a31a`。修复版播放复测报告为 `tmp/docs-artifacts/unity-import/native-1792812650675/report.json`，首次播放/清空/重播/结束对象数仍为 40/0/38/0，保存重开通过，错误 0；导入和 UI 检查复用前述完整报告。残余步出生回归证据为 `tmp/docs-artifacts/unitypackage/residual-birth-verification.md`。这是开发构建验收，正式 SDK/安装包的转换器资源分发尚未验收。

结果分列：**导入成功、播放通过、视觉对照待验收**。结构为 53 资源、15 Prefab 节点、11 粒子系统、4 模型和 9 运行材质，运行依赖已解析。相同相机、背景、Linear 处理及材质动画时间下，Unity 和 MEngine 均采样 0.1/0.3/0.6/1/1.5/3 秒；MEngine 绘制数为 13/17/19/28/10/0。0.6 秒所有粒子系统计数与 Unity 一致，精确寿命端点采用明确浮点容差；部分帧仍有粒子分布、环形纹理和消散外观差异，不能判为视觉还原通过。无雾、无曝光后处理；不保证与 Unity 相同随机序列。对照位于 `tmp/docs-artifacts/unitypackage/unity-reference/`、`mengine-reference-complete/`，逐系统计数位于 `particle-count-comparison.tsv`。

可直接打开 `samples/unity-package-preview/LocalPreview/project.json` 实验本次导入；其中专有美术资产和 SourceAssets 仅保留本地。长期维护的空 sample、导入工具及说明纳入提交。本批集成执行完成，剩余视觉差异和正式分发验收保持待测，不计作通过。

### 第八十三至八十五阶段集成结论

实现e1ac036、e484572、2c0cae6已推送；固定层级激活、包围盒来源、空间索引／平面检查各自局部收益及必要检查见上述记录。隔离验证de5eacf只复制本批5份生产文件，前端／TypeScript与原生Release构建通过；EXE SHA256 2fc9a3fdda01da25a45725b67f65466171e8126c0e87cadcd0c03cc115f9e5bb。全部以下最终报告使用该生产版本，不包含临时诊断插桩或并发Unity导入变更。

B001/spatial-picking-1792811986575.json通过、0error、正常退出：模型热替换、父节点移动、原点在相机后而网格可见时的真实画布选取。B001/map-session-1792812060449.json通过、0error、正常退出：持续相机变化16帧，隐藏Scene原生／浏览器均0，恢复37帧；实际分隔条尺寸变化、原始特效修改／恢复、父变换、步进／三层动画、层级选择／显隐／双击／Space、地图重载及Stop作者数据恢复通过。单Game10秒采样的最近240个原生间隔均值16.721ms（59.80FPS）、P95 26.5ms，浏览器平均paint2.07ms。

多窗口初测1792812163907及1792812355572未通过：固定等待后独立Game没有新原生样本，浏览器回退仍绘制；不能计为通过。只读复核与定向诊断未确认生产根因，关闭缓冲池复用仍复现；诊断构建及失败记录保留在本地产物。QA现在清空重开前采样，等待当前地图的真实原生帧后再计时，最多30秒，并记录整个准备等待；失败时保留独立Game的语义状态与窗口截图。临时插桩已从隔离源码移除。

最终B001/map-session-1792813730795.json功能整体通过、0error、正常退出，覆盖Inspector双向编辑、独立Game重开、版本追赶、Pause／Step／独立快捷键、Stop、undo／redo和回停靠。采样前准备等待16.812秒，因此独立窗口首帧停顿仍列待修，不能用这次功能通过认定启动性能正常。随后5秒样本Scene26.87／Game33.46FPS，平均间隔37.21／29.88ms，P95 116.0／72.5ms；浏览器平均paint13.52／2.85ms，原生render19.74／24.18ms。不同短时样本波动明显，本批仅确认局部准备成本减少，未证明整体稳定满帧或多窗口FPS提升。

真实DotA_v6.83d.w3x的缓存菜单与持续运行报告B001/arbitrary-map-1792813844205.json通过、0error、正常退出，14437实体，缓存进入2.652秒。新--profile-map在Game／Scene分别预热1秒后记录5秒无Agent轮询窗口：Game最近240个原生间隔均值17.091ms（58.51FPS）、P95 23.7ms、浏览器paint3.13ms；Scene143个间隔均值34.757ms（28.77FPS）、P95 57.5ms、paint17.71ms。Scene为距离150的全图视角，含选中Camera的预览，浏览器drawItems10723；图像确认实际地图和原始模型呈现。此结果不代表完整JASS／DotA玩法已接入。

本批必要功能集成完成。继续待办：独立Game重开后首帧约17秒等待的原生／共享交付阶段定位，多窗口持续帧率，DotA全图Scene绘制与相机预览成本，长期内存与真实输入延迟。QA窗口均正常退出，WebView缓存EPERM保留；用户编辑器未关闭。日志／图片／JSON位于tmp/docs-artifacts/editor-performance-risk/及testing-batches/B001，没有提交原始产物。

### 第八十六阶段／新批次任务1/3：原生Game首帧期间避免重复网格准备

桌面Game尚未得到原生图像、且原生渲染尚未报告失败时，不再建立浏览器世界网格条目、计算模型包围盒和启动网格预览加载；Canvas UI与原生请求调度继续运行。已有完整图像仍使用原生路径；原生失败后恢复浏览器网格回退，浏览器平台与Scene保持现有流程。

变更Viewport及nativeGamePending.test。8项首帧／包围盒定向检查、TypeScript通过：待原生图像时不读取网格来源，原生失败与浏览器Game仍绘制，Scene不受影响，完成帧保留Spine浏览器覆盖。日志tmp/docs-artifacts/editor-performance-risk/game-pending-tests.log、game-pending-types.log。

独立Game重开停顿的阶段探针已运行，报告B001/map-session-1792814341838.json。该次采样准备等待7.531秒；部分原生重开请求提交／回读／交付在几十毫秒完成，首轮提交约0.9秒，尚不足以确认全部等待的根因。诊断插桩仅在隔离工作区使用，不进入提交。此项减少明确存在的双路网格工作；不据此宣称约17秒等待已修复。

当前1/3。因已有独立窗口首帧停顿，按已知故障最小复现例外及时执行相同重开路径的原生对照，仅测首帧、独立窗口原生连续帧与相关Stop，不重跑已通过的地图全套／导入／选取QA。更广集成仍累计三项后合并。

### 第八十六阶段已知故障定向验证

实现45c5372已推送；隔离验证0601e1c完成前端与原生Release构建，EXE SHA256 0dc7ddab11391c545a32def2f4496f634d3de4c88be7ea7e1ad6f9da18ce81a7。8项定向检查、TypeScript与独立只读调用链复核通过：Canvas UI独立于worldEntries布局和命中；浏览器Game、Scene、原生失败回退及已完成帧的Spine覆盖保留。

新版本B001/map-session-1792814953803.json与旧生产版本2c0cae6的B001/map-session-1792815055089.json均执行相同--detached-profile-only路径，0error、正常退出。新版本采样前额外等待319ms即有17个当前地图原生样本；旧版本额外等待6.401秒才有2个样本。等待统计起点在已有固定2.5秒窗口启动等候和内存采样之后，不是从点击重开的完整延迟。单组顺序对照会受缓存与系统负载影响，不作稳定启动保证。

新版本5秒多窗口样本Scene53.32／Game55.53FPS，平均间隔18.75／18.01ms，P95 32.3／29.1ms，浏览器paint7.75／2.21ms；旧版本50.28／51.30FPS，paint8.00／2.21ms。原生帧、窗口重开、版本追赶、Pause／Step／快捷键、Stop与后续undo／redo通过，未重复执行本批无关的地图导入或资源选取测试。

此项确认减少首帧期间的重复浏览器网格准备，局部对照等待改善。阶段探针还观察到首次Game renderer初始化约8秒、过期运行修订回退等独立成本；本次未证明所有约17秒等待都由重复准备造成。冷初始化、过期快照回退和跨窗口交付仍保留待定位项，多窗口稳定60FPS未达成。原始诊断日志部分并发输出行交错，仅使用完整关联记录；临时前后端探针已移除，未进入生产提交。当前批次仍1/3，其余集成按三项合并。

### 第八十七阶段／新批次任务2/3：Game过期运行版本的有界重试

Game复用Scene的运行版本过期策略：Play期间前两次过期请求释放槽位并等待16ms后重取当前世界，不立即构造和上传旧版本完整快照；持续过期仍回退到该请求拥有的精确快照。暂停及显式截图保持精确回退；工程、session或请求代次失效时不再准备快照。成功发布后清空重试预算，Profiler记录本次累计延后次数。

变更Viewport、nativeGameCompletionScheduling及nativeViewportRequests测试。54项定向请求／传输／Game调度检查与TypeScript通过，覆盖瞬时／持续过期、暂停、截图冻结、失效所有权、并发容量、乱序完成、原生错误与精确快照。测试夹具补齐当前可见性上下文，Scene所有权断言同步当前presentation key及相机分支。日志tmp/docs-artifacts/editor-performance-risk/game-revision-tests.log和game-revision-types.log。

当前45c5372及本项为2/3。原生构建及多窗口Play／Pause／Step／Stop、重开、原生版本追赶和截图一致性待第三项后合并验证；尚无本项原生帧率或启动延迟结论。持续失配仍可能上传完整地图，保留快照回退是有界重试的保底行为。

### 第八十八阶段／新批次任务3/3：视口绘制条目直接收集

可见实体直接写入绘制条目数组，避免每个候选创建临时数组再flatMap合并及冗余filter。MeshRenderer实体跳过不影响其可见性／编辑器标记的灯光名称和碰撞体分类；保留投影、3D／2D／编辑器排序、特效独立条目和偏心网格选取候选。

变更Viewport及viewportDrawPreparation测试。4项实际代码块定向检查与TypeScript通过，覆盖投影外原点的网格、相机／灯光／碰撞体／Tilemap、不同图层的trail／particle／Spine、缺少Game相机及原生Game覆盖。10723候选、10745条目的3组交替先后局部样本，每组40次预热与160次测量，包含排序的准备均值2.537→1.665ms；三组P95为3.053／2.833／3.335→2.107／1.895／2.370ms。旧新实际代码结果逐项一致，所有样本校验和相同。日志和脚本位于tmp/docs-artifacts/editor-performance-risk/draw-preparation-*；局部收益不直接代表整个视口FPS。

本批45c5372、dbd6726及本项达到3/3，统一隔离生产构建及原生验证。范围合并为多窗口重开与版本追赶、Play／Pause／Step／Stop、原生截图、偏心网格／父变换／资源热替换选取，并复测实际DotA全图Scene持续采样。复用已经通过且不受改动影响的导入、地图菜单和层级功能结果。

### 第八十六至八十八阶段合并验证

实现45c5372、dbd6726、db6e418均已提交推送。102项相关定向检查通过；隔离验证43f49c8以0601e1c为基础，只接入后两项生产Viewport差异，前端与原生Release构建通过。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-db6e418/mengine-editor-tauri.exe，SHA256 100de6ddd608d231cfe363f96959fe39ce8e407a52953f32cb11786e397d88ab。未纳入共享工作区并行Unity导入／粒子改动，不代表整个共享HEAD的完整构建。

同一EXE的三份报告全部通过、0控制台error、正常退出：B001/spatial-picking-1792816005183.json覆盖模型热更新、父变换及原点在相机后方的可见网格选取；map-session-1792816039577.json覆盖独立Game重开与版本追赶、多窗口Scene／Game、Pause／Step／快捷键／截图、Stop、后续undo／redo及回停靠；arbitrary-map-1792816112092.json使用实际DotA_v6.83d.w3x、14437实体，验证缓存加载及Game／Scene持续原生采样。选取、Game和Scene图像已检查。

多窗口采样前额外等待318ms有18个当前地图Game原生样本，统计仍在固定2.5秒启动等候和内存采样之后。5秒样本最近240个原生间隔：Scene18.751ms／53.33FPS、P95 34.8ms；Game17.817ms／56.13FPS、P95 28.2ms。浏览器paint均值7.61／2.25ms；前一生产样本53.32／55.53FPS、paint7.75／2.21ms。此轮未出现初测约17秒等待，但不证明全部冷初始化停顿已消除。保留的Game稳定窗口没有过期延后或完整快照回退，不能从该窗口单独估算重试改动收益；其边界由定向测试覆盖。

DotA缓存进入2.271秒；Game5秒采样最近240个原生间隔16.742ms／59.73FPS、P95 22.2ms、浏览器paint3.00ms；全图Scene151个间隔32.925ms／30.37FPS、P95 55.1ms、paint16.74ms，drawItems10723，仍显示选中Camera预览。此前样本Game58.51／Scene28.77FPS、paint3.13／17.71ms；顺序短样本受缓存与系统负载影响，不将所有FPS差异归因于本批优化。

本批相关集成完成，未重跑无关的全库、地图转换或层级测试。用户编辑器未关闭；QA编辑器正常退出，WebView缓存因EPERM保留。原始证据在tmp/docs-artifacts/testing-batches/B001/及editor-performance-risk/draw-batch-*。继续待办：多窗口稳定60FPS、DotA全图Scene和Camera预览成本、首次renderer冷初始化、长期内存与真实输入延迟；LOD及完整DotA JASS玩法仍未实现。

### 第八十九阶段／新批次任务1/3：不透明Scene图像下的覆盖绘制省略

原生Scene原始帧附带opaquePixels：逐个检查最终RGBA的alpha，仅完整图像全部为255时置true。检查只用于Scene主视图，Game、相机预览及PNG截图不扫描；超过16MiB的图像保守置false以限制CPU开销。前端把标记与实际接受的原生Scene图像一起保存，true时省略随后被整幅原生图像覆盖的浏览器背景／初次网格及空节点圆点，命中区位置和顺序保留。透明像素、缺少标记、超预算图像及浏览器回退保留完整绘制。

变更native_viewport_transport、Tauri响应、nativeViewportFrame、Viewport和对应测试。17项前端帧／背景／节点命中定向检查、TypeScript通过；从生产源码提取实际Rust检查函数和其单测，rustc优化测试1/1通过。覆盖任一位置的半透明alpha、不完整／空RGBA、扫描预算、严格布尔及旧帧、图像覆盖时仍可选取。扫描局部均值850×507为0.106ms、1280×720为0.228ms；4096×4096跳过检查，不增加整幅alpha扫描。证据tmp/docs-artifacts/editor-performance-risk/scene-underlay-*及scene-opacity-*。

改动前临时分段诊断arbitrary-map-1792816702380得到23个DotA全图样本，浏览器paint均值16.674ms：请求0.357、背景0.835、世界准备1.765、空间索引2.674、绘制条目3.426、世界绘制4.361、原生合成0.243、辅助层0.526、UI2.365、收尾0.030ms。首次采集因console查询limit400超上限而失败，修正为300后完成；QA均正常退出。临时插桩已从隔离源码移除，脚本及原始日志留在tmp/docs-artifacts，未进入提交。

当前1/3，Tauri完整编译及同一生产版本上的不透明／透明Scene、选取、尺寸变化、Game／相机预览、多窗口和DotA持续帧率待第三项合并验证。本项尚无生产FPS结论。继续优先优化实际绘制条目和原生网格命中准备；不重跑无关地图导入和全库检查。

### 第九十阶段／新批次任务2/3：不透明Scene按需准备整批命中数据

不透明原生Scene每帧只为选中对象准备辅助绘制条目，不再为整幅视图的浏览器覆盖层逐实体投影、排序和重放绘制。普通对象点击通过UI／Gizmo优先判断后，才用该显示帧的实体、相机、资源及原顺序生成完整命中候选；使用独立1×1画布复用几何命中算法，结果只缓存到当前绘制所有者。候选位于后绘制的辅助层命中之前，保持等距离时的既有选择顺序。透明帧、浏览器和Game仍立即绘制。

Spine在不透明Scene的可见覆盖层推进动画，命中重放跳过Spine绘制；透明路径保留原推进位置。两条路径每次只推进一次。空间索引、UI、相机／灯光标记、选中碰撞体与操控柄仍每帧更新。Profiler的浏览器drawItems反映现在实际准备的选中辅助条目；原生对象数量继续读取native counts，不把drawItems减少解读为地图对象丢失。

变更Viewport、nativeSceneHitCollection及现有绘制／命中测试。23项针对性检查、TypeScript通过：整批准备在点击前为0、同一所有者只准备一次、替换及失败后重试、独立画布状态恢复、UI／Gizmo优先、等距顺序、不可选对象、旧帧相机／尺寸、模型加载／热替换、镜像与近裁剪，以及Spine推进一致性。日志tmp/docs-artifacts/editor-performance-risk/deferred-scene-hits-tests.log与deferred-scene-hits-types.log。

当前28c3aa0及本项为2/3。生产原生构建与不透明／透明Scene、空节点／模型／碰撞体点击、资源热更新、首次点击耗时、Spine、截图、多窗口及实际DotA持续帧率待第三项合并。首次普通对象点击承担此前每帧准备的工作，实际输入延迟尚未验证；不将定向算法检查或候选减少直接作为原生性能验收。

### 第九十一阶段／新批次任务3/3：多Canvas Scene共享布局与所属索引

layoutUiScene3D每次调用只生成一次屏幕布局，按当前Canvas所属关系分组，避免每个Canvas重新布局全体UI并遍历全部结果。分组在第一个需要屏幕布局的Canvas上延迟建立，WorldSpace／禁用根不触发布局；跨调用不复用，文字、父子关系、激活、相机、视口及选择变化均由本次输入决定。保持各Canvas内条目顺序、遮罩与嵌套根规则。

变更uiLayout及uiMultiCanvasLayout测试。7项多Canvas／大场景定向检查、TypeScript通过，覆盖共享提供的布局仅访问一次、WorldSpace与禁用根、指定相机、遮罩、嵌套Canvas、未知所属条目及动态输入。4Canvas／1204实体，3组交替先后的局部样本，每组8次预热及35次测量，Scene UI布局均值8.881→4.976ms；三组P95为12.362／11.956／10.127→7.860／5.794／6.733ms。完整输出和校验和一致，另16组输入变更逐项与旧实现相同。证据tmp/docs-artifacts/editor-performance-risk/multi-canvas-layout-*，只证明该布局路径的成本，不等同于DotA或整帧FPS。

本批28c3aa0、62f620c及本项达到3/3，开始统一隔离生产构建与相关原生集成。需验证原始帧opacity标记、透明回退、延后命中与模型热更新／父变换／偏心网格、Spine、多窗口、Canvas与截图，并复测DotA全图持续帧率及点击耗时；复用不受影响的地图转换和层级验证。

### 第八十九至九十一阶段合并验证

实现28c3aa0、62f620c、631bc90已提交推送。143项相关前端定向检查通过，隔离d8c45ee只接入本批5份生产文件差异，前端与Tauri Release构建通过；此前1项实际Rust opacity函数测试通过。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-631bc90/mengine-editor-tauri.exe，SHA256 f08cacc4058596f5f1eb1d605d5714e13ae455c4fd64fb41f59578e78fdfaa5b，不包含共享工作区并行Unity导入改动。

同一EXE四份报告均通过、0控制台error、正常退出。B001/spatial-picking-1792818795004.json覆盖模型热替换、父变换、原点在相机后的可见网格，以及alpha1→0→1切换后选取。真实Scene原生帧有4／3／3个样本，浏览器drawItems分别0／1／0，证明不透明省略与透明即时路径实际触发。--opacity-cases记录自动化UI动作及selection查询的往返耗时，成功动作约72～113ms；含UI与IPC，不等同于纯浏览器事件或物理输入延迟，初次资源热替换时存在重试，不能宣称首次点击无等待。

B001/spatial-picking-1792819157144.json由--spine-only创建独立官方Spineboy资产夹具，3张间隔350ms的动画帧各不相同，playing=false后画面相同，通过普通对象点击及恢复选择后仍完全相同。浏览器drawItems0、spineSkeletons1，确认不透明Scene的动画覆盖及延后命中不会重复推进；只验证该行为，不代表Spine所有附件的视觉还原验收。

B001/map-session-1792819200641.json通过多窗口Scene／Game、Game重开与版本追赶、截图、Pause／Step／快捷键、Stop、undo／redo及回停靠。采样前额外等待324ms有19个当前Game原生帧，起点仍在已有固定启动等候及内存采样之后。5秒样本Scene51.57／Game55.44FPS、浏览器paint7.77／2.22ms；Scene drawItems707，未触发整幅不透明省略。

B001/arbitrary-map-1792818854152.json通过实际DotA14437实体缓存与5秒持续采样，缓存进入2.288秒。Game59.85FPS／paint2.94ms；全图Scene31.63FPS／paint15.87ms、drawItems10723。该Scene仍有非完全不透明的原生像素，保持完整浏览器路径，本批不透明优化未覆盖它，不能用单次顺序样本的FPS变化证明该分支收益。Game原始PNG921600像素中211379个alpha<255；下一步需要核对原生材质输出和混合，不能直接将这些像素标为不透明来启用省略。

本批功能集成完成；仍未达到DotA全图或多窗口稳定60FPS。真实大地图首次点击、物理输入延迟、长时间内存和完整视觉还原仍待验收。临时产物留在tmp/docs-artifacts；QA编辑器正常退出，WebView缓存EPERM保留，用户编辑器未关闭。脚本新增检查仅属于本批验证，不另计任务。

### 第九十二阶段／新批次任务1/3：材质覆盖alpha与Multiply混合

RHI不透明材质忽略最终颜色的透明度写入：镂空仍按原始alpha裁剪，通过裁剪的片元写alpha1。透明材质继续保留shader输出alpha；预乘、普通透明及加法混合维持原规则。Multiply的alpha采用源覆盖公式，避免半透明源叠在不透明背景时降低背景alpha。复用对象uniform的保留分量传递覆盖规则，不改变绑定布局、阴影裁剪、RGB乘法公式或深度策略。

新增真实GPU单测覆盖透明／不透明清屏下的opaque-lit、opaque-unlit、镂空保留／丢弃、Alpha、Premultiplied、Additive、Multiply共16种情况，并检查未覆盖区域alpha。修复前实际输出存在8处错误：opaque和保留的镂空alpha128；Multiply在透明背景为64、不透明背景为191。修复后16种输出全部符合覆盖规则，GPU验证错误为0；透明清屏及实际透明源仍为0／128，不会将所有图像强制不透明。

GPU测试1/1、uniform角色测试1/1及forward shader检查2/2通过，日志tmp/docs-artifacts/editor-performance-risk/material-alpha-before-test.log、material-alpha-after-test.log、material-alpha-uniform-test.log、material-alpha-shader-tests.log。此项尚未证明实际DotA全部半透明像素均源于这两处错误。

当前新批次1/3。因已有实际DotA alpha异常及不透明省略无法触发的复现，按已知故障例外立即构建该RHI修复，并只检查同一地图的原始PNG alpha、Scene路径、持续采样和实际大地图对象点击，不重复已通过的全批选取、Spine或地图转换。其余集成按三项合并。

### 第九十二阶段已知故障定向验证

096b624已推送；隔离cb40895只在上一集成d8c45ee上接入本项renderer差异，原生Release构建通过。前端资源与上一集成一致，未重复构建。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-096b624/mengine-editor-tauri.exe，SHA256 a4fa72fe3e1126f897e00d53fc999af9970ab65f4179f009c29d392c1c226d66。

实际DotA报告B001/arbitrary-map-1792819809985.json通过、14437实体、0控制台error、正常退出，缓存进入2.313秒。Game原始PNG921600像素全部alpha255；此前相同场景有211379个非不透明像素。Scene浏览器drawItems由10723变为选中Camera辅助条目1，原生仍有5376个渲染对象、5342个可见／提交对象，图像确认地图与模型正常呈现。不透明按需准备现在实际覆盖该地图。

同一路径5秒样本：Game最近240个原生间隔约59.08FPS、paint3.11ms；全图Scene208个间隔均值23.974ms／41.71FPS、P95 42.5ms、paint10.41ms。上一生产样本31.63FPS／paint15.87ms；这是一次顺序本地对照，保留缓存和系统负载波动限制，不代表稳定60FPS。Scene原生render均值22.40ms，最新callTree场景编译7.492ms、backend11.468ms、资源同步1.165ms，后续优化继续以原生与浏览器剩余成本为依据。

QA新增--pick-map：全图Scene清空选择后连续3次中心点击均选中导入实体4294981705，UI动作与selection RPC往返171.32／153.04／149.72ms。统计从动作命令前到selection返回，未包含预热、截图和selector查询；不作为物理输入或纯JS处理时间。该检查直接覆盖实际大地图延后命中路径，未重跑无关导入、完整选取或Spine测试。

本项定向故障验证完成，当前批次仍1/3。多窗口最新RHI版本、长期内存、物理输入延迟、LOD和完整JASS玩法仍待后续验证或实现。原始图像／JSON／日志仅在tmp/docs-artifacts，QA退出后保留被WebView占用的缓存，未关闭用户编辑器。

### 第九十三阶段／新批次任务2/3：同次提交共享材质准备

RHI按本次提交中SharedRenderMaterial的源身份准备一次材质，未共享源直接准备；每个对象继续使用独立uniform槽位，阴影、粒子和世界绘制通过映射取得对应材质。复用只存在于一次提交内，源Arc在该期间保持存活，纹理上传、shader变化及写时复制的对象覆盖在下一次提交重新准备。

变更renderer及material_submission_tests。3项真实GPU定向检查通过，覆盖共享绑定、资源刷新及新增64对象／8源的逐像素对照：共享准备64→8、单对象写时复制后9、独立材质64；开启阴影并校验纹理缺失后上传。最终生产cargo check -p mengine-rhi --release --lib通过。手动局部GPU基准4096对象／128源，12轮交替先后、排除2轮预热，每模式10组且每组4帧，96帧像素完全一致；材质准备CPU均值1.014100→0.084892ms、中位1.018150→0.084050ms、P95 1.119000→0.101900ms。只衡量该准备阶段，不作为真实地图FPS。

日志tmp/docs-artifacts/editor-performance-risk/shared-material-preparation-{tests,bench,final-check}.log、shared-material-bindings-tests.log及shared-material-resources-tests.log。当前096b624与本项为2/3；下一项独立性能任务完成后统一原生构建与实际DotA／多窗口验证，真实地图材质数量、帧率和完整集成尚待确认。

### 第九十四阶段／新批次任务3/3：复用稳定世界绘制指令

RHI在同一绘制列表再次出现时编译forward render bundle，后续精确匹配GPU pipeline／bind group／顶点与索引buffer句柄、index数量、uniform偏移及绘制顺序后复用。相机、灯光、对象uniform和顶点内容仍照常上传；透明顺序、资源替换和uniform扩容改变匹配输入。阴影保留原路径，包含原生粒子或不足64／超过32768候选的列表直接编码。缓存最多4份、累计32768绘制条目，超过8次提交未使用的记录释放；第一次出现只登记，不编译未复用的bundle。

变更renderer、world_bundles及material_submission_tests。新增真实GPU逐像素检查通过，覆盖opaque／透明／加法／镂空／自定义shader、相机和透明顺序、纹理缺失后上传／替换／删除、shader错误与恢复、网格buffer及index数量替换／删除、同句柄顶点更新、uniform扩容、视口尺寸、阴影、环境贴图替换／移除、粒子回退及空帧后的缓存释放。4096对象、12轮交替且排除2轮预热，每模式10组4帧，96帧像素一致；世界编码CPU均值3.097237→1.905038ms、中位3.104275→1.917550ms、P95 3.175600→1.972150ms。仅为局部CPU样本，真实地图FPS待验证。生产cargo check通过；日志tmp/docs-artifacts/editor-performance-risk/world-bundles-{tests,bench,check}.log。

当前096b624、d2cbff9与本项达到3/3。统一隔离生产构建，合并验证实际DotA缓存进入、Game／全图Scene持续采样与选取，以及多窗口重开／Pause／Step／Stop／截图；复用不受影响的导入、层级和Spine证据。稳定60FPS、完整JASS玩法和LOD仍未完成，不将指令缓存描述为几何数量减少。

### 第九十二至九十四阶段合并原生验证

实现096b624、d2cbff9、ee9a120已提交推送。主工作区材质提交GPU模块4项通过、4项手动基准默认忽略；两份基准已分别手动通过。复用第九十二阶段16种alpha组合结果。隔离31903e3基于cb40895接入本批材质复用和forward bundle，world_bundles与主提交逐字一致；隔离基线没有并行粒子字段／renderer，因此不含对应guard和粒子测试块，主工作区GPU测试已覆盖该回退。原生Release构建通过，前端未改，复用上一验收产物。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-ee9a120/mengine-editor-tauri.exe，SHA256 d69a43e064e10b299902c2e149d098c38d235ac45f5a4463428c76e78498baf0。此结论不代表包含并行Unity／粒子导入的整个共享HEAD原生构建验收。

同一EXE的两份真实报告全部通过、0控制台error、QA正常退出。B001/arbitrary-map-1792824175375.json使用实际DotA_v6.83d.w3x匹配缓存，14437实体、缓存进入2.299秒，验证进度条、返回、Game／全图Scene连续采样及三次地图点击；均选中4294981705，UI动作及selection RPC往返169.87／144.44／138.73ms，不等于物理输入延迟。全图仍5376对象／5342提交，浏览器drawItems1为Camera辅助条目，Game和Scene图像已检查。

DotA的5秒窗口，Game最近240间隔16.952ms／58.99FPS、paint3.09ms；Scene210间隔23.757ms／42.09FPS、P95 40.1ms、paint10.20ms。此前单次样本为59.08／41.71FPS、paint3.11／10.41ms，整帧差异很小，不能据此宣称明显或稳定FPS提升。最新单帧材质准备1.1415→0.1298ms、世界编码4.7619→4.2599ms、backend11.4682→10.2222ms；同时编译7.4921→8.9227ms、GPU回读等待3.4812→3.7021ms。这些是各自窗口最后一帧的分段值，不是阶段均值。Scene原生render窗口均值22.398→22.013ms；下一步仍需降低实际场景编译／绘制与回读成本。

B001/map-session-1792824239313.json覆盖7434实体、多窗口Game重开与版本追赶、Scene／Game持续采样、Pause／Step／快捷键、两窗口截图、Stop、编辑及undo／redo／回停靠。采样前额外等待324ms有18个当前Game原生样本，起点在固定启动等候与内存采样之后。5秒窗口最近240间隔Scene54.44／Game55.59FPS、paint7.00／2.19ms；前一多窗口样本51.57／55.44FPS在alpha修复之前，不能单独归因为指令缓存。两窗口均未达到稳定60FPS。

本批相关集成完成，未重跑无关导入／层级／Spine全套；LOD、完整JASS玩法、长期内存和物理输入延迟仍待后续工作。原始日志、报告与图像仅在tmp/docs-artifacts，QA编辑器正常退出，WebView的EPERM缓存保留，用户编辑器未关闭。

### 第九十五阶段／新批次任务1/3：按实体修订复用网格绘制输入

FrameMeshInputs由每个编辑器视口／独立运行器持有，使用World进程内身份、完整Entity句柄及可信实体修订复用网格路径、投影后的材质和阴影标志；每次提取仍读取当前层级矩阵与遍历顺序。自定义Any视图没有可信修订，逐次读取。材质源在本次实际使用时通过原RuntimeMaterialCache轮询一次，源Arc变化重新应用属性覆盖，保留材质／shader热更新；不再使用的实体及材质源在提取结束释放，源索引重排同步更新存活输入。复制后的RenderObject可独立由动画、billboard及视图处理修改。

变更Core修订查询、runtime FrameCompiler／FrameMeshInputs及测试、runtime主循环、EditorViewportRenderer和CPU诊断示例。所有FrameCompiler构造点已补齐缓存参数；主视图缓存收集的实体顺序继续供嵌入SceneView使用，UI-only视图保留原提取路径。benchmark_frame_compile新增--uncached-mesh-inputs对照开关。

11项runtime网格／共享视图定向检查及1项Core修订查询检查通过，另11项手动基准默认忽略。覆盖父变换不改子实体修订、激活／失活、MeshRenderer／PbrMaterial／属性覆盖编辑、遍历顺序、删除／槽位复用、World更换、来源清理、自定义Any原地切换、材质改写／缺失及旧帧材质独立性。cargo check -p mengine-editor-host -p mengine-runtime --release --all-targets通过，包含宿主、独立运行器及示例的构造点。

实际DotA保留工程的局部Release对照，5376绘制对象、139个材质源，10轮交替先后、排除2轮预热，每模式8组且每组20次提取，每轮结束逐项比较完整RenderObject输出。静态提取均值4.723225→1.775136ms；每次修改200个Transform的提取均值5.798501→2.340243ms。此处只计网格输入提取，层级构建、脚本、GPU和IPC不在计时内，不直接外推原生FPS。日志tmp/docs-artifacts/editor-performance-risk/mesh-inputs-{dota-bench,final-tests,core-tests,integration-check}.log。

当前新批次1/3，Tauri原生构建、DotA与多窗口持续FPS、缓存驻留内存、模型／材质热更新、Scene父变换与Stop后重开／场景切换待第三项后统一验证。真实编辑器收益、稳定60FPS、LOD和完整JASS玩法尚未完成；本项不触发无关全库及地图遍历。

### 第九十六阶段／新批次任务2/3：世界图元使用紧凑排序键

世界图元排序先检查输入是否有序；需要排序时缓存种类、2D图层序、sorting_order和与f32::total_cmp一致的深度键，由标准库稳定排序键及置换图元。3D仍只按深度，2D仍先图层再sorting_order再深度，同值保持原输入顺序。图层序每个条目计算一次，避免比较中重复查找及反复移动568字节的完整WorldPrimitive。

变更sorting及world_sort_tests。4项定向检查通过，覆盖旧排序逐项对照、空／单条目、3D／2D／混合、正序／倒序、稳定同值、未知及大小写图层、i32边界、正负零、无穷、正负NaN及payload；生产cargo check -p mengine-runtime --release --lib通过。

局部Release基准使用实际DotA资源显式采样1秒后的2521图元，另测同一数据正序／倒序和4096多图层条目；12轮交替先后，排除2轮预热，每模式10组，每组20次排序，复制不计入计时。完整图元输出与旧排序一致。排序均值：实际DotA0.834955→0.173579ms，已排序0.020809→0.011823ms，倒序0.866816→0.145654ms，多图层5.280150→0.512108ms。只衡量排序CPU，不能外推实际FPS；日志tmp/docs-artifacts/editor-performance-risk/world-sort-{tests,bench,check}.log。

当前50fc516及本项为2/3。第三项后统一生产构建并验证DotA／多窗口、透明特效与2D图层、模型／材质热更新、父变换、Stop／重开与场景切换；缓存驻留内存和真实FPS仍待确认。

### 第九十七阶段／新批次任务3/3：特效图元直接使用最终批次键

UiPrimitive提供solid_with_key，原solid继续使用原默认键。采样特效按最终材质、纹理、混合、深度与stencil信息构造图元，避免创建随后立即替换的默认资源名；颜色、UV、裁剪角点、模型粒子shader顶点数据、alpha裁剪和Multiply预乘规则保持原值。对照开关只存在于cfg(test)线程局部状态，不改变生产配置或协议。

6项采样特效检查通过，覆盖原版Multiply透明度、模型粒子层／年龄／UV／缩放、暂停／seek／热更新／失活、共享资源独立播放、材质参数及相机变换。原solid默认UV检查通过。实际DotA资源显式采样1秒后2521图元，完整SampledEffectWorld.collect的12轮交替对照、排除2轮预热，每模式10组20次收集，每组末尾完整图元与灯光输出一致；均值1.197697→1.033828ms，中位1.196420→1.032380ms。只计CPU收集，包含资源检查，不含GPU／IPC，不直接外推FPS。日志tmp/docs-artifacts/editor-performance-risk/effect-keys-{tests,bench,rhi-test}.log。

本批50fc516、0eb7a3a及本项达到3/3。统一构建当前分支前端与原生Release，验证实际DotA／多窗口持续采样、模型／材质热更新、Scene父变换与选取、Stop／重开／场景切换；复用不受影响的地图转换、层级和Spine结果。真实FPS与进程内存、稳定60FPS和LOD仍待确认。

### 第九十五至九十七阶段合并原生验证

实现50fc516、0eb7a3a、6aa764b已提交推送。累计23项相关定向检查通过，3份手动局部对照完成。当前主工作区前端TypeScript／Vite及Tauri Release构建通过；此次包含当前分支的Unity／粒子集成源码，未使用旧隔离工作区。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-6aa764b/mengine-editor-tauri.exe，SHA256 274c02def166d1478b1308a655c813e56f9d47db4a531fabe4f6abfd47802f8a；receipt.json记录前端入口摘要及源码范围。构建仅有已有world_from_snapshot未使用警告；这不等同于所有并行功能均已运行验收。

同一EXE的三份原生报告全部通过、0控制台error、QA正常退出。B001/spatial-picking-1792826667371.json验证模型文件热更新后原生像素与选取同步、父变换、原点在相机后的可见网格，以及opaque→transparent→opaque切换后的当前几何选取；热更新／父变换图像已检查。该路径确认网格输入复用仍允许资源与层级变化生效。

B001/arbitrary-map-1792826765617.json使用实际DotA_v6.83d.w3x匹配缓存，14437实体，缓存进入2.595秒；通过进度条／返回、Game及全图Scene持续采样和3次点击。Game的最近240个原生间隔均值16.665ms／60.00FPS、P95 22.4ms、浏览器paint3.53ms；全图Scene间隔均值22.994ms／43.49FPS、P95 40.3ms、paint10.39ms。原生仍5376对象／5342提交，图像已检查。3次点击均选择4294981705，UI动作及selection RPC往返169.26／157.02／141.73ms，不是物理输入延迟。

上一生产样本为Game58.99／Scene42.09FPS；Scene原生render窗口均值22.013→18.669ms，Game16.632→12.554ms，编译路径的成本实际下降。当前Scene最后一帧编译5.120ms、网格提取1.838ms、特效与排序0.447ms，backend10.163ms，其中世界编码4.517ms、GPU回读等待3.455ms；分段是最后一帧而非均值。前一EXE来自不含并行粒子路径的隔离基线，不能将所有差异严格归因于本批，也不能用单次短窗口宣称全图或Game稳定60FPS。没有新LOD或可见几何省略。

B001/map-session-1792826856467.json覆盖7434实体、多窗口重开／版本追赶、持续Scene／Game、Pause／Step／快捷键／截图、Stop、编辑、undo／redo及回停靠。采样前额外等待318ms有17个当前Game样本，起点在已有固定启动等候与内存采样之后。最近240间隔Scene53.82／Game56.40FPS、paint7.11／2.05ms；上次54.44／55.59FPS。原生render均值Scene10.319→8.773ms、Game11.768→10.135ms，但展示帧率仍未稳定满帧。

该流程的编辑器与当前子进程PrivateBytes合计依次为4520.62／6372.90／6947.46／5690.37MiB（detach前／三窗口／重载后／Stop并停靠后）。此为短流程进程树指标，不是网格缓存独立占用；Stop后仍高于起点，不能证明长期内存无增长。网格输入与来源的逻辑释放由定向检查覆盖，长期驻留仍待调查。原始证据只保存在tmp/docs-artifacts；WebView退出后的EPERM缓存保留，用户编辑器未关闭。

本批相关集成完成，未重跑无关地图转换、完整层级或Spine验证。继续待办：全图Scene／多窗口稳定60FPS、原生绘制编码／GPU回读、浏览器Scene约10ms paint、长期内存与物理输入延迟、LOD和完整JASS／DotA玩法。

### 第九十八阶段／新批次任务1/3：不透明Scene按需更新空间索引

每个绘制帧先按原流程准备包围盒并查询模型预览，保留模型预热与热替换观察；该帧固定包围盒、相机平面及ownership组成独立候选读取器。完整八叉树更新／查询在实际需要整图候选时执行一次。不透明原生Scene直接按原实体顺序准备选中辅助条目，普通对象点击再取完整候选；透明Scene、浏览器及Game即时取候选。选中对象在原索引中属于null保守候选，因此按实体顺序直接取得的辅助条目与原查询后过滤顺序相同。多个显示所有者共享索引时，各自保留自己的候选结果；失败不缓存部分结果。

变更Viewport、viewportSpatial、已有bounds检查及新增viewportSpatialFrame检查。34项空间／包围盒／绘制／延后命中针对性检查、TypeScript通过，覆盖首次普通点击触发真实prepareDrawn默认候选、空结果缓存、失败重试、较旧相机／包围盒在新所有者查询后仍可使用、选中／特效保守性、透明／浏览器即时路径及Spine原有推进规则。

局部对照使用实际DotA作者场景的10746活动条目及48个裸路径GLB预览，包含包围盒准备，保留当前带fragment模型的原有路径。12轮交替先后、排除2轮预热，每模式10组120帧；完整候选和选中条目逐项一致，计时窗口校验和一致，预览查询两模式均207504次。均值：不点击的不透明帧0.951328→0.441996ms，每30帧点击一次0.959596→0.457785ms，透明帧0.888238→0.831181ms。不包含完整绘制、GPU或IPC，不能外推原生FPS。脚本与日志tmp/docs-artifacts/editor-performance-risk/lazy-spatial-*。

当前新批次1/3。第三项后统一原生构建与DotA全图点击／模型热替换／父变换／透明切换、多窗口和持续FPS验证；本次未重跑全套原生QA。稳定60FPS与长期内存仍待完成。


### 第九十九阶段／新批次任务2/3：使用已显示原生帧的网格选取

Scene原生渲染器在成功提交后捕获当前相机、可见网格顺序、最终世界矩阵及不可变位置／索引数据。姿态和billboard采用渲染时已采样的几何；浏览器不再为这些节点使用默认方块命中区域。Game、运行时和Camera Preview不启用额外几何留存。首次开启时重新同步已有GPU网格。

Tauri把镜像实体映射回源节点ID，随实际图像返回选取token。查询只读取该token对应快照，释放缓存锁后执行射线检测；支持锁定节点过滤及其后方网格。每窗口最多3帧、全局12帧，逻辑几何与对象预算256MiB，同一帧共享几何去重、不同帧保守重复计费；过大快照不发布token。项目、窗口、Play代次不匹配或token过期时查询失败，不替换成当前帧。窗口销毁／项目关闭清除留存。Profiler单列当前renderer的位置／索引长度；旧帧独占几何、分配器开销和完整进程内存不计入该项。

前端使用实际显示图像的letterbox坐标，UI／操作柄及原有Spine和辅助图标仍优先。异步网格点击立即发起查询、按手势顺序应用；双击等候选择结果再聚焦，过期查询不触发旧节点聚焦。外部UI操作、相机滚轮、项目变化与卸载取消旧查询。原生选取对应三角形表面，尚未按纹理alpha、shader裁剪逐像素判断；浏览器的姿态包围盒、选择框与聚焦范围仍有独立改进空间。

小范围验证：RHI 3项（含真实GPU像素／缓冲复用／旧几何和排序），宿主骨骼glTF 1项（先上传再启用、父节点偏移、姿态推进、外部bin热更新、旧显示帧），token隔离／淘汰1项、源ID重排／销毁／代际复用1项；前端19项及TypeScript通过。网格输入顺序复用3项及过滤镜像映射1项通过。原始日志为tmp/docs-artifacts/editor-performance-risk/native-picking-*.log。必要的Tauri库编译已通过；没有据此报告新FPS。

当前6283871及本项为2/3。第三项完成后统一生产构建，执行实际DotA_v6.83d.w3x的姿态节点／锁定过滤／连续选择／双击、热更新／父变换／透明切换、多窗口和Stop重开，记录选取快照开销、内存与Scene／Game持续FPS。既有稳定60FPS、长期驻留、LOD和完整JASS玩法继续待办。


### 第一百阶段／新批次任务3/3：关闭项目时释放原生视口资源

项目成功关闭后释放Game、Scene、Camera Preview、材质及Effekseer的renderer，清空四类快照镜像和原生选取留存。五个renderer槽之前只在切换不同project_root时替换，关闭项目仍保留GPU／CPU资源；同一路径重开也会继续复用旧槽。本项限定项目关闭生命周期，Play Stop仍保留当前项目的视口缓存。

请求在读取当前项目时记录视口项目代次，后台渲染持有只读租约；关闭项目等待在途工作结束后推进代次并释放资源。排队旧请求被拒绝，原生Scene token发布也检查租约，避免清理后旧请求重新填充缓存。锁顺序为项目读取→短代次读取，后台为代次租约→世界／renderer；关闭按项目→停止Play→独占代次→资源释放执行，后台不获取项目锁。

2项定向检查通过：在途工作与关闭竞态、已排队旧请求拒绝／新代次可重建、资源Arc释放，以及全部镜像修订和token清空。Tauri测试目标编译通过，地图QA脚本语法检查通过。qa-frost-map-import新增--project-reopen，在真实地图流程后采样关闭前／欢迎页／同路径重开后的进程树PrivateBytes并验证实体与原生Game图像。日志viewport-lifetime-test.log；尚未据此报告实际内存下降或FPS变化。

本批6283871、f212fab及本项达到3/3。接下来统一构建当前前端与Tauri Release，执行原生选取／热更新／透明切换、实际DotA与项目关闭重开、多窗口持续采样；复用不受影响的转换、层级和Spine结果。长时间驻留、LOD、稳定60FPS及完整JASS玩法仍待完成。


### 第九十八至一百阶段合并原生验证

实现6283871、f212fab、4bca411已提交推送。相关定向检查通过；当前分支前端TypeScript／Vite（3.14秒）及Tauri Release（1分21秒）构建通过，只有已有world_from_snapshot未使用警告。固定EXE为tmp/docs-artifacts/editor-performance-risk/build-4bca411/mengine-editor-tauri.exe，SHA256 34b35a468c9c8ec1d55600ecfbfa123978e8e819f4b76e131a774b9f8ad2bee7，receipt.json记录源码及前端摘要。

B001/spatial-picking-1792831338865.json的5项原生检查通过、0控制台error、正常退出。--pose-cases让生产Scene加载带动画根节点的#pose路径，验证文件热更新、父节点移动、原点在相机后的可见几何、姿态推进和锁定前方网格后选择后方对象；同时执行opaque→transparent→opaque选取。9次UI操作与selection RPC往返56.72～77.82ms，只是该小夹具下的合成操作往返，不是物理输入延迟。姿态图像已检查；骨骼／外部bin／旧帧版本由宿主定向回归覆盖。

B001/arbitrary-map-1792831389250.json使用实际DotA_v6.83d.w3x匹配缓存，14437实体，缓存进入2.291秒；进度、返回、持续Game／全图Scene和3次地图点击通过。最近240个Game间隔均值16.694ms、59.90FPS、P95 23.3ms，浏览器paint均值3.35ms；Scene233个间隔均值21.418ms、46.69FPS、P95 36.4ms、paint9.36ms。上一生产样本Scene43.49FPS／paint10.39ms；此次单次短窗口有改善，Game59.90与此前60.00接近，不能宣称稳定60或严格归因某一改动。原生仍5376对象／5342提交，没有新增LOD或删减可见几何。Game／Scene图像已检查，完整JASS／DotA对局规则仍未接入。

DotA Scene原生render均值18.895ms（上一18.669ms）；最后一帧compile5.677ms、world编码5.790ms、回读等待2.993ms、选取捕获0.335ms；分段不是窗口均值。当前renderer选取几何逻辑长度4708152字节，旧快照独占版本及分配器开销另计。3次全图点击均选择4294981705，UI动作与selection RPC往返132.61／123.96／119.28ms；上次169.26／157.02／141.73ms，不作为物理输入延迟或单因素对照。

同次DotA流程执行--project-reopen：关闭项目返回欢迎页，同路径重开恢复原始实体并产生新的原生Game图像。进程树PrivateBytes为6176.82→2801.60→2903.35MiB（关闭前／欢迎页／重开），包含当前编辑器和WebView子进程，不是GPU缓存单项或长期泄漏测试。该流程验证项目关闭资源释放；Stop时仍保留当前项目缓存，不能由此认定Stop后所有驻留已解决。0控制台error的断言位于地图运行／Stop之后、关闭重开之前。

B001/map-session-1792831470405.json通过7434实体、多窗口重开／版本追赶、Pause／Step／快捷键／截图、Stop、编辑与undo／redo及停靠，0控制台error、正常退出。既有固定启动等候和内存采样后，额外315ms内出现18个新Game样本。最近240间隔Scene54.16／Game55.52FPS、paint7.60／2.16ms；上一53.82／56.40FPS，尚未稳定满帧。原生render均值Scene9.041／Game10.255ms。场景图像已检查。

多窗口进程树PrivateBytes为4550.07／6442.46／7450.48／5998.75MiB（detach前／三窗口／重载／Stop停靠）；这一短流程结束仍高于起点，长期驻留继续待查。三份QA均正常退出，WebView EPERM缓存保留，用户编辑器未关闭。脚本／原始报告只在tmp/docs-artifacts；本批不重复无关转换、完整层级及Spine验证。

本批3/3相关集成完成，下一批从0/3累计。继续待办：Scene及多窗口稳定60FPS、绘制编码／回读与浏览器paint、长期驻留、姿态选择框／聚焦范围及纹理alpha选取、LOD、完整JASS／DotA对局与War3界面保真。


### 第一百零一阶段／新批次任务1/3：对象参数按实例索引读取

原生主绘制、阴影和绘制bundle共用对象参数数组，通过first_instance及flat片元索引读取对应模型／法线矩阵、颜色、材质与自定义参数，减少逐网格的动态uniform绑定。GPU支持的存储绑定范围能覆盖原有max_buffer_size时启用；上限较低的设备继续沿用动态uniform路径，保持原有可容纳对象范围。材质hook中的object名称和参数、绘制顺序、粒子自身绑定、可见几何及阴影规则保持原语义。Profiler的indexedObjectSlots记录数组路径实际打包槽数，为0时可能是uniform路径或当前无提交对象。

实际DotA作者场景静态清点为5376活动网格／177种网格键；按当前源序连续网格及材质分组仍有4705段，单纯相邻实例合并最多减少约12.5%的调用。本项直接降低每次对象参数绑定成本，没有宣称减少绘制数量或加入LOD。

8项相关定向检查通过：新数组与uniform对照包含12阶段96帧的完整RGBA一致性（阴影、材质参数、shader与错误fallback、纹理／网格热替换、剔除、容量增长、相机／透明顺序、环境、resize及粒子之后的网格恢复），3种shader解析／布局验证，以及既有材质／绘制bundle4项、嵌套Scene View和原生几何选取GPU检查。RHI与editor-host Release库检查通过。未增加生产对照开关；强制uniform参考只存在于cfg(test)线程局部状态。

4096混合材质绘制、缓存bundle的12轮交替对照，排除2轮预热，10组各4帧；每帧128×128完整回读像素相同。世界编码CPU均值1.962848→1.694805ms，提交CPU3.194753→2.838718ms，提交加GPU回读5.135708→4.810100ms；不含IPC和游戏逻辑，不直接外推真实地图FPS。原始日志及摘要为tmp/docs-artifacts/editor-performance-risk/indexed-objects-{final-tests,gpu-final,material-tests,embedded-view-test,picking-test,benchmark,host-check}.log和indexed-objects-benchmark-summary.json。

当前新批次1/3。第三项后统一构建并验证实际DotA／多窗口持续FPS、indexedObjectSlots、材质／shader热更新、姿态选取／阴影与Stop／重开；本次没有重跑完整原生QA。最新已验证实际全图Scene仍为4bca411的46.69FPS、Game59.90FPS，完整JASS／War3保真、稳定60FPS、长期驻留和LOD继续待办。


第一百零一阶段补充：通过独立渲染阶段包装传递实例索引，保留材质辅助函数可用的VsOut结构、位置构造参数与成员；自动避开辅助函数、类型和私有变量的同名符号。构造函数及命名兼容回归通过，12阶段96帧uniform／数组完整像素对照仍一致。日志indexed-objects-constructor-before.log和indexed-objects-constructors-after.log。该补充属于同一功能，批次计数不增加。

### 2026-10-24／新批次任务2/3：combat-vfx-demo 外部工程快照

变更路径：`watcher/README.md`、`watcher/combat-vfx-demo/**` 及本台账。`watcher/` 为多个待跟踪工程的总目录，本工程独占子目录；完整导入 `https://github.com/yuewen-huang/combat-vfx-demo.git` 的 `main` 提交 `aee3b51bb2f22bd0262a4e191ac706e2cc0f82a5`，原样保留源码、配置、媒体及许可证。项目内 `UPSTREAM.json` 记录来源、分支、提交版本和归档摘要，`README-MENGINE.md` 记录手动同步流程；不包含 `.git`。

本次快速检查：GitHub 固定提交归档与完整 Git tree 清单逐文件比对，272 个上游文件、36,832,842 字节的大小和 Git blob SHA-1 全部一致；来源 JSON 可解析，项目内无 Git 元数据，新增维护文件与上游路径无冲突。入库前复核暂存文件清单及内容摘要，确保没有被忽略的上游文件、临时归档或其他任务改动。原始清单、归档、校验脚本及报告在 `tmp/docs-artifacts/watcher-import/`；文件摘要结果见 `verification.json`。

待测场景／操作：后续实际使用该 Godot 工程时，按上游 `README.zh-CN.md` 导入 `watcher/combat-vfx-demo/project.godot`，检查示例选择、组合回放及手动编辑器。版本检查命令：`git ls-remote --heads https://github.com/yuewen-huang/combat-vfx-demo.git main`。风险：Godot 项目尚未在本机运行验收；源码及资产沿用上游 PolyForm Noncommercial 1.0.0 许可证；后续同步需以记录的提交为基线保留本地改动。

状态：快照导入与完整性快速检查完成；接入远程已登记的对象参数索引任务后，本项作为新批次2/3登记。Godot 运行检查待实际使用时纳入相应批次，本次没有执行引擎构建、整库测试或原生QA，也不将文件完整性检查视为运行验收。


### 第一百零二阶段／新批次任务2/3：相邻兼容网格实例绘制

对象参数数组启用后，批量主绘制列表仅合并相邻、对象槽连续且pipeline／纹理绑定／顶点和索引缓冲及索引数量完全一致的项，每个实例仍读取自己的模型与材质参数。原有排序和阴影路径保留；含粒子的列表与不满足批量条件的列表沿用原编码路径。首次提交也执行合并列表，随后可复用bundle。缓存匹配包含实例数量，准入及总预算仍按逻辑对象数计算（最多4项／32768对象），避免少量合并命令扩大留存范围。Profiler新增worldMeshDrawCalls与worldInstancedObjects，统计本次提交各主世界pass的网格命令及多实例组内对象，包含嵌套视图，不包含阴影或粒子调用。

定向GPU对照11阶段44帧的完整RGBA一致：128个兼容对象为1次调用；阴影独占对象造成参数槽间隔时保持2段绘制；覆盖纹理／网格／错误pipeline边界、顺序变化、透明重叠、深度相同的遮挡、alpha裁剪、容量增长及实例范围缩短。单独验证缓存按8192实例的4项计为32768，而非4条命令。既有bundle资源替换检查及对象数组／uniform的shader和96帧GPU对照通过；editor-host Release库检查通过。

从实际DotA作者场景提取5376活动网格的网格／材质路径源序，得到187类、4705连续组。输入及源文件SHA256保存在tmp/docs-artifacts/editor-performance-risk/dota-adjacent-draw-groups.receipt.json；基准用代理立方体和颜色替换组内真实几何、纹理及材质，不代表真实地图完整渲染。两个独立renderer交替12轮、排除2轮预热，每模式10组4帧，每个测量帧均命中自己的缓存且完整128×128回读像素一致。调用5376→4705；世界编码CPU均值1.238800→1.223598ms，提交CPU4.193785→4.181793ms，提交加回读4.921560→4.885898ms。完整时间变化很小，本项不据此宣称真实FPS提高。

命令：设置MENGINE_DRAW_GROUPS为上述txt后运行cargo test -p mengine-rhi --release --lib benchmark_adjacent_instancing -- --ignored --nocapture。日志adjacent-instancing-{gpu-final,cache-test,host-check,dota-groups-final-benchmark}.log及adjacent-instancing-dota-groups-final-summary.json；构造兼容回归为indexed-objects-constructors-after.log。当前编辑器／RHI队列的504b42c（含3af8e85补充）及本项为2/3；第三项后统一原生构建，验证真实DotA／多窗口的调用数与持续FPS、材质热更、透明／阴影／姿态选取、Stop和重开。真实场景最新仍为4bca411的Scene46.69／Game59.90FPS，稳定满帧、LOD与完整JASS继续待办。


### 第一百零三阶段／编辑器批次任务3/3：按材质来源解析GPU绘制资源

材质准备和pipeline清理完成后，在本次提交内按材质来源解析GPU管线及纹理绑定引用，供阴影、主世界、bundle列表和粒子路径读取。引用只在该提交内有效；shader、纹理到达／移除／替换及错误fallback仍按当前准备结果解析。只需纹理的阴影／粒子来源可保留空的主绘制管线，实际网格绘制时验证管线。Profiler新增materialSources和materialBindingResolutions；后者按来源解析次数统计，单次解析可读取管线与纹理两个映射，不是底层HashMap调用次数。

48帧／12阶段的重复查表与来源引用完整RGBA一致；覆盖资源缺失／到达、纹理热替换和移除、shader错误及恢复、独立参数修改、相机／顺序／resize／环境、容量增长和缩短、粒子交错及空帧。来源解析数等于当次材质来源数；显式验证仅有纹理的部分来源有效。已有材质／bundle相关4项检查通过，editor-host Release库检查通过。对照开关只存在于cfg(test)，没有生产选项或跨帧GPU引用缓存。

4096绘制／128共享来源、两个独立renderer的12轮交替对照（2轮预热，10组各4帧）每个测量帧均命中自身bundle缓存，完整128×128像素一致。解析次数4096→128；材质准备CPU均值0.071653→0.085298ms，世界编码1.698693→1.246758ms，提交CPU2.860855→2.391148ms，提交加GPU回读4.845425→4.350050ms。该窗口包含新准备成本；不含IPC及游戏逻辑，不直接外推实际地图FPS。日志material-bindings-{gpu-final,existing-tests,host-check,benchmark}.log，摘要material-bindings-benchmark-summary.json，均在tmp/docs-artifacts/editor-performance-risk。

本批504b42c（含3af8e85补充）、48f317e及本项达到3/3。接下来在当前整合分支统一构建前端与Tauri Release，执行姿态／锁定选取／资源热更／透明切换、实际DotA与多窗口持续采样、Stop和关闭重开。记录indexedObjectSlots、worldMeshDrawCalls、worldInstancedObjects、materialSources、materialBindingResolutions及真实FPS／进程树内存；复用不受影响的地图转换、层级和Spine检查。完整JASS、War3保真、LOD、长期驻留与稳定满帧仍待完成。

### 第一百零一至一百零三阶段合并原生验证

504b42c（含3af8e85）、48f317e、61990bf已提交推送。当前前端Vite构建3.11秒、Tauri Release构建1分19秒通过，只有已有world_from_snapshot未使用警告。固定程序为tmp/docs-artifacts/editor-performance-risk/build-61990bf/mengine-editor-tauri.exe，SHA256为8fe92e9b6f767c7d11b11a5992324693ff91635ddef00557bc090b93d10f6a1a。B001/spatial-picking-1792837996799.json的5项姿态／锁定选取、资源热更、父变换和透明切换检查通过，0控制台错误、正常退出。

B001/arbitrary-map-1792838084538.json以实际DotA_v6.83d.w3x匹配缓存进入14437实体场景，耗时2.791秒，进度、返回、地图选取、Stop及同路径关闭重开通过。Scene对象槽5342、网格调用4675、多实例组内1123对象，材质来源及绑定解析均153；Game对象槽413、网格调用99、多实例组内28对象，来源及解析均33。三项优化已在实际地图生效，5376总对象保留。Game／Scene持续帧率60.05／46.56FPS；Scene原生渲染均值16.614ms，前次18.895ms，但Scene帧率与前次46.69FPS相近，不能宣称整帧提速或稳定60FPS。Scene浏览器paint均值9.382ms，仍需排查整帧调度与前端成本。3次UI动作与选取RPC往返182.24／127.82／129.96ms，不是物理输入延迟。进程树PrivateBytes关闭前／欢迎页／重开为6699.93／2651.41／3229.41MiB；短流程不能证明长期无泄漏。0控制台错误断言位于关闭重开之前。Game／Scene图像已检查。

B001/map-session-1792838172058.json的7434实体多窗口重开／版本追赶、Pause／Step／快捷键、Stop、编辑undo／redo及停靠通过，0控制台错误、正常退出。既有固定等待及内存采样后，额外319ms出现16个新Game样本。Scene／Game最近240间隔55.78／56.69FPS、原生渲染均值8.471／9.895ms、浏览器paint均值6.686／2.113ms；仍未稳定满帧。进程树PrivateBytes为5189.99／6971.92／8044.71／6453.90MiB（detach前／三窗口／重载／Stop停靠），结束仍高于起点，长期驻留待查。Scene图像已检查。三项QA正常退出，WebView的EPERM缓存保留，用户编辑器未关闭。

原始构建及QA日志在tmp/docs-artifacts/editor-performance-risk/indexed-batch-*，实际地图计数摘要为indexed-batch-runtime-metrics.json；上述B001报告、截图只在tmp/docs-artifacts/testing-batches。未重复不受影响的转换、层级及Spine检查。本编辑器批次验证完成，下一批从0/3累计。待办继续包含Scene／多窗口稳定60FPS、前端与请求调度、长期驻留、LOD、姿态选择框／聚焦范围、纹理alpha选取、完整JASS／DotA对局及War3保真。

### 第一百零四阶段／编辑器新批次任务1/3：Scene浏览器跳过原生已处理网格

变更packages/editor/src/nativeViewportPresentation.ts、panels/Viewport.tsx及定向测试。仅当实际显示的原生Scene图像附带meshPickToken时，普通未选中网格不进入浏览器世界条目、边界和后备命中准备。保留空节点、相机、灯光、选中节点、Spine和混合粒子／拖尾组件；选中网格继续提供碰撞体／操作柄。覆盖层直接收集所需条目，避免重新构造完整网格列表。无token、浏览器渲染及Game路径仍沿原流程；后台原生对象、可见几何、绘制顺序、选取token和LOD规则未改变。条目仍引用显示帧的固定实体与父变换，选区缓存仅保留当前集合。

快速检查：presentation、空间帧及边界23项、延迟命中与Spine推进4项检查通过，TypeScript检查通过。覆盖选区原地修改／顺序变化、旧帧恢复、新帧父变换与active、混合组件、token缺失回退及生产Viewport选择分支。实际DotA作者场景的14437实体中，浏览器有Transform的活动条目10746→5371，排除5375个未选中普通网格；这不是原生可见对象数或LOD删减。

源代码微基准包含派生TRS、条目、保守边界及辅助覆盖层准备，12轮交替／2轮预热／10组各24帧，前后保留条目／边界／覆盖层一致。相同固定帧均值0.366857→0.118327ms；每帧推进固定实体记录的原生修订时3.814223→3.238983ms。使用真实DotA作者场景、49个裸路径GLB预览及原有fragment回退，不包含Canvas完整绘制、原生渲染、IPC或模拟；不能外推FPS。日志native-scene-browser-entries-{tests,hit-tests,typecheck,benchmark}.log、摘要benchmark-summary.json及本地复现脚本均位于tmp/docs-artifacts/editor-performance-risk。

状态：已实现，定向检查通过，当前编辑器新批次1/3；待另外两项提交后统一原生构建，验证真实DotA的Scene连续选择／双击／锁定、碰撞体与辅助图形、透明和无token回退、多窗口持续FPS与Stop／重开。实际运行帧率仍以61990bf的Game60.05／Scene46.56FPS为最近验证结果。

### 第一百零五阶段／编辑器新批次任务2/3：浏览器视口CPU分段采样

变更packages/editor/src/editorProfiler.ts、panels/Viewport.tsx、panels/Profiler.tsx及viewportPaintStages.test.mjs。实际完成的Canvas绘制增加六个不重叠CPU范围：世界读取与请求派发、世界准备、世界合成、选择与操作柄、UI布局绘制、最终合成。六段合计为当前paintMs；异步原生渲染、图像上传回调及仅派发请求后跳过绘制的唤醒不纳入这些范围，不能将它们当作完整WebView线程占用或GPU时间。

沿用250ms采样及每来源480项历史上限；每段记录均值、峰值和实际覆盖的绘制次数。跨多个采样桶的分段汇总按覆盖次数加权，旧版本或缺失分段保持缺失，不填零。跨窗口消息只接收六个固定名称及有效数值，读历史时复制嵌套统计，发送者和读取者后续修改不污染留存。Profiler的CPU页显示所选浏览器采样桶的分段表，并说明其可能跨多个原生帧。现有profiler.get响应的samples、summary会携带paintStages。

快速检查：新增6项分段检查通过，覆盖生产表达式的非重叠范围与合计、实际代码位置、加权统计／峰值／浮点均值上界、缺失与非法输入、跨窗口所有权和历史清空；已有16项Profiler检查及55项Scene调度／原生呈现／空间帧／延迟命中检查通过，TypeScript检查通过。日志paint-stages-{tests,final-tests,scheduling-tests,typecheck}.log位于tmp/docs-artifacts/editor-performance-risk。此次没有重新构建原生程序或报告新FPS。

状态：已实现，当前编辑器批次2677114及本项为2/3。第三项后统一原生构建，检查真实DotA与多窗口的paintStages覆盖／加权汇总、CPU页实际显示、六段合计与paint总耗时，并与原生请求／模拟／呈现时间分开分析；合并第一百零四阶段的选择与辅助图形回归。实际Scene／Game性能仍以61990bf的最近原生结果为准。

### 第一百零六阶段／编辑器批次任务3/3：网格缓存条目原位输出

变更crates/mengine-runtime/src/frame_mesh_inputs.rs。FrameMeshInputs通过HashMap Entry取得条目，在同一引用上刷新材质或替换失效输入并输出当前对象，省去热路径再次按实体查表；首次及修订变化后的重建也使用已定位的槽。当前层级矩阵、作者顺序、动态Any组件读取、材质依赖轮询、颜色覆盖共享、父节点激活、实体代次与缓存裁剪规则继续保留。

3项既有网格缓存回归通过，覆盖父变换／激活、组件修改／移除、顺序、实体槽复用、世界替换、自定义Any投影、材质热更新和旧输出隔离。另1项手动基准通过：取6148060的原缓存实现与新实现，在相同HashMap种子、独立预热材质缓存下交替12轮，排除2轮预热，10组各24帧；实际DotA作者场景5376网格、139个运行时材质路径来源，每轮完整对象顺序／模型矩阵／材质字段及实体序列一致。静态提取CPU均值1.008993→0.895941ms；每帧修改200个节点时1.091764→0.951258ms。计时不含层级构建、模拟、原生渲染、IPC或GPU，不能直接外推FPS。

日志mesh-input-entry-{tests,benchmark}.log、benchmark-summary.json和旧实现／基准源码在tmp/docs-artifacts/editor-performance-risk；摘要记录实际场景和新实现SHA256。临时基准模块入口已移除，生产和提交内容没有本机绝对路径测试依赖。定向命令为cargo test -p mengine-runtime --release --lib mesh_inputs:: -- --nocapture；手动基准的旧实现仅用于本地对照，不作为生产依赖。

当前2677114、6148060及本项达到3/3，开始统一当前前端及Tauri Release构建。合并验证实际DotA／姿态选取／辅助节点／多窗口／Stop重开、六段CPU数据与界面，并记录持续FPS及进程树内存；不重复不受影响的地图转换与全量资产检查。实际运行性能仍以61990bf最近原生结果为准，当前优化尚待本批集成验收。

### 第一百零四至一百零六阶段合并原生验证

2677114、6148060、9c251d1已提交推送。当前前端Vite构建3.17秒、Tauri Release构建1分19秒通过，仅有已有world_from_snapshot未使用警告。固定程序tmp/docs-artifacts/editor-performance-risk/build-9c251d1/mengine-editor-tauri.exe的SHA256为3729e87303b753183130a5d551789017fad541d88b41d9acdaf4401b53940b5f，receipt.json记录源码及前端摘要。

最终B001/spatial-picking-1792840650696.json的5项模型热更／父变换／原点在相机后／姿态推进及锁定过滤／透明切换检查通过，0控制台错误、正常退出。透明夹具包含独立可见的非网格辅助节点，alpha 1→0→1对应浏览器drawItems 0→1→0，三个状态均能选取原生网格；透明图像已检查。首轮spatial-picking-1792840466302在旧网格条目计数断言失败，前四项通过；该断言未表达当前浏览器普通网格被原生token处理的范围。首轮清理等待超时，随后确认其QA进程和discovery已退出；最终复验使用同一固定程序。当前夹具验证实际非网格浏览器分支，未放宽网格选取要求。

B001/arbitrary-map-1792840702987.json以实际DotA_v6.83d.w3x匹配缓存进入14437实体，2.279秒；进度、地图选取、返回、Stop及同路径关闭重开通过。Game59.93／Scene51.70FPS，Scene最近240个间隔均值19.344ms、P95 33.8ms，原生渲染均值16.453ms；前次Scene46.56FPS、原生16.614ms，浏览器paint采样桶均值9.382→8.354ms。此次短窗口显示Scene改善，不能严格归因单项或宣称稳定60FPS。Game前次60.05FPS，本次相近。Scene仍为5376总对象／5342可见／4675网格调用／153材质来源及解析，没有新增LOD或削减可见几何。

DotA Scene覆盖305次实际绘制的CPU分段加权均值为请求派发0.440ms、世界准备4.826ms、世界合成0.599ms、选择与操作柄0.064ms、UI 2.380ms、最终合成0.024ms，合计8.332ms；Game覆盖294次、加权合计3.180ms。每个采样桶六段合计等于其paintMs，覆盖数与完整绘制数一致，汇总按覆盖次数加权、峰值等于各桶最大值的断言通过。请求后跳过绘制的唤醒、异步原生执行及上传回调仍不包含在这些CPU范围。新增--profiler-ui实际切换Profiler的Scene／CPU页并截图，表格与选中状态已检查；该图取暂停后最近桶，不与前述连续运行均值混同。

3次地图UI动作与选取RPC往返186.07／175.04／155.43ms，不是物理输入延迟。进程树PrivateBytes关闭前／欢迎页／重开为6779.38／2508.22／3518.96MiB，关闭释放仍有效，短流程不能证明长期无泄漏。错误断言位于关闭重开之前。Game与Scene图像已检查。

B001/map-session-1792840827243.json通过7434实体的三窗口重开／修订追赶、Pause／Step／快捷键、Stop、undo／redo及停靠，0控制台错误、正常退出。既有固定等待及内存采样后，额外323ms出现18个新Game样本。Scene57.47／Game55.89FPS，前次55.78／56.69；原生渲染均值8.530／10.059ms，浏览器paint桶均值5.777／2.116ms。Scene覆盖298次绘制、CPU世界准备4.042ms、UI 1.082ms；Game覆盖272次绘制。六段覆盖／加权／合计断言通过。进程树PrivateBytes为5207.35／6910.75／7973.09／6404.84MiB（detach前／三窗口／重载／Stop停靠），结束仍高于起点，长期驻留待查；Scene图像已检查。

最终三项QA均正常退出，用户编辑器未关闭，EPERM的WebView缓存保留。日志paint-batch-*、分段校验脚本assert-paint-batch-profile.py及摘要paint-batch-profile-*.json均在tmp/docs-artifacts/editor-performance-risk，B001报告及截图仅在tmp/docs-artifacts/testing-batches。复现沿用qa-viewport-spatial-picking --opacity-cases --pose-cases、qa-frost-map-import的实际DotA缓存／profile／pick／project-reopen参数（另加--profiler-ui）、qa-frost-map-session --detached-profile-only；不重复无关转换和资产全检。本编辑器批次验证完成，下一批0/3。下一重点为浏览器世界准备及UI，稳定60FPS、长期驻留、LOD、姿态聚焦范围、alpha选取及完整JASS／War3保真继续待办。

### 第一百零七阶段／编辑器新批次任务1/3：Scene按需解析变换父链

变更packages/editor/src/worldTransform.ts、nativeViewportPresentation.ts、panels/Viewport.tsx及相关测试。显示帧具备原生meshPickToken时，浏览器解析其选取／辅助图形／粒子／灯光及选择操作所需节点和父链，跳过无浏览器用途的普通网格叶节点。混合MeshRenderer的Light2D仍提供照明变换；不活动的选中节点和未包含在多选集合中的主节点仍保留操作柄变换。选区与主节点变化重建本帧的局部结果，保留旧帧的固定数据。辅助覆盖层复用当前局部结果。完整变换入口始终提供完整Map，局部Map不写入可变编辑缓存；无token、浏览器与Game路径保留完整语义。深层父链及循环层级按完整作者遍历顺序解析，以保留现有循环处理结果。

定向检查：新增7项局部变换检查、已有32项变换／呈现／多选操作检查通过，TypeScript通过。覆盖只访问所需祖先、混合Light2D及渲染组件、不活动选择／主节点、完整调用不受局部结果污染、父变换／激活／重排／移除、旧帧恢复、循环与重复ID、5000层父链、100轮确定性拓扑修订及生产Viewport的token／无token／Game分支。日志sparse-scene-{tests,final-tests,typecheck}.log位于tmp/docs-artifacts/editor-performance-risk。

实际DotA作者场景微基准使用0a60b6f前后实现、14437实体及49个裸路径GLB预览，保留原有fragment边界回退。解析节点14437→5377，5371个浏览器条目、边界、辅助覆盖层及保留节点的完整变换值一致。12轮交替，排除2轮预热，10组各24帧：相同固定帧均值0.265521→0.229528ms；新修订每轮在计时外创建新的实体数组及每帧一个新特效记录，准备均值3.301939→2.586000ms。计时包含派生层级／TRS、浏览器条目、保守边界及辅助覆盖层，不含完整Canvas／UI绘制、原生渲染、模拟或IPC；不能外推实际FPS。复现脚本sparse-scene-bench.mjs、日志sparse-scene-benchmark.log、包含场景及相关源码摘要的sparse-scene-benchmark-summary.json仅保留于tmp/docs-artifacts/editor-performance-risk。

状态：已实现，当前编辑器批次1/3；待另外两项独立任务后统一原生构建，复验DotA的父链／选取／主节点与多选操作、辅助图形、透明切换、无token回退、资源热更及多窗口，并对比paintStages.world和持续FPS。最近真实运行结果仍为9c251d1的DotA Scene51.70／Game59.93FPS，稳定满帧与完整War3保真继续待办。

第一百零七阶段补充：不透明且有原生token的显示帧，即时变换仅供选择操作、相机／灯光／Spine覆盖层及粒子／拖尾状态使用；普通浏览器节点的完整条目和父链在该帧首次普通命中查询时生成。空间边界与视锥候选随后按同一固定帧计算，完整命中结果缓存一次；原生网格仍按显示token选取。旧帧捕获独立的选区副本，后续选区、相机、透明模式或世界修订不改写旧帧数据；延迟准备不推进Spine状态。透明、无token及Game保留各自即时路径。此补充属于同一任务，计数仍1/3。

44项相关检查和TypeScript通过，覆盖首次查询前不解析普通节点、灯光与混合渲染状态仍即时、旧帧恢复／选区原地修改、透明切换、视锥排除及作者顺序、重复查询复用、失败重试、Spine推进及分段计时；延迟浏览器边界不读取原生网格预览版本。实际DotA作者场景选择一个网格时，即时解析5377→6节点、即时条目5371→1，点击时仍恢复完整5371个浏览器条目；绘制输入、辅助图形、保留变换、命中边界及空间候选顺序一致。日志deferred-scene-{final-tests,query-tests,frame-tests,typecheck}.log。

对照3580fb8的12轮交替微基准，2轮预热，10组各120帧：相同不透明固定帧均值0.181945→0.018548ms；新不透明修订2.717726→2.024139ms；每30帧一次命中查询2.671435→2.093199ms；新透明修订2.580525→2.659146ms，透明样本略增，集成时继续观察。独立冷缓存12轮／排除2轮的首次绘制均值9.316520→2.668300ms，紧接的首次点击准备0.284320→6.441270ms，合计9.600840→9.109570ms；每轮重新创建派生层级、条目、边界和索引缓存，JS代码与资产字节已预热。延迟准备将成本移到实际点击，不代表物理输入延迟。上述计时不含完整Canvas／UI、原生渲染、模拟及IPC，不外推FPS。

本地复现脚本deferred-scene-{bench,cold-bench}.mjs、日志及两个benchmark-summary.json在tmp/docs-artifacts/editor-performance-risk，记录源码和场景摘要。批次原生验收增加首次点击、连续空节点／Sprite／相机辅助选择、透明切换、重复／旧帧查询、Spine与混合粒子状态检查，并对比真实paintStages.world、输入操作往返与持续FPS。


### 第一百零八阶段／编辑器批次任务2/3：按需计算Game呈现标记

变更packages/editor/src/nativeViewportPresentation.ts及nativeViewportPresentationFlags.test.mjs。Spine存在与浏览器交互快照标记在首次读取时计算，按固定实体记录数组缓存真／假结果；Scene不读取时免除两次全量扫描。无Spine的Game帧复用缓存的否定结果，跳过Spine条目收集。保持原有局部active判定、非活动Spine存在标记、枚举时的布尔字段、相机单独发布与旧显示帧语义。

新增5项和既有22项定向检查通过，TypeScript通过；日志presentation-flags-{tests,typecheck}.log。实际DotA作者场景14437实体，对照58457db的独立读取器12轮交替／排除2轮预热，10组各120帧：新不透明修订浏览器准备2.003232→1.510236ms，透明2.645024→2.182571ms；仅Game标记与Spine条目读取0.701847→0.525838ms。绘制输入、完整浏览器命中／边界／顺序一致，即时6节点／1条目、完整命中5371条目未变；此作者夹具无Spine与交互控件。计时不含完整Canvas／UI、原生渲染、模拟及IPC，不是实际FPS。复现与摘要presentation-flags-{bench.mjs,benchmark.log,benchmark-summary.json}保留于tmp/docs-artifacts/editor-performance-risk。

当前批次2/3，第三项后统一构建与原生验收；增加无Spine的Game、含Spine与交互控件的快照路径、场景修订／相机单独发布及透明切换，合并107的实际DotA与多窗口检查。最近真实运行仍为9c251d1，稳定满帧与长期驻留继续待办。


### 第一百零九阶段／编辑器批次任务3/3：复用未变化的Scene UI输入与画布

变更packages/editor/src/nativeViewportPresentation.ts、panels/Viewport.tsx及nativeSceneUiReuse.test.mjs。固定显示帧的UI子集在记录身份、数量与顺序完全一致时复用数组，避免无关网格／特效修订使布局缓存失效。场景Canvas栅格缓存按该UI子集而非整个世界数组判断来源；投影、选择和标签仍每帧绘制。UI记录、保留祖先／相机、层级、根节点、顺序或画布范围改变仍重建；原有250ms刷新与资源事件清理保留。可变编辑数据不进入拥有固定记录的呈现读取器，通用UI子集读取器语义不变。

新增3项与既有15项定向检查、TypeScript通过，包含实际retainPlayWorldPatch增量、旧帧、UI文字／激活／相机／层级／根变更、空子集、完整布局对照及生产Viewport画布分支执行。该分支验证无关世界不重绘像素、UI／范围改变、250ms刷新与资源失效后重绘，而投影／选择／标签每次执行。日志owned-scene-ui-{tests,typecheck}.log。

实际DotA作者场景14437实体、7个UI相关实体，120次模拟60Hz无关特效修订，UI子集数组120→1份；按生产250ms条件的布局缓存重建120→8次。子集值／当前记录所有权及完整屏幕／世界UI布局一致。该计数并非CPU或FPS测量，含UI／相机记录变化的帧仍会重建。脚本owned-scene-ui-counts.mjs、摘要json和日志位于tmp/docs-artifacts/editor-performance-risk。

107（含补充）、108、109现达3/3。接下来统一前端及Tauri Release构建，复验实际DotA的原生选取、首次延迟命中、透明／姿态／资源热更、Game含控件／Spine、项目重开与多窗口；采样paintStages.world／ui、持续FPS和内存。复用未受影响的导入转换与全量资产检查；未完成集成前不将上述源代码检查写成实际运行验收。


### 第一百零七至一百零九阶段合并原生验证

3580fb8（含58457db补充）、ad7641c、2573607已提交推送。合并61项变换／呈现／延迟命中／UI定向检查通过。前端Vite构建3.13秒；最终命令cargo build -p mengine-editor-tauri --release --features custom-protocol构建1分09秒通过，仅已有world_from_snapshot未使用警告。固定程序tmp/docs-artifacts/editor-performance-risk/build-2573607/mengine-editor-tauri.exe，SHA256为650705e7406fc04321cd04523cf70a5163d182100b7ea4d30fa942e095127204；receipt.json记录源码、前端摘要与完整构建命令。

首轮构建遗漏custom-protocol，QA spatial-picking-1792844280020停在前端就绪前，没有执行测试；验证所属命令行与固定程序后停止该测试脚本、正常关闭其后台编辑器，进程及discovery随后消失。该构建与收据保留为initial-no-custom-protocol*，未作为验收程序。最终空间QA spatial-picking-1792844562501的6项热更／父变换／原点在相机后／姿态与锁定／透明切换／空节点选取通过，透明1→0→1对应浏览器drawItems 0→1→0。空辅助节点首次动作即选中，UI动作及选择RPC往返64.683ms，不是物理输入延迟。

Spine首轮spatial-picking-1792844589849图像动画／暂停／点击保持静止通过，但未固定背景的不透明分支计数断言为1而非0，未记为通过；正常关闭等待超时后确认进程与discovery已退出。夹具明确禁用环境背景、设置alpha1并等待分支计数，保留drawItems=0与spineSkeletons=1断言。最终spatial-picking-1792844902432通过：3张运行动画图像不同，暂停与延迟点击后的图像相同。图像已检查。

实际DotA_v6.83d.w3x的B001/arbitrary-map-1792844935595匹配缓存加载14437实体，2.679秒；进度、选取、返回、Stop、关闭重开通过。Game59.66／Scene57.25FPS，前次59.93／51.70；Scene最近240间隔均值17.466ms、P95 28.7ms，原生渲染均值16.345ms（前次16.453）。浏览器paint桶均值8.354→5.999ms，覆盖334次绘制的加权均值5.991ms。CPU分段世界准备4.826→2.293ms、UI 2.380→2.518ms；UI实际运行未改善，继续定位。其他段为请求0.470、世界合成0.630、操作0.060、最终合成0.021ms。Scene仍5376总对象／5342可见／4675网格调用／153材质来源及解析，未减少几何或新增LOD。短窗口有改善，不能严格归因单项或宣称稳定60FPS。

DotA 3次地图动作与选取RPC为192.734／174.690／164.702ms；并未证明首次物理点击延迟改善。进程树PrivateBytes关闭前／欢迎页／重开6737.58／2371.95／3323.42MiB。0控制台错误断言在关闭重开之前。Game／Scene及Profiler CPU页图像已检查；CPU页是暂停后最近桶，与连续运行均值区分。

B001/map-session-1792845027720的7434实体三窗口重开／修订追赶、Pause／Step／快捷键、Stop、作者编辑undo／redo及停靠通过。Scene58.09／Game55.64FPS，前次57.47／55.89；原生渲染均值8.513／10.241ms，浏览器paint桶均值3.851／1.967ms。Scene世界准备4.042→2.092ms、UI 1.082→1.093ms，覆盖288次绘制；Game覆盖282次。CPU六段覆盖、逐桶合计及加权汇总断言通过。进程树PrivateBytes为5138.23／6854.73／7950.76／6520.68MiB（detach前／三窗口／重载／Stop停靠），Stop后仍高于起点，长期驻留未解决；Scene图像已检查。

最终4项QA均0控制台错误、正常退出，用户编辑器64664保持运行；WebView EPERM缓存保留。构建与QA日志owned-ui-batch-*、分段校验assert-owned-ui-batch-profile.py、运行摘要owned-ui-batch-runtime-summary.json均在tmp/docs-artifacts/editor-performance-risk，B001报告及截图只在tmp/docs-artifacts/testing-batches。复现使用同一固定程序依次执行qa-viewport-spatial-picking --opacity-cases --pose-cases及--spine-only、qa-frost-map-import实际DotA缓存／profile／pick／project-reopen／profiler-ui、qa-frost-map-session --detached-profile-only。未重复不受影响的转换和全资产检查。本批验收完成，下一批0/3；继续定位UI及原生整帧成本，稳定满帧、长期驻留、LOD、姿态聚焦范围、alpha选取、完整JASS／DotA玩法与War3保真仍待完成。


### 第一百一十阶段／编辑器新批次任务1/3：固定UI记录跳过重复拓扑解引用

变更packages/editor/src/ui/uiLayout.ts、nativeViewportPresentation.ts及ownedSceneUiTopology.test.mjs。新增拥有固定记录的UI子集读取入口，逐项比较上一数组中的记录引用；未替换记录不再读取ID、父节点及Canvas／Camera组件，替换记录仍检查既有拓扑签名，拓扑变化重建完整索引。当前帧记录和作者顺序保留，不缓存可变编辑数据；原有实时入口继续观察原地修改。21项定向检查和TypeScript通过，覆盖固定记录访问次数、增量修订、旧帧恢复、重排／根节点／重复ID／缺失与循环父链、100轮拓扑修订及实时编辑。

实际DotA作者场景14437实体、7个UI相关记录，独立读取器12轮交替／排除2轮预热、10组各120帧：仅无关特效记录变化的拓扑读取0.213044→0.064036ms；同时替换相机与UI文字记录0.222220→0.066373ms。成员、顺序及当前记录所有权一致。计时只含子集拓扑读取，不含构造呈现记录、激活判断、完整UI布局／绘制、原生、模拟和IPC，不代表UI整段或FPS。日志owned-ui-topology-{tests,typecheck,benchmark}.log、复现owned-ui-topology-bench.mjs及摘要位于tmp/docs-artifacts/editor-performance-risk。

本项为新批次1/3，原生集成及实际UI收益待三项后合并验证；后续覆盖UI／相机／祖先变化、编辑原地修改、场景切换及多窗口。最近已验收的实际DotA Scene仍为2573607的57.25FPS／UI2.518ms，稳定60与长期驻留继续待办。


### 第一百一十一阶段／编辑器批次任务2/3：复用未变化的Canvas投影像素

变更packages/editor/src/ui/sceneCanvasProjection.ts及sceneCanvasProjection.test.mjs。每个目标Canvas的独立WebGL投影器保留上一份实际上传的Float32顶点；纹理来源／显式版本／尺寸、投影顶点和输出尺寸全部相同时复用已保留的绘制缓冲，避免重复clear、顶点上传和drawArrays。仍逐帧在调用者当前裁剪／合成状态下合成，并保留外部选择描边。相机／DPR／目标变换、裁剪多边形／UV／源范围、源尺寸／版本／身份变化重绘；输出resize即使归一化顶点相同也重绘；无版本的源继续每次上传及绘制，context loss／GPU容量及CPU回退语义保留。每个目标最多保留一份顶点数组，窗口之间不共享画面。

6项定向检查和TypeScript通过，含60次完全相同投影仅1次GPU命令计划、60次目标合成；覆盖上述输入变化、输出resize、空裁剪多边形、无版本源、不同窗口和context恢复。该命令计数通过WebGL测试替身验证，不是实际GPU像素或性能测量。日志cached-ui-projection-{tests,typecheck}.log位于tmp/docs-artifacts/editor-performance-risk。

本项为批次2/3，第三项后合并原生验证实际Canvas画面、相机旋转／resize／DPR、UI文字与资源刷新、选择和多窗口，并对比paintStages.ui。需要确认真实运行的GPU投影路径及收益，不能据命令计数声明已改善DotA UI或FPS。


### 第一百一十二阶段／编辑器批次任务3/3：Stop释放原生Play世界镜像

变更crates/mengine-editor-host/src/play_runtime.rs。Stop和新会话递增版本后，释放Game／Scene／相机预览中较早会话的空闲镜像；忙碌镜像通过持有其Arc的回收线程等锁释放后清理，不阻塞新会话初始化。锁获取后再比较版本，保留已被新渲染替换的镜像；迟到的旧Stop不触发回收。现有绘制中源记录持续有效，旧帧结果仍按原会话规则拒绝，CPU与GPU渲染资源的其他缓存未改变。

新最小复现先失败：Stop和脚本worker屏障后发布历史为空，镜像仍有1个实体／保留源记录。修复后3项新增及26项既有运行时检查通过，4项原有性能基准按ignored保留未执行。新增覆盖三份空闲镜像和弱引用释放、绘制中Stop／不等待重启、旧Stop、锁释放竞争与较新镜像保护；已有阻塞绘制、独立视图、修订过期、脚本／物理和作者快照检查一并通过。日志play-mirror-release-{before,final-tests}.log位于tmp/docs-artifacts/editor-performance-risk。测试证明记录与镜像释放，不代表进程PrivateBytes／长期驻留问题已全部解决。

110、111、112达3/3。接下来统一前端与带custom-protocol的Tauri Release，检查真实GPU Canvas投影与像素、相机／resize／资源刷新、实际DotA和多窗口重开／Stop／快速重启，比较UI分段及进程树内存。对照最近2573607的DotA Scene57.25FPS、UI2.518ms；多窗口Stop停靠6520.68MiB仍高于起点5138.23MiB。未执行的原生验收保持待测。


### 第一百一十至一百一十二阶段合并验证

49d04dd、92ae27c、90c5501已提交推送。27项前端定向检查与29项运行时检查通过，4项原有ignored基准未运行；前端生产构建3.13秒、cargo build -p mengine-editor-tauri --release --features custom-protocol构建1分14秒通过，仅已有world_from_snapshot未使用警告。固定程序tmp/docs-artifacts/editor-performance-risk/build-90c5501/mengine-editor-tauri.exe，SHA256为26dcbafddc124ec7a75dc03549aada2963abd0fdb6efbeb85ab552e5bbb9c616；收据记录源码和前端摘要。

Canvas投影在实际AMD Radeon RX6800XT／ANGLE D3D11中对照49d04dd源码。152对完整RGBA画面一致，17组范围包含固定输入、相机与透视权重、目标变换、DPR和resize、裁剪三角形、UV与源范围、显式纹理更新／源尺寸、copy／source-in／destination-in／xor合成、无版本更新和context loss／恢复。固定120帧真实WebGL绘制120→1、纹理上传1→1；全部阶段绘制152→16、纹理上传10→10。通过实际GPU函数计数与像素读回验证，不是替身，也不是编辑器原生RHI调用数／FPS。tmp/docs-artifacts/editor-performance-risk/gpu-projection-check保存HTML、前后编译源码、完整结果、截图及摘要；prepare-gpu-projection-check.mjs生成源码。测试页和本地HTTP服务已关闭。

B001/arbitrary-map-1792846818895以实际DotA匹配缓存加载14437实体，2.598秒；进度、三次地图选取、返回、Stop及项目关闭重开通过，0控制台错误断言在关闭重开前，正常退出。Game59.99／Scene58.58FPS，前次59.66／57.25；Scene最近240间隔均值17.070ms、P95 26.2ms、原生渲染均值16.266ms（前次16.345）。浏览器paint桶均值5.999→5.633ms、覆盖345次绘制的加权均值5.633ms；UI 2.518→2.141ms、世界准备2.293→2.315ms。其他段为请求0.447、世界合成0.649、操作0.056、最终合成0.025ms。仍5376总对象／5342可见／4675网格调用，没有新增LOD或削减几何。短窗口不足以证明稳定60或单项因果。

DotA 3次动作及选取RPC为185.878／180.409／163.535ms，不是物理输入延迟。进程树PrivateBytes为6430.21／2125.21／3386.07MiB（关闭前／欢迎页／重开），完整长期驻留仍未证实。Scene、Game及暂停后Profiler CPU页图像与连续采样分开检查。

B001/map-session-1792846908698完成7434实体的原有六项：三窗口重开与修订追赶、Pause／Step／快捷键、Stop恢复、作者编辑undo／redo及停靠。其五秒采样与这些检查发生在新增重启检查之前，均保留为有效局部证据。Scene57.77／Game55.66FPS，前次58.09／55.64；原生渲染8.557／10.127ms、浏览器paint桶3.549／1.958ms。Scene覆盖280次、世界准备2.034ms、UI 1.093→0.852ms；Game覆盖282次。逐桶六段合计、覆盖及加权断言通过。进程树PrivateBytes为5320.32／7200.48／7883.43／6196.53MiB（detach前／三窗口／重载／Stop停靠）；前次起点5138.23、结束6520.68MiB。本次结束仍高于起点，不能据此宣称Stop全进程驻留已解决。

该报告整体保留失败状态：尾部新增重启用例漏了地图列表翻页，选择内置MOBA，随后map为null的Amazonia断言失败；诊断中的mode=playing、mapChoice=1及Ancients地图对应此选择。QA脚本补齐与初次选择相同的翻页操作，进入前断言Map name=Amazonia，并新增--restart-only定向入口。未重复已通过的六项和连续采样。相同固定程序的B001/map-session-1792847109619定向重测通过：初次加载地图并Stop、重新Play显示新菜单、再选Amazonia并获得新的Game图像、第二次Stop恢复完整作者内容且dirty=false。两次Stop后PrivateBytes 5319.93／5238.88MiB；这是独立短流程，不与多窗口结束值混作连续测量。重测0控制台错误、正常退出；多窗口首轮同样无错误级日志且正常退出。

原始失败报告没有修改或重标通过。局部采样校验assert-ui-mirror-batch-completed-profiles.py明确保留overallReportPassed=false，只接受上述已完成六项与指定尾部夹具失败；整份DotA及重启重测仍各自要求passed=true。构建／QA日志ui-mirror-batch-*及ui-mirror-batch-runtime-summary.json位于tmp/docs-artifacts/editor-performance-risk，截图和JSON只在tmp/docs-artifacts/testing-batches。复现实际DotA沿用缓存／profile／pick／project-reopen／profiler-ui；多窗口为qa-frost-map-session --detached-profile-only --restart-after-stop，失败尾部可单独--restart-only。未受影响的空间／Spine检查复用上一批。所有所属QA编辑器正常退出，EPERM的WebView缓存保留，用户编辑器64664未重启。

本批所需范围验证完成，下一批0/3。继续定位浏览器UI和原生16ms整帧瓶颈、Stop后的其他驻留资源；稳定60FPS、多窗口、LOD、姿态聚焦范围／alpha选取、完整JASS／DotA玩法及War3保真继续待办。


第一百一十一阶段补充：source-over且无滤镜／阴影范围扩展时，Scene投影只合成实际Float32齐次顶点的保守像素范围，四边留1像素并裁到输出尺寸；要求权重为正且有限。完全离屏／空几何可省略无效合成。目标敏感的合成模式、滤镜／阴影及不安全权重保留整幅合成，画布清理、GPU缓存、当前裁剪与透明度语义保留。此项属于投影优化的补充，不计独立任务，下一批独立任务计数仍0/3。

8项定向检查、TypeScript和实际AMD／ANGLE D3D11对照通过：27组场景、172对完整RGBA一致；GPU绘制23／23、纹理上传11／11未变。120个固定输入夹具每帧合成面积196608→73326像素；全部阶段总面积60948480→27492442，离屏／空几何使合成调用172→168。覆盖亚像素与越界位置、DPR／resize、相机、纹理更新、部分globalAlpha、滤镜／阴影回退、负权重、空几何、copy／source-in／destination-in／xor及context恢复。面积／调用数不是实际CPU或FPS收益。复现prepare-gpu-projection-crop-check.mjs及gpu-projection-crop-check的源码、HTML、结果和截图均在tmp/docs-artifacts/editor-performance-risk；页面及HTTP服务已关闭。日志cropped-ui-projection-{tests,typecheck}.log。原生DotA／多窗口集成和UI计时待下一批合并，不复跑未受影响的原生与地图全检。


### 第一百一十三阶段／编辑器新批次任务1/3：原生绘制bundle构建与命中取证

变更RHI的FrameSubmissionProfile、editor-host视口计数、editorProfiler.ts和Profiler面板。将原本仅cfg(test)的world_bundle_builds／world_bundle_hits计数用于生产构建，按当前提交累计实际构建和复用次数（含嵌套视图）；首次只登记候选而未构建仍为0／0。JSON以worldBundleBuilds／worldBundleHits提供，Profiler Overview显示当前值，受限的nativeTimings逐帧响应也携带它们。旧采样没有字段时保持缺失，界面显示—，不按0计。

18项前端Profiler检查及TypeScript通过。新增实际editor-host／RHI GPU集成检查用128个固定对象依次验证候选0／0、构建1／0、命中0／1，三个阶段完整RGBA一致，serde输出字段与提交统计对应；不是只在RHI cfg(test)中运行计数。日志world-bundle-profile-{tests,typecheck,host-test}.log位于tmp/docs-artifacts/editor-performance-risk。

当前独立批次1/3，常规原生回归仍待三项合并。上一已验收实际DotA的单个最近样本世界编码3.853ms，但此前生产输出缺少bundle命中证据，无法判定缓存是否有效。为确定下一项优化方向，需要一次带计数的实际DotA最小诊断（统一正确Release后仅缓存进入／profile，不执行项目重开、多窗口或全资产覆盖）；属于继续定位必需的即时检查，结果单独登记，不将整个待测批次提前标绿。Canvas局部合成补充随同一程序观察，尚不代表完整原生回归。


第一百一十三阶段即时定位：为确定后续缓存改进方向，构建bb11f29正确Release（前端3.19秒、原生1分22秒），固定程序build-bb11f29/mengine-editor-tauri.exe的SHA256为25064a2e16a35babfee7b4fd54f65c04a5aed5270b6a4e7d326189fc58233b8d。实际DotA缓存进入后的Game与Scene各取得240个连续完成帧，逐帧计数均为非负整数。Scene的(builds,hits)分布为(0,0)195帧、(1,0)41帧、(0,1)4帧；Game分别72／62／106帧。复用发生于Scene的4/240和Game的106/240帧；这是所有采样帧分布，不当作未知准入次数的命中率。

B001/arbitrary-map-1792848530368整体报告保留失败：两个连续采样已完成，后续新增界面断言未能从语义快照读取静态指标卡片名称，未完成返回／Stop等后续断言。finally正常关闭所属编辑器，未把该诊断当作整份地图QA通过。完整采样单独保存在bundle-evidence-summary.json，显式记录overallReportPassed=false及采样范围。Scene短窗口56.91／Game59.55FPS、原生均值16.543／12.428ms；浏览器Scene paint5.796ms、UI2.160ms。前次UI2.141ms，此次没有测出局部合成补充的实际UI改善；不能将复制面积变化外推FPS，后续继续观察。

指标卡片增加group语义和包含当前数值的可读名称。仅对该界面问题重建前端3.01秒／原生1分11秒，没有重复实际地图采样；build-bb11f29-readout的SHA256为395b10a824889502830cb2701852df5d229dde336eeb4968b1647050c4518a4f，收据另记录Profiler源文件及前端摘要。新增scripts/qa-profiler-bundles.mjs使用128个固定对象的小型独立工程，B001/profiler-bundles-1792849169077通过生产计数／逐帧响应和真实Profiler名称数值读取，界面显示World Bundle Builds: 0、World Bundle Hits: 1，截图已检查；0控制台错误、正常退出。--bundle-ui用于以后地图诊断时读取这两项，并要求--profiler-ui。日志bundle-{evidence,readout}-*与JSON／截图均在tmp/docs-artifacts，用户编辑器64664保持运行。

后续先区分整份绘制列表、GPU资源句柄及共享绑定变化导致的失效，再决定分段复用方案。常规原生回归仍留待三项合并；本补充及界面修复同属113，独立任务计数仍1/3，未提前完成整个新批次。

### 第一百一十四阶段／编辑器新批次任务2/3：按连续范围复用世界绘制指令

变更RHI的world_bundles.rs／renderer.rs、editor-host视口计数、editorProfiler.ts和Profiler面板，以及相关GPU检查与QA脚本。相邻实例合并后按至少256条绘制指令划分连续范围，大列表自适应扩大范围以限制至64段；保持当前透明排序、对象参数槽和全部绘制顺序。每段仍逐项核对pipeline、纹理、顶点／索引缓冲、索引数、对象槽和实例数，以及全局／阴影／环境绑定、采样数和stride。首次登记候选，第二次构建，其后复用；变化分段可直接绘制，其余已缓存分段继续执行。缓存总预算仍为32768个逻辑对象，最多64条目，按世界pass推进闲置时间并在超过8次未使用后清理。预算满时优先替换同范围旧版本，避免局部变化淘汰本次尚未遍历的其他静态范围。

生产计数新增worldBundleDraws与worldBundleReusedDraws，分别表示新建／复用bundle覆盖的绘制指令及已有bundle复用的绘制指令，均为相邻实例合并后的命令数，不是实例／实体数。逐帧nativeTimings保留它们，Profiler Overview显示Reused World Draws；旧采样缺失继续显示—。QA的--bundle-ui及128对象夹具增加该指标的后续原生断言。

2项新增实际GPU检查、1项既有资源兼容检查、1项editor-host实际GPU／serde检查，以及2项前端计数检查通过，TypeScript和两个QA脚本语法检查通过。1024条交替网格命令中连续6次替换第370项的GPU缓冲，每次首次只失效对应256条，其余768条继续复用，随后该段构建并全部复用；与禁用bundle的完整RGBA一致。另含8阶段跨段透明重叠／排序、纹理alpha／shader／网格与环境替换、相机／对象参数、对象增减／容量增长及resize完整RGBA对照。17000和32768条指令的自适应范围、64条目／逻辑对象预算压力、局部替换保留其他范围及9个空pass回收通过。既有检查另覆盖阴影、动态顶点内容、粒子回退和资源移除。证据world-chunks-{tests,compatibility,host-test,profiler-tests,typecheck}.log位于tmp/docs-artifacts/editor-performance-risk。

针对本项性能取舍单独执行benchmark_sparse_resource_world_chunks：两个独立预热Renderer、4096条交替网格命令、12轮交替顺序、每样本4帧，逐帧完整RGBA一致。每帧替换一个网格缓冲时，世界编码CPU样本中位数为整份缓存1.934950ms、分段0.623350ms；分段复用3840条，整份缓存0条。完全静态时为0.513313／0.536563ms，分段增加0.023250ms。该固定代理几何基准不包含地图逻辑／IPC，不是实际DotA的GPU时间或FPS；world-chunks-benchmark.log保留实际输出。其手动ignored入口已单独执行通过，不据常规测试中的ignored状态声称未执行。

当前113、114为2/3。实际DotA的完整失效原因比例仍未测定，下一次合并构建后需读取逐帧复用命令覆盖，比较Scene／Game编码及连续FPS，验证真实Profiler读数、相机／resize、透明／shader／姿态资源变化、嵌套视图与多窗口、Stop／重开。继续保留111局部Canvas合成的原生收益待测；本次没有重跑完整地图QA、全量资产遍历或Tauri生产构建，没有新增LOD／减少场景对象，也未宣称稳定60FPS。

### 第一百一十五阶段／编辑器新批次任务3/3：共享未变化的不可变层级结果

变更core的transform_hierarchy.rs／transform_hierarchy_cache.rs及相关检查。TransformHierarchy通过Arc持有只读节点表。渲染器所属缓存逐项比较全部存活实体的作者顺序、代次、稳定层级版本和活动状态，包含未激活祖先；全部相同时返回共享结果，省去递归解析和整份节点表分配。Transform／Parent／活动状态、生成与销毁、遍历顺序、世界身份及计数回绕变化仍经过既有解析器。存在自定义Any动态投影时禁止整帧复用；新结果与已显示旧帧的只读节点独立。输入数组复用容量并在世界缩小时收缩，缓存只保留当前一份结果，已无消费者的旧表释放。

14项层级定向检查通过，4项手动基准在普通检查中忽略；新增的不可变帧基准单独执行通过。覆盖60次只改MeshRenderer仍共享节点、父变换后旧帧不变、弱引用释放、稀疏／未激活祖先、环与作者顺序、代次复用、序列化修改和自定义投影视图；与无状态解析器逐项结果一致。证据immutable-hierarchy-{tests,benchmark}.log位于tmp/docs-artifacts/editor-performance-risk。以保留的DotA导入工程作者快照4374实体运行两个独立预热缓存，9个测量组／每组40帧：不变输入旧入口0.182192ms／共享0.010815ms，仅MeshRenderer材质变更0.174673／0.011055ms；稀疏Transform更新0.169932／0.174810ms，增加0.004878ms。基线入口固定4b63aab，只适配只读结果的Arc包装；计时外逐项比较输出。该4374实体作者快照不是运行中14437实体的全图负载，不能作为实际FPS结论。

113、114、115达到3/3。接下来在同一提交版本统一前端与带custom-protocol的原生Release，合并检查Profiler计数／界面、实际DotA连续Scene／Game及复用命令覆盖、相机／resize／透明与资源更新、嵌套和多窗口、Stop／关闭重开。按影响选择core层级、RHI分段缓存及相关宿主／前端检查；不重复未受影响的地图转换与全量资产遍历。原生验证结果仍待登记，完整War3保真、稳定60FPS、LOD和长期驻留继续未完成。

### 第一百一十三至一百一十五阶段合并验证

5e507b6整合113、114、115。前端生产构建3.15秒、带custom-protocol的原生Release构建1分35秒通过；固定程序build-5e507b6/mengine-editor-tauri.exe，SHA256为f13c885af35b04f3fd3d3748ee2f3b30ad8491aeb94a0fbf04b4e909827382d9。receipt.json保留源码及前端摘要。core库37通过、7项手动基准忽略，前端Profiler18通过；114的GPU／宿主检查和已单独执行的两项基准复用既有结果，不重复未改变的GPU夹具及全量资产遍历。

B001/spatial-picking-1792852216644完成6项原生检查：网格热更、父级替换、原点在视野后的可见几何、姿态／锁定选取、透明切换、空节点首次选取。B001/profiler-bundles-1792852694991完成128对象夹具的生产计数及实际语义读数，World Bundle Builds=0、Hits=1、Reused World Draws=1；实际DotA的读数为0／19／4675。两份报告通过，无错误日志、正常退出。场景／姿态、游戏、多窗口与Profiler图像已检查，原始PNG／JSON仅存tmp。

B001/arbitrary-map-1792852278723完整流程通过：实际DotA缓存进入2.302秒、14437实体，连续Scene／Game采样、三次全图选取、进度与返回、Stop及项目关闭重开。Game59.98／Scene58.02FPS，Scene平均原生15.893ms、浏览器paint5.540ms、UI2.171ms；上次完整验收90c5501为Game59.99／Scene58.58FPS、原生16.266ms、UI2.141ms，未证明稳定满帧或UI收益。仍5376对象／5342可见／4675网格指令／1123实例组内对象，无LOD削减。三次动作与选取RPC为173.566／164.092／160.143ms，不是物理输入延迟。错误日志断言在关闭重开前；后续重开场景及新Game图像单独通过。

240个Scene完成帧中182帧复用分段，逐帧复用命令均值1079.458、范围0–4675；Game为99帧、均值40.654。113的整份缓存诊断Scene仅4帧复用，但两种粒度不同，不能把帧数差当成同一种命中率。当前Scene覆盖均值仍不高。最新一个Scene样本的层级／世界编码为0.139／2.745ms，Game层级为1.136ms；均为单帧，不代表这些阶段的持续均值。

B001/map-session-1792852382058的7项多窗口／Stop后重启检查通过，Scene57.43／Game56.06FPS、平均原生8.495／10.065ms；前次57.77／55.66FPS。Scene浏览器paint3.730ms、UI0.8505ms（前次0.8518），仍未稳定60。Scene／Game分别覆盖301／273次浏览器绘制，各240个原生间隔；分段复用发生于18／236帧。相同程序的四份原生报告均正常退出，QA编辑器与发现文件已关闭，WebView的EPERM缓存保留，用户64664未重启。assert-ranges-hierarchy-batch.py逐项核对帧计数、分段覆盖与paint六段之和／加权；ranges-hierarchy-batch-runtime-summary.json保留结果与限制。

本轮发现旧内存采样的PID父链可混入PID复用前的系统进程：DotA报告中csrss45480／winlogon20360于10月23日创建，却沿已复用的父PID32984进入10月24日的QA进程树。原始数字保留，但本批不用于驻留比较；采用旧采样器的历史数据也需按新口径复测。sample-native-qa-memory.ps1改为校验根与每级父子创建时间，并在读取内存后再次核对进程身份，输出samplingSchemaVersion=2及创建时间；只统计可验证的存活父链，孤儿进程排除，working set仍可能重复计算共享页。5个定向场景通过，覆盖父PID复用、逆序清单、根身份失效和CIM时间精度；现有64664的只读实机采样仅包含编辑器与6个WebView进程。没有重跑已通过的地图／多窗口流程，新口径的Stop与长期驻留比较保留待测。

本批功能与连续帧采样范围完成，新独立任务计数0/3；内存比较仍在待测队列。复现日志ranges-hierarchy-batch-*及memory-identity-*均位于tmp/docs-artifacts/editor-performance-risk。下一步继续定位实际分段失效与网格源校验尖峰、Game层级变化及Scene整帧成本；稳定60FPS、长期驻留、LOD、姿态聚焦／alpha选取、完整JASS／DotA玩法及War3保真尚未完成。

第一百一十五阶段补充：致密世界的局部层级更新使用紧凑父子索引，只重新解析数值变化节点及其活动后代；原生版本变化但Transform位模式及Parent未变时继续共享只读结果。逐项检查全部存活实体的顺序、代次、活动状态和稳定版本。父级／活动／代次／顺序／世界变化、自定义Any、稀疏槽、小于256实体或变化范围超过ceil(实体数/8)时保留完整解析。局部变化导致的大子树回退可继续复用已验证的拓扑与子树规模，结构变化清理索引；空世界释放索引。仍需扫描输入，真实数值变化时复制只读节点表，不宣称总复杂度降为仅与变化量相关。变更core的hierarchy cache及两个增量实现／检查文件，Scene的snapshot_world增加实际消费者检查，既有基准只适配解析器的retained参数。

17项core层级检查及1项真实SharedSnapshotWorld消费检查通过，普通检查忽略5项手动基准；新增基准另行执行通过。覆盖64轮局部／父子重叠更新、移除／恢复Transform、无效浮点、旧帧独立、失活／环／代次／顺序／世界切换、自定义动态投影、大子树与多个小分支合计越限、重复大子树更新不重建拓扑，以及镜像只改网格姿态仍共享结果、真实Transform变化正确更新。镜像apply_record会重新安装变化实体的组件，因此其未变化Transform也可能提升版本；本项在消费端核对实际原生值，不改变镜像写入或普通实体版本语义。

以缓存DotA的14437实体地图Scenes/Main.mscene为输入，固定f68f6ce入口对照、独立预热缓存、9组每组40帧，计时外逐项核对完整结果。旧／新CPU中位数：无变化0.039442／0.046270ms，64个Transform只变版本1.005273／0.050630ms，单节点数值变化0.967712／0.486862ms，小分支0.945395／0.467913ms，大分支1.157375／1.165285ms，密集更新2.078507／1.959693ms。单节点及小分支含预热各440次使用增量解析；大分支和密集更新均走完整路径。该固定地图输入不是持续播放FPS或GPU测量，密集路径的样本差不外推收益。命令：设置MENGINE_HIERARCHY_PROJECT及MENGINE_HIERARCHY_SCENE后运行cargo test -p mengine-core --release benchmark_sparse_hierarchy_frames -- --ignored --nocapture；日志sparse-hierarchy-{tests,map-benchmark,mirror-test}.log与输入／源码摘要在tmp/docs-artifacts/editor-performance-risk。

本补充同属115，不新增独立任务，计数仍0/3。实际Game／Scene、多窗口、相机／父子活动切换与动画热更的原生集成随下一批合并；最近完整原生结果仍为5e507b6的DotA58.02／59.98FPS，未把该结果归给补充实现。新口径内存驻留比较继续待测。

### 第一百一十六阶段／编辑器新批次任务1/3：播放镜像按组件更新

变更mengine-scene的snapshot_world.rs／entity_reference.rs及新增snapshot_world_component_tests.rs。普通内建组件的唯一源记录比较前后组件JSON，只移除已删除的组件、替换变化值，保留未变化的Transform和其他数据；名字、活动／兄弟顺序、标签及层仍正确更新。替换无效值前移除旧typed组件，保留既有序列化数据行为。带实体引用、TimelineDirector、引用字段注解、别名、未知组件或显式Name／Parent／Children的记录沿用完整应用，保留引用重映射和整份记录错误处理。重复源ID记录完整应用，并跟踪其组件基线是否可靠；后续唯一记录完整重建后恢复组件增量，删除源ID时清理该状态。实体／源ID映射、遍历顺序、父子维护与时间／选择元数据路径保持完整。

12项镜像定向检查通过，普通入口忽略2项手动基准；新基准单独执行通过。包含新增4项与固定9f352cb实现的逐项对照，覆盖组件增删、无效typed替换／恢复、名字来源、别名／未知数据、父子／活动／顺序／代次／反向更新、相同JSON的新Arc无世界写入、重复ID转回唯一记录及状态释放。13种独立相机／UI回调字段各自验证目标删除与恢复，另核对Timeline和动态注解错误恢复；比较完整规范化世界、缓存名字及native到源ID的映射。既有115镜像消费检查仍通过，未变化Transform保持只读层级结果共享。证据component-delta-world-tests.log；初始重复记录差异与基准缺省position夹具的诊断日志单独保留，未修改失败日志冒充通过。

14437实体地图输入、固定9f352cb入口、独立预热镜像、9组每组40次交替更新，计时外核对全部值与源ID映射。旧／新同步CPU中位数：无记录变化0.275298／0.286840ms，64条网格变化0.475627／0.331977ms，64条Transform变化0.456593／0.322547ms，512条网格变化2.586083／0.963520ms，64条名字／标签／层变化0.454575／0.321267ms。测量不含脚本、IPC、层级构建和GPU，不是实际FPS；静态样本增加0.011542ms。设置MENGINE_HIERARCHY_PROJECT及MENGINE_HIERARCHY_SCENE后运行cargo test -p mengine-scene --release --lib benchmark_snapshot_component_deltas -- --ignored --nocapture，日志及输入／源码摘要component-delta-world-*位于tmp/docs-artifacts/editor-performance-risk。

当前独立批次1/3，115稀疏层级补充一并待原生集成。第三项后统一构建，验证实际DotA／多窗口连续帧、姿态／材质／组件增删、实体引用和UI事件／Timeline、选择／父子切换、Pause／Step／Stop及项目关闭重开；使用版本2采样器继续Stop／长期驻留比较。本次未重跑整库测试、完整地图QA或Tauri构建，最新完整原生验收仍为5e507b6。稳定60FPS、LOD与完整War3保真继续未完成。

### 第一百一十七阶段／编辑器新批次任务2/3：播放Scene复用覆盖层Canvas

变更Viewport.tsx、uiLayout.ts及3份相关检查。原生3D Scene在播放时也使用既有单覆盖层Canvas的布局与整张纹理投影缓存；保留每帧相机／视口投影、独立逐Graphic命中几何、选择框和Canvas名称。UI记录、逻辑分辨率、选择、资源事件或250ms异步资源刷新使相应缓存失效。Spine／Effekseer、展开下拉、Canvas遮罩、多Canvas及Camera／WorldSpace继续沿用逐图元路径。ColorTint尚未到达目标色时通知缓存逐帧重绘，结束后恢复像素复用；SpriteSwap的Scene命中数据直接解析当前Normal／Disabled纹理，不依赖逐图元绘制写回。

新增检查先在旧代码复现播放状态没有surface。42项针对性前端检查、4项既有投影兼容检查及TypeScript通过。覆盖真实生产准备分支、40次无关播放记录变化、相机／尺寸立即重新投影、选择／分辨率／资源刷新、编辑／播放与非原生模式转换、7类回退及恢复、禁用SpriteSwap命中源，以及ColorTint连续采样和结束后复用。命令：node --test packages/editor/tests/{nativePlaySceneUi,nativeSceneUiReuse,canvasRenderer,sceneCanvasProjection,uiMultiCanvasLayout}.test.mjs（PowerShell逐项传入文件名）；兼容检查用canvasRenderModes.test.mjs的single overlay Canvas surfaces、large offscreen text、Canvas masks retain、projected Canvas selection名称筛选。日志play-scene-ui-{before,tests,typecheck,layout-compatibility}.log位于tmp/docs-artifacts/editor-performance-risk。

独立Chrome夹具执行生产准备／光栅代码及实际AMD RX6800XT／ANGLE D3D11 WebGL。50次缓存与强制重新光栅化的完整RGBA对照通过，逐项核对命中几何和实际选取；包含相机、resize、选择、文字、分辨率、250ms刷新、资源清理和近面裁切。最初41个UI未变的播放帧只准备一次覆盖层、上传一次纹理并执行一次GPU投影，画面仍每帧合成；全部50个状态共9次GPU投影／7次上传，强制重新光栅化参考为50／50。该夹具不是完整编辑器地图、CPU耗时或FPS测量。截图已检查，报告、PNG、源码摘要及复现脚本保存在tmp/docs-artifacts/editor-performance-risk/play-scene-ui-gpu-1792859134602及verify-play-scene-ui-gpu.mjs；两次早期夹具路由／比较元数据诊断保留原始失败证据。

本项修复播放路径的缓存缺口，作为独立任务117；当前116、117为2/3。第三项后统一正确Release，测量实际DotA的Scene UI／paint／原生连续帧及Game、多窗口，并复验按钮变化／自定义动画／遮罩、resize／旋转／选择、Pause／Step／Stop／重开；与115稀疏补充、116组件增量及版本2驻留采样一起集成。本次未重跑完整地图QA、Tauri构建或全量资产；最新完整原生结果仍为5e507b6，尚不能证明本项提高地图FPS。

### 第一百一十八阶段／编辑器新批次任务3/3：相邻帧节点查询结果复用

变更mengine-script的asset_nodes.rs及新增asset_nodes_cache_tests.rs。连续帧查询同一来源、姿态、采样率及完整options时复用已序列化结果；每次请求仍规范化项目和文件路径，每帧首次使用来源仍验证main／buffer依赖，失效时移除来源及全部结果后重新加载。相机与attachmentsOnly参与原有精确键，不复用不同请求；项目切换清空缓存。未在相邻帧使用的结果于第二次begin_frame清理，仍受每来源128条／512KiB结果字符串及既有来源数量／文件字节预算约束。返回值仍独立复制，未取消VM解析或文件检查。

V8与QuickJS各7项定向检查通过，普通入口各忽略1项手动基准；基准另行执行通过。覆盖连续40帧复用、闲置释放、epoch回绕、main／外部buffer修改及删除恢复、项目切换、同帧主文件删除仍拒绝、姿态／采样率／相机／options隔离、条目数及大于512KiB结果不入缓存；既有ScriptHost计数、路径边界及API封装继续通过。命令：cargo test -p mengine-script --release --lib asset_nodes -- --nocapture，另以--no-default-features --features quickjs-runtime执行同一筛选；手动入口benchmark_adjacent_node_query_results -- --ignored --nocapture。日志node-result-cache-{tests,quickjs-tests,benchmark}.log在tmp/docs-artifacts/editor-performance-risk。

基准使用Frostbound两份human模型目录的7个不同模型首部件，包含建筑、狮鹫／龙鹰及肖像；独立预热缓存、48帧、9组交错CPU样本，完整输出逐项相等。对照保留b14cc1d每帧清空结果的策略，其余查询路径相同。旧／新每帧查询CPU中位数：姿态不变0.925219／0.855321ms，两个渲染帧共用姿态0.969825／0.916344ms，姿态持续变化0.898900／0.905762ms，相机持续变化0.839429／0.842096ms。前两项48帧的采样／序列化从336次降为0／168次，后两项仍336次；持续变化的增加分别为0.006863／0.002667ms。含路径与依赖校验和缓存维护，不含VM、脚本玩法、渲染或FPS。早期仅建筑部件的输入及修正对照清空策略前的诊断日志独立保留，不作为最终结果。

116、117、118达到3/3，开始同版本Release合并验证，115稀疏层级补充一并纳入。待实际DotA的UI／paint／原生连续帧、Game、多窗口、动态UI与空间选取、Pause／Step／Stop／项目重开及版本2内存采样；本项CPU结果不代替地图或长期驻留验收。

### 第一百一十六至一百一十八阶段合并原生结论

统一ec31723的前端与custom-protocol Release，前端构建总计8.78秒（Vite阶段3.19秒）、原生95.15秒；冻结程序SHA256为b4607e7fd76c70ab25e492d2c287e2e6c07e857e9bf3e873c2f09a6bbcd289b6。B001/spatial-picking-1792860232725的6项选取／热更／姿态检查、arbitrary-map-1792860276960的实际DotA导入／连续采样／选取／进度／返回／关闭重开、map-session-1792860355107的7项多窗口／Pause／Step／Stop后编辑及重启、profiler-bundles-1792860445764的小型计数界面检查均通过。四份报告使用同一程序，错误断言为0，正常关闭所属编辑器；DotA错误断言仍在项目关闭重开前，后续重开图像另行检查。Profiler实际地图显示0次构建／19次命中／4675条复用指令。场景、游戏、姿态、多窗口、重新进入和Profiler图像已检查。用户编辑器64664保持运行，QA的WebView缓存EPERM保留，不删除锁定目录。

实际DotA为14437实体，缓存进入2.322秒，仍5376对象／5342可见／4675条世界网格指令／1123实例组内对象，无LOD削减。相较上一完整验收5e507b6，Scene为58.02→59.65FPS、原生平均15.893→15.196ms、浏览器paint5.540→3.525ms、UI2.171→0.347ms；Game为60.00FPS、原生11.693ms。两视图各240个完成间隔，Scene／Game的p95间隔为25.1／22.4ms，仍不能证明稳定满帧。Scene有166帧复用bundle，平均1195.546条指令；Game为98帧、平均40.238条，不能把bundle覆盖当成帧率收益。最新单个Scene样本仍有网格同步7.812ms，其中来源校验5.156ms、文件metadata1.342ms；它们是单帧取证，不是持续均值。

多窗口为7434实体，Scene59.86／Game56.67FPS（上次57.43／56.06），原生平均7.863／9.557ms；Scene paint2.717ms、UI0.296ms（上次UI0.8505ms）。Scene／Game的p95间隔24.4／26.4ms，Game仍未稳定60。逐帧计数、paint分段总和及加权样本由assert-ranges-hierarchy-batch.py校验，两份新profile摘要保留全部字段；component-ui-node-batch-runtime-summary.json另核对四份报告、程序摘要、正常退出和内存口径。没有将单次样本或减少采样次数的CPU基准外推为持续FPS。

版本2内存采样已完成同进程的短流程取证：DotA进程树私有内存关闭前6922.62MiB、关闭工程2288.21MiB、重新打开2868.11MiB，均7个进程。多窗口为起点5258.24MiB／7个进程、三面板7200.43MiB／10个、重载地图7628.28MiB／10个、Stop并停靠6624.68MiB／7个、第二次Stop6382.27MiB／7个（约6.23GiB）。采样逐项核对创建时间、成员类型及私有字节总和；旧PID-only结果不参与比较。两次Stop后仍高于本次起点，尚未证明长期稳定或解决驻留问题；working set不用于求独占内存，孤儿进程不在统计范围。

本批功能／连续帧及版本2短期采样范围完成，下一批独立任务计数0/3。前述115／116的层级、组件／引用／Timeline定向结果及117的动态UI／回退／GPU像素结果按无相关改动复用，本次没有把它们改写为新增原生交互覆盖。原始日志component-ui-node-batch-*、冻结程序与收据build-ec31723、所有PNG／JSON均在tmp/docs-artifacts；docs仅保留结论。后续优先来源校验尖峰与多窗口整帧、Stop后驻留；长期内存、LOD、姿态聚焦／alpha选取及完整JASS／War3保真继续未完成。

### 第一百一十九阶段／编辑器新批次任务1/3：过滤Scene镜像归属播放会话

变更editor-host的play_runtime.rs／scene_snapshot_world.rs及新增play_filtered_scene_tests.rs，Tauri的lib.rs／native_viewport_lifetime.rs同步接入。按隐藏列表与祖先活动状态过滤发布快照，再直接更新播放会话拥有的同一份Scene世界；原始发布快照仍交给回调，Game／Camera Preview保留各自世界。源ID选取映射在Scene镜像锁内完成，包含隐藏／恢复后实体槽代次变化。Stop／重启沿用会话的镜像退役与代次检查，移除项目级FILTERED_PLAY_SCENE_WORLD及重复的完整世界物化；不在Stop重建GPU设备。

37项针对性检查通过：新增3项（含1项真实GPU）、既有3项过滤／编辑镜像、29项播放生命周期及Tauri的2项项目视口释放。普通播放检查另忽略4项既有手动基准，新模块忽略1项新增基准；新增基准已单独执行通过。验证闲置Stop释放记录的Weak引用、忙帧与Stop／重启交错及旧Stop不清除新会话、Game／Preview隔离，以及6阶段隐藏／恢复、Transform／父级／活动修改、反向请求旧revision的完整RGBA和384次选取对照。Tauri测试同时完成当前接入代码的编译；未重跑完整地图QA或打包构建。日志owned-filtered-world-{tests,runtime-compatibility,tauri-compatibility}.log位于tmp/docs-artifacts/editor-performance-risk。

以摘要匹配的14437实体DotA地图快照、独立预热镜像、9组每组40次交错更新作CPU对照，计时后比较完整WorldSnapshot。541d0c2的完整镜像后再过滤策略与当前实现均包含镜像锁、快照释放及回调路径。旧／新中位数：无过滤0.327828／0.311750ms，静态过滤2.516355／2.144865ms，过滤并交替修改64个Transform为2.670120／2.196878ms。过滤场景中渲染镜像实体合计从25188降到10751，消除一份14437实体的完整渲染镜像；这不是进程私有内存字节或实际FPS测量。命令：设置MENGINE_FILTERED_SCENE后运行cargo test -p mengine-editor-host --release --lib benchmark_owned_filtered_scene_world -- --ignored --nocapture；输入与源码摘要为owned-filtered-world-summary.json。调整两路径计时范围前的诊断日志独立保留，不用作最终结论。

当前新批次1/3。第三项后统一原生验证隐藏／恢复、变更父级与活动、普通／过滤Scene及相机预览切换、选取源ID、Pause／Step／Stop与项目关闭重开，并以版本2采样重复Stop驻留。最近完整原生程序仍为ec31723，本项尚未证明其可回收多少进程内存；长期驻留、来源校验尖峰、多窗口稳定60、LOD和完整War3保真继续待办。

### 第一百二十阶段／编辑器新批次任务2/3：区间计算世界包围盒

变更RHI的spatial.rs及新增spatial_bounds_tests.rs。仿射矩阵按各输出分量的系数符号选择局部边界端点，以两组向量计算世界最小／最大值，沿用glam transform_point3的乘法与加法顺序。保留旋转、父级剪切、非均匀与负缩放；退化／反向局部边界、非有限值和溢出的处理与八角点参照一致。非仿射矩阵继续沿用角点路径及其断言行为。每次仍读取当前网格边界和最终model，不新增跨帧缓存、不改变八叉树或相机／阴影查询规则。

默认向量后端10项空间检查、标量后端4项兼容检查通过；普通入口分别忽略2／1项手动基准，新区间基准单独执行通过。覆盖100000组确定性有限浮点输入（含输出溢出）、旋转／剪切／镜像／零尺度、反向与零尺寸边界、subnormal／极值／NaN／Infinity及抵消、非仿射回退，并比较八叉树查询和移动／未知边界变化。命令：cargo test -p mengine-rhi --release --lib spatial:: -- --nocapture；标量兼容用--features glam/scalar-math筛选spatial::bounds_tests。日志interval-bounds-{tests,scalar-tests}.log在tmp/docs-artifacts/editor-performance-risk。

10000对象的固定CPU微基准，两个预热步骤后9组交错样本、每组100次，完整输出与原八角点计算逐项相等。轴对齐旧／新为0.348030／0.146317ms，旋转／剪切／镜像为0.343235／0.144550ms。包括输出数组写入，不是实际地图、GPU或FPS测量；输入是固定代理边界和矩阵，没有重新遍历地图资产。手动入口benchmark_interval_bounds -- --ignored --nocapture，结果及源码摘要interval-bounds-*均保存在tmp。

当前119、120为2/3。第三项后统一原生构建，验证实际DotA／多窗口连续帧、动态姿态和网格替换、相机／阴影裁剪、负缩放／父级变化、选取及Stop／重开；119的驻留验证一并执行。最近完整原生验收仍为ec31723，尚不能据微基准声称实际满帧或长期内存已解决。

### 第一百二十一阶段／编辑器新批次任务3/3：对象缓冲复用与局部上传

变更RHI的renderer.rs，新增object_packets.rs和object_packet_tests.rs。每次仍按当前模型、材质和阴影参数计算完整uniform，复用最近排队上传的字节镜像，逐槽比较后合并上传范围；相邻间隔最多256字节、最多8段，变化超过一半或分散过多时完整上传。每个Renderer最多保留8MiB逻辑字节镜像，不保存场景或材质所有者；空列表和超预算释放镜像，超预算沿用完整打包路径。对象GPU缓冲替换和未完成准备使下次完整上传，缩小／增长及嵌入Scene视图按当前内容同步。

3项定向检查通过，普通入口忽略1项手动基准，基准另行执行通过。包含字节镜像、padding、局部与乱序范围、容量／清空／超预算、准备中断；真实GPU在indexed storage与dynamic uniform两种布局完成11阶段各3帧，共66帧完整RGBA对照，涵盖材质／阴影、旋转／剪切／负缩放、可见性与槽顺序、resize、增减对象、网格替换、清空恢复及独立嵌入Scene图像，GPU错误作用域无错误。命令：cargo test -p mengine-rhi --release --lib object_packet_tests -- --nocapture；手动入口benchmark_object_packets -- --ignored --nocapture。日志object-packet-{tests,benchmark}.log保存在tmp/docs-artifacts/editor-performance-risk。

基准使用5376个全部可见的代理对象、64×64离屏目标、两个独立预热Renderer，9组交错有效样本、每组8帧；计时为生产object_uniform_ms阶段，包含实际queue.write_buffer，每帧GPU排空和完整像素比较放在计时之外。旧完整打包／新路径中位数：不变0.659475／0.187038ms、64个模型交替0.668663／0.182663ms、64份材质交替0.652538／0.165525ms、全部模型交替0.618513／0.195613ms。每帧上传从2666496字节分别降到0／31744／31744／2666496字节，保留镜像2666496字节。这是代理几何提交阶段测量，不是实际地图FPS或进程内存结果。

119、120、121达到3/3，提交后统一custom-protocol Release验证：真实DotA及多窗口连续帧、普通／隐藏Scene与源ID选取、材质／姿态／父级负缩放／相机阴影、resize、Pause／Step／Stop／重启、项目关闭重开及版本2内存采样。最近完整原生验收仍ec31723；待本批实际结果后更新结论，稳定60、长期驻留、LOD和完整War3保真继续待办。

### 第一百一十九至一百二十一阶段合并原生结论

统一13ef6a4前端与custom-protocol Release，前端构建8.77秒（Vite3.16秒）、原生80.85秒；冻结程序SHA256为8f716d168dc18f705936671c9cd3e049462202a3d2d79dab0e8ff56880311dc4。B001/spatial-picking-1792866406162的7项空间／播放选取检查、arbitrary-map-1792866460175的实际DotA流程、map-session-1792866532074的7项多窗口与重启检查、profiler-bundles-1792866601668均通过，使用同一程序并正常退出。原生错误断言为0；DotA错误断言位于关闭重开前，重开图像另行检查。新增--play-filter-cases在Stop之间配置子节点／父分支隐藏，验证新播放会话的过滤、恢复完整像素、源ID选取和Game像素隔离，以及编辑父级负缩放后再次Play的选取。播放中的同会话过滤变化由119的GPU定向结果覆盖，不将它改写为本次原生UI覆盖。前期夹具／命令模式诊断报告保留失败状态，仅上述最终报告用于验收。用户编辑器64664保持运行；本批结束仅该编辑器存活。

实际DotA14437实体，缓存进入2.334秒，Scene60.06／Game59.97FPS、原生平均14.861／11.678ms；上一完整ec31723为59.65／60.00FPS、15.196／11.693ms。相同5376对象／5342可见／4675条世界网格调用／1123实例组内对象，无LOD削减。Scene浏览器paint4.080ms、UI0.401ms，上次3.525／0.347ms，未证明浏览器阶段改善。两视图各240个完成间隔，p95为24.4／22.1ms，仍不能证明稳定60。最新单个Scene的对象参数0.384ms、来源校验5.526ms、metadata1.247ms、网格同步8.061ms，均为单样本而非阶段均值。实际Profiler仍显示0构建／19命中／4675条复用指令。

多窗口7434实体，Scene59.20／Game55.56FPS、原生8.106／9.667ms；上次59.86／56.67FPS、7.863／9.557ms，本次没有证明多窗口整帧改善。p95间隔26.5／29.0ms，Scene paint2.881ms、UI0.296ms。assert-ranges-hierarchy-batch.py核对实际逐帧bundle计数、paint分段总和与加权样本；summarize-object-packet-batch.py核对四份报告、EXE摘要、正常退出与版本2内存身份和求和，输出object-packet-batch-runtime-summary.json。对象参数局部上传的收益以121的交错代理几何对照为依据，不能用单次地图采样代替因果对照。

版本2短期内存：DotA进程树私有内存关闭前6409.36MiB、关闭工程2293.11MiB、重开2833.03MiB，均7进程；多窗口起点5265.91MiB／7进程、三面板6874.74MiB／10进程、地图重载7682.64MiB／10进程、Stop停靠6218.13MiB／7进程、第二次Stop6122.23MiB／7进程（约5.98GiB）。多窗口根进程从4396.14到5184.49MiB，仍高于起点；上批两次Stop为6382.27MiB，但不同运行的短样本不能独立归因或证明长期回收。旧PID-only结果不参与比较，共享working set不当作独占字节，孤儿进程不在采样范围。

本批功能／连续帧和版本2短流程验收完成，下一批独立计数0/3。已检查隐藏恢复、负缩放、实际Scene／Game、相机预览、Profiler和多窗口重启图像；119／120／121无后续产品代码变化，复用其定向结果。冻结程序、收据、原始日志、PNG／JSON均在tmp/docs-artifacts；docs只保留结论。后续继续来源校验尖峰、多窗口整帧与长期驻留，稳定60、LOD、姿态聚焦／alpha选取及完整JASS／War3保真保持待办。

### 第一百二十二阶段／编辑器新批次任务1/3：并行轮询网格来源

变更runtime的meshes.rs，新增mesh_source_poll.rs和mesh_parallel_validation_tests.rs。轮询帧中至少32个被引用的已缓存姿态来源，通过既有JobSystem拆为最多4个校验任务；每个任务串行检查本段文件，全部完成后把有效stamp和prepared状态交给既有单次sync检查表。main和嵌入视图共用结果。Shared与render-only来源继续调用原validate_at，保留请求路径身份、主文件及外部依赖的修改检测；无效来源进入原串行加载、错误和恢复路径。250ms轮询条件、小列表、冷加载和非轮询帧新姿态检测保持原规则，不增加依赖或跨帧校验缓存。source_check_ms记录批次实际墙钟时间，source_checks记录检查来源次数，无效来源可能再次进入串行检查。

20项相关网格检查通过，普通入口忽略4项手动基准；新增手动基准另行执行通过。新增GPU对照用64个来源（各半Shared／render-only），main与嵌入视图有重叠及独立来源，9阶段共18个主视图完整RGBA与原顺序校验一致；同步比较失败列表、attempted、来源集合、采样顶点、上传／淘汰与缓存字节。覆盖正常轮询、不轮询、外部buffer修改、主文件删除恢复、buffer删除恢复及非轮询帧请求新姿态；完成任务后Weak来源引用可释放。其他兼容检查覆盖billboard相机、轮询／热更新、路径和既有资源恢复。命令：cargo test -p mengine-runtime --release --lib meshes:: -- --nocapture --test-threads=1。日志parallel-source-compatibility-tests.log在tmp/docs-artifacts/editor-performance-risk；初版单来源类型检查的日志另行保留。

CPU对照使用已保留的196份DotA自包含GLB文件清单，5376条循环引用、预热后9组交错样本，每组20次。测量当前生产billboard预备路径，包含新增并行预检的对象扫描／去重、stamp表、共同的对象复制及相机key改写；对照只跳过预检，保留原顺序validate_at路径。旧／新每次中位数9.122745／6.088905ms，196个校验stamp与5376个最终mesh key逐项一致。不是实际地图帧率、GPU或进程内存测量，没有重跑全量资产遍历。命令：设置MENGINE_METADATA_PATHS为metadata-probe-paths.txt、MENGINE_METADATA_PROJECT为对应保留工程，运行cargo test -p mengine-runtime --release --lib benchmark_parallel_source_validation -- --ignored --nocapture；最终日志parallel-source-benchmark.log。仅比较底层校验调用的早期原型日志不用于此生产预备路径结论。

当前新批次1/3。第三项后统一custom-protocol Release验证实际DotA／Amazonia及多窗口来源校验尖峰、整帧间隔、模型与外部buffer热更新、选取／相机／预览、Stop／重开及版本2驻留采样；当前原生验收程序仍13ef6a4，本项尚未证明实际满帧改善。JobSystem为既有全局执行器，最多4个任务指每次sync批次，不是全进程线程上限；后续原生验收需关注多窗口并发下的开销。长期内存、LOD及完整War3目标保持待办。

### 第一百二十三阶段／编辑器新批次任务2/3：按播放代次退役Scene选取快照

变更Tauri的lib.rs／native_scene_picking.rs，新增native_scene_picking_lifetime_tests.rs。工程替换、开始Play和Stop后，用当前播放代次更新选取注册表的单调下限，在同一互斥锁内移除更早快照并拒绝旧代次发布；晚到的旧帧不会移除同窗口的新快照，晚到的旧Stop不会倒退下限。token继续递增，项目／窗口归属及既有帧数／字节预算不变。正在读取的Arc快照可完成自身工作，调用者仍按原代次检查拒绝失效查询结果；完成读取后自然释放。工程关闭继续通过既有视口生命周期排空和注册表清空，不重置Renderer或GPU设备。

5项定向检查通过：选取注册表3项（2新增，含1项真实GPU几何），工程关闭／镜像兼容2项。GPU测试从实际离屏提交捕获实体73的三角形，移除Renderer的该网格后由注册表／在途读者持有；退役使注册表测试载荷320→0字节，在途读者仍准确选中73，释放读者后Weak几何及Weak帧失效。新会话的真实几何选中91，旧发布和旧退役不破坏新快照，最终退役释放新几何。线程屏障检查旧发布晚于退役、三个窗口的新快照保留、代次不倒退；既有检查保留窗口／项目隔离、12帧／每窗口3帧／256MiB保守预算及关闭后旧请求失效。命令：cargo test -p mengine-editor-tauri --release --lib native_scene_picking -- --nocapture，以及筛选native_viewport_lifetime。日志pick-generation-{tests,project-compatibility}.log在tmp/docs-artifacts/editor-performance-risk；早期离屏夹具的失败日志保留，不作通过证据。

这是已失效选取快照的所有权修复。注册表预算按帧保守累计几何，释放的唯一几何字节取决于其他所有者；320字节是定向夹具的逻辑计数，不是实际地图内存收益，256MiB预算也不能解释全部约5.98GiB驻留。当前122、123为2/3，第三项后统一原生验证实际Scene选取、隐藏恢复／项目切换、Stop／再次Play及多窗口长驻留，122的来源校验和并发路径一并合并。最近原生验收仍为13ef6a4，长期内存、稳定60、LOD和完整War3保真继续待办。

### 第一百二十四阶段／编辑器新批次任务3/3：普通UI文件纹理驻留预算

变更runtime的textures.rs，新增ui_texture_retention.rs和ui_texture_retention_tests.rs。普通UI文件纹理记录最近使用帧及成功上传的RGBA8逻辑字节；超过120个渲染帧闲置，或缓存超过128项／64MiB时，优先移除闲置最久的GPU纹理及其attempt记录，再次出现按既有路径加载。当前帧引用始终保留，当前资源本身超过预算时允许超出，预算约束可回收闲置项。工程根变化把旧拥有项排队，在下次sync开始时移除；invalidate后仍保留GPU所有权记录，闲置淘汰不遗漏。字体、相机视图和white保留既有独立路径，3D材质与UI材质变体继续各自管理。文件stamp检查及加载失败时保留现有纹理的行为不变，不改变alpha命中缓存。

6项针对性检查通过：3新增（2项GPU）及3项材质／Sprite／UI材质兼容。覆盖帧龄边界、epoch回绕、数量／字节压力与当前帧超预算保护；GPU验证闲置淘汰后返回的完整RGBA一致、invalidate后淘汰、同mtime但长度变化热更新、删除错误去重与恢复、工程切换／清空，以及字体／相机／3D材质隔离。130份1×2纹理当前全需时保留130份，下一帧仅引用1份后保留128份，两项闲置GPU资源确认已移除，剩余RGBA8逻辑载荷1024字节。这是夹具资源检查，不是进程或驱动分配字节。命令：cargo test -p mengine-runtime --release --lib ui_texture_retention -- --nocapture --test-threads=1；兼容筛选material_sync_preserves_variants_hot_reload_removal_and_project_ownership、sprite_subresources_compose_uvs_and_share_the_base_texture_batch_key、sparse_ui_material_textures_stay_warm_but_the_cache_is_bounded。日志ui-texture-retention-{tests,material-compatibility,sprite-compatibility,custom-compatibility}.log均在tmp/docs-artifacts/editor-performance-risk。

122、123、124达到3/3，提交后统一custom-protocol Release验证实际DotA、Amazonia、多窗口、Scene选取／Stop重启、来源校验并发及帧间隔、菜单／地图纹理返回与热更新，并增加同进程多轮Stop驻留采样。当前最近原生程序仍13ef6a4，尚未据预算或夹具声称实际内存下降；隐藏视图不产生渲染帧时不推进120帧闲置计数，长期驻留、稳定60、LOD和完整War3目标继续待办。

### 第一百二十二至一百二十四阶段合并原生结论

统一036f284前端与custom-protocol Release，前端构建8.64秒（Vite3.21秒）、原生78.72秒；冻结程序SHA256为071f5825b9ae7ccae48747e6ce447e07516548965fd739bf02fa2286fc5707d7。B001/spatial-picking-1792868773656的7项选取／隐藏恢复／跨Play代次检查、arbitrary-map-1792868810072的实际DotA流程、map-session-1792868881400的7项多窗口及3轮延伸流程、profiler-bundles-1792869083299均通过并正常退出，使用同一程序、错误断言为0。DotA错误断言仍位于关闭重开前，重开图像另行检查。已检查真实Scene／Game／相机预览、Profiler、菜单重开、多窗口、各轮Amazonia和负缩放重启图像。用户编辑器64664保持运行；验证结束仅该编辑器存活。

DotA14437实体，缓存进入3.312秒，上次同流程2.334秒，本次没有证明进入速度改善。Scene59.84／Game60.01FPS、原生平均14.771／11.415ms，上次13ef6a4为60.06／59.97FPS、14.861／11.678ms。相同5376对象／5342可见／4675调用／1123实例组内对象，无LOD削减。Scene paint3.836ms、UI0.384ms；两视图各240个完成间隔，p95为25.6／23.2ms，上次24.4／22.1ms，仍未稳定60。最新单个Game有7次来源校验／0.509ms；最新Scene未发生来源校验，不能把它写成校验平均0ms或尖峰已消失。122的CPU对照按其定向结果保留，不由本次单样本推断阶段收益。实际Profiler仍0构建／19命中／4675复用指令。

多窗口7434实体，Scene59.19／Game56.24FPS、原生8.081／9.343ms，上次59.20／55.56FPS、8.106／9.667ms；p95间隔25.6／27.1ms，仍未稳定满帧。Scene paint2.956ms、UI0.300ms。assert-ranges-hierarchy-batch.py核对逐帧计数与paint分段／加权样本；summarize-source-pick-ui-batch.py核对四份报告、程序摘要、正常退出、版本2进程身份／求和及延伸采样阶段，输出source-pick-ui-batch-runtime-summary.json。没有将本次小幅整帧差异归因于单个改动。

新增qa-frost-map-session.mjs --residency-cycles 3，在同一进程内额外三次进入Amazonia，每次运行15秒、Stop恢复作者内容、空闲20秒后采样。每轮约43.95／44.47／44.28秒，整个多窗口流程201.91秒；该参数允许0到5，需搭配--detached-profile-only --restart-after-stop。14份版本2采样的根PID及创建时间一致，三个空闲点均7进程。根进程私有内存依次5247.38／5492.90／5769.68MiB，同等空闲阶段从第一轮到第三轮增加522.30MiB；进程树对应5824.59／6063.64／6392.68MiB，增加568.09MiB。Game各轮live样本姿态缓存均约31.36MiB、4059项，当前已统计逻辑估算约115MiB；它不覆盖全部原生对象和驱动分配，不能据此归因。重复驻留仍增长，长期内存验收未通过，不能把123／124所有权修复写成完整解决。

同次多窗口起点5229.46MiB／7进程、三面板6983.55MiB／10进程、地图重载7804.50MiB／10进程、Stop停靠6706.99MiB／7进程、第二次Stop6486.88MiB／7进程。各延伸轮Stop后再等20秒时部分内存回落，因此使用三个同等空闲点作重复趋势比较。DotA关闭前6788.89MiB、关闭工程2688.39MiB、重开3324.23MiB，均7进程。不同运行的私有内存差异不作单项改动因果对照；旧PID-only结果不参与比较，working set不当独占字节，孤儿进程不在范围。

本批功能／连续帧及延伸采样已执行完，下一批独立计数0/3；重复驻留增长保留在失败／待修队列，优先继续定位其原生所有者或分配保留路径。原始PNG／JSON／日志及build-036f284收据都在tmp/docs-artifacts，docs只保存结论。稳定60、多窗口整帧、来源校验尖峰、长期内存、LOD、姿态聚焦／alpha选取和完整JASS／War3保真继续待办。


### 第一百二十五阶段／编辑器新批次任务1/3：原生渲染包资源退役

工作区通过 Cargo.toml／Cargo.lock 固定使用 third_party/wgpu 的 24.0.5 副本。上游 gfx-rs/wgpu 的 99e6524b2b03cc35733f199bb5cb28787e8d42de 提交、crates.io 包校验值、179份原始文件哈希及双许可证均保留，维护入口 README-MENGINE.md。上游原生 CoreRenderBundle 只保存ID，没有释放实现；API句柄消失后，core表仍持有渲染包及其材质纹理。补丁仅让该包装保存context，在最后一个API句柄释放时调用 render_bundle_drop。已提交命令的core跟踪器保留正常所有权，不提前销毁纹理，不增加GPU等待，不改变缓存容量／淘汰规则。

新增RHI的 material_texture_lifetime_tests.rs 及模块入口。2项真实GPU回归通过：上传／提交后不先等待GPU即移除纹理，12个空帧及完成等待后，连续4轮分配均归零；另验证两个克隆句柄、跨线程最终释放，以及同路径线性／sRGB变体分别退役。修复前最小复现失败：引擎包缓存已为空，仍保留1份384KiB材质分配；关闭包缓存的4轮对照均归零。既有 cached_world_bundles_preserve_dynamic_pixels_and_resource_replacements 也通过，覆盖动态uniform／相机／材质、纹理／网格／环境热更新、粒子及完整RGBA对照。命令：cargo test -p mengine-rhi --release --lib material_texture_lifetime -- --nocapture；兼容检查按上述完整函数名筛选。日志 material-texture-lifetime-{before,tests}.log、material-texture-no-bundles-before.log、material-texture-pixel-compatibility.log 均在 tmp/docs-artifacts/editor-performance-risk。

保留的Amazonia工程用于同条件单视口诊断：每轮60个VM步、Stop后121个作者场景帧及20秒空闲，共3轮，不含WebView或IPC。修复前材质GPU分配40／57／74份、107.1875／207.375／307.5625MiB；修复后均31份／67.25MiB，所有GPU分配项数均2132，当前材质缓存均30彩色／1数据／20绑定。活跃GPU总分配467.3125／469.125／469.0625MiB，剩余差异来自其他标签。修复前后进程首末空闲私有内存仍分别增加276.1914／277.7422MiB，没有据纹理释放声称整个进程驻留改善。它与旧930步探针不是同负载；本地 native-gpu-texture-lifetime{,-after}.log、material-texture-probe-summary.json 保留具体数据。临时allocator诊断接口已从产品移除，诊断补丁及独立探针源码只保存在tmp。

前端构建及custom-protocol原生Release已完成，原生81秒；已知失败的原生多窗口／3轮Stop驻留范围已复核，见下段。全批其他地图／选取／Profiler检查待累计3项后合并执行，当前1/3。风险为所有原生渲染包的退役链路，待批次覆盖实际DotA、Scene／Game／相机预览、隐藏恢复、热更新、项目关闭／重开及多窗口；完整长期内存、稳定60、LOD和War3保真仍待办。


原生map-session-1792872217387报告通过，10项功能记录包含分离Game重开／追帧、三面板帧、暂停／单步、快捷键、Stop完整作者世界恢复、作者编辑／undo／redo及4次再次Play；错误日志0，进程42340正常退出。冻结程序build-task125/mengine-editor-tauri.exe的SHA256为44e1bd85f13fed4934f786da74e64db07904b68e2f140b46ff370247f9419b37。已核对Scene及第三轮Game真实图像，用户编辑器64664保持运行。临时QA runtime目录存在权限残留，原始报告及目录留在tmp，程序退出与发现文件移除均已确认。

版本2的14份私有内存采样均核对相同根进程PID／创建时间、各子进程创建先后和求和；三个等时空闲点均7进程，每轮实际运行15秒、Stop后空闲20秒。根进程4551.2383／4665.3125／4691.3594MiB，首末仍增加140.1211MiB；进程树5143.8359／5195.3594／5229.0547MiB，首末增加85.2188MiB。此前036f284记录分别增长522.3008／568.0938MiB，但两次运行的私有字节不可直接用于单项因果归因；本次仍未达到长期稳定验收。三面板时6580.5664MiB、重载7499.9375MiB、Stop停靠5885.7930MiB、第二次Stop5855.6680MiB均为本次进程树。material-texture-native-summary.json保留程序摘要、身份核对、功能结果、各阶段及周期；本轮修复完成并登记新批次1/3，剩余驻留增长及稳定60继续跟进。


### 第一百二十六阶段／编辑器新批次任务2/3：材质绑定失效时退役渲染包

变更RHI的renderer.rs／world_bundles.rs，新增material_bundle_retirement_tests.rs。材质纹理成功上传、移除或移除变体时，统一清空材质绑定表和它对应的渲染包。缓存命中要求精确GPU绑定句柄相等；原绑定表清空后，旧包已无法再命中，及时退役可释放其资源所有权。普通帧继续复用现有包，非法上传及移除不存在键保留缓存。已提交命令通过既有core跟踪器持有资源并按原提交生命周期完成。

1项新增GPU回归、125阶段2项GPU生命周期兼容及既有完整RGBA兼容均通过。新增回归在修复前失败：热替换后保留2份材质GPU分配，实际只需要1份；修复后替换、移除变体及移除全部均在0个额外视口帧时释放旧资源，实际命中包、非法上传／空移除保留、红蓝替换及重新加载完整像素相等均已检查。125回归继续覆盖尚未等待GPU的提交退役、4轮分配归零、克隆及跨线程最终释放；完整RGBA回归覆盖动态相机／uniform、网格、纹理、环境与粒子。命令：cargo test -p mengine-rhi --release --lib，分别筛选material_changes_release_obsolete_bundle_textures_before_another_frame、material_texture_lifetime、cached_world_bundles_preserve_dynamic_pixels_and_resource_replacements；日志material-bundle-retirement-{before,after,lifetime-compatibility,pixel-compatibility}.log均在tmp/docs-artifacts/editor-performance-risk。

对同一保留Amazonia工程做修复前后各8轮单视口对照，每轮60个VM步、Stop屏障、121个作者场景帧及20秒空闲，两个独立进程均完成。125版本第2到第8轮私有内存净变化0.5078MiB、范围2052.3906–2068.3477MiB，表明该短负载主要在第二轮预热到平台；它不能证明真实多窗口长期稳定。126版本8轮GPU保留空间均640MiB，125版本为首轮640、后7轮896MiB；两侧每轮活跃材质均31份／67.25MiB、GPU分配项均2132。第2–8轮进程私有均值2059.2160→1798.3488MiB，减少260.8672MiB；新范围1791.4414–1802.8047MiB、首末变化6.0195MiB。该结果是带临时allocator只读诊断的独立进程／单Renderer对照，未覆盖WebView、IPC、多窗口或真实编辑器FPS；不能写成实际编辑器总内存下降260MiB。native-eight-cycle-residency{,-summary}、native-eight-cycle-retirement-after.log及material-bundle-retirement-probe-summary.json保留明细，临时诊断接口已移除。

本轮实现及针对性检查完成，当前125、126为2/3。第三项提交后合并构建同一原生版本，检查实际DotA／Amazonia、Scene／Game／相机预览、热更新、隐藏恢复、Stop／再次Play、关闭工程与多窗口长驻留；剩余完整JASS、War3保真、LOD及稳定60继续待办。


### 第一百二十七阶段／编辑器新批次任务3/3：显示帧浏览器消费者索引

新增viewportBrowserConsumers.ts，在NativeViewportPresentation的已拥有显示帧上惰性建立Light2D、ParticleEmitter2D／3D、TrailRenderer2D及SpineSkeleton的有序实体组。按前一帧相同位置的记录身份复用一字节分类掩码，来源数组只保存WeakRef，记录替换或位置变化即时重新分类。Viewport的Scene准备阶段复用这些组，保留当前帧的激活／变换／模拟／绘制路径；普通可变编辑及Game路径沿用原来源。旧显示帧保持自己拥有的记录与分组，空列表释放分类载荷，缓存不按实体ID跨版本复用。

新增viewportBrowserConsumers.test.mjs的5项检查与原有NativePresentation／flags共22项通过、0跳过，覆盖16种组合、重复ID／顺序、失活记录、多组件、记录替换／旧帧恢复、可变编辑与显示快照隔离、惰性构建、3000个不变记录跨30帧的分类读取复用、GC后旧记录释放。命令：node --expose-gc --test packages/editor/tests/viewportBrowserConsumers.test.mjs packages/editor/tests/nativeViewportPresentation.test.mjs packages/editor/tests/nativeViewportPresentationFlags.test.mjs。前端TypeScript／Vite构建通过。日志browser-consumer-tests.log、browser-consumer-frontend-build.log位于tmp/docs-artifacts/editor-performance-risk。

新增benchmark-frost-browser-consumers.mjs，命令node scripts/benchmark-frost-browser-consumers.mjs；同进程交替对照4次类型筛选与生产索引，每种输入120帧／20帧预热，每帧只测一次首次集合构建并逐项核对相同记录。4374实体作者场景静态0.1121→0.0123ms、1%记录替换0.1236→0.0141ms、全替换0.1075→0.0672ms；7433实体Amazonia对应0.3035→0.0226、0.3063→0.0260、0.2531→0.1352ms。原始browser-consumer-benchmark.json保留来源摘要及全部样本。这是Node集合扫描范围，未覆盖React、激活／变换、特效模拟、IPC或GPU，不能换算为实际2ms世界准备的完整收益或FPS。

125、126、127达到3/3，提交后统一custom-protocol Release执行原生Scene隐藏／恢复／选择、实际DotA、Amazonia多窗口／重启、材质热更新与Profiler包统计，并将同进程Stop驻留延长为5轮。沿用版本2进程身份与等时空闲采样，未完成的长期稳定、满帧、LOD及完整War3保真保留；本批原生结果另记。


### 第一百二十五至一百二十七阶段合并原生结论

统一40be271前端及custom-protocol Release，前端构建8.84秒、原生83秒；冻结程序SHA256为5f544e4ed9244438948039fbba4370cc60f6160888325846f2b8dca0de3f2f40，收据在build-40be271。spatial-picking-1792874358895的7项姿态／热更新／透明切换／跨Play隐藏恢复及源ID选取、arbitrary-map-1792874394955的实际DotA加载／选取／关闭重开、map-session-1792874466542的多窗口／Stop重启及5轮延伸、profiler-bundles-1792874757223四份报告通过，错误断言均0，四个自有测试进程正常退出。DotA的错误断言仍在关闭重开前；重开图像另行核对。已查看DotA Scene／相机预览、重开菜单、Profiler、Amazonia Scene及第五轮Game图像。临时runtime目录权限残留仅保留在tmp，发现文件均已移除；当前用户编辑器64664继续运行。

DotA14437实体，缓存进入2.302秒。Scene59.68／Game59.85FPS，原生平均14.618／11.322ms，p95呈现间隔24.1／21.9ms，仍未稳定60。相同5376对象／5342可见／4675调用／1123实例组内对象，无LOD削减。Scene前端paint3.8358→3.2903ms、world准备2.3049→1.7111ms；Game paint2.7415→2.8611ms、world1.1971→1.2391ms，比较对象为上次036f284同流程，观察值不作单项改动的完整因果归因。原生Profiler界面仍显示0包构建／19命中，小型128对象夹具为0构建／1命中。最新单个Scene来源校验0.182ms，只是单样本，未据此排除校验尖峰。

多窗口7434实体，Scene59.41／Game55.97FPS、原生8.018／9.565ms，p95间隔22.9／26.7ms；上次59.19／56.24FPS、p95为25.6／27.1ms。Scene paint2.9563→2.7185ms、world准备2.0131→1.7201ms；Game paint1.8969→1.9920ms。改善了观察到的Scene准备成本，多窗口Game仍未满帧，不能将局部扫描微基准写成整帧提速。assert-ranges-hierarchy-batch.py核对DotA／多窗口全部呈现计数、paint分段及加权样本，输出ranges-hierarchy-batch-profile-*。

延伸为同一进程5轮Amazonia，每轮运行15秒、Stop后空闲20秒，完整多窗口流程290.71秒。20份版本2采样均核对根PID／创建时间、子进程创建先后、唯一PID及私有字节求和，五个等时空闲点均7进程。根私有内存4600.2344／4678.6836／4696.6250／4715.5117／4699.9805MiB，全程首末增加99.7461MiB；进程树5155.6680／5191.4180／5224.7813／5262.5977／5235.0938MiB，增加79.4258MiB。后三轮根首末增加3.3555MiB、树增加10.3125MiB，呈现预热后平台趋势；这是约5分钟的有界流程，长期稳定尚未证明。较旧版本的重复增长有所收敛，但不同运行／轮数的私有字节不作单项因果对照，旧PID-only数据不参与比较。

同次进程树起点5134.6875MiB／7进程、三面板6754.5938MiB／10进程、重载7231.7422MiB／10进程、Stop停靠5847.2266MiB／7进程、第二次Stop6132.2305MiB／7进程。DotA关闭工程前6062.2500MiB、关闭1996.2148MiB、重开3291.9141MiB，均7进程；对应根进程4744.8477→711.0000→2060.6680MiB。working set不作为独占字节。summarize-bundle-consumer-batch.py核对四份报告、冻结程序、正常退出、版本2身份与求和及5轮场景，输出bundle-consumer-batch-runtime-summary.json；所有PNG／JSON／日志和脚本均保存在tmp/docs-artifacts。

本批功能及上述驻留范围已验证，下一批独立计数0/3。125的活跃纹理泄漏修复、126单视口保留空间对照及127类型扫描微基准按各自证据保留，不扩写为实际多窗口内存或帧率的单项收益。长期驻留、稳定60、来源校验尖峰、LOD、姿态聚焦／alpha选取及完整JASS／War3保真继续待办。


### 第一百二十八阶段／编辑器新批次任务1/3：按材质资源相位分散轮询

变更runtime的materials.rs／material_resolution_tests.rs，新增material_poll_tests.rs。材质、材质实例和Surface Shader保存预计算检查截止时间，按路径散列确定250ms周期中的固定相位，检查完成后设置下一个相位截止时间。缓存命中仅比较当前时间与截止时间。首次加载、显式invalidate和长暂停后的过期检查沿用即时路径；相位只分散连续运行时的文件检查，原有修改时间／加载／错误去重与恢复规则保留。首次常规复查可早于250ms，随后按固定周期执行，避免随帧边界不断漂移；热更新仍在下一次到期访问处理。不同路径／继承父项分别保留来源和截止时间，未引入异步旧结果。

22项材质相关检查通过，3个手动基准默认忽略。新增3项覆盖256个相位在60Hz／2秒内2048次检查、与集中轮询相同总数及单帧18对256的分布，长暂停全部到期、下一截止时间严格在未来且不超过250ms、4000组时钟边界，以及真实材质父项／实例／Shader失效、删除和恢复。已有反射、UI材质、循环／深度、继承与实例隔离及共享可编辑副本检查继续通过；测试直接设置私有截止时间以控制冷／热缓存。命令：cargo test -p mengine-runtime --release --lib materials:: -- --nocapture；日志material-phased-poll-tests.log在tmp/docs-artifacts/editor-performance-risk。

针对保留Amazonia场景286条有效材质路径，3次独立进程、每次同进程交替比较原有按读取年龄检查与固定相位截止时间；60Hz共180帧，前30帧预热，150帧计量，真实文件查询，初末渲染材质载荷逐项相等且无诊断错误。命令：cargo test -p mengine-runtime --release --lib benchmark_phased_material_checks -- --ignored --nocapture --test-threads=1。三次统计的中位数：解析阶段p95 1.7487→0.6325ms、最大值2.3507→0.7739ms、单帧文件检查峰值180→33；平均耗时0.4397→0.5056ms，中位耗时0.2815→0.4932ms，计量窗口内总检查2772→2880。固定周期比受帧边界延后的年龄轮询略多检查，并将检查工作分散到普通帧；该取舍用于降低尖峰，不声称平均CPU或原生FPS已改善。数据、来源SHA及全部样本见material-phased-poll-benchmarks.json／material-phased-poll-summary.json。

本轮实现／针对性检查完成，当前新批次1/3；最近完整原生验收仍为40be271的125–127批次。满3项后验证实际DotA／Amazonia的材质与Shader热更新／错误恢复、连续帧均值及p95、暂停／恢复与跨工程来源隔离。网格来源校验约3ms的独立轮询尖峰、实际多窗口满帧及长时间内存继续待办；不得把局部文件轮询结果写成其已解决。

### 第一百二十九阶段／编辑器新批次任务2/3：已驻留网格引用直接命中

修改runtime的meshes.rs，新增mesh_cached_key_tests.rs。非轮询帧在GPU键去重后，对已尝试且具有使用记录的网格直接更新当前帧龄，省去姿态／公告板引用、扩展名及类别的重复解析。缺少使用记录时走完整路径补建；首次加载、新采样键、失效、来源／外部缓冲变化、每250ms轮询和失败重试沿用既有检查。粒子仍在此路径前排除，不增加跨帧来源快照或放宽路径身份校验。对Windows元数据API的既有对照没有发现收益，本项没有修改该校验链。

新增2项GPU检查通过：10个阶段的主／嵌入视图完整RGBA、上传／检查次数、使用记录与错误恢复逐项相等，覆盖普通网格、姿态、公告板、地形、拼接、空／无效引用、显式失效、工程切换和删除恢复；预算检查确认当前网格保持驻留、未使用网格退役。既有main_and_nested_views_keep_used_sources_while_evicting_stale_meshes复测通过，确认缺少使用记录时补建；另外19项既有网格检查通过。日志cached-mesh-key-tests.log、cached-mesh-residency-regression.log及cached-mesh-compatibility-tests.log保存在tmp/docs-artifacts/editor-performance-risk，后者保留边界修复前的失败记录，最终复测见单独日志。命令：cargo test -p mengine-runtime --release --lib meshes::cached_key_tests -- --nocapture --test-threads=1；既有回归按完整名称单独执行。

手动benchmark_cached_mesh_key_traversal通过，同一生产函数仅在测试中切换提前命中分支，基线不执行新增查找，9组计量／2组预热，每组200帧且交替顺序。只预置合法类别的已尝试键和零字节使用记录，不加载地图几何。作者Amazonia2747对象／246键中位数0.136739→0.110548ms，作者场景219对象／156键0.038187→0.021282ms；保留实际DotA导入场景5376对象／177键0.176102→0.161644ms。不是实际Game运行、GPU或FPS测量，来源校验约3ms的尖峰仍待解决。cached-mesh-key-summary.json记录输入场景与源码SHA和全部样本，cached-mesh-key-benchmark.log保存原始结果。复现命令cargo test -p mengine-runtime --release --lib benchmark_cached_mesh_key_traversal -- --ignored --nocapture --test-threads=1；MENGINE_CACHED_KEY_PROJECT与MENGINE_CACHED_KEY_SCENE可指定保留项目及场景，本次DotA为arbitrary-map-1792808418421/sample下user-v2-4491bb39adc21485c832cb95648faf352261e2df0242862bc82a17830b60d001/Scenes/Main.mscene。

当前128、129为2/3；第三项后统一原生验证实际地图连续帧、热更新／失效、多视图公告板、缓存预算／Stop重启，以及材质相位与此命中路径的集成。最近完整原生版本仍40be271，保持来源尖峰、多窗口稳定60、长时间驻留、LOD与完整War3保真待办。

### 第一百三十阶段／编辑器新批次任务3/3：网格来源四组常规复查

修改runtime的meshes.rs／mesh_source_poll.rs，新增mesh_source_poll_tests.rs。已缓存来源在同步记录后设置首次250ms截止时间，此后按路径散列分为四组固定相位；每次完成后设置未来不超过250ms的截止时间。大批检查仍使用最多4个既有JobSystem任务并同步等待。每250ms从当前对象更新请求路径列表，新加载来源补入列表；期间检查最近使用的来源，下一次更新移除未再使用的路径。列表只持有路径，不持有模型／GPU所有者，项目切换、显式失效和来源淘汰同步清理相关状态。失效来源先清除旧采样／相机键，再走既有加载和错误恢复。新姿态继续即时验证全部依赖，过期暂停恢复仍当帧检查全部到期来源，不延后以隐藏开销；路径身份和文件元数据查询规则不变。

cargo test -p mengine-runtime --release --lib meshes:: -- --nocapture --test-threads=1最终24通过、0失败、6个手动基准忽略，日志phased-pose-source-compatibility-tests.log。新增检查覆盖4000组截止边界、四相位分配、主／嵌入视图9阶段完整RGBA、Shared／render-only来源、非全局轮询时的主文件变化与删除恢复、新姿态立即验证、全部过期来源、显式失效、项目切换、近期来源列表更新及Weak释放；既有缓存预算、外部缓冲、公告板、重复键与129相关网格边界继续通过。新增qa-runtime-resource-poll.mjs，node --check通过；该原生夹具将验证父材质／实例／自定义Shader编辑与恢复、父文件删除后恢复的真实像素，结果待本批执行。

手动benchmark_phased_pose_source_checks使用保留DotA项目196份GLB／5376循环引用，三个独立进程、每个同进程交替比较原有集中轮询与四相位生产路径；60Hz共180帧、30帧预热、150帧计量，实际文件查询及公告板准备，所有准备键一致且无来源加载／重用。三次统计中位数：p95 4.0424→1.8615ms，平均0.939429→1.027189ms，单帧来源检查峰值196→52；最大值中位数17.2152→18.1641ms，未改善。集中轮询总检查为1764／1960／1960，四相位均1960；固定相位与受帧延迟影响的年龄轮询存在次数差异。平均增加约0.088ms，属于平滑常规尖峰的取舍，不能据此声称平均CPU、实际FPS或全部最大延迟已改善。原始三份phased-pose-source-benchmark-{1,2,3}.log、全部样本、源码和196份输入SHA记录在phased-pose-source-benchmarks.json／phased-pose-source-summary.json，均在tmp/docs-artifacts/editor-performance-risk。未编号单份benchmark.log为探索输入，不作为最终数据。命令cargo test -p mengine-runtime --release --lib benchmark_phased_pose_source_checks -- --ignored --nocapture --test-threads=1，MENGINE_METADATA_PROJECT／MENGINE_METADATA_PATHS使用既有保留项目与metadata-probe-paths.txt。

128、129、130达到3/3，提交后统一构建custom-protocol Release并执行来源／材质热更新夹具、Scene空间选取与隐藏恢复、实际DotA加载／选取／关闭重开、多窗口／Stop重启及5轮驻留、Profiler界面。连续帧均值／p95及原生来源检查以该集成版本报告为准；五轮为有界流程，长期内存、稳定60、LOD与完整JASS／War3保真仍待完成。

### 第一百二十八至一百三十阶段合并原生结论

统一ee33d5f前端与custom-protocol Release，Vite构建3.15秒、原生81秒；冻结程序SHA256为72423c5966ff911a2d578a228c12ae15696901a7d65b05a2e31c2fa593aeaa64，收据在build-ee33d5f。resource-poll-1792880316572的4组材质／实例／Shader／父项删除恢复与10次像素转换，spatial-picking-1792880330154的7项空间／姿态／透明切换／跨Play隐藏恢复，arbitrary-map-1792880366417的实际DotA，map-session-1792880437748的多窗口／Stop重启及5轮延伸，profiler-bundles-1792880729639共五份报告通过，五个自有测试进程均正常退出。首份资源报告1792880199838在完成4组像素检查后因console日志数量超过接口上限而失败；QA脚本已按上限300修正并推送db38930，仅重跑失败资源用例后继续未执行项，复用同一冻结程序。最终资源报告及其他错误断言均0；DotA错误断言仍在关闭重开前，重开图像另行核对。临时runtime权限残留仅保留在tmp，发现文件均已移除；用户编辑器64664保持运行。

DotA14437实体，缓存进入2.393秒；上次2.302秒，不据此宣称加载改善。Scene59.74／Game60.01FPS，原生平均14.664／11.526ms，p95呈现间隔24.6／20.3ms；上一批为59.68／59.85FPS、14.618／11.322ms、24.1／21.9ms。Scene相同5376对象／5342可见／4675调用，Game5376对象／116可见／99调用，没有LOD削减。Scene前端world准备1.890ms、Game1.345ms；最新单个Scene来源校验36次／1.372ms，不代表完整分布或最坏值。多窗口7434实体，Scene59.35／Game56.58FPS，原生8.096／9.984ms，p95为22.4／27.0ms；上次59.41／55.97FPS、8.018／9.565ms、22.9／26.7ms。实际多窗口Game仍未满帧，平均原生渲染成本未见下降，微基准p95平滑不扩写为整体CPU／FPS收益；不同运行的变化不单独归因于某项修改。assert-ranges-hierarchy-batch.py核对本次DotA和多窗口的全部呈现计数、分段及加权样本，输出对应ranges-hierarchy-batch-profile-*。

多窗口完整流程291.92秒，5轮均运行15秒、Stop后空闲20秒。20份版本2样本核对同一根PID／创建时间、子进程创建时间、唯一PID及私有字节求和，五个等时空闲点均7进程。根私有内存4610.5703／4722.9453／4725.0664／4730.1250／4705.7891MiB，全程首末增加95.2188MiB，后三轮净减少19.2773MiB；进程树5196.7813／5264.0313／5282.2891／5276.9102／5276.5117MiB，首末增加79.7305MiB、后三轮减少5.7773MiB。表现为预热后平台趋势，仍不是小时级稳定或所有内存风险均解决的证据，不把跨次进程的字节变化归因于本批来源路径列表。

已查看Shader绿色夹具、DotA Scene及相机预览、重开菜单、第五轮Amazonia Game图像；完整材质恢复图像另以10份PNG摘要逐项核对。summarize-phased-source-batch.py验证五份报告、冻结程序、正常退出、10次像素摘要、版本2身份／求和和5轮场景，产物phased-source-batch-runtime-summary.json及所有日志、JSON、PNG均保存在tmp/docs-artifacts。该批功能与上述驻留范围完成，下一批0/3；多窗口稳定60、长期驻留、LOD、姿态聚焦／alpha选取的完整验收及全量JASS／War3保真继续待办。

### 第一百三十一阶段／编辑器新批次任务1/3：传输完成后回收CPU像素容量

新增RHI的readback_cpu.rs，readback.rs提供finish_reusing_rgba；既有finish仍返回普通新分配Vec。EditorViewportSubmission选择复用路径，Tauri FramePayload最后一个Arc所有者释放时将独立RGBA Vec交还闲置池，消息复制和在途图像生命周期不变。进程级池最多保留3块、容量总计16MiB，取最小足够容量；返回时清除长度，后续完整覆盖像素，淘汰最早闲置块以适应尺寸变化。超大或空容量不缓存，淘汰分配在互斥锁外释放。该池可跨项目保留CPU容量，不持有项目、模型、纹理或GPU回读槽；因此最多增加16MiB闲置逻辑容量，不作为内存减少的结论。GPU等待、行对齐、通道转换、回读槽上限和旧API不变。

cargo test -p mengine-rhi --release --lib readback -- --nocapture --test-threads=1为9通过、0失败、1手动基准忽略；新增GPU保留帧检查补充Renderer释放后GPU回读池Weak失效并单独复测通过。覆盖RGBA／sRGB／BGRA四格式、6种对齐与非对齐尺寸、2份不同颜色／alpha数据，共48组完整像素，保留帧、反序完成、重用其他容量、尺寸变化、映射错误、取消、GPU查询及Renderer生命周期。2项纯容量检查验证独占取出、最小足够匹配、3块／16MiB预算、超大拒绝与闲置淘汰。cargo test -p mengine-editor-tauri --release --features custom-protocol --lib native_viewport_transport::tests为9通过、0失败，覆盖共享／IPC原始字节、消费确认／发布返回、页对齐、尺寸变化、透明检查和池预算。相关日志cpu-readback-gpu-tests.log、cpu-readback-retained-test.log、cpu-readback-transport-tests.log均在tmp/docs-artifacts/editor-performance-risk；本项不重复整库或完整原生QA。

真实GPU的benchmark_reusable_cpu_readback通过。每种RGBA／BGRA格式按920×518、1280×720、1920×1080三种尺寸比较原有新分配与生产复用API，同进程交替顺序、2组预热／9组计量，每组20帧，每帧完整像素核对。RGBA行转换中位数依次0.311705→0.096895、0.583455→0.172325、1.326065→0.389265ms；含GPU映射等待的finish依次0.548515→0.324630、0.945500→0.518805、2.000375→1.028000ms。BGRA行转换依次0.494625→0.198610、1.006660→0.387690、2.403340→0.977935ms，finish依次0.728025→0.425905、1.378035→0.731380、3.109990→1.646500ms。这里使用已写入纹理的实际GPU映射，不含场景绘制、模拟、IPC和实际地图FPS；不能将其换算成帧率改善。原始cpu-readback-benchmark.log／json保存全部样本。复现命令cargo test -p mengine-rhi --release --lib benchmark_reusable_cpu_readback -- --ignored --nocapture --test-threads=1。早期rgba-reuse-prototype.log只用驻留CPU数据，不作为GPU数据替代。

当前新批次1/3，最近完整原生程序仍ee33d5f。第三项后统一验证实际DotA／Amazonia、多窗口两请求与相机预览、截图／过期请求、隐藏恢复／尺寸变化，以及Stop／工程切换后的版本2驻留。保留最多16MiB全局CPU容量的代价须与实际驻留一起检查；用户现有编辑器保持运行，实际多窗口满帧、长期驻留、LOD与完整War3保真继续待办。

### 第一百三十二阶段／编辑器新批次任务2/3：Scene透明度分块检查

native_viewport_transport.rs每次读取16字节，用小端u128掩码同时检查4份alpha，末尾1–3像素沿用逐像素检查。空图像、不完整RGBA、超过16MiB均不判为不透明；任意alpha不是255立即返回。检查仍基于当前帧，无跨帧缓存、unsafe或新依赖。调用链确认仅普通Scene raw帧启用，Game及Camera Preview禁用，PNG路径不执行；因此本项收益仅适用于Scene透明度判定，不扩大到Game。

cargo test -p mengine-editor-tauri --release --features custom-protocol --lib native_viewport_transport::tests -- --nocapture --test-threads=1为10通过、0失败、1手动基准忽略。覆盖16种切片偏移、1–70像素的所有block／tail位置、0–255全部alpha、RGB独立性、16MiB边界及原共享／IPC字节与消费确认。生产函数benchmark_opacity_blocks另行通过：同进程交替顺序，2组预热、9组计量，常规每组100次、首像素透明每组100000次，完整记录判定一致。全不透明920×518／1280×720／1920×1080／2048×2048的CPU中位数分别0.151429→0.039754、0.273657→0.083024、0.643312→0.215600、2.229768→0.801930ms。首像素透明约0.8→1.1ns，保留即时退出；末尾／中间透明另有原始样本。这是驻留CPU数据扫描，不含GPU、IPC或实际编辑器FPS，不能据此宣称满帧。

证据opacity-transport-tests.log、opacity-benchmark.log／json及仅供探索的opacity-prototype.*均在tmp/docs-artifacts/editor-performance-risk。手动命令cargo test -p mengine-editor-tauri --release --features custom-protocol --lib benchmark_opacity_blocks -- --ignored --nocapture --test-threads=1。131、132为2/3，第三项后合并构建原生验证Scene透明切换／alpha选取／尺寸变化、Game及相机预览、实际地图与多窗口及Stop驻留；未执行本项完整原生QA，最近原生程序仍ee33d5f。

### 第一百三十三阶段／编辑器新批次任务3/3：视口UI父子索引复用

新增ui_traversal_cache.rs／ui_traversal_cache_tests.rs。EditorViewportRenderer与独立运行器各自持有UiTraversalCache，经FrameCompiler可选传入；公共UI收集接口仍可使用即时索引。每帧按世界原有迭代顺序比较实体与稳定revision，只对变动输入重读Parent／sibling／active，拓扑变化时重建并稳定排序。无稳定revision的自定义Any投影逐帧重读。索引只存实体ID、revision和父子／排序数据；矩形、字体、布局测量、控件与交互始终重新收集。无可绘制Canvas、关闭UI或替换World会释放旧索引；删除节点后，容量超过当前数量4倍且超过64时收缩。新增缓存不持有模型、纹理、GPU或World所有者。frame_mesh_cache_tests、texture_sync_tests和既有UI手动基准只适配可选参数；benchmark_frame_compile支持--uncached-ui-traversal对照。

cargo test -p mengine-runtime --release --lib ui::traversal -- --nocapture --test-threads=1为10通过、0失败、5个手动基准忽略。每个变更阶段同时逐项比较完整父子索引与完整RuntimeUiFrame，覆盖视口尺寸／RectTransform变化、原始快照同级顺序、激活、重挂父级、直接Parent修改／移除／插入、祖先隐藏、实体槽复用、禁用Canvas／空World／换World、998节点删除与容量回收、极大父实体编号，以及通过AtomicBool切换的自定义Any父级投影。原有循环布局保护、宽度敏感文本、Mask／深度／顺序、Tab显示及布局子树测量兼容检查通过。

benchmark_ui_traversal_cache生产UI收集对照通过：同进程交替原即时索引／缓存索引，2组预热、9组计量，每组25次，全字段输出一致。保留项目原始Main.mscene的4374实体，中位数0.611588→0.495004ms；2002实体布局夹具3.893012→3.495920ms，逐次编辑RectTransform的夹具2.931876→2.904528ms。布局夹具收益小且有波动，不据此推广实际地图或FPS收益。节点记录容量分别393216／98304／98304字节，不含HashMap和子列表分配，不是进程驻留测量。该基准使用原始保存场景和默认文字解析，不包含脚本运行、GPU或IPC，实际DotA运行时14437实体的结论以批次报告为准。日志ui-index-tests.log、ui-index-benchmark.log及提取JSON在tmp/docs-artifacts/editor-performance-risk。手动命令cargo test -p mengine-runtime --release --lib benchmark_ui_traversal_cache -- --ignored --nocapture --test-threads=1，MENGINE_UI_PROJECT指向上述保留项目。

131、132、133达到3/3。提交后统一原生Release验证共享像素／透明切换／空间选取、实际DotA加载与相机预览／关闭重开、Amazonia多窗口与Stop重启、五轮等时驻留和Profiler。前端src／public／依赖自ee33d5f未变，复用已验收dist，index摘要09c50720c810ad6530184bca07599d10be10a182c145dedc606a32d786ebee8a已核对；本次不重复前端构建。独立运行器补做受接口影响的编译检查。当前仅实现与定向验证完成，完整批次结果待记录，稳定60、长期驻留、LOD及完整War3目标继续进行中。

### 第一百三十一至一百三十三阶段合并原生结论

统一847e5af custom-protocol Release，独立运行器Release编译检查7.81秒通过、原生构建80秒通过；复用未改动且摘要一致的前端。冻结程序在tmp/docs-artifacts/editor-performance-risk/build-847e5af，SHA256为181640b6b685b129b006f0520751d0e6114109b9fb08f4c8c86e9a4895cd335a。五份功能报告均通过：resource-poll-1792885073288的4组资源热更新／10次像素转换、spatial-picking-1792885086972的7项空间／姿态／透明与跨Play隐藏恢复、arbitrary-map-1792885123045的实际DotA、map-session-1792885194376的多窗口／Stop重启及5轮驻留、profiler-bundles-1792885485430。五个自有测试进程正常退出，发现文件移除。运行时目录存在的权限残留只保留在tmp；用户编辑器64664保持运行。各报告记录的console错误为0；DotA错误断言仍位于关闭重开之前，重开图像另行检查，不扩写错误覆盖范围。

DotA14437实体，缓存进入2.357秒；Scene59.58／Game59.63FPS，原生平均14.756／9.584ms，p95呈现间隔23.4／25.2ms。上一批59.74／60.01FPS、14.664／11.526ms、24.6／20.3ms；本次Game原生平均耗时下降，Scene未下降，帧率和p95没有一致改善。相同5376对象，Scene5342可见／4675调用、Game116可见／99调用，未做LOD削减。Scene／Game前端world准备1.613／1.310ms；最新单帧RGBA行转换0.1353／0.1553ms、UI收集0.0012／0.3048ms，仅是单个样本，不能代替阶段分布或据此归因各项收益。多窗口7434实体，Scene59.66／Game56.39FPS，原生7.821／8.344ms、p95间隔21.3／29.2ms；上一批59.35／56.58FPS、8.096／9.984ms、22.4／27.0ms。虽然原生平均成本下降，多窗口Game仍未满帧，p95反而增加，稳定60继续未达标，不以CPU微基准替代呈现结果。

多窗口流程291.07秒，5轮均运行15秒、Stop后空闲20秒。20份版本2样本核对同根PID／创建时间、子进程身份、唯一PID及私有字节求和，五个等时空闲点均7进程。根进程私有内存4648.6914／4767.2031／4738.7227／4751.8789／4741.7422MiB，首末增加93.0508MiB、后三轮增加3.0195MiB；进程树5222.3359／5302.0039／5287.6484／5287.6523／5302.0352MiB，首末增加79.6992MiB、后三轮增加14.3867MiB。有限流程中后段呈平台附近波动，不能作为小时级稳定或所有保留风险均解决的依据，也不把跨运行字节差异归因于本批缓存。CPU像素池最多16MiB闲置容量及UI索引的逻辑持有规则仍是明确取舍。

已查看绿色Shader夹具、DotA Game、重开后的War3菜单及第五轮Amazonia Game图像。10次资源像素转换另以PNG摘要核对；assert-ranges-hierarchy-batch.py验证本次DotA与多窗口的全部采样、分段及绘制计数，summarize-readback-ui-batch.py验证五份报告、冻结程序、正常退出、20份内存身份／求和及五轮时间。证据readback-ui-batch-*.log／json、ui-index-runtime-check.log与对应PNG均在tmp/docs-artifacts，程序收据在build-847e5af。该批功能与上述驻留范围验证完成，下一批0/3。后续继续定位呈现间隔尖峰与多窗口稳定60，长期驻留、LOD及完整JASS／War3对局保真仍未完成。

### 第一百三十四阶段／编辑器新批次任务1/3：播放帧完成时发布分离视口增量

App.tsx的模拟完成回调使用broadcastScene(false, true)：主窗口处于Play且有5秒内活跃的Scene／Game分离面板时，直接发布该完成帧并清除旧的合并计时器；消息继续使用既有增量序列、状态ID与会话所有权，未将完成标记改成强制完整快照。普通编辑、Pause、无活跃视口、过期面板以及分离窗口自身的发布仍走原有合并路径。已排队的选择／内容随最新状态一并发布，旧计时器不能重复发送；旧代次与卸载后的模拟回调仍在原有检查处拒绝。Inspector／层级的React刷新保持原有10Hz。

依据为上一批统一847e5af的map-session-1792885194376：240份Game完成样本的239个间隔中，223次版本差1、16次差2，版本推进约60.224次/秒而完成帧率56.39；Scene另有18次重复版本。Game平均请求12.417ms，平均worker排队0.017ms、renderer锁等待0.000195ms，不能据此认定线程池或渲染锁瓶颈。由timestamp减transportMs估算的部分下一请求起点距上次完成16–29ms；这是已发布完成样本的近似推导，不含全部提交／丢弃请求，不能单独证明全部尖峰成因。实际调用链确认模拟完成后仍进入16ms合并计时器，本项消除该额外等待，不改变模拟／渲染的固定截止时间逻辑。可复现分析脚本analyze-completed-frame-sync.py及结果completed-frame-sync-baseline.json在tmp/docs-artifacts/editor-performance-risk，保留原报告摘要和程序SHA。

node --test packages/editor/tests/workspaceSelectionSync.test.mjs packages/editor/tests/playbackCompletionScheduling.test.mjs首次35项中34通过，1项新夹具在微任务通知前统计回调而失败；夹具改为每次消息后等待微任务，仅用--test-name-pattern='completed Play frames reach detached stores immediately'重跑该项通过，最终35项相关检查均通过，未重复其余34项。覆盖120个非匀速完成版本立即到达真实独立store、全部按上个stateId继续增量、每版本一次帧通知、排队选择随最新状态到达、旧计时器清除、Pause／过期视口／分离作者模式合并、旧代次／卸载拒绝，以及原有跨窗口选择、不可变快照、Stop与播放节拍兼容。App.tsx整文件TypeScript转译0错误，diff检查通过。日志completed-frame-sync-tests.log保存首轮结果，completed-frame-sync-retest.log保存失败项复测；未把初次失败日志写成全通过。

本项可使此前被计时器合并的完成帧增加实际消息数，主窗口发布成本与分离视口帧间隔须在批次中共同评估。当前仅实现及定向检查完成，尚未对本项重新构建前端／原生或测量实际FPS。当前新批次1/3，第三项后统一验证真实Amazonia／DotA多窗口、输入与选择同步、Pause／Step／Stop及重启、隐藏恢复和性能分布。最近完整原生程序仍847e5af，稳定60、长期驻留、LOD和完整War3目标继续进行中。

### 第一百三十五阶段／编辑器新批次任务2/3：跨窗口发布复用原生稀疏实体变化

playWorldSync.ts提供注册世界身份与retainedPresentation：必须是工厂创建的不可变世界、与当前捕获的实体和颜色索引完全相同，并重新通过可编辑数据的结构比较，才能交给发布器。store.ts在既有native会话有效性检查之后使用该引用，不再为此路径复制完整实体指针列表。sessionSceneSerialization.ts的发布器接收可选owned提示，仅在相同作用域／长度和已验证相邻补丁时使用变化索引；空变化复用私有片段列表，最多半数变化时复制片段列表并只处理变化位置，输出按位置升序。密集变化、非相邻版本、不同数组、拓扑／作用域变化、检查点、失效身份或可编辑数据均完整比较。原消息形状、base／stateId、header和逐项JSON保持一致。上一世界只存WeakRef，回收后完整比较，不用发布器延长整个World的生命周期。

新增sessionSparsePublication.test.mjs。publication／serialization／Play结构校验的31项逻辑检查与workspaceSelectionSync的21项合计52项通过，覆盖原型／自定义序列化、直接编辑、稀疏索引乱序／重复位置、跳过版本、重排／增删／空世界、强制检查点、伪造世界／相同内容不同数组、捕获基线变化、弱引用失效以及真实createNativePlayRuntime mock到两个独立store的完整状态对照。首次新增原生夹具内容断言通过，但恢复window mock早于异步stop完成而触发文件级清理失败；延后清理并单项复测通过。WeakRef和索引排序完善后4项新路径再次通过；其余已通过且路径未变的结果复用，不将文件级失败计为一个额外逻辑测试。三个修改源文件TypeScript转译0错误，diff检查通过。原始sparse-session-tests.log／retest.log／final-tests.log、sparse-session-workspace-tests.log均在tmp/docs-artifacts/editor-performance-risk。

生产发布器手动CPU对照benchmark-sparse-session.mjs通过：输入为保留原始Main.mscene的4374实体，先经实际Host→World转换，再比较不传owned提示的完整比较与传提示的当前生产路径；同进程交替顺序，2轮预热／9轮计量，每轮25个相邻帧，每帧核对完整消息。每帧另起事件任务，避免WeakRef的任务内保活将整个基准串成一个帧生命周期。无实体变化中位数0.101564→0.001696ms，合成64实体变化0.185488→0.090696ms，全部4374变化走完整比较为9.462052→9.353388ms，密集变化未宣称有收益。此范围仅含发送端发布，不含World资格校验／构建补丁、模拟、IPC、接收端或实际FPS。最终日志和全部样本为sparse-session-benchmark.log／json，脚本与输入／探索记录均保留在tmp；同步单任务探索数据不用于实际帧生命周期结论。

134、135为2/3，当前只完成实现和定向检查，没有重跑完整前端／原生QA。下一独立任务后统一构建并验证实际Amazonia／DotA多窗口的版本推进、增量／完整检查点恢复、选择与输入、Pause／Step／Stop与重启、隐藏恢复、消息负担和FPS／p95分布。最近完整原生程序仍847e5af，稳定60、长期驻留、LOD与完整War3目标继续进行中。

### 第一百三十六阶段／编辑器新批次任务3/3：分离视口接收端复用完整不可变基线

sessionSceneSerialization.ts的receiver保留最新Fragment及已解析实体列表。仅在相同已接受base时复用已证明完整的前缀；检查点仍验证所有位置，增长仍验证每个新增位置。Fragment和实体列表均按需复制，未变时复用；实体列表按长度逐项复制，稀疏更新只解析变化位置，单项JSON深度冻结后再冻结引用列表及header。旧文档保持不可变。原始字符串、旧格式或自定义解析转为原有字符串路径并取消列表资格，下次结构化读取重新建立基线；reset和完整sceneJson清理资格。所有基线、stateId及检查点状态只在解析／冻结成功后提交，错误元组、缺项和错误JSON不污染先前已接受状态。

node --test packages/editor/tests/sessionSparseReception.test.mjs packages/editor/tests/sessionSceneReception.test.mjs packages/editor/tests/sessionSceneDelta.test.mjs packages/editor/tests/sessionSceneSerialization.test.mjs packages/editor/tests/sessionSparsePublication.test.mjs packages/editor/tests/workspaceSelectionSync.test.mjs为44通过、0失败；引用列表复制完善后，仅重跑受影响的新接收路径5项全部通过。覆盖数组身份复用与深度冻结、乱序／重复／越界元组、同内容JSON、增长缺项与倒序新增、截断／空列表、强制检查点缺项、错误片段及header回滚、丢帧恢复、raw／旧格式／自定义parser切换、特殊键和JSON原始值、原生mock与独立store以及已有跨窗口选择／播放／Stop语义。修改源文件转译0错误、diff检查通过；完整TypeScript构建归入本批执行。日志sparse-receiver-tests.log／final-tests.log在tmp/docs-artifacts/editor-performance-risk。

手动benchmark-sparse-receiver.mjs对照修改前保存的接收器源码与当前生产接收器，4374实体原始保存场景、合成相邻变化；同进程交替顺序，2轮预热／9轮计量，每轮25帧，帧间另起事件任务，每帧完整文档一致。无变化CPU中位数0.097716→0.009772ms，64变化0.207892→0.139216ms，全部4374变化9.865936→9.749108ms，不宣称密集收益；不含发送端、IPC、脚本、store规范化和实际FPS。最终源码基线session-receiver-baseline.ts、脚本与sparse-receiver-benchmark.log／json在tmp/docs-artifacts/editor-performance-risk，源码输入与样本随本地收据保留。

134、135、136达到3/3。统一构建前端（含tsc）和custom-protocol Release，验证实际DotA加载／选取／工程关闭重开、Amazonia多窗口／Pause／Step／Stop／重启与五轮等时驻留，检查版本推进、平均耗时、呈现FPS和p95。自847e5af起crates、src-tauri和Viewport.tsx没有变化，本批不重跑无关资源热更新、空间透明选取和Profiler界面夹具，复用上一批对应结果。真实跨窗口收益和消息开销以本批同版本报告为准；稳定60、长期驻留、LOD与完整War3目标继续进行中。

### 第一百三十四至一百三十六阶段合并原生结论

统一d6aa964前端／custom-protocol Release，tsc及Vite通过（Vite3.19秒），原生构建72秒通过。冻结程序build-d6aa964/mengine-editor-tauri.exe的SHA256为c5b81c541daf4cef3fada1da8435d815d4dc62886e053b552449ff4fccf407e9，前端index摘要7d2e94898d714148254ae9ad84934d1929683dc26494693561c3f158a0dac1a7；已检查程序包含新版index-CjyD2PFj.js／App-Cf6sC-I7.js资源键，资源摘要在本地receipt.json。两份相关原生报告arbitrary-map-1792887806369、map-session-1792887877205通过，自有进程正常退出，发现文件移除；console错误记录为0。DotA的错误断言仍在关闭重开之前，重开菜单图像单独核对。用户编辑器64664保持运行。未受影响的资源热更新、空间透明选取和独立Profiler夹具复用上一批结果，本批没有将其计为新通过项。

DotA14437实体，缓存进入2.279秒；Scene60.31／Game59.96FPS，原生14.579／9.445ms、p95呈现间隔25.4／23.6ms。上一批59.58／59.63FPS、14.756／9.584ms、23.4／25.2ms；单窗口p95未一致改善，缓存加载跨次差异不归因于本批同步代码。相同5376对象，Scene5342可见／4675调用，Game116可见／99调用，没有内容或LOD削减。前端world准备分别1.593／1.216ms。本次DotA仍覆盖真实地图缓存加载／进度条、全图选取、工程关闭重开及Profiler／bundle界面。

多窗口7434实体，Scene59.77／Game59.11FPS，原生平均7.740／8.379ms、p95呈现间隔20.9／22.6ms。上一批59.66／56.39FPS、7.821／8.344ms、21.3／29.2ms；Game完成帧率增加约2.72FPS，p95缩短6.6ms，但原生Game平均成本没有下降，不将其写成GPU／原生渲染优化。240份Game完成样本的239个间隔中，238次版本差1、1次差2；上一批223次差1、16次差2。本次完成样本所见版本推进约59.248次/秒，上一批60.224；Game更接近模拟版本节奏，但模拟和呈现仍未稳定60。Scene有169次差1、34次差2、36次重复版本，均保留原始样本；只比较已完成记录，不扩写为全部提交／丢弃请求统计。前端world准备Scene1.529／Game0.613ms。综合结果验证本批同步方向有改善，不单独归因于某一项微基准。

多窗口流程292.11秒，五轮均运行15秒、Stop后空闲20秒；20份版本2样本通过根PID／创建时间、子进程身份、唯一PID和私有字节求和检查，各空闲点均7进程。根私有内存4575.8281／4697.7461／4661.8828／4669.3906／4673.1953MiB，首末增加97.3672MiB、后三轮增加11.3125MiB；进程树5162.9414／5242.3828／5209.1328／5218.5039／5247.4258MiB，首末增加84.4844MiB、后三轮增加38.2930MiB。五轮有预热和波动，首末仍上升，不据此宣称长期驻留通过、全部内存风险解决或跨进程内存下降由本批引起。

已查看DotA Game、重开War3菜单、第五轮Amazonia Game。assert-ranges-hierarchy-batch.py已分别验证两份报告的采样／计数／分段，summarize-session-sync-batch.py核对同一冻结程序、两报告正常退出和20份内存数据；session-sync-batch-revisions.json保留版本差分。所有日志、JSON、PNG及收据均在tmp/docs-artifacts/editor-performance-risk／testing-batches/B001，本次未提交原始产物。该批范围验证完成，下一批0/3；后续继续定位模拟与呈现尾部延迟，稳定60、长期驻留、LOD和完整JASS／War3对局仍未完成。

### 第一百三十七阶段／新批次任务1/3：原地图单位移动参数贯穿导入和运行绑定

warcraft_unit_bindings.py读取原UnitData／UnitBalance的移动类型、基础移速、转速与碰撞字段，保存原单位和源表摘要；对象修改沿用UnitMetaData解析，覆盖后的定义再打包。warcraft-map-units.js在全部绑定成功后发布共享不可变movement对象，旧包缺失字段为null，非法字段不产生部分绑定或场景写入。内置Amazonia的96单位／37定义、数据／地图脚本／manifest／主脚本同步更新，模型、地形和选择网格字节未变。任意地图导入的包身份已包含该转换器，公共转换资源缓存继续复用。

使用REA 6.5.0对原Game.dll执行注册和组件分派探针，两组通过，前后SHA一致且artifact_changed=false；可复现命令node scripts/probe-frost-rea-map-formats.mjs --unit-movement，官方源站与固定版本仍在third_party/rea/README-MENGINE.md。7项Python源解析、7项对象继承／四字段覆盖检查通过，node scripts/test-frost-map-units.mjs、test-frost-unit-initialization-package.mjs、test-frost-map-session.mjs三项定向脚本通过。覆盖96单位、类型共享和深度冻结、旧包、字段源对象后续修改隔离、无效参数原子拒绝及600空闲帧无新增查询／写入。实际37份定义逐一与原MPQ表匹配，96放置身份及最终数据／脚本字节数、manifest、生成器与嵌入实现摘要一致；修改JS及打包主脚本语法检查通过。日志、REA原始JSON及表摘要在tmp/docs-artifacts/frost-original-maps/unit-movement-evidence，未运行完整资产遍历或原生QA。

范围为原始参数接入。当前只执行CreateAllUnits，Melee完整开局、动态玩家单位、寻路、右键命令、加成／钳制／转速算法与原客户端一致性仍未完成；不把静态注册证据写成原版运动验收。本批1/3，后续两项后合并验证新增单位数据、选择／重载／返回、旧包／自定义单位、任意地图新缓存转换及实际工具包消费路径、初始化失败边界及原生流程；编辑器稳定60、长期驻留、LOD和完整War3目标继续进行中。最新编辑器原生结果仍为134–136的d6aa964。

### 第一百三十八阶段／新批次任务2/3：JASS库链接、句柄继承与回调执行预算

`game/warcraft-jass.js` 新增最多64个模块的链接接口，合计8 Mi字符与250,000 token，拒绝重复函数／全局名。内置common.j常用句柄父链，可显式登记最多128个附加类型；校验未知父类型、循环、内置／基本类型覆盖，参数／赋值／返回仅允许向父类型转换。函数表和父链使用无原型对象；原生同步回调共享指令预算和深度，外部调用重新获得预算并保留全局状态。主脚本与Amazonia实现摘要同步，地图运行脚本、数据、模型、地形和选择网格字节未变。

`node --test scripts/test-frost-jass-modules.mjs` 的9组检查通过，覆盖跨模块函数／全局状态、源长度与token合计、继承和无效图、特殊名称、同步回调预算／深度及失败后恢复。原 `War3Patch.mpq/Scripts/Blizzard.j` 的MeleeStartingResources与五个常量保存为带摘要的固定夹具，6种ROC／TFT和玩家槽位组合通过独立native模拟；原件提取和类型关系已对照common.j。`node scripts/test-frost-jass.mjs` 保持Amazonia96单位／26触发器、1,800指令；来源打包定向检查通过。细节与复现入口见[JASS说明](designs/frostbound-realms/original-map-import.md#jass-库链接与句柄类型)，本地日志和收据在`tmp/docs-artifacts/frost-original-maps/jass-library-evidence/`。

本批计数2/3，尚未运行新的原生QA或整库测试。原资源函数仅为解释器参考验证，没有改变实际CreateAllUnits入口；完整Melee开局、玩家军队、寻路／移动、编辑器稳定60、长期驻留和LOD仍未完成。下一独立任务后，合并137–139的相关原生范围，在同版本验证单位数据、加载／重载／返回、失败边界与实际新缓存／工具消费路径；不重复未受影响的完整资源或Profiler夹具。

### 第一百三十九阶段／新批次任务3/3：首次绘制使用分块渲染包

`crates/mengine-rhi/src/world_bundles.rs` 在合格分块首次出现时编码并提交渲染包，后续按精确管线／资源／索引／对象槽匹配复用。64项、32,768逻辑对象和8次闲置提交的预算、资源替换与在途所有权沿用既有机制；对象uniform继续逐帧更新，绘制顺序、几何和材质内容不变。测试中的延后准入开关只用于同进程对照，不进入生产构建。即时建包会让仅出现一次的合格块也持有GPU命令；保留成本受同一缓存预算约束，不由CPU基准推断实际内存或FPS。

`cargo check -p mengine-rhi --lib`、world_chunks的3项GPU检查和既有完整材质／资源替换GPU检查通过。新增8组每两帧更换网格的对照，首帧4块建包、次帧复用1,024绘制，完整RGBA与直接绘制一致；预算检查覆盖17,000／32,768对象、替换后其他分块继续复用及9次闲置淘汰。既有检查继续覆盖稀疏替换、透明顺序、相机／uniform／纹理／Shader／环境更新、扩缩容、粒子回退和资源释放。

手动命令`cargo test -p mengine-rhi --release --lib benchmark_immediate_world_bundle_encoding -- --ignored --nocapture --test-threads=1`使用4,096对象，双Renderer按轮交替先后顺序，2轮预热／11轮计量，每样本8帧，全部完整像素一致。世界编码CPU中位数：每帧替换1.866713→1.215137ms，每两帧替换1.445713→0.862800ms，静态0.546300→0.539662ms；静态不宣称明确收益。这是合成资源变化负载，未含实际地图模拟、IPC或呈现。最终日志为`tmp/docs-artifacts/editor-performance-risk/bundle-immediate-{check,tests,compatibility,benchmark}.log`。

`scripts/qa-frost-map-session.mjs --unit-selection-only --unit-data`新增可选观察：在真实脚本引擎读取96单位／37类型移动数据，检查共享和冻结，并调用已链接函数进行unit→handle转换；重载重新检查，返回清除引用。只在该开关启用时添加观察，默认性能场景保持原采样负载。生成源码语法、默认路径隔离及参考数据的定向检查通过，真实原生验收待下述合并执行。

137–139达到3/3，提交后统一构建custom-protocol Release，前端源码自d6aa964未变，复用其已验证dist。合并执行DotA新包冷转换／缓存进入／Scene与Game连续采样／全景选取／关闭重开、Amazonia单位数据与两种分辨率选择／重载／返回、分离多窗口／Pause／Step／Stop／重启及5轮等时驻留。转换器包身份已变化，不能将复制旧包当作新缓存命中；本批从实际contentImporter触发新转换。完整资源热更新、独立Profiler和空间小夹具没有新增受影响路径，复用既有结果。稳定60、长期驻留、LOD和完整War3仍未完成。

### 第一百三十七至一百三十九阶段合并原生结论

统一60ac662 custom-protocol Release，构建82秒通过；程序SHA256为`26363ab8e6affddb07f24c7a0f4ffd5f859872d34655075f8b0f35b2a20891b8`。前端源码与d6aa964相同，复用已验证dist并核对index／App摘要及程序内资源键，没有重跑前端构建。最终`map-session-1792891542348`、`arbitrary-map-1792891577552`、`map-session-1792891666892`三份原生报告通过，自有进程正常退出，发现文件已移除。单位与多窗口报告错误为0；DotA错误断言在关闭重开之前，重开菜单图像单独检查。首轮单位报告`map-session-1792891467633`因旧金矿名称断言乱码失败，断言改为Unicode转义后仅重跑该失败用例；失败报告保留，生产代码与冻结程序没有变化。既有纹理生命周期／最后克隆释放2项、即时材质退役1项和相邻实例1项GPU检查随后通过；首次建包断言同步更新，连同前述4项共8项针对性GPU检查。没有重复构建或已通过的GPU范围。

Amazonia在真实脚本引擎中核对96单位／37种移动参数、按类型共享与冻结，执行已链接函数的unit→handle转换；1280×720和960×900的金矿选择、选择圈、重载后数据与返回清理通过。DotA从项目配置的Python contentImporter执行实际冷转换，再进入相同ID缓存；新包`user-v2-0262c2e4a9945137af7a0bf2828395a2d192a01308953b847829b06e6eff8c20`的身份重算、JASS／绑定模块及生成器摘要、清单实现与绑定数据摘要一致。DotA原文件没有编辑器单位放置，包内定义／放置均为0，不能把这份结果写成DotA军队或移动数据验收。实际消费路径是仓库配置的导入器；独立Player／SDK分发仍未验证。CreateAllUnits入口、fullMapScript=false及gameplay=false保持当前能力边界。

DotA14,437实体，Scene59.24／Game59.83FPS、原生平均14.304／10.309ms、p95呈现间隔24.7／21.4ms；相同5,376对象、Scene5,342可见／4,675绘制、Game116可见／99绘制，无LOD削减。Scene每帧全部4,675绘制经渲染包，240帧中234帧有复用，平均10.204次建包／8.796次命中。上一批Scene60.31／Game59.96FPS、14.579／9.445ms，Scene平均略降、Game平均增加；不据命中数或合成CPU收益宣称整帧改善。多窗口7,434实体，Scene59.76／Game58.15FPS、原生7.872／8.491ms、p9522.7／29.6ms；上一批59.77／59.11FPS、7.740／8.379ms、20.9／22.6ms。Game的FPS与尾间隔本次更差，稳定60目标未达成，继续保留模拟／呈现尾延迟定位。

多窗口流程293.28秒，5轮均运行15秒、Stop后空闲20秒；20份版本2内存样本通过同根PID／创建时间、子进程身份、唯一PID和私有字节求和检查，各空闲点均7进程。根私有内存4,686.8086／4,688.6914／4,695.0117／4,678.6992／4,690.6523MiB，首末+3.8438MiB、后三轮-4.3594MiB；进程树首末-19.6094MiB、后三轮+10.5MiB。这是短流程平台趋势，不证明小时级驻留稳定，也不把跨次内存差归因于本批建包策略。

已查看DotA Game、Amazonia高窗口金矿选择、第五轮Game和重开菜单。原地图仍显示对局规则未接入，完整开局、动态玩家军队、原地图HUD、寻路／命令、LOD和长期稳定继续待实现。`assert-ranges-hierarchy-batch.py`分别验证两份性能报告的分段与计数，`summarize-bundle-immediate-batch.py`核对同一冻结程序、三份报告与20份内存样本，`bundle-immediate-fresh-map-proof.json`保留新转换来源证明；所有日志、截图、JSON和收据在`tmp/docs-artifacts/editor-performance-risk/`与`testing-batches/B001/`，未提交原始产物。该批功能／来源范围验证完成，下一批0/3；用户编辑器64664未重启，稳定60与完整War3目标继续进行中。

### 第一百四十阶段／新批次任务1/3：分离视口保留模拟来源耗时

主窗口`App.tsx`的scene-state随已接受世界发送`playStepTiming`，分离窗口`store.ts`按相同session／revision保留独立冻结副本，供Scene／Game的既有Profiler记录消费。`playStepTiming.ts`仅复制已知的有限非负时长及会话／版本，丢弃未知字段；错会话／错版本、非法数据和缺失字段不发布测量。初始化、Stop／重新Play及旧格式消息缺失耗时时保持未知，有效的0值保留；主窗口收到辅助窗口的场景编辑时清除测量，下一次本地模拟重新建立，辅助窗口不发布模拟所有者耗时。时间字段均为源窗口内计算的duration，不跨窗口相减时钟。

此前分离窗口没有收到这份元数据，store的模拟请求耗时初值0一直未被更新，因此旧报告的`averageSimulationRequestMs=0`不能解释为真实零开销。该字段修复不改Rust模拟计时、场景JSON／增量格式、播放节奏、渲染范围或输入归属；每次已有广播附加固定数量的小型时长字段，没有新增IPC查询或定时器。

`node --test packages/editor/tests/playStepTiming.test.mjs packages/editor/tests/workspaceSelectionSync.test.mjs`的26项通过；随后新增Profiler未知值断言，运行workspaceSelectionSync、remoteRuntimeReuse、playRuntime和editorProfiler四文件57项通过。两轮覆盖存在重叠，不重复累计。耗时复制按每个已知字段读取一次后校验，完善访问器隔离后仅复测受影响的5项全部通过；最终helper单文件语义检查及前述接口检查`pnpm --filter @mengine/editor exec tsc --noEmit`通过，QA脚本语法与差异检查通过。覆盖实际App广播／接收函数、原生mock生命周期、有序增量、缺失检查点、冻结副本与后续修改隔离、旧消息／缺失值、错会话／版本、非法数字、0值、主窗口编辑归属、Stop／重启及Profiler null展示。日志为`tmp/docs-artifacts/editor-performance-risk/remote-play-timing-{tests,integration,final-tests,typecheck,helper-typecheck}.log`。

`qa-frost-map-session.mjs`新增可选`--detached-simulation-timing`，与`--detached-profile-only`同时使用；在既有5秒采样中检查Scene／Game至少15个不同模拟版本、请求会话／版本、分项duration、总请求时长与Profiler平均值一致，不改变默认QA负载。本批1/3，未构建新原生程序或重跑完整QA。第三项后统一前端／原生构建，执行该断言并复核Pause／Step／Stop、分离窗口重建和真实FPS／尾间隔；最新完整原生证据仍是137–139的60ac662，稳定60、长期驻留、LOD和完整War3继续进行中。

### 第一百四十一阶段／新批次任务2/3：主窗口JavaScript CPU定向采样

`scripts/frost-native-qa-cpu.mjs`通过Windows WebView2本地调试端口获取QA主窗口CPU profile。先检查qa-owner、后台编辑器身份、唯一无分离参数的Tauri主页和同端口环回WebSocket，只发送Profiler指令，不执行页面脚本。`qa-frost-map-session.mjs --detached-profile-only --main-thread-cpu-profile`按需开启，普通运行不开放调试端口或启动采样；Profiler围绕既有5秒窗口启动／停止，关闭连接与重复stop均处理，原始`main-thread.cpuprofile`和汇总只写入QA目录。`test-frost-native-qa-cpu.mjs`的5项检查通过，覆盖采样权重、重复／未知节点、截断／负数、主页面／环回隔离、所有权、协议序列、原件保存、失败与重复停止清理；最终5项复测通过，两个入口语法与差异检查通过。

为继续定位已复现的多窗口掉帧，执行必要的5秒定向复现，没有运行完整地图矩阵或驻留循环。313a8ca前端构建（含tsc，Vite3.12秒）和custom-protocol原生构建74秒通过；冻结程序SHA256为`b4eaa52f99793afa443a3d827254d00fcc106ac61dc9a909a8c3b1d8a9a47133`，确认内嵌`index-CoOJVaB-.js`／`App-B8AxD5rl.js`及对应dist摘要。`map-session-1792893578122`通过，Scene／Game均有240份带有效来源的请求样本，会话／版本与完整duration断言通过；合并去重得到242个模拟请求。总请求均值6.4657ms、p9512.1ms；IPC编码／交付／解码区间均值3.2663、p956.5485ms，模拟与快照差分2.2793、p953.8648ms，应用／保留差分0.5244ms、接受世界0.1293ms，模拟工作线程排队0.0105ms。该区间包括交付和调用方调度，不能据此确认JSON编码为瓶颈；本机Tauri2.11.5已使用fetch／response.json，未修改返回格式。140的来源耗时同步已由此验证，完整批次状态仍按本节范围保留。

复用同一冻结程序启用CPU采样，`map-session-1792894356592`通过；进程24768正常退出，发现文件已移除，用户编辑器64664保持运行。采样目标`http://tauri.localhost/`，请求间隔1,000微秒，实际窗口5,315.878ms／2,873样本，timeDeltas合计5,315.663ms，idle归属3,566.901ms。按样本权重汇总的self归属：BehaviourRunner.tick107.830ms、SceneChangeTracker.observe107.436ms、跨窗口publish86.753ms、GC142.782ms；bundle位置片段与`packages/behaviour/src/runner.ts`的每帧Object.keys组件发现循环相符。这些不是完整函数inclusive耗时，也不是进程CPU用量，含Profiler开销，不能将采样时FPS用于普通性能对照。下一项优先验证行为组件发现的重复扫描与兼容边界。

工具／原生日志为`tmp/docs-artifacts/editor-performance-risk/main-thread-cpu-{tests,final-tests,native}.log`与`owner-timing-{frontend-build,native-build,native-repro,summary,analysis}`；原件、片段和冻结收据均在tmp。最终校验补充后重放同一CPU原件，汇总一致，没有重复原生采样。本批计数2/3，下一独立修复后合并验证受影响的播放、原地图和分离窗口路径；不把这次必要复现写成完整批次或长期稳定通过，完整War3／LOD／稳定60继续进行中。

### 第一百四十二阶段／新批次任务3/3：私有原生世界复用空行为发现

`packages/behaviour/src/{registry,index,runner}.ts`提供注册身份token与只读实例状态；注册、替换和测试重置均更新token。`packages/editor/src/playBehaviourDiscovery.ts`只认证playWorldSync工厂拥有的不可变世界和记录，按实际注册键判断组件；同一实体数组复用空结果，相邻稀疏补丁只检查变化记录，记录缓存随注册token失效，上一个世界仅保留WeakRef。超过半数记录替换时交回既有扫描，避免每帧填充完整记录缓存。`store.ts`仅在没有已有实例、当前实体数组全部私有且未暴露、没有待比较的暴露记录时使用该证明；Tick／Step共享入口。普通输入、迟注册、可变编辑、已有实例移除、枚举函数或数组迭代器变化均保留完整协调路径。

新增`playBehaviourDiscovery.test.mjs`的9项与既有behaviourLifecycle／behaviourSparseWorld的4项定向逻辑检查最终通过，覆盖扫描次数、相邻／跳过版本、拓扑、密集回退与恢复、注册键与可变entry元数据、注册替换／重置、伪造冻结世界／getter／Proxy、枚举变化与恢复后保留的可变别名、WeakRef失效、非激活实例、真实createNativePlayRuntime mock、多数私有但含暴露记录、同值编辑、迟注册、删除onDisable、非枚举转枚举、Pause／Step／Tick和Stop。首轮3项夹具失败分别源于SSR与Node注册器实例不同和首个完整reset生成新记录；后续夹具属性描述符及map回调入参修正分别定向复测，失败日志保留，未重复其余通过项。行为包实际dist构建、编辑器TypeScript接口和差异检查通过。

真实保存地图输入4374实体，同进程交替顺序、2轮预热／9轮计量、每轮25帧并逐帧核对完整数据，空行为发现CPU中位数：无实体变化0.383020→0.012508ms，64记录变化0.378656→0.064756ms。密集4374记录变化走既有扫描，最终0.336604→0.351468ms，不宣称密集收益。此范围不含世界创建／克隆／接受、模拟、IPC、跨窗口呈现或实际FPS；脚本`benchmark-behaviour-discovery.mjs`、原始与最终密集样本及定向日志均在`tmp/docs-artifacts/editor-performance-risk/`。本项按三任务规则先提交，140–142达到3/3；接下来统一前端／原生构建，在同一冻结程序验证Amazonia／DotA、分离窗口耗时、播放与隐藏恢复，CPU采样与普通FPS分开解读。稳定60、LOD、长期驻留及完整War3仍待完成。

### 第一百四十至一百四十二阶段合并验证结论

统一`729876c`前端构建（含tsc，Vite3.27秒）及custom-protocol Release构建72秒通过；冻结程序SHA256为`b743137d1218140803f7afb3545467dbefc1c13be77c512136779a0f64e46ac9`，核对12个源码／实际behaviour dist摘要与内嵌`index-Dr9oUWzv.js`、`App-C1WSm7zI.js`、`agent-schemas-DZwafEfU.js`。9个相关测试文件合计91项通过、0失败，141工具此前最终5项通过结果复用。没有重复执行全库、资产遍历或五轮驻留。

原生`map-session-1792896042264`、`arbitrary-map-1792896122283`、`map-session-1792896203361`、`map-session-1792896265259`全部通过，错误日志均为空，自有进程正常退出且发现文件移除；WebView临时缓存有EPERM，保留在各自已验证的tmp目录。Amazonia7434实体的三分离窗口、Game重开、耗时来源、Pause／Step／快捷键、地图重载、Stop作者内容与Undo／Redo、重新Play通过；Scene／Game各240份耗时样本，分别238／240个不同模拟版本。DotA14437实体复用当前有效转换缓存，加载进度、Scene／Game连续运行、全景选取、工程关闭重开与新Game像素通过；未重复冷转换或扩大脚本能力验收。Scene连续旋转19个原生帧，隐藏时原生帧与浏览器paint均0，恢复51帧，分隔条调整与960×900／1280×720切换、Stop后场景恢复通过。

普通采样的多窗口Scene59.26／Game59.84FPS，p95呈现间隔22.5／27.5ms，原生平均7.876／8.372ms；上一批对应59.76／58.15FPS、22.7／29.6ms、7.872／8.491ms，不能由单次波动归因于本项。DotA Scene59.65／Game59.78FPS，p9525.4／26.0ms，原生平均14.355／9.551ms；同样保留5376渲染对象、Scene4675／Game99个世界绘制，没有LOD削减。满帧尾延迟仍未达成。

独立CPU窗口5320.659ms／2860样本；完整原件中BehaviourRunner.tick的采样self从上一窗口107.830ms变为未采到（0），结合定向扫描次数断言确认重复组件发现快路径已生效，不解释为真实执行成本为零，也不将含Profiler开销的FPS当普通性能结果。当前SceneChangeTracker.observe采样self162.719ms、保留记录107.261ms、publish89.880ms，仍需继续分析主线程工作。汇总脚本曾把空URL视作assets目录而失败，改为只读文件后重放同一原件成功，未重跑原生采样。

已查看Amazonia分离Game和DotA实际Game图像；玩法、完整开局军队／HUD／寻路、LOD及小时级驻留仍未完成。`behaviour-batch-{summary,cpu-comparison,cpu-code-context}.json`、构建／测试／原生日志、原始截图和冻结收据全部保存在`tmp/docs-artifacts/editor-performance-risk/`与`testing-batches/B001/`；文档只提交本结论。本批相关验证结束，下一批0/3；用户编辑器64664保持运行。新反馈的启动Game首帧长等待单独跟进，不计作已修复。

### 第一百四十三阶段／新批次任务1/3：启动视口按需编译内置材质

用户反馈的4374实体工程在独立729876c Release进程复现Game首帧等待10420.539ms；探针报告`viewport-startup-1792896631527/report.json`保留有效Game计时，随后Scene截图误用了仅Game支持的profile参数而使整份探针标记失败，未将其写成完整通过。`crates/mengine-rhi/src/renderer.rs`原先每次初始化视口均同步编译36种内置材质管线；现在保留该设备自己的ShaderModule，只为实际材质键创建管线，随后复用。混合、深度写入／相等和单双面键保持完整；自定义／错误材质路径沿用既有逻辑。

`nativeViewportRequests.ts`保存当前错误，切换请求归属和成功返回时清除；`panels/Viewport.tsx`区分首帧准备与真实Game／相机预览失败，Game失败原因同时写入Console。避免原生失败仍显示永久渲染占位。`scripts/qa-viewport-startup.mjs`复制同一游戏工程，在独立配置中只测Edit模式首次Game／Scene，不启动Play；记录第一帧、输入／EXE摘要、原生profile和截图，可用`--first-frame-timeout-ms`指定本机预算，默认15000ms，正常关闭仅限自有QA进程。

针对性GPU检查：初始化内置管线为0，全部36种首次创建／第二次复用与GPU Validation通过；本机初始化2162.097ms，另外编译全部36种用时6600.044ms。既有透明／cutout／混合像素检查通过。四个相关前端文件43项逻辑检查最终通过，覆盖请求失败／恢复与状态文案、瞬时错误、归属切换、资产刷新及首帧期间不重复加载浏览器模型；首次4项失败为旧源提取夹具缺少后续新增的Scene变量与空间查询，补齐后仅复测对应两文件5项全部通过，失败记录保留。前端构建（含tsc，Vite3.17秒）、QA语法及差异检查通过。

当前1/3，按已复现故障执行必要首帧定向验证：构建新原生程序，运行`node scripts/qa-viewport-startup.mjs --first-frame-timeout-ms 8000`并对照上述相同输入；确认首帧实际出现、相机预览与Scene正常、错误日志为空。这里不触发完整地图矩阵、全库测试或驻留循环；其他地图／跨窗口集成登记在后续累计批次。原始产物统一位于`tmp/docs-artifacts/editor-performance-risk/`，稳定60和完整War3继续待完成。

143必要定向原生结论：统一`df7f1cd`custom-protocol Release构建83秒通过，冻结程序SHA256为`9f0fb764ed886e291dde8f20c7d9383d37b98f7d7c614d81eaa2bcdc07d8a3be`，确认内嵌当前index／App／Viewport键。`viewport-startup-1792897166495/report.json`通过8000ms首帧预算，Console错误0，自有进程59600正常退出且发现文件移除；WebView临时缓存因EPERM留在自有tmp目录。核对前后Main.mscene摘要同为`882258f7ac4a660635dc6d2d4008e1014d139f8d155f1871d8e93fe51f0dde61`。首次已接受Game原生采样从10420.539降为4164.863ms，约减少60%；该计时从聚焦Game并清理Profiler后开始，不含启动进程和工程打开，也不是稳态FPS。新版工程打开1931.545ms单独记录，不拿两种时间口径混算。

实际Game仅创建5种内置管线、Scene1种；已查看游戏菜单完整画面与Strategy camera预览，均有真实内容。Scene在Game等待期间已经后台准备，因此切换后31.976ms获得样本不能解释为Scene冷初始化耗时。`startup-native-comparison.json`保存相同输入、EXE与计时口径；构建／GPU／前端日志及冻结收据均在同一tmp任务目录。首轮探针失败及旧夹具失败记录保留。新QA脚本换行为LF后差异检查通过；生产源码与已构建程序一致，没有重复构建或原生复测。当前任务实现与必要复现验证完成并提交推送，批次仍为1/3，其他集成范围按累计规则待测；用户编辑器64664保持原进程。

### 第一百四十四阶段／新批次任务2/3：原生场景观察复用可信增量

`agent/eventJournal.ts`的SceneChangeTracker接收可选工厂世界证明，严格要求playWorldSync已认证的世界、相同实体数组和普通JSON序列化／数组迭代环境。初次完整观察仍验证全部ID并生成签名；相同数组直接复用，相邻稀疏补丁读取变化位置；跨多个模拟版本时，对照一份冻结指针列表验证相同ID顺序并定位变化项，再于场景状态序列化成功后更新签名表。密集变化、拓扑变化、伪造／复制数组、JSON原型hook或缺少可信基线时回到完整逻辑。上个世界仅保留WeakRef，额外保存一份冻结实体列表；WeakRef回收后仍可校验列表，不保留世界历史链。场景状态getter引入hook时取消下一次资格；getter重入／reset跟踪器时，使用原观察完成的签名恢复完整表，保留原有回调顺序与异常重试行为。revision、delta排序、历史容量、diff载荷与修改隔离不变。

`store.ts`新增sceneObservationSnapshot，只有可编辑运行数据重新通过既有retainedPresentation结构校验时才返回完整不可变工厂世界，否则使用普通presentationSnapshot。`AgentBridge.ts`消费该入口并传递认证，`App.tsx`仅在Edit继续复用已有preparedSnapshot；运行态让观察器按原100ms节流取可信世界，避免把复制的指针列表冒充不可变索引。普通Edit／脚本直接编辑仍完整检测，输入与乐观revision检查不变。

新增`sceneSparseObservation.test.mjs`8项，加上既有agentEventJournal／presentationSnapshot的17项及agentPlaybackCost的1项，最终26项去重逻辑检查通过。覆盖与完整跟踪器逐项delta／全部revision的diff对照、无变化0次Map比较、两记录变化仅2次比较、密集／跳过版本／重排／增删／空世界／切场景／reset、复制与伪造证明、getter和JSON hook、异常回滚／重入恢复、WeakRef失效，以及真实store→AgentBridge的直接编辑回退与乐观输入保护。首轮两个新夹具分别把构建补丁的Map访问计入观察器、漏设桥接boot-ready而失败；修正后仅复测两项通过，新增重入项单独通过。TypeScript接口最终通过，未重复已通过逻辑或扩大范围。

同进程原版Amazonia场景7433实体的局部CPU对照，2轮预热／7轮计量、每轮12帧、交替顺序并逐帧核对delta和完整diff：无实体变化中位数1.087675→0.013267ms，64记录变化1.100358→0.135233ms，全部7433记录变化走完整比较15.757475→15.654883ms，密集路径不宣称收益。此范围只含observe，不含工厂构建、store校验、整个AgentBridge、模拟、IPC或实际FPS。脚本`benchmark-sparse-observation.mjs`及`sparse-observation-{benchmark,tests,new-tests,retest,reentrant-tests,final-typecheck}.log/json`均保留在`tmp/docs-artifacts/editor-performance-risk/`。

本项实现及定向检查完成，批次2/3；没有重新构建前端／原生程序或运行地图矩阵。下一独立任务完成后统一构建，合并143–145的Amazonia／DotA加载与各材质状态、首帧、Play／Pause／Step／Stop与重启、多窗口revision与scene.diff／乐观写入、暴露编辑／隐藏恢复及普通FPS／CPU采样验证。最近原生程序仍df7f1cd，稳定60、LOD和完整War3继续待完成。

### 第一百四十五阶段／批次补充任务：原生Play私有JSON解析与保留

`src-tauri/src/native_play_response.rs`供start／step_editor_play使用：可选raw参数返回同一JSON内容的二进制响应，默认仍返回原JSON对象契约。`playRuntime.ts`请求该格式，旧后端／对象响应保持原有复制路径。纯HostWorldSnapshot与形状转换提取至`worldSnapshotView.ts`，`editorTransport.ts`保留原导出。`playWorldSync.ts`的parseRetainedNativePlayResponse只接受字节，使用内置解析器建立私有树，转换／归一化后冻结并认证实体根；已拥有的组件无需再次逐实体JSON stringify／parse。可变对象不会进入采用路径，普通保留API不变；自定义映射／归一化、JSON原型hook等仍执行复制，非有限数与负零保持JSON往返语义，非法字节和快照拒绝发布。返回容器中的组件别名也已冻结，组件子对象不单独取得实体资格。

`playStepTiming.ts`的可选responseTransport明确binary-json／json来源，复制时只读取一次，未知值不认证。二进制响应的解析和保留计入applyMs，Profiler对应标为“IPC encode and delivery”与“Decode, apply and retain delta”；对象路径沿用原阶段口径，不能把解析移动解释为IPC总收益。QA可选`--binary-play-response`在两个分离视口逐份核对实际所有者来源，`--scene-observation`检查真实scene.diff重建Step后的完整世界、静止空diff及过期／当前revision乐观写入。

运行态观察每100ms一次，通常跨多个模拟版本。144的同ID顺序指针对照覆盖这一实际节奏；额外只保留一份冻结实体列表，reset／无资格观察时清除，不持有世界链。每次跨6个模拟版本、64记录变化的7433实体对照中，observe中位数1.166342→0.193742ms，逐份delta和完整diff一致；重排和重复ID仍完整校验。此为144同一功能的补充，不增加任务计数。

必要定向检查：既有playRuntime／playWorldSync／观察路径33项、新增原生响应7项、既有计时3项及跳帧1项最终通过，共44项去重逻辑检查；覆盖大ID／中文／特殊键、冻结与外部修改隔离、子对象资格、负零／溢出、非法UTF8／结构、原型hook／映射／归一化覆写、真实driver的二进制启动／reset／稀疏／重排／旧对象混合／quit／stop、来源元数据及阶段口径。Rust `native_play_response`的1项确认二进制和JSON解码载荷完全相同，默认契约与字段值保留；原生测试构建39.73秒通过。TypeScript最终接口、QA语法与差异检查通过。

同一Amazonia输入的相同JSON字节，2轮预热／7轮计量、每轮12次并交替顺序，完整核对结果：0实体解析／转换／保留中位数0.004025→0.004458ms，64实体0.181392→0.093850ms，7433实体／3003930字节27.328067→15.875867ms。包含首次JSON解码及保留，排除Rust序列化、IPC交付、后续元数据发布／store与实际FPS；空包没有收益，不以此声称整帧改善。脚本`benchmark-owned-play-response.mjs`、原件／样本和`owned-response-*`日志，及跳帧对照均在`tmp/docs-artifacts/editor-performance-risk/`。

本批实际包括143、144、并发提交的地图导入依赖修复01102d4和145，共4项；合并验证使用包含全部变更的cab5035。统一构建后以同一冻结程序检查启动8秒预算、DotA当前导入器冷转换／缓存加载／全景选取／工程重开、Amazonia多窗口来源与scene.diff／乐观写入／Pause／Step／Stop／重启、隐藏／旋转／尺寸切换及独立CPU采样。私有解析改变组件树寿命，因此合并执行5轮等时Play／Stop驻留；复用143未改变RHI代码的36种管线和透明混合GPU检查，不重复资产遍历。结果见本批结论。


### 地图导入依赖自动准备：远程 Git 拉取故障修复

变更路径：`scripts/prepare-frost-map-import.py`、`scripts/runtime-import-frost-map.py`、`scripts/convert-warcraft-assets.py`、`scripts/test-frost-import-tools.py`、`docs/designs/frostbound-realms/original-map-import.md`。首次导入自动准备 MdxExport、NodeMetadata 和 PKWARE blast，源码指纹及完整运行文件摘要决定复用／重建，工具在独立目录完成后原子发布。并行准备采用进程锁；下载中断、残缺 ZIP 和损坏 DEFLATE 可重新下载。Python 依赖检查移到作业异常处理内，失败可写入 result.json。基础环境仍需 Python/NumPy/Pillow、Node.js、.NET 10 SDK、微软 C++ x64 工具及 Windows SDK；完整工具复用只需 .NET 10 运行时。原版 MPQ 路径须符合目标机器，工具不会安装系统软件。

本次按已知故障执行最小复现与定向验证：`python scripts/test-frost-import-tools.py` 10 项、`python scripts/test-frost-map-cache.py` 7 项、使用新构建 blast 的 `python scripts/test-warcraft-mpq.py` 6 项通过。覆盖首次准备、离线复用、运行配置缺失、DLL 损坏、源码升级、构建失败／部分产物、外部 blast 覆盖、进程被终止后锁释放、缺少 NumPy 的实际 CLI 错误收据、下载中断与压缩数据损坏恢复。

真实验证在 `tmp/docs-artifacts/map-import-dependencies/cold-checkout/` 复制受 Git 管理的脚本与第三方源码，资产库和样例只读复用当前工程，输出写独立 project。首次手动准备及 DotA 转换通过后，将其工具和下载源码移到证据目录，再由实际导入入口从空工具／源码缓存自动下载构建并转换 `DotA_v6.83d.w3x`；原图 SHA256 为 `c06547206849f7931ad61509e21b76d22d63ae38d05fe7f35dab48c3dff56ddf`，461 个输出文件校验完成，cached=false。自动入口第二次使用了首轮 MPQ 成员缓存，模型派生产物重新生成；不将其写成所有资源缓存均为空。随后禁止下载和构建函数，实际入口仍成功复用 cached=true。补充 DEFLATE 异常恢复后仅重跑受影响的工具测试，不重复全图转换。结果在 `verification.json`、`auto-job/{result,progress}.json`、`auto-job/converter.log`、`tools-tests.log`、`mpq-tests.log`。

本项实现及故障定向验证完成。承接前两项已提交任务，本项提交后该批达 3/3；前两项登记的统一原生视口／多窗口／Play 生命周期集成及本项远程电脑重试仍待执行，保留原队列，不开始下一批或标记整批通过。本项没有修改编辑器代码，也未重建编辑器；DotA 验证范围为地图转换与缓存，完整对局规则及远程本机运行不在已通过结论中。

### 第一百四十三至一百四十五阶段及地图导入修复：合并验证结论

统一cab5035（包含01102d4）前端构建含tsc通过，Vite3.26秒；custom-protocol Release构建73秒通过。119项相关JavaScript检查全部通过、0失败；Rust响应契约1项通过，143的2项GPU检查因RHI源码未变直接复用。冻结程序SHA256为`f4457eb31274e5ade35c9f1b9c9146b426d6914162d551f4761d37d10ae7fe4f`，18份源码／脚本及58份前端文件摘要与当前文件一致，核对内嵌index-DApOw4OS、App-JFgrg38u、Viewport-BXhlENF_及agent-schemas-DZwafEfU。没有逐任务重跑完整地图矩阵。

5份原生报告全部通过、错误日志0，自有进程正常退出且发现文件移除：`viewport-startup-1792900009477`、`arbitrary-map-1792900034708`、`map-session-1792900137550`、`map-session-1792900426831`、`map-session-1792900461657`。WebView缓存仍可能因EPERM留在各自tmp目录。相同4374实体／Main.mscene摘要的Game首个已接受原生帧3965.720ms，通过8秒预算；此前旧版10420.539ms。计时从聚焦Game和清理Profiler后开始，不含进程启动／工程打开，工程打开2373.451ms单记；Scene11.407ms已在Game初始化期间预热，不作为冷Scene耗时。已查看启动场景与Strategy camera预览、DotA Game及Amazonia重启Game，画面有真实内容。

DotA使用当前导入器实际冷转换37.187秒、相同包缓存加载3.630秒，选择／取消、持续进度、全景选取与关闭重开通过。新包`user-v2-706842d1b8edf6050903938f6c385fe96ed489fd72cc2a7fb0a66af4e76ad810`重新核对身份、原图摘要、32项当前packageInputs、JASS实现与单位绑定生成器；缓存入口已校验461个输出文件。源码和转换器指纹变化后未复制旧包充当新缓存。DotA无编辑器单位放置，绑定定义／放置均0，CreateAllUnits入口及fullMapScript=false、gameplay=false保持能力边界。当前本机的原生消费已验证，远程电脑重试和独立Player／SDK分发仍待确认。

Amazonia7434实体多窗口报告逐份验证Scene／Game耗时的binary-json来源；真实scene.diff可重建暂停Step后的世界，静止diff为空，过期revision写入被拒绝、当前写入被接受。Game重开、Pause／Step／快捷键、地图重载、Stop作者恢复与Undo／Redo、重启通过。隐藏Scene原生帧与浏览器paint均0，恢复、连续旋转、分隔条及960×900／1280×720尺寸切换通过。

普通多窗口Scene59.789／Game59.613FPS，p95呈现间隔21.8／26.6ms，原生平均7.775／8.235ms；上一批59.26／59.84FPS、22.5／27.5ms，不能用单次差异确认整帧收益。DotA Scene60.016／Game59.248FPS，p9523.5／21.3ms，原生14.310／10.568ms；仍有5376对象及Scene4675／Game99绘制，没有LOD削减，稳定满帧尚未达成。

独立主WebView CPU窗口5279.169ms／2844样本，SceneChangeTracker.observe加权采样self从旧窗口167.731降到9.444ms。旧值合计同一callFrame的多个调用节点，历史162.719ms仅为其中单节点。retainPlayRecord本次未采到，旧值107.261ms，不解释为实际零成本；新私有解析器self41.947ms。解析阶段归属已移动，不能直接相减作为总CPU收益，也不把采样运行FPS当普通基线。

驻留报告289秒，5轮各运行15秒、Stop后空闲20秒；20份内存样本核对相同根PID／创建时间、唯一子PID、私有字节求和和5轮持续时间，空闲均7进程。根私有内存依次4593.688／4721.277／4686.602／4703.551／4701.879MiB，首末+108.191、后三轮+15.277MiB；进程树首末+91.582、后三轮+45.633MiB。走势非单调，不能判定泄漏，也不能证明长期稳定；原因尚未确定，不归因于私有解析或分配器预热。长期驻留风险继续保留。

构建收据、5份原生原件、CPU对照、来源核对和汇总位于`tmp/docs-artifacts/editor-performance-risk/build-cab5035/receipt.json`、`owned-response-batch-{driver,summary,cpu-comparison}.json`、`owned-response-fresh-map-proof.json`；地图／多窗口截图与原始报告在`tmp/docs-artifacts/testing-batches/B001/`。本批4项的本机相关集成结束，下一批0/3；用户编辑器64664保持运行。尾延迟、长期驻留、LOD、完整开局军队／HUD／寻路与命令、完整原图脚本及War3保真继续待办，未标记完整游戏目标完成。

### 第一百四十六阶段／新批次任务1/3：原生多视口共享GPU设备

变更路径：`crates/mengine-rhi/src/{renderer,headless_context,headless_context_tests}.rs`、`crates/mengine-rhi/examples/benchmark_headless_viewports.rs`、`crates/mengine-editor-host/src/viewport.rs`。EditorViewportRenderer的原生headless入口按backend和对象布局复用同一Adapter／Device／Queue，并发冷初始化合并为一次；各视口的渲染目标、shader／材质／网格缓存、对象缓冲及回读仍独立。进程池仅持有Weak，最后一个视口释放后不保留上下文；创建失败可重试，收到device-lost通知后新视口建立新上下文，既有使用者自行释放。原有异步独立headless和surface入口保留，surface仍按自身兼容性选择设备。

7项去重定向检查通过：3项纯池逻辑、3项新增GPU及既有1项alpha GPU。覆盖并发一次初始化、弱引用释放／重建、backend与uniform／indexed布局隔离、失败重试、失效上下文替换、同名资源／不同颜色的并发完整像素与独立设备对照、关闭一个视口后另一视口继续绘制，以及真实device.destroy后新上下文成功绘制且GPU Validation无错误。最终`cargo check -p mengine-editor-host --release`通过；没有前端改动，未重建完整Editor或运行地图矩阵。

必要定向基准：同一冻结example分别以`isolated`／`shared`启动独立进程，3组反转顺序对照，每进程同时保留3个1280×720空视口。初始化总时长中位数6035.395→4059.539ms，第三个视口存活时的进程私有内存1317.480→738.992MiB，减少578.488MiB。采样PowerShell进程不计入根进程私有字节，采样耗时排除在构造计时外；不是VRAM、地图加载、首个Game画面、FPS或长期驻留结果，也不能据此认定上一批108.191MiB波动的原因已经解决。冻结example SHA256为`921ac0cdf525e8df68ebd0e145eed1e4f1a76cd61195273d69a199a5d2f3bd3a`。

复现：`cargo test -p mengine-rhi --release --lib headless_context -- --nocapture --test-threads=1`及`material_alpha_preserves_opaque`筛选；`cargo run -p mengine-rhi --release --example benchmark_headless_viewports -- isolated`／`-- shared`。分段测试、最终接口检查、基准原件／汇总与源码摘要均在`tmp/docs-artifacts/editor-performance-risk/headless-context-*`。当前1/3，待另外两项合并构建后验证真实启动、Scene／Game／相机预览并发、材质／纹理热更新与GPU计时、旋转／尺寸／隐藏、项目关闭重开和5轮Stop／Play内存；普通FPS与CPU采样继续分开。用户编辑器未重启，稳定60、长期驻留、LOD和完整War3保持待办。

### 第一百四十七阶段／新批次任务2/3：内置UI管线按批次状态创建

变更路径：`crates/mengine-rhi/src/ui.rs`。分段采样确认共享设备后的三个视口，UI初始化分别723.516／702.010／695.157ms；272e65b中的UiRenderer在构造时创建20种混合／深度／模板状态管线。现在保留设备自己的内置ShaderModule，初始缓存为空，仅在prepare遇到对应普通UI批次时创建，后续复用同一GPU管线。Push／Pop仍规范化为Alpha，状态范围仍20种；空UI不创建内置管线，模板引用、格式／采样数、自定义与错误材质路径保持原语义。首次状态编译计入既有pipeline_prepare_ms，首次使用新状态仍需编译，不能把构造阶段减少的时间当成全部消失。

4项去重GPU检查通过：新增BGRA单采样20状态首次创建／第二次复用与空计划检查，既有软裁剪像素、模板／自定义／错误管线及采样特效参数检查。软裁剪用例修改前后各运行一次，12种输入×32／48尺寸的159744字节完整RGBA逐字节相同，涵盖模板、深度投影和自定义／错误材质；不是全地图视觉验收。最终Editor Host Release接口检查通过，前端及完整Editor未重建。测试命令为`cargo test -p mengine-rhi --release --lib`分别筛选`builtin_ui_pipelines_are_created`、`soft_clip_transitions_match_explicit_full_viewport_clips_on_gpu`、`stencil_pipelines_encode_on_an_available`、`sampled_effect_parameters_match_custom_hooks_pixels`，均带`-- --nocapture --test-threads=1`。

定向构造对照复用146冻结程序与本项冻结example，3组反转顺序、每次独立进程，各保留3个共享设备的1280×720空视口，均未绘制UI。总构造中位数4050.630→1945.799ms；根进程私有内存738.820／735.828MiB，没有证明实质内存收益。这是空视口准备时间，不是Game首帧、地图加载、FPS或长期驻留结果。新增example SHA256为`8d6b7b262c2fbfb531b9bfa68c4f383620cd75d74ef6e23a90988269e3f4c4ae`。`headless-init-trace.log`、`ui-pipeline-{benchmark,benchmark-summary,pixel-proof}.json`、分段测试和原始RGBA均在`tmp/docs-artifacts/editor-performance-risk/`。

当前2/3，先提交实现与待测记录；第三项后统一构建，承接146的真实启动／并发视口／热更新／隐藏尺寸／关闭重开及驻留场景，并检查UI首帧与首次出现模板／混合状态、错误材质恢复和普通FPS。用户编辑器保持原进程；稳定60、长期驻留、LOD、完整原图脚本与War3保真继续待办。

### 第一百四十八阶段／新批次任务3/3：复用固定BRDF积分编码

变更路径：`crates/mengine-rhi/src/ibl.rs`。128×128、每像素256次积分的固定BRDF查找表，以进程内OnceLock保留只读u16编码数据；首次调用计算，后续视口直接读取相同65536字节载荷。每个视口仍创建自己的纹理与sampler，GPU上传和格式保持，缓存不持有项目或GPU设备；关闭项目后只保留这份固定CPU数据。积分公式、尺寸、采样数及f16转换不变，首次计算成本仍存在。

3项定向CPU／Shader契约检查通过，含3个并发调用的同一只读数据、全部32768个编码值与逐次计算对照、固定逻辑字节数、原有有限性／范围和环境预滤波WGSL校验。手动基准在修改前单独运行通过，2轮预热后7轮完整积分／编码耗时中位数78.4483ms，校验和372753845；该成本现在只在进程首次发生，不把省去的重复计算直接外推并发启动墙钟或FPS。复现：`cargo test -p mengine-rhi --release --lib ibl::tests -- --nocapture --test-threads=1`；手动筛选`benchmark_brdf_lut_encoding -- --ignored --nocapture --test-threads=1`。日志为`tmp/docs-artifacts/editor-performance-risk/brdf-encoding-{before-benchmark,tests,final-test}.log`。

146–148达到3/3，提交后统一构建custom-protocol Release；前端源码／dist未变且摘要匹配时复用已验证前端。合并验证实际首次Game画面、材质／纹理热更新与错误恢复、姿态／透明选取、DotA有效缓存与关闭重开、Amazonia多窗口／scene.diff／暂停步进停止重启、5轮等时驻留、隐藏旋转尺寸及Profiler。普通FPS与硬件计时单独采样，复用未受影响的导入转换、前端逻辑和已通过GPU范围；当前仍是实现与定向检查完成，实际程序收益另记，不宣称稳定60、长期驻留或完整War3完成。

#### 146–148批次补充：共享设备回读等待

ff02e3b的启动、资源热更新、空间选取及DotA缓存／重开检查通过；实际多窗口在Game重开后停止原生出帧，Scene和Game均报告shared frame timed out。最小复现以两个共享设备的1280×720视口并发渲染／回读，120次预期只完成13次即超时。当前wgpu 24 DX12设备的fence等待复用同一event；并发阻塞poll可消耗其他等待者的信号。此故障属于本批共享设备实现的补充修复，不增加任务计数。

变更路径：`crates/mengine-rhi/src/{headless_context.rs,renderer.rs,readback.rs,headless_context_tests.rs}`、`scripts/qa-frost-map-session.mjs`。每个GpuContext创建独立poll门闩，Renderer与回读ticket共享其Arc，仅在阻塞device.poll期间持锁；渲染提交、RGBA整理、每视图资源和回读池继续独立。ticket保留门闩所有权，设备布局／独立设备仍使用不同门闩。QA记录两个视口的GPU状态、阶段及逻辑内存，开启硬件计时时检查实际Forward HDR和Texture readback copy结果。

同一最小复现修复后120次完整像素对照通过；纳入常规GPU回归。4项共享设备与5项回读定向检查通过，覆盖最后所有者释放、设备丢失、独立布局、取消与反序完成、尺寸／格式／映射失败恢复及GPU查询。命令：`cargo test -p mengine-rhi --release --lib headless_context_tests -- --nocapture --test-threads=1`与同参数`offscreen_readback_`筛选。日志在`tmp/docs-artifacts/editor-performance-risk/shared-poll-{before-stress,after-stress,context-tests,readback-tests}.log`。

统一原生验证完成：146–148及补充5a25c50在同一custom-protocol Release上通过8个用例。构建81秒，58个前端产物摘要未变并复用；冻结程序`tmp/docs-artifacts/editor-performance-risk/build-5a25c50/mengine-editor-tauri.exe`，SHA256为`1b5b78b518e9d2c228b3c2829e710698c32c29878a25a09a290be858c66766a2`。因修改公共回读路径，同步覆盖实际资源恢复、选取和DotA缓存，复用未变化的导入转换、前端逻辑及不相关CPU检查。8个测试进程均正常退出、发现文件移除，记录中无控制台error；WebView隔离缓存因EPERM保留。用户编辑器PID64664保持原进程，未重启。旧多窗口失败保留诊断记录，修复后的本机集成通过。

- 启动`viewport-startup-1792907609807`：打开工程1882.664ms；随后Game首次接受原生帧2693.850ms，不含进程启动／工程打开。Scene已预热，切换后30.594ms，不能视为冷启动。主菜单及相机预览截图已检查。
- 资源热更新`resource-poll-1792907925560`、空间选取`spatial-picking-1792907932984`通过；覆盖材质／实例／Shader／父资源恢复、姿态／透明／父级／可见性／Play重启选取。DotA有效缓存／选取／关闭重开`arbitrary-map-1792907955225`通过，14437实体；导入器未变，未重复冷转换。
- Amazonia多窗口`map-session-1792907633375`通过7434实体、Game关闭重开、精确版本关联、稀疏scene.diff、Pause／Step／快捷键、Stop作者恢复和undo／redo、再次运行及5轮驻留。隐藏／尺寸／旋转`map-session-1792908015446`通过，隐藏Scene停止原生与浏览器绘制，恢复后继续出帧。Game与第五轮再次运行截图已检查。
- GPU多窗口`map-session-1792908051954`和Profiler界面`profiler-bundles-1792908110787`通过；Scene／Game均启用硬件计时，timestamp period为10ns，各自产生有限Forward HDR及Texture readback copy等6个阶段。普通FPS用例关闭GPU计时，不能混用采样比较。

普通多窗口最近240间隔：Scene59.429／Game59.924FPS，p95间隔23.8／21.7ms，平均原生render7.897／8.397ms。DotA Scene59.979／Game59.381FPS，p9524.0／22.7ms，render14.580／9.591ms。单次数据未证明稳定60或整帧收益；本批确认首帧准备优化与并发回读故障修复，不新增LOD削减。

5轮各运行15秒／Stop空闲20秒，20份内存样本的进程身份、创建时间及求和已核对，空闲均7进程。根私有内存3204.688／3437.773／3487.355／3470.293／3464.289MiB，首末+259.602MiB、后三轮-23.066MiB；进程树首末+330.957MiB、后三轮+5.383MiB。较旧版本绝对占用降低，当前增长非单调且原因未确定，不能据此判定长期稳定或排除泄漏。

执行入口`tmp/docs-artifacts/editor-performance-risk/run-shared-poll-batch.ps1`，汇总`shared-poll-batch-{driver,summary}.json`，逐项日志`shared-poll-batch-native-*.log`；实际地图／窗口报告与截图在`tmp/docs-artifacts/testing-batches/B001/`。相关本机批次结束，下一批0/3；尾延迟、长期驻留、LOD及完整War3规则继续待办。

### 第一百四十九阶段／新批次任务1/3：按需核对GPU分配器占用

已有每视图约78／82MiB的逻辑统计不覆盖完整设备分配、驱动私有堆及流水线，不能解释根进程3GiB以上占用或反复运行后的增长。新增`profiler.get_samples`参数`includeGpuAllocator`（默认false），按需读取现有原生视口所属GPU设备的分配字节、内存块预留字节、分配数、块数、耗时和最多64组资源标签汇总。每个进程的GpuContext分配单调设备标识，共享视图返回相同deviceId；这些总量只能按设备计一次，不能再加到逐视图逻辑估算。没有视口返回null，后端不支持时available=false且计数字节为null；不将缺失值写成0。后端报告不代表系统GPU驻留、驱动私有堆或进程CPU内存。

变更路径：`crates/mengine-rhi/src/{headless_context.rs,renderer.rs,lib.rs,headless_context_tests.rs}`、`crates/mengine-editor-host/src/{lib.rs,viewport.rs,viewport_gpu_memory.rs}`、`packages/editor/src-tauri/src/{lib.rs,native_gpu_memory.rs}`、AgentBridge／querySchemas及MCP server、`scripts/qa-frost-map-session.mjs`。不在逐帧路径采集分配器，也不为查询创建renderer；原生命令在工作线程读取现有视口，显式查询期间持该视口锁，耗时单独返回。QA的`--gpu-memory-diagnostics`在既有进程内存采样阶段同时留存Scene／Game设备数据。

3项定向检查通过：后端不支持与有效空报告的区分、标签合并／稳定排序／64组上限，以及真实GPU共享／独立设备标识和新增8MiB缓冲区归属。该GPU夹具实测已分配85983232字节、预留335544320字节，说明预留与有效分配不能混用；不是实际地图或进程内存结论。TypeScript、Tauri Release接口检查、两份JS语法检查通过。日志`tmp/docs-artifacts/editor-performance-risk/gpu-memory-diagnostics-{tests,gpu-test,typescript,tauri-check}.log`；筛选`viewport::gpu_memory::tests`（editor-host）与`gpu_allocator_diagnostics_`（rhi）。

9471003定向诊断完成：前端生产构建通过，原生custom-protocol Release构建83秒；冻结程序`tmp/docs-artifacts/editor-performance-risk/build-9471003/mengine-editor-tauri.exe`，SHA256为`6504ff4491d876ae31e9d3bdd97047ca5a03222f46f270d2f99f14b482c807df`。33项来源摘要、61个前端文件摘要及4个内嵌入口已核对。为定位上一批已知增长，仅执行带采样的3轮Amazonia运行／停止复现，不作为整批性能验收。

`map-session-1792909115555`通过7434实体的多窗口、暂停步进、停止及3轮各运行15秒／空闲20秒。14个阶段的进程身份、创建时间、求和、GPU数据和同设备标识已核对；所有Scene／Game读取均为deviceId=1，均有有效后端报告，单次后端查询最高3.2301ms。3次等时空闲GPU分配1100.250／1104.250／1102.812MiB，预留均1408MiB；根进程私有内存3217.578／3213.824／3244.965MiB，首末+27.387MiB。本次未重现上一批约260MiB增量，不能据此排除长期增长或将预留容量认定为其原因。

最终设备标签中mesh_vb为7940份、509.938MiB，material_texture为93份、201.750MiB；这是后端分配数据，含多个视口，不能与某个视图的当前可见逻辑字节直接相减。下一步优先核对顶点缓冲的分配粒度与跨视图重复几何，针对实际资源成本优化。进程正常退出、发现文件移除，WebView隔离缓存因EPERM保留，用户原编辑器未重启。日志`gpu-memory-diagnostics-native.log`、汇总`gpu-memory-diagnostics-summary.json`均在上述临时证据目录，原始地图报告在`tmp/docs-artifacts/testing-batches/B001/`。

完整默认关闭／按需采样、空工程、共享视图、项目关闭／重开和其他工具兼容场景，留待本批累计3项后的合并验证。当前1/3，尚未宣称内存增长已修复。

### 第一百五十阶段／新批次任务2/3：同设备复用完整相同的顶点数据

变更路径：`crates/mengine-rhi/src/{headless_context.rs,mesh.rs,renderer.rs,shared_mesh_vertices.rs,shared_mesh_vertex_tests.rs}`、`crates/mengine-rhi/examples/shared_mesh_memory.rs`及host的内存来源说明。GpuContext内以完整顶点字节查找不可变GPU缓冲：先哈希，再逐字节确认，覆盖位置／法线／UV和长度；相同字节可以跨网格键及视图复用，索引拓扑、变换、包围盒、选取数据和材质保持各自语义。哈希在设备缓存锁之外计算，查找和首次上传合并；上传准备计时包含该成本，已有顶点不再重复上传。

索引只持Weak，实际网格持Arc；仍有其他所有者时不进入可写空闲池，最后所有者以Arc::try_unwrap原子转移后才允许复用写入，防止并发Weak升级与释放竞争。每设备保留的CPU比对载荷上限64MiB，最多16384个哈希键、每键4个Weak候选；元数据按FIFO替换，不延长GPU所有者寿命，超过载荷预算走原私有缓冲路径。该CPU载荷和元数据有额外成本，不能视为零成本GPU去重；现有逐视图逻辑字节可能重复计数，host来源说明已同步更新。

7项定向GPU检查及最终Editor Host Release接口检查通过，覆盖强制哈希碰撞、法线／UV不同、载荷预算／Weak元数据上限、并发上传合并、完整RGBA与独立renderer对照、热更新／不同拓扑／关闭另一个视图、外部注册缓冲完整字节保持、前一提交的像素保留、空间包围盒更新和120次并发回读。筛选为`shared_vertex_uploads`、`exact_bytes_resolve_collisions`、`recycled_vertices_preserve`、`registered_vertex_aliases`、`shared_device_preserves_concurrent`、`spatial_culling_submits_camera_shadow_union`、`concurrent_shared_device_readbacks_complete`，命令均为`cargo test -p mengine-rhi --release --lib <筛选> -- --nocapture --test-threads=1`。日志`tmp/docs-artifacts/editor-performance-risk/shared-vertices-*.log`。

修改前后各1个独立进程，两个共享设备视图各上传2048份不同小网格、两个视图内容相同但键名不同。设备mesh_vb从4098份／256.125MiB降至2050份／128.125MiB，减少128MiB；第二视图2048次命中。设备全部分配328.625→200.625MiB，分配器预留576→320MiB。单次夹具首视图墙钟49.5478→58.9744ms、第二视图75.4158→2.0864ms，包含队列flush和GPU完成等待，不能作为纯CPU或稳定性能结论。不是实际地图FPS、进程私有内存、系统GPU驻留或长期收益证明。

夹具`cargo run -p mengine-rhi --release --example shared_mesh_memory`，原始`shared-vertices-{before,after}.jsonl`、冻结EXE及`shared-vertices-memory-summary.json`均在上述临时目录；基线生产来源ce5f016，前后夹具代码相同。当前149–150为2/3，第三项后统一原生构建并验证Amazonia／DotA的实际分配、FPS、Pose／材质／几何热更新、选取／阴影／视图隔离、项目关闭重开及Stop驻留；本项未重建完整Editor或重复地图转换，当前用户进程保持原版本。

### 第一百五十一阶段／新批次任务3/3：同设备复用不可变材质纹理

变更路径：`crates/mengine-rhi/src/{headless_context.rs,renderer.rs,shared_material_textures.rs,shared_material_texture_tests.rs}`、`crates/mengine-rhi/examples/shared_texture_memory.rs`、host纹理内存来源说明及`scripts/qa-viewport-startup.mjs`。GpuContext以尺寸、sRGB／线性格式和完整RGBA8字节查找不可变材质纹理，哈希后逐字节确认；网格材质槽和sampler保持独立。先查询已有纹理，未命中时在共享锁外计算原有Mip链，再次检查并合并GPU创建。各视图持Arc，查找仅Weak；替换只改本视图的材质映射，原有绑定和bundle失效逻辑保持，其他视图继续使用各自内容。字体、动态UI及其他纹理路径保持原有实现。

CPU比对载荷上限64MiB／设备，最多2048个哈希键、每键4个Weak候选，超预算使用私有纹理，不延长已释放资源的GPU寿命。该载荷有额外CPU内存成本；与150的顶点载荷分别计量。逐视图逻辑纹理估算可能重复计数，物理分配使用149的设备报告去重核对。

9项定向检查通过：2项Mip过滤／非二次幂边界、2项新GPU完整像素／并发合并／不同尺寸与格式／热更新／无效数据／最后所有者及碰撞／预算／Weak元数据检查，另有2项纹理生命周期、1项材质bundle即时释放、1项角色参数及1项缺失纹理错误回退。筛选`material_mips_`、`shared_material_texture`、`material_texture_lifetime_tests`、`material_changes_release_obsolete_bundle`、`material_texture_roles_and_map_parameters_remain_distinct`、`only_non_empty_unavailable_material_textures`，命令为`cargo test -p mengine-rhi --release --lib <筛选> -- --nocapture --test-threads=1`；启动QA新增`--allocator-lifecycle`核对默认不采样、共享设备、项目关闭空值及重开新设备，JS语法检查通过。

修改前后各1个独立进程，两视图各上传16种512×512 RGBA8纹理，视图内容相同、键名不同。material_texture分配32份／44MiB→16份／22MiB，设备全部分配减少22MiB，预留均320MiB。首视图单次墙钟232.2939→238.5665ms，第二视图232.7657→4.9652ms，含队列flush和GPU等待；夹具新增CPU比对载荷16MiB，不能把GPU节省直接当成进程私有内存或FPS收益。原始`shared-textures-{before,after}.jsonl`、冻结EXE及`shared-textures-memory-summary.json`在`tmp/docs-artifacts/editor-performance-risk/`，夹具命令`cargo run -p mengine-rhi --release --example shared_texture_memory`，基线135b7ab。

149–151已达3/3，提交后统一构建并验证：真实启动／相机预览和分配器生命周期；资源／材质／几何／姿态／透明选取及视图隔离；DotA有效缓存／关闭重开；Amazonia多窗口、暂停步进、Stop恢复、5轮等时驻留与设备分配；隐藏旋转尺寸；双视口硬件GPU计时和Profiler。统一使用新冻结程序；前端61文件摘要未变则复用，不重复无关检查或冷地图转换。地图资源设置补充d4bc3b3已保留，诊断程序采用进程级游戏目录配置验证其消费链。当前为实现与定向检查完成，实际地图收益与长期内存结论待该批结果。


### 地图导入故障补充：机器级公共资源目录与 sample setup

变更：`scripts/runtime-import-frost-map.py`、`samples/frostbound-realms/{project.json,setup.cmd,setup.ps1,README.md}`、`scripts/test-frost-game-directory.py` 及既有依赖测试夹具。公共资源位置按显式 `--game`、进程 `MENGINE_WARCRAFT_ROOT`、Windows 当前用户环境变量依次解析；缺失配置或四个 MPQ 不齐时在准备工具之前提示 setup。sample 移除机器路径和固定选图起始目录，构建器继续沿用项目配置。setup 校验输入、允许无效目录重试、保存用户环境变量；`-SessionOnly` 仅设置当前 PowerShell 进程。运行 setup 不写工程配置文件，已继承旧环境值的编辑器需完全退出重开。

针对当前远程缺资源路径故障执行必要定向检查：环境目录测试10项和工具准备测试10项去重通过，包含优先级、用户注册表读取、缺失资源列表、构建前拦截、实际CLI错误收据、Windows PowerShell 5.1参数和交互流程、中文／空格／方括号／带引号路径、Python子进程继承及工程配置字节不变。交互和子进程夹具分别修正输入管道编码及PowerShell原生命令引号传递后仅补测失败项。用真实游戏目录执行 `setup.ps1 -SessionOnly`，同一进程启动 Python，经实际目录解析打开四个 MPQ，并从 War3Patch.mpq 读取 Units/UnitData.slk 共309954字节；验证前后用户环境变量和 project.json 均未变化。校验摘要与日志在 `tmp/docs-artifacts/map-import-environment/`，不提交原始产物。

复现：`python scripts/test-frost-game-directory.py`、`python scripts/test-frost-import-tools.py`；用户入口为 sample 的 `setup.cmd`，或从仓库根目录执行 `powershell -NoProfile -ExecutionPolicy Bypass -File samples/frostbound-realms/setup.ps1`。本项为既有地图导入故障修复补充，不新增独立任务计数；远程用户默认持久化设置和原生选择／导入验收仍待现场或批次执行。本次未重新构建编辑器、未重跑完整地图转换或全库测试；复用已有转换验证，新增验证聚焦环境配置消费链路。


### 地图导入故障补充：进度文件占用不终止转换

远程日志在转换第72类装饰模型后，由 `ImportProgress.report` 的 `os.replace(progress.tmp, progress.json)` 抛出 `PermissionError [WinError 5]`，使整个转换退出。日志不能识别占用进程；本机使用不共享删除权限的真实 Windows 读句柄，已复现相同错误。修改 `scripts/runtime-import-frost-map.py`：进度写入／替换的 OSError 保留旧快照，按后续进度调用重试，失败尝试也参与数量节流，同一作业只警告一次；地图转换和资源校验异常继续正常失败。无重试等待，也不修改引擎读取协议。

`python scripts/test-frost-map-cache.py` 10项通过，新增覆盖真实 Windows 句柄占用／释放恢复、WinError 5 注入后的原子快照与节流、临时文件写入拒绝不打断缓存资源验证；既有损坏资产和路径越界拒绝检查继续通过。实际转换复用隔离工具与资源缓存，在独立目标工程运行 DotA_v6.83d，整个转换期间持续持有 progress.json 读句柄：退出码0、cached=false、461个资源校验成功、旧进度快照未被破坏、进度警告恰好1条。未将结果写成远程机器验收。

证据位于 `tmp/docs-artifacts/map-import-progress-lock/`：`baseline-lock.log`、`progress-tests.log`、`verification.json` 和 `locked-job/converter.log`；实际锁定导入复现入口为该目录的 `verify-locked-import.py`。同一地图导入故障补充不增加独立任务计数。远程拉取后的实际导入仍待重试；未重编译编辑器或扩大到全库测试，其他批次队列保持原状态。

### 资产交付补充：配对提交 Frostbound 元数据

2026-10-25核实并补交827个已跟踪资产的既有sidecar，保留原文件GUID与导入参数；当前10,915个受支持资产的暂存区配对完整、格式合法，新增GUID在本工程内无碰撞。另1个无原资源的孤立meta保持原状。新增Git提交hook及安装入口、AGENTS必检规则和npm检查命令，覆盖表补齐原生粒子格式mparticle；克隆后执行npm run setup:git-hooks，已有自定义hook配置保持不变。

必要检查：4项元数据测试、3项材质身份测试通过；真实临时Git仓库验证缺meta被hook拦截、配对后放行、两种既有自定义hook不被覆盖。原827文件哈希与暂存内容核对，原始审计和hook验证在tmp/docs-artifacts/asset-meta-audit。此项为资产提交完整性补充，不增加功能批次计数，不重跑地图转换或整库测试。远程本地meta可能含不同GUID，先保留metadata-only stash再拉取；具体命令与引用核对要求见docs/designs/frostbound-realms/asset-metadata-coverage.md，未操作远程工作区。


### 第一百四十九至一百五十一阶段批次验证：共享不可变资源

149–151及其补充已完成一次统一Release构建与8项原生集成，下一功能批次0/3。原生生产来源2e6cd5c，冻结程序SHA256为f5eba6e30e0d01c13675a64402d4afcbd8d1da99a1ab0c1abc597ae62b12ede1；构建82秒，61个前端产物摘要未变并复用。45项源码／输入摘要已核对，最终DotA使用外部导入脚本9e4e686，差异单列在收据validationOverrides，不改写原生构建来源。8项测试进程均正常退出且发现文件移除；用户编辑器PID64664保持原进程。

覆盖：编辑态启动／项目关闭重开和设备分配生命周期；Amazonia多窗口、二进制Play同步、暂停步进、Stop恢复与5轮等时驻留；资源热更新；几何／姿态／透明／父子变换／Play可见性选取；隐藏页签停刷、旋转尺寸及相机预览；硬件GPU计时；Profiler界面；DotA14437实体的有效缓存进入、3次场景选取及项目关闭重开。另补充512对象／32网格别名／2纹理键的完整RGBA对照，实例化与bundle路径和直接绘制在材质热更新前后像素完全一致，2次绘制、512实例、1次bundle命中；仅测试代码变更。

启动：工程打开1749.449ms，Game首个接受原生帧2674.588ms，后者不含进程启动和工程打开；Scene10.618ms已预热，不能解释为冷启动。共享设备1→项目关闭无设备→重开设备2，默认不采集分配器；已查看菜单、重开、相机预览、DotA、Amazonia最终驻留和Profiler截图。

普通Amazonia多窗口Scene／Game为59.530／59.825FPS、平均原生8.109／8.581ms、完成间隔p95为23.0／21.3ms。DotA为59.925／59.990FPS、14.048／9.550ms、p95为24.2／24.4ms。GPU计时另开独立短程，普通样本关闭；不将两者混作同一帧率基线。稳定满帧仍未达成。

5轮各运行15秒、Stop后空闲20秒，共20份进程身份与总和核对通过。根私有内存3169.504／3272.359／3297.867／3289.719／3304.715MiB，首末+135.211、后三轮+6.848MiB；进程树首末+215.145、后三轮+43.645MiB。空闲GPU已分配734.000／730.125／727.250／727.313／728.938MiB，预留均1408MiB；最后mesh_vb为4147份／270.500MiB，material_texture为31份／67.250MiB。上一149定向样本为7940份／509.938MiB与93份／201.750MiB，轮次及时间不同，只用于分配对照；设备预留不等于系统驻留，额外CPU比对载荷合计上限128MiB／设备，未证明长期私有内存增长已解决。

启动QA曾在project.close的页面reload完成前重开，现等待welcome且editorReady=false；只重测启动。DotA两次有效缓存断言失败分别由d4bc3b3、9e4e686改变外部导入脚本指纹引起，转换结果cached=false；复用新指纹完成的缓存后重测DotA通过，未重复其他通过项。最终DotA执行前后脚本SHA一致。早期失败日志与最终driver均保留，不写成产品缓存失效故障。

入口：tmp/docs-artifacts/editor-performance-risk下run-immutable-resources-batch.ps1及其continue脚本、build-2e6cd5c/receipt.json、immutable-resources-batch-driver.json、immutable-resources-batch-summary.json与native日志；原生截图／各场景JSON在tmp/docs-artifacts/testing-batches/B001。全部原始产物留本地，文档只记录结论。相关批次验证完成，LOD、长期内存、稳定帧延迟及完整War3规则／开局／军队／HUD／命令／寻路／JASS仍待实现。


### 地图加载架构调查：MPQ字节来源与离线物化边界

用户要求排查Warcraft归档直读与现有慢加载／缓存增长差异。已核对Rust ContentImports→Python环境指纹／地图包选择→地形／模型转换→内容地址发布→磁盘mscene／glTF／纹理加载完整路径。进度代码改动触发整图包新指纹、逐文件热缓存校验、阶段重复读图／写出／复制、失败作业及旧包无界保留均有当前源码与既有收据证据；公共成员／派生／最终内容复用也确实存在。StormLib读取接口及现有Python探针证明成员可解压到内存，直接读取DotA脚本和公共MDX／BLP，BLP解码为64×64 RGBA，无资产导出。探针不代表完整地图运行或Warcraft耗时。

本机存储清单与两次指纹失效／最终有效缓存收据比较、外部来源及探针在tmp/docs-artifacts/map-loading-audit。设计、实际存储数、实施优先级和验收入口在docs/designs/frostbound-realms/map-runtime-archive-loading.md，并登记performance-risk-todo的未完成P0项。本次为只读调查与文档交付，不修改产品代码、不删除既有缓存、不新增功能批次；实际原生挂载／解码和缓存治理仍待实现。复用已完成的原生和转换记录，未重复完整构建、地图转换或全库测试。


### 第一百五十二阶段／新批次任务1/3：原生MPQ字节资源基础

变更：新增crates/mengine-mpq与固定StormLib构建源码、mengine-assets的asset_bytes／warcraft_archives和字节读取示例；Cargo依赖与Windows安装器新增CMake3.25+，新增REA归档证据探针。Rust只读边界拥有句柄、成员RAII及分配前限额，shim统一处理Windows DWORD和locale全局状态，按归档Mutex共享。进程级来源身份与规范路径作为缓存键，地图→Patch→Local→扩展→原版优先序；删除／错误阻断，不产生磁盘资产或meta。字节LRU默认64MiB／4096项；缓存淘汰不使活跃Arc失效，实际总内存还受读者与并发载荷影响。二进制delta返回明确的需基础链错误，完整会话／消费者未接入。

必要边界检查：cargo test -p mengine-mpq --lib共6项通过；cargo test -p mengine-assets --lib asset_byte -- --test-threads=1共6项通过。修复独立审核发现的locale恢复、Unix错误映射和测试线程收尾后，仅重测受影响的locale／delta／并发用例；默认原生测试6/6及最终两个线程清理定向用例通过。上游原字节312份哈希匹配，安装器实际CMake版本分支通过；未运行winget安装，也未验证全新机器或Unix编译。native-byte-probe-final四成员SHA与旧探针一致，common Footman在地图重挂载后共享Arc；仅基础字节工作负载，不等于完整地图或4ms加载。

REA探针通过3组，保留真实Game.dll／Storm.dll前后身份、Storm依赖／MPQ名称／导出表，未推断ordinal函数语义或运行时耗时。源站与更新入口在third_party/rea/README-MENGINE.md、third_party/stormlib/README-MENGINE.md。原始REA和最终原生字节记录在tmp/docs-artifacts/warcraft-archives，编译／单测日志在tmp/docs-artifacts/map-loading-audit。

待批次：结合后续原生BLP／模型消费者、地图会话切换执行同一版本Host／Tauri构建，验证真实覆盖、热／冷加载与公共复用、取消失败和资源释放、磁盘增长与错误隔离；未变化的传统地图转换不重复。当前1/3，原游戏选择入口仍走离线流程；P0挂载／解码整项及完整War3目标保持未完成。本阶段未触碰用户编辑器、state.json或既有缓存。


### 第一百五十三阶段／新批次任务2/3：原生BLP内存纹理解码

变更：`crates/mengine-assets/src/{blp.rs,blp_tests.rs,texture.rs,asset_bytes.rs,asset_bytes_tests.rs,lib.rs}`、纹理读取示例、Cargo的既有zune直接依赖和两个本地生成JPEG夹具。BLP1调色板／JPEG、BLP2调色板／BGRA／BC1／BC2／BC3在内存解码，支持选择已有mip；BLP与其他内存图像在RGBA分配／扩张前检查预算。TGA／BLP别名在每个归档来源内解析，返回实际键，覆盖删除／错误不回落。既有文件纹理API可读BLP；编辑器资源浏览／缩略图与GPU归档消费者未接入，没有解码纹理缓存。

必要定向检查：10项BLP检查、8项资源层检查通过，命令 `cargo test -p mengine-assets --lib blp`、`cargo test -p mengine-assets --lib asset_byte`；后者包括6项既有检查，原因是通用来源查找抽出共用路径。独立只读审核发现picture type 3兼容缺口，补上后仅重测调色板／拒绝边界；未重复其他通过项。示例Debug构建通过。真实MPQ选取4个成员，源SHA与Python相同；菜单调色板RGBA精确相等，3张JPEG每通道最大差值1；公共原始字节Arc跨地图重挂载共享，地图成员保持来源隔离。JPEG常量夹具的原始3／4通道参考精确通过，未将JPEG差异写成像素一致或整图性能收益。

证据：`tmp/docs-artifacts/warcraft-archives/blp-*.log`、`texture-alias-tests.log`、`texture-reference/comparison-final.json`；初始无效成员选择的失败原件保留，补测实际菜单成员成功。探针不导出产品PNG或meta，只在tmp保存独立验证参考。未重复完整地图转换、Editor构建或全库测试，用户编辑器PID64664未动。

待批次：152–154达到3项后，按累计消费者接入范围统一构建Host／Tauri并验证归档覆盖、热／冷加载、同图／跨图资源复用、失败取消、生命周期及磁盘写出边界。当前2/3；MDX／MDL、地图数据和GPU消费、原选图入口替换、delta链及完整War3仍待完成，P0整项保持未完成。下一任务不将局部纹理解码探针当作完整地图运行验收。


### 第一百五十四阶段／新批次任务3/3：经典MDX与Host模型消费

变更：`mengine-assets/src/mdx`与CPU模型示例、`mengine-editor-host/src/warcraft_model.rs`与GPU示例、模块导出、两份固定参考的来源／哈希／MIT许可证及对应gitattributes。原始version800的几何／骨骼／轨道／材质／纹理／UV／附件在内存读取与采样，Host直接上传现有RHI。共享材质求值、预编译序列资格／动画目标、来源身份、解析／pose／展开预算和稳定slot键为本阶段边界。

必要检查：14项MDX格式／引用／预算／采样检查通过，真实Footman45姿态／26190顶点位置最大差2.0771026609800458e-7、法线4.1403175354837174e-7。Host与GPU示例的接口检查已通过；独立审核发现的共享层乘法放大、序列扫描、UV缺失引用、展开预算和共享命中后的非有限颜色均已处理，相关定向检查随代码保留。仅一个C#独立模型参考落在tmp，不再转换整图，不更新项目Assets。原生模型读取不依赖外部采样器。

当前3/3，提交后立即执行本批相关验证：Host绘制规划回归、同一Release的Host／Tauri兼容与实际GPU模型读取／动画／旧对象释放／另一slot保留；复用152／153未变化的MPQ、BLP和字节缓存边界结果。模型句柄总RGBA限额、实际归档读取与公共字节重挂共享在消费探针中检查。完整地图会话、原选图替换和其取消／失败／磁盘增长验收尚无对应消费者，不冒充已覆盖。未触碰用户编辑器PID64664；原始记录在 `tmp/docs-artifacts/warcraft-archives/`。批次关闭前不开始下一功能任务。


### 第一百五十二至一百五十四阶段：资源／模型批次验证完成

功能范围9222144、a79c40e、ae5b3e3及154同面材质叠层补修。本批验证完成，下一功能批次0/3。14项MDX定向检查、3项Host绘制规划检查通过，后者覆盖共享材质展开限额、上传／对象字节与溢出、缺失纹理键及UV扩张非有限值。152的6项原生与153的10项BLP／8项字节结果未涉及代码变更，直接复用；没有重跑整库或完整地图转换。CPU参考45姿态／26190顶点的位置／法线最大差分别2.0771026609800458e-7／4.1403175354837174e-7。

最终Release GPU示例从4个公共MPQ＋DotA挂载读取Footman，解析57节点／5geoset／13序列，当前3个可见绘制对象与3张纹理共327936字节RGBA。640×480画面可见7733像素，0→250ms动画改变10915像素；有叠层相对仅底层改变5110像素。同面后续材质层通过RHI的LessEqual深度比较。释放slot17后仍提交其旧objects得到空帧，slot18保持首帧，释放slot18后旧objects也为空；源公共字节Arc重挂相同。已查看最终pose0／pose250 PNG。初始GPU有可见与动画变化，但截图暴露盾牌纹理叠层未呈现，补修后只重建受影响原生模块并补测GPU，原始画面和日志保留。

最终Tauri custom-protocol Release构建78秒通过，SHA256 `e7132970fa81dedd96000a3e62184d37ddac62e6f5b83bf617cdb4983515028b`；GPU示例SHA256 `c3a124c70a1bef451dd93309bd5986b9db92c336e343c4371cde650db0e410c8`。61个前端产物摘要未变并复用。现有world_from_snapshot dead_code警告保留，未扩大修改；Tauri构建不等于实际编辑器选图入口验收。用户PID64664仍是2026-10-24 10:39:13启动的Debug编辑器，没有停止／重启或替换该进程。

证据：`tmp/docs-artifacts/warcraft-archives/batch-152-154/final-receipt.json`、`native-render-final/{receipt.json,pose0.png,pose250.png}`、`tauri-release-final-build.log`；同级上层`mdx-consumer-tests.log`、`mdx-gpu-overlay-{build,probe}.log`、`mdx-reference-comparison.log`及MDX定向记录。当前只证明资源与模型消费者，尚无完整地图会话、原选图入口替换、MDL／全部原生效果／特殊继承、delta基础链、原图载入画面和整图磁盘增长／性能验收，仍在P0队列；公共缓存既有文件未清理。

### 第一百五十五阶段／新批次任务1/3：原生核心地图数据会话

变更：`crates/mengine-assets/src/warcraft_map/{mod,reader,info,strings,tests}.rs`、模块导出、`asset_bytes{,_tests}.rs`、`warcraft_archives.rs`及`examples/warcraft_archive_map.rs`。原生作用域直接从地图读取W3I／W3E／WPM／WTS，原始corner和cell共享成员Arc；地图专属核心数据不回落公共来源。数据、解码元数据、记录与字符串设置预算，MPQ输出分配前使用剩余原始预算。Drop清除本地图缓存来源，公共字节和活跃Arc保持有效。进度只覆盖核心数据；同步接口及协作取消尚未接入UI或游戏世界。

必要定向检查：13项地图格式／边界／预算／取消／生命周期和10项资源字节检查通过，Debug示例编译通过。首次测试编译的数值类型和测试私有字段访问已修正，功能测试13/13通过；新增WTS迭代接口后只补测相关2项并扩展真实对照。DotA25／Amazonia25／BootyBay18的12成员SHA、44771地形corner、704512寻路cell、完整W3I元数据与30项WTS内容摘要对照通过；公共Footman跨会话共享同一Arc，三次释放均仅留公共缓存1项／105022字节，地图活跃读者仍有效。单次Debug核心读取不当作整图性能收益。独立审核未发现格式／预算／Drop缺陷；归档锁等待及StormLib调用不可即时取消，已记录接口限制。未构建完整Editor、未运行全图转换、未触碰用户编辑器PID64664。

命令：`cargo test -p mengine-assets --lib native_warcraft_map -- --test-threads=1`、`cargo test -p mengine-assets --lib asset_byte -- --test-threads=1`；真实消费为 `cargo run -p mengine-assets --example warcraft_archive_map -- <game-directory> <DotA-path> <Amazonia-path> <BootyBay-path>`。本地产物：`tmp/docs-artifacts/warcraft-archives/map-{session,byte-limit}*`、`map-strings-iter-tests.log`及`compare-map-session.py`；原始JSON和诊断不提交。

待批次：累计3项后统一Host／Tauri消费者编译、真实地形及地图会话与视口接入、切图／失败／取消过期发布、公共CPU／GPU复用和磁盘增长验证。当前1/3。W3E源顶点不是完整坡道／悬崖表面；完整地图启动、原选图替换、单位／规则／脚本初始化、delta链和稳定帧延迟仍待实现。游戏选图仍走旧转换，缓存问题未整体关闭；不清理既有用户缓存。

### 第一百五十六阶段／新批次任务2/3：原生地表与悬崖内存编译

变更：`crates/mengine-assets/src/warcraft_terrain/{mod,slk,layout,surface,tests}.rs`及导出、`asset_bytes{,_tests}.rs`限额纹理别名接口、`mdx/{mod,tests}.rs`静态资格查询、CPU地形示例和固定参考说明。W3E＋源SLK／MDX／BLP生成真实地表／悬崖分块及合成图集，保留坡道共享高度、双格占用、变体、纹理混合和原始relief。按来源共享解码Arc、按请求增量读取变体；布局、网格、纹理、模板与派生字符串设预算。不兼容材质／UV、动态／billboard或非源锚定模板明确拒绝。

必要检查：10项地形、1项静态资格、3项纹理别名通过。命令为`cargo test -p mengine-assets --lib native_warcraft_terrain -- --test-threads=1`、`cargo test -p mengine-assets --lib native_mdx_static_consumer -- --test-threads=1`、`cargo test -p mengine-assets --lib asset_byte_texture -- --test-threads=1`。独立审核指出的派生字符串分配、覆盖材质和动态／billboard资格已修复并定向复核。实际三图编译和参考对照用于确认源几何，没有全图转换、完整Editor构建或原生UI测试。

三图311来源SHA、38344地块、5587悬崖、323抬高角点、264坡道入口、318块、272405顶点和462216索引对照通过；索引相等，最大位置差7.569789886474609e-6、法线1.1920928955078125e-7、UV2.9038160320737916e-8。地表每通道差最多2、悬崖1；Debug CPU编译不是整图性能基准。最终资格补修后仅补三图编译并核对数量，复用几何／像素对照。证据：`tmp/docs-artifacts/warcraft-archives/native-terrain/`、`terrain-comparison.{json,log}`、`terrain-{tests-final,byte-alias-tests,static-model-test,example-final-build}.log`、`terrain-final-*.json`及`compare-native-terrain.py`；原始产物不提交。

待批次：155–156为2/3，下一相关任务后统一Host／Tauri构建、实际GPU地形／水面、mip接缝与近景、多视图共享／释放、取消／失败和磁盘写出边界。水面／水深、Host、世界和选图入口尚未接入；CPU一致性不代表War3画面／FPS。用户PID64664保持原进程，现有缓存未清理。

### 第一百五十七阶段／新批次任务3/3：水面与Host原生地形消费

变更：`mengine-assets/src/warcraft_terrain/{water,mod,surface,tests}.rs`及CPU示例／导出、`mengine-editor-host/src/warcraft_terrain.rs`及GPU示例／导出、RHI Renderer稳定资源身份。水位／水深、源动画纹理和浅深色值生成原生水面块，水深使用线性纹理；Host预检后直接上传地表／悬崖／水面。句柄跨视图共享，独立绑定键、所有者校验、失败回滚及显式release保证释放范围；水动画仅更新材质。源albedo明确白色。

必要检查：2项水面源字段／高度／深度／帧／预算／取消检查通过，`cargo check -p mengine-editor-host --example render_warcraft_terrain`通过。源材质显式采用白色，独立只读审核完成；GPU结果见下述批次结论。日志`tmp/docs-artifacts/warcraft-archives/water-{tests,host-check,gpu-example-check}.log`。未完整构建Editor、未转换地图、未触碰用户进程或清理缓存。

155–157相关批次已验证，下一功能批次0/3。CPU命令`cargo test -p mengine-assets --lib native_warcraft -- --test-threads=1`通过25项；`cargo test -p mengine-editor-host --release --lib native_warcraft_terrain_plan -- --test-threads=1`通过2项。Host Release GPU示例构建通过，Tauri custom-protocol Release构建99秒通过，61份前端产物摘要相同。既有归档／解码器／模型参考及未变化检查复用；没有离线转换、全库或无关原生UI场景重跑。

### 第一百五十五至一百五十七阶段：地图数据／地形／水面批次完成

功能范围183ef05、d85489d、4a5e1cb。三图CPU对照通过449条来源记录、11461水格／135帧／45844水面顶点／68766索引；水位／网格与float32参考一致，179084深度字节精确一致，纹理每通道最大差1。地表／悬崖算法未被水面追加改变，复用156对照。27项本批CPU检查通过；未变化的MDX静态资格及纹理别名结果复用。

最终GPU：Amazonia／DotA／BootyBay为93／143／177块，近景实际提交3／8／10块，透明水面贡献124325／309／119341变化像素，推进一帧改变112019／265／107419像素。第二视图的93／143／177份顶点缓冲全部复用，设备材质纹理分配保持5→5。数据会话在GPU绑定前关闭，地图缓存分别减少214082／383608／426678字节，已编译数据继续有效。错误Renderer释放拒绝，正确卸载后旧对象为空帧，另一视图像素不变；最终两Renderer的地形纹理键都为0。原生shader无拒绝诊断，已查看最终BootyBay全景／DotA近景。初版探针也通过；最终补充数据会话关闭检查并调整验证相机后只重建探针、重验三图，产品源码及Tauri程序未变。

证据入口`tmp/docs-artifacts/warcraft-archives/batch-155-157-receipt.json`、`terrain-gpu-final/*/receipt.json`、`native-water/`、`water-comparison.{json,log}`及`compare-native-water.py`；CPU日志`map-terrain-water-batch-tests.log`、`terrain-host-plan-tests.log`，原生构建日志`terrain-gpu-final-build.log`与`terrain-batch-tauri-release.log`，前端`terrain-batch-frontend.json`。原始截图／JSON均不提交。产品源没有资产／meta／离线作业写出，用户编辑器PID64664未停止或重启，既有缓存未清理。未进行完整游戏世界／原选图接入、全部mip边界像素参考、编辑器FPS／长期内存或原版War3画面验收，这些仍在后续队列，不能由本批CPU/GPU结果替代。

### 第一百五十八阶段／新批次任务1/3：原生放置与对象覆盖读取

变更：`mengine-assets/src/warcraft_map/{placements,objects,world,world_tests}.rs`、模块导出、相邻测试夹具可见性及`examples/warcraft_archive_world.rs`。直接从地图MPQ读取装饰／单位放置和七类对象覆盖，保留源字段／类型／顺序及原始Arc；map-only查找、core＋world原始预算、共享decoded预算和协作取消限制不可信输入，释放session不破坏已返回WorldData。没有产品文件写出，不执行脚本或实例化世界。

必要检查：`cargo test -p mengine-assets --lib native_warcraft_world -- --test-threads=1`通过9项，涵盖全部经典版本／随机模式／对象值类型、嵌套记录、截断／尾随／非有限／编码／预算、map-only、归档释放及读取后取消；独立只读审核无新缺陷。Debug源数据示例编译并读取DotA／Amazonia／BootyBay通过，8成员1477584字节逐字节重建一致，9661装饰／159单位／1407对象／39535修改全字段对照通过。公共Arc复用、三次释放仅留公共缓存105022字节、世界数据仍有效。日志与比较脚本在`tmp/docs-artifacts/warcraft-archives/world-*`及`compare-native-world.py`。未重跑既有地图／地形／水面全套、全图转换、全库或完整Editor构建；PID64664未触碰。

待批次：当前1/3，累计三任务后统一相关Host／Tauri消费者编译和世界／视口集成验证；未受影响的155–157结果复用。后续覆盖地图SLK／对象定义、模型共享／来源覆盖、随机配置求值、脚本创建、世界释放及选图worker。DotA没有单位放置成员，919处CreateUnit脚本调用不属于本读取器消费范围。经典DOO不含1.32 skin，不能扩大为Reforged兼容或完整War3加载／性能验收；旧选图仍离线转换，既有缓存不清理。

### 第一百五十九阶段／新批次任务2/3：源定义表共享与对象继承

变更：`mengine-assets/src/warcraft_definitions/{mod,tables,overrides,tests}.rs`、共享`warcraft_slk.rs`及地形适配、WTS Arc生命周期、测试夹具和`examples/warcraft_archive_definitions.rs`。11源表按地图优先读取，公共解析结果按实际来源共享并有界保留，地图源不强驻留；自定义只复制字段引用，原表先于自定义，兄弟隔离，未支持字段有明确保留状态。产品无文件写出，现有选图入口未替换。

必要定向检查：`cargo test -p mengine-assets --lib native_warcraft_definitions -- --test-threads=1`通过7项；共享读取相关`native_warcraft_terrain_sylk`1项、`native_warcraft_map_strings`2项、`native_warcraft_map_session_shares`1项通过。独立只读审核完成。三图33来源、22753行／759844源字段和741788有效字段对照通过；DotA6张地图表、111覆盖生效／39424能力修改保留，公共解析缓存11项／16次命中，地图表随定义句柄释放。证据在`tmp/docs-artifacts/warcraft-archives/definition-*`及`compare-native-definitions.py`；首次编译发现并修正借用声明／测试类型问题，后续11项通过，无重复完整构建。

当前158–159为2/3。下个功能后合并Host／Tauri消费者编译、真实原生世界消费、共享／地图覆盖／释放及取消／失败验证；SYLK重用影响的地形结果在该批核对，不提前重跑全库、全图转换或完整Editor。TXT基表、能力／buff／upgrade求值、JASS与原选图入口仍待完成；不以数据对照宣称完整War3加载、稳定FPS或缓存问题结案。用户PID64664和既有缓存保持。

### 第一百六十阶段／新批次任务3/3：原生放置层级与可见模型消费

变更：`mengine-assets/src/warcraft_world/`、`warcraft_resources.rs`、model alias、MDX rarity／预算及末帧钳制、Host `warcraft_world.rs`及共享模型接口、源图与GPU示例。源放置形成合理父子层级，共享解析模型／纹理；可见集按pose分组并保留绘制父节点，独立视图生命周期和累计预算。起点／未求值随机节点与不支持效果明确保留，完整选图、JASS、自动可见集／LOD和原版创建／结束调度未完成。

必要检查：`cargo test -p mengine-assets --lib native_warcraft_placed -- --test-threads=1`6项、`asset_byte_model`2项通过，Host与GPU示例接口编译通过。独立审核修复WTS纹理／目录含点路径、长key与结构计费、首次缓存预算依赖、held循环末帧、普通模型相机以及视图更新预算口径。三图9661装饰／155可视单位的源变换、颜色、状态、初始序列和最终预览RNG一致；4起点保留。首次夹具的变体列／手填RNG断言修正后定向通过。

158–160批次已完成相关验证，下一功能批次0/3。47项native_warcraft、15项native_mdx、5项Release Host规划检查通过；2项未变化model alias快速检查复用。Release Host／GPU及源图示例、Tauri custom-protocol构建通过，61前端产物摘要未变。没有全库测试、旧全图转换或重复原生编辑器流程。

最终三图源图与325条模型SHA来源对照通过：9661装饰、155可视单位、4起点及初始选择／两路RNG保持参考值；公共模型缓存240项／84命中／规划12005204字节。完整字段对照和动态模型诊断保存在本地，不宣称所有模型行为已经消费。

GPU可见集选取Amazonia两个原始sheep节点，2实例／1pose／2绘制对象，4506可见像素，500ms动画改变4522像素；父节点、先关闭session释放347976字节地图缓存、错误Renderer拒绝、第一视图释放后另一视图继续更新及最终旧对象空帧／纹理键归零全部通过。已查看最终截图。仅覆盖所选可见实例，没有完整地图／粒子／JASS／FPS验收。

共享SYLK相关Amazonia地形／水面GPU回归通过：93块／近景3提交，第二视图93顶点缓冲复用，设备材质纹理分配5→5，动画改变112019像素；既有155–157其他地图几何／像素结果复用。Tauri构建99.78秒通过，仅既有world_from_snapshot未使用警告。用户PID64664保持原进程，现有缓存未清理。原选图仍离线转换，完整游戏世界、自动可见集／LOD、特殊节点／全部材质和效果、结束调度／创建顺序与JASS留在P0队列；本批按数据和消费者范围关闭，不作完整War3就绪结论。

命令／原始日志由`tmp/docs-artifacts/warcraft-archives/run-batch-158-160.py`和`batch-158-160-progress.json`记录，收据为`batch-158-160-receipt.json`。原始GPU在`placed-gpu/`与`batch-158-160-terrain-gpu/`，源对照`placed-world-real-final.json`、`placed-world-comparison.json`及`compare-native-placed.py`；所有截图／JSON均不提交。产品构建包含d1d8504，后续批次结论文档不改变运行代码。

## 第一百六十一项：原生节点旋转非继承（新批次1/3）

变更`mengine-assets/src/mdx/{mod,pose,tests}.rs`及模型参考来源说明。以父链累计四元数处理非billboard节点的DontInheritRotation，保持继承的pivot位置与缩放，并给后代传递修正后的旋转。billboard父节点的旋转来自相机基向量；含该标志时才分配旋转数组，规划计费每节点16字节。平移／缩放非继承、camera anchoring和同节点billboard＋旋转非继承继续显式拒绝。

必要快速检查：`cargo test -p mengine-assets --lib native_mdx_rotation_noninherit -- --test-threads=1` **6通过／0失败**，覆盖非均匀缩放与pivot、反序父链／后代、多时刻独立采样／根节点、billboard父节点／零缩放、预算边界和未实现组合。为解除已知真实地图阻塞，运行单模型`warcraft_archive_model`消费Amazonia公共归档BanditMage，通过117节点、5geoset、12sequence、792预览顶点和6张原始BLP内存解码；不写工程资产或meta。源SHA为0a2b7f1d6a7e8a2981c45e1c5eaf00ccc4099cc2bc1edb9f61cad9c09da7eea3。PRE2效果诊断继续保留；未进行完整模型效果／GPU或原版动画逐帧验收。

后续合并验证：累计3项后运行相关MDX回归、Host规划／消费者构建与代表原生模型GPU路径；用修复后的BanditMage核对附件朝向及双视图生命周期，复用本批未变地图／地形／水面结果。原选图仍在旧离线入口，本项不能作为选图切换或缓存清理完成。完整入口就绪并验证通过后，清理已失去用途的旧地图解包／转换缓存，核对引用／Git状态／绝对路径并记录回收空间。原始日志`tmp/docs-artifacts/warcraft-archives/rotation-{tests,real}.log`、`task161-runs.json`与`inheritance-reference/`。

## 第一百六十二项：原生模型材质混合与深度（新批次2/3）

变更RHI的RenderMaterial／管线键与混合状态、Host的原生模型材质消费，以及Runtime完整结构初始化。显式源／目标因子同时作用RGBA；普通材质的既有覆盖alpha策略保持。深度测试与深度写入独立控制，关闭测试同时禁止写入。不透明材质可不写深度，错误shader管线保留这些状态。Host接收filter0–6、no-depth-test／no-depth-set和调制低alpha剔除，sphere环境映射仍拒绝。格式依据是已固定并登记SHA的第三方layer／filtermode／SD fragment，不代替原Game.dll逐像素验收。

必要检查：`cargo test -p mengine-rhi --lib native_warcraft_material_state_cpu -- --test-threads=1` **3通过／0失败**；`cargo test -p mengine-editor-host --lib native_warcraft_material_state -- --test-threads=1` **2通过／0失败**。`cargo check -p mengine-runtime --bins -p mengine-editor-host --examples`通过；最后仅新增字段说明与展开新factor match分支，不改变语义。没有执行GPU／Tauri完整构建或全库检查。

161–162累计2/3，**合并验证待执行**：新增`native_warcraft_material_state_gpu`两项比较真实RGBA像素的五组独立混合公式、遮挡／关闭深度测试／不写深度；包含已有普通材质coverage-alpha、惰性管线与相关缓存键回归，原生BanditMage附件方向／双视图GPU，相关Host／Tauri消费者编译。下一功能达到3项后先关闭该批。复用不变地图／地形／水面证据，不重复旧离线地图转换。实现不写地图缓存，实际选图和完整世界尚未切换，旧缓存保留至直接加载完整验收通过后按清单清理。

原始日志和运行结果：`tmp/docs-artifacts/warcraft-archives/material-state-{rhi-cpu,host-cpu,consumer-check}.log`、`task162-runs.json`、`task162-receipt.json`；固定源码与摘要在`material-reference/`。所有验证JSON／原始源码缓存留在tmp，提交只含源码、固定来源摘要和精简说明。

## 第一百六十三项：原生MDX固定层序与Host可见性（新批次3/3，合并验证延期）

变更`mengine-assets/src/mdx/{mod,reader,tests}.rs`与Host的`warcraft_model.rs`、`warcraft_world.rs`。解析时编译一次绘制层序并计入解码预算：opaque/alpha-test保持源顺序，透明层按有符号priority、filter与源索引排列；采样和视图共享该顺序，避免每帧重新排序。Host提交前核对pose布局，上传、实例规划与世界可见集统一使用0.01可见阈值，原生材质共用LessEqual深度比较。

源码已核对交接收据中的全部5个SHA-256，内容与既有通过记录一致。复用`cargo test -p mengine-assets --lib native_mdx_draw_order -- --test-threads=1`的2通过／0失败及`cargo test -p mengine-editor-host --lib native_warcraft_layer_order -- --test-threads=1`的1通过／0失败。范围包含opaque源序、正负priority与边界值、透明filter和源序tie、跨采样静态地址、解码预算以及Host可见阈值／实际提交计费。此次仅完成遗留源码审查与提交，没有重新运行功能测试或全库构建。

161–163共3项的合并GPU／Host／Tauri、BanditMage附件与双视图验证按独立客户端主线决策延期，未关闭、未标记通过。新项目使用`watcher/war3/docs/testing-batches.md`的独立队列，不与本批计数混合。原始证据为`tmp/docs-artifacts/warcraft-archives/layer-order-{source,host}-tests.log`；源码补丁与摘要仍保留在`tmp/docs-artifacts/war3-handoff/`。此次不清理地图缓存、不变更用户编辑器进程与本地临时脚本。

## 第一百六十四项：修复运行时 Camera Preview 持续闪烁（编辑器视口批次 1/3）

变更：`packages/editor/src/panels/Viewport.tsx`、`packages/editor/tests/nativeSceneCompletionScheduling.test.mjs`、`packages/editor/tests/nativeViewportRequests.test.mjs`、`packages/editor/tests/viewportSceneCompletion.test.mjs`。

原因与修复：此前 `cameraPreviewKey` 将随运行每帧变化的 `selectedCamera`（`eye`/`target`/`up` 等）整体序列化，导致 Play 模式下跟随相机移动时每帧清空 `nativeCameraPreviewFrameRef.current`（退回深色 `Preparing camera…` 占位）、触发 `syncRequestOwner` 递增 `generation` 中断在途请求，并在完成回调处丢弃已渲染帧。现拆分为稳定的 `cameraPreviewPresentationKey`（仅含 `selectedCamera.entity`、`gameResolution`、`gameDisplay`）与精确 `cameraPreviewKey`：相机移动期间保留上一完成帧与预览画布复用，不中断 120ms 节流刷新；切换相机实体、取消选中、改变分辨率／目标显示器、切换会话或面板隐藏时仍立即失效并释放过期帧；非播放态下相机参数变化按 60Hz 响应刷新。

本次快速检查：
- `node --test packages/editor/tests/nativeViewportRequests.test.mjs packages/editor/tests/nativeSceneCompletionScheduling.test.mjs packages/editor/tests/viewportSceneCompletion.test.mjs packages/editor/tests/nativeSceneFrame.test.mjs packages/editor/tests/nativeViewportRepaint.test.mjs`：**51 通过 / 0 失败**（含新增的运行时相机连续移动防闪烁回归用例及更新后的完成归属校验）。
- `packages/editor/node_modules/.bin/tsc.cmd -p packages/editor/tsconfig.json --noEmit`：**0 错误通过**。

待批次验证（1/3，未执行真实 Tauri 运行验收）：
- 场景：在真实编辑器（含运行中的 `pelican-island-ride` 等跟随相机场景）进入 Play 并选中 `Main Camera`，观察 Scene 视口右下角 `Camera Preview` 连续运行不闪黑／不退回 `Preparing camera…`；验证 Pause 下调整 FOV／Transform、切换其他相机实体、取消选中、切换 `gameResolution`／`gameDisplay` 与 Stop 后恢复正常。
- 风险：未重跑编辑器前端打包与原生 Tauri 集成测试；若当前已在运行旧版 dev/release 编辑器，需刷新前端或重新构建后生效。

## 深海花园即时验收（`task_ec5169d7`，归入 v2 批次 5）

变更包括 `assets/abyssal-garden/` 的原生场景、原创模型、材质、纹理及配对侧车，`scripts/build-abyssal-garden.py` 的生成与包内只读检查，以及 `crates/me-editor/src/inspector_components.rs` 的原生场景 **Open Scene** 按钮。固定机位复现命令见 `assets/abyssal-garden/README.md`。本任务按制作人要求即时完成场景验收。

- `cargo build --locked --release -p me-editor` 和 `python scripts/build-abyssal-garden.py --check` 通过。51 个资产的引用、侧车、GUID 配对正确；452 个网格实例共 829,208 个三角面，22 个唯一网格占 4,587,120 顶点字节、2,025,216 索引字节。全部 PNG 可解码。场景/材质引用失效、缺失/孤立侧车、无效/重复 GUID 六项故障注入均返回 1，检查未改写资产或侧车。
- Windows 上使用 Radeon RX 6800 XT / Vulkan，在 Project 面板选择 `Main.mscene`，点击 Inspector 的 **Open Scene**，从出生视角前进穿过岩拱后转向紫洞。编辑器加载 452 个网格实例、12 盏点光，日志无场景资源或材质告警。启动时有系统字体 `mstmc.ttf` 格式告警。
- 同一份 `Main.mscene` 的出生、海带林、岩拱和紫洞四张 1920×1080 视口图已目视检查。顺序对应的平均亮度为 0.284、0.204、0.273、0.249，过曝与暗像素占比均为 0.000（日志精度），每张 452 个绘制包。出生和岩拱图可见拱后紫光，海带图可见上方蝠鲼剪影，紫洞图保留青色光束与紫色入口层次。
- 构图调整将蝠鲼移至 `(-12.5, 17.8, -15.7)`，让轮廓从岩拱西肩上方露出。水面顶棚在可漫游海床外继续延伸，遮住出生取景里的水面网格边缘。

证据位于 `tmp/docs-artifacts/abyssal-garden/`，包括 `00-spawn.png` 至 `03-purple-cave.png` 及同名日志、`editor-open-scene-button.png`、`editor-spawn.png`、`editor-roam-{arch,cave}.png`、`editor-live-stdout.log`、`build.log` 和 `check-validation.log`。后续同类任务合批覆盖低档或软件适配器的透明层和纹理降采样。当前仅验证 Windows 硬件路径。

## Frame Debugger 3D 编码接入（`subtask_f4d37a44`，归入 `task_4ace28ed`）

范围为 `crates/me-gpu/src/graph.rs` 和 `crates/me-render/src/{passes.rs,passes/,pbr_pipeline.rs,pbr_pipeline/,pbr_resources.rs,overlay.rs}`。此项是同一 Frame Debugger 功能的编码子任务，批次计数随集成任务登记。

必要检查已通过。执行 `cargo test --locked -p me-gpu --lib render_graph_culls_dead_passes_and_aliases_transient_rts` 和 `cargo test --locked -p me-render --lib frame_debug_3d_truncates_live_gpu_passes_and_preserves_final_color -- --nocapture`。局部 GPU 夹具采到 7 个存活节点、9 个 Bloom 子 Pass 和 23 条事件。主／局部深度、Forward 首网格、Bloom 中间级和 Overlay 截断通过，Resolve 末步与同夹具的实时输出最大通道差为 0。

待集成后按 [Frame Debugger 技术规格 §6](designs/frame-debugger.md#6-两组后台夹具可复现验收canvassprite-与旧-3d) 运行 Editor 与 Player 的固定夹具，核对全帧提交序、硬件时间戳／显式禁用、附件预览、退出恢复和 FD-06 至 FD-08。集成风险为共享游标须跨 URP、2D 和 Overlay 保持连续，且预览须在 `end_pass` 使用当前附件。接口交接位于 `tmp/docs-artifacts/testing-batches/frame-debugger/subtask_f4d37a44/handoff.md`。

### Frame Debugger 实际 Pass GPU 时间戳（`subtask_fd69d938`）

- 变更覆盖 `crates/me-gpu/src/{timestamp,device,lib}.rs` 和 `crates/me-render/src/frame_debugger/timing.rs`，随 Frame Debugger 集成任务计数。
- FD_CORE 挂载 `mod timing` 并重导出 `GpuTimingMode` 与 `TimestampUnavailable`。捕获开始时用采集设备和该设备的可选采集器调用 `PassTiming::begin`。`mode()` 由设备特性及禁用配置决定。`begin_pass` 将报告使用的全局 Pass 索引传给 `pass_writes`，`end_submit` 将实际 Pass 的累计数传给 `resolve_passes`。末次提交后读取 `pool_exhausted()`，再调用 `finish` 并用 `gpu_time_ms(pass_index)`、`total_gpu_time_ms()` 填报告。采集槽耗尽或读回出错时，计时层返回 `GpuError` 供观察者记录，已采集的事件可继续用于报告和回放。回放沿用独立游标与实际 CPU 编码计时。
- 快速检查在 AMD Radeon RX 6800 XT／Vulkan 上完成。`cargo test --locked -q -p me-gpu timestamp` 通过 2 项，退出码 `0`。临时挂载适配层后运行 `cargo test --locked -q -p me-render --lib frame_debugger::timing::tests::timestamp`，通过 2 项，退出码 `0`。跨两次提交编码 130 个实际 Pass，前 128 个耗时为有限非负数，尾 2 个为空，GPU 总耗时等于实测项之和。禁用和缺特性分支均未分配采集器，逐 Pass 与总耗时为空。缺特性分支使用实际未启用 `TIMESTAMP_QUERY` 的设备并模拟适配器能力报告。
- `cargo clippy --locked -p me-gpu --all-targets -- -D warnings` 退出码 `101`，阻塞项为既有 `viewport_blit.rs:195`、`:202` 的 `too_many_arguments`。命令附加 `-A clippy::too_many_arguments` 后退出码 `0`。
- **已实现，待集成批次验证。** FD_CORE 接入后按 [帧调试器 UE §5](designs/frame-debugger-ue.md#5-可复现后台走查步骤与实现后界面验收清单) 运行 Editor 和 Player 的硬件与 `--no-gpu-timestamps` 路径。核对 2D、3D、Overlay 跨提交的全局 Pass 索引，比较两种模式的事件顺序、截断回放和实测 CPU 编码时间字段，并核对 128 Pass 后的单次提示。

## Sprite／Canvas 2D 动画共享运行时（subtask_dec95f01）

- 变更范围覆盖 `crates/me-scene/src/animation_2d/`、场景归档与事务、`crates/me-asset/src/animation_index.rs`、Sprite 解析与世界／Canvas Quad 绘制。Editor 旧 Animator 创建状态补齐缺省 `motion_2d` 字段。归档开发版使用 `MSCENE06`，父任务按合入顺序定版，保留冻结的 `MSCENE05` 解码。
- 定向检查 `cargo test --offline --locked -p me-scene -p me-anim` 共 35 项通过，覆盖真实旧归档、保存重开、复制、删除撤销、固定步与预览隔离。`cargo build --offline --locked -p me-editor -p me-player` 通过。
- 在 RX 6800 XT/Vulkan 以父任务固定夹具执行共享运行时探针。Loop、Once、Animator、MissingTarget 和 Supplemental 的像素与命中通过。图集 Padding 2→8 后实际页内区域变化且作者文件字节一致，缺页回退源图，缺 ID 7 在首帧前预检失败。旧 Editor Canvas 后台验证通过，旧 Player 两种分辨率的点击像素均从 `#06B6D4` 切换为 `#F59E0B`。证据见 `tmp/docs-artifacts/subtask_dec95f01/`。
- 父任务合批验证正式 Editor／Player 动画入口、动画 Play／Stop 六要素、图集热换及 AN-01 至 AN-12，命令见 [动画技术规格](designs/sprite-canvas-animation.md)。风险集中在宿主首帧调度、预览世界隔离、纹理集合登记及并行归档合并。本子任务随父功能计数。

## Sprite／Canvas 2D 动画 Editor（subtask_8459f7c1）

- 变更位于 `crates/me-editor/src/`，包括 `timeline_2d_panel.rs`、`timeline_2d_actions.rs`、`inspector_anim2d.rs`、`headless_anim2d.rs` 及 Project、Dock、输入、Canvas 合成和 Play／Stop 接线。编辑预览采样当前 Clip 草稿，全局 Play 冻结进入时的已保存动画资产并从 F0 起播。
- 定向执行 `cargo build --locked --offline --release -p me-editor` 和 `me-editor --nographics --verify-animation-2d-editor <out>`。覆盖正常入口、相邻键、拖键覆盖 Undo、批量铺帧、Auto-Key、稳定槽重映射与删除撤销、Animator 资产保存、缺切片重选、动画后 Canvas 命中、六项 Stop 恢复及二次 Play。RX 6800 XT／Vulkan 实测图集区域 `[14,2,8,8]` → `[32,8,8,8]`，重烘焙前后 Game 像素和作者文件字节一致。另执行 `--nographics --verify-canvas-editor` 覆盖旧 Canvas 与 3D 场景。
- 证据统一写入 `tmp/docs-artifacts/testing-batches/sprite-canvas-animation/subtask_8459f7c1/`，含 1600×900、880×640 和 200 px Inspector 离屏截图。此项随父任务计数，父任务合批核验正式 Player 固定帧与缺切片启动退出，视觉 QA 按 AN-01 至 AN-12 进行走查。
- 合入风险集中在双方共享的 `main.rs`、`asset_db.rs`、`controls.rs`、`controls_ctx.rs`、`dock_host.rs`、`canvas_preview.rs`、`compositor.rs`、`scene_ops.rs` 和 `inspector_2d_actions.rs`。合并后复跑本入口与旧 Canvas 入口，核对 Play 固定子步和同帧 Canvas 输入。

## Canvas Image Fill Amount 动画通道（`subtask_6ec283a1`）

- 涉及 `crates/me-anim/src/anim2d/{track,tests}.rs`、`crates/me-scene/src/animation_2d/{property,tests}.rs`、`crates/me-editor/src/timeline_2d_{actions,panel}`、`inspector_2d.rs`、`inspector_image_fill.rs` 及时间轴验收。v1 Clip 增加 `ImageFillAmount` 标量轨，沿用关键帧插值与校验。Play 通道只写 `UiImage.fill.amount`，Play 快照保留作者值，释放通道或 Stop 按原浮点位值恢复。
- 编辑预览使用现有隔离 World，Inspector 通过 `timeline_2d_actions::image_fill_amount(state, app, entity)` 取同一预览姿态的填充量。通道查询使用 `driven(state, world, entity, &[TrackProperty2D::ImageFillAmount])`。退出预览后，横幅及预览覆盖清除，滑条回到作者值。
- 快检通过。`cargo test --locked -q -p me-anim image_fill` 通过 2 项，`cargo test --locked -q -p me-anim anim2d::tests` 通过 19 项。`cargo test --locked -q -p me-scene animation_2d::tests` 通过 7 项，含 F0／F30、作者快照及 Stop 精确恢复。`cargo test --locked -q -p me-editor image_fill` 通过 8 项，含建轨、选值、无效值拒绝、Inspector 横幅和滑块退出恢复。上述命令和 `cargo check --locked -p me-editor --message-format=short`、`python scripts/check-arch.py` 均退出 0。
- 待批次验证。本条随 Canvas 图像填充母任务计数。合入夹具后运行 `me-editor --nographics --verify-canvas-image-fill` 和既有 `me-editor --nographics --verify-animation-2d-editor <out>`，核对 CIFU-11 的滑条、Scene／Game 与 Editor Play／Stop 回放。Player 结合母任务的固定帧抓图核对填充前锋。联调风险集中在完整宿主的预览时序、运行脚本与轨道同时写入及场景恢复。

## Sprite／Canvas 2D 动画 Player 宿主（subtask_29703dd9）

- 变更覆盖 `crates/me-player/src/{args,canvas,main,presentation,animation_capture}.rs` 和 `crates/me-render/src/sprite_assets.rs`。Player 在启动时统一预检静态及未来帧引用，独立窗口使用真实帧间隔与引擎子步上限，后台 `--frames N` 以固定步推进并记录实际采样。保留默认一步和现有逐事件追加步数。
- 本次宿主专项验证在 RX 6800 XT／Vulkan 上通过。执行 `cargo build --locked --offline --release -p me-cli -p me-player`，再使用 `tmp/docs-artifacts/testing-batches/sprite-canvas-animation/player-subtask_29703dd9/verify-player.py` 在隔离副本上运行抓图。父任务 `lead/check-captures.py --include-repack` 比较 15 张图，零失败。Padding 2→8 后实际图集代际及内容矩形变化，Clip 和场景 SHA-256 保持，重抓三帧逐像素一致。缺页及过期代际回退源图，未来切片缺失时 F0 退出 1 且无 PNG，覆盖仅被 Animator 可达后续状态引用的切片。旧 Canvas MVP 两种分辨率、事件脚本、Hub 启动回执、动画后位置点击和透明 UiImage 命中通过。证据在该目录的 `run-e980e48f/`。
- 待父任务在最终集成候选复验 Editor／Player 对齐、Editor 热更新及 Play／Stop 恢复，并联合 Canvas 控件和 2D 物理验证共同宿主的输入与固定步。集成时保留控件的 Canvas 事件处理和物理插件，沿用本任务的单一 `--frames` 入口。此子任务随父功能计数。

## Sprite／Canvas 2D 动画双端集成（`task_a1b6a4e8`）

- 实现候选 `5e69046`，本地分支 `codex/task-a1b6a4e8-integration`。从包含批次 6（`66e0b87`）、Physics 2D 和进阶 Canvas 整改的 `6741828` 集成。五个子项计为一个功能任务。变更范围覆盖 `crates/me-{anim,asset,scene,editor,player,render,ui-bridge}/`、`Cargo.lock` 和 `assets/sprite-canvas-animation/` 中 15 对资产及侧车。
- 发布写入版本为 RON v7 和二进制 `MSCENE07`。冻结 `MSCENE06` 物理与 Canvas 归档布局，并通过真实旧归档夹具核对。集成修正了子图浮层和预览横幅的布局更新，以及 200 px Inspector 中的 `Play On Awake` 标签。后台无输入抓图精确推进 N 步，点击回放在指定帧后按事件推进。

| 验证 | 命令与实际结果 |
| --- | --- |
| 构建与定向单测 | `cargo build --locked --offline --release -p me-cli -p me-editor -p me-player` 退出 0。`cargo test --locked --offline -p me-anim -p me-scene -p me-player` 共 41 通过、0 失败，分别为 15／25／1，覆盖冻结 v2–v6 场景、固定步、旧 Timeline／Animator 和首帧前物理查询。最终 UI 调整只改 Editor，复用上述单测结果。 |
| Editor 和双端对齐 | `me-editor --nographics --verify-animation-2d-editor <out>` 退出 0。保存重开、14／15 相邻键、逐轨故障恢复、动画后命中、Play／Stop 六项恢复和旧动画回归通过。Loop、Once、Animator 和 MissingTarget 共 12 对 320×180 抓图，逐像素 RGBA 最大通道差为 0。检查 1600×900 与 880×640 离屏界面，200 px Inspector 的槽位分行，自动播放标签可完整显示。 |
| Player 固定帧与图集 | `me-cli cook <project> [--clean]` 和 `me-player --frames N --headless-capture <png>` 按 [动画规格 §5](designs/sprite-canvas-animation.md#5-无窗口验收) 执行。15 张固定及重烘焙抓图通过，4 个补充固定点核对 Sprite、UiImage 和文本属性。F15 的 `#7` 实际命中 atlas 页 0，Padding 2→8 后区域由 `[14,2,8,8]` 变为 `[32,8,8,8]`，作者文件 SHA-256 相同。缺页与旧代际回退像素一致，缺切片的 F0 探针退出 1 且无 PNG。最终构建的 CLI 与 Player SHA-256 匹配已验证产物。 |
| 共用入口回归 | `me-editor --nographics --verify-canvas-editor <out>` 与 `--verify-physics-2d <out>` 均退出 0。Player 两种分辨率的旧 Canvas 点击、脚本事件、透明 UiImage 命中及 Hub 后台回执通过。架构门禁和 Git 空白检查通过，另逐对核对 15 个夹具侧车、Importer 和 GUID。 |

Windows RX 6800 XT／Vulkan，动画抓图目标为 sRGB、DPI 1。证据位于 `tmp/docs-artifacts/testing-batches/sprite-canvas-animation/task_a1b6a4e8/`，含 `fixed-03/` 的候选及 EXE 哈希、Editor 命令和对比结果，`fixed-01/player/` 的 Player 命令、进程退出码、图集和故障注入证据，以及 `fixed-targeted-tests.log`。本任务的定向验收已完成。原生窗口实时计时和鼠标交互走查待批次验证。集成风险集中在场景归档版本、窗口与离屏的时钟来源和叠层点击顺序。

### 动画预览、切片浮窗和 Animator 窄窗整改（`task_8534820e`）

原代码候选 `dd77d2f`、原验证记录 `bb098a9`。共享集成 `task_ba18aa94` 的固定代码为 `ee65883bbc8818661f1dd342289ad76ff5215f4c`，以 `5114309` 为基线。逐文件核对原补丁，Animator、时间轴动作、切片浮窗和相应回放的六个文件内容沿用原候选，动画夹具和侧车的树哈希为 `7cca264fc40c8e75ba3ffeca056a7da988b4b220`。原记录中的双端固定帧结果继续归其对应候选。本补充随原任务登记。

- `crates/me-editor/src/workspace.rs` 沿用共享叠层布局和辅助线收尾，动画横幅避让 Scene 工具条、Canvas 和自动布局标注。`keyboard.rs`、`controls.rs` 和 `tile_brush.rs` 共用切片浮窗锚点状态。`crates/me-gpu/src/ordered_quad.rs` 将世界缺图占位初始化为不透明，兼容共享着色器的透明度乘算。
- `cargo build --locked --offline --release -p me-editor --message-format=short` 及 `me-editor --nographics --verify-animation-2d-editor <out>`、`--verify-canvas-auto-layout <out>`、`--verify-canvas-editor <out>` 均退出 0。RX 6800 XT／Vulkan 下，1600×900 和 880×640 都通过 Scene 工具点击、辅助标注和动画横幅互不遮挡、退出预览、切片 #11 拾取与关闭及 Animator Save 保存重开。窄窗 Inspector 实测 200 px，切片浮窗高 165 px，Save 为 64×21 px，`Has Exit Time` 标签宽 73 px。自动布局通过 16 项，缺切片占位实测 156 个品红像素。
- Editor SHA-256 为 `e0b4ae9a242116a642950a7dd1cd01dde36f6805f494f41ead0c33e109b9cd4e`，命令、退出码与几何记录见 `tmp/docs-artifacts/task_ba18aa94-receipt.json`。架构门禁通过，保留 14 个既有行数软警告。原生窗口停靠／缩放、系统拖放、失焦和实时预览帧钟随原任务待批次验证。

#### 动画预览、切片浮窗与 Animator 窄窗视觉复验回执（`task_50e439b4`）

- **固定候选与实测／复用边界**：
  - **候选与台账基线**：固定共享集成提交 `ee65883bbc8818661f1dd342289ad76ff5215f4c`（`ee65883`，基线 `5114309`，对应台账提交 `48ba2eb`；`me-editor.exe` SHA-256 `e0b4ae9a242116a642950a7dd1cd01dde36f6805f494f41ead0c33e109b9cd4e`，`Vulkan · AMD Radeon RX 6800 XT`）。
  - **本轮实测**：实测 `git diff --name-status ee65883..HEAD -- crates assets Cargo.toml Cargo.lock` 为 **`0` 差异**；实测 `git rev-parse HEAD:assets/sprite-canvas-animation` 树哈希为 `7cca264fc40c8e75ba3ffeca056a7da988b4b220`；逐文件走查 `ee65883` 修改的 `13` 个源码文件并执行 `python scripts/check-arch.py`（修改文件最高 `558` 行，通过）与 `npm run check:asset-meta`（`0` 错误）。
  - **复用有效离屏结果**：因代码、依赖与夹具零变化，按规则直接复用 `48ba2eb` 与 `tmp/docs-artifacts/task_ba18aa94-receipt.json` 中三套离屏套件（`--verify-animation-2d-editor`、`--verify-canvas-auto-layout` `16/16`、`--verify-canvas-editor`，退出码均为 `0`）的实测几何与像素数据。

- **`1600×900` 与 `880×640` 六项界面复验明细**：

| 编号 | 复现步骤与输入条件 | 实际界面、几何与像素反馈 | 证据来源（复用离屏 + 本轮核查） |
| --- | --- | --- | --- |
| `AV-01` Scene 工具条与横幅避让 | 打开 `Loop.mscene.ron`，在 `1600×900` 与 `880×640`（`Inspector = 200 px`）点击 `Btn_Tl2dTogglePreview`，依次点击 `GizmoRotBtn`、`GizmoMoveBtn`、`Btn_Tl2dExitPreview`。 | `1600×900` 横幅位于 `UiRect { x: 5.0, y: 138.0, w: 355.0, h: 26.0 }`（避开内嵌 `SceneToolsOverlay`、`SceneViewOverlay` 与 `OrientationGizmo`）；`880×640` 窄工具条停靠视口上方（`SceneToolRail`），横幅位于 `UiRect { x: 108.0, y: 146.0, w: 355.0, h: 26.0 }`。两档下 `Rotate / Move` 点击直达且不中断预览，`Exit Preview` 立即关闭预览并移除横幅。 | `task_ba18aa94-receipt.json`（`P2-1`）<br>`timeline_2d_panel.rs`（`attach_banner`）<br>`layout_fixes.rs:42-66` |
| `AV-02` 自动布局辅助线与横幅共存 | 在自动布局场景选 `SpacerFlex` 按 `T` 开 `RectTool` 并启动 2D 预览，核验 `1600×900`、`880×640` 及拖拽 `DockSplit_r00` 缩高至 `110 px` / `72 px`。 | `1600×900`（单行 `20 px` 提示条）与 `880×640`（双行 `34 px` 提示条）下，预览横幅、底部 `position_hint_bar`、`scene_view::canvas::*` 引导签、`HeaderRow` 布局框与工具栏两两零重叠；缩至 `110 px` 切紧凑提示且共存，缩至 `72 px` 提示条自动隐藏让出预览横幅安全区，Inspector 保留 `RectDrivenBanner`。 | `task_ba18aa94-receipt.json`（`L15`）<br>`auto_layout/viewport_hints.rs:64-201` |
| `AV-03` 切片拾取浮窗锚点与翻页 | 在 `1600×900` 与 `880×640` 依次从底栏 `Btn_Tl2dOpenSlicePicker`、顶栏 `Btn_Tl2dAddKeyTop` 及双击 `Tl2dStepKey_0_15` 唤起 `Popover_Tl2dSpriteSlicePicker`，执行窄窗翻页、选 `#11` 与点 `Close`。 | 浮窗完全落于 `DockBody` 内且不遮挡触发钮、`Tl2dTransport / Metadata`、Scene 工具条与预览横幅（`Btn_Tl2dPlay` 中心保持命中）。`1600×900` 呈 2 行高 `238.0 px`（`x: 195.0, y: 611.0, w: 416.0`）；`880×640` 自动降为 1 行高 `165.0 px`（`x: 146.0, y: 201.0, w: 416.0`）并启用 `▸ / ◂` 翻页访问 `#23`；点 `#11` 准确写入 `tick 15` 并自动关闭。 | `task_ba18aa94-receipt.json`（`P2-2`）<br>`timeline_2d_panel/slice_picker.rs:42-139` |
| `AV-04` 浮窗 `Esc` 与笔刷门控 | 打开切片浮窗后按 `Escape`，另核查画布右击失焦、退出预览及 `Tile Brush` 阻塞条件。 | 统一由 `slice_picker_anchor: Option<String>` 维护状态；按 `Escape` 优先清空锚点当帧收起浮窗，右击画布与 `exit_preview` 同步收起，且浮窗开启期间 `tile_brush::blocked == true` 防穿透误涂。 | `keyboard.rs:393` · `controls.rs:556` · `tile_brush.rs:282` · `layout_fixes.rs:83-87` |
| `AV-05` 缺切片品红棋盘格占位 | 在 `AN-07/08` 移除源侧车目标切片 ID，推进至故障刻度采样世界 `SpriteRenderer`。 | `OrderedQuad::world_missing_sprite` 显式初始化 `QuadMaterial.color = [1.0; 4]`（修复原全零 `alpha` 透明丢失），实测输出 **`156` 个不透明品红棋盘格像素**，单坏轨仅记 `1` 条去重告警且 `Ctrl+Z` 恢复重连 `T15` 正常。 | `task_ba18aa94-receipt.json`（`AN-07/08`）<br>`crates/me-gpu/src/ordered_quad.rs:180-185` |
| `AV-06` Animator 窄窗与 `Save` 重开 | 打开 `Animator.mscene.ron`，在 `1600×900` 与 `880×640`（`Timeline` 头 `144 px`、`Inspector` `200 px`）选 `AnimTrans_0` 切换 `AnimTransExitToggle` 点 `Save`，清空内存重开场景并复原。 | `w < 680 px` 顶栏精简为控制器短名与 `"Live Link"`，`AnimSaveAssetBtn`（`64×21 px`）在 `1600×900`（`x: 1214, y: 74`）与 `880×640`（`x: 604, y: 74`）均完整处于 `AnimatorBar` 内；侧栏 `"Has Exit Time"` 标签宽 `73 px` 与复选框无挤压；`Save` 清除 `Clip *` 脏标，重开磁盘确认持久化生效且 `.controller.ron.meta` 字节零变化。 | `task_ba18aa94-receipt.json`（`P3-1`, `AN-12`）<br>`animator_panel.rs:69-99, 293-298`<br>`layout_fixes.rs:96-131` |

- **独立 Windows 桌面会话四项原生交互登记**：
  1. **原生窗口停靠与缩放**：离屏已覆盖 `DockSplit_r00` 分割拖拽与 `1600×900` / `880×640` 布局；真实 Win32 窗口边缘缩放、跨屏 DPI 与浮动窗拖出停靠留待独立 Windows 桌面会话实测。
  2. **系统拖放**：内部资产拾取已覆盖；从资源管理器跨进程拖入资产留待独立 Windows 桌面会话实测。
  3. **窗口失焦**：代码已核实指针与浮窗锚点清理分支；真实 `Alt+Tab` 系统级 `Focused(false)` 留待独立 Windows 桌面会话实测。
  4. **实时预览帧钟**：固定步进与 `preview::advance` 累积逻辑已核实；真实窗口 `VSync` 连续播放帧率体感留待独立 Windows 桌面会话实测。
- **批次计数说明**：本条为固定候选 `ee65883`（对应台账 `48ba2eb`）的定向视觉复验回执，不单独增加功能测试批次计数。

#### 动画原生补验阻塞与恢复条件（`task_db5a1d6d`）

独立 QA `task_28f94ac0` 回执已验收。**原生实测 0/4，通过 0，失败 0，待测 4。** AV-01～AV-06 继续作为离屏与静态基线。本条仅登记验证状态，功能测试批次计数增量为 0。

固定候选为 `ee65883bbc8818661f1dd342289ad76ff5215f4c`，前置台账为 `8dc134a`。QA 核对候选与取证时主线的源码、依赖及资产一致，动画夹具 `assets/sprite-canvas-animation` 的树哈希为 `7cca264fc40c8e75ba3ffeca056a7da988b4b220`。前置 `me-editor.exe` SHA-256 为 `e0b4ae9a242116a642950a7dd1cd01dde36f6805f494f41ead0c33e109b9cd4e`。QA 对现有 **13 份** Editor 取哈希，**0 份匹配**。本轮候选构建未重建。

四项恢复均以固定候选和保留全部 `.meta` 的隔离项目副本为前提。可使用匹配前置指纹的 Editor，也可从同一提交重建。重建时登记构建提交、命令、二进制路径及新 SHA-256，再按对应行恢复验证。

| QA 回执项 | 本轮阻塞 | 恢复条件与取证 |
| --- | --- | --- |
| `NATIVE-ANIM-01` 浮动窗停靠、Win32 边缘缩放与跨屏 DPI | 仅活动控制台会话 1，RDP 在监听，Hyper-V 查询只见宿主机。只查到一个活动显示器。 | 在独立 Windows 桌面会话准备两块缩放比例不同的显示器。打开 `Animator.mscene.ron`，完成浮动面板拖出和重新停靠、Win32 边缘缩放及双屏往返。记录客户区尺寸、两屏缩放、窗口 DPI、停靠状态及 Animator Save 和切片入口命中。 |
| `NATIVE-ANIM-02` Explorer 跨进程拖放 | Explorer 均在控制台会话 1，缺少独立会话中的源和目标窗口。 | 在同一独立会话打开 Explorer 与候选 Editor，记录双方 PID 和会话 ID。从 Explorer 拖入夹具 `Textures/AnimationFrames.png`，记录接收反馈、实际落点及资产和侧车结果。 |
| `NATIVE-ANIM-03` `Alt+Tab` 系统失焦 | 缺少独立会话中的 Editor 和第二个切换窗口。 | 在独立会话打开候选 Editor 和另一程序。分别以切片浮窗打开和拖拽捕获状态执行真实 `Alt+Tab`，在外窗松手后切回。核对浮窗锚点、拖拽及按键状态清理和后续操作命中。 |
| `NATIVE-ANIM-04` VSync 连续预览帧钟 | 无独立可见窗口，呈现样本 0 条、预览 tick 样本 0 条。候选优先选择 `Mailbox`、`Immediate` 或 `AutoNoVsync`，实际模式尚未采样。 | 在独立会话打开 `Loop.mscene.ron` 播放 `Loop.anim2d.ron`，确认实际生效的同步呈现模式。连续至少 30 秒分别记录呈现事件与预览 tick 或逐循环时间戳。登记适配器、刷新率、实际呈现模式、样本量、帧间隔中位数和 P95，以及相对夹具 60 tick、60 tick/s 的循环耗时偏差。若无法建立同步呈现，保留待测。 |

逐项步骤与原始取证位于 `tmp/docs-artifacts/task_28f94ac0/`，包括 `receipt.json`、`candidate-audit.txt`、`session-display-probe.txt`、`editor-sha256.json` 和 `source-probe.txt`。

## Canvas 自动布局与双端共享求解（`task_ef8c85c1`）

- 固定代码候选 `0ebdf705d7e18ef818e23d320d8b3ccbdc1056b6`，分支 `codex/task-ef8c85c1-integration`，基线 `b781698`。七个子项合计一项功能。变更位于 `crates/me-ui/src/auto_layout*`、`crates/me-ui-bridge/src/canvas*`、`crates/me-scene/src/{canvas_layout,canvas_transaction,format*}`、`crates/me-editor/src/{canvas_layout*,rect_tool*,headless_canvas*}` 及编辑器入口、`assets/canvas-auto-layout/scenes/`、`scripts/verify-canvas-auto-layout.ps1`。
- Editor 与 Player 共用自底向上测量与自顶向下排布，绘制、裁剪、命中使用共享 `CanvasNode`。Inspector 与 Scene 按轴解锁，停用、移除或忽略布局时恢复作者矩形。Bake 连同停用容器构成一笔事务。交互及测试矩阵见 [自动布局规格](designs/canvas-auto-layout.md) 和 [Inspector／Scene UE](designs/canvas-auto-layout-ue.md)。
- 当前写入 RON v8／`MSCENE08`。动画 `MSCENE07` 由 `format/legacy/v7.rs` 冻结读取，沿用 `MSCENE06` 及更早归档解码。`crates/me-scene/tests/fixtures/legacy-v7.bin` 来自获批动画候选的 `MissingTarget` 样本。合入重点为动画与布局字段共同往返、编辑入口共存及恢复作者值。

| 验证 | 命令与实测结果 |
| --- | --- |
| Release 构建与单测 | `cargo build --locked --offline --release -p me-editor -p me-player` 通过。`cargo test --locked --offline --release -p me-ui -p me-scene -p me-ui-bridge --lib` 共 **73 通过、0 失败**，分别为 24／30／19。覆盖 v6 物理、v7 动画以及 v8 动画与布局共同往返。 |
| Editor／Player 定向复验 | `pwsh -File scripts/verify-canvas-auto-layout.ps1 -Editor <me-editor.exe> -Player <me-player.exe>` 退出 0，Editor **L1–L12** 与旧 Canvas、Player **9 项**全部通过。Inspector 实测 352／235／200 px，保存重开、Undo／Redo、Play／Stop 通过。九对截图 RGBA 最大通道差均为 0。 |
| 矩形、裁剪与层序 | 640×360 激活 `BtnHidden` 后，弹性项宽度从 368 缩至 260 px。400×300 网格为 3 列 2 行。400×210 裁剪内命中 `Card_4`，外侧无命中。L9 反向前后重叠点均为红色并命中 `Item_1`，交换兄弟顺序后变蓝并命中 `Item_0`。 |
| 兼容性与门禁 | 新 Player 以 `--frames 15` 打开两份候选 `MSCENE07` 二进制，分别与原 RON 的 320×180 RGBA 完全一致。架构门禁、Git 差异及资产元数据门禁通过，另核对两对原创 RON 夹具的 `.meta`、Scene Importer 和原 GUID。 |

证据汇总 `tmp/docs-artifacts/testing-batches/canvas-auto-layout/task_ef8c85c1/receipt.md`。最终双端运行位于 `tmp/task-ef8c85c1-integration/tmp/docs-artifacts/testing-batches/canvas-auto-layout/14be9b432b0d4625a130ea00b51443bf/`。GPU 为 RX 6800 XT／Vulkan。定向离屏已完成。原生窗口拖拽、物理键鼠、跨屏 DPI 及其他显卡待批次验证。

## Frame Debugger 双端集成与即时验收（`task_9dfcc2c0`）

固定代码候选 `582c67b`，基线 `79e73c4`。Windows，AMD Radeon RX 6800 XT／Vulkan，Rust 1.100.1，Debug。复用了 `9696bb7` 的 Editor 后端及 `3924615` 的 Player 离屏入口，结合 `04a8791` 的图集冻结与预览视图校验。以 `13ef817` 核对实际 2D Draw 编码点、分页和混合提交，复用已接入冻结会话且带来源信息的 2D 路径。硬件查询从 `a0b2a9c` 纳入 `8b3e5ec`。修复 Vulkan 读回时，在各渲染提交内解析查询，随后独立提交复制到双缓冲 staging。该复制属于调试读回，报告按渲染提交和实际 Pass 编号。工作区同期 Editor 后台验证与时间戳草稿已逐项核对。

变更覆盖 `crates/me-gpu/src/{timestamp,ordered_quad,draw_truncate,glyph_atlas,viewport_blit}.rs`、`crates/me-render/src/{frame_debugger.rs,frame_debugger/timing.rs,frame_debug_preview.rs,frame_2d.rs}`、`crates/me-editor/src/{compositor.rs,frame_debugger_capture.rs,frame_debugger_view.rs,headless_frame_debugger.rs,headless_frame_debugger/}`、`crates/me-player/src/{args,frame_debug_capture,legacy_scene,presentation,main}.rs` 和 `crates/me-ui-bridge/src/canvas_draw.rs`。

| 夹具 | 实际 Pass／事件 | 指定步及像素证据 | 末步对常规渲染最大 RGBA 通道差 | 硬件总时长（Editor／Player，单次，ms） |
| --- | --- | --- | --- | --- |
| Canvas／Sprite | 3／3，清屏 → 世界 Sprite → Canvas | 0 为统一 RGBA `(20,26,38,255)`；1 绘出 4 个世界 Sprite，Player 的 Hero／Badge 采样分别为 `(6,182,212,255)`／`(250,204,21,255)`，HUD 和按钮仍为清屏色；2 绘制 Canvas | 0／0 | 0.05432／0.06504 |
| 旧 PBR 展厅 | 19／193，7 个图节点，9 个 Bloom 子 Pass | 28 为主光阴影灰度图（Player 红通道 162～255）；145～179 为 Forward，178 到 179 加入唯一透明网格，Editor／Player 分别改变 239／683 像素；192 为最终 Resolve | 0／0 | 2.81264／2.88332 |

两端开关计时的真实 Pass 范围、提交序号、Draw 参数与步骤顺序一致。禁用时各 Pass 和总耗时均为空，Editor 显示 `N/A`。缺特性测试用实际未启用 `TIMESTAMP_QUERY` 的设备模拟适配器的缺项状态，核对 `AdapterFeatureMissing`，并完成正交与 3D 的首末步回放。池上限探针读取 128 个有效 Pass，保留第 129、130 个无计时 Pass 的事件。

Editor 三档离屏 Dock 为 1600×900、1024×720、880×640。移动相机后 Scene 变化 135,358 像素，冻结 Game 和内嵌预览均为 0。退出后 Game 更新 261,145 像素，再改相机更新 211,462 像素。Play 自动暂停及恢复、Stop 和资产重导入失效、目标不可用后的重捕和 Scene/Game 切换均通过。

从仓库根目录执行的命令及退出码：

```powershell
# 退出 0
cargo check --locked --offline -q --message-format=short -p me-editor -p me-player
cargo build --locked --offline -q -p me-editor -p me-player
python scripts/check-arch.py
git diff --check 79e73c4..582c67b

# 两次均退出 0
$proof = 'tmp/docs-artifacts/frame-debugger-task-9dfcc2c0'
& target/debug/me-editor.exe --nographics --verify-frame-debugger "$proof/editor-hw"
& target/debug/me-editor.exe --nographics --verify-frame-debugger "$proof/editor-no-ts" --no-gpu-timestamps

# 两种计时模式各执行一轮，各命令退出 0；末步使用同一进程的常规渲染对照
$player = 'target/debug/me-player.exe'
$project = "$proof/editor-hw/project"
$canvas = 'assets/canvas-2d-mvp/scenes/Main.mscene.ron'
$pbr = 'assets/pbr-showcase/scenes/Main.mscene'
foreach ($mode in @('hw','disabled')) {
    $timing = @()
    if ($mode -eq 'disabled') { $timing += '--no-gpu-timestamps' }
    foreach ($fixture in @(@('canvas',$canvas,@(0,1)), @('pbr',$pbr,@(28,145,178,179)))) {
        $name, $scene, $steps = $fixture
        $last = "$proof/player-$name-$mode-last"
        & $player --project $project --scene $scene --width 1280 --height 720 --frame-debug-capture $last --headless-capture "$last/live.png" @timing
        foreach ($step in $steps) {
            & $player --project $project --scene $scene --width 1280 --height 720 --frame-debug-capture "$proof/player-$name-$mode-$step" --replay-step $step @timing
        }
    }
}
# 预期退出 1，并报告有效步骤范围
& $player --project $project --scene $canvas --width 1280 --height 720 --frame-debug-capture "$proof/invalid-step" --replay-step 4294967295
```

定向命令 `cargo test --locked --offline -q -p <crate> <过滤词> -- --nocapture --test-threads=1` 均退出 0，共 27 通过、0 失败。过滤词为 `me-render frame_debug`（11）、`me-editor frame_debug`（6）、`me-editor debugger_blit`（1）、`me-player frame_debug`（4）、`me-player normal_capture`（2）、`me-gpu timestamp`（2）、`me-gpu draw_truncate`（1）。

严格命令 `cargo clippy --locked --offline -q -p <crate> --all-targets --no-deps --message-format=short -- -D warnings` 中，`me-gpu`、`me-player` 退出 0，`me-render`、`me-editor` 退出 101。以相同命令比对 `79e73c4`，Render 剩余 6 条、Editor 剩余 10 条均为基线诊断，新增诊断为 0。架构门禁退出 0，8 条既有文件行数软提示。

Editor 硬件／禁用模式生成的 `event_order.ron` SHA-256 均为 `e19e09ffad22088338616fcfd0a91f343f75b0da99a86c5d3acbb56e70cf4aad`。Player 末步 RGBA 哈希前缀为 Canvas `0c5b7c255cd8e801`、PBR `814e23cc2a4d5016`，两种模式一致。Editor／Player 可执行文件 SHA-256 分别为 `8cade867c8de08a5a4a5dde12046d14bca22b94ff354e5de829e0dc43eb286b6`／`268e51b847a97559e10aa3b7ae0783076690eff86795d7d59107090c8cc207d3`。原始报告、PNG 与日志按以上命令生成于 `$proof`，本次校验结束后已清理临时产物。

状态为双端定向验收通过，计入 v2 下一批 1/3。原生 Dock 拖拽／跨窗口焦点、屏幕 DPI 与其他硬件适配器留待批次验证。

## v2 批次 8 · 矩形 Tilemap、分块渲染与场景画笔（`task_a0c37d82`）

固定候选 `3164882be48dc98042e34a809056e6c431822ccc`。变更涉及 `crates/me-{asset,ecs,scene,physics,render,gpu,ui,editor,player,cli}/`、`assets/tilemap-grid/` 和 `scripts/verify-tilemap.py`。场景写入 v9／`MSCENE09`，兼容 v2–v8 冻结归档。绘制共用 Sprite 排序与像素相机合成，碰撞在 Rapier 同步前发布合并矩形及跨块 SolidCell 轮廓。RuleTile 提供八邻域与首条规则匹配接口。粒子可用 `World2dDraw` 接入保序流，光照可复用瓦片表面和轮廓查询。 [Tilemap 规格与接口](designs/tilemap-grid-and-rendering.md)

| 范围 | 执行与结论 |
|---|---|
| Release 构建与后台验收 | `cargo build --locked --offline --release -p me-editor -p me-player -p me-cli`，随后 `python scripts/verify-tilemap.py --binary-dir target/release --candidate 3164882`。RX 6800 XT／Vulkan 共 26 项通过、0 失败，含 Editor TP-01–TP-12、Player PL-01–PL-07、旧 Canvas／3D 回归、23 项场景格式测试和 GPU A→B→A 保序探针。 |
| 固定夹具 | 一笔 34 格跨 4 块，撤销回收、重做恢复。保存重开 Base 40 格／8 块、Front 1 格／1 块。Player 可见 8 块、剔除 1 块、提交 40 个瓦片 Quad／8 段，Scene／Game 热帧和移动相机复用已有块。图集缺页回退，失效 Tile 或切片退出非零且带层格位置，保留 GUID 移位后像素一致。 |
| 定向与提交检查 | Tilemap 相关 Rust 定向 56 项通过、0 失败。Player Frame Debugger 记录 10 个事件，缓存 Draw #1 可截断回放，末步与实时像素一致。架构检查通过，13 条文件行数软提示。资产侧车检查及提交钩子通过。 |

状态为本地提交及后台验证完成，批次累计 2/3。原生跨窗口捕获与释放、Alt+Tab、桌面缩放与分隔条、中文 IME 及其他图形适配器留待原生批次验证。定向日志、候选和二进制 SHA-256 回执位于 `tmp/docs-artifacts/testing-batches/tilemap-grid/task-a0c37d82-receipts/`。

## 世界 2D 光照提取与双端共有合成（`subtask_f942bad8`）

- 范围为 `crates/me-render/src/{lighting_2d.rs,lighting_2d/,extract.rs,extract_lighting_2d.rs,sprite_pass.rs,lighting_frame_2d.rs,lighting_frame_2d/,frame_2d.rs,lighting_frame_debug.rs,frame_debugger.rs,frame_debugger_tests.rs,pbr_pipeline/frame_debug_3d.rs,tilemap.rs,tilemap/pass.rs,tilemap/pass/tests.rs,lib.rs}`。依赖 `e17c1de` 的多边形几何和 `b31849f` 的 GPU 光图。Scene 按视口传入 `Lighting2DPreview`，Game、Player 及离屏渲染沿用默认共用入口。
- `cargo check --locked --offline -p me-render --message-format=short` 通过。以 `cargo test --locked --offline -q -p me-render --lib <filter> -- --test-threads=1` 分别执行 `lighting_2d`、`tilemap_world_stream_reuses_visible_chunks_and_preserves_sampling_order`、`frame_debug_2d`，结果为 10、1、3 项通过，0 失败。覆盖三种遮挡几何、层签名、零光、参考像素网格、透明图集边界、外部保序流及光图附件回放。测试使用内存回读，交付不保存测试图片或原始日志。
- Tilemap 绘制默认受光，可用 ECS `LightMode2D::Unlit` 覆盖。外部临时绘制组默认保持原色，生产者可在源实体挂载 `LightMode2D::Lit`。场景侧可从现有 `solid_cell_outlines` 按块修订发布经验证的世界多边形至 `TilemapShadowOutlines2D`，发布链路与含孔轮廓由集成任务校验。当前主线与场景候选 `28316c5` 的格式及旧归档迁移存在合入冲突。
- 随 `task_21c2b121` 计入批次。待集成候选执行 `me-editor --nographics --verify-lighting-2d <输出目录>` 及光照规格 §5 的 Player 离屏用例，核对场景持久化、Scene 预览与 Game 隔离、三种 Canvas 模式、HDR 附件回放与像素相机。不同视口采用不同物理切片时，关注可见 Tilemap 受光缓存的重新上传。

## Frame Debugger RenderGraph 面板与双向定位（`subtask_0856c6e3`）

- 基于 `f48984e` 顺序移植 `76e9049`、`823d18c`。在 `crates/me-editor/src/frame_debugger_graph_*.rs` 用 `FrozenCapture::shared_report` 读取冻结 v2 报告，按提交号和节点 ID 定位，筛选后的节点及泳道行由绘制和键盘共用。详情展示 RAW／WAW、剔除理由、闭区间与实际物理槽。
- `crates/me-editor/src/{frame_debugger_actions.rs,frame_debugger_panel.rs,frame_debugger_tree.rs,frame_debugger_input.rs,keyboard.rs,controls/wheel.rs,tool_state.rs}` 负责宿主接线。事件跳转统一调用 `set_step`，子 Pass 按实际事件区间落到末步。零 Pass／剔除只切详情，图外步保留冻结图并显示提交状态。失效清理图选择与滚动状态，重捕从新报告重建。`crates/me-ui/src/text.rs` 增加未命名资源的斜体角色。
- 按 UE §2～4 保留三域焦点、筛选、缩放及 300 px 宽的收纳与独立泳道滚动。窄栏优先展示图外事件和已完成提交，宽栏保留槽位分配及节省量。合成测试覆盖同名节点的提交身份、跳步、附件、快捷键、布局边界、纯 2D／v1 和失效重捕。
- 定向执行 `cargo test --locked -q -p me-editor --bin me-editor -- frame_debugger`，12 通过、0 失败、152 筛除。合成 UI 树检查 300、559、560、859、860、959、960 和 1400 px，覆盖装饰节点点击、静止槽名列、Compact 横滚、Split 与失效后的按钮和 F5 重捕。
- 无窗口驱动与真实 PBR、混合帧、纯 2D、禁计时的固定候选验证交 `task_3e650705`，原生窄窗与键盘走查交 `task_6b925492`。重点对账真实 Bloom 子 Pass、截断回放、资源失效和实际文字排布。用例与判定见 [RenderGraph UE §5](designs/render-graph-inspection-ue.md#5-可复现走查步骤与实现后验收清单rgi-01--rgi-08)。

## 2D 粒子作者配置（`subtask_d740a013`，归入 `task_a0b0b69f`）

变更路径为工作区 `Cargo.toml`、`Cargo.lock` 和 `crates/me-vfx/{Cargo.toml,src/lib.rs,src/config.rs,src/config/tests.rs}`。定向执行 `cargo check --locked --offline -p me-vfx`、`cargo test -q --locked --offline -p me-vfx --lib config::` 和 `git diff --check`，9 项通过、0 项失败。用例覆盖作者缺省值、主发射器 RON、数值边界、首错路径、原始 Sprite 引用往返及大小／RGBA 采样。

状态为作者契约定向验证通过。随父任务集成验证场景保存重开和旧归档读取、Inspector 首错字段与修复事务、失效 Sprite 在 Editor 和 Player 中的诊断。风险集中在场景版本分配、消费方按字段路径定位错误以及 Sprite 解析接入。此底座随父任务计入批次。

### Canvas 遮罩、滚动区域与文本输入（`task_fe8546fa`）

实现候选 `3975d9aae0dd6d1b9b238b38b52768b6cdebc003`。变更涉及 `crates/me-{platform,scene,ui,ui-bridge,script,editor,player}/`、`assets/canvas-mask-scroll-input/` 和 `Cargo.lock`。Editor 和 Player 共用裁剪、滚轮路由、拖拽接管及文本焦点，Editor 接通创建、Inspector、Scene 裁剪手柄和撤销。独立 `RectMask2D` 使用 Canvas 平面 AABB，既有 `UiImage.clip_children` 保留旋转裁剪。场景归档写入 v10／`MSCENE10`，读取 v2–v9，新增 Tilemap v9 冻结夹具。保存、Play／Stop 和撤销保留场景持久 ID 与引用。 [Canvas 控件规格与复用契约](designs/canvas-mask-scroll-input.md)

| 范围 | 固定候选结果 |
|---|---|
| 双端控件 | AMD Radeon RX 6800 XT／Vulkan。Editor 9 组、Player 4 组通过，0 失败。覆盖嵌套裁剪与穿透、6 物理 px 接管和子控件取消、缩放、IME 预编辑取消与提交、中文 8 字符截断、同次点击失焦并触发外部按钮、保存重开、删除撤销和 Play／Stop。 |
| Rust 定向 | 106 项通过、0 失败，含场景归档 34 项及 Tilemap 保序 GPU 绘制 1 项。另覆盖平台输入、滚动数学、Unicode 编辑、场景事务、共享 Canvas、Editor Game／Inspector／RectTool 和 Player 原生事件映射及命令行。 |
| v2 批次 8 的受影响回归 | Canvas 三模式 M1–M15、自动布局 12 项、旧 Canvas 按钮及 3D Play 回归通过。Tilemap Editor TP-01～TP-12、Player PL-01～PL-07 和档案／GPU 探针通过。Frame Debugger 的 Canvas 和 PBR 回放末步像素一致。 |
| 提交检查 | 架构检查 22 个 crate、13 条行数软提示，退出 0。资产侧车门禁退出 0，两份 Canvas 夹具侧车的 Git blob 与交接提交一致。 |

在固定候选的干净检出中，从仓库根目录执行以下命令。验证使用 dev 构建，设置 `CARGO_PROFILE_DEV_DEBUG=0`。

```powershell
cargo build --locked --offline -p me-editor -p me-player -p me-cli --message-format=short
$proof = 'tmp/docs-artifacts/testing-batches/canvas-mask-scroll-input'
& target/debug/me-editor.exe --nographics --verify-canvas-controls "$proof/editor"
python assets/canvas-mask-scroll-input/repros/verify_player.py target/debug/me-player.exe "$proof/player"
& target/debug/me-editor.exe --nographics --verify-canvas-render-modes "$proof/modes"
& target/debug/me-editor.exe --nographics --verify-canvas-auto-layout "$proof/auto-layout"
& target/debug/me-editor.exe --nographics --verify-frame-debugger "$proof/frame-debugger"
python scripts/verify-tilemap.py --binary-dir target/debug --candidate 3975d9a
```

二进制 SHA-256 前缀为 Editor `debeadb79ff1`、Player `ed632d0a5fbf`、CLI `8f860a542226`。定向测试使用 `cargo test --locked --offline -q -p <crate> <filter> -- --test-threads=1`，按上表范围筛选。同批次临时日志、PNG 和构建产物生成于 `tmp/docs-artifacts/task_fe8546fa/`，交付时已清理。

v2 批次 8 累计 3/3，自动化合并验证完成。Windows 系统中文 IME-01～IME-05 留待桌面验收，分别核对候选窗 DPI、内联组合取消、实际中文超限截断、候选窗打开时跨面板点击、黑边与多行跟随。原生 Inspector／Scene 视觉、物理鼠标和跨窗焦点另验。 [Windows 桌面验收步骤](designs/canvas-mask-scroll-input-ue.md#64-windows-桌面会话真机输入法必检清单-ime-01--ime-05)

### 2D 光照 GPU 切片与 Quad 采样（`subtask_9b4007e4`）

- 范围为 `crates/me-gpu/src/{lightmap_2d.rs,lightmap_2d.wgsl,lightmap_2d/tests.rs,ordered_quad.rs,ordered_quad.wgsl,ordered_quad/stream.rs,resources.rs,lib.rs}`。`LightMap2DRenderer::render` 接受世界目标尺寸、相同 view-proj、切片与可选 `LightMap2DObserver`。世界图元用 `OrderedQuad::with_light_slice` 标记，经 `render_lit_with_trace` 或对应 stream／primitives 入口传入光图。捕获可用 `LightMap2D::snapshot` 将纹理冻结在当前命令流。
- 快检 `cargo test -q --locked -p me-gpu --lib lightmap_2d -- --nocapture` 在 RX 6800 XT／Vulkan 为 4 通过、0 失败。左右 sRGB8 样点的全阴影、关闭阴影、半强度、逐灯隔离和 255→1 续段分别为 `[137,255]`、`[255,255]`、`[207,255]`、`[188,255]`、`[137,187]`。等距衰减中心、中点和截止为 `[255,137,0]`。图集半透明像素在白色回退和 HDR 光图下的 Alpha 均为 128，透明边缘为 `[0,0,0,0]`。覆盖零光无 Pass、回放截断、光图冻结、缺图直通及跨页保序。`me-gpu` 定向 Clippy 与架构检查均退出 0。本次仅输出控制台摘要。
- 已完成 GPU 子任务，随 `task_21c2b121` 计入批次。待集成版运行 `me-editor --nographics --verify-lighting-2d <输出目录>` 和规格 §5 的 Player 离屏用例，核对排序层切片、像素完美参考目标、Canvas 及 Frame Debugger 的 Color0 回放。重点核对调用端在捕获时冻结光源与模板几何，以及缓存世界图元随切片映射重建。

## v2 批次 9 · 脚本组件与双端生命周期（`task_db13cd39`）

集成实现为 `cbc3eb4`，固定 Release 候选为 `3bbe8f5f92f1adad6d16836f9c2a873c657c3440`，含主线的 2D 光照 GPU 更新。接入数据侧 `2ed338a`／`91e327a`、QuickJS 宿主 `6bdd861`、Inspector 与 Console `87179de`，以及由 `6defd81` 应用为 `30accdd` 的后台夹具。

- 变更涉及 `crates/me-{asset,app,editor,physics,player,project,scene,script,ui-bridge}/`、`Cargo.lock`、`assets/script-lifecycle-mvp/` 和 `scripts/verify-script-lifecycle.py`。脚本资产按 GUID 解析，九类字段和实体内稳定槽号随场景保存，槽号高水位、失效引用与孤立字段随撤销保留。场景写出 v11／`MSCENE11`，读取 v2–v10 冻结归档。v10 回归夹具来自 `f144555` 的原版写入器。
- 两端共用场景宿主适配器、QuickJS 会话、物理前的脚本固定步与回调写入缓冲。Canvas 保持原按钮绑定签名并按原绑定、槽回调的顺序派发，文本全局回调也使用同一看门狗和写入提交路径。Inspector 支持多槽挂载、字段事务和 Console 故障定位。

| 验证范围 | 实测结果 |
|---|---|
| Rust 定向检查 | 在 `cbc3eb4` 上 121 项通过、0 失败。包括场景 68、脚本 7、Canvas 桥 28、脚本资产 1、Inspector 4、Player 13。覆盖 v10 归档对照、稳定引用、撤销、OOM 与旧回调签名。 |
| Editor 后台 | 字段 `0.10→0.20→0.10→0.20→0.10`，孤立字段保留，RON／二进制重开引用与侧车保持一致。两轮 Play／Stop 恢复选中对象和编辑态。故障帧只报一次 `BoomFrame2`，`Fault:F1_OK` 保留，健康槽继续更新。看门狗用例在 51.3 ms 完成单步。 |
| Player 离屏 | AMD Radeon RX 6800 XT／Vulkan。绿色方块的中心由 F0 的 424 px 移至 F30 的 640 px。两次点击后为 669 px，组件 HUD 与旧全局 HUD 收到各一次回调，故障 HUD 与 F1 像素一致。旧 RON 和 v8 归档均触发原 Canvas 计数和换层。显式清单入口与无清单 `scripts/main.js` 均调用旧全局回调。缺失组件脚本预检退出 1，输出实体和缺失路径。 |
| Inspector 与 Console | 5 个离屏状态覆盖 1600×900、1024×720、880×640。确认 Error Pause、完整堆栈和跳转。在 200px Inspector 下实测 28 个脚本控件和 8 个 Console 控件，横向零越界，交互节点零重叠。窄停靠区的 Console 按实际内容宽度分两行。 |
| 提交完整性 | 架构检查通过，22 个 crate，14 条文件行数软提示。资产侧车门禁通过，并核对固定夹具 6 组资产与侧车均已跟踪、原 GUID 和 blob 保持一致。 |

在固定候选的干净检出中执行下列命令。

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
cargo test --locked --offline -q -p me-script -p me-scene -p me-ui-bridge --lib -- --test-threads=1
cargo test --locked --offline -q -p me-asset --lib script -- --test-threads=1
cargo test --locked --offline -q -p me-editor script_inspector_ -- --test-threads=1
cargo test --locked --offline -q -p me-player -- --test-threads=1
cargo build --locked --offline --release -p me-editor -p me-player --message-format=short
python scripts/verify-script-lifecycle.py --build-dir target/release --candidate 3bbe8f5 --output tmp/docs-artifacts/task_db13cd39
python scripts/check-arch.py
npm.cmd run check:asset-meta
```

双端后台程序共运行 18 次，17 次正常退出，1 次预期预检失败。Release SHA-256 为 Editor `94700d16e72752b51ed8c17f68f0c62030d2e8fd1a09a477219145f148f1ef83`、Player `fc9ad8877f68eee067463bb3117219053c44a9f2754fa46bcec0bcf1d98933aa`。逐命令与退出码见 `tmp/docs-artifacts/task_db13cd39/run-v2q3zl50/result.json`，构建、Rust 和运行日志同在任务证据目录。

本功能计入 v2 批次 9 的 1/3。上述结果属于功能 Release 候选。批次固定候选的 Editor Game 点击失败及后续未执行项见首轮合并验收。Windows 桌面物理输入、系统 IME 与人工视觉走查待原生验证，风险集中在跨窗焦点、外部脚本编辑器定位及其他 GPU 的画面一致性。

## 2D 光照双端离屏夹具（`subtask_efa0cc5d`，归入 `task_21c2b121`）

- 路径为 `assets/lighting-2d-mvp/`、`crates/me-editor/src/headless_lighting_2d.rs` 及其子模块、`scripts/verify-lighting-2d.py`。
- 快速检查覆盖 6 组资产与侧车、512 个 RGBA 纹素、两种整数倍率的 4 项正负断言探针。现有 CLI 在隔离副本烘焙出 1 个 atlas、1 张 `40×20` 页，验证 1 条 Tile → Sprite 依赖。
- 待批次验证时，在集成 Release 构建后运行 `python scripts/verify-lighting-2d.py --bin-dir target/release --baseline-player <变更前的-me-player.exe>`。Editor 入口为 `--nographics --verify-lighting-2d <out>`，由主程序接入。单独检查夹具用 `python scripts/verify-lighting-2d.py --fixture-only`。
- 待测覆盖六个场景变体、十点表、三种 Canvas、跨块阴影、源图及图集实绑定、像素相机、帧调试、旧 2D 与 3D 像素回归，以及两种尺寸的 Inspector 边界和命中。视觉节点复核 `editor/ui/` 的正式输出。风险集中在新场景 Schema、控件命令和 GPU 光照合成的集成。结果、GPU 后端和二进制版本将存于 `tmp/docs-artifacts/testing-batches/lighting-2d/<run>/summary.json`。

## 2D CPU 粒子运行内核与编辑预览（`task_a0b0b69f`）

- 固定候选 `f19c0db`，基线 `266ba95`。范围为 `crates/me-vfx/src/{config,runtime,sampling,simulation}.rs`、`crates/me-app/src/lib.rs`、`crates/me-scene/src/{hierarchy,particle_2d_transaction}.rs`、`crates/me-render/src/particle_2d_assets.rs`、`crates/me-editor/src/{particle_preview*,inspector_particle_2d*,particle_2d_ops,scene_ops,canvas_preview,compositor,viewport_tabs}.rs` 及依赖清单。作者配置 `14b08a0`／`8ccbd26`、固定步、Sprite 适配、预览与 Inspector（来源 `6992cec`，合入 `6e440e7`）统一归入一个粒子功能计数。
- `cargo test --offline --locked -q -p me-app -p me-vfx --lib` 通过 21 项。Main 固定种子 7、步长 1/60 秒、单发射器上限 3。F0/1/2/3/4/5/6/10 的存活数为 0/2/3/3/3/1/1/0，F6 存活序号为 7，F10 累计请求／出生／到期／容量丢弃为 8/4/4/4。覆盖全局预算先回收再按层级先序分配、Seed 7/8 抽样、Local/World 和相同固定步数的拆帧一致性。
- `cargo test --offline --locked -q -p me-render --lib particle_2d_assets` 通过 3 项。GPU 离屏定向读回检查 Sprite／图集回退、保序 Quad、Alpha／Additive 混合和不可见粒子容量统计。 `cargo test --offline --locked -q -p me-scene -p me-editor particle -- --test-threads=1` 通过 21 项，覆盖固定步内层级序更新、非法和同值编辑无脏标记及历史副作用、曲线草稿一次 Apply 与撤销、窄栏输入、暂停/单步/Restart、Scrub 和真实 Editor Play/Stop 入口的 F0 启动及编辑预览恢复（F2、种子 7、3 个 Quad）。合计 45 通过、0 失败。
- `cargo check --offline --locked -q -p me-vfx -p me-editor -p me-player --message-format=short`、`python scripts/check-arch.py`（22 crate、0 错、14 个文件尺寸软告警）与 `git diff --check 266ba95 f19c0db` 通过。本地证据 `tmp/docs-artifacts/testing-batches/task-a0b0b69f/`。
- 已提交内核和编辑预览，待既有后续任务完成双端验收。后续从 `ParticlePlugin2D` 与 `initialize_particle_simulation_2d` 接入 Player，使用 `ParticleRuntime2D::simulation` 和 `particle_2d_assets` 接入 Game/Player 绘制。场景、Prefab 与导出归档、双端固定帧像素对齐及原生桌面走查均进入后续集成验证。重点风险为固定时钟顺序、版本归档和实际输出色空间。

## 2D 光照、Sprite 硬阴影与编辑入口（`task_21c2b121`）

- 固定 Release 候选 `965faf9f5996e8d9b05f36fd68a26dbf6afd5855`，基线 `10997f0bbc1160768e31614b3cda51c2739b8f99`。GPU、渲染、场景、Editor 和夹具子项并入本功能统一结算。范围为 `crates/me-base/src/shadow_2d*`、`crates/me-gpu/src/{lightmap_2d,ordered_quad}*`、`crates/me-render/src/{extract_lighting_2d,lighting_2d,lighting_frame_2d,lighting_frame_debug,frame_2d,tilemap}*`、`crates/me-scene/src/{format,transaction,tilemap_physics}*`、`crates/me-editor/src/{lighting_2d*,inspector_lighting_2d,inspector_tilemap,compositor,headless_lighting_2d*}`、`assets/lighting-2d-mvp/` 与 `scripts/verify-lighting-2d.py`。
- 场景显式保存写出 v12／`MSCENE12`。v2–v11 归档读取覆盖开启前零光原色。真实 v11 夹具 `crates/me-scene/tests/fixtures/legacy-v11.bin` 来自基线写入器与原版脚本样例，SHA-256 为 `7ad44661c737b77df1773cbef6a072a5107539273eb0daf5751d7bfabaa7f56f`。校验脚本槽 1／2、字段与实体引用重绑、打开时文档及归档字节不变、保存重开与侧车字节保留。创建 Redo 保留作者 ID，删除 Undo 恢复光照组件和选中态。
- Windows Release 构建通过，采用 AMD Radeon RX 6800 XT／Vulkan。双端验收 **39 通过、0 失败、0 跳过**，其中 Editor 16 项。六个基础变体覆盖十点表，三种 Canvas 在零强度环境保持标准色。跨块实心格阴影在接缝两侧均为 RGB 137，墙面仍为红色。源图和烘焙页绑定、透明边缘、4× 像素块、3× 黑边及 Overlay 均通过。Frame Debugger 的 Main 捕获含 3 个 HDR 光图片段、1 个模板事件和 1 个点光累加事件，全关光源时光图事件为 0。
- 旧 Canvas、旧图集、v11 脚本场景与默认 3D 逐字节匹配基线。真实旧版 JSON `assets/pbr-showcase/scenes/Calibration.mscene` 额外比对 320×180 全帧，57,600 像素一致。Editor `--verify-script-lifecycle` 通过槽、字段、引用、侧车保存与 Play／Stop 回归。定向测试 **132 通过、0 失败**，包括场景 82、基础几何 10、GPU 光图 4、共享渲染 10、Frame Debugger 3、Tilemap 保序流 1、Editor 光照 6、粒子编辑预览回归 16。
- `World2dDraw` 组默认保持原色，后续生产者可在源实体设置 `LightMode2D::Lit`，按保序组的层序取样。`TilemapShadowOutlines2D` 接收按块修订的轮廓发布，保留镜像绕序、孔洞和实心区域。静态检查通过 `git diff --check`、`python scripts/check-arch.py`（22 crate，0 错误，14 个既有文件尺寸软告警）、`npm run check:asset-meta` 及固定夹具的 6 组侧车配对。
- Release SHA-256 按 Editor／Player／CLI／基线 Player 顺序为 `f13da68c28b075b3abdffcce0ed34d393a1306a45983b9fb0c27cbf3c053204b`、`6411043fe4fce693a7dff2afd69eff130c8e81a56d55959763e6061e9377ebfd`、`328d62c560f6589713f2f5813939ed31cf41af4f218aace1bd1c07eeae6e0247`、`a0a3857665a3dfea4dc06df693fda38bc1cf66b2a358af5d368316c186041a4e`。运行时报告路径为 `tmp/docs-artifacts/testing-batches/lighting-2d/run-829881a43588434884d1d2d9299860f8/summary.json`，临时构建和抓图随工作树回收。

```powershell
cargo build --offline --locked --release -p me-editor -p me-player -p me-cli
python scripts/verify-lighting-2d.py --bin-dir target/release --baseline-player <基线工作树的-me-player.exe>
cargo test --offline --locked -q -p me-scene --lib -- --test-threads=1
cargo test --offline --locked -q -p me-editor lighting_2d -- --include-ignored --test-threads=1
```

本功能计入 v2 批次 9 的 2/3。上述定向双端验收对应功能 Release 候选。批次固定候选的 Editor Scene／Game 隔离失败见首轮合并验收。物理鼠标拖拽、桌面视觉和其他 GPU 适配器待原生验证。

## Cargo 编辑器启动 BAT 固定候选（`task_363450f1`）

启动入口为 [`scripts/run-editor.bat`](../scripts/run-editor.bat)。独立 QA `task_bacb2d5a` 测试了 `git archive` 冻结的 `ffe9bf06647bc004c5b0be7f63662c682e589407`，QA 当时的共享 HEAD 为 `f144555b01c84eebb1e946bea6a7032ccd294a99`。候选已包含于补录时的 `rewrite/v2` 基线 `dc9bd3dbd7163bdc4df3c9f650508b8f3fdcbfb4`。候选与当前 BAT 的 SHA-256 均为 `ab9f2594a70fbcd50d6250ad8edd54f66d4c642f408a440228fb5433962e3718`。

原 QA 在候选源码根目录以隔离的 `CARGO_TARGET_DIR` 和候选 SHA 的 `MENGINE_BUILD_ID` 执行 `cargo build --locked -p me-editor --message-format=short`，退出 `0`。三次启动的工作目录均为仓库外的 `C:\Users\Administrator\AppData\Local\Temp`。有效场景来自 `assets/pbr-showcase` 副本，工程、场景及回执路径均含空格。Cargo 的 `Running` 行确认三组参数边界，Editor 回执确认工程、场景和构建身份。

| 原 QA 实测 | 外层退出码 | Editor 回执 | 顶层枚举次数／该 PID 窗口数／创建或显示事件数 |
| --- | ---: | --- | --- |
| BAT 打开有效场景 | `0` | `Ready`，由真实场景打开及首个编辑 tick 后写入 | `47 / 0 / 0` |
| BAT 打开缺失场景 | `1` | `Failed`／`StartupSceneMissing`，Cargo 记录 Editor 子进程退出 `1` | `34 / 0 / 0` |
| 同一 Editor 直启缺失场景 | `1` | `Failed`／`StartupSceneMissing` | `11 / 0 / 0` |

三次运行均在 Windows Session 1 以 `CREATE_NO_WINDOW` 发起，按 Editor 回执 PID 过滤顶层窗口枚举及创建／显示事件。每次的隐藏窗口正向对照均被两种监测捕获。完整绝对命令、输出和原 QA 判定见 `tmp/docs-artifacts/task_bacb2d5a-20261130-123314/` 下的 `acceptance.md`、`run-results.json`、`verify-launcher.py`、`prebuild.log`、各运行的 `*.stderr.log` 及 `* startup receipt.ron`。

从 Windows CMD 复现原候选的三次启动，使用已按原回执构建的候选源码和工程副本。

```cmd
cd /d "C:\Users\Administrator\AppData\Local\Temp"
set "QA=G:\work\github\MEgine\tmp\docs-artifacts\task_bacb2d5a-20261130-123314"
set "CARGO_TARGET_DIR=%QA%\target"
set "MENGINE_BUILD_ID=ffe9bf06647bc004c5b0be7f63662c682e589407"
cmd.exe /d /c call "%QA%\candidate\scripts\run-editor.bat" --nographics --project "%QA%\QA project with spaces" --scene "scenes/QA scene with spaces.mscene.ron" --hub-result "%TEMP%\qa bat success receipt.ron"
cmd.exe /d /c call "%QA%\candidate\scripts\run-editor.bat" --nographics --project "%QA%\QA project with spaces" --scene "scenes/QA missing scene with spaces.mscene.ron" --hub-result "%TEMP%\qa bat failure receipt.ron"
"%QA%\target\debug\me-editor.exe" --nographics --project "%QA%\QA project with spaces" --scene "scenes/QA missing scene with spaces.mscene.ron" --hub-result "%TEMP%\qa direct failure receipt.ron"
```

共享基线增加了按专用参数触发的无窗口验收分支、原生窗口的焦点和 IME 处理，以及常规启动经过的粒子插件和场景编辑态重置。原命令未传入专用验收参数，`--nographics` 仍在创建原生事件循环前返回。`project_startup.rs` 的参数解析、场景存在性预检、回执和入口的退出码映射保持一致。`me-project` 的相关差异是常规脚本入口查询，位于此次缺场景失败分支之外。故仓库外参数传递及失败传播沿用候选实测，使用共享基线针对成功打开场景与首 tick 的链路补测 `Ready` 和无窗口。

共享基线补测以基线 SHA 设置 `MENGINE_BUILD_ID`，在仓库根目录执行 `cargo build --locked -p me-editor --message-format=short`，退出 `0`。随后执行 `python tmp/docs-artifacts/task_363450f1-dc9bd3d/verify-ready.py`，复用原 QA 窗口探针及同一有效场景副本，从相同仓库外工作目录通过当前 BAT 启动。外层退出 `0`，回执为 `Ready`，工程、场景、角色及构建身份均匹配。Windows Session 1 的顶层窗口枚举为 `58 / 0 / 0`，Editor PID `78844`，隐藏窗口正向对照通过。Editor SHA-256 为 `d7ccfaa3bb2329b37d957defe3b6c2af5c47456fca8c0262571b59466768c60b`。完整命令、回执、构建日志及窗口数据见 `tmp/docs-artifacts/task_363450f1-dc9bd3d/` 下的 `run-results.json`、`bat-success startup receipt.ron`、`bat-success.stderr.log` 和 `prebuild.log`。

固定候选验收与共享基线定向补测完成。本节沿用原启动脚本交付计数，验收范围内无新增待测项。

## Canvas Scene 缩放与视口提示（`task_8c60e87e`）

固定代码候选 `8a11c4ef718f52419a21fd7be3e2281592b95798`，合入 `rewrite/v2` 的提交为 `c97ae76`。集成 `7d2a0d3`、`3be5de3`、`8af505f`，按 [自动布局 UE §5.4–§7.2](designs/canvas-auto-layout-ue.md) 验收。变更集中在 `crates/me-editor/src/{game_input,canvas_preview,rect_tool,rect_tool_layout,viewport_tabs,workspace}.rs`、`crates/me-ui-bridge/src/{canvas,canvas_projection,canvas_draw}.rs`、`crates/me-editor/src/headless_canvas/auto_layout/` 和 `scripts/verify-canvas-auto-layout.ps1`。

| 验收项 | 固定候选实测 |
| --- | --- |
| L13 · 固定 Game 与 Scene 投影 | Game 为 400×210、DPI 1。1600×900、1024×720、880×640 三档窗口在 Scene 2D 距离 24／12／5、平移与 3D 投影下均保持 3 列×2 行。`CardGrid` 为 `(30,80,340,100)`，`Card_4` 为 `(150,160,100,60)`；`(200,170)` 命中，`(200,195)` 被祖先裁剪，视口外没有卡片像素或拾取结果。 |
| L14 · Game 尺寸与回退 | 实际槽位由 400×210 经 400×300、640×360 再回到 400×210，网格同帧从 3×2 到 3×2、5×1、3×2，溢出同步刷新。Game 隐藏、0×0、冷启动 1280×720 和 Scaler 854×480 回退通过。隐藏态修改间距及撤销同步更新 Scene 与 Inspector。 |
| L15 · 受控提示 | 宽栏 20 px、窄栏 34 px、110 px 高紧凑单行、72 px 高回退 StatusBar。提示中心交互穿透，通过拾取、轴心拖拽和撤销，避让工具栏、动画条和精灵拖入提示。 |
| L16 · 相机恢复 | 纯 Overlay 使用 26 px 顶条，空场景保留 76 px 居中引导。窄窗按钮可点击，单事务创建并选中激活态正交 `Main Camera 2D`，释放 26 px，撤销恢复顶条，重做恢复相机。 |

RX 6800 XT／Vulkan 后台运行 Editor L1–L16、旧 Canvas 及 Player 9 项，共 **26 通过、0 失败**。旧 Canvas 窄窗和三种 Canvas 模式 M1–M15 退出 0，M9 确认槽位失效只派发一次 `ViewUnavailable`。联调定向 Rust 测试 72 通过、0 失败。架构检查 22 crate、0 错，13 条既有软行数提示。资产侧车检查 0 错。

```powershell
cargo build --locked --offline --release --message-format=short -p me-editor -p me-player
pwsh -NoProfile -File scripts/verify-canvas-auto-layout.ps1 -Editor target/release/me-editor.exe -Player target/release/me-player.exe
$out = 'tmp/docs-artifacts/testing-batches/canvas-auto-layout/native-recheck'
& target/release/me-editor.exe --nographics --verify-canvas-narrow "$out/narrow"
& target/release/me-editor.exe --nographics --verify-canvas-render-modes "$out/render-modes"
```

实测 Editor SHA-256 为 `bdbb2b5d46e6774bd057d79dca19ed416220e7859deee325720c61c7fa6c38fd`，Player 为 `705e78f3d4771075400c7d3828f85ed64268adf303173923db1b034ab079d1b1`。Runner 将 `result.txt`、`editor/editor-result.txt` 和采样产物写入 `tmp/docs-artifacts/testing-batches/canvas-auto-layout/<运行 ID>/`。本轮运行 ID 为 `c958ca97ca4a492995332cd32fb590ca`，原始产物和编译缓存已随临时工作树回收。

状态为已提交、自动化定向验收完成。真实窗口分割条、跨屏 DPI、物理键鼠和提示可读性由现有 `task_8c1287fb` 复验，使用上述固定代码候选和复现入口。

## v2 批次 9 · Canvas 双端焦点导航（`task_071f710d`）

固定代码候选 `d888b6244b7a0cffe317ec3dd47013f7b60f0dfe`，实现提交 `7693682`，共享基线 `96f9ca638eaa5a50239673d85fef5e1be285f85e`。七个并行交付和本任务补充提交合计一个功能。主策划正式交付 [焦点导航规格](designs/canvas-focus-navigation.md) 随实现入库，界面依据 [f144555 的 UE 规格](designs/canvas-focus-navigation-ue.md)。范围包含 `crates/me-{platform,ui,scene,ui-bridge,editor,player}/`、`assets/canvas-focus-navigation/` 与 `scripts/check-canvas-focus.py`。

场景保存写入 v13／`MSCENE13`。冻结基线 `4b1d2a4` 实际写出的 `MSCENE12` 光照布局。定向测试读入原版 v12 归档和 RON，恢复到 ECS 后显式写出 v13，再重开核对 `Light2D`、`ShadowCaster2D`、Sprite 与 Tilemap 受光值。v11 两份旧归档、脚本槽、旧按钮和侧车字节保留均通过。共享基线的粒子场景作者字段仍待独立任务合入，本轮粒子作者归档重开项不适用。

| 验收项 | 固定候选实测 |
| --- | --- |
| FN-01～FN-06 | 架构检查 22 个 crate、0 错、13 条既有文件行数提示。固定 Widget ID、导航诊断和 Hierarchy 微章、焦点色单笔撤销、五种模式与隐藏字段保真、三通道拾取及 Scene 流向隔离通过结构和交互断言。 |
| FN-07～FN-11 | Editor Game 与 Player 离屏各通过 LegacyWake L0～L3 和 Main S0～S46，共 102 个双端步检查。附加真值断言 Editor 51 项、Player 49 项。Main 每端 5 次点击、3 次值变更、1 次提交、1 条缺失诊断。覆盖迟滞连发、同帧恢复、鼠标接管、滚动露出、合成中文输入、三级 Escape、输入消费和 540p 命中。 |
| FN-12～FN-13 | 200 px Inspector 拾取框至少 140 px，1024×720 与 880×640 工具栏断言通过。保存重开、Undo／Redo 删除重连、Play／Stop 和捕获生命周期通过。 |
| FN-14 | AMD Radeon RX 6800 XT／Vulkan 离屏读回。两夹具的双端首末帧四组像素差异均为 0，LegacyWake L0 对共享基线 Player 也为 0。Windows 原生待测项见下表。 |

`me-editor`、`me-player`、`me-cli` 的 Windows dev 构建通过。六个相关 Rust 包串行运行共 277 通过、0 失败、2 项按项目原有配置忽略。先前并行复跑有 1 项切到 DX12 并触发 FXC 的 `me-render-pbr-pipe` 编译错误，串行复跑通过。旧 Canvas 遮罩／滚动／文本验收 9 通过、0 失败，三种投影模式 M1～M15 通过。新资产与侧车 6 对，GUID 唯一。`npm run check:asset-meta` 0 错。

```powershell
cargo build --offline --locked -p me-editor -p me-player -p me-cli --message-format=short
cargo test --offline --locked -q -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-editor -p me-player -- --test-threads=1
$out = 'tmp/docs-artifacts/task_071f710d'
python scripts/check-canvas-focus.py target/debug/me-editor.exe target/debug/me-player.exe $out
& target/debug/me-editor.exe --nographics --verify-canvas-controls "$out/legacy-controls"
& target/debug/me-editor.exe --nographics --verify-canvas-render-modes "$out/render-modes"
python scripts/check-arch.py
npm run check:asset-meta
```

历史像素复验在独立工作树构建 `96f9ca6` 的 `me-player`，给比较脚本追加 `--legacy-player <该基线的 me-player.exe>`。候选、二进制 SHA-256、GPU、计数和对比结果保存在本地 `tmp/docs-artifacts/task_071f710d-receipt.json`。验证原始图片、完整日志和临时编译树已回收。

| Windows 原生项目 | 本轮覆盖与后续状态 |
| --- | --- |
| Xbox XInput／DualSense HID 的轴极性与接口去重 | 合成平台事件验证。物理设备待测。 |
| USB／蓝牙按住中途断连 | 快照与挂起确认的合成断连验证。物理拔插待测。 |
| 手柄漂移和双手柄并存 | 合成摇杆迟滞、连发和按键样本验证。实际漂移和双设备待测。 |
| TSF／IMM32 候选窗在 100%／150%／200% DPI、停靠和黑边下的定位 | 光标矩形与 DPI 换算断言。系统候选窗待测。 |
| 真实拼音组合期的 Enter／Esc／Tab／方向键 | 合成预编辑按键拦截、提交和取消验证。系统拦截待测。 |
| Alt+Tab 与编辑器搜索框到 Game 输入框的焦点交接 | 应用失焦事件注入和跨面板交接验证。真实切窗和桌面视觉走查待测。 |

本功能计入 v2 批次 9 的 3/3。固定候选焦点导航后台验收通过。原生外设、系统输入法、真实窗口焦点和界面走查保留在批次验收队列。

## v2 批次 9 · 固定候选首轮合并验收（`task_8bd2b282`，`task_81f88ec9`）

**本轮未通过，正式计数 3/3。** QA 在 `rewrite/v2` 的固定候选 `d888b6244b7a0cffe317ec3dd47013f7b60f0dfe` 上合并验收，并独立复现两处 Editor 失败。开测时共享 HEAD `ac3d1cd` 与候选只差文档。粒子双端集成 `f3926be` 随后合入，归入批次 10。以下记录保留首轮状态，修复、独立复验和追加台账由既有任务接续。

| 合入顺序与计数 | 功能 | first-parent 提交范围 |
| --- | --- | --- |
| 1/3 | 脚本组件与双端生命周期 `task_db13cd39` | `609017c^..3bbe8f5`，主集成 `cbc3eb4`，前序台账 `b9d5e5b`。覆盖 `me-script`、场景脚本槽、Inspector、双端 Canvas 回调及 `assets/script-lifecycle-mvp/`。 |
| 2/3 | 2D 光照、Sprite 硬阴影与编辑入口 `task_21c2b121` | `10997f0..965faf9`，v12 集成 `7e204e2`，前序台账 `4b1d2a4`。覆盖阴影几何、GPU 光图、共享绘制、归档、Editor 预览及 `assets/lighting-2d-mvp/`。 |
| 3/3 | Canvas 双端焦点导航 `task_071f710d` | `96f9ca6..d888b62`，主集成 `7693682`，前序台账 `b034a84`。覆盖平台输入、场景导航、UI 桥、双端路由及 `assets/canvas-focus-navigation/`。 |

QA 用 `git archive` 隔离候选与光照前基线。Windows dev 构建关闭调试符号，候选三端来自同次构建，`--engine-info` 均退出 0 并返回上述固定提交。离屏子进程用 `CREATE_NO_WINDOW`，GPU 用例在 AMD Radeon RX 6800 XT／Vulkan 上串行执行。

| 二进制 | SHA-256 |
| --- | --- |
| 候选 Editor | `dd2cce35ae95cf98a8cdd89baf6778c928feb8a57728b8698c8cb06475520755` |
| 候选 Player | `d97cecc6f034a0db0f6dbba2289f24b9565ecfb3a9432991f373a9b148930e35` |
| 候选 CLI | `927c0a5b0c49e20869afd8dbddd82d72a819cf2d8a9fc2423dd215901bf652eb` |
| 光照前 Player `10997f0` | `992ecf9748bcb03e5cbc05eed05d1c67cbf5c834021623e382fe6a20f5dc2fa2` |

| 验收项 | 首轮实测与退出码 |
| --- | --- |
| 脚本生命周期 | 外层退出 `1`。Editor 字段撤销／重做、孤儿字段、实体引用、RON／二进制及侧车保存重开、F1 生命周期顺序、F2 异常隔离与回滚通过。独立 Inspector 的 5 个布局状态通过。Editor Game 点击 `(440,650)` 未命中 `Comp_ClickBtn`，独立复现退出 `101`。后续 Editor 点击回调、看门狗、反复 Play／Stop 与旧场景点击断言未执行。Player 使用 Editor 保存的工程副本补测 16 次，15 次退出 `0`，缺脚本预检按预期退出 `1`。组件按钮与旧按钮各回调一次。 |
| 归档兼容 | 退出 `0`，54 通过、0 失败、0 忽略，另 36 项被命令筛选。真实 v11 脚本与 v12 光照归档写为 `MSCENE13` 后重开，脚本槽和引用、光源和遮挡参数、Sprite／Tilemap 受光作者值及 GUID／侧车断言通过。此项随三项功能验证。 |
| 2D 光照 | 外层退出 `1`，37 通过、2 条失败报告、0 跳过。两条报告对应同一个 Editor `Scene preview and Game isolation` 用例，Editor 子报告 15 通过、1 失败。独立复现退出 `1`，Scene 切换与恢复、Game 像素、快照、脏标记和 Undo 的复合断言尚未定位到具体条件。Player 六变体十点表、Canvas 原色与黑底、透明边缘、图集、整数像素块和黑边通过。Tilemap 接缝两侧均为 RGB `(137,137,137)`。旧 Canvas、图集、真实 v11 和默认 3D 四项逐字节匹配光照前基线。 |
| Canvas 焦点导航 | 焦点与旧控件均退出 `0`。Editor 与 Player 各 51 步通过，附加真值分别通过 51、49 项，四组首末帧跨端像素差均为 0。双夹具保存重开、Play／Stop 及旧 Canvas 控件 9 项通过。 |

QA 验证命令如下。构建时将 `CARGO_TARGET_DIR` 指向本地验证目录的 `target/`，`MENGINE_BUILD_ID` 分别设为候选或光照前基线的完整 SHA。Python 验证由 `run-batch9.py --trace` 封装，绝对参数与逐次退出码见本地证据。

```powershell
# candidate/，构建退出 0
cargo build --locked --offline -p me-editor -p me-player -p me-cli --message-format=short
cargo test --locked --offline -q -p me-scene --lib format -- --test-threads=1
# pre-lighting/，基线 10997f0bbc1160768e31614b3cda51c2739b8f99，构建退出 0
cargo build --locked --offline -p me-player --message-format=short
# candidate/，完整验收与两处独立复现
python scripts/verify-script-lifecycle.py --build-dir ../candidate-bin --candidate d888b6244b7a0cffe317ec3dd47013f7b60f0dfe --output ../script-lifecycle
python scripts/verify-lighting-2d.py --bin-dir ../candidate-bin --baseline-player ../pre-lighting-player.exe
python scripts/check-canvas-focus.py ../candidate-bin/me-editor.exe ../candidate-bin/me-player.exe ../focus
& ..\candidate-bin\me-editor.exe --nographics --verify-canvas-controls ../legacy-controls
$repro = [Guid]::NewGuid().ToString('N')
& ..\candidate-bin\me-editor.exe --nographics --verify-script-lifecycle "../script-isolated/repro-$repro"
& ..\candidate-bin\me-editor.exe --nographics --verify-lighting-2d "tmp/docs-artifacts/testing-batches/lighting-2d/repro-$repro"
```

本地证据目录为 `tmp/docs-artifacts/task_8bd2b282-20261130-143958/`。其中 `acceptance.md` 记载逐项结果与最小复现，`provenance.txt` 记载提交范围与输入差异，`binaries.json`、`build-exit.txt`、`steps.jsonl` 记载构建身份、退出码与真实命令。脚本补测与复现见 `script-isolated/status.json` 和 `script-isolated-children.jsonl`，归档见 `archive-compat.log`，光照见 `lighting-children.jsonl` 和 `lighting-minimal-result.json`，焦点像素见 `focus/comparison.json`，旧控件见 `legacy-controls/controls_report.json`。

- 脚本 QuickJS 与脚本资产定向结果沿用 `3bbe8f5` 回执，相关源码、样例和验证脚本相对固定候选的路径限定差异为空。归档与 Canvas 路由采用本轮结果。原脚本回执位于 `tmp/docs-artifacts/task_db13cd39/run-v2q3zl50/result.json`。
- 光照沿用 `965faf9` 的阴影几何、GPU 光图和光照渲染定向检查，相关源码、夹具和验证脚本差异为空。历史原始目录已回收，依据为台账提交 `4b1d2a4`。双端与像素结果采用本轮实测。
- 焦点沿用同候选的 277 项 Rust 通过、2 项原有忽略及 LegacyWake L0 对历史 `96f9ca6` Player 的 0 像素差。历史对照使用原回执的二进制，本轮重验双端像素、回调真值和归档。原焦点回执位于 `tmp/docs-artifacts/task_071f710d-receipt.json`。

待复验两处 Editor 失败及被中断的脚本断言。原生队列保留物理键鼠与 Scene 拖拽、Xbox／DualSense 实机及漂移与断连、Windows 中文 TSF／IMM32 和多 DPI 候选窗、真实切窗与 Game 焦点交接、外部脚本编辑器跳转、桌面视觉走查及其他 GPU 适配器。

### 批次 9 · Editor 修复与定向回归（`task_a0a58b3f`）

**主程序定向回归通过，待 `task_5b20b58a` 独立复验。** 原失败候选为 `d888b6244b7a0cffe317ec3dd47013f7b60f0dfe`，批次仍为 3/3。两份补丁合入共享基线 `121270fc0305dfa8bb0f1ca062218be0a8ee2256`，本轮统一冻结在 `5f0bf9932e497beabb50dd2441634f8f3a548944`。Editor SHA-256 为 `376d401aab042b9df34552b0de01d743713777b55548777305e1d7d11decadf5`，`--engine-info` 退出 `0` 并返回固定 SHA。

| 修复路径 | 根因与合入提交 | 固定候选结果 |
| --- | --- | --- |
| `crates/me-editor/src/headless_script_ui/lifecycle.rs` | Step 冻结 Canvas 输入，恢复后回放直接路由 Press，漏掉原生指针路径的 `sync_game_lifecycle`。复用该同步后再点击。`0f3df2a` → `e4ffc1a`。 | `--verify-script-lifecycle` 退出 `0`。字段、引用、保存重开与异常回滚通过。组件及旧按钮各回调一次，看门狗超时一次（52.3 ms），健康槽继续至 F5。反复 Play／Stop 恢复快照及选择，第二次 Play 到达 F30。旧 `MSCENE08`／RON 一致，旧 Canvas 点击的计数／层序从 1 到 10。 |
| `crates/me-editor/src/headless_lighting_2d.rs` | 首个 Scene 帧继承上一项 Pixel Perfect 的 1024×768 Game 参考尺寸。以真实 Game 渲染先建立 320×180 参考，随后采集三帧并记录各断言。`7e3767ff` → `5f0bf99`。 | `--verify-lighting-2d` 退出 `0`，16 通过、0 失败。隔离断言 22/22，顶栏开关实际执行 `开 → 关 → 开`，关闭后 Scene 变化 9,363 像素，恢复后 0 差异。两次 Game 比较均 0 差异。三帧场景快照一致、脏标记为 false、Undo／Redo 深度为 0／0。 |
| Editor Canvas 输入回归 | 同候选执行 `--verify-canvas-focus` 和 `--verify-canvas-controls`，复用 `scripts/check-canvas-focus.py` 对照 Editor 回放真值。 | 三条命令均退出 `0`。LegacyWake／Main 共 51 步及 51 项附加真值通过，双夹具保存重开、Play／Stop 通过。旧控件 9 通过、0 失败。 |

隔离构建命令为 `cargo build --locked --offline -p me-editor --message-format=short`，退出 `0`。`git archive` 固定候选，`MENGINE_BUILD_ID` 为完整 SHA，dev profile 关闭调试符号。离屏入口均带 `--nographics`，以 `CREATE_NO_WINDOW` 在 AMD Radeon RX 6800 XT／Vulkan 上串行运行。`tmp/docs-artifacts/task_a0a58b3f/` 存放 `receipt.md`（QA 交接）、`retest.py`（复验命令）、`binaries.json`（指纹）、`steps.jsonl`（绝对命令和退出码）、`script-lifecycle.log`、`lighting-summary.json`、`preview-isolation.json` 和输入回归记录。

独立 QA 复验使用上述固定候选。Player、双端逐像素比较及完整归档沿用首轮候选实测记录。本轮待测范围包括原生物理外设、系统中文 IME／多 DPI、真实切窗、脚本编辑器跳转、桌面视觉和其他 GPU，继续列入批次原生队列。

### 批次 9 · Editor 修复独立复验与结算（`task_5b20b58a`，`task_f31b6e33`）

**批次 9 后台验收通过，正式计数 3/3，原生验收待执行。** 首轮固定候选 `d888b6244b7a0cffe317ec3dd47013f7b60f0dfe` 的脚本 Game 点击与 Scene／Game 光照隔离分别复现退出 `101` 和 `1`。在 `121270fc0305dfa8bb0f1ca062218be0a8ee2256` 上合入脚本修复 `e4ffc1a` 和光照修复 `5f0bf99`，冻结候选 `5f0bf9932e497beabb50dd2441634f8f3a548944`。两处失败及首轮中断的脚本断言经独立 QA 复验通过，后台阻断清零。首轮失败和主程序定向回归分别见台账提交 `a58c70b` 和 `598cc44`。

QA 以 `git archive` 提取固定候选并隔离构建，独立 Editor SHA-256 为 `93e31ae2ee53548b3b06316b1903166730120cd29397ce9a9f12bc2713b288b6`，验前验后指纹一致。`--engine-info` 返回完整候选 SHA、Editor、Windows／x86_64。执行使用 `CREATE_NO_WINDOW`，Editor 验收带 `--nographics`，GPU 用例在 AMD Radeon RX 6800 XT／Vulkan 上串行运行。

| 独立复验项 | 退出码 | 实测结论 |
| --- | --- | --- |
| 隔离构建、`--engine-info` | 各 `0` | 构建及固定候选身份核对通过。 |
| `--verify-script-lifecycle` | `0` | 暂停恢复后组件按钮 `C1` 与旧按钮 `Legacy:1` 各回调一次。看门狗仅超时一次（52.2 ms），健康槽仍到达 F5。两次 Stop 均恢复快照及选择，第二次 Play 到 F30。旧 `MSCENE08` 与 RON 一致，旧 Canvas 点击将计数与层序从 1 推进至 10。作者值保存重开、F2 异常隔离和写入回滚通过。 |
| `--verify-lighting-2d` | `0` | 完整光照 16 通过、0 失败，隔离断言 22/22。保留前序 1024×768 Pixel Perfect 用例，首张 Scene 帧前以 Game 渲染建立 320×180 参考尺寸。QA 逐像素复算 Scene 关灯变化 9,363 个 RGBA 像素，重新开启后差异为 0。Editor 两次 Game RGBA 全帧比较均为 0 差异。三帧快照 BLAKE3 一致，场景脏标记均为 false，Undo／Redo 深度始终为 0／0。 |
| `--verify-canvas-focus` | `0` | LegacyWake 4 步及 5 项附加真值，Main 47 步及 46 项附加真值，全数通过。双夹具保存重开、Play／Stop 通过，实际写出 `MSCENE16`。 |
| `--verify-canvas-controls`、`--verify-canvas-render-modes` | 各 `0` | 旧控件 9 项、Canvas 模式 M1–M15 全数通过，包含 M9 的视口、DPI 与捕获取消。 |
| `--verify-particles-2d` | `0` | 8 通过、0 失败，覆盖保存重开、Scene 预览、Game 生命周期、与 Tilemap／Sprite 保序绘制及透明目标。属于共享路径回归，粒子集成计入批次 10。 |
| `me-scene` 的 `format` 筛选 | `0` | 67 通过、0 失败、0 忽略，37 项在筛选范围外。v11 脚本、v12 光照、v13 焦点、v14 粒子及 v15 Fitter 旧归档读取、迁移保存为 `MSCENE16` 并重开通过。 |

以下命令在 QA 证据目录的 `candidate/` 执行。`MENGINE_BUILD_ID` 为完整候选 SHA，`CARGO_TARGET_DIR` 指向证据目录的 `target/`，`CARGO_PROFILE_DEV_DEBUG` 和 `CARGO_PROFILE_TEST_DEBUG` 均为 `0`。

```powershell
$editor = '../target/debug/me-editor.exe'
$art = 'tmp/docs-artifacts'
cargo build --locked --offline -p me-editor --message-format=short
& $editor --engine-info
& $editor --nographics --verify-script-lifecycle "$art/qa-batch9-script"
& $editor --nographics --verify-lighting-2d "$art/testing-batches/lighting-2d/qa-batch9"
& $editor --nographics --verify-canvas-focus "$art/qa-batch9-focus"
& $editor --nographics --verify-canvas-controls "$art/qa-batch9-legacy-controls"
& $editor --nographics --verify-canvas-render-modes "$art/qa-batch9-render-modes"
& $editor --nographics --verify-particles-2d "$art/qa-batch9-particles"
cargo test --locked --offline -p me-scene --lib format -- --test-threads=1
```

本地证据目录为 `tmp/docs-artifacts/task_5b20b58a-20261130-163538/`。`acceptance.md` 为正式 QA 回执，`build-result.json`、`binary.json`、`steps.jsonl` 记录构建、身份、绝对命令及退出码，`provenance.txt` 记录候选差异与历史回执。实测见 `script.log`、`focus.log`、`legacy-controls.log`、`render-modes.log`、`particles.log`、`archive.log` 和 `independent-checks.json`。完整光照与隔离报告位于证据目录的 `candidate/tmp/docs-artifacts/testing-batches/lighting-2d/qa-batch9/summary.json` 与同目录 `preview-isolation.json`。

Player 脚本回调、光照像素及双端焦点比较沿用 `d888b62` 的实测回执 `tmp/docs-artifacts/task_8bd2b282-20261130-143958/acceptance.md`，两候选的三项夹具和原验证脚本路径限定差异为空。粒子双端像素和 Windows 打包沿用 `f3926be` 的历史对照 `tmp/docs-artifacts/task_c34c3c62-receipt.json`。候选间共享输入、Player 宿主或归档已有变更，本轮实测范围为 Editor 和归档，Player、跨端逐像素及打包未复跑，历史结果按原候选归属记录。

原生待测保留物理键鼠与 Scene 拖拽、实机手柄及漂移与断连、Windows 中文 TSF／IMM32 与多 DPI 候选窗、真实切窗及 Game 焦点交接、外部脚本编辑器跳转、桌面视觉走查和其他 GPU／后端。

## v2 批次 10 · 粒子场景持久化与双端保序渲染（`task_c34c3c62`）

固定候选 `f3926be88f7d7873ee95ac8537283ca3b4dd1511`，集成基线 `ac3d1cd` 已含 CPU 内核 `f19c0db` 与台账 `10997f0`。合入来源为 `08e62cb`／`708710f`／`1d4d861`。CPU 内核、Inspector、预览与双端集成合计为批次 10 的一项功能，下一批沿用下列定向验收及独立回执。

- `crates/me-scene/src/format*` 和 `crates/me-cli/src/build_cmd.rs` 持久化 Scene RON、Prefab、快照与 Windows 包的粒子作者参数和 Sprite 引用。当前主线的 Canvas 导航已使用 v13，本功能写入 v14／`MSCENE14`。保留 v2–v13 解码器。场景单测核对真实 v12 光照／Sprite／Tilemap 归档和旧 Editor 生成的 `crates/me-scene/tests/fixtures/canvas-navigation-v13.bin` 的焦点字段、绑定和读盘字节。非法参数可在场景中保留并修复，固定步会话在恢复快照后从 F0 开始。
- `crates/me-{editor,player,render,vfx}/` 复用 `ParticlePlugin2D`、`initialize_particle_simulation_2d` 和 `particle_2d_assets`。按排序层、层内序、量化世界 Z、层级先序合并保序流，同实体同键依次 Tilemap、Sprite、粒子。粒子组内沿用年龄顺序，Alpha／Additive 在线性空间混合。无有效粒子 Quad 时保持原渲染路径。
- `assets/particles-2d/` 提供八个场景及稳定侧车、固定帧计数、`contract.json` 的混排参数和 `verify.py` 的像素与顺序断言。真实瓦片混排专项 `task_6e002b77` 可从同一候选和 `Mixed.mscene.ron` 复用。

| 验收范围 | 固定候选实测 |
| --- | --- |
| 场景与构建 | Windows dev 构建 Editor／Player／CLI 通过。场景单测 **94 通过、0 失败**，粒子跨包定向 **34 通过、0 失败**，其中 9 项与场景单测重叠。覆盖历史归档、Prefab、保存重开、快照、资源回退、固定步容量和保序 GPU 路径。Windows 独立包从 `MSCENE14` 启动，F1 纹理粒子 `alive=1, quads=1`，像素 RGBA `[0,188,0,64]`。合法发射器缺 Sprite 在 F0 退出 1，非法 duration 同时缺图时发出诊断且 F1 为 `alive=0, quads=0`。 |
| Editor 与粒子双端 | AMD Radeon RX 6800 XT／Vulkan。Editor **8 通过、0 失败**，涵盖保存重开、Scrub、Edit Game 隔离、Play／Pause／Step／Stop、种子复演和 Local／World 位姿。**16 组** 320×180 Editor／Player 离屏全帧逐像素一致。Main 的 F0／1／2／3／4／5／6／10 存活数为 `0/2/3/3/3/1/1/0`，F6 存活序号 7，F10 请求／出生／到期／容量丢弃为 `8/4/4/4`。 |
| 真实混排冒烟 | 红色 TileAsset → 蓝色 Alpha 粒子 → 绿色 Sprite → 红色 Additive 粒子。双端中心像素均为 `[188,188,137,255]`，透明目标的 Additive 保留 Alpha 64。原生与扩展混排矩阵由 `task_6e002b77` 验收。 |
| 旧路径与交付完整性 | 旧 Canvas 与 PBR Calibration 3D JSON 的 Editor 后台回归通过。Canvas 焦点两端共 102 步，4 组首末帧像素零差异。架构检查覆盖 22 crate，0 错、13 条既有文件尺寸软提示。资产门禁和 8 组场景侧车配对／GUID 唯一性检查通过。 |

```powershell
$env:MENGINE_BUILD_ID = 'task_c34c3c62'
$out = 'tmp/docs-artifacts/task_c34c3c62'
cargo build --offline --locked -p me-editor -p me-player -p me-cli --message-format=short
cargo test --offline --locked -q -p me-scene --lib -- --test-threads=1
cargo test --offline --locked -q -p me-vfx -p me-scene -p me-render -p me-player -p me-cli -p me-editor particle -- --test-threads=1
python assets/particles-2d/verify.py --editor target/debug/me-editor.exe --player target/debug/me-player.exe --output "$out/fixed"
python scripts/check-canvas-focus.py target/debug/me-editor.exe target/debug/me-player.exe "$out/fixed-focus"
python scripts/check-arch.py
npm run check:asset-meta
```

打包探针以 `Transparent.mscene.ron` 为 startup，设置发射器 Sprite 为 `assets/Textures/Green.png` 并保留其侧车。执行 `me-cli build <project> --target windows --out <package>`，再由包内 Player 使用 `--project <package> --width 320 --height 180 --frames 1 --headless-capture <png>`。候选、二进制 SHA-256、逐帧计数、像素和打包命令回执在 `tmp/docs-artifacts/task_c34c3c62-receipt.json`。临时工作树、抓图和导出包已回收。

状态为已提交且固定候选定向验证通过。待批次项目包括 Windows 桌面真实输入、最小化恢复和人工视觉走查，以及其他 GPU 后端验证。后续真实瓦片专项覆盖完整混排矩阵。

## RuleTile 双端自动拼接（`task_0f11d7a2`）

已合入 `rewrite/v2` 的 `7deffe0`。依序集成 `4e1c778` → `c3a72aa`（资产与跨块刷新）、`5e2bf70` → `f4a8714`（渲染、物理、Cook、Player）、`8dd4629` → `ad2c24d`（编辑器与虚拟笔刷）、`a3bc800` → `6373c87`（原创夹具）。固定 Release 源码和 `MENGINE_BUILD_ID` 为 `179115b061daf7a87e10ca507a9040fba91a9c36`，验收脚本候选 `11230035e9efb36aa9dec09d74a41ce4dd17e2c8` 仅补充 Windows 长路径处理。四个子项合计一项功能，按制作人要求即时定向验收。界面依据 [RuleTile UE 规格](designs/tilemap-rule-tile-ue.md)。

变更涉及 `crates/me-asset/src/{rule_tile,tile,meta}*`、`crates/me-ecs/src/tilemap*`、`crates/me-scene/src/tilemap_physics*`、`crates/me-render/src/{tile_assets,tilemap,sprite_assets}*`、`crates/me-{cli,player}/` 的 Cook 与启动预检，以及 `crates/me-editor/src/{rule_tile_*,tile_brush*,tile_palette*,headless_canvas/rule_tile*}`。固定夹具位于 `assets/tilemap-rule-tile/`，含五组资产与侧车。验收入口为 `scripts/verify-rule-tile.py`，复用 `scripts/verify-tilemap.py`。

| 验收范围 | 固定候选实测 |
| --- | --- |
| RT-01～RT-08、RT-11、RT-12 Play/Stop | 三路创建、侧车、Palette 混排、七谓词、五种对称方式、规则调序红绿翻转、稳定 ID、双轨撤销和保存重开通过。跨四块夹具补右上缺口仅推进 1 个块，擦接缝推进 4 个块，Undo/Redo 像素和块修订范围往返一致。Esc 取消预览重传 0 块。三个窗口尺寸下 200 px 窄栏几何断言通过。场景 RON／二进制往返只保存逻辑瓦片引用。 |
| RT-09、RT-10 | AMD Radeon RX 6800 XT／Vulkan 上，两端在源图、图集、padding 2→4 重烘焙、图集缺页回退四条路径均通过 10 个测点及整帧 320×180 RGBA 对比。夹具金瓦用线性乘色对应目标 sRGB `#FFD900`。移除切片 4 后 Editor 仅 64 像素变洋红，Cook 与 Player 均退出 1，Player 打印坏键且没有输出 PNG。 |
| Windows 包与旧瓦片 | `me-cli build --target windows` 成功，Player 从 `MSCENE14` 启动，资源及侧车与作者文件哈希一致，独立包输出与源图整帧一致。旧静态 TP-01～TP-12、PL-01～PL-07 与 REG-01（Canvas 点击及旧 3D）通过。 |
| 定向检查 | 跨包 Rust `tile` 筛选 75 通过、0 失败。`check-arch.py` 检查 22 个 crate、0 错、13 条文件尺寸软提示。资产配对与 `git diff --check` 通过。 |

在干净源码检出中运行以下命令。构建时可以使用固定源码或生产输入一致的脚本候选。

```powershell
$build = '179115b061daf7a87e10ca507a9040fba91a9c36'
$env:MENGINE_BUILD_ID = $build
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=short
cargo test --locked --offline --release -q -p me-asset -p me-ecs -p me-scene -p me-render -p me-editor -p me-player -p me-cli tile -- --test-threads=1
python scripts/verify-rule-tile.py --binary-dir target/release --candidate 11230035e9efb36aa9dec09d74a41ce4dd17e2c8 --build-number $build
```

本地证据为 `tmp/docs-artifacts/testing-batches/tilemap-rule-tile/task-0f11d7a2/acceptance-b4e93c205d4c45c2a63fc3d3f7454dc7/summary.json`，含逐命令退出码与三端 SHA-256。同目录保存 Editor、Cook、Player 及旧夹具回执。构建及 Rust 输出分别为上级目录的 `fixed-release-build.log` 和 `tile-tests.log`。

状态为已提交、后台定向验收通过。`task_39ba9d13` 接续原生桌面走查，覆盖物理鼠标捕获、Alt+Tab、实际拖栏、中文 IME、混合 DPI 及窗口呈现。旧夹具附加探针 ARC-01／GPU-01 已由 `task_e99c8f91` 在批次 10 固定候选 `f1f3444` 上补验通过，详见下方独立后台结算。其他适配器仍待验证。

### RuleTile 规则编辑、跨块反馈与桌面走查回执（`task_39ba9d13`）

以 [RuleTile UE 规格](designs/tilemap-rule-tile-ue.md) 与 `da1d268` 台账为基准核对主线 `7deffe0..HEAD`，确认全部 RuleTile 相关 crate、夹具 `assets/tilemap-rule-tile/` 与 `scripts/verify-rule-tile.py` 路径差异为 `0`，直接复用固定候选 `179115b061daf7a87e10ca507a9040fba91a9c36`（脚本候选 `11230035e9efb36aa9dec09d74a41ce4dd17e2c8`）的三端二进制与离屏证据完成走查：

- **规则重排、Palette 混排与跨块笔刷／取消核对（`RT-01 ~ RT-12` 后台全通过）**：
  - **规则重排与双轨撤销（`RT-04 ~ RT-06`）**：`Wall.ruletile.ron` 同条件 `rules[1]` 准确呈现 `RuleShadowWarn_1` 与 `RulePromoteAbove_1`；点击上移并 `Apply` 后交换顺序且保留原 `rule.id`（`2, 1`）、侧车字节不变，`(5, 0)` 中心 `(204, 86)` 当帧由 `[255,0,0,255]` 翻为 `[0,255,0,255]`（`editor/rule-reordered.png`）；资产 `Ctrl+Z / Ctrl+Y` 独立往返且不污染场景 `TransactionLog` 与 `scene_dirty`，场景存档零派生字段泄漏。
  - **Palette 混排（`RT-03`）**：`Wall` 与 `StaticGold` 同盘混排，宽栏 `7×7 px` `#38BDF8` `"R"` 角标（`corner_radius == 0.0`）点击冒泡命中父项，`< 420 px`（含 `200 px`）切 `22 px` 单列附 `"Rule"`；搜索过滤双类生效，`Edit Rules` 保留 `WallLayer` 目标层；静态邻格按 `NotThis` 处理，`Pick` 精确吸取逻辑 `RuleTile` `AssetGuid`。
  - **跨块笔刷预览与取消反馈（`RT-07 ~ RT-08`）**：悬停与按住缺口 `(1, 1)` 时（`editor/preview-hover.png`、`preview-stroke.png`），拟写格呈 `1.6 px` 橙框 + `0.55` 半透明右上外凸蓝 `[0,0,196,255]`，已占邻格 `(0, 0)` 原位实时变形为 `1.0` 纯绿 `[0,255,0,255]` 且 `uploaded_chunks == 0`；按 `Esc` 取消后状态栏显示 `"Stroke canceled"`、整帧与 `scene-warm.png` `0` 像素差且 `0` 块重传；落笔 `(1, 1)` 仅推进 `1` 块，擦除接缝 `(-1, 0)`（`editor/erased.png`）同步推进 `4` 块并将 `(0, 0)` 刷新为青色左直边（左缘 `(160, 86)` 亮黄 `#FFFF00`）。
- **独立 Windows 桌面会话核查与待测登记（`DESK-RT-01 ~ DESK-RT-06`）**：
  - `qwinsta` 核实当前主机仅存在隔离服务会话 `Session 0 (services)` 与唯一活动控制台 `Session 1 (>console Administrator)`，无独立第二桌面会话，避免抢占活动前台焦点。
  - **已验合成与源码接线**：`CursorLeft` 断线保捕获（`tile_brush_tests.rs:169`）、`Focused(false)` 失焦取消笔划并提示 `"Stroke canceled · Window lost focus"`（`controls.rs:137`、`tile_brush_tests.rs:195`）、三档窗口下 `DockSplit_` 实测拖至 `200 ± 2 px`（`headless_canvas/rule_tile/ui.rs:390`）、三处 `RuleTile*` 文本框 `ime_anchor` 逻辑坐标换算与中文 `"城墙"` `trim()` 提交（`rule_tile_ui.rs:335`、`tile_palette_tests.rs:378`）、`dpi_scale = 1.5` 射线落格及最小化跳过渲染均已核实。
  - **代码级观察（P3 非阻塞，随桌面批次一并复核）**：① `controls.rs:134` `handle_window_focus_lost` 已取消画笔笔划，但未同步清空通用 `active_drag`（如 `DockSplitter` 拖栏中途 `Alt+Tab` 在窗外松键）；② `TilePaletteSearch` 未单独接入 `ime_anchor` 矩形，回退使用点击坐标定位候选窗；③ `CELL = 26.0` 为物理像素常量，需在 `150% / 200%` 高 DPI 屏确认实机点击舒适度。
  - **独立桌面会话复现命令与待测队列**：保留 `DESK-RT-01`（跨窗边界物理鼠标释放）、`DESK-RT-02`（真实 `Alt+Tab` 笔刷与拖栏切窗）、`DESK-RT-03`（物理鼠标连续往返拖栏）、`DESK-RT-04`（Windows 微软拼音候选浮窗跟随与 `Esc` 取消预编辑）、`DESK-RT-05`（`100% ↔ 150% / 200%` 跨显示器混合 DPI 拖动）、`DESK-RT-06`（有窗口 Vulkan/DX12 最大化／最小化恢复／无边框拖边呈现）。独立会话复现入口：`.\scripts\run-editor.bat --project . --scene assets/tilemap-rule-tile/scenes/Main.mscene.ron`，逐步操作与完整逐项矩阵见 `tmp/docs-artifacts/testing-batches/tilemap-rule-tile/task-0f11d7a2/task_39ba9d13-walkthrough-receipt.md`。此项为走查回执登记，不新增功能任务批次计数。

## Canvas Scrollbar 独立控件与 ScrollRect 绑定规格（`task_3169cd7b`）

- 规格提交 `9894a75` 已随 `8bd5bfa` 合入 `rewrite/v2`。[Scrollbar 规格](designs/canvas-scrollbar.md) 定义独立与绑定模式、稳定引用、输入归属、内容调整与 SB-01～08。[标准控件规格](designs/canvas-standard-controls.md) §1.1 记录接续范围。
- 规格快检覆盖编号、引用、手柄与滚动量、尺寸变化、独立模式和半开轨道，`python -` 断言及 `git diff --check` 均退出 0。视口 100、内容 400、进度 0.5 时手柄占轨道 25%，内容偏移 150。内容改为 250 后占轨道 40%，偏移 75。
- 待 `task_e7783d35` 按规格 §6 在同一冻结 Editor／Player 候选验收 SB-01～08。覆盖双端几何与事件、自动布局联动、捕获取消、旧档与重绑、200 px 命中、撤销和 Play／Stop。原始产物目录为 `tmp/docs-artifacts/canvas-scrollbar/`。本规格单未执行产品验证。

## Canvas Scrollbar 窄栏与运行状态视觉规格（`task_29bd3d9e`）

- 视觉规格 `250b690` 已随 `66e37c6` 合入。[Scrollbar UE](designs/canvas-scrollbar-ue.md) 覆盖 200 px Inspector 引用、清空和断链反馈，明确运行态半开热区、同帧裁剪、非颜色状态区分及 SB-05～07 取证。
- `python -B <仓库>/tmp/docs-artifacts/canvas-scrollbar/task_29bd3d9e/verify-ue.py` 在原任务工作树退出 0，制作人复跑退出 0。核对双 90×24 px 热区、半开几何、手柄换算与文档引用。默认焦点轮廓和诊断文字对轨道的对比度分别为 12.40:1、9.10:1。脚本、日志及退出码保存在同目录。
- 待 `task_e7783d35` 按主规格 §6 在同一冻结双端候选采集 SB-05～07 的状态帧、实际热区、焦点、语义、取消和撤销记录，由 `task_8128b0f1` 复用。纵轨诊断裁剪、长名称、失效恢复及零溢出滚轮继续搜索须有实测。本单状态为规格静态检查通过。

## v2 批次 10 · Canvas 内容自适应与滚动范围更新（`task_6da3ef43`）

固定候选 `f1f34447eedcde60f93beb1209cf059deda66909`，通过 `3d4b9c6` 合入 `rewrite/v2`。共享基线 `2e4ef06` 使用 `MSCENE14`。归档 `bffc788`、文字缓存 `de92fd9`（来自 `a77c6f7`）、逐轴求解 `e5ae6fe`、Inspector 与 Scene 编辑 `40ad04d`、夹具 `28f9565` 合计一个功能。`28f9565` 已包含 `d55910d` 的生产输入回放和窄栏断言。依据 [Fitter 系统规格](designs/canvas-content-fit.md) 与 [Fitter 界面交互规格](designs/canvas-content-fit-ue.md)。

- `crates/me-scene/src/format*` 写入 `MSCENE15`，读取 v2～v14。冻结 v14 粒子夹具迁移并写成 v15 后重开，与内存中的迁移结果逐字段一致。Fitter 配置与原 `RectTransform` 在 RON、二进制、快照和 Prefab 反序列化及实例化中保留。旧布局、光照、焦点、Tilemap 和粒子等场景格式定向共 61 项通过。
- `crates/me-ui/src/{text,auto_layout}.rs` 与 `crates/me-ui-bridge/src/canvas_{content_fit,fit_scroll,input,draw}.rs` 共用整形度量，按 X 测量／排布、Y 测量／排布和滚动钳制更新同一布局帧。父组按轴优先，分别诊断冲突、拉伸环路和 ScreenSpace 根 Fitter。双端绘制、裁剪和命中均消费求解结果。
- `crates/me-editor/src/{canvas_content_fit_ui,canvas_layout_actions,rect_tool_layout,headless_canvas}.rs` 接通挂载、快捷设置、逐轴锁定、修复、停用和原子烘焙。`assets/canvas-content-fit/` 的资产与 `.meta` 14 对，GUID 唯一。`scripts/verify-canvas-content-fit.py` 验证固定场景及旧入口。

| 验收范围 | 固定候选实测 |
| --- | --- |
| F1～F4 | Editor F1～F11 均通过。字形为 1／2／4 行，Content 高度为 250／270／310 px。停在顶部时增减尾项偏移稳定，视口缩放保留作者尺寸。 |
| F5～F6 | 当帧 `110 → 40` 后 `(160,170)` 从蓝色 `Item_2` 切为绿色 `Item_1`。当帧 `110 → 0` 后 `(160,120)` 命中红色 `Item_0`，`(160,170)` 无命中。窄窗裁剪边界 `(100,209)` 红色，`(100,210)` 黑色。 |
| F7～F11 | 冲突及环路修复、ScreenSpace 根阻断和 WorldSpace 根适配通过。关闭 Fitter 恢复作者尺寸，烘焙前／后／单次撤销的屏幕矩形一致。固定锚点 `size_delta.y` 为 `300 → 270 → 300`，拉伸锚点为 `140 → 110 → 140`。Play／Stop 恢复文本、激活态、滚动、RectTransform、选中、脏标记和撤销历史。`880×640` 下 Inspector 实测 `200 px`，保存重开及侧车通过。 |
| 双端及旧入口 | Windows dev，AMD Radeon RX 6800 XT／Vulkan。验收脚本 20 项通过、0 失败，含 Player 14 次回放和 7 组 RGB 像素零差异。旧自动布局 Editor 16 项及 Player 像素与点击通过，旧 Canvas 遮罩输入 Editor 9 项、Player 4 项通过。 |

在固定候选检出中执行下列命令。`MENGINE_BUILD_ID` 为完整候选 SHA，`CARGO_PROFILE_DEV_DEBUG` 与 `CARGO_PROFILE_TEST_DEBUG` 均为 `0`。

```powershell
cargo build --locked --offline -p me-editor -p me-player -p me-cli --message-format=short
python scripts/verify-canvas-content-fit.py target/debug/me-editor.exe target/debug/me-player.exe
cargo test --locked --offline -q -p me-scene --lib format -- --test-threads=1
cargo test --locked --offline -q -p me-ui -p me-ui-bridge --lib -- --test-threads=1
cargo test --locked --offline -q -p me-editor canvas_content_fit -- --test-threads=1
cargo test --locked --offline -q -p me-editor rect_tool::layout_tests -- --test-threads=1
cargo test --locked --offline -q -p me-cli --test particle_build -- --test-threads=1
python assets/particles-2d/verify.py --editor target/debug/me-editor.exe --player target/debug/me-player.exe --output tmp/docs-artifacts/task_6da3ef43-particles --skip-legacy
python scripts/verify-rule-tile.py --binary-dir target/debug --candidate $env:MENGINE_BUILD_ID --build-number $env:MENGINE_BUILD_ID
```

上述命令均退出 `0`。共享 UI 测试 44＋42 通过，Editor Fitter 与手柄筛选分别为 8 与 7 通过（交集 1 项），CLI 粒子打包 1 项通过。架构检查 22 个 crate、0 错、13 条既有行数软提示，提交门禁及夹具侧车检查通过。

**批次 10 正式计数 3/3，受影响的后台自动化回归通过。** 范围为粒子双端集成 `f3926be`、RuleTile `7deffe0` 和本次 Fitter `f1f3444`。同候选粒子 Editor 8 项通过，16 组双端抓帧零差异，旧 Canvas／3D 路径复用本批其他入口。RuleTile 双端像素、坏切片拒绝、静态瓦片及 Windows 包通过，包内 Player 从 `MSCENE15` 启动。原生键鼠、跨窗焦点和 DPI、系统 IME、人工视觉及其他 GPU／后端保留待测。旧瓦片附加探针 ARC-01／GPU-01 已补验通过并销项。

证据目录 `tmp/docs-artifacts/task_6da3ef43/` 内的 `binaries.json` 记录三端 SHA-256 和构建 ID，`steps.jsonl` 记录命令与退出码，`fit/report.json`、`particle/summary.json`、`rule-tile/summary.json` 保存结果。临时编译、原始抓帧与导出包已回收。

### v2 批次 10 独立后台验收与补验结算（`task_e99c8f91`）

**正式计数 3/3，独立后台验收通过。** 计入粒子场景持久化与双端保序（`task_c34c3c62`／`f3926be`）、RuleTile（`task_0f11d7a2`／`7deffe0`）和 Canvas Fitter（`task_6da3ef43`／`f1f3444`，由 `3d4b9c6` 合入）。固定候选为 `f1f34447eedcde60f93beb1209cf059deda66909`。

- **复用同候选证据。** Fitter 20 通过、0 失败。粒子 Editor 8 通过，双端 16 组抓帧零像素差异。RuleTile 双端像素、缺图集页回退、坏切片拒绝、旧静态瓦片 24 项及 Windows 包从 `MSCENE15` 启动均通过。旧 Canvas／3D 由 Fitter 旧入口及 RuleTile 静态瓦片 REG-01 覆盖。各主验证命令均退出 `0`。
- **复用依据与归属。** 原验证使用 AMD Radeon RX 6800 XT／Vulkan，同候选 Fitter、粒子、RuleTile 的 Editor／Player SHA-256 一致。Cook／打包按 `rule-tile/summary.json` 和 `rule-tile/static-summary.json` 记录的实际 CLI SHA-256 归属，三端构建身份均为 `f1f3444`。该 CLI 指纹与通用 `binaries.json` 有差异，留存材料未能确认差异原因。原回执位于 `tmp/docs-artifacts/task_6da3ef43/`，复用核对见独立 QA 的 `audit.json`。

两项旧瓦片探针在固定候选的隔离目录中以 Windows 无窗口进程重新执行。旧档解码和 GPU 保序实现在历史候选 `3164882` 之后已有变更，本批采用以下实测结果。

| 待测项 | 固定候选命令 | 退出码与结果 | 状态 |
| --- | --- | --- | --- |
| ARC-01 旧档迁移 | `cargo test --locked --offline -p me-scene --lib format:: --message-format=short -- --nocapture` | `0`，61 通过、0 失败。冻结 v6、v7 及 `MSCENE08` 迁移用例实际执行，无 GPU 依赖。 | 已补验通过，销项。 |
| GPU-01 保序与缓存复用 | `cargo test --locked --offline -p me-gpu --test ordered_quad cached_quads_keep_gpu_page_order_and_reuse_in_flight_uploads --message-format=short -- --exact --nocapture` | `0`，1 通过、0 失败。AMD Radeon RX 6800 XT／Vulkan 上，两组 A→B→A 绑定页顺序正确，各 13 个像素断言通过，缓存重画第二次上传为 0。 | 已补验通过，销项。 |

隔离导出初次缺少插件，两条命令在测试前退出 `101`。补齐插件后 ARC-01 有 14 项因缺少资产夹具失败，退出 `101`。补齐同一候选的夹具后重跑通过。逐命令退出码、初次失败及最终实测证据位于 `tmp/docs-artifacts/task_e99c8f91-20261201-011849/`，见 `receipt.md`、`audit.json`、`candidate.json`、`steps.jsonl`、`result.json`、`ARC-01-final.log` 和 `GPU-01-retry.log`。

**仍待原生验证。** Fitter、RuleTile 和粒子的物理键鼠与手柄、跨窗捕获／焦点与 Alt+Tab、最小化恢复、混合 DPI、系统中文 IME、人工桌面视觉及其他 GPU／后端沿现有队列跟踪。本次补验对这些场景的覆盖为 0。

### Canvas 内容自适应、滚动反馈与桌面／多适配器走查回执（`task_f53dccd6`）

以 [Fitter 界面交互规格](designs/canvas-content-fit-ue.md) 与 [自动布局界面规格](designs/canvas-auto-layout-ue.md) 为基准核对 `3d4b9c6..HEAD`，确认 `crates/me-ui/src/auto_layout.rs`、`crates/me-ui-bridge/src/canvas_{content_fit,fit_scroll}.rs`、`crates/me-editor/src/{canvas_content_fit_ui.rs,canvas_layout_ui*,canvas_layout_actions/content_fit.rs,rect_tool_layout*,canvas_clip_gizmos.rs,headless_canvas/content_fit*}`、`assets/canvas-content-fit/` 与 `scripts/verify-canvas-content-fit.py` 差异为 `0`，复用固定候选 `f1f34447eedcde60f93beb1209cf059deda66909`（`me-editor.exe` SHA-256 `8e21dfe83bda5f9a99947a90dee3da3f8f08281c3d745f514dc230629a305674`、`me-player.exe` SHA-256 `e521658a05b130cdb4c97475496142908810dffbaab53f2c3682c29e71228ca2`，`AMD Radeon RX 6800 XT` / `Vulkan`）的 20 项双端实测证据与源码完成走查：

- **Inspector、双端矩形、滚动钳制、命中与可见反馈核对（`F1 ~ F11` 全部通过，阻塞缺陷 `0`）**：
  - **挂载、逐轴控制权与 Scene 手柄（`F1 ~ F2`）**：`Btn_ScrollSetupAutoContent` 单笔事务配齐顶对齐水平拉伸、`Vertical` 组与 `ContentSizeFitter(Unconstrained, PreferredSize)`，`Add2D_ContentSizeFitter` 置灰提示 `"Already added"`，`Ctrl+Z / Ctrl+Y` 单步往返；Hierarchy 微章准确区分 `"Fit:H/V/HV"`、`"VBox·Fit"` 与冲突 `"⚠ Fit"`。`Content` 的 X 轴保持可编辑 `✎`、Y 轴锁定为 `#38BDF8` 青蓝只读 `"📐 250 px"` 并保留 `"Authored Size preserved: W 0, H 300"`，`StoryText` 双轴锁定为琥珀 `"🔗"`；Scene `RectTool` 隐藏受控轴缩放柄，绘制 `6×6 px` `scene_view::fit_locked` 菱形与 `scene_view::fit_arrow` 生长箭头（均显式 `corner_radius == 0.0` 且装饰子节点含 `"::"`）及琥珀点划溢出引导 `"▼ Fit H: 250 px (Δy: +90 px)"`。
  - **同源换行、同帧滚动钳制与双端像素／命中同步（`F3 ~ F6`）**：短文（`320×240`）、长文（`320×240`）与窄视口（`200×240`）下 `UiTextIntrinsicSummary` 与可见字形带一致折为 `1 / 2 / 4` 行，`StoryText` 为 `[30,60,260,20] / [30,60,260,40] / [30,60,140,80]`，`Content` 高 `250 / 270 / 310 px`；窄视口底边硬裁剪于 `y = 210`（`(100,209)` 红色、`(100,210)` 黑色、`(100,220)` 点击 `None`），视口缩放保持 `scene_dirty == false`。顶部驻留时增删 `Item_3`（`Content` 高 `270 ↔ 340`）保持 `offset == 0`、`Item_0 = [30,110,260,60]` 零跳屏。滚到底（`offset = 110`）部分缩短禁用 `Item_2` **同一帧**将 `offset` 硬钳制为 `40`（`Content = [20,10,280,200]`），`(160,170)` 由蓝色 `Item_2` 切换为绿色 `Item_1` 并当帧命中；缩至小于视口（`Content = [20,50,280,110] <= 160`）**同一帧**将 `offset` 归零为 `0`（`Input_ScrollNormY` 显示 `"1.00 (Top Pinned · Δy = 0)"`、Scene 显示 `"✓ Fits in Viewport (Δy: 0)"`），`(160,120)` 命中红色 `Item_0`、腾空区 `(160,170)` 黑色无命中；7 组 Editor／Player 对比抓帧均为 **`0 differing RGB pixels`**。
  - **冲突／环路诊断修复、`200 px` 窄栏与撤销／烘焙恢复（`F7 ~ F11`）**：`LayoutAxisConflict`（父组胜出）、`LayoutCycleDetected`（拉伸子项确定性回退 `30 px` 零振荡）与 `UnsupportedCanvasRootFitter`（Overlay 保持 `[320,240]`，切 `World Space` 合法自适应为 `[200,80]`）均按帧去重单条 `WARN`，父子双向跳转与单事务修复（`Set Vertical Unconstrained`、`Convert Child to Fixed Anchor`）均支持 `Ctrl+Z` 回退。停用／移除组件当帧恢复作者高度 `300 px`；固定锚点（`size_delta.y: 300 → 270 → 300`）与纵向拉伸锚点（`140 → 110 → 140`）执行 `FitterMenu_Bake` 均保持屏幕矩形零跳变并支持单次 `Ctrl+Z` 原子回退；`Play / Stop` 100% 还原文本、激活态、滚动 `[0,1]`、作者框、选中项、脏标与撤销栈。`880×640` 下 `InspectorBody` 实测拖至 `200.0 px`，下拉标题上移、摘要与诊断按 `::line_<k>` 折行无越界、双修复按钮等宽纵向堆叠且自动滚露可点，保存重开 `.meta` 字节零变化。
- **独立桌面会话与多适配器接续检查登记（接续 `task_8c1287fb`，`DESK-CF-01 ~ DESK-CF-04`）**：
  - **环境与源码核查**：`qwinsta` 确认当前主机仅含 `Session 0 (services)` 与唯一活动控制台 `Session 1 (>console Administrator)`，无独立第二桌面会话；`Win32_VideoController` 检出主独显 `AMD Radeon RX 6800 XT (32.0.21045.29003)`、核显 `Intel(R) Graphics (32.0.101.9175)` 与虚拟屏 `OrayIddDriver`。记录 2 项 P3 非阻塞代码观察：① `controls.rs:135` `handle_window_focus_lost` 已清理数值框与画笔拖拽，但未同步清空 `ActiveDrag::DockSplit / Rect`；② `me-gpu/src/device.rs:58-105` `new_without_display_handle()` 未调用 `.with_env()`，无头运行固定选取 `HighPerformance` 独显，核显与有窗口 `DX12` 需在桌面会话绑定验证。
  - **独立桌面会话待执行步骤与状态**（复现入口：`.\scripts\run-editor.bat --project . --scene assets/canvas-content-fit/scenes/Main.mscene.ron` 及 `cargo run --locked -p me-player -- --project . --scene assets/canvas-content-fit/scenes/Main.mscene.ron --width 320 --height 240`；完整逐步矩阵与证据索引见 `tmp/docs-artifacts/testing-batches/canvas-content-fit/task_f53dccd6-walkthrough-receipt.md`）：
    1. `DESK-CF-01`（**待独立桌面会话验证** · 接续 `task_8c1287fb` 真实窗口缩放与分割条物理拖拽）：物理鼠标拖拽 OS 窗框在 `1600×900 ↔ 1024×720 ↔ 880×640` 往返缩放，长按拖拽 `DockSplit_*` 将 `Inspector` 压至 `200 px`、`Scene` 压至 `110 px / 72 px`，并测试拖栏中途 `Alt+Tab` 切窗松键无残留拖拽态。
    2. `DESK-CF-02`（**待独立桌面会话验证** · 接续 `task_8c1287fb` 跨屏高 DPI 热迁移）：在 `100%` 与 `125% / 150% / 200%` 显示器间拖移 Editor 与 Player 窗口，核验字形同源折行、`y = 210` 硬裁剪边界与 `(160,170)` 点击／滚轮命中零偏移。
    3. `DESK-CF-03`（**待独立桌面会话验证** · 原生中文 IME 与窄栏输入）：在 `880×640`（`200 px` 窄栏）下使用微软拼音向 `UiText` 输入多行中文触发动态增高，再于 Play 滚到底后删减文本确认候选窗跟随与当帧贴底／归零。
    4. `DESK-CF-04`（**待独立桌面会话验证** · 接续 `task_8c1287fb` 其他图形适配器一致性）：在 Windows「系统 > 屏幕 > 图形」将 `me-editor.exe / me-player.exe` 设为节能核显 `Intel(R) Graphics` 并检查有窗口 `DX12` 交换链日志（`backend=Dx12`），重跑 `python scripts/verify-canvas-content-fit.py` 确认 20 项断言与 `6×6 px` 锁定菱形渲染一致。此项为走查回执登记，不新增功能任务批次计数。

### Canvas 焦点导航、邻接可视化与输入切换走查回执（`task_c114223b`）

以 [焦点导航 UE 规格](designs/canvas-focus-navigation-ue.md)（`f144555`）与 [遮罩滚动文本 UE 规格](designs/canvas-mask-scroll-input-ue.md) 为基准核对 `d888b62..HEAD`，确认 `crates/me-editor/src/{canvas_nav_ui.rs,canvas_nav_gizmos.rs,headless_canvas/focus_nav.rs}`、`crates/me-ui-bridge/src/{canvas_focus.rs,canvas_nav_input.rs}`、`crates/me-player/src/native_canvas.rs`、`assets/canvas-focus-navigation/` 与 `scripts/check-canvas-focus.py` 差异为 `0`（`canvas_nav_actions.rs`、`game_nav_bridge.rs` 与 `crates/me-player/src/canvas.rs` 仅增量兼容后续标准控件），复用固定候选 `d888b6244b7a0cffe317ec3dd47013f7b60f0dfe`（实现提交 `7693682`，Editor SHA-256 `b6960588461366a135f2828079191439a7a52b27d47935f36ab7d805aac8f547` / 批次 9 隔离构建 `dd2cce35ae95cf98a8cdd89baf6778c928feb8a57728b8698c8cb06475520755`，Player SHA-256 `a23dfc56e10fb5fede1ed03f95355a6a9d01a5962ad8d253069a9e1e661f4be9` / `d97cecc6f034a0db0f6dbba2289f24b9565ecfb3a9432991f373a9b148930e35`，`AMD Radeon RX 6800 XT` / `Vulkan`）的双端证据与降采样首末帧图像完成走查：

- **Inspector、Scene 2D 流向、`200 px` 窄栏与双端 51 步反馈核对（`FN-01 ~ FN-14` 后台全通过，阻塞缺陷 `0`）**：
  - **配置面板、三通道拾取、Scene 流向与删除重连（`FN-01 ~ FN-06`、`FN-12 ~ FN-13`）**：5 个新增模块均 `<= 340` 行、子标签含 `"::"` 冒泡，光标（`2.0 px`）、IME 下划线（`1.5 px`）、品红捕获框与 `scene_view::nav_stroke` 均显式 `corner_radius == 0.0`。`Fold_Canvas` 默认焦点与 `CanvasFocusDiagBanner`、`Fold_UiButton` 冰蓝焦点色 `[0.88,0.94,1.0,1.0]` 单事务调色、`Fold_UiNavigation` 五模式切换无损保留 `wrap_around` 与四向槽均符合规范。`16` 项分页下拉、Hierarchy 拖放绿／红框校验与 `[⌖]` Scene 2D 十字准星点选（支持跨画布及 `Esc`／右键无损取消）全部通过；Scene 2D 准确绘制 `◆ 1st`、自动／环绕虚线、双向 `±3.5 px` 偏置翠绿箭头、`Missing` `22 px` 红断链及 `Unassigned` 琥珀 T 型止挡（P3 观察：指向存活但当前禁用／`Nav:None` 目标时同绘琥珀止挡，具体原因由 `UiNavDiagBanner` 文本区分），且 `Game` 渲染目标零辅助线渗入。`200 px` 极窄栏下数值框 `>= 64 px`、拾取框 `>= 140 px`、`[⌖]` 恒 `24×24 px`、`SceneNavFlowBtn` 缩为 `22×22 px`；删除被引用实体原子降级 `Missing(id)` 并亮 `!First / !Nav` 微章，单次 `Ctrl+Z` 恢复实体并自动重连，`Play -> 51 步 -> Stop` 文档、脏标与撤销栈 `100%` 还原。
  - **双端 `LegacyWake (L0..L3)` 与 `Main (S0..S46)` 逐步可见反馈（`FN-07 ~ FN-11`、`FN-14`）**：双端共 `102` 步检查及 Editor `51` 项／Player `49` 项细粒度断言全通过，四组首末帧跨端像素差为 `0`，`LegacyWake L0` 与导航前 `96f9ca6` Player 像素差为 `0`。降采样图像与日志确认：`S0` `Start_Btn` 呈冰蓝 `Focused`；`S3` 对称同分按 `x_min = 120 < 320` 决胜；`S6..S12` 合成摇杆 `[0.35,0.50)` 迟滞不双跳、满 `400 ms` 跨组连发；`S13..S15` `Explicit` 空槽锁死、缺失槽仅报 `1` 条 `NavMissing`；`S16..S20` 长按保 `Pressed` 松手触发 `1` 次点击且忽略并发 `South`；`S22` `Volatile_Btn` 自禁用变暗 `Disabled` 并同帧恢复至 `FallbackSibling_Btn`；`S25` 滚轮裁空 `ScrollItem_0` 同帧恢复至露出的 `ScrollItem_Hidden`；`S28..S41` `Nickname_Input` 准确切换无光标 `Selected`、`2 px` 光标 `Editing` 与 `1.5 px` 青下划线 `Composing`，按 `8 char` 截断 `"Her张三丰李o"`，第 1/2 级 `Esc` 保持 `EditorGameCaptured == true` 并回滚至 `"Hero"`，第 3 级 `Esc` 释放捕获；`S42` `Start_Btn (Hovered)` 与 `Nickname_Input (Focused)` 双态并存；`S45..S46` `960×540` 缩放命中 `Apply_Btn`（累计 `5` 点击、`3` 值变更、`1` 提交、`1` 缺失诊断）。
- **物理手柄硬件盘点与独立桌面待测登记（接续 `task_c06066ed`，`IME-01 ~ IME-05` & `PAD-01 ~ PAD-03` & `DESK-FN-01`）**：
  - **硬件与会话盘点**：`Get-PnpDevice -PresentOnly` 核实本机未接入物理 Xbox XInput（`VID_045E / IG_`）或 Sony DualSense（`VID_054C`）手柄（仅含远程虚拟 `Oray Virtual Game Controller`），真机手柄实测覆盖为 `0` 台；`qwinsta` 确认仅存在 `Session 0 (services)` 与唯一活动控制台 `Session 1 (>console Administrator)`，无独立第二桌面会话。复用 `d888b62` 已通过的离屏 `logical_candidate_area` 三档 DPI 换算、合成 IME 会话隔离与 Editor 9 组／Player 4 组旧控件证据。
  - **独立桌面会话与真机外设复现队列**（复现入口：`.\scripts\run-editor.bat --project . --scene assets/canvas-focus-navigation/scenes/Main.mscene.ron`、`.\scripts\run-editor.bat --project . --scene assets/canvas-mask-scroll-input/scenes/Main.mscene.ron` 及 `cargo run --locked -p me-player -- --project . --scene assets/canvas-focus-navigation/scenes/Main.mscene.ron --width 1280 --height 720`；完整逐步矩阵见 `tmp/docs-artifacts/testing-batches/canvas-focus-navigation/task_c114223b-walkthrough-receipt.md`）：
    1. `IME-01 ~ IME-05`（**待独立桌面会话验证** · 接续 `task_c06066ed`）：在 `100% / 150% / 200%` 系统缩放、停靠 `Game` 面板与 `16:9 / 4:3` 黑边视口下呼出微软拼音，实测候选浮窗紧贴光标跟随、TSF 选词期硬件 `Enter / Esc / Tab / Arrow` 不二次穿透、空格选词 `8 char` 截断、点击外部按钮或 `HierarchySearchInput` 单次交接零串字，以及真实 `Alt+Tab` 切窗立即收起候选窗并释放捕获。
    2. `PAD-01 ~ PAD-03`（**待物理手柄真机验证**）：接入物理 Xbox 与 USB／蓝牙 DualSense 控制器，实测左摇杆上推 `+Y` 极性与 `IG_` 双句柄去重零双跳、按住摇杆连发或按住 `South`（`Pressed`）中途拔插断连同帧 `disconnect()` 零误点击，以及双手柄并存与 `< 0.35` 中心微漂移互不锁死。
    3. `DESK-FN-01`（**待独立桌面会话验证** · 接续 `task_c06066ed` 真实键鼠交互）：物理鼠标执行 Hierarchy 实体拖入 `UiNav*PickBtn`、`[⌖]` Scene 2D 跨画布点选及 `Editing` 态下真实硬件 `Shift+Space / Ctrl+Z / Delete` 隔离验证。此项为走查回执登记，不新增功能任务批次计数。

### 2D 粒子 Inspector、曲线编辑与 Scene 预览走查回执（`task_43aba43f`）

以 [2D 粒子 UE 规格](designs/particles-2d-ue.md) 为基准核对 `f3926be..HEAD`，确认 `crates/me-editor/src/*particle*`、`crates/me-render/src/*particle*` 与 `assets/particles-2d/` 差异为 `0`，复用固定集成候选 `f3926be88f7d7873ee95ac8537283ca3b4dd1511`（台账 `eca87eb`，Editor SHA-256 `768803c94e5eda4f0760df50ee96ddfe45155499d7cdd17b866a1026a68f114e`、Player SHA-256 `2afdeb8f1e5a77782b299454b08b908878b21838da55c841830f8fa4ba9e94dc`、CLI SHA-256 `153a7f59453b811d178a2f67e600e8571c4c4112fc9b115566b8ca8f8cd90e1b`）及批次 10 合并候选 `f1f3444`（`AMD Radeon RX 6800 XT` / `Vulkan`）的 8 项 Editor 离屏用例、16 组双端逐像素抓帧与 34 项粒子跨包单测证据完成走查：

- **创建、参数、曲线弹层、错误反馈、预览播控、窄栏与 Play／Stop 恢复核对（`P2D-01 ~ P2D-10` 后台全通过，阻塞缺陷 `0`）**：
  - **创建、字段校验与错误恢复（`P2D-01 ~ P2D-02`、`P2D-09`）**：`GameObject > 2D Object > Particle System 2D` 与 `Component / Add Component > Effects` 创建挂载、防重 `"Already added"`、`Particle2DReset` 与 `Particle2DRemove` 均为单笔可撤销事务；`Duration` 缩短致 Burst 越界、负 `Rate`、逆序 `Lifetime`、`NaN` 与 `Inner > Outer` 均在分组头标红 `CIRCLE_X` 并贴字段报具体原因（`Enter` 留焦、失焦回退零脏标）；非法场景参数停发并去重单条 `WARN`，`Repair Parameters` 整组件草稿一次 `Apply Repair` 原子恢复 `Ready`。缺图／缺切片标红 `Missing Sprite` 列出 `GUID · Path · Slice #id`（Player 启动预检按契约 `F0` 退出 `1`），图集缺页显示琥珀 `"Source Sprite fallback"` 走源图采样；`Mixed` 混排（红 TileAsset → 蓝 Alpha 粒子 → 绿 Sprite → 红 Additive 粒子）双端中心像素均为 `[188,188,137,255]`，`MSCENE14` Windows 包 `F1` 输出 `[0,188,0,64]`。
  - **曲线／渐变弹层与 Scene 独立预览播控（`P2D-03 ~ P2D-08`）**：`Size / Color over Lifetime` 弹层折线与棋盘格显式 `corner_radius == 0.0`（`block`），仅改草稿，`Apply` 单笔事务提交并重置旧预览至 `Ready`，多级 `Esc`（关拾色器 → 清字段草稿 → 撤关键点拖拽 → 关弹层）、`1..=32` 键边界与相邻键限位拖拽全部通过。Scene `Particle Preview` 在 `1/60 s` 与 `1/240 s` 下 `Pause` 零漂移、`Step` 精确单步（`Main` `F1/F2/F3` 存活 `2/3/3`、`F3 Dropped = 3`），Edit `Game` 零粒子泄漏；`Scrub F1 ↔ F3` 像素全等，并发请求代际淘汰、`F18000` 扩轴与 `18001` 越界提示、拖拽 `Esc` 还原均通过；进入全局 `Play` 冻结为 `Suspended` 并锁作者字段，`Stop` 后精确还原编辑场景、选中项、`scene_dirty`、`(1,1)` 撤销栈与局部 `Paused · F3` 粒子画面（`Playing` 恢复新墙钟续播零补跑）；16 组 320×180 双端画面 `different_pixels == 0`。
  - **`200 px` 窄栏与代码级 P3 观察（`P2D-10`）**：`< 260 px`（含 `200 px`）下 Inspector 自动将 `Min/Max`、`Inner/Outer`、`Burst Time/Count` 拆双行且 `right <= width + 0.5`；`202×280` 窄窗下曲线弹层 `Tab` 自动滚露且底部 `Cancel / Apply` 可达；Scene `< 260 px` 时预览条转为视口下方停靠行（`Docked`）零重叠。记录 1 项 P3 非阻塞样式观察：`crates/me-editor/src/particle_preview_ui.rs:215-222` 的 `ParticlePreviewTimeline::Range / Elapsed`（`height = 3.0 px`）未显式设 `corner_radius: 1.5 / 0.0`（继承默认 `6.0`），低进度窄段在 `SDF_UI_WGSL` 中会被圆角裁切（滑块 `Thumb` `7×10 px` 与帧数框正常显示交互，建议后续顺手补 `corner_radius: 1.5`）。
- **关联分工与独立桌面／多后端待测登记（`DESK-P2D-01 ~ DESK-P2D-04`）**：
  - 完整真实瓦片受光、遮挡与多块混排矩阵按分工交由 `task_6e002b77` 承接。`qwinsta` 核实本机仅含 `Session 0 (services)` 与唯一活动控制台 `Session 1 (>console Administrator)`，无独立第二桌面会话。
  - **独立桌面会话复现入口与待测项**（入口：`.\scripts\run-editor.bat --project . --scene assets/particles-2d/scenes/Main.mscene.ron` 及 `cargo run --locked -p me-player -- --project . --scene assets/particles-2d/scenes/Mixed.mscene.ron --width 640 --height 360`；完整逐步矩阵见 `tmp/docs-artifacts/testing-batches/particles-2d/task_43aba43f-walkthrough-receipt.md`）：
    1. `DESK-P2D-01`（**待独立桌面会话验证** · 真实鼠标拖拽与跨边界释放）：物理拖拽曲线关键点与 Scene 预览时间轴滑块越出面板／窗口边界松开，及按 `Esc` 取消恢复。
    2. `DESK-P2D-02`（**待独立桌面会话验证** · 最小化恢复与 `Alt+Tab` 失焦）：局部／全局粒子播放期间窗口最小化 `5 s` 恢复确认零墙钟爆炸补跑，拖拽中途 `Alt+Tab` 切窗触发 `window_unfocus` 暂停清理。
    3. `DESK-P2D-03`（**待独立桌面会话验证** · `150% / 200%` 高 DPI 与窄窗人工目视）：目视核查曲线棋盘格渐变、`23×23` Sprite 缩略图与窄窗停靠预览条清晰度。
    4. `DESK-P2D-04`（**待独立桌面会话验证** · 其他 GPU 后端一致性）：在 Windows 图形设置绑定核显 `Intel(R) Graphics` 并核对有窗口 `DX12` 后端，重跑 `python assets/particles-2d/verify.py` 验证线性空间 Alpha／Additive 保序混合一致性。此项为走查回执登记，不新增功能任务批次计数。

## v2 批次 11 · Canvas 双端标准控件（`task_3930978f`）

固定候选 `e1681701f4b4b318b7c3d3f0969069b6df765f98`，主线起点 `cf139b4`，集成提交 `6e4ba19`。按 `docs/designs/canvas-standard-controls.md` 和 `266ba95` 的 [标准控件 UE 规格](designs/canvas-standard-controls-ue.md) 交付。本项为一个功能，批次 11 累计 **1/3**，以下定向验证已完成。

- **运行与输入**。`crates/me-ui-bridge/src/canvas_{slider,toggle,dropdown,standard_controls,pointer,nav_input,draw}.rs` 由 Editor Game 与 Player 共用。Slider `6d08e6a` 已接入现有焦点、摇杆连发和 `ScrollRect`，派生框参与同一布局帧。Toggle 先提交互斥组，再按旧项关闭、新项开启顺序派发。Dropdown 浮层与裁剪、输入使用同一画布根投影，遮罩逃逸和 `Blocker` 防穿透在同一视图处理。`crates/me-script/src/canvas_controls.rs`、`crates/me-scene/src/script_host.rs` 接通 QuickJS 类型化读写、静默写入和受深度保护的通知。
- **编辑与归档**。`crates/me-editor/src/canvas_ops/standard_controls.rs` 和 `inspector_standard_controls.rs` 覆盖创建、五态编辑、绑定、自愈和联动撤销。`crates/me-scene/src/format/{binary,legacy/v15}.rs` 写 `MSCENE16`，保留 v2–v15 读取。用 `f1f3444` 原写入器生成 `crates/me-scene/tests/fixtures/fitter-particle-v15.bin`，证明 v15 Fitter 和 v14 继承的粒子作者值可迁移至 v16 并保存重开。旧版 RON Prefab 实例化、标准控件 Prefab 往返、引用删除与撤销重连通过。

| 验证入口 | 固定候选结果 |
| --- | --- |
| `cargo build --locked --offline -p me-editor -p me-player -p me-cli --message-format=short` | Windows dev 三端退出 `0`，二进制构建 ID 和 SHA-256 已登记 |
| `python scripts/check-canvas-standard-controls.py --editor target/debug/me-editor.exe --player target/debug/me-player.exe` | 退出 `0`，14 个子进程均退出 `0`，Editor 六组通过。`assets/canvas-standard-controls/` 双端各跑 720p、540p 的 33 步与 68 个输入帧。每轮 29 行事件逐字一致，Slider／Toggle／Dropdown／Button 回调 `8/4/2/1`。第 17、27 步遮罩逃逸与上翻像素通过，Player 非零／零尺寸重投影、收起和恢复点击通过。E06 Tab／Shift+Tab 按既有屏幕阅读顺序断言 |
| `python scripts/check-canvas-focus.py target/debug/me-editor.exe target/debug/me-player.exe <证据目录>` | 退出 `0`，旧夹具双端各 51 步通过，四组首末帧跨端像素差为 `0` |
| `python scripts/verify-canvas-content-fit.py target/debug/me-editor.exe target/debug/me-player.exe` | 退出 `0`，20 项通过，覆盖 Fitter、旧布局、按钮、矩形裁剪、滚动、文本焦点和捕获取消 |
| `cargo test --locked --offline -q -p me-scene -p me-ui -p me-ui-bridge -p me-script --lib -- --test-threads=1` | 退出 `0`，222 项通过，包含冻结归档、四向 Slider、互斥、浮层和真实 QuickJS 宿主的级联顺序 |
| `cargo test --locked --offline -q -p me-editor standard_ -- --test-threads=1` | 退出 `0`，9 项通过，覆盖创建、联动事务、绑定恢复和窄栏几何 |
| `cargo test --locked --offline -q -p me-cli --test particle_build -- --test-threads=1` | 退出 `0`，1 项通过，归档及粒子和 Dropdown 独立 Sprite／切片资源打包通过 |
| `python scripts/check-arch.py` 与 `npm run check:asset-meta` | 均退出 `0`，22 个 crate 检查通过，资产门禁 0 错。固定夹具 6 对资产侧车在回放脚本核对 |

**SC-01～SC-14 走查接续**。离屏自动化已覆盖 `SC-01～04` 的架构、菜单、保存与原子撤销，`SC-05～12` 的值域、焦点、合成键鼠／手柄、禁用、滚动和 E01～E10，`SC-13～14` 的 200 px 窄栏几何、相同事件序及 Pause／Stop 还原。剩余风险集中于真实桌面事件顺序和设备差异。待在独立 Windows 桌面会话按获批 UE 逐项查看，并实测 Xbox／DualSense 热插拔与摇杆微漂、`Alt+Tab`、跨屏 DPI、系统键盘连发和中文 IME。启动 `assets/canvas-standard-controls/scenes/Main.mscene.ron` 复现。

本地精简回执 `tmp/docs-artifacts/task_3930978f-receipt.json` 保存固定候选、构建哈希、命令退出码、逐步结果及旧路径回归摘要。临时工作树、构建和原始抓帧已回收。

### Canvas 标准控件创建、浮层与焦点交互走查回执（`task_860929de`）

以 `266ba95` 的 [标准控件 UE 规格](designs/canvas-standard-controls-ue.md) 为基线核对 `e168170..HEAD`，确认标准控件、焦点导航、指针路由、文本编辑、检视器、场景归档（`MSCENE16`）与 `assets/canvas-standard-controls/` 差异为 `0`；复用固定候选 `e1681701f4b4b318b7c3d3f0969069b6df765f98`（台账 `121270f`，批次 11 累计 `1/3`，`target/debug/me-editor.exe` SHA-256 `f7ce041dd7aa64db77fc842ef56baf31f2b7d3d0dc9fba485442fff63f23c6c9`、`target/debug/me-player.exe` SHA-256 `0af2e04fc50b07f9e5d2bd8712f59c0ee7589ff70f5e304ee6de93beb8ba0130`、`target/debug/me-cli.exe` SHA-256 `d317574d2863d1adfc421d04192527e33fb1c90ccf06bb9a0d2f25ac3ab439ee`，`AMD Radeon RX 6800 XT` / `Vulkan`）的自动化证据，并用同哈希 `me-player.exe`（零重编）定向重抓 `540p` 步 `0/16/17/26/27/33` 与 `720p` 步 `27` 画面完成走查：

- **`SC-01 ~ SC-14` 分项复验与旧控件交接核对（后台与重抓画面全通过，阻塞缺陷 `0`）**：
  - **架构、创建模板、联动单事务与自愈（`SC-01 ~ SC-04`）**：新增模块均 `<= 599` 行，子标签含 `"::"` 冒泡，`8 px` 浮层滚动条、`1 px` 分隔线与 `4 px` 检视器滑轨均显式 `corner_radius: 0.0`，33 步全程零瞬态 ECS 实体泄漏、零作者几何／颜色篡改。三处 `UI > Slider / Toggle / Dropdown` 创建模板及 `Add Component > UI` 防重 `"Already added"` 均记 `1` 笔事务；值域钳制 `Slider.value`、`ToggleGroup` 跨成员切换、`Dropdown` 选项增删钳制及标题刷新均单次 `Ctrl+Z` 原子往返；删除目标保留 `Missing(#id)`、亮琥珀 `!Slider / !Toggle / !Drop` 微章并展开自愈按钮，`InvalidToggleGroup` 去重仅报 `1` 次。
  - **五态视觉、拖拽分流、顶层浮层与窄栏／`Stop` 还原（`SC-05 ~ SC-14`）**：重抓画面确认禁用控件呈 `[0.55,0.55,0.58,0.65]` 降权灰并在步 `24, 26` 被点击清空／`Tab` 跳过；`Slider` 覆盖轨道直跳、`grab_offset`、正交 `ScrollRect` `6 px` 分流、`[5,5]` 零跨度琥珀告警、极值驻留不逃逸及 `+0.0` 归零；`Toggle` 长按防连发且 `ToggleGroup` 严格先提交双态再按旧关新开回调；`Empty_Dropdown` 显示 `"No Saves"`（`-1`）零展开；步 `17` `Masked_Dropdown` 完整跨出 `Header_Mask (Y=152)` 置顶且禁用项 `"Staff (Locked)"` 点选不收起、导航自动跨越；步 `27` `BottomOverflow_Dropdown` 自动 `Open(Above)` 并带 `8 px` 滚动条，滚轮模态消费钳制 `[0, 192]`、键盘 `ensure_item_visible` 推进至 `"Res_7"`（P3 观察：`540p` `0.75×` 下 `16 px` 浮层非像素对齐下划线笔画略细浅，`720p` `1.0×` 下锐利完整）；`Blocker` 独占防穿透（步 `22`）及 `E01 ~ E10` 全路径收起通过；`200 px` 窄栏下数值框 `>= 64 px`、槽位 `>= 120 px`、滑轨与选项卡片自动拆行零越界；双端双分辨率 `29` 行日志逐字同构，展开＋拖拽中途 `Pause / Stop` 后快照、撤销栈与 `scene_dirty == false` `100%` 还原。
  - **旧控件焦点迁移、文本捕获取消与键鼠交接**：标准控件与 `UiButton / UiInputField` 共享屏幕阅读序与 5 级 `LastFocusSnapshot` 失活恢复（旧焦点双端 `51` 步零像素差通过）；`UiInputField` 编辑／组字期点向标准控件或触发 `ScrollCapture` 立即置 `pointer_ended_edit = true` 执行 `blur()` 并以 `consumption.ime = true` 拦截同帧尾随 IME 串字（`content-fit / mask-input` `20` 项回归通过）；未按压移动仅改 `Hovered` 不夺焦，左键按下清空 `SubmitLatch`，`E05 Esc / East` 收起浮层且保留 Editor `game_input.captured == true`。
- **独立桌面会话与真机外设待测登记（`DESK-SC-01 ~ DESK-SC-04`）**：
  - `qwinsta` 确认当前仅有 `Session 0` 与唯一活动控制台 `Session 1`，`Get-PnpDevice` 确认物理 Xbox／DualSense 手柄覆盖为 `0` 台。重抓画面与完整逐项矩阵存放在 `tmp/docs-artifacts/testing-batches/canvas-standard-controls/task_860929de-walkthrough-receipt.md`（入口：`.\scripts\run-editor.bat --project . --scene assets/canvas-standard-controls/scenes/Main.mscene.ron`）：
    1. `DESK-SC-01`（**待物理手柄真机验证**）：接入物理 Xbox／DualSense 实测滑块步进与下拉展开期间手柄热插拔及 `< 0.35` 中心摇杆微漂移。
    2. `DESK-SC-02`（**待独立桌面会话验证**）：有窗口展开 `DropdownPopup` 或拖拽 `Slider` 期间执行真实 `Alt+Tab` 切窗及跨 `100% <-> 150% / 200%` DPI 屏幕拖窗收起／重投影与捕获释放。
    3. `DESK-SC-03`（**待独立桌面会话验证**）：实测 Windows 原生键盘 Typematic 连发速率在 `Slider` 步进、`Toggle` 单次上升沿防连发与 `Dropdown` 滚动下的体感。
    4. `DESK-SC-04`（**待独立桌面会话验证**）：同画布开启 `UiInputField` 微软拼音候选浮窗组字时，直接点击展开 `Dropdown` 或拖拽 `Slider` 验证候选窗同帧收起且零串字。此项为走查回执登记，不新增批次 11 功能计数（维持 `1/3`）。

### Light2D、ShadowCaster2D 与 Scene 预览隔离走查回执（`task_f37d6a31`）

以 [2D 光照 UE 规格](designs/lighting-2d-ue.md) 为基线，结合首轮 Release 候选 `965faf9f5996e8d9b05f36fd68a26dbf6afd5855`（台账 `4b1d2a4`，Editor SHA-256 `f13da68c...204b`、Player SHA-256 `6411043f...ebfd`、CLI SHA-256 `328d62c5...e247`）与批次 9 Editor 修复候选 `5f0bf9932e497beabb50dd2441634f8f3a548944`（台账 `598cc44`，Editor SHA-256 `376d401aab042b9df34552b0de01d743713777b55548777305e1d7d11decadf5`，`AMD Radeon RX 6800 XT` / `Vulkan`）完成走查；核对 `5f0bf99..HEAD` 在 `me-base / me-gpu / me-render / me-scene / me-editor` 与 `assets/lighting-2d-mvp/` 差异为 `0`：

- **Scene 预览切换与 Game 隔离、Sprite 受光及遮挡形状像素核对（`L2D-01 ~ L2D-12` 全通过，阻塞缺陷 `0`）**：
  - **Scene `[☀ 2D Light]` 预览开关与 Game 输出隔离（`L2D-07`）**：修复候选 `5f0bf99` 在首帧前经真实 `Game` 渲染建立 `320×180` 参考尺寸，`22/22` 项隔离断言与三张实抓帧（`preview-scene-{on,off,restored}.png`）确认：点击 `Btn_SceneToggle2dLighting` 关闭预览时，仅 `Scene` 切为 `1×1×1` 白贴图直通并变化 **`9,363` 个像素**（`(60,40)` `[137,137,137,255] -> [255,255,255,255]`，原全黑 `FgExcludedBadge` 清晰显露），再次点击开启后与初始 `Scene` 差异为 **`0` 像素**；两次切换前后 **`Game` 视口均为 `0` 差异像素**（中心恒为 `[137,137,137,255]`），三帧场景快照 BLAKE3（`ecfad880...aa92fe`）一致、`scene_dirty == false`、`Undo/Redo == (0, 0)`。
  - **Sprite 受光、五层过滤、零光直通与像素相机（`L2D-03 ~ L2D-05`、`L2D-09`）**：双端 6 变体 × 10 采样点逐点吻合——`Main` 下 `Background (96,42)` 受全局光为 `(137,137,137)`、`Gameplay (96,90)` 叠加点光为 `(255,255,255)`、未勾选 `Foreground (72,82)` 为 `(0,0,0)`、显式 `Unlit (256,42)` 恒为 `(255,0,255)`；全关光源 `AllLightsOff` 触发零光直通恢复 `(255,255,255)` 且 Frame Debugger `lightmap_2d` Pass 为 `0`；`DarkCanvas`（`intensity == 0`）下三种模式 Canvas（红／蓝／绿）与 `MISSING_SPRITE` 保持 `Unlit` 标准色；烘焙图集 `CutoutBadge` 外圈 `(90,124)` 保 `(0,0,0)` 零溢色，`PixelPerfect` `1280×720` 每个 `4×4` 像素块逐字节恒等、`1024×768` `3×` 黑边严格纯黑。手写未知层名（`"Gmaeplay"`）记 `0` 位并由 `Btn_Light2dCleanLayers` 单事务清理。
  - **遮挡形状、异常自愈、撤销重开与 `200 px` 窄栏（`L2D-01 ~ L2D-02`、`L2D-06`、`L2D-08`、`L2D-10 ~ L2D-12`）**：`Rect`（`WallCaster` `Self Shadows` 关 `(255,0,0)`／开 `(137,0,0)`，移走后 `(160,90)` 恢复 `(255,255,255)`）、`SpriteBounds`（自适应 `Simple/Sliced/Tiled`，缺精灵时安全跳过并提示切回 `Rect`）、`Polygon`（合法凸／凹环与 `Rect` `57,600` 像素全等；自相交蝴蝶结安全停用并绘红虚线＋交点 `CIRCLE_X`，`Btn_Shadow2dResetBox` 单事务恢复本影 `137`；含 3D 倾角时支持 `Btn_Shadow2dFlatten`）及跨块 `TilemapSolidCells`（接缝 `(159,70)/(160,70)` 连续 `137` 零漏光）全部通过。全部模块 `<= 483` 行、子标签含 `"::"`、细手柄与滑轨显式 `corner_radius: 0.0`；手柄拖拽 `Esc` 无损回退、删实体 `Ctrl+Z`、保存重开保 `.meta` GUID、`Play -> Pause -> Stop` 还原及 `880×640`／`200 px` 窄栏（`< 230 px` 收敛为 `Drop_Light2dLayers`）全部通过。
- **原生操作覆盖与独立桌面待测登记（`DESK-L2D-01 ~ DESK-L2D-03`）**：
  - 后台已在真实 `Vulkan` GPU 表面经 `EditorInputController` 跑通坐标点击、快捷键与合成拖拽；`qwinsta` 确认当前仅有唯一活动控制台 `Session 1`。完整证据索引见 `tmp/docs-artifacts/testing-batches/lighting-2d/task_f37d6a31-walkthrough-receipt.md`（入口：`.\scripts\run-editor.bat --project . --scene assets/lighting-2d-mvp/scenes/Main.mscene.ron`）：
    1. `DESK-L2D-01`（**待独立桌面会话验证**）：物理鼠标在 Scene 2D 连续拖拽点光内外径手柄、`Rect` 手柄及 `Polygon` 边中点 `[+]` 插点／`Ctrl+Click` 删点／越界松手单事务合并。
    2. `DESK-L2D-02`（**待独立桌面会话验证**）：有窗口目视核查 `Lighting` 面板 `2D Lights & Shadow Summary` 实时调光、暗光场景切换 `[☀ 2D Light]` 及 `150% / 200%` 高 DPI 下切线虚线与 Tooltip 清晰度。
    3. `DESK-L2D-03`（**待独立桌面会话验证**）：在核显 `Intel(R) Graphics` 与有窗口 `DX12` 后端下复核 `Rgba16Float` 光图与 `Depth24PlusStencil8` 模板硬阴影一致性。此项为走查回执登记，不新增功能批次计数。

## v2 批次 11 · 瓦片与粒子 2D 受光和遮挡（`task_6e002b77`）

固定 Release 候选 `86e2d6f3c031b27c527c7f6d133918118d719fc3`，包含批次 9 光照隔离修复 `5f0bf99` 与标准控件基线 `e168170`，本地合入提交为 `dec982b4`。实现来源为 `6f035a8`、`7e45f8a`、`ef8b4b8`、`9edcd11` 和 `261a593`，本任务计入批次 11，累计 **2/3**。

- **共享绘制**。粒子通过 `World2dDraw` 显式携带发射器受光设置，按既有排序层和层内顺序与 Tilemap、Sprite 混排。同一实体上的瓦片和粒子各自保留受光设置。Alpha 和 Additive 在线性空间采样光图，沿用 Tilemap SolidCell 跨块轮廓。Inspector 的 Rendering 提供 `Light Mode` 及单步撤销／重做，Scene 独立预览响应本视口开关。
- **归档**。场景写入 `MSCENE17`，读取 v2～v16。冻结 v16 标准控件与 v15 Fitter 布局，v14～v16 旧粒子默认 `Unlit`。`crates/me-scene/tests/fixtures/particle-lighting-v16.bin` 由共享基线 `917240f` 的写入器生成，合并标准控件场景、v15 Fitter 粒子和真实 TilemapSeam 记录，SHA-256 为 `4b2341f483a8edb20ff7a368e50fbe20358c6b2f45e957551d5acafc7ae3f543`。以作者 ID 比较冻结归档、场景／Prefab 往返和绑定。Windows 打包检查兼顾显式 Lit、新档启动及旧档原字节保留。
- **变更路径**。运行入口为 `crates/me-render/src/{frame_2d,particle_2d_frame,tilemap/pass}.rs` 和 `crates/me-vfx/src/config.rs`，编辑接线在 `crates/me-editor/src/{inspector_particle_2d*,particle_preview_scene,canvas_preview}.rs`，存档迁移在 `crates/me-scene/src/format/{binary,legacy/v14,legacy/v15,legacy/v16}.rs`，打包检验为 `crates/me-cli/tests/particle_build.rs`。双端夹具在 `assets/particles-2d/scenes/`，脚本为 `assets/particles-2d/verify-lighting-matrix.py`。

| 验证入口 | 实测结果 |
| --- | --- |
| `MENGINE_BUILD_ID=<固定候选 SHA>`，`cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=short` | 三程序退出 0，嵌入的构建 ID 与候选一致 |
| `python assets/particles-2d/verify-lighting-matrix.py --editor target/release/me-editor.exe --player target/release/me-player.exe` | AMD Radeon RX 6800 XT／Vulkan。矩阵 21 通过、0 失败，其中 Editor 7 组通过、双端 9 组整帧零差异、5 组保存重开零差异。两组混排重叠像素分别为 `[152,188,99,255]` 与 `[177,71,137,255]`。点光过滤、Alpha／Additive 目标 Alpha、跨块删格／撤销／关闭阴影均符合真值，轮廓版本为 5→6→7→7 |
| `target/release/me-editor.exe --nographics --verify-lighting-2d tmp/docs-artifacts/testing-batches/lighting-2d/<run>` | 16 通过、0 失败，批次 9 隔离 22/22。灯光关闭后 Scene 变化 9,363 像素，恢复后归零。矩阵的 Lit 粒子专项 Scene 变化 400 像素，恢复后归零。两组检查的 Game 各帧均零差异 |
| `python assets/particles-2d/verify.py --editor target/release/me-editor.exe --player target/release/me-player.exe` | 既有粒子 Editor 8 组通过，双端 16 帧逐像素一致。旧 Canvas 与 3D 校准入口通过 |
| `python scripts/check-canvas-standard-controls.py --editor target/release/me-editor.exe --player target/release/me-player.exe` | Editor 6 组通过，双端在 720p 和 540p 各完成 33 步，每轮 29 行事件一致，14 个子进程全部退出 0 |
| `target/release/me-editor.exe --nographics --verify-script-lifecycle tmp/docs-artifacts/testing-batches/task_6e002b77/<run>` | 6 组通过，组件和旧按钮各触发一次，旧 `MSCENE08` 与 RON 一致，旧 Canvas 点击和 Stop 恢复通过 |
| `cargo test --locked --offline --release -q -p me-scene --lib` | 106 通过，覆盖真实 v14、v15、v16 夹具、Lit Prefab／快照／二进制及旧 Tilemap 默认 Lit |
| `cargo test --locked --offline --release -q -p me-vfx -p me-render --lib particle`，`-p me-render --lib lighting_2d`，`-p me-editor particle`，`-p me-cli --test particle_build` | 粒子 9 项、共享光照 10 项、Editor 粒子 18 项和 Windows 打包 1 项全部通过。Cargo 入口合计 144 项通过、0 失败 |
| `git diff --check`、`python scripts/check-arch.py`、`npm run check:asset-meta` | 通过。矩阵额外核对四组新场景及其侧车 GUID |

Cargo 测试基于 `bc77e06` 的 Rust 源码，固定候选随后补齐了新 RON 夹具字段。实测命令、二进制哈希、轮廓与像素差异见 `tmp/docs-artifacts/testing-batches/task_6e002b77/` 下的 `binaries.json`、`matrix-summary.json`、`lighting-preview-isolation.json` 和 `exit-codes.json`。集中批次待 3/3 执行。原生窗口输入、最小化恢复、人工视觉走查与其他 GPU／后端仍在待测队列。

### 瓦片跨块遮挡与粒子受光配置复验回执（`task_5c2bba2e`）

基于固定 Release 候选 `86e2d6f3c031b27c527c7f6d133918118d719fc3`（含批次 9 光照隔离修复 `5f0bf99` 与标准控件基线 `e168170`，合入提交 `dec982b4`、台账 `54a4cc0`；Editor SHA-256 `2d4094b6...a9d`、Player SHA-256 `9c0d0e80...09f`、CLI SHA-256 `95cbe26f...924`，`AMD Radeon RX 6800 XT` / `Vulkan`）执行无窗口复验；核对 `86e2d6f..HEAD` 在 `crates/me-{render,vfx,editor,scene,cli}` 与 `assets/{particles-2d,lighting-2d-mvp}` 差异为 `0`，复用双端 `matrix-summary.json` 与 `lighting-preview-isolation.json` 实测证据，并以零源码差异本地 Release `me-editor.exe`（SHA-256 `3c768161...0df`）重抓 14 张离屏帧（`tmp/docs-artifacts/testing-batches/task_6e002b77/walkthrough-task_5c2bba2e/`）及跑通 `18/18` 项 Editor 粒子交互单测完成目视与可见反馈核验：

- **跨块轮廓、粒子受光混合、编辑反馈、Scene 隔离与保存重开复验（全通过，阻塞缺陷 `0`）**：
  - **瓦片跨块遮挡轮廓、删格撤销与阴影开关**：`SeamWall`（`entity = 8589934445`）跨块 `[-1, 0]` 格 `15` 与 `[0, 0]` 格 `0` 发布单一外环 `[[-1,0],[-1,1],[1,0],[1,1]]`（`cells = 2, revision = 5`），接缝 `(159,70)/(160,70)` 连续 `[137,137,137,255]` 零漏光；`PatchTileCells` 擦除右格 `(0,0)` 后外环缩至 `[-1..0]×[0..1]`（`cells = 1, revision = 6`），右本影 `(160,70)/(168,70)` 变亮 `[255,255,255,255]`（`15` 像素变亮）且左本影 `(152,70)/(159,70)` 保 `137`（`0` 差异）；单次 `Undo`（`"Erase right seam cell"`）恢复双块外环（`revision = 7`）并与初始 `TilemapSeam` 双端 `57,600` 像素 **`0` 差异**；关闭 `SeamTorch.shadows_enabled` 后轮廓维持 `revision = 7` 不变、接缝本影 `24` 像素提亮至 `255`。
  - **粒子 `Lit / Unlit`、`Alpha / Additive` 与共享队列混排**：`SeamParticles`（8 `Lit` + 2 `Unlit`，透明清屏 `[0,0,0,64]`）双端整帧 `0` 差异、13 个探针 `max_channel_delta = 0`——全亮 `[0,0,188,159]` / `[188,0,0,64]`，跨块本影与点光层过滤降为 `[0,0,99,159]` / `[99,0,0,64]`，全过滤层降为 `[0,0,0,159]` / `[0,0,0,64]`，同处本影锥内的 `Unlit` 保持 `[0,0,188,159]` / `[188,0,0,64]`，目标 Alpha 严格保持 `159` / `64`；`Mixed` 与省略字段 `MixedLegacyDefault` 整帧 `0` 差异（`[188,188,137,255]`），`MixedLit`（`[152,188,99,255]`）与 `MixedLitSwapped`（`[177,71,137,255]`）双端整帧 `0` 差异并精确反映 `World2dDraw` 绘制序。
  - **Inspector `Light Mode` 可见反馈、单步撤销重做与窄栏／Play 锁定**：`Particle2DFoldRendering` 下 `Particle2DLightMode_Lit` / `Particle2DLightMode_Unlit`（高 `24 px`，激活态 `pk::PINK` 描边 + `[0.290,0.110,0.169,1.0]` 底色）在 `200..300 px` 五档宽度同行零越界；选中 `Lit` 时在零激活光源下显示 `pk::MUTED` 直通提示、在受光为 0 的排序层下显示琥珀色 `pk::WARN` `"Sorting layer '<layer>' receives 0 light (renders pitch black)."`，切回 `Unlit` 自动隐藏；`Play` 期降级为只读 `Panel` 并提示锁定；`Unlit -> Lit` 记单笔 `"Edit Particle Light Mode"`（重复点击幂等），`Undo / Redo` 原子往返并即时同步 Scene 粒子预览 `light_mode`。
  - **Scene `[☀ 2D Light]` 预览开关恢复、Game 零差异与保存重开**：`MixedLit` 选中 `BlueAlpha` 步进至 `F1`，点击 `Btn_SceneToggle2dLighting` 关闭时 `Scene` 变化 **`400` 像素**、重开后恢复 **`0` 差异**，两次切换 **`Game` 均为 `0` 差异**（关联通用 2D 光照 `22/22` 项隔离：关闭时 `Scene` 变化 **`9,363` 像素**、重开 **`0` 差异**、`Game` **`0` 差异**，`scene_dirty == false`、`Undo/Redo == (0, 0)`）；`MixedLit`、`SeamParticles` 与三组接缝编辑态共 **5 组**保存重开后 `.meta` GUID 零改动，重开帧与保存前及 Player 均为 `57,600` 像素 **`0` 差异**，`MSCENE17` 兼容 v2～v16（旧粒子默认 `Unlit`）。
- **输入方式与独立桌面会话待测登记（`DESK-PL2D-01 ~ DESK-PL2D-04`）**：
  - 本轮经无窗口离屏入口（`--nographics --verify-particle-lighting-2d`、`--verify-lighting-2d`、Player `--headless-capture`）及 `EditorInputController` 合成点击／按键验证；`qwinsta` 核实当前仅有 `Session 0` 与唯一活动控制台 `Session 1`。完整回执与复现命令见 `tmp/docs-artifacts/testing-batches/task_6e002b77/task_5c2bba2e-walkthrough-receipt.md`（桌面入口：`.\scripts\run-editor.bat --project . --scene assets/particles-2d/scenes/SeamParticles.mscene.ron`）：
    1. `DESK-PL2D-01`（**待独立桌面会话验证**）：真实鼠标切换 `Particle2DLightMode_Lit / Unlit`、观察全过滤层琥珀告警显隐，按原生 `Ctrl+Z / Ctrl+Y` 与点击 `[☀ 2D Light]` 目视核对 Scene 局部粒子预览往返与 Game 隔离。
    2. `DESK-PL2D-02`（**待独立桌面会话验证**）：粒子预览播放期间用 Tile Palette 画笔／橡皮擦跨块边界 `(-1,0)|(0,0)` 连续涂擦 `Wall` 瓦片并撤销，目视确认粒子阴影锥实时伸缩且无接缝闪烁。
    3. `DESK-PL2D-03`（**待独立桌面会话验证**）：受光粒子预览播放期最小化窗口 `5 s` 恢复与 `Alt+Tab` 失焦，及 `150% / 200%` DPI、`200 px` 窄栏下 `Lit / Unlit` 按钮与告警折行目视清晰度。
    4. `DESK-PL2D-04`（**待独立桌面会话验证**）：在核显 `Intel(R) Graphics` 与有窗口 `DX12` 后端下重跑 `python assets/particles-2d/verify-lighting-matrix.py` 复核线性空间混合与模板硬阴影一致性。此项为复验回执登记，不新增功能批次计数（批次 11 维持 `2/3`）。

## v2 批次 11 · Hub 窄窗、诊断与重试（`task_e59a517d`）

**批次 11 正式计数 3/3，后台验证通过。** 共享父基线 `045fb06`，Hub 集成提交 `42c4575`，固定候选 `d9926fc836488532a15278a67c844a0eabe72804`。并入 `b1dfb1a`、`cc00902`、`985224a`、`31a3624` 的代码及自检入口依赖 `bc560aa`。`crates/me-hub/src/` 包含抽屉、路径和诊断、输入和菜单、重试、窗口及后台自检变更，单文件最高 495 行。标准目录 `assets/scenes/Main.mscene.ron` 和更深的场景均可沿祖先找到最近的工程清单。

| 验收 | 固定候选实测 |
| --- | --- |
| HP-01 | 680×560 和 640×480 故障抽屉、3 px 滚动条、底部控件命中及 Tab 自动滚入通过。 |
| HP-02 | 中文空格长路径保留末尾工程名，状态损坏、目标冲突、标准场景误选和启动失败四类诊断通过。 |
| HP-03 | 正反向焦点顺序、行 Enter 和 Shift+Enter、原生后台 Editor／Player 启动及预检状态通过。 |
| HP-04 | 改绑和重验后使用生效构建，覆盖场景只消费一次。只有 PID、角色、版本、构建、工程及场景一致的 Ready 才更新最近访问，错配保持原值，覆盖流程中的 `meproject.ron` 字节一致。 |
| HP-05 | 1260×900 物理像素对应 840×600 逻辑视口的 150% DPI 模拟。滚轮分区、悬停提示、行菜单返焦点与节点 ID 唯一性通过。 |
| HP-06 | H1～H10 及实际 CLI 退出码 0／3／4／5 均通过。 |
| HP-07 | Windows 会话 1 中通过 Hub `project open` 窗口模式分别启动 Editor、Player。两次退出 0，回执为匹配的 Ready，两个进程均观测到顶层窗口。文件对话框、无边框实拖及边缘缩放、跨屏动态 DPI 和系统中文 IME 待独立桌面验证。 |

严格 Clippy 在父基线退出 0，合入初轮新增 3 条诊断，修复后固定候选退出 0。`me-project`／`me-hub` 定向测试共 13 通过、0 失败。四程序 Windows Debug 编译通过，构建标识 `hub-polish-d9926fc83648`，验收前后 SHA-256 一致。架构检查及资产侧车门禁通过。后台自检 7 组断言通过，生成 29 张离屏截图和 15 份启动回执。

固定候选与 `86e2d6f` 的构建源码、依赖、资产及验证入口差异限定在 `crates/me-hub/`。粒子光照候选 `86e2d6f` 已覆盖标准控件双端回放、粒子与瓦片矩阵和归档。批次复用该候选的相关结果，本候选新增 Hub 验证，并保留前两项已登记的原生待测场景。

在固定候选上复现后台验证。先准备一个空的临时引擎目录 `$engine`，以四个构建产物的硬链接和清单作为一套安装。

```powershell
$env:MENGINE_BUILD_ID = 'hub-polish-d9926fc83648'
cargo clippy --locked --offline -p me-hub --all-targets --no-deps --message-format=short -- -D warnings
cargo test --locked --offline -q -p me-project -p me-hub
cargo build --locked --offline -p me-hub -p me-cli -p me-editor -p me-player --message-format=short
$engine = New-Item -ItemType Directory -Path 'tmp/docs-artifacts/testing-batches/native-hub-polish/repro-install'
foreach ($role in 'hub','cli','editor','player') {
    $exe = "me-$role.exe"
    New-Item -ItemType HardLink -Path (Join-Path $engine.FullName $exe) -Target (Resolve-Path "target/debug/$exe") | Out-Null
}
$identity = & "$($engine.FullName)/me-cli.exe" --engine-info
$identity -replace ',role:Cli\)$', ',editor:"me-editor.exe",cli:"me-cli.exe",player:Some("me-player.exe"))' | Set-Content "$($engine.FullName)/me-engine.ron" -Encoding utf8NoBOM
$env:ME_HUB_VERIFY_CANDIDATE = 'd9926fc836488532a15278a67c844a0eabe72804'
& "$($engine.FullName)/me-hub.exe" --verify-hub-ui --output-dir 'tmp/docs-artifacts/testing-batches/native-hub-polish/repro'
```

本地证据在 `tmp/docs-artifacts/testing-batches/native-hub-polish/task_e59a517d/`。`binaries.json` 记录四程序身份和哈希，`run-b07d0a180d97291a8c430e300b8f503d/hp-results.txt`、`launch-receipts.json`、`capture-index.json` 对应各组后台验收，`native-windowed-ready.json` 与 `native-{editor,player}-ready.ron` 对应窗口回执。临时安装和项目夹具已清理。后续桌面风险集中在系统输入、跨屏缩放和原生选择器。

### v2 批次 11 独立后台合并验收（`task_0148b98f`）

**正式计数 3/3，独立后台合并验收通过。** `task_e99c8f91` 核对共享分支至 `045fb06` 时为 **2/3**，已计入 Canvas 双端标准控件 `6e4ba19` 和瓦片与粒子 2D 受光和遮挡 `dec982b4`。从第二项合入至该基线仅有文档变更。随后 Hub 窄窗、诊断与重试 `42c4575` 计为第三项，三项和固定候选 `d9926fc836488532a15278a67c844a0eabe72804` 见正式台账提交 `ae98378`。独立 QA 核对至 `46310b1`，该核对点与固定候选仅有文档差异。

| 计入任务 | 提交 | 独立 QA 结论 |
| --- | --- | --- |
| Canvas 双端标准控件（`task_3930978f`） | `6e4ba19` | 复用 Release `86e2d6f` 的双端回放。Editor 6 组通过，720p／540p 双端各完成 33 步，每轮 29 行事件一致，14 个子进程全部退出 `0`。 |
| 瓦片与粒子 2D 受光和遮挡（`task_6e002b77`） | `dec982b4` | 复用 Release `86e2d6f` 实测。受光矩阵 21 通过、0 失败，2D 光照回归 16 通过、0 失败，Scene 隔离 22/22。 |
| Hub 窄窗、诊断与重试（`task_e59a517d`） | `42c4575` | 固定候选 `d9926fc` 无窗口补验。HP-01～HP-06 全通过，Hub 自检与严格 Clippy 均退出 `0`，定向 Rust 测试退出 `0`，13 通过、0 失败。 |

复用前核对 `86e2d6f` 到 `d9926fc` 的非文档差异仅涉及 `crates/me-hub/src/` 的 17 个文件。Cargo 清单与锁文件、标准控件场景、受光矩阵 11 对资产及侧车、验收脚本和双端 Release 构建身份均已核对。复用结果沿用原候选的 AMD Radeon RX 6800 XT／Vulkan 证据，见 `tmp/docs-artifacts/task_3930978f-receipt.json` 和 `tmp/docs-artifacts/testing-batches/task_6e002b77/` 下的 `standard-controls-exit-codes.json`、`matrix-summary.json` 和 `lighting-preview-isolation.json`。

Hub 使用 SHA-256 与原清单一致的四个程序，以隔离状态目录运行 `--verify-hub-ui`。HP-04 确认改绑或重验后按最新生效配置重试，单次场景覆盖只消费一次，只有匹配的 Ready 才更新最近访问。Player 子进程实测为 AMD Radeon RX 6800 XT／Vulkan。独立回执见 `tmp/docs-artifacts/task_0148b98f-20261201-014700/` 下的 `receipt.md`、`audit.json`、`hub-steps.jsonl`、`rust-steps.jsonl`、`hub-binaries.json` 和 `launch-receipts.json`。

HP-07 已核实 Editor／Player 窗口启动，两次退出 `0`，PID、角色、版本、构建、工程和场景均匹配 Ready，并观测到两个对应的顶层窗口。四项 Hub 原生交互继续在下方 HP-07 记录跟踪。标准控件与受光遮挡的物理键鼠／手柄、跨窗焦点、最小化恢复、真实混合 DPI、系统中文 IME、桌面视觉及其他 GPU／后端沿既有原生队列待测。

### Hub 四项交互整改视觉与交互复验回执（`task_280ffee2`）

以固定候选 `d9926fc836488532a15278a67c844a0eabe72804`（`MENGINE_BUILD_ID = hub-polish-d9926fc83648`，集成提交 `42c4575`，台账提交 `ae98378`）及获批界面规范 [native-hub-polish-ue.md](designs/native-hub-polish-ue.md)、[native-hub-project-launch-ue.md](designs/native-hub-project-launch-ue.md) 为基准执行实现后复验。核实 `d9926fc..HEAD` 在 `crates/me-{hub,project,cli}` 差异为 **`0`**，`crates/me-hub/src/` 共 21 个源文件（最高 `495` 行，`path_fmt.rs` `118` 行）且零 `me-ecs / me-app / serde_json` 依赖，`target/debug/me-{hub,cli,editor,player}.exe` SHA-256 与 `$proof/binaries.json`（`$proof = tmp/docs-artifacts/testing-batches/native-hub-polish/task_e59a517d`，`$run = $proof/run-b07d0a180d97291a8c430e300b8f503d`）逐字节一致（`84cea41a...dc19` / `1497cedd...0bad` / `adc83a3c...7176` / `bb7716f2...0a35`），直接复用匹配的 29 张离屏抓帧、15 份后台回执、2 份窗口回执与 `13/13` 定向单测并完成目视核验（阻塞缺陷 **`0`**）：

| 复验项 | 复验步骤 | 实际可见结果（含底部可达性与重试引擎核实） | 匹配证据路径 |
| --- | --- | --- | --- |
| **HUB-01**<br/>（`HP-01`）<br/>窄窗滚动与底部可达性 | 在中文空格深路径工程注入损坏场景触发 `SceneLoadFailed` 展开 `LaunchDiagnosticsCard`，注册 2 个同版构建展开 `HubProjEnginePickBtn`；在 `680×560` 与 `640×480`（单测含 `960×720 @ 1.5 DPI`）从 `detail_offset = 0` 连续向详情区滚轮至底，再重置为 `0` 用 `Tab / Shift+Tab` 聚焦底部按钮。 | 1) 抽屉高度自适应（`680×560` 为 `235.2 px`，`640×480` 为 `210.0 px`），顶部固定保留标题与主启动行，上方列表保留可视工程行；<br/>2) `offset = 0` 首屏完整展示 `LaunchDiagnosticsCard`、`Retry Launch` 与 `Open Logs`，右侧内沿绘制 `3.0 px` 直角轨道／比例滑块（`corner_radius = 0.0`），超高诊断卡自动在卡片内插入滚动停靠点确保恢复按钮可达；<br/>3) 废除 `.min(4)` 后滚至 `max_offset > 4`，`HubProjEnginePickBtn`、`HubProjectEngine_0..1`、`HubSceneOverridePickBtn`、`HubRevealBtn`、`HubRemoveRecordBtn` 依次完整露出且中心点可命中，最底行 `HubDetailActions` 满足 `bottom <= scroll.bottom - 4 * dpi`，滚出视口的旧按钮不拦截点击，诊断清除或收起菜单时 `detail_offset` 自动钳制；<br/>4) `Tab / Shift+Tab` 移至视口外控件（直至 `HubRemoveRecordBtn`）时自动滚入可视区并绘制 `1.5 px` `#F0507A` 焦点框。 | `$run/hp01-680x560-{top,bottom}.png`、`$run/hp01-640x480-{top,bottom}.png`、`$run/launch-receipts.json`（`hp01\...\b0a8def6...`）、`crates/me-hub/src/detail_scroll.rs` |
| **HUB-02**<br/>（`HP-02`）<br/>中文长路径与多行诊断 | 构造 `...\工程 工作区\超长层级一...\超长层级二...\已迁移 星海 2D 工程`：1) 损坏 `损坏 状态 目录\hub_projects.ron`；2) `680×560` 新建已存在 `新增 冲突 文件夹`；3) 导入误填 `assets\scenes\Main.mscene.ron`；4) 触发 `SceneLoadFailed`。 | 1) 全树 `Label` 与 `TextInput` 零 `\\?\` 扩展前缀泄漏（底层 `Catalog` 与子进程参数保持 canonical `PathBuf` 不变）；<br/>2) 列表行、详情根路径、常态预览及安装／扫描路径均首尾保留中间省略（`G:\work\...\已迁移 星海 2D 工程`），末尾工程名／文件名完整可见；<br/>3) 四类报错按像素宽度在空格、路径分隔符与 CJK 边界折为 `2..3` 行且无越界：`HubStateCorruptBanner` 保留 `2:21: Expected integer` 与 `hub_projects.ron`；`NewProjTargetPreview` 保留 `DestinationExists` 与末尾 `新增 冲突 文件夹`；`HubPathModal::error` 沿祖先识别标准 `assets/scenes/Main.mscene.ron` 所属工程根并提供 `Import Detected Root`；`LaunchDiagnosticsCard` 去重路径后分层展示错误码、中间省略路径与 `1:1-1:8` 解析原因。 | `$run/hp02-corrupt-wrapped.png`、`$run/hp02-modal-conflict-wrapped.png`、`$run/launch-receipts.json`（`hp02\...\4d7d726b...`）、`crates/me-hub/src/{path_fmt,diagnostics_view}.rs` |
| **HUB-03**<br/>（`HP-03` / `HP-04`）<br/>键盘主操作与重试实际引擎 | 1) 正反向 `Tab` 循环一圈，对 `ProjectMissing`、`VersionMismatch`、`StartupSceneMissing`、`Available` 行按 `Enter / Shift+Enter`；<br/>2) 用 `CLI Only` 执行 `Create & Open` 报 `EngineUnavailable` 后，在 `HubProjEnginePickBtn` 改绑完整引擎点 `HubRetryLaunch`；<br/>3) 坏默认场景后设单次覆盖 `"备用 中文场景.mscene.ron"` 点重试；<br/>4) `Installs` 页 `Re-verify All` 后点重试，另测错配 `Ready` 回执。 | 1) `HubMinimize / Maximize / Close` 固定排在 `Layout.focus` 队尾，`HubNewProjectBtn` 按一次 `Tab` 直达 `ProjRow_0`；行 `Enter` 与 `ProjQuick_<i>` 统一经 `trigger_project_primary` 分发（缺失弹 `Relocate`、无匹配跳 `Installs` 聚焦 `HubAddEngineBtn`、多同版构建展开聚焦 `HubProjEnginePickBtn`、缺场景弹 `Choose Startup Scene`、就绪行 `Enter` 开 `Editor` / `Shift+Enter` 开 `Player`、`Opening…` 防重入）；<br/>2) **重试实际使用引擎**：改绑引擎将选择写入 `catalog.entries[i].engine` 并置 `requests[root].engine = None`，卡片切青色 `"EngineUpdated · Ready to Retry"` 且 `Retry Launch` 高亮 `PINK`，点击后经 `install::select` 实际拉起新绑定引擎（多候选单测 `stdout.log == "Chosen Engine"` 证实不重放旧 `CLI Only` 亦不误选其他同版安装），`Ready` 后清除诊断卡并首次写入 `last_opened_at`；<br/>3) `Installs` 页新添或 `Re-verify All` 按失败 `role` 校验通过后置 `requests[root].engine = None`（校验未完提前点重试则入 `queued_retries` 待新快照落定后启动），实际使用已生效匹配引擎；<br/>4) 单次场景覆盖保持原绑定／显式引擎与角色不变，仅当次子进程消费 `"备用 中文场景.mscene.ron"` 后自动清空覆盖，`meproject.ron` `0` 字节改动；所有失败与 7 字段任一错配回执（`InvalidLaunchReceipt`）均不改动 `last_opened_at`。 | `$run/hp04-rebind-ready-to-retry.png`、`$run/hp04-retry-succeeded.png`、`$run/launch-receipts.json`（`hp03` 2 份、`hp04` 5 份）、`crates/me-hub/src/state/{retry,retry_tests}.rs` |
| **HUB-04**<br/>（`HP-05`）<br/>150% DPI、行菜单返焦与唯一 ID | 在 `1260×900 @ 1.5 DPI`（逻辑 `840×600`，`56 px` 图标侧栏）悬停侧栏／刷新／工程行读状态栏，在 10 构建展开的详情区测物理滚轮；展开 `ProjMenu_0 ("⋯")` 按 `Tab` 与 `Esc`，再点 `ProjMenuRemove_0`；遍历双安装／双扫描页节点名。 | 1) `150% DPI` 侧栏物理宽 `84 px`，悬停与聚焦在 `HubStatusBar` 准确回显导航计数或工程清洁全路径；详情区物理坐标滚轮独立驱动 `detail_offset` 往返且主列表 `offset == 0`；<br/>2) 点击 `ProjMenu_0` 在行下右对齐展开内联 `HubRowMenu`（`Run in Player` / `Reveal in Explorer` / 红字 `Remove Record…`），按 `Esc` 关闭菜单并将焦点归还 `ProjMenu_0`（`HubAddBtn` 与 `HubProjEnginePickBtn` 菜单同理返焦），点击 `Remove Record…` 才打开删除确认框；<br/>3) `Installs / Scans` 页 `HubInstall_{i}::*` 与 `HubScanRoot_{i}::*` 全树节点 ID 100% 唯一。 | `$run/hp05-dpi150-hover-and-menu.png`、`$run/launch-receipts.json`（`hp05\...\6ef1e5ab...`）、`crates/me-hub/src/{installs_view,detail_scroll}.rs` |
| **受影响 H1～H10 & CLI**<br/>（`HP-06`） | 在同一候选上完整回放 `H1`～`H10` 与 CLI `project open` 四组退出码。 | `H1` 损坏横幅折行与原文件备份重置、`H2` 中文模板创建与冲突目录多行红字阻断、`H3` 扫描导入去重与 `.mscene.ron` 工程根引导、`H4` 缺失行重定位、`H5` 多角色校验徽章（宽 `>= 110 px`）与唯一 ID、`H6` 双端 `Ready` 后置顶、`H7` 中文单次覆盖零改写与平铺回退、`H8` `SceneLoadFailed` 折行诊断与修复后 `Retry` 一次 `Ready`、`H9` `CLI Only` 下 `Create & Open` 保全脚手架并展示阻断诊断（注：未改绑且未点 `Refresh / Re-verify` 直接点 `Retry Launch` 时按规范 §2.3 重放原显式 `CLI Only` 请求，改绑、刷新或点 `Open in Editor` 即切至可用引擎，无阻塞缺陷）、`H10` 四档尺寸（`1120×720` / `840×600` / `680×560` / `640×480`）与 `150% DPI` 主界面及单双列弹窗／焦点陷阱／预编辑 `"候选"`，以及 CLI 退出码 `0 / 3 / 4 / 5` 全部通过。 | `$run/h1-{empty,corrupt}.png`、`$run/h2-*.png`、`$run/h3-*.png`、`$run/h4-relocated.png`、`$run/h5-install-roles.png`、`$run/h6-projects-ready.png`、`$run/h8-launch-failed.png`、`$run/h9-created-launch-blocked.png`、`$run/h10-*.png`（9 张）、`$run/hp-results.txt` |

- **原生桌面五项实际覆盖与独立桌面会话待测边界（`HP-07`）**：
  - `qwinsta` 核实当前主机仅有 `Session 0 (services)` 与唯一活动控制台 `Session 1 (console)`，显示器拓扑为单主屏 `\\.\DISPLAY1 (0,0,3840,2160)`；遵循“必要的窗口操作使用独立桌面会话”规范，不在活动 `Session 1` 抢占真实键鼠输入，五项原生能力实际覆盖分列如下：
    1. **原生窗口 `Ready`（已实测覆盖）**：在 Windows `Session 1` 通过 Hub `project open` 有窗口模式分别拉起 `"桌面 启动样例"` 的 `Editor`（`PID 74684`，顶层窗口 `HWND 23861960`，标题 `"MEngine"`）与 `Player`（`PID 67212`，顶层窗口 `HWND 22220292`，标题 `"MEngine v2 Player"`），均返回 7 字段全匹配的 `Ready` 回执且 `hubExit == 0`（证据：`$proof/native-windowed-ready.json`、`$proof/native-{editor,player}-ready.ron`）；Hub 自身无边框顶层窗口（`1680×1080`，`HWND 18163654`）已在 `$proof/native-desktop-ui.json` 观测确认。
    2. **原生文件选择 `IFileOpenDialog`（`DESK-HUB-01`，代码已接线，待独立桌面会话实测）**：`crates/me-hub/src/window.rs::browse` 已实现 STA COM `IFileOpenDialog`（目录 `FOS_PICKFOLDERS`、文件 `FOS_FILEMUSTEXIST` 及取消码 `0x800704c7` 静默返回）并绑定 `NewProjBrowseBtn` 与 `HubPathBrowse`；`$proof/native-desktop-ui.json` 记录 `pending: native picker not confirmed`，待独立桌面会话实测选目录／选清单及取消返焦。
    3. **无边框实拖与边缘缩放（`DESK-HUB-02`，代码＋离屏四档断点已验，待独立桌面会话实拖）**：`window.rs` 已接线 `HubDragTitle` 拖移、`5.0 * scale_factor` 八向边缘 `drag_resize_window` 及 `640×480` 最小内尺寸限制，离屏已验 `1120×720`～`640×480` 布局；真实鼠标拖拽移动与连续缩边至 `640×480` 下限待独立桌面会话确认。
    4. **跨屏动态 DPI 切换（`DESK-HUB-03`，`150% DPI` 离屏已验，待多屏独立桌面会话实测）**：当前主机仅单屏 `3840×2160`；离屏已验 `1260×900 @ 1.5 DPI` 逻辑断点、状态栏悬停与物理滚轮分区，跨 `100% ↔ 150% / 200%` 双屏拖移触发 `WindowEvent::ScaleFactorChanged` 重配表面待多屏独立桌面会话验证。
    5. **系统中文 IME（`DESK-HUB-04`，合成预编辑与中文路径已验，待独立桌面会话实测）**：`window.rs` 已启用 `set_ime_allowed(true)` 并处理 `Ime::Preedit / Commit / Disabled`（`input.rs` 在 `ime.composing` 期间屏蔽非 `Tab` 快捷键），离屏已验中文空格输入与预编辑渲染；真实微软拼音候选窗定位、选词提交及 `Esc` 取消预编辑不误关弹窗待独立桌面会话验证（桌面复现入口：`target/debug/me-hub.exe --state-dir tmp/docs-artifacts/hub-desktop-check`）。本条为视觉与交互复验回执记录，不新增功能批次计数（批次 11 保持 `3/3` 已通过）。

#### HP-07 原生桌面补验受阻回执（`task_16ff1e2d`）

以固定候选 `d9926fc836488532a15278a67c844a0eabe72804`、台账提交 `5323104` 和构建 `hub-polish-d9926fc83648` 为基准。QA 核对四个候选程序的 SHA-256 全部匹配。现场只有正在使用的控制台会话，RDP 有监听但无独立登录会话，Hyper-V 客体枚举权限不足，未确认可用的独立桌面。主机仅观测到一块活动显示器。本次未启动 Hub 或发送输入，**实际执行 0/4，四项均因环境受阻而保留待测。**

| 待测项 | 本次实际状态 | 恢复验证条件 | 本地证据 |
| --- | --- | --- | --- |
| DESK-HUB-01 原生文件选择 | 未执行。目录及清单回填、取消返焦均未观测。 | 有可接收键鼠输入的独立 Windows 桌面，准备含有效清单的测试工程。 | `session-preflight.json`，历史记录 `../task_e59a517d/native-desktop-ui.json`。 |
| DESK-HUB-02 无边框实拖及边缘缩放 | 未执行。标题拖移、实际边缘与四角缩放、640×480 逻辑客户区下限均未实测。 | 有可进行真实鼠标拖动的独立 Windows 桌面。 | `session-preflight.json`，历史离屏记录 `../task_e59a517d/run-b07d0a180d97291a8c430e300b8f503d/hp-results.txt`。 |
| DESK-HUB-03 跨屏动态 DPI | 未执行。跨屏切换后的布局、点击命中与滚轮分区均未实测。 | 有独立双屏桌面，两屏分别设为 100% 和 150% 或 200%。 | `session-preflight.json`，历史 150% DPI 离屏记录 `../task_e59a517d/run-b07d0a180d97291a8c430e300b8f503d/hp05-dpi150-hover-and-menu.png`。 |
| DESK-HUB-04 系统中文 IME | 未执行。系统候选窗定位、选词提交、Esc 取消预编辑与弹窗保留均未观测。 | 有已启用微软拼音的独立 Windows 桌面。 | `session-preflight.json`，历史合成预编辑记录 `../task_e59a517d/run-b07d0a180d97291a8c430e300b8f503d/hp-results.txt`。 |

表中相对路径以 `tmp/docs-artifacts/testing-batches/native-hub-polish/task_16ff1e2d/` 为基准。该目录内 `receipt.md` 保存逐项操作与通过判据，`session-preflight.json` 保存会话、显示器与哈希核查结果。HP-07 已验证的 Editor／Player 匹配 Ready 与顶层窗口、HP-01～HP-06 后台回归及 13 项定向单测通过结论继续有效，批次 11 保持 **3/3，后台验收通过**。

## v2 批次 12 · 原创横版样例《萤石矿脉》（`task_7ec1ce7d`）

本项为一个功能，批次 12 累计 **1/3**。样例实现提交 `5daad89`，固定 Release 候选 `54ef5c7514c8b92b4059683530f0674b4a00e4ec`。合入原创资产、双场景、三份玩法脚本及双端准出入口，沿用现有 Rust 依赖。变更位于 `assets/canvas-platformer-sample/`、`crates/me-{physics,scene,script,ui-bridge,editor,player}/`、`scripts/verify-canvas-platformer-sample.py` 和 [正式规格](designs/canvas-platformer-sample.md)。界面走查按[已验收 UE](designs/canvas-platformer-sample-ue.md)执行。

**即时后台验证通过。** 固定候选干净检出，Editor／Cook／Player 以同一代码候选构建。验证脚本的 9 个子进程均退出 0，双端基准内的提交及三端 SHA-256 均与脚本独立计算一致。架构检查通过，资产侧车检查零错误，16 对样例资产与侧车入库，场景与纹理重生成一致。Cook 验证单张 sRGB 图集页和 19 个切片。

- Editor 后台 44 项通过、0 失败。覆盖键盘／手柄通关、跳跃碰撞与动画、拾取和充能、背包格间命中与滚动、窄窗布局、调光与硬阴影、暂停恢复、局内重开、保存重开和 Play／Stop 的快照、选择、脏标记及 Undo／Redo 还原。设置抬升暗场砖面亮度 `16.651`，顶栏前景 RGB 零变化。Player 的 `Main` 使用同一 Canvas 路由分别完成键盘和手柄通关。
- `BenchmarkRun` 的 `F0／F75／F115／F210` 四帧均通过。坐标最大差为 `0`，UI、动画、拾取、光照与终态一致。四帧不同 RGB 像素数 `0／0／0／1056`，最大通道差 `0／0／0／1`，满足 `≤ 1`。`F115 x=1.125028` 时第 2 枚水晶已拾取，`F119 x=1.425028` 进入规格原坐标区间 `[1.4, 2.0]`。校核保留 4.5 m/s 与 60 Hz 固定步。

**硬件 GPU 准出通过。** `AMD Radeon RX 6800 XT`／`Vulkan`，`is_software=false`，支持 bindless 与 GPU 时间戳。宿主 Windows `10.0.19045`、Intel(R) Core(TM) Ultra 7 265K、20 逻辑核、68044128256 字节内存。两端固定 `2560×1440 Rgba8UnormSrgb` 离屏目标，8× 像素相机，预热 120 帧、采样 600 帧，每帧等待 GPU 完成，F240～F360 的 121 帧均绘制完整背包。GPU Pass 时间戳各覆盖 600 帧，原始值见两份报告。

| 准出项 | Editor | Player | 门槛 |
| --- | ---: | ---: | --- |
| 平均 FPS | 729.585 | 865.987 | ≥ 240，两端通过 |
| 平均帧耗时 ms | 1.371 | 1.155 | ≤ 4.167，两端通过 |
| P50 ms | 1.364 | 1.129 | ≤ 4.167，两端通过 |
| P95 ms | 1.676 | 1.398 | Editor ≤ 6.00，Player ≤ 5.50，两端通过 |
| P99 ms | 1.838 | 1.538 | 记录 |
| 世界 DrawCall 最大值 | 7 | 7 | ≤ 8，两端通过 |
| 稳态瓦片块重上传 | 0 | 0 | = 0，两端通过 |
| Canvas DrawCall／顶点数最大值 | 1／1380 | 1／1380 | 记录 |
| 通关终帧平均亮度 | 40.131 | 40.131 | > 8，两端通过 |
| 脚本故障槽 | 0 | 0 | = 0，两端通过 |

`PS-12` 留待独立 Windows 桌面会话。范围包括物理 Xbox／DualSense 与鼠标键盘、`Alt+Tab` 和最小化、跨屏混合 DPI、窗口化 Immediate 帧率与呈现、人工视觉走查。其他 GPU／后端沿用批次待测队列。以上性能结论覆盖本机 Vulkan 离屏路径。

在仓库根目录复现：

```powershell
cargo build --locked --release -p me-cli -p me-editor -p me-player
python scripts/verify-canvas-platformer-sample.py
```

本地证据 `tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/` 中，`summary.json` 含复现命令、退出码、三端指纹与四帧对账，`editor/verify-platformer-sample.json` 保存功能断言，两端各有 `bench-1440p.txt`、终态与关键帧。集中批次待达到 3/3 后执行。

### 原创横版样例《萤石矿脉》可玩流程与 Canvas 反馈走查回执（`task_0f843fd5`）

- **候选基线、零差异复用与二进制指纹核对**：
  - 固定 Release 候选提交：`54ef5c7514c8b92b4059683530f0674b4a00e4ec`（样例实现提交 `5daad89`，台账登记提交 `91e8f4c`，走查时 `HEAD` 为 `e0ec4cf96fd34e0a505979616a164e8a6d872eb3`）。
  - 复用核查：`git diff --name-status 54ef5c7514c8b92b4059683530f0674b4a00e4ec..HEAD -- assets/canvas-platformer-sample crates/me-editor crates/me-player crates/me-ui-bridge crates/me-script crates/me-scene crates/me-physics scripts/verify-canvas-platformer-sample.py` 输出为 `0` 差异（其间提交均为纯文档更新），满足 `AGENTS.md` 同候选证据直接复用规则。
  - 候选三端 Release 二进制 SHA-256 指纹（干净工作树构建，见 `summary.json` 与双端 `bench-1440p.txt`）：
    - `me-cli.exe`：`5de141626785659d902d8c5a09ddb9c94bbeae52d3e656f1ff96d625bdb76a6e`
    - `me-editor.exe`：`013fabe56ae7e3254bea202370e74e3205ed8461ba9e4cb7d40daaf03f2488f7`
    - `me-player.exe`：`dfae010e389834da93af03f6cbb3707c8a487d9bb2778f20909d0b4a97505689`

- **五步通关主线与 `PS-01 ~ PS-11` 逐项走查实况**：
  - **可玩五步通关流转（`Main.mscene.ron` 键鼠／手柄双路由 ＆ `BenchmarkRun.mscene.ron` 固定步回放）**：
    1. **开局待机（`F0`，`PS-02 / PS-06`）**：`Hero` 位于 `(-7.50, -1.45)`，`UiModalState::Playing`，`focused_entity = None`；顶栏显示 `"Crystals: 0/2"`（`#F0F6FC`）、`"Lantern: Dim"`（`#94A3B8`，`Hero_Lantern` 外半径 `2.5 m`）、`"CAVERN LANTERN · COLLECT 2 LUMITE"`（`#F0F6FC`），`Bag_ReadyDot = false`、`Goal_Portal = false`；祭坛暗区亮度 `3.936 < 35`，火把受光柱面亮度 `15.489` 对背光阴影区 `3.936`（`> 2.5×`），顶栏按钮峰值亮度 `245.158 > 160`。
    2. **首枚水晶与起跳（`F45 ~ F75`，`PS-02 / PS-10`）**：向右移动于 `F45` 拾取 `Crystal_1`（`"Crystals: 1/2"`），`F56` 起跳，`F75` 到达 `(-1.874970, 0.279572)` 且切换 `Jump` 动画切片（`sprite_slice_id = 6`）。
    3. **次枚水晶与充能提示（`F115`，`PS-02 / PS-10`）**：拾取 `Crystal_2` 后顶栏刷新为 `"Crystals: 2/2"` 与 `"OPEN BAG TO INFUSE LANTERN"`，`Bag_Btn` 右上角暖金徽标 `Bag_ReadyDot`（`#FBBF24`）点亮；`F115` 处 `Hero` 位于 `(1.125028, 0.049845)`，并在保持 `4.5 m/s` 移速与 `60 Hz` 固定步下于 `F119`（`x = 1.425028`）进入规格区间 `[1.4, 2.0]`。
    4. **开启背包与提灯充能（`F126 ~ F135`，`PS-03 / PS-04`）**：按 `I`／手柄 `North`（或点击 `Bag_Btn`）进入 `InventoryOpen`，全屏遮罩 `Modal_Backdrop`（`#090C14B8`，`raycast_target = true`）拦截面板外点击且不向 `GameInputState` 透传，`Hero` 刚体与动画冻结（`gameplay_frozen = true`），焦点自动落于可用态 `Infuse_Btn`（未集齐 2 枚时落于 `Inv_Slot_0` 且 `Infuse_Btn` 呈禁用色 `[0.50, 0.52, 0.58, 0.60]` 拒收点击）。按下 `Space`／手柄 `South` 时 `Infuse_Btn` 锁定 `Pressed` 态且不透传跳跃；松开后执行一次充能（`clicks = 1`），`Hero_Lantern` 外半径扩至 `6.5 m`、激活 `Goal_Portal` 与 `Portal_Light`、顶栏切换暖金 `"Lantern: Charged"`（`#FBBF24`）并自动收起背包、清空焦点（`focused_entity = None`），当帧与下一固定步纵向位移零跳变（无误跳透传）。
    5. **暂停调光、暗场对比与祭坛通关／重开（`F140 ~ F210`，`PS-05 / PS-06 / PS-07`）**：按 `P`／手柄 `Start` 进入 `SettingsPaused`，焦点落于 `Toggle_CaveVis_Btn`；提交后 `GlobalLight2D` 由 `0.12` 升至 `0.28`（按钮文案同步为 `"High Cave Visibility: ON (0.28)"`），遮罩下 3 处暗场世界采样点（`[-7.30, 3.93]`、`[-6.75, 1.75]`、`[-5.75, 2.75]`）即时增亮 `+7.647 / +4.932 / +4.932`，按 `Escape`／手柄 `East` 恢复运行后净增亮 `+16.651 / +13.723 / +13.723`（满足 `≥ 15.0`），同时 `HUD_Canvas`（`ScreenSpaceOverlay`＋`Unlit`）顶栏 `Crystal_Text` 的 `43` 个不透明前景像素 **RGB 变化像素数为 `0`**。下移焦点至 `Toggle_Shadows_Btn` 可实时关闭火把硬阴影（`"Torch Hard Shadows: OFF"`，`Cave_Torch.shadows_enabled = false`）。关闭设置后首帧按跳跃即生效（`vy > 1.0`），跃上右侧祭坛触发 `Goal_Portal` 后进入 `StageCleared`，横幅切换翠绿 `"STAGE CLEAR · 2/2"`（`#34D399`）、右端按钮改为 `"Menu"`；再次打开菜单触发 `Restart_Run_Btn` 完整重置出生点、水晶、提灯半径、环境光与阴影初始态。
  - **背包九宫格、裁切滚动与窄屏双列重排（`PS-01 / PS-03 / PS-09`）**：
    - `TopBar_Root`、`Inventory_Panel`（`520×360`）与 `Settings_Panel`（`440×340`）统一绑定单页 sRGB 合图 `PropsAndUi.png` 切片 `#6`（`SpriteDrawMode::Sliced`，`#161C2AE6`，Cook 产物 `1` 页图集、`19` 个切片、`16` 对资产与 `.meta` 零缺失），装饰子节点 `raycast_target = false`，全部交互按钮具备一致五态色值。
    - 标准宽屏（`1280×720`）下 `Inv_GridContent` 排布为 `4×1` 单行；窄屏紧凑态（`< 960 px`，含 `880×640` 编辑器分栏对应的 `480×640` Game 槽位）自动切换为 `2×2` 双列网格（`clipped = true`，纵向间距 `24`），`Inv_Viewport`（`RectMask2D` 内边距 `4 px`）与 `Inv_Scroll`（`Clamped`，拖拽阈值 `6 px`）完整消费鼠标滚轮（`GameInputState.scroll_delta = 0`）与左键回拖，键盘 `ArrowDown`（`Inv_Slot_0 -> Inv_Slot_2`）自动滚动显露第 2 行并支持点击刷新详情 `"Empty ore slot."`。
  - **四档视口适配与黑边区域点击（`PS-09`）**：
    - `PixelPerfectCamera`（`320×180`、`16 PPU`）与 `ScreenSpaceOverlay`（`1280×720`、`match = 0.5`）在 `2560×1440`（`8×`，`[0, 0, 2560, 1440]`）、`1280×720`（`4×`，`[0, 0, 1280, 720]`）、`1024×768`（`3×`，`[32, 114, 960, 540]`）及 `880×640`（`2×`，`[120, 140, 640, 360]`）四档视口均精确整数倍缩放；在 `1024×768` 顶部黑边区 `[784.5, 25.5]`（`y < 114`）点击 `Bag_Btn` 正常命中打开背包。窄屏顶栏自动缩写为 `"Bag"`／`"Set"` 与短横幅，按钮触控盒均 `≥ 64×36` 逻辑像素且文字零裁切；窄窗 `Settings_Panel` 居中自适应宽度，双列底栏 `Resume_Btn`／`Restart_Run_Btn` 等宽无溢出。
  - **输入设备切换、焦点归属与三层 `Escape` 契约（`PS-07 / PS-08`）**：
    - `me-editor` 与 `me-player` 均通过同一套脚本完成纯键盘（`ArrowRight / Space / I / P / Escape`）与纯手柄（`DPadRight + LeftStick / South / North / Start / East`）双路径通关，脚本异常与故障槽均为 `0`（`player/main-keyboard.json` 与 `player/main-gamepad.json` 均于 `F211` 抵达 `(6.247456, 1.045672)` 并输出 `"STAGE CLEAR · 2/2"`）。
    - `Playing` 态默认 `focused_entity = None`，移动方向键与十字键不误夺顶栏焦点；按 `Tab` 显式聚焦 `Bag_Btn`。Editor Game 视图三层 `Escape` 逐级验证通过：第 1 层关闭打开的模态面板并保持 `game_input.captured = true`；第 2 层清除显式顶栏焦点（`Bag_Btn -> None`）并保持 `game_input.captured = true`；第 3 层在无模态且无焦点时释放编辑器捕获（`game_input.captured = false`）。
  - **双端视觉一致性、编辑器回退与 1440p 硬件准出核对（`PS-10 / PS-11`）**：
    - 双端 `BenchmarkRun` 关键帧（`F0 / F75 / F115 / F210`）对账：刚体坐标最大差 `0.0`，状态差异为空，不同 RGB 像素数 `0 / 0 / 0 / 1056`，最大通道差 `0 / 0 / 0 / 1 ≤ 1`；人工抽检关键帧 PNG 确认九宫格圆角像素锐利、火把斜向柱影边界清晰、暖金徽标与翠绿通关横幅对比鲜明、瓦片无接缝闪烁。Editor 场景保存重开、`Play -> Stop` 快照恢复、选中项、脏标记与 `Undo / Redo`（`[1, 1]`）全部通过。
    - 1440p 硬件准出（`AMD Radeon RX 6800 XT`／`Vulkan`，`2560×1440`，预热 `120` 帧＋采样 `600` 帧，`F240~F360` 含 `121` 帧展开背包）：Editor 平均 `729.585 FPS`（`P50 1.364 ms`、`P95 1.676 ms`，GPU Pass 均值 `0.323 ms`：World2D `0.018 ms`／Light2D `0.025 ms`／Canvas `0.063 ms`），Player 平均 `865.987 FPS`（`P50 1.129 ms`、`P95 1.398 ms`，GPU Pass 均值 `0.325 ms`：World2D `0.018 ms`／Light2D `0.025 ms`／Canvas `0.064 ms`），世界 DrawCall 峰值 `7 ≤ 8`，稳态瓦片块重上传 `0`，Canvas DrawCall／顶点峰值 `1 / 1380`，终帧平均亮度 `40.131 > 8`，脚本故障槽 `0`。

- **证据文件路径索引**：
  - 汇总与复现对账：`tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/summary.json`
  - Editor 44 项功能与 UI 走查报告：`tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/editor/verify-platformer-sample.json`
  - Player `Main` 键鼠／手柄通关脚本与终态报告：`tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/player/main-keyboard.{ron,json}`、`main-gamepad.{ron,json}`
  - 双端 `720p` 四关键帧图像与状态快照：`tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/editor/editor-720p-f{0,75,115,210}.{png,json}`、`player/player-720p-f{0,75,115,210}.{png,json}`
  - 双端 `1440p` 硬件基准与终帧图像：`tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/editor/{bench-1440p.txt,editor-1440p-final.png}`、`player/{bench-1440p.txt,player-1440p-final.png}`

- **物理输入覆盖边界与待独立桌面会话验收项（`PS-12`）**：
  - 本次已通过真实 `AMD Radeon RX 6800 XT`／`Vulkan` GPU 渲染管线、`me-editor` 原生事件注入与 `me-player --canvas-event-script` 完成 `PS-01 ~ PS-11` 全量可玩路径、四档视口与键鼠／手柄逻辑切换验证。当前主机（`qwinsta`）仅存在 `Session 0 (services, Disc)` 与活跃控制台 `Session 1 (console, Active)`（单屏 `3840×2160`），按不抢占活跃桌面会话前台焦点规则，以下 `PS-12` 物理外设与桌面窗口体验项留待独立 Windows 桌面会话实机验收（其他 GPU／图形后端沿用批次队列）：
    1. **物理手柄与键鼠实机手感（`DESK-PS-01`）**：连接真实 Xbox／DualSense 手柄（`gilrs` 热插拔、左摇杆 `0.45` 阈值死区手感、实体按键连按）与真实鼠标键盘在 `me-editor`／`me-player` 窗口完成一局通关。
    2. **窗口化实时呈现与连续缩窗（`DESK-PS-02`）**：桌面窗口交换链 `PresentMode::Immediate`／VSync 帧率体感、画面撕裂检查，以及鼠标连续拖拽缩放窗口跨越 `880×640 ↔ 2560×1440` 断点时的实时重排平滑度。
    3. **系统切窗与最小化焦点恢复（`DESK-PS-03`）**：在 `Playing` 按住移动键及 `InventoryOpen / SettingsPaused` 模态期间执行 `Alt+Tab`、`Win+D` 最小化与恢复，确认无卡键残留及 Editor Game 捕获态正确恢复。
    4. **双屏混合 DPI 动态迁移（`DESK-PS-04`）**：在 `100% ↔ 150% / 200%` 多显示器间拖移窗口触发 `WindowEvent::ScaleFactorChanged`，确认交换链重配、`PixelPerfectCamera` 整数视口与 `ScreenSpaceOverlay` 点击命中无偏移。
  - 批次计数说明：本条为已提交样例（`task_7ec1ce7d`）的可玩流程与界面走查回执，属于验证结论归档，不新增功能／修复任务计数（批次 12 保持 **1/3**）。

## v2 批次 12 · 脚本断点调试与 TypeScript 源码定位（`task_fd2cf63a`）

状态为已实现并通过专项验证，批次 12 计 **2/3**。合入 VM `1a5c257`、TypeScript `924e9b2`、DAP `9641359` 与 Editor `3993ac5` 的成果。范围包括 `crates/me-script/src/`、`crates/me-script-dap/`、`crates/me-editor/src/script_debug_ui/`、`crates/me-editor/src/headless_script_debugger*`、双端脚本加载和构建打包、`assets/script-debugger-mvp/` 及 `scripts/vscode/mengine-js/`。Editor 默认关闭 DAP，显式开启后仅监听 `127.0.0.1`。动态改绑只更新会话文件。用户执行 Generate / Update 时，以实际端口定向合并 `launch.json` 并保留其他配置和 JSONC 注释。

| 检查项 | 同一 Release 候选的结果 |
| --- | --- |
| D1–D3、S1–S2 | 端口冲突及动态改绑、会话元数据和显式更新通过。Edit 态预绑定吸附 `18 → 19`，继续至 `21`，暂停时释放捕获，横幅位于 Game 渲染区上方，编辑输入被拦截。 |
| D4–D6、S3–S7 | 跨文件单步路线 `DebugMover.ts:21 → MathHelper.js:2 → :3 → DebugMover.ts:22 → :23`，双帧局部变量、TDZ、实例和嵌套对象通过。TypedArray 分页经 VM 定向测试。写操作及循环求值被拒绝，暂停 250 ms 后继续完成首帧，独立死循环命中 50 ms 看门狗。 |
| D7–D8、S8–S9 | 断连仅记一条 WARN，第二帧正常完成并可重连。Editor Stop 耗时 **1.074 ms**，按退出线程事件保留 TCP、编辑快照、选择及脏标，Undo/Redo 深度 `1/1`。再次 Play 直接命中原断点，DAP terminate 复用恢复路径。 |
| D9–D11 | 插桩与普通 Play 的跨文件异常栈原始行列一致。Console 源码命令、回退行和实体定位有定向测试。损坏缓存自动修复，手动可重建。装饰器错报 `1:1` 并保留字段。1600×900、1024×720、880×640／200px Inspector 的离屏几何和命中通过，另有真实 HWND 消息队列 Stop 测试。 |
| D12 | 20 轮完整 DAP 检视 p95 **13.377 ms**，VM 直接检视探针 **0.122 ms**。Player 同一 TS 夹具四帧到 `TS:F4:D0.25`、`x=-1.0`，Release 离屏退出 0，运行期间 2 次 TCP 快照监听数 0，依赖树无 `me-script-dap`。 |

真实 VS Code **1.148.0** 在隔离会话附加正式 Editor，命中 `DebugMover.ts:21`，单步到 `MathHelper.js:2`，读取 `rawDelta=0.5` 和 TDZ 并执行 terminate／disconnect。锁定离线 Release 构建、架构门禁、资产侧车检查与 65 项定向测试通过。普通 Editor 的脚本生命周期和旧 Canvas／旧场景入口回归通过，CLI 的 TS 打包侧车与 JS／TS 依赖收集通过。

复现使用 `cargo build --release --locked --offline -p me-editor -p me-player`，再执行 `target/release/me-editor.exe --nographics --verify-script-debugger tmp/docs-artifacts/task_fd2cf63a/editor`。真实客户端测试把 `MENGINE_VSCODE_EXE` 与 `MENGINE_DAP_EDITOR_EXE` 指向两程序后执行 `cargo test --locked --offline -p me-script-dap --test vscode_attach -- --ignored --nocapture`。编译指纹、延迟、VS Code 与双端回执位于 `tmp/docs-artifacts/task_fd2cf63a/`。人工视觉、连续拖窗和跨屏 DPI 保活留待独立桌面走查。

### D12 · Editor Bridge 与 VM 事件唤醒（`subtask_797cde81`）

- `crates/me-editor/src/script_debug_ui/{dap.rs,dap/wake_tests.rs}` 将 Play、VM 与 Engine 的入队通知合并为单个唤醒信号。Bridge 仍按 Play、VM、Engine 顺序处理，并在 Play 结束时消费已退栈 VM 的最终回包。VM 暂停心跳沿用 16 ms。
- `crates/me-script/src/{debug_protocol,debug_hook}.rs` 发出 VM 事件后唤醒 Bridge，`crates/me-script-dap/src/server.rs` 通过 `DapServer::start_with_wake` 在 Engine 入队及输入通道关闭后唤醒。回执由 `crates/me-editor/src/{headless_script_debugger,script_debug_ui}.rs` 接入，`bridge-latency-report.ron` 逐帧记录 VM 命中到事件发出、停点进入 Bridge 和变量转发到 VM 回包由 Bridge 消费的耗时，样本首项为冷样本。
- 在同一 Debug Editor 和原 TCP 传输下切换 Bridge 等待方式，每组 20 个暖样本。停点发出至 Bridge 消费 p95 从 **13.515 ms** 降至 **0.030 ms**，变量请求转发至 Bridge 收到回包从 **16.020 ms** 降至 **0.788 ms**，命中到客户端读完变量从 **106.152 ms** 降至 **45.189 ms**。1 ms 轮询对照退出 101，触发原 p95 门禁。事件唤醒回放通过 S1–S9，Editor 暂停 Stop 为 4.747 ms。证据位于 `tmp/docs-artifacts/testing-batches/script-debugger/subtask_797cde81/{before-poll-direct,after}/`。
- 合入同批 TCP 就绪接口的 Debug 候选运行 `cargo run --locked --offline -q -p me-editor --message-format=short --bin me-editor -- --nographics --verify-script-debugger tmp/docs-artifacts/testing-batches/script-debugger/subtask_797cde81/integrated`，退出 0，S1–S9 和暂停横幅离屏断言通过。20 个暖样本的停点消费、变量回包和端到端 p95 分别为 **0.019 ms**、**0.282 ms**、**1.085 ms**，Editor 暂停 Stop 为 **4.072 ms**。该目录的 `bridge-latency-report.ron` SHA-256 为 `09d3da68e4d4e23f333a8144d06b24742b4fe5c93b6ef561b085ab71c70f71c5`。
- `cargo test --locked --offline -q -p me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 --bin me-editor debugger_bridge_` 复跑通过 3 项、失败 0 项，覆盖阻塞前通知合并、空闲时 Play／服务关闭及 Engine 输入关闭。首轮测试夹具通道端接线编译错误由 `92df59e` 修复。日志为同证据根目录下的 `wake-tests-retry.log`。
- 待集成批次以同批 Release Editor 重跑规格 §5.2–5.3 的 S1–S9 和 20 个暖样本，使用 `--nographics --verify-script-debugger <输出目录>`，核对 `latency-report.ron` 的 p95 < 50 ms、分段报告及独立 Player 的 DAP 隔离。重点复查同批 TCP I/O 唤醒和 Bridge 关闭通知的组合。

### D12 · TCP 回环检视延迟合流（`task_40a1c15f`）

- 合入 TCP 就绪唤醒 `0e454ed`、Editor Bridge 和 VM 事件唤醒 `0a3bf76`、四步分段与暂停条验证 `19c8268`。主路径涉及 `crates/me-script-dap/src/{server,session}.rs`、`crates/me-script/src/{debug_hook,debug_protocol}.rs`、`crates/me-editor/src/{script_debug_ui,headless_script_debugger}/`。回环绑定、四步串行、VM 命中至变量 JSON 解析终点及默认系统计时保留。
- 原始 `d12-135208504515/receipt.json` 的 7 个夹具指纹均匹配。使用同一 `fce6b82` Release Editor 在本任务工作树无头复现，20 个暖样本 p95 为 **108.784 ms**，退出 101。旧 Debug 分段基线 `19c8268` 的 20 个暖样本 p95 为 **106.472 ms**。停点、栈、作用域和变量的分段 p95 分别为 **13.592／31.195／31.323／31.639 ms**，JSON 解析分段 p95 均低于 0.1 ms。
- 集成源码 `e5b01b8` 执行 `cargo run --locked --offline -q -p me-editor --message-format=short --config profile.dev.package.me-editor.debug=1 --bin me-editor -- --nographics --verify-script-debugger <输出目录>` 退出 0。20 个暖样本的四步 p95 为 **0.162／0.210／0.225／0.642 ms**，端到端 p95 为 **1.144 ms < 50 ms**，首帧 **0.899 ms** 单列，每轮 `rawDelta == 0.5`。Bridge 停点消费／变量回包 p95 为 **0.022／0.337 ms**。独立 TCP 探针对应的读等待 p95 为 **14.677 → 0.036 ms**，系统计时查询前后均为 10000（100 ns 单位）。
- S1–S9 通过，覆盖断点、单步、继续、断连与重连、暂停中 Stop 和恢复作者状态。暂停中 Stop 实测 **4.333 ms**。`python -B <证据目录>/verify-comparison.py` 退出 0，核对 20 个暖样本、首帧、全部收包及解析分段和 p95。主工作区 `tmp/docs-artifacts/testing-batches/script-debugger/task_40a1c15f/` 保存命令、退出码与报告指纹，`comparison.json` SHA-256 为 `7708d244bbf408f1810a243d0057ad1d39fa57357bc6d75bbe0974e9c2f6f75b`。
- **Debug 定向验收通过。** 固定 Release 的同口径复验交 `task_e5d2b23a`。

### Editor 与 VS Code 脚本调试会话走查回执（`task_db9a4b1f`）

- **固定候选、复用核查与二进制指纹**：
  - 固定实现候选：`c34ca787c898af041fafb67fad92a0a184d6fd21`（短哈希 `c34ca78`）；对照 [script-debugger-ue.md](designs/script-debugger-ue.md) 执行全项界面与协议走查。
  - 零差异复用核查：`git diff --name-status c34ca787c898af041fafb67fad92a0a184d6fd21..HEAD` 在 `crates/me-script`、`crates/me-script-dap`、`crates/me-editor/src/{script_debug_ui*,headless_script_debugger*,console_panel.rs,inspector_script.rs,viewport_tabs.rs,workspace.rs}`、`assets/script-debugger-mvp` 与 `scripts/vscode` 上输出为 `0` 差异，满足同候选后台证据复用条件。
  - Release 二进制 SHA-256 指纹（见 `tmp/docs-artifacts/task_fd2cf63a/binaries.json`）：
    - `me-editor.exe`：`9C3520545DA1A41CAAC892C7AE93318D33D1FE223162666BD91E41F5D8C5ED70`
    - `me-player.exe`：`0466FFAE2A46A6350E0F7BAAE0D37C2FE8798AD52499C6B1EE501C551D2BE00C`

- **复现步骤与命令**：
  ```powershell
  cargo build --release --locked --offline -p me-editor -p me-player
  .\target\release\me-editor.exe --nographics --verify-script-debugger tmp/docs-artifacts/task_fd2cf63a/editor
  .\target\release\me-player.exe --project tmp/docs-artifacts/task_fd2cf63a/editor/project `
      --scene assets/script-debugger-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 4 `
      --headless-capture tmp/docs-artifacts/task_fd2cf63a/player-ts-f4.png
  $env:MENGINE_VSCODE_EXE = '<Code.exe>'; $env:MENGINE_DAP_EDITOR_EXE = "$PWD\target\release\me-editor.exe"
  cargo test --locked --offline -p me-script-dap --test vscode_attach -- --ignored --nocapture
  ```

- **按 UE `D1 ~ D12` 逐项走查实测矩阵**：

| UE 项 | 走查模块与关注点 | 实测状态与核对结论 | 对应证据路径与锚点 |
| --- | --- | --- | --- |
| **D1** | 会话入口、六态胶囊、端口冲突自愈与 `launch.json` 合并 | **通过**。`StatusDebugPill` 六态色值、边框与 `::ic / ::lbl` 冒泡一致；默认关闭，开启仅监听 `127.0.0.1` 并写 `Library/Temp/dap-session.json`（退出自动删除）；遇 `AddrInUse` 点 `DbgBindDynamicPortBtn` 自愈改绑空闲端口；显式点 `DbgWriteLaunchJsonBtn` 幂等合并 `"Attach to MEngine Editor"` 并保留其余配置与 JSONC 注释（畸形文件拒绝覆盖）。 | `crates/me-editor/src/script_debug_ui/{view.rs,files.rs,tests.rs}` · `editor-dap.log` · `unit-editor.log` |
| **D2** | Edit 态预连、`.ts` 正向吸附与首帧暂停（`S1`） | **通过**。Edit 态接入客户端呈绿标 `VS Code (:port · 2 BPs)`；`DebugMover.ts:18`（`type LocalVec`）正向吸附返回 `verified: true, line: 19`；进入 `Play` 首帧停于 `:19`（`rawDelta == "<uninitialized (TDZ)>"`，`this.speed == 30`）。 | `crates/me-editor/src/headless_script_debugger.rs` · `editor-dap.log` |
| **D3** | `GameDebugPausedBar` 非遮挡、捕获释放与编辑锁（`S1–S2`） | **通过**。暂停当帧强制释放 `game_input.captured = false`；`GameDebugPausedBar` 位于 `GameToolbar` 下方、`GameViewportStage`（`game_view`）正上方（`bar.y + bar.height <= stage.y`），对游戏画面 `0` 遮挡；`Inspector` 展示琥珀锁卡 `InspectorScriptDebugLock`，拦截场景改写与 `Ctrl+S / Delete / Ctrl+Z / Ctrl+Y` 且零污染撤销栈。 | `crates/me-editor/src/script_debug_ui.rs` · `headless_script_debugger/checks.rs` |
| **D4** | 跨 `.ts -> .js` 单步与双端位置同步（`S3–S5`） | **通过**。`Step In (F11)` 从 `DebugMover.ts:21` 跨模块进入 `MathHelper.js:2`（`DbgPausedLocBtn` 同步更新 `MathHelper.js:2 · clampStep()`），`Step Over (F10)` 至 `:3`，`Step Out (Shift+F11)` 返回 `DebugMover.ts:22`；真实 VS Code `1.148.0` 实测附加命中 `DebugMover.ts:21` 并单步进入 `MathHelper.js:2`、读取 `rawDelta = "0.5"`。 | `tmp/docs-artifacts/task_fd2cf63a/vscode-receipt.json` · `vscode-release.log` |
| **D5** | 多帧调用栈、作用域、TDZ 与 `TypedArray` 分页（`S3 / S6`） | **通过**。双帧栈切换分别返回对应词法闭包 `Locals` 与 `Instance (this)`；TDZ 未初始化变量安全显示 `"<uninitialized (TDZ)>"`；嵌套对象 `stats`（`frame="1", appliedDelta="0.25"`）正常展开；大 `TypedArray` `100` 项分页经 VM 定向测试通过。 | `headless_script_debugger.rs` · `unit-runtime.log` |
| **D6** | 只读求值屏障、`25 ms` 子超时与 `50 ms` 看门狗豁免（`S6–S7`） | **通过**。`evaluate("stats.appliedDelta * 4")` 返回 `"1"`；写宿主调用 `ctx.setText(...)` 被只读写屏障拦截且不熔断脚本槽；求值 `while(true){}` 在 `25 ms` 子超时独立中止且暂停栈存活；暂停 `250 ms` 后 `Continue` 无误杀完成 `F1`，恢复后的非暂停死循环准时命中 `50 ms` `ExecutionTimeout`。 | `headless_script_debugger.rs` · `editor-dap.log` |
| **D7** | 暂停期 `Stop` / DAP `terminate` 还原与连接保留（`S9`） | **通过**。暂停态触发 `DbgStopPlayBtn / PlayButton / Ctrl+P`（含真实 HWND 消息泵测试）在 **`1.074 ms`** 内退栈，发 `thread(exited)` 并保留底层 `127.0.0.1` TCP 连接回落至 `AttachedEdit`；实体变换、HUD 文本、选中项、干净／预脏 `scene_dirty` 及 `Undo / Redo`（`1/1`）完整恢复；再次 `Play` 免重连直中第 `21` 行断点，VS Code `terminate` 走同一路径。 | `editor/latency-report.ron` · `vscode-receipt.json` · `script_debug_ui/native/windows.rs` |
| **D8** | 主动 `Disconnect` 与异常断连自动续跑（`S8`） | **通过**。主动点击 `DbgDetachClientBtn`（记 `INFO`）与模拟客户端 Socket 断开（记 `1` 条去重 `WARN`）均即时清空活动断点、收起暂停横幅并无缝跑完当前帧（`TS:F2:D0.25`），监听端口立即可重连。 | `headless_script_debugger.rs` · `script_debug_ui/tests.rs` |
| **D9** | `ConsoleDetailPane` 源码定位与无 `code` CLI 回退 | **通过**。插桩与普通运行跨文件异常栈一致还原 `MathHelper.js:2:9` 与 `DebugMover.ts:21:25`；点击 `ConsoleStackRow_<idx>`、`ConsoleOpenIdeBtn` 或 `Alt+双击` 经 `assets/` 安全边界校验后调起 `code --reuse-window --goto`；无 `code` CLI 时安全走编辑器关联动词打开（规避 WSH 误执行 `.js`）并复制 `"<rel_path>:<line>:<col>"` 至剪贴板。 | `script_debug_ui/{console.rs,navigation.rs,tests.rs}` |
| **D10** | 非法 TS 语法字段保护与 SourceMap 缺失／损坏恢复 | **通过**。`@decorator` 精确报 `TsUnsupportedSyntax`（`1:1`），`Inspector` 槽标红 `TS Compile Error (:1)` 且 `ScriptSlot.fields` 100% 保留；损坏 `.mjs.map` 在源 `.ts` 存在时自动重转译自愈，缺列号帧回退显示 `(col ?)  [SourceMap fallback]` 零崩溃，点 `DbgRebuildCacheBtn` 即时重建缓存恢复。 | `headless_script_debugger/checks.rs` · `editor-dap.log` |
| **D11** | 三档窄窗（`1600×900 / 1024×720 / 880×640`）与 `200 px` 窄栏 | **通过**。三档窗口与 `200 px` `Inspector` 下 `StatusDebugPill`（`< 900 px` 悬停回显全名）、`GameDebugPausedBar`（`< 420 px` 自动折双行 `48 px`，`< 280 px` 切图标钮）、`ConsoleDetailPane`（`< 440 px` 切 `22×20 px` 图标钮）及 `.ts` `ScriptSchemaCard` 全部通过 `UiTree` 边界与 `hover_name` 命中校验，零越界零重叠。 | `headless_script_debugger/checks.rs` · `script_debug_ui/tests.rs` |
| **D12** | 双口径延迟门禁与独立 `me-player` 零调试隔离 | **通过**。`latency-report.ron` 区分记录 `vm_hook_probe_ms = 0.122 ms` 与 20 轮完整四步 DAP `dap_roundtrip_ms`（`median = 11.535 ms`，**`p95 = 13.377 ms < 50.0 ms`**，`max = 13.458 ms`）；`me-player` 无 `me-script-dap` 依赖，Vulkan 离屏运行同一 `.ts` 四帧退出 `0`，运行期 2 次 TCP 快照确认 **`0` 个监听端口**；旧脚本生命周期与 Canvas 回归全绿。 | `editor/latency-report.ron` · `player-ts.log` · `player-network.txt` · `reg-lifecycle.log` · `reg-canvas.log` |

- **非阻塞观察项与待独立桌面会话验收边界**：
  - **非阻塞细项记录（零功能缺陷）**：① `unit-editor.log` 存在 1 条内部辅助方法 `ScriptDebugUiState::install_service` 未使用编译提示，不影响运行与架构护栏；② `--verify-script-debugger` 直接在内存对三档分辨率 `UiTree` 执行完备几何包含与中心点命中断言，未额外落盘 UE 示例图文件，符合仓库精简验证产物原则。
  - **独立 Windows 桌面会话待测项**（当前主机 `qwinsta` 仅单屏 `3840×2160` 活跃控制台 `Session 1`，未抢占前台窗口执行人工操作）：
    1. **双窗分屏人工视觉与 IDE 前台跳转（`DESK-DBG-01`）**：真实桌面上 MEngine Editor 与 VS Code 并排联调时，琥珀暂停横幅、六态胶囊与堆栈行视觉可读性，以及单击 `DbgPausedLocBtn`／`ConsoleStackRow_<idx>` 唤起已打开 VS Code 聚焦对应 `.ts / .js` 行列的前台切换体验。
    2. **断点暂停期 `16 ms` 保活连续拖窗体感（`DESK-DBG-02`）**：脚本停在断点期间，用真实鼠标连续拖拽移动 Editor 窗口、连续拖拽缩放窗口边框跨越 `1600×900 ↔ 880×640` 及拖动分隔条至 `200 px` 窄栏，验证窗口标题栏无“未响应”闪烁且双行横幅平滑折行。
    3. **多显示器混合 DPI 跨屏保活（`DESK-DBG-03`）**：在断点暂停保活循环内将 Editor 窗口跨 `100% ↔ 150% / 200%` 显示器拖移触发 `ScaleFactorChanged`，验证交换链重配、非遮挡横幅几何与按钮点击命中无偏移。
  - **批次计数说明**：本条为已合入功能（`task_fd2cf63a`）的界面与会话走查回执，不单独增加功能测试批次计数（批次 12 保持 **2/3**）。

## v2 批次 12 · Hub 与 CLI 的 Pixel 2D 和 Empty 模板（`task_415f1c9f`）

本项为一个功能，批次 12 正式计数 **3/3**。固定候选 `ca2d348c2dd2657d972e0f08e5a136c908451d14`。合入共享契约 `229f992`、像素素材 `def3f4e`、原子脚手架 `6fd33f1`、Hub 向导 `5e73fe3` 与双端夹具 `c7dd7fd`。集成修正将旧 Hub 自检断言对齐到四卡布局，并补充首帧 HUD 边界和候选四程序指纹。

变更位于 `crates/me-project/src/paths.rs`、`crates/me-cli/src/scaffold.rs`、`assets/pixel-2d-template/`、`crates/me-hub/src/`、`crates/me-editor/src/headless_project_save.rs`、`scripts/verify-native-hub-templates.py` 及各自入口、测试。Hub 与 CLI 共用 schema v1 的模板契约和同卷暂存、读回、独占发布流程，Hub 在匹配 Ready 后才写入最近打开时间。规格见 [模板工程契约](designs/native-hub-extra-templates.md) 与 [HUB-T01～T12](designs/native-hub-extra-templates-ue.md)。

| 编号 | 固定候选实测 | 证据 |
| --- | --- | --- |
| HUB-T01 | Hub 从 Canvas 2D 与名称焦点开始，CLI 省略模板生成 Basic 3D。 | Hub 自检、后台报告 |
| HUB-T02 | `1120×720` 和 `840×600` 等宽四卡、徽章色、简介、空态文案和子节点点击命中通过。 | Hub 自检 |
| HUB-T03 | `680×560`、`640×480` 在模拟 100%／150% 下覆盖展开引擎、双行错误与按钮的可见性和命中。系统 DPI 为 144 时，真实客户区分别为 `1020×840` 与 `960×720`。 | Hub 自检、Windows 回执 |
| HUB-T04 | Tab 正逆序、宽窄窗方向键、IME 组字状态、错误清除和忙态禁用通过。实际 Windows 输入队列在最小窗完成 `Ctrl+N`、Tab、方向键、文本与 Enter 创建 Pixel 2D。 | Hub 自检、Windows 回执 |
| HUB-T05 | Hub 和 CLI 生成 Pixel 2D 各 13 文件。固定候选在 Player 两档分辨率各验 12 个颜色样本、整数像素块及固定 `[12,292) × [12,60)` HUD。720p 满幅 4×，768p 为 3×，黑边左右 32、上下 114 px。 | 后台报告、Hub 自检 |
| HUB-T06 | Empty 精确 3 文件，单相机和空脚本入口。Player 两档首帧均为单色 `[33,41,51,255]`、`draws=0`。Editor 保存重开、CLI cook／build 通过，纹理、网格、三角形计数均为 0。 | 后台报告、Hub 自检 |
| HUB-T07 | 旧向导创建和启动通过。Canvas 2D 12 实体，`(640,666)` 点击恰好回调一次并改变画面。Basic 3D 4 实体、`draws=2`。 | 后台报告、Hub 自检 |
| HUB-T08 | 深层中文空格路径保留文件名，目标冲突红框和禁用通过。CLI／Hub 共 4 次空目录及有内容目录冲突均为 Exit 3，目录内容和 Catalog 原样保留。9 个工程的 25 个资产 GUID 无重复，源 GUID 无残留。 | 后台报告、Hub 自检、Rust 测试 |
| HUB-T09 | 模拟旧 CLI 对两种新模板退出 2，Hub 映射 `UnsupportedTemplate`／Exit 4，保留草稿。两次被旧 CLI 拒绝的创建均无目标或 Catalog 残留，切回候选安装后可创建。忙态显示 `Creating project via me-cli…` 并阻止取消。 | 后台报告、Hub 自检、Rust 测试 |
| HUB-T10 | 两例 `SceneLoadFailed` 均保留工程，恢复后重试收到 Ready。自检核对向导关闭、详情展开、`Retry Launch` 和匹配回执前后时间戳。四模板各有 Editor 和 Player 后台 Ready，PID、身份、工程根目录、场景均由 Hub 核验。 | 后台报告、Hub 自检 |
| HUB-T11 | 清单和 Catalog 的未知 RON 单元枚举降级为 `PRJ`／`Existing project`，工程仍可用。字符串类型错误继续按清单规则处理。 | Hub 自检、Rust 测试 |
| HUB-T12 | Hub 完整自检退出 0，旧 HP-01～HP-06 与模板断言通过，离屏生成 29 张验证图。Rust 定向 27 通过、0 失败，后台夹具 10 通过、0 失败。架构门禁、资产侧车检查和差异检查通过。 | `hub-ui-fixed.log`、`hp-results.txt`、`cargo-test-fixed.log`、后台报告 |

Windows 原生补验使用同一候选。Pixel 2D 和 Empty 的 Editor／Player 共四次带窗口 Ready，实际窗口与回执 PID 匹配后再关闭。原生文件选择器已验证打开和取消。实体键鼠、拖边手势、选择器确认路径回填、跨屏 DPI、系统中文 IME 候选窗和人工视觉还原度留给 `task_b7963a8a`。生成进度和失败恢复本轮由后台与向导自检覆盖。

复现命令如下。运行 Hub 自检前，由候选 Hub 执行 `engine describe`，把输出以 UTF-8 写入四个候选程序旁的 `me-engine.ron`。夹具需要 Pillow 与本机 Rust 编译器。

```powershell
cargo build --locked --offline -p me-cli -p me-hub -p me-editor -p me-player --message-format=short
python scripts/verify-native-hub-templates.py --bin-dir target/debug
target/debug/me-hub.exe --state-dir tmp/docs-artifacts/testing-batches/native-hub-extra-templates/ui-state ui-selfcheck --out-dir tmp/docs-artifacts/testing-batches/native-hub-extra-templates/hub-ui
cargo test --locked --offline -q -p me-project -p me-cli -p me-hub
python scripts/check-arch.py
npm run check:asset-meta
```

复验证据保存在 `tmp/docs-artifacts/testing-batches/native-hub-extra-templates/`。`background-report.json` 含四程序 SHA-256、10 项判定和 13 份解析回执，`desktop.json` 含真实窄窗、文件选择器、键盘与四次窗口 Ready。批次计数达到门槛。本次记录覆盖 Hub 模板联调，批次其他功能沿用各自台账中已登记的专项验证结果及待测项。

### Hub 模板选择与新建工程反馈走查回执（`task_b7963a8a`）

- **固定候选与零差异复用核验**：
  - **候选提交与台账基线**：固定候选提交 `ca2d348c2dd2657d972e0f08e5a136c908451d14`（`ca2d348`），对应批次 12 台账提交 `0b1e141`。执行 `git diff --name-status ca2d348..HEAD -- crates/me-hub crates/me-cli crates/me-project assets/pixel-2d-template scripts/verify-native-hub-templates.py` 输出为 `0` 差异，按规则复用 `0b1e141` 已落盘的匹配 `Ready` 握手、`Pixel 2D`／`Empty` 首帧、失败恢复与 `144 DPI`（`150%`）窗口回执。
  - **候选二进制 SHA-256 指纹**（`tmp/docs-artifacts/testing-batches/native-hub-extra-templates/sha256-fixed.txt`）：
    - `me-hub.exe`：`a9241b6542875aeedd2dbffd011ab0131c27cfc7fc3262ece39c21faa653a1b3`
    - `me-cli.exe`：`76b169c92aec1a0945a69b7c182844d5c92c0063df1fdbf52b7125ed08fd1888`
    - `me-editor.exe`：`34d57d2cf57306393b756e4118a28de187ad80eb7baf7f5c19c336ce46a04e46`
    - `me-player.exe`：`a85a019600e92a1687d50f13ca9f844c79b539350a3fa14e78c2438fca97abf3`

- **`HUB-T01 ~ HUB-T12` 逐项走查记录**（对照 `docs/designs/native-hub-extra-templates-ue.md`，证据根目录 `tmp/docs-artifacts/testing-batches/native-hub-extra-templates/`）：

| 编号 | 执行操作与输入步骤 | 实际界面、进程与首帧反馈 | 本地证据路径 |
| --- | --- | --- | --- |
| `HUB-T01` | 1. 在 Hub 按 `Ctrl+N` 或点击 `HubNewProjectBtn` 打开 `NewProjectModal`。<br>2. 执行 `me-cli new <dir>` 且省略 `--template`。 | 1. 向导默认高亮 `TemplateCard_2D`（`Canvas2D`，`SELECTED` 底色＋`#38BDF8` 描边），初始焦点落在 `NewProjNameInput`。<br>2. CLI 省略 `--template` 时保持兼容契约，写入 `template: Some(Basic3D)`。 | `hub-ui-fixed.log`<br>`background-report.json`（`cli_default_basic3d`） |
| `HUB-T02` | 1. 在 `1120×720` 与 `840×600`（`100%`／`150%` DPI）下检查四张模板卡与空态页。<br>2. 分别点击 `{id}::badge` 与 `{id}::summary` 子节点。 | 1. 弹窗内呈 `2×2` 等宽网格（`card = 52 px`），`2D`（`#38BDF8`）、`PX`（`#34D399`）、`3D`（`#C792EA`）、`EMP`（`#94A3B8`）微章均为 `34×16 px`，标题与单行简介（`ellipsis: true`）无跨卡溢出。<br>2. 子节点点击准确冒泡至父 `TemplateCard_*` 并切换模板；`HubEmpty::description` 显示四模板完整引导文案。 | `hub-ui-fixed.log`<br>`crates/me-hub/src/new_project_modal.rs` |
| `HUB-T03` | 1. 在 `680×560` 与 `640×480`（离屏 `100%`／`150%` DPI）展开 `NewProjEngineChoices` 并触发双行路径／错误文案。<br>2. 在 Windows `144 DPI`（`150%`）下将真实 `MEngine Hub` 调整至 `680×560` 与 `640×480` 逻辑尺寸。 | 1. `< 760 px` 自动切换 `1×4` 单列：`680×560` 下 `card = 44 px`（极端总高 `521 px <= 560 px`），`640×480` 下 `card = 37 px`（极端总高 `451 px <= 480 px`）；四卡及 `Cancel / Create Only / Create & Open` 全部位于视口内且中心命中通过。<br>2. Windows `144 DPI` 实机窗口客户区精确为 `1020×840` 与 `960×720` 物理像素。 | `hub-ui-fixed.log`<br>`desktop.json`（`window_680x560`、`window_640x480`） |
| `HUB-T04` | 1. 在向导内执行 `Tab`／`Shift+Tab`、宽窗 `2×2` 四向键、窄窗 `1×4` 上下环绕、`Space`／`Enter`、`Escape`。<br>2. 注入 `ime.composing = true`（`preedit = "星海"`）后发送导航键。<br>3. 在 `640×480 @ 144 DPI` 实机窗口用系统输入队列执行全键盘建项。 | 1. 焦点环隔离背景列表，聚焦卡片与输入框绘制 `1.5 px` `#F472B6` 焦点环（空名称时红框 `#F87171` 与外圈焦点环同显）；切换卡片或引擎立即更新 `draft` 并清空 `modal_error`；`Escape` 先收起引擎下拉，再按关闭向导并返焦 `HubNewProjectBtn`。<br>2. IME 组字期间拦截 `Tab / Enter / Space / Escape`，不误切焦点或提交。<br>3. 实机最小窗按 `Ctrl+N -> Tab -> Down -> "nativewizard" -> Tab×6 -> Enter` 成功创建 `Some(Pixel2D)`。 | `hub-ui-fixed.log`<br>`desktop.json`（`keyboard_wizard`） |
| `HUB-T05` | 1. 通过 Hub 与 CLI 创建中文工程 `"pixel-2d 中文 项目"` 与 `"像素 星海工程"`。<br>2. 检查文件数、资产 GUID 重盐化、列表微章，并在 `1280×720` 与 `1024×768` 启动 Editor／Player。 | 1. 精确生成 `13` 个文件（不含 `assets/models`），`9` 个新建工程的 `25` 个资产 GUID 全部唯一且无模板源 GUID 残留；列表显示 `36 px` `PX`（`#34D399`）微章，详情显示 `Schema v1 · Pixel 2D`。<br>2. Player 首帧：`1280×720` 为 `4×` 满幅（黑边 `[0,0,0,0]`），`1024×768` 为 `3×` 整数缩放与 `bars_lrtb = [32, 32, 114, 114]`（`[0,0,0,255]`），两档均通过 `12` 个颜色样本、`4×4` 像素块及固定 `hud_bounds = [12, 12, 292, 60]` 校验；后台（`PID 72280 / 70708 / 33644`）与实机窗口（`PID 72300 / 66968`）均匹配 `Ready`。 | `background-report.json`（`pixel2d_frames_and_launch`）<br>`desktop.json`（`windowed_launches`） |
| `HUB-T06` | 1. 通过 Hub 与 CLI 创建中文工程 `"empty 中文 项目"` 与 `"空白 星海工程"`。<br>2. 检查文件数、微章截断、详情告警，执行 Player 双分辨率首帧、Editor 保存重开及 `me-cli cook / build`。 | 1. 精确生成 `3` 个文件（`meproject.ron`、`Main.mscene.ron` 与 `.meta`），`script_entry = ""`；列表 `36 px` `"EMP"`（`#94A3B8`）微章在 `100%`／`150%` DPI 下零省略号截断，详情显示 `Schema v1 · Empty` 且不挂载 `HubScriptMissing`。<br>2. Player 在 `1280×720` 与 `1024×768`（含省略 `--scene` 默认启动）首帧均为 `draws = 0`、`unique_colors = 1`、纯色 `[33, 41, 51, 255]`；Editor 保存重开与 CLI `cook / build` 通过且纹理、网格、三角形计数均为 `0`；后台（`PID 73220 / 62444 / 26140`）与实机窗口（`PID 55900 / 78236`）匹配 `Ready`。 | `background-report.json`（`empty_frames_editor_cook_build`）<br>`desktop.json`（`windowed_launches`） |
| `HUB-T07` | 通过向导与 CLI 创建 `"2d 中文 项目"`（`Canvas 2D`）与 `"3d 中文 项目"`（`Basic 3D`）并启动 Editor／Player。 | `Canvas 2D` 生成 `13` 文件、`12` 实体，`(640, 666)` 点击精确触发 `1` 次回调并改变画面（Editor `PID 63168`、Player `PID 65256 / 76000` `Ready`）；`Basic 3D` 生成 `5` 文件、`4` 实体、`draws = 2`（Editor `PID 68000`、Player `PID 78024` `Ready`）。 | `background-report.json`（`regression_2d_3d`）<br>`hub-ui-fixed.log` |
| `HUB-T08` | 1. 输入 12 层深层中文含空格父目录 `"超长的 中文工作目录 0..11"`。<br>2. 将目标指向已存在的空目录与含哨兵文件目录并尝试创建。 | 1. `NewProjTargetPreview` 剥离 `\\?\` 前缀并以 `...` 中段省略，尾部完整保留 `<Folder Name>\meproject.ron`（`640×480` 下双行保留 `<long_folder>\nmeproject.ron`）。<br>2. 目标目录已存在时，`NewProjFolderInput` 呈 `#F87171` 红框，预览区显示 `DestinationExists`，双创建按钮置灰禁用并移出焦点环；CLI 与 Hub 共 `4` 次冲突探测均返回 Exit `3`，原目录与 `Catalog` 零变更。 | `background-report.json`（`conflict_protection`）<br>`hub-ui-fixed.log` |
| `HUB-T09` | 1. 触发 `state.create` 进入 `draft.busy == true` 期间发送点击、按键与关窗事件。<br>2. 选用模拟旧版 CLI（对 `pixel-2d` 与 `empty` 返回退出码 `2`）创建，随后切换候选引擎重试。 | 1. 忙态下 `NewProjTargetPreview` 显示 `"Creating project via me-cli…"`，焦点环清空，`input::activate`、`input::key` 与 `HubWindow::close` 阻止点击、`Tab / Arrow / Enter / Escape` 及关窗。<br>2. 旧 CLI 拒绝时映射 `UnsupportedTemplate`（Hub Exit `4`），磁盘与 `Catalog` 零残留，`NewProjectModal` 保持打开并完整保留 `name / parent / folder / template / engine` 草稿；切回候选引擎后直接创建成功。 | `background-report.json`（`legacy_cli_unsupported_template`）<br>`cargo-test-fixed.log` |
| `HUB-T10` | 1. 使用仅含 CLI 缺 Editor 的替身安装执行 `Create & Open`。<br>2. 对 `"pixel-2d 中文 项目"` 与 `"empty 中文 项目"` 注入损坏启动场景触发 `SceneLoadFailed`，修复后点击 `HubRetryLaunch`。 | 1. 脚手架落盘后立即关闭 `NewProjectModal`，新工程选中于 `Recent Projects` 首位且 `last_opened_at == None`，右侧自动展开 `HubProjectDetails` 显示 `LaunchDiagnosticsCard` 与 `HubRetryLaunch`（`EngineUnavailable`／`SceneLoadFailed`）。<br>2. 修复后点击 `HubRetryLaunch`（`PID 10444 -> 72280`、`PID 67336 -> 73220`），Hub 核验匹配 PID、构建身份、工程根目录与启动场景的 `Ready` 回执后，才写入 `last_opened_at`。 | `background-report.json`（`scene_load_failed_recovery`）<br>`hub-ui-fixed.log` |
| `HUB-T11` | 将已登记工程 `meproject.ron` 与 `Catalog` 的 `Some(Pixel2D)` 改写为未知单元枚举 `Some(FutureVr)`，另测字符串字面量错误。 | 未知单元变体前向兼容降级为 `template: None`，工程保持 `Available`，列表微章显示 `36 px` `MUTED` `"PRJ"`，详情显示 `"Schema v1 · Existing project"` 且不重写原清单；字符串类型错误仍按清单类型错误拦截。 | `hub-ui-fixed.log`<br>`cargo-test-fixed.log` |
| `HUB-T12` | 运行 `me-hub ui-selfcheck`、Rust 定向单测、`verify-native-hub-templates.py`、`check-arch.py` 与 `check:asset-meta`。 | `ui-selfcheck` 通过 `HP-01 ~ HP-06` 与 `HUB-T01 ~ T11`（产出 `29` 张离屏图，退出 `0`）；Rust 定向测试 `27 passed, 0 failed`；集成夹具 `10 passed, 0 failed`；架构门禁与 `.meta` 检查全部通过。 | `hub-ui-fixed.log`<br>`hp-results.txt`<br>`cargo-test-fixed.log`<br>`background-report.json` |

- **核心交互与恢复机制专项核查结论**：
  1. **模板选择与窄窗自适应**：宽窗（`>= 760 px`）维持 `2×2` 等宽卡片，窄窗（`680×560`、`640×480`）自动折叠为 `1×4` 紧凑单列并收紧内边距；微章色板、单行省略与子节点点击冒泡在 `100%`／`150%` DPI 下均无遮挡或热区丢失。
  2. **键盘焦点流、方向键与中文工程名**：焦点环严格限定在 `NewProjectModal` 内部，宽窄窗方向键分别按二维网格异或跳转与一维循环切换；UTF-8 中文含空格工程名（如 `"像素 星海工程"`、`"空白 星海工程"`）同步派生合法文件夹名，且 `ime.composing` 组字期完全隔离快捷键误触。
  3. **生成进度忙态锁定**：`draft.busy == true` 期间预览栏切换为 `"Creating project via me-cli…"`，同步清空焦点环并封锁取消按钮、`Escape` 与窗口关闭事件，杜绝并发重复建项或半成品中断。
  4. **三类失败隔离与草稿恢复**：建项前目录冲突（`DestinationExists`，Exit `3`）实时红框拦截；建项中旧 CLI 不支持模板（`UnsupportedTemplate`，Exit `4`）零残留回滚并保留全部表单草稿；建项后 `Create & Open` 启动失败（`EngineUnavailable`／`SceneLoadFailed`）不再退回新建弹窗，直接转入 `HubProjectDetails` 的 `LaunchDiagnosticsCard` 供 `HubRetryLaunch` 原地恢复，且 `last_opened_at` 严格门控于匹配 `Ready` 回执之后。

- **独立 Windows 会话 6 项原生桌面操作覆盖状态与待测原因**：
  1. **① 选择器打开（已实测覆盖）**：在 Windows `144 DPI` 实机 `MEngine Hub`（`960×720` 物理客户区）通过系统输入队列激活 `NewProjBrowseBtn`，确认 `IFileOpenDialog`（`FOS_PICKFOLDERS`）原生模态文件对话框（窗口类 `#32770`）正常弹出（见 `desktop.json` 中 `file_dialog.class == "#32770"`）。
  2. **② 取消返焦（已实测覆盖）**：关闭／取消 `#32770` 原生对话框（`HRESULT 0x800704c7` -> `Ok(None)`）后，确认对话框退出（`closed == true`），前台焦点归还 `MEngine Hub` 且 `NewProjBrowseBtn` 后续 `Tab` 键流转与草稿字段无丢失（见 `desktop.json`）。
  3. **③ 选择后路径回填（回调逻辑已单测覆盖，真实 `#32770` 目录树点击确认待独立桌面会话补验）**：`window.rs` 中 `SIGDN_FILESYSPATH -> draft.pick_parent(path)` 回填 `NewProjParentInput`、保留 `manual_folder` 及清除 `modal_error` 已由代码与状态机验证；因当前宿主仅单活动控制台会话（`Session 1`），未注入跨进程 Shell 目录树鼠标点击以免抢占活动桌面焦点。
  4. **④ 物理拖拽（`SetWindowPos` 真实 `680×560`／`640×480` 客户区已实测，真实鼠标按住 `HubDragTitle` 拖移与 `5.0 * scale_factor` 八向缩边手势待独立桌面会话补验）**：无边框 `with_min_inner_size(640×480)` 与 `1020×840`、`960×720`（`@ 144 DPI`）真实 HWND 客户区已由 `desktop.json` 验证；真实物理鼠标左键拖拽标题栏及窗口边缘缩放手势需独占光标，留待独立交互桌面会话执行。
  5. **⑤ 跨屏 DPI（本机 `144 DPI` 实机窗口＋离屏 `100%`／`150%` 双档已实测，跨显示器动态 `WM_DPICHANGED` 待多屏独立桌面会话补验）**：当前宿主仅连接单台物理显示器（`3840×2160 @ 150%`），受单屏硬件限制无法触发跨屏 `ScaleFactorChanged` 实时切换，需在具备 `100% + 150% / 200%` 双显示器的独立会话补验。
  6. **⑥ 系统 IME（离屏 `ime.composing`／`preedit` 组字拦截、`set_ime_cursor_area` 接线与 UTF-8 中文工程落盘已实测，真实微软拼音 TSF 候选窗跟随与 `Esc` 取消预编辑待独立桌面会话补验）**：`WindowEvent::Ime` 组字宽度预留与按键归属已在 `HUB-T04` 验证；真实系统输入法浮动候选窗渲染位置与实机按键组合需在独立交互桌面会话人工走查。

- **批次计数说明**：本条为固定候选 `ca2d348`（对应批次 12 台账 `0b1e141`）的模板选择与新建工程反馈走查回执，不单独增加功能测试批次计数（批次 12 保持 **3/3**）。

### 批次 12 Windows 长路径启动回执修复（`task_f2231b7b`）

针对 `task_7231df7a` 在 `ca2d348` 上复现的 Windows 长路径故障。171 字符状态目录下，`result.ron` 的绝对路径为 224 字符，实际写入用的同目录暂存路径为 270 字符。原先未转换的暂存路径在 Windows 独占重命名时触发 `WriteFailed`（Win32 错误 3）。`crates/me-project/src/publish.rs` 在调用 `MoveFileExW` 前将源和目标转为绝对路径，并为达到 Windows 传统长度上限的普通本地及 UNC 路径补上扩展长度前缀。仍先完整写入并同步数据，再用单次独占重命名发布。Hub 仍按 schema、PID、角色、版本、构建、工程及场景匹配回执。

**修复专项后台验证 8/8 通过。** 固定源码输入为 `180cd8037d83cb0e087dd0e0e48fbda70f3fdc5b` 加发布器 Git blob `a058e9ded70ccd1d47667712003e9d22ab099eb9`。Windows x64 Debug 构建标识为 `batch12-receipt-a058e9ded70ccd1d47667712003e9d22ab099eb9`，四个程序的 SHA-256 在矩阵前后一致。

| 状态目录／最终回执／暂存文件（绝对路径 UTF-16 长度） | Editor | Player |
| --- | --- | --- |
| 108／161／207 | Ready 的 Hub／子进程退出 0／0。缺文件的 SceneLoadFailed 为 5／1。 | Ready 的 Hub／子进程退出 0／0。缺文件的 SceneLoadFailed 为 5／1。 |
| 171／224／270 | Ready 的 Hub／子进程退出 0／0。缺文件的 SceneLoadFailed 为 5／1。 | Ready 的 Hub／子进程退出 0／0。缺文件的 SceneLoadFailed 为 5／1。 |

全部场景通过 `me-hub.exe --state-dir <绝对状态目录> project open <Empty 工程> --target editor|player --engine <固定安装> --headless` 运行。失败组在真实子进程通过路径预检后、调用 Windows 文件读取前移走同一个场景文件，日志确认文件不存在（Win32 错误 2），Hub 接收包含子进程真实 PID 的匹配 `Failed` 回执并报告 `SceneLoadFailed`。场景在启动前即不存在的两个对照仍由 Hub 预检报告 `StartupSceneMissing`，退出 3。各尝试目录均无残留暂存目录，表内暂存长度按固定的 32 字符随机目录名计算。

构建和复验命令如下。用新的运行目录名可重复执行探针，脚本会生成独立的状态目录和临时安装清单。

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/batch-12/task_f2231b7b'
$env:MENGINE_BUILD_ID = Get-Content "$proof/build-id.txt"
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo build --locked --offline -p me-hub -p me-cli -p me-editor -p me-player --message-format=short
cargo test --locked --offline -q -p me-project
cargo clippy --locked --offline -p me-project --all-targets --no-deps --message-format=short -- -D warnings
python -X utf8 "$proof/verify.py" run-05
```

四条命令均退出 0。项目测试 4 通过、0 失败，包含超过 260 字符的最终回执、拒绝覆盖和暂存清理。逐进程命令、绝对路径、回执、退出码及四程序指纹见 `tmp/docs-artifacts/testing-batches/batch-12/task_f2231b7b/run-05/report.json`，同目录保存各组输出；上一级保存构建、测试和 Clippy 日志。该修复归入原批次，计数保持 **3/3**，独立复验结论及原生待测项见下节。

### 批次 12 独立复验与结算（`task_7e23c390`）

**后台验收通过，功能计数 3/3。** 依据 `task_03c99a2b` 独立 QA 回执，固定修复候选为 `213b2a272bf2306822f24e0369c2486c697acbff`，独立构建为 Windows x86_64 Debug，构建标识 `batch12-213b2a2-win64-qa1`。Windows 长路径发布阻塞已关闭，`DESK-HUB-01`～`DESK-HUB-04` 仍待测。证据根目录为 `tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/`。[QA 回执](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/receipt.md) · [结算摘要](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/settlement.json)

四个候选程序在复验前后的 SHA-256 一致，清单也记录了实际安装路径及文件大小。[二进制清单](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/binaries.json)

| 程序 | SHA-256 |
| --- | --- |
| `me-hub.exe` | `f458fe3d4c20a1b8e23b2c48e27b422fe80288553bf549e8bdc5029de38cb72c` |
| `me-cli.exe` | `f6991ec72c47a1a47b28bfba8a28990411c581b1b72d45f3dd38cbdcdee01015` |
| `me-editor.exe` | `e24e89dcf0cf782abe6e503f8acb71aeff538b2877c3c00b923ab56be944ff35` |
| `me-player.exe` | `ab1c56099fcb40f1cd9bf46b9e7851f25044beb758431208aa756ba8d2d4b6a8` |

以下三条实际执行入口均退出 `0`。构建在证据目录下的 `candidate/` 执行，构建产物位于同级 `cargo-target/debug/`。后两条命令中的 `$proof` 指向上述证据根目录。[构建日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/build.log) · [定向回归完整参数与退出码](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/commands.json)

```powershell
cargo build --locked --offline -p me-cli -p me-hub -p me-editor -p me-player --message-format=short
python -B -X utf8 "$proof/verify-matrix.py"
python -B -X utf8 "$proof/run-affected.py"
```

矩阵用候选 CLI 执行 `me-cli.exe new <工程> --template empty` 创建夹具，再逐组执行 `me-hub.exe --state-dir <状态目录> project open <工程> --target <editor 或 player> --engine <候选安装目录> --headless`。缺失组在实际子进程读取时移走场景，运行后恢复。逐组完整参数、磁盘回执、Windows 实际进程退出码和子进程日志均有记录。[八组执行矩阵](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/matrix.json)

| 状态目录／最终回执／暂存路径 UTF-16 长度 | 角色 | 有效场景，Hub／子进程退出码 | 缺失场景，Hub／子进程退出码 |
| --- | --- | --- | --- |
| 108／161／207 | Editor | `Ready`，`0/0` | `SceneLoadFailed`，`5/1` |
| 108／161／207 | Player | `Ready`，`0/0` | `SceneLoadFailed`，`5/1` |
| 171／224／270 | Editor | `Ready`，`0/0` | `SceneLoadFailed`，`5/1` |
| 171／224／270 | Player | `Ready`，`0/0` | `SceneLoadFailed`，`5/1` |

**矩阵 8/8 通过、0 失败。** 四份 `Ready` 和四份预期的 `Failed` 回执齐全，schema 版本、真实 PID、角色、引擎版本、构建标识、工程根目录和相对场景路径共 **56/56** 字段匹配。八组均无 `WriteFailed` 和暂存目录残留。状态目录及最终回执按实际路径计量，暂存路径按实际父路径、固定 32 字符目录 ID 和 `data.ron` 计算。

| 受影响回归 | 实测结果 | 证据 |
| --- | --- | --- |
| `hub-template.py` 调用 `verify-native-hub-templates.py` | 10 通过、0 失败，13 份回执。覆盖四模板双端 Ready、两组故障恢复、Pixel 2D 两档首帧及 Empty 保存重开。 | [模板报告](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/hub-fixture/run-modfozn5/report.json) |
| `me-hub.exe ui-selfcheck` | 退出 `0`，四卡模板断言、HP-01～06 和 H1～H10 通过，生成 29 张离屏图。 | [Hub 日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/hub-ui.log) |
| `verify-canvas-platformer-sample.py --skip-benchmark` | Editor 43 通过、0 失败，CLI cook 通过，Player 键鼠和手柄通关，双端关键帧 4/4 一致。 | [横版样例报告](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/platformer/summary.json) |
| `me-editor.exe --nographics --verify-script-debugger` 与 Player TypeScript 离屏四帧 | 双端退出 `0`，S1～S9 全部通过，20 轮本地 DAP p95 为 12.790 ms。 | [Editor 日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/editor-script-debugger.log) · [Player 日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/player-typescript.log) |
| `cargo test --locked --offline -q -p me-project` | 4 通过、0 失败，覆盖超过 260 字符的最终回执、拒绝覆盖和暂存清理。 | [单测日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/project-unit-tests.log) |
| `python scripts/check-arch.py` | 退出 `0`，检查 23 个 crate，有 14 条软警告。 | [架构日志](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/architecture.log) |

复用独立 QA 已核对的基线。`ca2d348` 的故障对照、150% DPI 窄窗、系统输入队列建项、文件夹选择器打开与取消及四次原生窗口 Ready 均保留原候选归属。脚本调试的真实 VS Code 断点、跨文件单步、局部变量和 Player TCP 零监听记录归 `c34ca78`，横版样例 1440p 性能记录归 Release 候选 `54ef5c7`。固定修复候选中的共享运行时及发布器受影响主链已按上表复跑。[源码范围与复用指纹](../tmp/docs-artifacts/testing-batches/batch-12/task_03c99a2b/source-and-reuse.json) · [原候选故障对照](../tmp/docs-artifacts/testing-batches/batch-12/task_7231df7a/receipt.md) · [模板原生回执](../tmp/docs-artifacts/testing-batches/native-hub-extra-templates/desktop.json) · [VS Code 回执](../tmp/docs-artifacts/task_fd2cf63a/vscode-receipt.json) · [横版样例历史性能](../tmp/docs-artifacts/testing-batches/canvas-platformer-sample/task_7ec1ce7d/fixed-54ef5c7/summary.json)

本轮原生交互执行 **0/4**。四项继续在有真实键鼠输入的独立 Windows 桌面验证，使用独立状态目录启动 `me-hub.exe --state-dir <状态目录>`。`DESK-DBG-01`～`DESK-DBG-03` 沿原队列跟踪。[桌面恢复步骤与判据](../tmp/docs-artifacts/testing-batches/native-hub-polish/task_16ff1e2d/receipt.md)

| 原生项 | 状态 | 补验条件及判据 |
| --- | --- | --- |
| `DESK-HUB-01` 原生文件选择 | 待测 | 准备有有效清单的工程，分别选择目录和 `meproject.ron`，核对路径回填及取消后焦点返回发起控件。 |
| `DESK-HUB-02` 无边框拖动与缩放 | 待测 | 用真实鼠标拖动标题栏、边和角，核对窗体移动、缩放及 640×480 逻辑客户区下限。 |
| `DESK-HUB-03` 跨屏动态 DPI | 待测 | 需双屏，分别设置为 100% 和 150% 或 200%，窗口往返跨屏后核对布局、点击命中与滚轮分区。 |
| `DESK-HUB-04` 系统中文 IME | 待测 | 启用微软拼音，核对候选窗定位、选词仅提交一次、Esc 取消预编辑且保留已提交文本和弹窗。 |

## v2 批次 13 · 双端 CanvasGroup 合成与输入门控（`task_79893066`）

实现与固定 Release 候选为 `37cbd9486a05f3f1ca7e5955c1b92c9cbec332c6`，本项计入批次 13 **1/3**。合入场景与事务 `2bb2bb4`、QuickJS `52ae3be`、共享运行态 `a9955db`、Inspector `b07b3df`、夹具 `a95d254`。范围为 `crates/me-{scene,script,ui,ui-bridge,gpu,editor,player}/`、`assets/canvas-group/` 和 `scripts/check-canvas-group.py`。核对 [CanvasGroup 规格](designs/canvas-group.md) 与 [cf139b4 获批 UE 规格](designs/canvas-group-ue.md)。

Editor Game 与 Player 共用祖先链上的 Alpha 乘算、交互门和射线门。豁免组从自身作者值重新计算子树。按钮、Slider、Toggle 声明式写入复用同名目标解析，QuickJS 写入随成功回调提交。屏蔽层点击会清除旧焦点并拦底层点击与滚动。双端按顺序处理同一事件批中先输入的普通文本和后到的 IME 预编辑。写入版本顺延至 `MSCENE18`，保留 v2～v17 归档读取。

| 走查 | 固定候选实测 |
| --- | --- |
| CG-01～CG-03 | 双入口挂载、防重、补 RectTransform 并单次撤销，Alpha 滑条逐步刷新、一次撤销、Escape 回滚，以及数值钳制和非法输入反馈通过。 |
| CG-04～CG-07 | 四态反馈、祖先归因与恢复入口，200 px Inspector 的滑轨、输入框、胶囊、按钮几何与命中，Scene 隐形／穿透节点拾取和 Game 输出隔离通过。 |
| CG-08～CG-09 | 双端在 1280×720、960×540 的 G0～G23 均对齐 28 行事件真值。隐形区拦截、屏蔽／穿透、嵌套 Alpha 像素和 7 个滚动偏移检查点通过。两组失效当帧取消，偏移保持 48 px，松手无串击。 |
| CG-10 | 合成预编辑中断时保留 `Hero!`、丢弃 `zhang` 并撤销 IME 请求。焦点同帧移到豁免按钮，继而移到组外后备按钮，两次确认各触发一次。 |
| CG-11 | 移除／撤销、作者值保存重开、Play／Stop 快照、脏标与恢复像素通过。 |
| CG-12 | Canvas 2D、裁剪／滚动／输入、焦点导航三份旧场景无 CanvasGroup。Editor 往返后首末帧 RGBA 与输入轨迹一致，亦与 `c34ca78` 的旧 Player 一致。冻结 MSCENE17 二进制和旧 Prefab 默认无组件，Fitter、标准控件字段及绑定往返保真。 |
| 标准控件补测 | 双端两档 C0～C31 使用实际 Slider／Dropdown。Slider 在两类门失效时单次取消并保留末值，Dropdown 清理失效指针捕获和遮挡层，射线关闭时保持键柄可操作。回调计数、焦点迁移和浮层像素采样通过。 |

AMD Radeon RX 6800 XT / Vulkan 上的 Release 构建、验收脚本与 39 个子进程均退出 0。六包测试 402 通过、0 失败、2 项忽略。架构检查退出 0（14 条文件行数软警告），资产侧车和差异检查退出 0，夹具 10 对资产侧车通过唯一性检查。

```powershell
cargo build --locked --offline --release -p me-editor -p me-player -p me-cli --message-format=short
cargo test --locked --offline -q -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player --all-targets
python scripts/check-canvas-group.py --verify --baseline-player tmp/docs-artifacts/testing-batches/canvas-group/baseline-player.exe
python scripts/check-arch.py
npm run check:asset-meta
git diff --cached --check
```

执行时 `--baseline-player` 指向已核对指纹的 `c34ca78` Release Player 副本。复跑旧版对照时可提供同一候选的旧版二进制。验收命令、退出码、程序指纹、逐步状态和像素摘要见 `tmp/docs-artifacts/task_79893066-receipt.json`。五个交付 worktree 和临时项目、抓帧、旧版二进制副本已回收。

待批次验证包括 Windows 原生中文 IME 候选窗同帧收起、鼠标拖出主窗口松手、实体手柄及桌面视觉走查。当前分支已核对 `RectMask2D` 和 `UiImage.clip_children` 裁剪路径。纹理 Alpha `UiMask` 与 `Stencil8` 的联动待 [图像遮罩规格](designs/canvas-image-mask.md) 对应实现合入后验证。
### CanvasGroup 配置与输入反馈走查回执（`task_ec716418`）

- **固定候选与零差异复用核验**：
  - **固定候选与基线**：候选提交 `37cbd9486a05f3f1ca7e5955c1b92c9cbec332c6`（`37cbd94`），对照获批 UE 规格 [canvas-group-ue.md](designs/canvas-group-ue.md)（`cf139b4`）、系统规格 [canvas-group.md](designs/canvas-group.md) 与批次 13 台账（`b9ca54f`）；历史回归基线为 `c34ca787c898af041fafb67fad92a0a184d6fd21`。
  - **零差异与指纹校验**：执行 `git diff 37cbd94..HEAD` 核查 `crates/me-{ui,ui-bridge,scene,script,player}`、`inspector_canvas_group*`、`headless_canvas/canvas_group*`、`rect_tool*`、`canvas_nav_gizmos.rs`、`assets/canvas-group/` 与 `scripts/check-canvas-group.py` 均为 **`0` 差异**；候选 Release 二进制哈希与 `tmp/docs-artifacts/task_79893066-receipt.json` 完全一致（`me-editor.exe`: `2cd8652d3f3b5c168483ba7349f6571af5a3fcbf64a339d735265bf1b270f9f1`；`me-player.exe`: `01144155c73817bc51c066d947a28030cdc25312812e37538e65039801bc31f5`；`me-cli.exe`: `a9fbe688efc00b74927bf75d3d535fbb2828648f09321eb6974694b3ca992847`；`baseline-player.exe`: `0466ffae2a46a6350e0f7baae0d37c2fe8798ad52499c6b1ee501c551d2be00c`），按规则复用匹配的双端离屏实测证据。
  - **自绘门禁核对**：`inspector_canvas_group.rs`（`309` 行）、`inspector_canvas_group_actions.rs`（`213` 行）、`headless_canvas/canvas_group.rs`（`167` 行）均严守单文件门禁；全部按钮、滑轨、输入框、胶囊与微章内部子节点均带 `"::"` 命中冒泡；`1.0 px` 分隔线、`4.0 px` 滑轨槽／填充及 Scene 选中线框显式设置 `corner_radius: 0.0`。

- **`CG-01 ~ CG-12` 与 `C0 ~ C31` 逐项走查记录**（实测回执 `tmp/docs-artifacts/task_79893066-receipt.json`，GPU：`AMD Radeon RX 6800 XT / Vulkan`）：

| 编号 | 复现步骤与 `cf139b4` UE 预期 | 固定候选 `37cbd94` 实际界面与双端反馈 | 源码与实测证据锚点 |
| --- | --- | --- | --- |
| `CG-01` | 从顶栏 `Component > UI` 与 `Add Component > UI` 向空实体挂载 `Add2D_CanvasGroup`，复查重复添加置灰与单步 `Ctrl+Z / Ctrl+Y`。 | **通过**。单笔 `"Add Canvas Group"` 事务同步补齐 `RectTransform::default()` 与默认 `(1.0, T, T, F)` 并展开 `Fold_CanvasGroup`；二次打开菜单呈 `_Disabled_` 置灰 `"Already added"`（点击 `0` 事务）；单次 `Undo / Redo` 同步撤回与恢复两组件。 | `canvas_menus.rs` · `inspector_canvas_group_actions.rs` · `receipt.editor_checks[0]` |
| `CG-02` | 按住 `#310 S3_Nested_OuterGroup` 的 `CanvasGroupAlphaSlider` 连续拖动 `0.4->0.3->0.2` 松手并 `Undo/Redo`；再次拖至 `0.7` 按 `Escape`（及切选／失焦／进 `Play`）。 | **通过**。拖动期 Scene／Game 实时更新 `#320` 半透明亮度，豁免孤岛 `#330` `(912,224)` 保持 `[0,231,231,255]` `±0` 不变且撤销栈 `0` 增长；松手精确合并为 **`1` 笔** `"Edit Canvas Group Alpha"`；中途 `Escape`、窗口失焦、切选或进 `Play` 当帧回滚初值且 `0` 事务。 | `inspector_canvas_group_actions.rs` · `authoring.rs` · `receipt.editor_checks[1]` |
| `CG-03` | 在 `CanvasEdit_CanvasGroupAlpha` 依次输入提交 `"0.125"`、`"1.5"`、`"-0.2"`、`"-0.0"` 与非法 `"abc"`。 | **通过**。`"0.125"` 保留三位小数；`"1.5"`／`"-0.2"` 钳制为 `1.00`／`0.00`；`0.0` 下提交 `"-0.0"` 归一为 `+0.0`（位模式 `0`）且 `0` 冗余事务；输入 `"abc"` 实时描 `pk::ERR` 红框，`Enter` 拒绝写入、触发 `200 ms` 红框闪烁回显原值且 `0` 事务；`Tab` 顺序正常。 | `inspector_canvas_group.rs` · `canvas_group_math.rs` · `receipt.editor_checks[1]` |
| `CG-04` | 依次选中 `#102` `(0,T,T,F)`、`#202` `(0.6,F,T,F)`、`#220` `(0.5,F,F,F)`、`#330` `(0.8,T,T,T)` 及 `(1,T,F,F)`，核对四态胶囊、Hierarchy 微章与 Scene 角标。 | **通过**。单位元态折叠单行灰字；四类降权精确呈现 `2×2` 胶囊（`Visible / Clickable / Blocks / Focusable`）；Hierarchy `15 px` 五态微章（`Group`、`Group·50%`、`Group↑`、`Group·Shield`、`Group·0%`／`Group·Pass` 及 `< 220 px` 缩写 `CG / CG↑ / CG! / CG∅`）与 `"scene_view::cg_tag"` 语义色逐项对齐。 | `inspector_canvas_group/feedback.rs` · `panels.rs` · `receipt.editor_checks[2]` |
| `CG-05` | 选中嵌套子组 `#320` 与无组件受控子按钮 `#203`，核对归因链、局部消歧、源跳转与一键豁免／恢复。 | **通过**。`#320` 并列作者值 `(0.50,T,T,F)` 与有效态 `(0.25,F,F)`，列出乘式与约束源 `#310`；`#203` 在 `Fold_Rect` 下方渲染 `CanvasGroupInheritedBanner` 消歧 `"Local Interactable is On, but overridden to Disabled by 'S2_BlockerA_Group' (#202)"`；`Ping` `0` 事务跳源，`Exempt This Node` 单笔事务挂载 `(1,T,T,T)` 且 `Ctrl+Z` 单步还原。 | `inspector_canvas_group.rs` · `inspector_2d.rs` · `receipt.editor_checks[2]` |
| `CG-06` | 在 `880×640` 窗口将 `InspectorBody` 收窄至 `200.0 px`，测量 `#320` 与挂 `SetCanvasGroupState` 的 `#510` 全部控件盒模型与中心命中。 | **通过**。净宽 `184.0 px`、右留白恒为 `8.0 px >= 6.0 px`；`Alpha` 拆为首行 `64.0 px` 数值框＋次行 `184.0 px` 全宽滑轨；`"Ignore Parent Groups"` 单行完整无截断；四态胶囊精确 `88×20 px`，三枚恢复钮单列 `184×24 px` 堆叠；`SetCanvasGroupState` 覆写区零越界且中心 `hover_name` 全部命中。 | `authoring.rs::narrow` · `inspector_canvas_group/tests.rs` · `receipt.editor_checks[2]` |
| `CG-07` | 在 Scene 2D（`view_id=0`）点选全透明 `#103` 与穿透 `#221`，开启 `Nav Flow` 检查组禁用显式目标，对比 `Game`（`view_id=2`）与 `me-player`（`view_id=1`）。 | **通过**。`rect_tool::pick` 直接命中 `#103` 与 `#221`，橙框与 `6×6 px` 手柄恒 `alpha=1.0`、`corner_radius=0.0`，左上挂载 `"scene_view::cg_tag"`；`Nav Flow` 对组禁用显式目标绘琥珀虚线与 `"Disabled by Group"`（零误报红 `Missing`）；`Game` 视口零叠层泄漏，选中前后帧逐像素相等。 | `rect_tool.rs` · `canvas_nav_gizmos.rs` · `compositor.rs` · `receipt.editor_checks[3]` |
| `CG-08` | 在 `1280×720` 与 `960×540` 双端执行 `Main.mscene.ron` 的 `G0..G11`，核对隐形拦截、屏蔽／穿透、滚轮与四档嵌套 Alpha 色块。 | **通过**。`#103` 抑制颜色 Quad（`(256,128)==[32,160,240,255]` `±0`）且拦截点击与键盘确认（`Ghost=2, Under=0`）；`#202` 吞没点击并清焦；`#220` 点击与滚轮双穿透使 `#210` 上移 `64.0 px`（`540p` 物理 `48.0 px`）；`0.50 / 0.25 / 0.80 / 0.40` 四色块与参考块误差均为 **`±0`**。 | `canvas_draw.rs` · `canvas_pointer.rs` · `receipt.playback.{720p,540p}` |
| `CG-09` | 在双端双档执行 `G12..G19`：对 `#401` 与 `#411` 上拖 `48.0 px` 进入滚动捕获后，同帧分别置 `interactable=false`（`G13`）与 `blocks_raycasts=false`（`G17`）并继续拖动松手。 | **通过**。`G13` 与 `G17` 均当帧输出单次 `Canvas cancel: reason=ReceiverInvalid` 并锁存 `ScrollGesture::Suppressed`；未松手续拖与释放被吞没，两列表偏移严格定格 `48.0 px`（`normalized=0.76`），内外按钮 `0` 串击；`G15` 被模态盾吞没，`G19` 新点击正常穿透命中 `#420`（`count=1`）。 | `canvas_scroll.rs` · `canvas_input.rs` · `receipt.playback.{720p,540p}.group_steps[12..19]` |
| `CG-10` | 在双端双档执行 `G20..G23`：`#501` 同批注入 `Text("!")` 与 `ImePreedit("zhang")` 后，`G21` 置父组 `#500.interactable=false`，`G22` 按 `Enter` 触发 `#510` 自禁用，`G23` 按 `Space`。 | **通过**。`G20` 保序先提交 `"Hero!"` 再入 `Composing("zhang")`（`ime=true`）；`G21` 同帧弃 `"zhang"` 保 `"Hero!"`（`0` 额外回调，`ime=false`），第 1 级跳过 `#504` 迁焦豁免兄弟 `#510`；`G22` 确认 `#510` 自禁用后第 3 级按最小距离迁焦组外 `#530`；`G23` 确认 `#530`（被动迁入输入框保 `Selected`、重启用零抢焦单测全绿）。 | `canvas_nav_input.rs` · `canvas_focus.rs` · `receipt.playback.{720p,540p}.group_steps[20..23]` |
| `CG-11` | 编辑态移除 `#310` `CanvasGroup`、`Ctrl+Z` 撤销并保存重开 `Reopened.mscene.ron`；`720p / 540p` 跑完 `G0..G23` 后点击 `Stop`。 | **通过**。移除 `#310` 同帧将 `#320` 有效态翻为 `(0.50,T,T)`（像素 `137->188`），`Undo` 与 RON 重开均 `±0` 还原；`Stop` 后全部运行期修改清零，`scene_dirty == false`，恢复画面与 `Play` 前 `G0` 在双档分辨率下 `100%` 逐像素相等（`±0`），编辑撤销栈完好保留。 | `scene_ops.rs` · `authoring.rs::persistence` · `receipt.editor_checks[4,5,7]` |
| `CG-12` | 校验 `MSCENE17`／旧 `Prefab` 升级、`MSCENE18` 写出，三份旧 Canvas 场景相对 `c34ca78` Player 往返对照，以及 `720p / 540p` 28 行日志同构。 | **通过**。`canvas_group_v17.bin` 与 `v17` `Prefab` 升级无损（`ui_canvas_group == None`）；`canvas-2d-mvp`、`canvas-mask-scroll-input`、`canvas-focus-navigation` 在 `original / reopened / baseline` 三态的首末帧 RGBA SHA-256 逐字节全等；双端双档 `28` 行核心日志 `100%` 逐行同构。 | `format/legacy/v17.rs` · `check-canvas-group.py` · `receipt.legacy_rgba_sha256` |
| `C0~C31` | 在双端双档运行 `Controls.mscene.ron`：验证真实 `UiSlider`（`#701/#721`）与 `UiDropdown`（`#742/#762`）在 `!I_eff` 与 `!B_eff` 两类门失效下的取消、遮挡清理与键柄保留。 | **通过**。`Slider` 两类失效均仅发 `1` 次 `ReceiverInvalid` 并冻结末值 `75`，`!I_eff`（`C3`）迁焦，`!B_eff`（`C10..C13`）保焦并支持 `DPadLeft` 步进至 `50`；`Dropdown` 在 `!I_eff`（`C17..C19`）同帧关浮层清 `Blocker` 使新点击命中 `#740`，在 `!B_eff`（`C24..C31`）仅取消指针而保留浮层供 `DPadDown+South` 确认 `"Gold"`，且 `C31` 鼠标点击穿透浮层命中 `#760`。 | `canvas_slider.rs` · `canvas_dropdown.rs` · `receipt.playback.{720p,540p}.control_steps` |

- **独立会话原生输入与跨特性边界登记**（当前宿主为共用单活动控制台 `Session 1`，且 `Win32_PnPEntity` 枚举无物理游戏手柄接入；遵循不抢占前台焦点与不伪造硬件事件原则逐项如实登记）：
  1. **`DESK-CG-01` Windows 原生中文 IME 候选窗同帧收起（运行态与 `window.set_ime_allowed(false)` 双端接线已验证，待独立交互桌面会话实测）**：微软拼音等 TSF 候选浮窗依赖真实前台活动 HWND 键盘焦点，留待独立桌面会话输入拼音 `"zhang"` 展开系统候选窗并目视确认父组 `interactable = false` 同帧收起且保留 `"Hero!"`。
  2. **`DESK-CG-02` 物理鼠标拖出 Editor 主窗口外松手单次撤销（`AlphaDragSession`、面板外拖拽与 `CursorLeft` 保活已验证，待独立交互桌面会话实测）**：跨 HWND 外框的 Win32 `SetCapture / ReleaseCapture` 需移动物理鼠标光标跨越可见前台窗口边界，留待独立桌面会话实测窗外松手单笔 `Undo` 还原。
  3. **`DESK-CG-03` 实体手柄在 `blocks_raycasts = false` 下的 `Slider / Dropdown` 操作（`XInput`／DualSense 轮询与 `C12..C29` 合成回放已验证，待接入实体手柄的独立会话实测）**：本机当前无物理 Xbox／DualSense 控制器连接，待连接实体硬件后在前台窗口复核方向步进、`South` 确认与鼠标穿透并存体验。
  4. **图像 Alpha 遮罩跨特性边界**：`RectMask2D` 与 `UiImage.clip_children` 在父组 `effective_alpha == 0.0` 下对豁免子节点的裁剪正交性已核对通过；源纹理 Alpha `UiMask` 与 `Stencil8` 模板裁剪联动待 [canvas-image-mask.md](designs/canvas-image-mask.md) 对应实现合入 `rewrite/v2` 后验证。
- **批次计数说明**：本条为固定候选 `37cbd94`（批次 13 `task_79893066`）的配置与输入反馈走查回执，不单独增加功能测试批次计数（批次 13 保持 **1/3**）。

## v2 批次 13 · 双端 2D 固定与铰链关节（`task_94564d50`）

本任务计入批次 13，累计 **2/3**。基于 `c24419e` 合入共享求解 `1a8fcf0`、场景归档 `9bfc226`、QuickJS `f026070`、Editor 作者态 `85e48b0` 和双端夹具 `7a9a16b`，统一放置两条物理验证入口。覆盖 `crates/me-{physics,scene,script,editor,player}/`、`assets/physics-2d-joints/scenes/` 和 `scripts/verify-physics-2d-joints.py`。验收依据是 `6ed2d0f` 的 [关节系统规格](designs/physics-2d-joints.md) 和 [Inspector／Scene UE](designs/physics-2d-joints-ue.md)。

双端共用 Rapier2D 固定步。关节先于关联刚体移除，唤醒存活端。同一配对的锚点、角限、马达与碰撞开关原地更新。相对角以宿主相对连接刚体的逆时针方向为正，镜像缩放后的锚点由求解与手柄共用。新二进制写 `MSCENE19`，稳定 ID 贯通序列化、复制和撤销，目标删除时保留 `Missing(id)`。QuickJS 在回调成功后提交写入，下一次同步刷新物理状态。

| 走查 | 最终 Release 后台实测 |
| --- | --- |
| JU-01～JU-05 | Scene 2D 叠层与 Game 隔离，创建补刚体一笔撤销，搜索／Hierarchy 拖入／拒绝自连，镜像锚点与 Rapier 误差 ≤ `1e-5`，两个锚点拖拽和错位虚线。 |
| JU-06～JU-08 | 36 px 角限扇区及 15° 吸附回放，拖拽取消保留脏标、松手一笔撤销／重做，删除支点保留稳定 ID、撤销重绑及目标补刚体。 |
| JU-09 | F31 活跃关节从 4 减至 2，删除目标仅报一次诊断。两重物唤醒并下落，至 F65 捕获传感器 Enter 一次，关闭交叠碰撞同子步 Exit 一次。 |
| JU-10～JU-11 | 三档布局和 200 px 窄栏通过，Inspector 焦点隔离、暂停单步、Stop 恢复作者值和撤销栈通过。 |
| JU-12 | Main／BrokenRef 的 RON、MSCENE19 与侧车字节往返，冻结 v6 RON、v6／v7／v18 二进制回读。Main F0／F90（F90 两档分辨率）和 BrokenRef F60 共四组双端 RGBA 差异像素 0，坐标与角度最大差 0。F30 补查位姿差 0。 |
| 旧 2D 物理 | Editor 旧验收退出 0。Player F0／F36／F90 始终 5 刚体、0 关节，木箱 Y 为 3.000 → 1.222 → -2.500，运动学滑块终点 X 为 3.500。 |

双端 Release 构建通过（RX 6800 XT／Vulkan）。五个相关 Rust 包 **319 通过、0 失败、2 项既有用例忽略**。架构门禁通过（23 crate，14 条既有行数软警告），Git 差异检查及资产门禁通过，新增场景与侧车 2 对。

```powershell
cargo build --locked --offline --release -p me-editor -p me-player --message-format=short
cargo test --locked --offline -q -p me-physics -p me-scene -p me-script -p me-editor -p me-player
python scripts/verify-physics-2d-joints.py --editor target/release/me-editor.exe --player target/release/me-player.exe
me-editor --nographics --verify-physics-2d <out>
me-player --project <project> --scene <relative-scene> --frames <N> --width <w> --height <h> --headless-capture <PNG> --physics-2d-joints-state <JSON>
python scripts/check-arch.py
npm run check:asset-meta
git diff --cached --check
```

验收命令、候选提交与程序 SHA-256、逐项状态和离屏比较摘要见 [本地回执](../tmp/docs-artifacts/task_94564d50-receipt.json)。当前在批次 13 队列保留两项风险，由 `task_0c5f8002` 在独立 Windows 桌面复验 JU-06 的物理鼠标连续圆弧与 Shift 吸附、JU-07 的 Alt+Tab 失焦取消，检查捕获释放、初值、脏标与撤销栈。

### 2D 关节配置与 Scene 锚点编辑界面走查回执（`task_0c5f8002`）

以固定候选 `8727670`（`87276702b85b1acd8be4a00ea324f10b3d2b8257`）及获批规格 `6ed2d0f`（[physics-2d-joints.md](designs/physics-2d-joints.md)、[physics-2d-joints-ue.md](designs/physics-2d-joints-ue.md)）为基准执行实现后走查：

- **候选一致性与构建指纹**：核实 `git diff --name-status 8727670..HEAD -- crates assets scripts docs/designs/physics-2d-joints.md docs/designs/physics-2d-joints-ue.md` 差异为 **`0`**；本地 Release 二进制与候选实测指纹逐字节一致（`AMD Radeon RX 6800 XT` / `Vulkan`）：
  - `target/release/me-editor.exe` SHA-256：`04a3b3ca7bcfffd8f1f4a96781b06ea473856ff026731307ae13c075bd1ff942`
  - `target/release/me-player.exe` SHA-256：`ab01948097993296ffe9b2d3af0e7c98ed55c61ef9a564c1f981792ce6008ff0`
- **后台证据复用与无窗口复核命令**：复用同候选后台回执 `tmp/docs-artifacts/task_94564d50-receipt.json`（5 包 `319` 单测通过、4 组双端同分辨率 RGBA 与状态比对、`F30` 补查及旧 `physics-2d-mvp` 回归），并以同哈希 `me-editor.exe` 执行无窗口复核 `target/release/me-editor.exe --nographics --verify-physics-2d-joints <out>`（退出码 `0`，`12/12` 项后台断言全绿），生成精简走查回执 `tmp/docs-artifacts/testing-batches/physics-2d-joints/task_0c5f8002-receipt.json`（临时抓帧与往返工程目录已当场回收）。
- **`JU-01 ~ JU-12` 逐项走查矩阵（区分后台无窗口证据与原生会话状态）**：

| 编号 | 复现步骤与 `6ed2d0f` UE 预期 | 后台无窗口实测结果（候选 `8727670`） | 原生会话状态与证据锚点 |
| --- | --- | --- | --- |
| `JU-01` | 核查 `physics_2d/joints*.rs` 与 `headless_canvas/physics_joints*` 行数预算；在 `Scene 2D`（`view_id=0`）、`Scene 3D`（`scene_is_2d=false`）、`Game`（`view_id=2`）与 `me-player`（`view_id=1`）检查关节叠层隔离与 `corner_radius==0.0`。 | **通过**。单文件最高 `368` 行（`< 600` 行）；所有连线、扇区、指针与手柄 `Overlay::rect` 均保持 `corner_radius=0.0` 且装饰节点穿透；仅 `Scene 2D` 绘制 Gizmo，`Scene 3D`、`Game` 与 `me-player` 零叠层泄漏。 | 无需额外原生会话 · `joints_gizmo.rs` · `task_0c5f8002-receipt.json` |
| `JU-02` | 在无刚体实体通过顶栏 `Component > Physics 2D` 与 `Add Component > Physics 2D` 点击 `P2Add_FixedJoint2D` / `P2Add_HingeJoint2D`，复查重复添加置灰与单步 `Ctrl+Z / Ctrl+Y`。 | **通过**。缺省 `RigidBody2D` 时单笔 `edit_components` 事务同步补挂 `RigidBody2D::Dynamic` 与默认关节；同实体已挂载时显示 `"Already added"` 置灰（点击 `0` 事务）；单次 `Ctrl+Z / Ctrl+Y` 同步撤回与恢复两组件。 | 无需额外原生会话 · `joints.rs` · `joints_tests.rs` |
| `JU-03` | 打开 `P2FixedConnectedBodyPick` / `P2HingeConnectedBodyPick` 搜索弹窗（`P2ConnectedBodySearch` 过滤、排除自身、`P2ConnectedBodyNone` 清空），并从 Hierarchy 拖入合法刚体实体、自身实体与无刚体实体。 | **通过**。搜索大小写不敏感且自动排除宿主自身；合法刚体拖入高亮 `SOLID`（`#57E389`）并在自动锚点开启时对齐连接锚点；自身或无刚体实体拖入显 `pk::ERR` 红框与原因且 `0` 事务拒绝写入。 | 无需额外原生会话 · `joints_picker.rs` · `joints_form.rs` |
| `JU-04` | 切换 `Auto Configure Connected Anchor`，手动编辑 `Anchor A / B` 并点击 `P2FixedSnapBtn` / `P2HingeSnapBtn`，在父节点有符号镜像缩放 `[-2.0, 1.5, 1.0]` 下比对 Gizmo 与求解器世界锚点。 | **通过**。自动态将 `Anchor B` 设为只读并随位姿实时重算；手动态点击 `Snap` 单笔将 `local_anchor_b` 对齐至 `world_anchor_a`；镜像缩放下 Gizmo 世界锚点与 Rapier 求解锚点最大误差 `<= 1e-5`。 | 无需额外原生会话 · `joints.rs` · `authoring.rs` |
| `JU-05` | 在 `Scene 2D` 点选并拖拽 `P2Handle_{Fixed\|Hinge}Anchor{A\|B}_{bits}`（`12×12 px` 命中盒、`8×8 px` 青色十字框／琥珀菱形），在两世界锚点间距 `> 1e-3` 时检查错位虚线。 | **通过**。锚点手柄命中优先级高于实体框选；拖拽实时回写局部锚点；世界锚点错位 `> 1e-3` 时 `scene_view::joint_gap` 绘制 `1.5 px` `pk::WARN` 琥珀虚线，`Snap` 对齐后当帧消失。 | 无需额外原生会话 · `joints_gizmo.rs` · `joints_tests.rs` |
| `JU-06` | 选中开启 `Use Limits` 的 `#21 PendulumArm`，检查 `36.0 px` 右手系逆时针扇区（`[-60°, 0°]` 落右下第四象限）、跨象限连续角增量、`Shift` `15°` 吸附与 `scene_view::joint_angle_value` 浮动读数。 | **后台通过**。`direction=(cos,-sin)` 扇区与 `F90` `-60.000°` 止挡方向一致；控制器多点回放确认 `drag.angle += delta` 连续跨象限追踪、`Shift` 下 `15.0°` 整步吸附及 `{Min\|Max}: {angle:.1}°` 读数同步。 | **原生待测（`DESK-JU-06`）** · 见下方阻塞与恢复条件 · `joints_gizmo.rs` |
| `JU-07` | 在干净与预脏场景拖拽 `Scene 2D` 锚点／角限手柄期间，分别触发 `Escape`、`Ctrl+Z`、进 `Play` 与 `handle_window_focus_lost` 取消，以及正常 `PointerUp` 松手提交后执行 `Ctrl+Z / Ctrl+Y`。 | **后台通过**。四条取消路径均调用 `joints_gizmo::finish(..., false)` 清空 `joint_drag`（释放捕获）、回滚 `drag.before`、保持 `scene_dirty` 原值且撤销栈 `+0`；`PointerUp` 精确合并为 **`1` 笔**事务并支持单步撤销／重做。 | **原生待测（`DESK-JU-07`）** · 见下方阻塞与恢复条件 · `controls/window.rs` |
| `JU-08` | 逐项触发 8 类失效／告警态（宿主缺刚体、连接目标删除 `Missing(40)`、目标缺刚体、自连、祖先非均匀／零缩放、双非动态刚体、`Lower > Upper` 角限颠倒、马达 `Max Torque == 0`）并执行恢复按钮与 `Ctrl+Z`。 | **通过**。8 类横幅文案与语义色完整命中；`P2JointAddHostBody`、`P2JointAddBodyToTarget`、`ClearBinding`、`P2HingeSwapLimits` 均为单笔事务；删除目标 `#40` 保留 `Missing(40)`，按 `Ctrl+Z` 自动重绑回 `Entity { stable_id: 40 }`。 | 无需额外原生会话 · `joints_form.rs` · `joints_tests.rs` |
| `JU-09` | 运行 `Main.mscene.ron` 验证沉睡刚体（`#31/#41` `F60` 沉睡）在 `F61` 断连同帧唤醒、`F31` 动态销毁支点降级与单次诊断，以及 `collide_connected` 运行期 `true -> false` 补发 `CollisionExit`。 | **通过**。`F61` 两刚体同帧唤醒下落（`vy = -0.1635`）；`F31` 活跃关节由 `4` 减至 `2` 且 `JointConnectedBodyMissing` 仅输出 `1` 次；传感器计 `Enter=1`，交叠态关闭关节碰撞在下一子步精确补发 `Exit=1`。 | 无需额外原生会话 · `runtime.rs` · `task_0c5f8002-receipt.json` |
| `JU-10` | 在 `1600×900`（栏宽 `352 px`）、`1024×720`（`225 px`）与 `880×640`（窄栏 `200 px`）检查 14 项关节控件几何与命中，并在数值输入框聚焦时注入 `W / E / R / Delete / Backspace`。 | **通过**。三档各 `14/14` 控件零重叠零裁切；`200 px` 窄栏下 `AX/AY` 纵向堆叠（宽 `>= 150 px`）；数值框聚焦编辑期间 `W/E/R/Delete` 被工具切换与实体删除链路完全屏蔽。 | 无需额外原生会话 · `authoring.rs::narrow` · `task_0c5f8002-receipt.json` |
| `JU-11` | 在干净（`dirty=false`）与预脏（`dirty=true, history=[1,0]`）两态执行 `Play -> Pause -> Step -> Stop`，核对运行期关节遥测与 `Stop` 快照还原。 | **通过**。`Pause` 冻结物理步、`Step` 推进 `1` 固定步，Inspector 展示 `Current Angle / Speed / Reaction` 只读遥测；`Stop` 后活跃关节归 `0`、作者值 `100%` 还原，干净／预脏脏标与撤销栈原样保留。 | 无需额外原生会话 · `authoring.rs` · `task_0c5f8002-receipt.json` |
| `JU-12` | 校验 `Main`／`BrokenRef` 的 RON、`MSCENE19` 与 `.meta` 字节往返，回读 `v6 / v7 / v18` 冻结归档，并在 `Main` `F0(720p)`、`F90(720p/768p)`、`BrokenRef` `F60(720p)` 及 `F30` 比对双端输出。 | **通过**。归档往返与侧车字节全等；4 组 Editor／Player 同分辨率离屏帧差异像素均为 **`0`**、世界坐标与角度最大差均为 **`0`**，`F30` 位姿差 **`0`**；旧 `physics-2d-mvp` 双端回归退出 `0`。 | 无需额外原生会话 · `archive.rs` · `task_94564d50-receipt.json` |

- **独立 Windows 会话原生待测项单列登记**（当前宿主经会话核查仅存在单一共用活动控制台会话 `Session 1`：`>administrator console 1 Active`，无独立交互式 Windows 会话；遵循严禁抢占用户活动桌面焦点与严禁伪造物理硬件结果原则，以下两项继续保留为待测）：
  1. **`DESK-JU-06`（对应 `JU-06` 物理鼠标连续圆弧与 `Shift` `15°` 吸附）— 状态：`保留为待测`**
     - **后台已验证不变量**：`joints_gizmo.rs` 的 `36.0 px` 右手系逆时针扇区、多采样点跨象限连续角累加（`drag.angle += delta`）、`Shift` 键 `(angle / 15.0).round() * 15.0` 整步吸附及 `scene_view::joint_angle_value` 读数已在无窗口控制器与单测中验证通过。
     - **具体阻塞原因**：当前机器仅有单一共用活动桌面 `Session 1`，拉起前台可见 Win32 Editor 窗口并移动系统物理鼠标光标会直接抢占用户当前鼠标与前台焦点。
     - **恢复条件与复验操作**：当具备不干扰用户前台的独立交互式 Windows 桌面会话且存在匹配候选构建 `target/release/me-editor.exe`（SHA-256 `04a3b3ca7bcfffd8f1f4a96781b06ea473856ff026731307ae13c075bd1ff942`）时，打开 `assets/physics-2d-joints/scenes/Main.mscene.ron`，在 `Scene 2D` 选中 `#21 PendulumArm`，用物理鼠标按住 `P2Handle_HingeLimitMin / Max` 跨象限连续画弧并在途中按下／松开 `Shift`，确认连续圆弧无跳变、`15.0°` 吸附刻度准确、松手仅产生 `1` 笔撤销事务。
  2. **`DESK-JU-07`（对应 `JU-07` 原生 `Alt+Tab` 窗口失焦取消）— 状态：`保留为待测`**
     - **后台已验证不变量**：`crates/me-editor/src/controls/window.rs` 的 `handle_window_focus_lost` 已直连 `joints_gizmo::finish(state, app, false)`；无窗口控制器与单测已验证失焦、`Escape`、`Ctrl+Z` 与进 `Play` 均当帧释放捕获（`state.physics_ui.joint_drag == None`）、还原拖拽前快照 `drag.before`、保持干净／预脏 `scene_dirty` 不变且撤销栈增长为 `0`。
     - **具体阻塞原因**：当前机器仅有单一共用活动桌面 `Session 1`，触发真实 Win32 `Alt+Tab` 跨顶层窗口焦点切换（`WM_KILLFOCUS`）会打断用户当前前台活动窗口。
     - **恢复条件与复验操作**：当具备独立交互式 Windows 桌面会话与匹配候选构建 `target/release/me-editor.exe`（SHA-256 `04a3b3ca7bcfffd8f1f4a96781b06ea473856ff026731307ae13c075bd1ff942`）时，分别在干净场景与预脏场景按住拖拽 `Scene 2D` 关节锚点或铰链角限手柄不松手，按下物理 `Alt+Tab` 切换至另一窗口后再切回 Editor，核实手柄捕获已释放、锚点／角限已回到拖拽前初值、`scene_dirty` 未被误改且撤销栈无新增记录。
- **批次计数说明**：本条挂接批次 13 条目 `task_94564d50`（固定候选 `8727670`），属实现后界面与交互走查回执，不增加功能测试批次计数（批次 13 保持 **2/3**）。

## v2 批次 13 · 图集、切片与像素相机交互（task_f35859b7）

UA-04～UA-08 合为一项功能，批次 13 累计 **3/3**。固定 Release 候选为 `2295beac07e3201fade431343531e25f0dee304f`，主线合入为 `1ec0ef0e7d3c8d86f225aa735010a2ffcfff3e0f`。五个分支输入为 `c95bd6c`、`9e4756c`、`5498e3f`、`3e16b9e`、`d0c1d94`。复用 `assets/sprite-atlas-pixel-perfect/`（Git tree `9d08ebf08e1bbb7a0a17e0be84caa0384e5abaaf`），核对 [功能规格](designs/sprite-atlas-pixel-perfect.md) 与 [工作区 UE](designs/sprite-atlas-pixel-perfect-ue.md)（UE 文件 SHA-256 `5c828ea3ce9bfe01d0305ccb91bdf608f1896f67fef737c372ad89d90a3868cb`）。离屏适配器为 AMD Radeon RX 6800 XT / Vulkan。

| 场景 | 变更路径与固定候选结果 |
| --- | --- |
| UA-04 | `crates/me-asset/src/sprite_atlas.rs`、`crates/me-editor/src/sprite_atlas_ui/members.rs`。Whole Sprite #0、已应用子图和目录可添加，目录展开、去重、三条作者来源、移除与定位通过。无效路径、GUID 和切片 ID 被拦截。UA-03 的 5 个拖放目标和 880×640 折叠、刷新回归通过。 |
| UA-05 | `crates/me-editor/src/canvas_preview/geometry.rs`、`crates/me-editor/src/sprite_slice_editor/drag.rs`。模拟 150% DPI 离屏下，两种预览各核对 32 个色条纹素，1 源像素对应 1 物理像素。滚轮锚点误差为 0.000092 px 与 0.000000 px。Fit、中键平移、边框／枢轴和单步撤销通过。重烘焙保留稳定键并跳转新页。 |
| UA-06 | `crates/me-editor/src/sprite_atlas_ui/draft.rs`、`crates/me-editor/src/sprite_draft_leave.rs`、`crates/me-editor/src/sprite_importer/validation.rs`。非法 Padding 和切片字段保留草稿。来源缺失、归属冲突及外部改写均有诊断。坏页回退原图，邻页继续命中，Repack 恢复。Apply／Discard／Stay 通过。 |
| UA-07 | `crates/me-editor/src/game_input.rs`、`crates/me-editor/src/compositor.rs`、`crates/me-render/src/pixel_perfect.rs`。960×540、1280×720、1025×769、240×135 的倍率为 3×、4×、3×、1×。240×135 世界矩形 (-40,-23,320,180)，L/R/T/B 裁切 40/40/23/22 px。固定宽高比、DPI 1.25 与 Render Scale 1.25 的槽为 (70,29,960,540)。Canvas 命中、槽外拦截、零槽恢复及 Play／Pause／Stop 通过。 |
| UA-08 | `crates/me-editor/src/sprite_authoring_ui/focus.rs`、`crates/me-editor/src/headless_canvas/atlas/layout_focus.rs`。两种布局、三档窗口与 200 px Inspector、478 px Sprite Editor 通过。Atlas 正向焦点 24 个、反向回绕 1 次、完整错误 8 行，Sprite 属性 11 个，Camera 焦点 8 个。Tab、Shift+Tab、Esc 和草稿选择通过。 |

Release 构建、两条 Sprite Editor 无窗口入口、CLI Cook、7 次 Player 抓帧和 Canvas MVP Editor 回归均退出 0。四档世界区、命中／未命中全帧、两块九宫格目标共八项 RGBA 最大绝对差均为 0。九宫格对账恢复了 Repack 故障夹具编辑前的侧车字节，两端使用同一保存副本。

共 12 个定向测试通过、0 失败（me-asset 5、me-editor 草稿恢复 3、me-render 像素相机 4）。架构检查通过（23 crate、15 项行数提示），资产侧车检查 19 项、0 错误。批次回归使用 SHA-256 相同的 Editor 和 Player。CanvasGroup 在 720p、540p 通过 G0–G23、C0–C31 和旧场景往返，旧 Player 对照沿用原批次证据。2D 固定／铰链关节 JU-01～JU-12 通过，四组双端差异像素与位姿差均为 0。

```powershell
cargo build --locked --offline --release -p me-editor -p me-cli -p me-player --message-format=short
$proof = "tmp/docs-artifacts/task_f35859b7/verify"
& target/release/me-editor.exe --nographics --verify-sprite-atlas-editor "$proof/editor"
& target/release/me-editor.exe --nographics --verify-project-sprite-slices "$proof/project-slices"
& target/release/me-cli.exe cook "$proof/editor/project" --clean
& target/release/me-player.exe --project "$proof/editor/project" --scene assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron --width 1025 --height 769 --simulate-click "8,8" --headless-capture "$proof/player-hit.png"
& target/release/me-editor.exe --nographics --verify-canvas-editor "$proof/canvas"
cargo test --release --locked --offline -q -p me-asset --lib sprite_atlas:: -- --test-threads=1
cargo test --release --locked --offline -q -p me-editor --bin me-editor sprite_recovery -- --test-threads=1
cargo test --release --locked --offline -q -p me-render --test pixel_perfect_frame -- --test-threads=1
python scripts/check-canvas-group.py --verify
python scripts/verify-physics-2d-joints.py --editor target/release/me-editor.exe --player target/release/me-player.exe
```

按四档尺寸移除点击参数可重放世界区，另以 1025×769 重跑 (2,2) 未命中，以 960×540 抓 `scenes/Slicing.mscene.ron`。九宫格比较半开矩形 (100,120,131,141) 与 (200,120,231,141)。命中与未命中分别对比 Editor 的 `pixel-click.png`、`pixel-1025-769.png`。

| Release 程序 | SHA-256 |
| --- | --- |
| me-editor | `1b25cda55598d1f6064e036f5f0cdefedb407dd0edbfde8ccb68f32a7ffd7174` |
| me-cli | `b4b623883b797b1ac1b7e7fdc684fc8fd4028e369d099d7a147dfd270b36e83c` |
| me-player | `bd4b22641214ea4af0eddeb60d767066277318c40e760c93cf6d1214fde34c47` |

**后台验收通过。** 原生跨屏 DPI、物理键鼠拖放、系统焦点和 IME 留待独立交互式 Windows 会话复验。运行目录位于集成树 `tmp/docs-artifacts/task_f35859b7/`，原始截图、日志和构建目录按任务规则回收。

### 图集、切片与像素相机整改视觉与交互复验回执（`task_498b67c4`）

以固定 Release 候选 `2295bea`（`2295beac07e3201fade431343531e25f0dee304f`，集成合入 `1ec0ef0`，台账 `c4612a8`；`2295bea..HEAD` 在 `crates/` 与 `assets/` 差异文件数为 `0`）及工作区规范 [sprite-atlas-pixel-perfect-ue.md](designs/sprite-atlas-pixel-perfect-ue.md)（SHA-256 `5c828ea3ce9bfe01d0305ccb91bdf608f1896f67fef737c372ad89d90a3868cb`）、夹具 `assets/sprite-atlas-pixel-perfect/`（Git tree `9d08ebf08e1bbb7a0a17e0be84caa0384e5abaaf`）为基准执行实现后界面复验。复用批次 13 台账（`me-editor` `1b25cda5...7174`、`me-cli` `b4b62388...83c`、`me-player` `bd4b2264...c47`）及同提交 `2295bea` 隔离复核树 `tmp/docs-artifacts/task_d353dc4f/`（`me-editor` `9381f982...5985`、`me-cli` `ec6fd098...026d`、`me-player` `67bb6db2...e073`，`AMD Radeon RX 6800 XT` / `Vulkan`）的无窗口实测日志与离屏抓帧完成核验（阻塞缺陷 **`0`**）：

| 走查项 | 复现步骤（无窗口入口与控制器回放） | 实际可见反馈与定量结果 | 证据与代码锚点 |
| --- | --- | --- | --- |
| **1. 目录拖放与去重反馈**（`UA-04` / `A1`） | 运行 `--nographics --verify-project-sprite-slices`：通过 `SpriteAtlasAddBtn` 添加父目录与 `Whole Sprite #0`；从 Project 按住目录 `ProjItem_*` 拖向 `SpriteAtlasMembers::Header`（先按 `Escape` 取消，再重复拖入两次并拖入重复源图）；展开／移除目录行，打开 `SpriteAtlasMemberMenu_1` 点 `Locate Source`；注入越界路径、缺失目录、错误 GUID 与越界切片 ID。 | 拾取器分离显示 `"Panel.png / Whole Sprite #0"` 与已应用子图；`AtlasUniqueMemberCount` 实时显示 `"{unique} unique keys · {shared} shared"`，重复拖入保持 `Members (4)` 且打包唯一键去重；行菜单描 `pk::PINK` 边框并列出全部 3 条共享来源（两处 `Folder · ...` 与一处 `Sprite · ...`），`Locate` 联动展开源图并选中子图；`Escape` 取消不改计数，非法成员在 `AtlasMemberError*` 折行显示琥珀原因且磁盘原文件字节不变。 | `sprite_atlas_ui/members.rs` · `atlas/project_slices.rs` · `logs/project-sprite-slices.log` |
| **2. 缺页回退与 `Repack` 恢复**（`UA-05` / `UA-06`） | 将 `Panel.png` 切为 `Linear` 重烘焙生成第 3 页后删除 `page-02.mcook` 抓帧 `atlas-nav-missing.png`；另在双页图集破坏 `page_index 0` 字节，翻至邻页 `page_index 1` 对照，再点击 `SpriteAtlasPackBtn ("Repack")`（期间重复点击测锁）。 | 缺页／坏页时预览保留棋盘格，显示 `"Last successful pack"` 与 `"Source fallback · page_index <N> · <count> affected entries (see Entries)"`，`Scene / Game` 自动切源图采样完整渲染绿／红精灵零洋红碎块，邻页 `page_index 1` 保持正常图集命中且发布索引字节不变；烘焙中按钮变为 `"Packing…"` 锁定编辑，单次 `Repack` 恢复双页图集命中并按 `(guid, slice_id)` 自动保留选中项跳转新页。 | `sprite_atlas_ui.rs` · `sprite_atlas_ui/draft.rs` · `atlas/sprite_recovery.rs` · `atlas-nav-missing.png` |
| **3. 草稿 `Apply / Discard / Stay`**（`UA-06` / `UA-08`） | 输入非法 `Padding`（`"2.5"`, `"1"`, `"9"`, `"garbage"`）与 7 类非法切片字段、构造跨图集归属冲突与 4 类外部磁盘改动／丢失；在未存草稿下切换 Project 目录或关闭 `Sprite Editor` 页签触发 `ActiveModal::SpriteDraftLeave` / `SpriteEditorLeave`，依次执行 `Stay`、`Discard`、`Apply`。 | 非法输入原样保留在草稿缓冲，显示 `"Padding requires an integer from 2 to 8 px."` 或切片具体原因并禁用 `Apply`（原文件、侧车、索引与页字节零改动）；冲突显示 `"Ownership conflict"` 与 `[Locate Other Atlas]`；离开弹窗展示文件名与三按钮（草稿非法时 `Apply` 置灰并附错误）：`Stay` 留驻原页保留草稿，`Discard` 回退磁盘态并关签／切选，`Apply` 原子落盘后自动续行挂起动作。 | `sprite_draft_leave.rs` · `sprite_authoring_ui/leave.rs` · `atlas/sprite_recovery.rs` |
| **4. 模拟 `150%` DPI 物理 `1:1`**（`UA-05` / `S2`） | 置 `GameViewportMetrics.dpi_scale = 1.5`（模拟 `150%` DPI），在 `SpriteAtlasPagePreview` 与 `SpriteSliceCanvas` 点击 `1:1`，执行中键实时平移（Slice 精确平移 `[+23, -17]` px）抓帧 `atlas-nav-150.png`、`slice-nav-150.png`，并在亚像素点滚轮缩放与 `Fit` 居中。 | **模拟 `150%` DPI 结果**：两预览均满足 **`1` 源像素严格对应 `1.0` 物理像素（`0.666667` 逻辑像素）**，实测 `8×4 = 32` 个红／青条纹素逐像素锐利对齐；滚轮指针锚定误差分别为 **`0.000092 px`**（Atlas）与 **`0.000000 px`**（Slice）；`Padding` 外扩框精确 `2.0 px`，`150%` DPI 下 `1 px` 改边、枢轴与九宫格 `Border` 拖拽均记单步草稿撤销。 | `canvas_preview/geometry.rs` · `atlas/preview_navigation.rs` · `atlas-nav-150.png` · `slice-nav-150.png` |
| **5. `Game` 实际槽裁切与命中**（`UA-07` / `P1`–`P3`） | 设通用 `render_scale = 1.25`，在 `960×540`、`1280×720`、`1025×769`、**`240×135`**、固定 `16:9 + DPI 1.25`（槽 `(70,29,960,540)`）及 `0` 高槽恢复下抓拍 `Game` 并与 `me-player` 像素对账；测试黑边 `(8,8)`、`(2,2)` 与槽外点击。 | 四档槽精确为 `3× / 4× / 3× / 1×`；**`240×135` 槽保持 `1×` 物理 `1:1`**，世界矩形 **`(-40,-23,320,180)`**、L/R/T/B 裁切 **`40/40/23/22 px`**，窄顶栏显青蓝 **`Crop 1×`**，`Stats` 完整读出 `Active · Cropped` 与裁切量；黑边 `(8,8)` 命中 HUD 翻转 `Marker`，`(2,2)` 与槽外留边零误触；零槽显 `Paused` 恢复同帧重算；8 组 Editor／Player RGBA `max_abs_diff == 0`。 | `pixel_perfect.rs` · `viewport_tabs/game_stats.rs` · `headless_canvas/atlas.rs` · `pixel-240-135-pane.png` |
| **6. `200 px` 窄栏与 `Tab / Esc`**（`UA-08` / `L1`） | **覆盖方式**：通过无窗口真实 `UiTree` + `EditorInputController` 在三档窗口 × 双预设（最小 `193 px` Inspector / `380 px` Sprite Editor）及 `880×640` 定制窄分栏（精确锁定 **`200.0 px` Inspector** 与 **`478.0 px` Sprite Editor**）注入 `Tab`、`Shift+Tab`、`Enter`、`Escape` 与滚轮回放。 | `200 px` Atlas Inspector 正向遍历 **24 个**焦点并支持 `Shift+Tab` 逆序回绕，长名悬停／聚焦弹完整路径提示，下滚完整可读 **8 行**未裁切错误文本；`200 px` Importer 标签置顶、`Pivot` 拆行、预览裁剪贴底；`478 px` Sprite Editor 收合为 `Slices` 与 `…` 菜单，`Apply / Cancel` 常驻可点，浮层支持 `Tab / Shift+Tab` 与 `Esc` 返焦，输入框屏蔽 `Ctrl+8 / Ctrl+P`，自动滚过 **11 个**单列属性框，连按两次 `Esc` 依次“先取消中键平移拖拽 -> 再唤起离开确认”；`200 px` Camera 遍历 **8 个**焦点停靠点，全程 `1.0 px` 品红焦点框清晰可见。 | `sprite_authoring_ui/focus.rs` · `atlas/layout_focus.rs` · `logs/sprite-atlas-editor.log` |

- **原生拖放与跨屏 DPI 的实际执行状态与待测登记**：
  - **实际执行状态**：无窗口内部指针拖放路由（5 类目标 + 目录拖放 + `Escape` 取消）及模拟 `150% / 125%` DPI 已在后台执行通过；**OS 级原生前台物理拖放与真实多显示器跨屏 DPI 切换本次未执行，保留为独立 Windows 会话待测项**。
  - **环境阻塞核实**：经 `quser` 与 `Win32_VideoController` 检查，当前宿主仅有单一共享活动控制台会话 `Session 1`（`>administrator console 1 Active`）且仅连接单一活动显示输出（`AMD Radeon RX 6800 XT · 3840×2160`），不具备独立第二交互式桌面会话（前台拉窗注入物理鼠标会抢占用户当前焦点）与双物理显示器混合 DPI 硬件拓扑。
  - **待测项恢复条件**：① **`DESK-UA-DRAG`**（物理鼠标跨面板／Dock 页签拖放、系统焦点切换与中文 IME 切片命名）：待具备独立交互式 Windows 会话及匹配候选 `me-editor.exe` 时执行；② **`DESK-UA-DPI`**（`100% ↔ 125%/150%` 双屏实时拖窗触发 `WindowEvent::ScaleFactorChanged`）：待具备双显示器混合缩放的独立交互式 Windows 会话时，拖动打开 `1:1` 预览与 `Pixel Perfect` `Game` 视口的编辑器窗口跨屏核验实时重算。
- **批次计数说明**：本条挂接批次 13 条目 `task_f35859b7`（固定候选 `2295bea`），属实现后视觉与交互复验回执，不增加功能测试批次计数（批次 13 已按 **3/3** 结算）。

### 批次 13 独立后台合并验收（`task_d353dc4f`）

**后台验收通过，功能计数 3/3。** CanvasGroup `task_79893066`（`37cbd94`）计 1 项，2D 固定／铰链关节 `task_94564d50`（`8727670`）计 1 项，图集／切片／像素相机 `task_f35859b7`（`1ec0ef0`）计 1 项。独立验收以台账提交 `c4612a8`、固定候选 `2295beac07e3201fade431343531e25f0dee304f` 和主线合入 `1ec0ef0e7d3c8d86f225aa735010a2ffcfff3e0f` 为依据。固定候选至合入提交的源码、依赖、脚本与资产为零差异，树差异为新增 GPU Profiler 规格。图集夹具树 `9d08ebf08e1bbb7a0a17e0be84caa0384e5abaaf` 匹配台账。CanvasGroup 与关节的夹具树及验证脚本分别匹配各自前置候选。[候选与夹具核对](../tmp/docs-artifacts/task_d353dc4f/identity.txt)

原集成 Release 二进制与原始产物已回收。QA 本轮从固定候选在隔离工作树执行 `cargo build --locked --offline --release -p me-editor -p me-cli -p me-player --message-format=short`，退出 `0`。离屏适配器为 AMD Radeon RX 6800 XT／Vulkan。以下重建程序的 SHA-256 与历史指纹各自不同，QA 执行前后一致。[程序清单](../tmp/docs-artifacts/task_d353dc4f/binaries.json)

| 实际使用程序 | 本轮 SHA-256 | 覆盖范围 |
| --- | --- | --- |
| `me-editor.exe` | `9381f982fae52c0351732576c491f1cd8d229194ba7faf3c7928f249311f5985` | 图集与切片、CanvasGroup／Canvas MVP、2D 关节 |
| `me-cli.exe` | `ec6fd0989c588a07233519204582d95a1766a07c4c4d60b3dadc3141eebb026d` | 图集 Cook |
| `me-player.exe` | `67bb6db2d0591c5bb56d0a75af2ad9dfb8497dac506d144c65e5de8b8137e073` | 图集与切片、CanvasGroup 与旧 Canvas 帧对账、2D 关节 |

验收与定向测试驱动均退出 `0`。逐命令记录共 19 条，退出码均为 `0`，包含工作目录、完整参数及日志相对路径。CanvasGroup 的 33 个子进程退出码均为 `0`，子进程清单和关节逐项报告路径见回执。[本地回执](../tmp/docs-artifacts/task_d353dc4f/receipt.json) · [逐命令记录](../tmp/docs-artifacts/task_d353dc4f/commands.jsonl)

| 范围 | 本轮实际结果 |
| --- | --- |
| UA-04～UA-08 | `--verify-sprite-atlas-editor`、`--verify-project-sprite-slices`、CLI `cook --clean` 与 7 次 Player 抓帧均退出 `0`，8 项双端 RGBA 最大差值为 `0`。模拟 150% DPI 时，两种预览各验证 32 个纹素的物理 1:1，锚点误差分别为 0.000092 px 和 0 px。模拟 DPI 1.25 与 Render Scale 1.25 下复现 Game 槽 `(70,29,960,540)`。UA-08 的 **200 px Inspector 窄栏通过无窗口输入回放验证**，Atlas 正向遍历 24 个焦点并反向回绕 1 次，478 px Sprite Editor 的浮层焦点与 Esc 处理通过，Camera 的 8 个焦点停靠点通过。定向 Cargo 测试 12 通过、0 失败（资产 5／编辑器 3／渲染 4）。[输入回放日志](../tmp/docs-artifacts/task_d353dc4f/logs/sprite-atlas-editor.log) · [双端像素对账](../tmp/docs-artifacts/task_d353dc4f/sprite-rgba.json) |
| CanvasGroup 与 Canvas MVP | `check-canvas-group.py --verify` 和 `--verify-canvas-editor` 均退出 `0`。720p 与 540p 的 G0～G23、C0～C31、200 px Inspector 的几何与命中及旧场景往返通过。三个旧场景在历史候选与本轮的夹具树一致，本轮原始／重开首末帧共 12 份 RGBA 摘要与 `c34ca78` Player 的留存摘要全匹配。归档复用历史摘要，旧版 Player 进程本轮执行 0 次。[CanvasGroup 日志](../tmp/docs-artifacts/task_d353dc4f/logs/canvas-group.log) · [旧场景摘要对账](../tmp/docs-artifacts/task_d353dc4f/canvas-legacy-rgba.json) · [历史摘要来源](../tmp/docs-artifacts/task_79893066-receipt.json) |
| 2D 固定／铰链关节 | `verify-physics-2d-joints.py` 退出 `0`，JU-01～JU-12 全部通过，含 JU-10 的 200 px 窄栏控件与焦点检查。Editor 和 4 个 Player 子进程均退出 `0`。Main F0／F90、F90 第二档分辨率与 BrokenRef F60 的双端差异像素、坐标和角度差均为 `0`。[关节逐项日志](../tmp/docs-artifacts/task_d353dc4f/logs/physics-joints.log) |

**原生桌面实测 0 项。** UA 的跨屏 DPI、物理键鼠拖放、系统焦点和 IME，CanvasGroup 的原生中文 IME 候选窗、窗外物理鼠标松手及实体手柄，以及 JU-06 实体鼠标连续圆弧／Shift 吸附与 JU-07 `Alt+Tab` 均保留待测。源纹理 Alpha UiMask 与 Stencil8 联动沿前置台账保留。CanvasGroup 402 项及关节 319 项前置 Rust 包测试、旧关节 F30 补查及旧 2D 物理入口沿用历史记录。台账归档（`task_02e51b47`）的功能计数增量为 0。

## 3D GPU 骨骼蒙皮资产烘焙（`subtask_0a5ece13`）

- 变更路径包括 `crates/me-asset/src/gltf_skin.rs`、`crates/me-asset/src/gltf_skin/`、`crates/me-asset/src/cooker.rs` 和 `crates/me-asset/src/lib.rs`。资产层提供蒙皮烘焙、v5 缓存和 Reimport 入口。
- 定向检查通过。`cargo check --locked -p me-asset --message-format=short` 退出 0，`cargo test --locked -q -p me-asset gltf_skin` 通过 14 项、失败 0 项。覆盖 48B／24B 布局、静态 v4 兼容、多 Primitive 对齐、逆序关节和 IBM、独立 TRS 插值、权重门禁、降级提示、外部缓冲更新、缓存重开与损坏回退。生成式夹具运行结束后清理。
- 固定候选待批次验证。在同一候选中选择 `TwoJointBar.glb` 查看 Rig／Animation，实例化双实例后验证相同网格、不同时点的双端姿态。用 `InvalidWeightsBar.glb` 核对首个违规顶点、Editor 绑定姿态回退和 Player 启动拒绝。覆盖修复后的源资产并执行 Reimport，核对诊断清除和恢复蒙皮。执行方法见 [3D 蒙皮 UE 规格 §6](designs/gpu-skinning-3d-ue.md#6-双端无窗口复现流程与逐项走查检查表)。

## 3D 蒙皮实例 Animator（`subtask_c6330e79`）

- 变更涉及 `crates/me-anim/src/{clip.rs,clip/skin_playback.rs,lib.rs,skeleton.rs,skin_playback_tests.rs}` 和 `crates/me-cli/src/bench.rs`。新增独立 TRS 采样与蒙皮固定步，CLI 基准沿用整姿态构造。
- 定向检查通过。`cargo check --locked -p me-anim -p me-cli --message-format=short` 退出 0，`cargo test --locked -q -p me-anim` 通过 18 项、失败 0 项。覆盖独立实例 F0／F30、正反向循环边界、零速与末帧、缺失 Clip、Motion 混合和旧 2D／Timeline／非蒙皮 Animator 回归。
- 固定候选待批次验证。用 `TwoJointBar.glb` 按 UE §6 核对双端 F0／F30，再验证 Editor Scrub、状态切换、Pause／Step／Stop 和保存重开。集成重点是初始姿态、实例时钟与渲染提取同步。操作见 [3D 蒙皮 UE 规格 §6](designs/gpu-skinning-3d-ue.md#6-双端无窗口复现流程与逐项走查检查表)。

## Canvas Image Fill QuickJS 接线（`subtask_787dcaa7`）

- `crates/me-script/src/{image_fill,host_api,lib}.rs`、`host_api.js` 和 `sdk_behavior.d.ts` 同步提供 `ME` 与 `ctx` 四个填充接口。全局写读要求目标，组件支持隐式自身。配置读返回冻结视图，标量读直接返回数量。补丁通过 `StagedOp::ImageFill` 顺序提交，非法参数沿用既有整回调回滚。有限数量按共享规则归一化，有限整数 Origin 随最终方法钳制。
- `crates/me-scene/src/script_host.rs` 的 `SceneScriptHost` 先读后比较，等值写入省略 ECS 可变访问。`crates/me-script/src/image_fill_tests.rs` 核对两种签名、缺失及过期引用、冻结返回、异常回滚和同一 Update 的跨槽可见性。
- `cargo check --locked -p me-script --message-format=short` 退出 0。`cargo test --locked -q -p me-script image_fill` 3 通过，`cargo test --locked -q -p me-script canvas_group_tests` 4 通过。临时 SDK 样例通过 TypeScript 5.9.3 `--noEmit --strict`，覆盖正负签名及只读属性。
- `cargo test --locked -q -p me-ui-bridge --test image_fill_script` 1 通过，退出 0。`crates/me-ui-bridge/tests/image_fill_script.rs` 使用实际按钮、QuickJS 与 `SceneScriptHost`，验证基线 30 px、点击当帧 60 px、FixedUpdate 提交后 120 px、同帧 RenderExtract 180 px。重复写入的 `Changed<UiImage>` 为 0，Stop 快照恢复全部 Image 字段。
- 待批次验证。本条随 Canvas 图像填充母任务计数。合入双端候选后用正式夹具执行 Editor `--nographics --verify-canvas-image-fill` 与 Player 的点击回放及像素探针。对账脚本更新、动画采样和 Editor Stop 在完整宿主上的顺序。

## v2 批次 14 · 2D Sprite 骨骼蒙皮与双端动画（`task_156a2747`）

本项按一个功能登记，批次 14 累计 **1/3**。合入 Rig 资产 `675d836`、场景与事务 `b4a2e0a`、骨姿态采样 `85dc0d2`、三角渲染与 Player 预检 `300ae0d`、Editor 制作入口 `24d7679` 和 TwoJointArm 夹具 `6b301e3`。涉及 `crates/me-{base,asset,anim,scene,gpu,render,editor,player}/`、`assets/sprite-skinning-2d/` 和 `scripts/{check-frost-asset-meta,verify-sprite-skinning-2d}.py`。对照 [功能规格](designs/sprite-skinning-2d.md) 与 [制作规格](designs/sprite-skinning-2d-ue.md)。

正式固定 Release 候选为 `d5bdb31d822201447a7e5759411a2b77442a4c27`，以已提交 3D 场景基线 `ada36bd` 合入。新场景写入 `MSCENE21`，同实体可保存两种蒙皮绑定。冻结 `MSCENE20` 的 3D 布局，保留旧版读取。归档夹具来自 3D 基线原写入器，保留两个实例的模型 GUID、Clip 与独立起始时间。集成期间对齐图集的 2048 px 页设置，回放按 Hierarchy 焦点保存场景，缺页脚本读取发布目录并支持 Windows 长路径。

`cargo build --locked --offline --release -p me-editor -p me-cli -p me-player --message-format=short` 退出 `0`。`python scripts/verify-sprite-skinning-2d.py --binary-dir target/release` 在 AMD Radeon RX 6800 XT／Vulkan 退出 `0`，**31 项通过、0 项失败**。三程序 SHA-256 在运行前后相同。17 个子命令中，无效权重 Player 按预期退出 `1`，其余退出 `0`。

| 验收范围 | 实测结果 |
| --- | --- |
| TwoJointArm F0／F15／F30 | Editor 编辑预览、Play 与 Player 的 6 个顶点命中真值。三帧最大分量误差依次为 `0`、`4.67049e-05`、`1.78814e-07`。像素探针通过，三帧双端 RGBA 差异均为 `0`。 |
| 图集、排序与像素相机 | Padding `2 → 8` 后内容哈希变化，切片矩形从 `[2,2,16,8]` 移至 `[8,8,16,8]`。删页恢复源图矩形 `[0,0,16,8]`。重烘焙及缺页回退的 F30 像素和 Rig／Clip／Scene 作者文件 SHA-256 保持一致。两档像素相机分别匹配 4 倍放大与 3 倍放大／偏移 `(32,114)`。 |
| 制作与异常 | Scene 线框与 Game 隔离，保存重开、三域撤销、实体复活后槽位重连及 Play／Pause／Step／Stop 恢复通过。Editor 对无效权重显示静态回退，Player 拒绝启动且未生成 PNG。两端各记录一次 `UnknownJointTrack #999`，有效轨道保持 F30 像素。 |
| 旧功能及场景归档 | 旧 Animation 2D、Canvas、Sprite Atlas 无窗口入口退出 `0`。脚本内 `cargo test -q --locked -p me-anim` 通过 22 项、失败 0 项。固定候选执行 `cargo test --locked --offline --release -q -p me-scene --lib format::` 通过 86 项，`cargo test --locked --offline --release -q -p me-scene --lib skinning_3d::` 通过 3 项，均退出 `0`。 |
| 快检 | 差异检查、架构门禁、`npm run check:asset-meta` 与 `--fixture-only` 均退出 `0`，11 对夹具资产完整。 |

逐命令 argv、退出码、指纹和像素回执见 [完整报告](../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/acceptance/report.json)。旧 3D 写入器指纹和参考二进制哈希见 [MSCENE20 回执](../tmp/docs-artifacts/testing-batches/task_156a2747/candidate-d5bdb31/reference-v20.json)。先前隔离候选的快进阻塞按 [历史回执](../tmp/docs-artifacts/testing-batches/task_156a2747/landing/fast-forward.json) 留档。

- `task_b16023d1` 已补交 [SK-01～SK-12 逐项走查](designs/sprite-skinning-2d-walkthrough.md)。固定 `d5bdb31`，归档 Release Editor SHA-256 为 `5697ac6ec18adb07a739a71e1eda09e39f083bfce20357aa716c9c0b114f0862`。复用 31 项通过、0 项失败的后台回执和 `ui-01…ui-05`，复核双端三帧 RGBA、六顶点及静态回退。绑定、轨道选择与定位、姿态预览、撤销、保存重开、Play／Stop 和视口隔离已有后台证据。200 px 核心布局与抽测命中通过，`#2 Forearm`、`Show Bones` 有文字省略。坏 Rig 就地修复、未知轨显式重绑及完整窄栏判据待补。原生键鼠、焦点和 DPI 待独立 Windows 会话及同指纹程序，当前仅有共用控制台，原固定程序已清理。批次 14 仍为 1/3。
- `task_779b6d3d` 复用 `resolved_sprite_rig_2d`、`SpriteSkinPose2D` 与 `TwoJointArm` 的关节 `1`、`2`。求解接在固定步骨姿态发布后、渲染提取前，测试末端使用 `LocalOffset([1.0, 0.0])`。场景归档版本按后续合入基线分配。参照 [双骨 IK 规格](designs/sprite-ik-2d.md)。

## Canvas Image 持久化、MSCENE22 迁移与 Prefab 覆盖（`subtask_e8146d36`）

- `crates/me-scene/src/{canvas,canvas_transaction,format}.rs` 和 `format/{binary,upgrade,spawn,legacy}.rs` 接入 `UiImage::normalized`。默认填充在 RON 中省略 `fill` 键，非默认填充随组件保留。`format/legacy/v21.rs` 复用冻结的 Image、Sprite、DrawMode 及 3D 蒙皮记录，并冻结 2D 蒙皮记录。`format/fixtures/image_fill_v21.{bin,ron}` 使用 `af8b921` 的原写入器从相邻 RON 生成，二进制见证 SHA-256 为 `41e2ec8e0ee44cc5d589120fe2bf72abf3af405006725d99d82602184eb1d0fc`。
- `me_scene::prefab_image_fill::PrefabImageFillField` 提供四个键的枚举和查找。`prefab_image_fill_overrides` 查询正交差异，`merge_prefab_image_fill` 合并并消解同值覆盖，`PrefabAsset::merge_image_fill_overrides` 可在实例化前按源记录 ID 合并。`revert_prefab_image` 生成 `CanvasComponentEdit::Image`，已验证单字段及整组件还原值可走现有事务，保持其他字段与其他组件不变。
- 快检通过。`cargo test --locked -q -p me-scene image_fill` 为 6 通过、0 失败，退出 0。`cargo test --locked -q -p me-scene --lib format::` 为 92 通过、0 失败，退出 0，含旧档 v2–v21 相关回归及前述 6 项。覆盖默认与部分填充 RON、存读再生成、异常值归一化、MSCENE21 层级及 2D／3D 蒙皮、Prefab 正交覆盖与素材引用保持、作者态快照恢复。
- 待批次验证。本条随 Canvas 图像填充母任务计数。`task_d56b1fda` 的源注册、实例链接与覆盖集事务尚未合入。接入后将四个键注册到统一 Prefab 查询、传播及还原分派，验证 Inspector 覆盖标记和菜单、单字段与整组件还原时值及覆盖集同事务撤销／重做，以及 Play／Stop 后实例链接与覆盖集恢复。现阶段的场景测试已验证 Image 值与普通事务历史。正式合入前重跑 Scene 填充和历史归档检查。

## 3D GPU 骨骼蒙皮 Editor 制作入口（`subtask_646e6c99`）

- 接通 `crates/me-editor/src/` 的 Model Importer、实体 Inspector、Hierarchy 和 Animator。预览复用场景骨骼采样，实体遥测读取渲染提交的共享网格及调色板区间。`crates/me-asset/src/gltf_skin.rs` 提供材质摘要，`crates/me-scene/src/` 提供共用采样及 Motion 的场景事务。
- 快检通过。`cargo check --locked -p me-editor --message-format=short` 退出 0。`cargo test --locked -q -p me-editor -p me-scene --lib --bins skin` 在 Editor 通过 7 项、在 Scene 通过 10 项，均 0 失败。覆盖 200px 布局及错误卡滚轮可达性、页签与 Scrub 命中、单步撤销、缺模型拖放重绑和 Animator Motion。`git diff --check` 与 `python scripts/check-arch.py` 通过。
- 待批次验证。使用 `TwoJointBar.glb` 和 `MultiInstance.mscene.ron` 执行 UE §6 的 GS-01、02、05、06、08、11。实机重点核对 Lit／Wire／Normal 形变、双实例 GPU 区间、启停阴影、源文件覆盖与 Reimport，以及窄栏视觉和原生输入。命令与步骤见 [3D 蒙皮 UE 规格](designs/gpu-skinning-3d-ue.md#6-双端无窗口复现流程与逐项走查检查表)。

## Canvas Image Fill Inspector 与编辑预览（`subtask_fff32159`）

- `crates/me-editor/src/inspector_image_fill{.rs,/}` 和 `inspector_image_fill_actions{.rs,/}` 接通 Fold_UiImage、条件字段、`200 px` 紧凑布局、键盘环、数字草稿、缺图与缺切片状态。`inspector_2d.rs`、`inspector_2d_actions.rs`、`workspace.rs`、`keyboard.rs` 和 `controls/` 复用现有分派。滑条写 World 供两个视口同帧取样，松手提交一笔 `Edit UI Image Fill`，取消恢复捕获时的完整 `UiImage`。
- `rect_tool.rs` 和 `rect_tool_layout/strokes.rs` 接通 Scene · 2D 起射线与虚线前锋，借 `me-ui-bridge/src/canvas_image_fill.rs` 的 `CanvasFrame::image_fill_frame` 共用画面内切和整框像素对齐。`inspector_image_fill::checks::validate_layout(&UiTree, width)` 可供无窗口夹具直接调用，输入验收复用 `EditorInputController::route_key`、`handle_mouse_button` 和 `handle_window_focus_lost`，辅助线 ID 为 `scene_view::fill_guide::{Start,Front}`。
- 快检通过。`python scripts/check-arch.py`、`cargo check --locked -p me-editor --message-format=short` 均退出 0。`cargo test --locked -q -p me-editor image_fill` 7 通过，CanvasGroup Alpha 与标准滑条的定向回归各 1 通过，`cargo test --locked -q -p me-ui-bridge --lib image_fill` 4 通过，均退出 0。含 200／259／260／400 px Inspector 验证、880×640 实际输入环、单事务预览、Play／Stop、零量手柄、双视口同帧提取及 Game 辅助线隔离。
- 待批次验证。`task_d56b1fda` 提供已解析 Prefab 源与覆盖集事务后，将源传给 `inspector_image_fill::build`，菜单用 `me_scene::prefab_image_fill::revert_prefab_image` 生成值编辑并由统一 Prefab 事务提交值及覆盖集。现有 `revert_from_source` 接口已验证值还原及撤销。`ImageFillAmount` 轨道进入 `TrackProperty2D::ALL` 后复用现有 Driven by Timeline Preview 横幅，待动画分支联验。主程序在双端候选核对 CIFU-10 缺图像素和修复恢复、CIFU-11 Prefab 元数据与时间轴、CIFU-12 Game 像素隔离；真实鼠标 Shift 吸附、Alt+Tab 失焦及三档窗口盒模型留独立桌面走查。

## 3D GPU 蒙皮双实例夹具与双端验收（`subtask_f0cba481`）

- `assets/gpu-skinning-3d/` 提供两份原创 GLB、两份场景及其侧车。两段柱体在四个侧面各增加一对共享肘部顶点，封盖仍保留在两端，因此每份模型为 32 个硬边顶点、20 个三角形。肘环可插值 50／50 混合权重。生成器保留已有侧车及 GUID。两份场景保留规格相机、方向光和实例坐标。
- `crates/me-editor/src/headless_skinning_3d.rs` 及同名子目录接通正式导入、复制撤销重做、归档重开、切场清理、Inspector 启停、固定步与 Stop 恢复。对规格的五个命名顶点和背面肘顶点分别核对两个实例的世界坐标、阴影落点与权重。GPU 证据包括 640×360 sRGB 主图、同帧主深度和 CSM 深度采样、Shaded Wireframe。双端脚本串行运行两个正常帧和一次带结构化启动回执的损坏场景。
- Debug 定向回放在 AMD Radeon RX 6800 XT／Vulkan 上通过 Editor 36 项，失败 3 项。主深度和 CSM 分别有 5,672 和 234 个样点随 F0→F30 改变，F30 对照误差为 0。线框覆盖差异为 31,196 个像素，和解析变形后的 GPU 绘制对照差异为 0。损坏场景 Editor 仅记录一次 `UnnormalizedWeights`，主图与两张深度图等于静态对照。Player 返回 1，回执为 `SceneLoadFailed` 且写出错误码、实体和模型上下文，未生成 PNG。
- Editor 与 Player 各通过 4／7 项固定像素探针。保留原坐标及阈值。Editor 受光基准 luma 为 190.72，Player 为 190.01。两端问题如下。

| 规格探针 | Debug 实测和定位 |
| --- | --- |
| `A_shadow_dark (261,205)` | Editor F0、F30 均为 RGB `142,150,164`，Player 均为 `142,149,163`。luma 约为基准的 78.3%，未达到 65% 暗影判据。 |
| `B_shadow_bent (402,185)` | Editor 两帧均为 `114,187,203`，Player 两帧均为 `113,187,203`。实际深度约为 0.992508，规格地面点投影深度约为 0.994705，固定坐标落在较近的青色前景。 |
| `B_shadow_void (443,205)` | F30 两端均恢复至各自受光基准。F0 的 RGB 与各端 A 阴影相同，未达 65% 暗影判据。 |

本次快检通过四组暂存资产侧车配对、八文件生成复现、Python 语法、差异检查、架构检查及 Debug 编译。五张离屏 `UiTree` 图和树断言、Renderer 样点及 Player 日志位于 `tmp/docs-artifacts/testing-batches/gpu-skinning-3d/candidate-debug/`。正式 Release 候选、静态 glTF／动画回归和独立视觉走查待批次验证。

```powershell
python scripts/generate-gpu-skinning-3d.py --check
cargo build --locked --release -p me-editor -p me-player
python scripts/verify-gpu-skinning-3d.py --binary-dir target/release --candidate (git rev-parse HEAD) --static-tests
```

## Canvas 图像共享填充渲染（`subtask_c2445cb4`）

- 变更路径包括 `crates/me-base/src/{image_fill.rs,image_fill/,lib.rs,sprite_geometry.rs}`、`crates/me-gpu/src/projected_quad.rs`、`crates/me-render/src/{sprite_pass,sprite_skin}.rs`、`crates/me-ui-bridge/src/{canvas_draw,canvas_image_fill,canvas_dropdown,lib}.rs` 及填充、Dropdown 定向测试、`crates/me-editor/src/{canvas_clip_ghost,canvas_scene_camera}.rs`。
- 共享几何覆盖 5 种方法、全部起点和双向径向扫掠。Editor 与 Player 通过 `CanvasRuntime::append_primitives` 复用投影与采样。弹层图标继承绑定的 Filled Caption Image，保留各选项自身切片引用。0% 图像省略绘制，满量使用完整矩形。世界 Sprite 对 Filled 使用 Simple 绘制与边界。
- 定向快检中，`me-base` 7 项、`me-gpu` 3 项、`me-ui-bridge` 填充 4 项与 Dropdown 回归 10 项全部通过。测试命令及 Bridge、Editor 类型检查均退出 0。Bridge 与 Editor 快检使用隔离树的临时 `UiImage.fill` 字段，正式迁移与持久化随场景子单合入。
- 待批次验证。本条随 Canvas 图像填充母任务计数。合入正式场景字段后重跑下列定向命令。双端验收运行 Editor `--nographics --verify-canvas-image-fill` 和 Player `--headless-capture`，核对 CIFU-06、07、09、10、S0–S3 图集像素、缺图恢复与 10 步点击。复验风险集中于场景归档接线、各视口遮罩交集和图集真实线性采样。

```powershell
cargo test --locked -q -p me-base image_fill
cargo test --locked -q -p me-gpu --lib image_fill
cargo check --locked -p me-ui-bridge --message-format=short
cargo test --locked -q -p me-ui-bridge --lib image_fill
```

## Canvas 图像填充集成与验收回执（原单 `task_ddadaec2`，接续 `task_2fb7d99e`）

本项按一个功能登记，历史子单为同一功能的组成部分。基线 `af8b921`。保留 `57bf342 → e3c73ac → 8fe2731 → e77d2c7 → a2203ae → 796dc5a` 的原始提交。补入历史验收树的暂存和未暂存成果，固定 Debug 候选 `76af5b20032dc2ccf99db3e76e0a44a9ce6d0469`。

共享几何与渲染涉及 `crates/me-base/src/image_fill.rs`、`crates/me-gpu/src/projected_quad.rs`、`crates/me-ui-bridge/src/{canvas_draw,canvas_image_fill}.rs`。场景、作者态、动画与脚本涉及 `crates/me-scene/src/{canvas,canvas_transaction,prefab_image_fill,format/binary,script_host}.rs`、`crates/me-editor/src/inspector_image_fill*`、`crates/me-anim/src/anim2d/track.rs` 与 `crates/me-script/src/{image_fill,host_api}.rs`。实测入口在 `crates/me-editor/src/headless_canvas/image_fill/`、`crates/me-player/src/{canvas_events,presentation}.rs` 和 `scripts/verify-canvas-image-fill.py`。夹具在 `assets/canvas-image-fill/`，原有五对资产 GUID 保持，另加矩阵回放及侧车。可用 `scripts/generate-canvas-image-fill-fixture.py --check` 复核生成结果。

### 固定候选与复现

候选程序位于 `target/canvas-image-fill-76af5b2/bin/`。三程序通过同卷硬链接固定，验收前后散列一致。

| 程序 | SHA-256 |
| --- | --- |
| `me-cli.exe` | `21c6285915a85353123dadbc96a975050414ccc493ba589405fbe1fd52c94861` |
| `me-editor.exe` | `90a6665ef398612a5055b91cf6abc8468c5cc4a280433fd18763c3e3ed427c8c` |
| `me-player.exe` | `e20826a3d135d6bf455cce87914fbc3f9ec49409efde8ee83d21b5ac6809dc12` |

以下命令退出码均为 `0`。填充定向测试 35 通过，加上 MSCENE20 迁移 1 项及 Player 回放 4 项，合计 40 通过、0 失败。架构门禁报告 17 个软上限告警，五个指定高水位文件均零净增。对账编排 19 个子命令均退出 `0`。

```powershell
python scripts/check-arch.py
npm.cmd run check:asset-meta
python -B scripts/generate-canvas-image-fill-fixture.py --check
python -B scripts/verify-canvas-image-fill.py --fixture-only
python -B scripts/verify-canvas-image-fill.py --self-test
cargo build --locked -p me-cli -p me-editor -p me-player --message-format=short
cargo test --locked -q -p me-base -p me-gpu -p me-anim -p me-scene -p me-script -p me-ui-bridge -p me-editor -- fill
cargo test --locked -q -p me-scene --lib sprite_skin_2d_frozen_v20
cargo test --locked -q -p me-player --bin me-player canvas_events
git diff --check af8b921 76af5b2
python -B scripts/verify-canvas-image-fill.py --binary-dir target/canvas-image-fill-76af5b2/bin --baseline-ref af8b921 --report tmp/docs-artifacts/testing-batches/canvas-image-fill/task_ddadaec2.json
```

### CIFU 逐项结果

| 项目 | 结果 | 同候选证据 |
| --- | --- | --- |
| CIFU-01 | 通过 | 架构、暂存和夹具侧车检查、五个文件零净增、Editor 模块行数与候选 SHA-256 通过。 |
| CIFU-02 | 通过 | UiImage 四模式与字段矩阵、世界 Sprite 三模式、隐藏值保留。 |
| CIFU-03 | 通过 | 五种方法的起点顺序、跨方法钳制和单步撤销／重做。 |
| CIFU-04 | 部分通过 | 离屏 Scene／Game 同帧、Esc 和焦点处理器回滚、松手单事务通过。真实 Shift 连续吸附与 Alt+Tab 归入 DESK。 |
| CIFU-05 | 通过 | 非法草稿、有限值钳制、Tab／Shift+Tab、方向键和 Home／End、快捷键隔离。 |
| CIFU-06 | 通过 | 水平／垂直各两起点、四档进度、原位 UV、P14 带边框子切片。每端每态 376 个条形矩阵探针。 |
| CIFU-07 | 通过 | 三径向各四起点与双转向、四档进度、240×80 对角线。每端每态 2,256 个径向矩阵探针。0% 发射 0 图元，100% 单 Quad。 |
| CIFU-08 | 通过 | S0 散图、S1 pad=2、S2 pad=8、S3 删页回退均确认实际绑定。两端四态全屏最大通道差均为 `0/255`，P08 邻图洋红污染像素为 0。打包器实测页尺寸 136×116、160×128，规格示例为 172×68、208×80。 |
| CIFU-09 | 通过 | RectMask2D、ScrollRect 视口与 clip_children 裁剪及双祖先遮罩交集。双端各通过 F1～F10，终值 `5/2/0/1/1`，各通过额外 112 次矩阵点击。0% 可在 Scene 选中并按矩形命中。 |
| CIFU-10 | 通过 | 缺图检查 96 格、缺切片检查 64 格。两端棋盘格相位、引用保留、恢复画面全屏差 `0/255`。Editor 检查红框与首帧恢复。 |
| CIFU-11 | 部分通过 | 旧 RON 默认不写 fill，MSCENE21／20 读取、保存重开、QuickJS 与动画同帧出图及 Stop 恢复通过。Prefab 值级四键独立合并和单项还原通过。关联实例的覆盖标记、菜单还原、源传播及覆盖集事务待 `task_d56b1fda` 接通后补验。 |
| CIFU-12 | 通过 | 1600×900、1024×720、880×640 离屏布局分别测 400／320／200 px Inspector。Scene 导引隔离，Game 与独立 Player 逐像素一致。 |

每端每态的 2,632 个新增矩阵探针和 80 个固定探针，实测 RGBA 最大通道差为 `0/255`。跨端和端内图集各对比的全屏最大通道差均为 `0/255`。命令、逐项断言与散列见 [双端回执](../tmp/docs-artifacts/testing-batches/canvas-image-fill/task_ddadaec2.json)（SHA-256 `02ad6e85f4f3fd48dbad399d04c72f113ab21af687fed56df20c75f3bf70cc61`）与 [定向测试回执](../tmp/docs-artifacts/testing-batches/canvas-image-fill/targeted-tests.json)。验收沙盒已清理。

### CIFU-11 Prefab 关联实例四键待验（`task_a057d7e1`）

原视觉单 `task_8f0943d3` 与原生接续 `task_2a12d1fc` 引用本节。依据 [Canvas 原生补验接续](designs/canvas-image-fill-round1.md) 与 [Canvas 制作规格 §2.4、CIFU-11](designs/canvas-image-fill-ue.md)。CIFU-11 当前为**部分通过**。沿用上文 `76af5b2` 固定 Debug 的旧 RON 默认字段省略、MSCENE21／20 读取与保存重开、四键值级合并及单项还原、QuickJS 与动画同帧及 Play／Stop 恢复。`Get-FileHash` 复算 `target/canvas-image-fill-76af5b2/bin/me-editor.exe` 与 `me-player.exe`，两份 SHA-256 均匹配上表。旧验收原始 JSON 在登记路径缺件，历史命令与结果沿用本台账。

`git ls-remote --heads origin '*d791b644*' '*d56b1fda*' '*a057d7e1*'` 退出 `0`，列出分项提交 `7d87b5d`（源身份）、`02bfe4d`（差异与源传播）及 `47eeef7`（事务）。三项 `git merge-base --is-ancestor <分项提交> HEAD` 均退出 `1`。工作台任务 `task_d791b644` 尚待交付，本次查验的分支与分项工作树未提供可验收的集成提交、固定 Editor 指纹、双实例夹具或关联回执。`76af5b2` 的 Inspector 调用向填充面板传入空 Prefab 源，关联实例四键验收尚未执行。本次执行的是依赖、版本与指纹核对。

| 关联键 | 独立覆盖标记 | 单项菜单还原 | 同源双实例传播 | Undo／Redo | 实测状态 |
| --- | --- | --- | --- | --- | --- |
| `ui_image.fill.method` | 仅 Method 行标记 | 恢复源方法，清除此键，保留其他键 | 修改源方法后，仅未覆盖该键的实例更新 | 方法值与覆盖集同步撤销和重做 | 待验 |
| `ui_image.fill.origin` | 仅 Origin 行标记 | 恢复源起点，清除此键，保留其他键 | 修改源起点后，仅未覆盖该键的实例更新 | 起点值与覆盖集同步撤销和重做 | 待验 |
| `ui_image.fill.amount` | 仅 Amount 行标记 | 恢复源进度，清除此键，保留其他键 | 修改源进度后，仅未覆盖该键的实例更新 | 进度值与覆盖集同步撤销和重做 | 待验 |
| `ui_image.fill.clockwise` | 仅 Clockwise 行标记 | 恢复源方向，清除此键，保留其他键 | 修改源方向后，仅未覆盖该键的实例更新 | 方向值与覆盖集同步撤销和重做 | 待验 |

收到 `task_d791b644` 的集成提交、含未提交变更的构建输入清单、工具链与配置、冻结 Editor 的路径与 SHA-256、双实例夹具以及运行命令和已有回执后，先核对指纹与逐键证据，再运行缺项。补验记录放在 `tmp/docs-artifacts/testing-batches/canvas-image-fill/task_19ceb0fe/task_a057d7e1/`。关联实例验收命令和退出码待同候选交付后填写。

后续 `task_78bfcbd2` 已在 `f41de27` 固定 Release Editor 上验证标记、菜单还原与同事务 Undo／Redo，并在同源码生产场景层复核四键各自的双实例源传播。对应回执可供原视觉单复用。[四键实测](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/cifu11-four-keys.json)


### 视觉单交接（原单 `task_a4f21ae0`，接续 `task_8f0943d3`）

从仓库根目录准备独立夹具目录，在独立 Windows 桌面会话启动固定程序，核对字段、Inspector 窄栏、Scene／Game 与缺图反馈。窗口关闭后清理 `visual/`。

```powershell
$bin = (Resolve-Path 'target/canvas-image-fill-76af5b2/bin').Path
$fixture = 'tmp/docs-artifacts/testing-batches/canvas-image-fill/visual'
$scene = 'assets/canvas-image-fill/scenes/canvas_image_fill_matrix.mscene.ron'
New-Item -ItemType Directory -Force "$fixture/assets" | Out-Null
Copy-Item -Recurse 'assets/canvas-image-fill' "$fixture/assets"
Push-Location $fixture
try {
    & "$bin/me-editor.exe" --mscene $scene
    & "$bin/me-player.exe" --project . --scene $scene --width 1280 --height 720
} finally {
    Pop-Location
}
```

原生待测项为 DESK-01 真实鼠标按住 Shift 的 5% 连续吸附、松手撤销，DESK-02 拖动中 Alt+Tab 后值、脏标和历史的回滚，及三档实际窗口的 Inspector 视觉走查。风险集中于原生事件顺序、DPI 与关联 Prefab 的覆盖集联动。依据工作区接续大纲 `docs/designs/canvas-image-fill-round1.md` 和 [Inspector 和预览 UE](designs/canvas-image-fill-ue.md)。

## Sprite 法线配对、线性图集与散图回退（原单 `task_16fea74a`，接续 `task_af1426a5`）

从 `e18e325` 快进合入资产及解析提交 `459f90b → 90859e0 → 52439a2`，再接资产与 Cook／Player 提交 `2d26b0b → 696b9e0`，分别来自 `3726c75` 和 `aa59dfc`。固定代码候选 `696b9e08b5e00c03b8b31727482946ca749cf51c`，crate 内容与隔离候选 `aa59dfc` 一致。下属回执保留在 `108b3b7` 与 `df1e6f4`。

- `crates/me-asset/src/{sprite_normal.rs,sprite_index.rs,meta.rs,sprite_atlas/}` 保持 schema 2 和现有 GUID。配对采用 GUID 优先，可按路径配对。图集派生法线切片并诊断矩形冲突，线性 `Rgba8Unorm` 页以 `[128,128,255,255]` 填底。纯 sRGB 图集的内容键、清单和像素保持兼容。
- `crates/me-render/src/{sprite_assets.rs,sprite_normal_assets.rs}` 独立解析主图与法线。GPU 读回覆盖图集／散图四种组合、独立归一化 UV、边缘限幅与最近邻纹素原点。缺页、陈旧页或源矩形不匹配可转散图。改名、重导入及重烘焙后恢复正确采样。无有效法线时返回平面分支，诊断去重。
- `crates/me-cli/src/{cook.rs,build_cmd.rs,export.rs,sprite_normals.rs,sprite_normals/}` 从既有构建和导出入口收集场景 Sprite、未来动画帧及 Tile／RuleTile 的法线依赖。原图和侧车随包。可选法线损坏时保留独立有效图集发布，必需主图保持严格校验。`crates/me-player/src/presentation/sprite_normals.rs` 在启动预检复用同一解析器。

### 主工作区定向验证

| 命令 | 退出码 | 实测 |
| --- | --- | --- |
| `cargo test --locked -q -p me-asset -p me-render -- normal` | `0` | 19 项通过。四种驻留组合的独立 UV、GPU 纹素误差 ≤1、配对异常与修复恢复。 |
| `cargo test --locked -q -p me-asset -p me-render -- atlas --skip normal` | `0` | 8 项通过。既有图集发布、读取与回退。 |
| `cargo test --locked -q -p me-cli --test sprite_normal` | `0` | 2 项通过。Windows／Web／Android 载荷，六类可选法线异常构建退出 0，缺失或损坏主图构建退出 1。 |
| `cargo test --locked -q -p me-player --bin me-player presentation::tests::player_` | `0` | 3 项通过。世界 Sprite、未来动画帧、瓦片预检，缺页回退及主图拒绝。 |
| `cargo test --locked -q -p me-cli --test particle_build` | `0` | 1 项通过。既有粒子载荷回归。 |
| `cargo check --locked -p me-editor -p me-player --message-format=short` | `0` | 双端 Debug 类型检查通过。 |
| `python -B scripts/check-arch.py`、`npm.cmd run check:asset-meta`、`git diff --check e18e325 HEAD` | 均为 `0` | 23 个 crate，17 个既有行数软告警，资产侧车和差异检查通过。 |

合计 33 项通过、0 失败。[定向回执](../tmp/docs-artifacts/testing-batches/sprite-normal-assets/task_af1426a5/targeted.json) SHA-256 为 `ec1ec6188726dc865ce0ef7f41bd6119b4d77e4b4d8a8a1059519421adb45c34`。两个隔离工作树已回收，交付分支保留。

### 运行接线交接（`task_ff502162`）

- `SpriteAssetIndex::resolve_normal_pair(albedo: SpriteKey) -> Result<Option<ResolvedSpriteNormal<'_>>, SpriteNormalIssue>` 提供配对、线性资源及裁剪信息。
- `SpriteAssets::resolve_normal(&mut SceneRenderer, albedo: SpriteKey) -> Option<(SpriteTexture, SpriteSampling)>` 提供独立纹理和驻留状态。使用法线自己的 UV 和最近邻原点。无有效法线时走平面分支，`normal_status(albedo)` 提供恢复和失效诊断。

实现与定向检查随原资产前置交付。方向光场、Editor／Player 实际受光和 Release 四场景像素属于下游验收。Windows、Web 和 Android 已比较运行包载荷，目标环境原生运行留固定候选单。依据 [Sprite 法线系统规格](designs/sprite-normal-lighting-2d.md)。

## 2D CPU 粒子序列帧集成（原单 `task_758db8f3`，接续 `task_d4443f11`）

`rewrite/v2` 合入 `b4e782b → 99a7df3 → 299e83e → 0fc8114 → bc70fe0 → 794ac9a`。固定 Debug 源码候选为 `794ac9a3b36d293a4129c42327485a80a21131e5`。前五笔分别来自 `2077cdc`、`106e5cf`、`a572955`、`433baf3`、`ade275b`。末笔隔离严格粒子槽解析与普通 Sprite 的法线就绪缓存，并覆盖同 GUID 的坏槽与正常 Sprite 并存。

- `crates/me-vfx/src/{flipbook,config,simulation}.rs` 由固定步输出 `ParticleQuad2D.frame_index`。PCG 槽 6 用于出生相位，容量淘汰仍消耗出生请求序号。归档写出 `MSCENE23`，按冻结的 `MSCENE22` 布局读回现有 Canvas 填充、Sprite 和蒙皮字段，兼容历史读档。相关接口位于 `crates/me-scene/src/format/{binary.rs,legacy/v22.rs}` 与 `crates/me-scene/src/prefab_particle_fields.rs`。
- `crates/me-render/src/{particle_2d_assets.rs,particle_2d_frame.rs,particle_2d_frame/sprites.rs}` 逐槽解析，按相邻绑定页保序分批。Frame Debugger 的 `OrderedQuadSource` 记录实际 GUID、切片和排序键。空表回退外层单图，空槽提交染色 Solid，Editor 仅对缺帧槽显示缺图。Player 在 F0 前校验全部激活槽并输出画家序 `frame_indices`，图集缺页时可用有效源图。入口为 `crates/me-player/src/presentation/particles.rs`。
- `crates/me-editor/src/inspector_particle_2d_flipbook*.rs`、`particle_preview*.rs` 和 `particle_prefab.rs` 接入帧表、缺帧重绑、200 px 布局、逐步预览及单笔事务。`headless_particles_2d_flipbook.rs` 接入 `--verify-particles-2d-flipbook`。夹具位于 `assets/particles-2d-flipbook/`。
- `crates/me-cli/src/sprite_normals/authored/particles.rs` 将激活帧表接入共用载荷闭包。Windows、Web、Android 的暂存包携带图集页和回退源图。无效激活槽在写包前报错。

### 主工作区定向检查与 Debug 双端复验

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `cargo build --locked -p me-cli -p me-editor -p me-player --message-format=short` | 0 | Editor、Player、CLI 构建成功。 |
| `cargo test --locked -q -p me-vfx flipbook` | 0 | 7 项通过。 |
| `cargo test --locked -q -p me-scene --lib format::` | 0 | 95 项通过。 |
| `cargo test --locked -q -p me-scene particle -- --skip format::` | 0 | 6 项通过。 |
| `cargo test --locked -q -p me-render particle_2d` | 0 | 6 项通过。 |
| `cargo test --locked -q -p me-render sprite_normal` | 0 | 5 项通过。 |
| `cargo test --locked -q -p me-player particle_flipbook` | 0 | 2 项通过。 |
| `cargo test --locked -q -p me-player player_sprite_normal_preflight` | 0 | 1 项通过。 |
| `cargo test --locked -q -p me-editor flipbook` | 0 | 6 项通过。 |
| `cargo test --locked -q -p me-cli --test particle_build --test sprite_normal` | 0 | 4 项通过。 |
| `python -B scripts/check-arch.py`、`npm.cmd run check:asset-meta`、`python -B assets/particles-2d-flipbook/verify.py --check-assets`、`git diff --check 8670bf4..794ac9a` | 均为 0 | 23 个 crate，17 个既有文件行数软告警。夹具 11 对资产和侧车、25 个帧真值通过。 |

定向测试最终 **132 项通过、0 失败**。两条渲染测试命令初跑因新增断言要求 `LoadedSprite: Debug` 退出 101，`ceed258` 修正测试断言，两条命令复测退出 0。双端驱动首轮 96 项通过，图集页枚举与清理受 Win32 长路径影响。`4121ed7` 让验证驱动以扩展长度路径枚举图集页并回收暂存，复用构建输入一致的固定二进制复跑。

```powershell
$bin = 'target/particle-flipbook-794ac9a/bin'
crew-build -- python -B assets/particles-2d-flipbook/verify.py --editor "$bin/me-editor.exe" --player "$bin/me-player.exe" --baseline-player target/canvas-image-fill-76af5b2/bin/me-player.exe --run-id task_d4443f11-794ac9a-recheck
```

复跑退出 **0**，通过 **98 项**，0 失败、0 未执行。实机为 AMD Radeon RX 6800 XT／Vulkan，320×180 RGBA。74 项像素检查最大通道差和差异像素数均为 0。Editor 独立回执 14 项通过，含 UE-PF-01～06。双端进程 70 次退出 0，唯一预期非零为 C2。Player 在 F0 前拒绝 `MissingSlice_Emitter`（场景 ID 2）的 `frames[1]`，诊断含 Sprite GUID、路径和缺失切片 2，退出 1 且无 PNG。B 的 F2～F4 验证相邻跨页批次、GUID／切片与画家序。C3 验证 padding 2→8 和缺页回源，作者文件哈希变更 0 个。C4 的 F0～F10 与接入前 `76af5b2` Player 的像素及粒子日志逐帧一致。

固定 Debug SHA-256。

- `me-editor.exe` 为 `9cbdb5652a3f860a0f0352b0d17de79e71b4521749ac18672b3f6769e5ed78ea`。
- `me-player.exe` 为 `11de9381b660a67aedff46260f2b9e6ff60a404d347665aa54e68db9e20ea573`。
- `me-cli.exe` 为 `77d79e8f53f8e433602a2db98e2d7c545f3952233ec126fac19c37607e26fca9`。
- 接入前 Player 为 `e20826a3d135d6bf455cce87914fbc3f9ec49409efde8ee83d21b5ac6809dc12`。

[双端逐项回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_d4443f11-794ac9a-recheck/summary.json) SHA-256 为 `5a79c82a01de27c4e540fe9a80ea7c3d1f2b98862ac911c0fcbe9850a2254358`。[定向首轮回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_d4443f11/targeted.json) SHA-256 为 `45f31dd88505087851df9560ef4d4d6aef3a7c76d1519152db6e155df24a8d23`。[渲染定向复测](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_d4443f11/targeted-render-recheck.json) SHA-256 为 `1c750bf00a0ebe4b50a25c9bbbdb0c7fef199d921a1927ff0fa6f8854dabb681`。[构建与二进制清单](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_d4443f11/candidate.json) 和 [静态回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_d4443f11/static.json) 保留于本地证据目录。复跑工程、图集缓存和离屏抓帧已清理。四个子任务隔离工作树已回收，交付分支和固定 Debug 二进制已保留。

### 候选交接与待测

实现已合入，候选分支为 `codex/task-d4443f11-particle-flipbook`。固定 Release A～C 与三端包回归交 `task_ae14e91c`，原生拖放、进度滑轨、失焦取消和窄栏视觉走查交 `task_db060a10`。当前三端结论覆盖 Cook 与载荷暂存，目标环境的原生运行纳入批次。归档后续变更需保留 `MSCENE23` 的读档路径。验收依据为 [系统规格](designs/particles-2d-flipbook.md) 与 [编辑器规格](designs/particles-2d-flipbook-ue.md)。

## 正交 2D 跟随相机（接续 `task_180d0e5c`）

### 编辑前置 `task_1f33e149`

复用 `6ed47c2` 的作者态模块。创建、挂载、显式对齐及手柄松手分别走单笔场景事务。Inspector 接通目标拾取、重绑、状态诊断、200 px 布局与键盘焦点。Scene 描边和手柄独立于 Game／Player。普通 Locate 高亮目标并保持相机选中，Alt+Locate 切换选中。

- `crates/me-editor/src/inspector_camera_follow_2d.rs` 及同名子目录承接 `Fold_CameraFollow2D`、`CamFollowTargetPickerPopup`、`CreateCameraFollow2DBtn` 与 `Add2D_CameraFollow` 路由。
- `crates/me-editor/src/{camera_follow_gizmos.rs,scene_2d_gizmo_input.rs}` 接通 Offset、Dead Zone、Bounds 命中及 Esc／失焦取消。最终 `controls.rs` 为 955 行，分发器 88 行。

### 共享集成 `task_ed9d1dbd`

在 `6d2e12f` 上合入 `a0dc497`、`abc9edc`、`6ed47c2` 与 `2f63dfd`，并保留已集成的粒子和 Sprite 法线依赖。写出 `MSCENE24`，按旧布局继续读取 `MSCENE23`、`MSCENE22` 及历史归档。两个固定见证放在 `crates/me-scene/src/format/fixtures/camera_follow_v{22,23}.{bin,ron}`。`MSCENE23` 见证用 `794ac9a` 的 CLI 写出，包含激活的粒子帧表，SHA-256 为 `f8728dcb72a5ed4fab5404c2c207204569746a1b30fc8908d230d10f67a2bb42`。

- `crates/me-base/src/camera_follow_2d.rs`、`crates/me-render/src/{camera_follow.rs,pixel_perfect.rs}` 和 `crates/me-scene/src/camera_follow_2d.rs` 共用 f64 死区、指数阻尼、边界及目标状态机。固定步在物理写回后更新。QuickJS 瞬移和切镜在渲染提取前生效，像素内缩只应用于采样映射。
- `crates/me-scene/src/{camera_follow_transaction.rs,format/camera_follow.rs}` 按稳定 ID 解析绑定。删除保留 `Missing(stable_id)`，一次撤销恢复实体和引用。Editor Stop 恢复作者快照、脏标和撤销栈。
- `crates/me-editor/src/headless_camera_follow_2d.rs` 接入真实启动入口。`crates/me-player/src/{headless_capture.rs,camera_follow_report.rs}` 用同一夹具在 F20 后执行删除、F31 前撤销，逐步检查稳定 ID 重连。`assets/camera-follow-2d/` 和 `scripts/verify-camera-follow-2d.py` 提供坐标真值、双分辨率像素对照及报告。

### 候选与实测

固定 Release 源码为 `feb9c189184781a14c4491ae06c2b050eabc9c2b`。正式验收在 AMD Radeon RX 6800 XT／Vulkan 上执行。同一对固定二进制覆盖 1280×720 和 1024×768。

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `python -B scripts/check-arch.py`、`npm.cmd run check:asset-meta` | 均为 0 | 23 个 crate，17 个文件行数软告警。资产门禁 25 项，配对无误。 |
| `python -B assets/camera-follow-2d/generate_fixtures.py --check`、`check_checkpoints()` | 均为 0 | 夹具字节与坐标真值自检通过。 |
| `cargo test --locked -q -p me-base -p me-render -p me-scene -p me-script -p me-editor -p me-player -- camera_follow format:: loaded_scene_is_queryable_before_first_tick typescript_fixture_runs_four_uninstrumented_player_frames` | 0 | 122 项通过、0 失败，其中 Scene 111 项。验证相机事务、QuickJS、历史归档、粒子帧表及 Player F0 查询。 |
| `cargo build --locked --release -p me-editor -p me-player --message-format=short` | 0 | Editor、Player 统一构建，二进制冻结。 |
| 双端命令见下 | 0 | 35 项通过、0 失败，58 个进程均退出 0。共 2968 个逐帧坐标样本，最大连续坐标误差 8.68e-07，64 项 RGBA8 对照的最大通道差为 0。 |

- CF-01 检查死区、阻尼尾段、F150 精确收敛和取整；CF-02 检查大边界钳制、小边界居中、分数内缩和两侧边缘。Player 的 F0 和零尺寸恢复后继续按实际视野钳制。
- CF-03 检查阈值瞬移及 F10 的 Smooth／Snap。CF-04 同时通过失活与真实删除两支，删除期间冻结，双方各一条缺失告警，F31 撤销重连稳定 ID 并恢复追随。
- CF-05 旧式普通正交、像素正交及透视的位姿与像素对照通过。旧像素相机夹具在黑边保留 Overlay 控件，冻结帧全屏对账仍为 0。CF-06 Play／Pause／Step／Stop 恢复作者值、脏标和撤销栈。
- CF-UE-01～10 通过真实可交互 UI 树及输入路由，含创建／挂载、非法目标拒绝、Locate、手柄取消和一次撤销、Scene／Game 隔离、Tab、200 px 尺寸与归档重开。CF-UE-09 来自双端两档分辨率结果。

定向联编修复了 `MSCENE02` 的缺省字段和 Player 捕获拆分后的常量引用。Debug 实跑补齐了夹具必填 RON 字段，并按当前控件纠正禁用项、Locate、Stop 和 Tab 的验证。Debug 首轮还记录了旧夹具 Overlay 黑边探针及验证脚本更新造成的候选变更判定。正式 Release 从固定提交独立完整复跑。

```powershell
$bin = (Resolve-Path 'target/camera-follow-feb9c18/bin').Path
crew-build -- python -B scripts/verify-camera-follow-2d.py --candidate . --editor "$bin/me-editor.exe" --player "$bin/me-player.exe" --run-id release-feb9c18
Push-Location assets/camera-follow-2d
try {
    & "$bin/me-editor.exe" --mscene scenes/Case02_BoundsClampAndCenter.mscene.ron
    & "$bin/me-player.exe" --project . --scene scenes/Case02_BoundsClampAndCenter.mscene.ron --width 1280 --height 720
} finally {
    Pop-Location
}
```

- Editor SHA-256 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。
- Player SHA-256 `e6486dd5f5e0f9814af654b084e18f715c9c4212f5557951e6ae112602f25a47`。
- [双端逐项回执](../tmp/docs-artifacts/testing-batches/camera-follow-2d/release-feb9c18/summary.json) SHA-256 `6996ae20c3ee9fe9eb1cb2e36c4c3869ded1f8bf09112e4dab177d40862eadf8`。[逐帧坐标](../tmp/docs-artifacts/testing-batches/camera-follow-2d/release-feb9c18/samples.csv)、[Editor 独立回执](../tmp/docs-artifacts/testing-batches/camera-follow-2d/release-feb9c18/editor-summary.json) 与 [二进制清单](../tmp/docs-artifacts/testing-batches/camera-follow-2d/release-feb9c18-candidate.json) 已保留。临时工程、离屏抓帧和旧 Debug 二进制已回收。

CF-06 同场景补验使用固定 Release 双端。在隔离夹具中把 Case06 的双轴阻尼改为 0.10，并送入 Case01 数值跟踪入口。两档分辨率的 F30、F150 共 4 项像素对照零差异，对应 364 个逐帧样本一致。四个 Player 进程均退出 0。补验的 Editor 进程因替换场景的起始位姿改变了 CF-UE-02 耳柄探针而退出 1，两条运行轨迹通过。正式夹具的 CF-UE-02 通过。[同场景补验回执](../tmp/docs-artifacts/testing-batches/camera-follow-2d/cf06-runtime-summary.json)。

### 视觉交接

候选分支为 `codex/task-180d0e5c-camera-follow`。`task_ad0dddee` 可沿用上述固定二进制及 CF-UE 结果。原生鼠标命中、实际 Shift／Alt 手柄操作、跨窗口失焦、桌面 DPI／IME 和双视口视觉走查留原视觉单。验收依据为 [系统规格](designs/camera-follow-2d.md) 和 [编辑器规格](designs/camera-follow-2d-ue.md)。

`task_dc26b109` 已为同一固定候选补充隔离夹具生成、原生 Play 位移及 Scene 撤销路由验证，交接 `task_f32fb2bd`。本次为原生复现补测，沿用既有功能批次。启动命令、实测字段和剩余条件见 [原生夹具复现](designs/camera-follow-2d-native-repro.md)。

## 2D 粒子序列帧固定 Release 验收（`task_ae14e91c`）

共同候选源码 `e8ef2979a5e261fa020bb01d6be367ce7f215c44`，继承粒子集成交付 `6d2e12f` 和随后相机集成的 `MSCENE24` 读写。Rust/Cargo 1.100.1，`x86_64-pc-windows-msvc`，锁定 `Cargo.lock`，默认 Release ThinLTO 配置。构建前后核对工作树及配置。改动范围只有台账的既有未提交段和未跟踪 Markdown 规格。路径、Git 树、未提交差异与未跟踪文件指纹均记录在 [源码与配置清单](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/source-inputs.json)，清单 SHA-256 `10deb826d1d4b79df6e09a65644853acbf5ae686f5319a43d8346a71895fa016`。构建后未跟踪的相机接续大纲发生更新，另有 [验收结束时的指纹差异](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/post-verification-inputs.json)。

同一次受管构建显示 Editor、Player 为 `Fresh`，两份 SHA-256 与 `feb9c18` 验收清单逐字节相同。Cook CLI 随相同配置重建。`794ac9a` 的 Debug 回执保留为实现阶段证据。C4 以 `eca87eb` 记录的原 CPU 夹具与真值为依据，使用已核对 SHA-256 的接入前 `76af5b2` Player 运行对照。`Main`、`Mixed`、原粒子真值和混排所需瓦片素材在三个版本间字节一致。

| 命令 | 退出码 | 实测 |
| --- | --- | --- |
| `cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short -v` | 0 | 同一候选三程序齐备。 |
| `python -B scripts/check-arch.py`、`npm.cmd run check:asset-meta`、`git diff --check 6d2e12f..HEAD` | 均为 0 | 23 crate，17 个行数软告警。资产门禁通过。 |
| `python -B assets/particles-2d-flipbook/verify.py --check-assets` | 0 | 11 对夹具与侧车、25 个帧真值。 |
| `cargo test --locked -q -p me-vfx -p me-render -p me-scene -p me-editor -p me-player -- particle flipbook sprite_normal format::` | 0 | 154 项通过、0 失败。覆盖固定步、Scene 归档、编辑事务、Player 预检、图集和法线回归。 |
| `cargo test --locked -p me-cli --test particle_build --test sprite_normal -- --nocapture` | 0 | 4 项通过、0 失败。通过 `MENGINE_QA_CLI` 直接使用冻结的 Release CLI 与同目录 Player，两者在测试前后均匹配固定指纹。 |
| 双端夹具命令见下 | 0 | 98 项通过、0 失败、0 未执行。70 个子进程退出 0，C2 一个子进程按预期退出 1。 |
| `crew-build -- python -B tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/verify-legacy-mixed.py` | 0 | 原 CPU Editor 的 8 项检查通过，Mixed F1 的两端与接入前 Player 像素、日志一致。 |

- **A**。F0～F11 三种固定步序列对账，含 Loop、Clamp、F4→F1→F4 往返和 Restart 种子保持。
- **B**。F5 容量释放后出生序号 4，帧槽为蓝色槽 2。F2～F4 两种排序的混色真值通过。单绑定槽 Frame Debugger 记录相邻跨页 Draw Call 的实际 GUID、切片及排序来源。
- **C1～C2**。空表回退外层 Sprite 并去重告警，显式空槽输出白或青色 Solid 且零告警。Editor 只在命中缺片槽时出现缺图，重绑和一次撤销均通过。Player 在 F0 前拒绝 `MissingSlice_Emitter` 的 `frames[1]`，诊断包含路径和切片 2，退出 1 且无 PNG。
- **C3～C4**。padding 2→8 重烘焙和缺页散图回退通过，保持暂停状态和作者资产 SHA-256。旧单图保存重开后 `flipbook` 默认字段保持省略，F0～F10 的日志及 RGBA8 与接入前 Player 一致。旧混排序保留 Tilemap、Alpha 粒子、Sprite、Additive 粒子层次，F1 关键像素 `[188,188,137,255]`。
- **三端载荷**。Windows、Web、Android 验证场景、活跃槽、外层回退、图集页、全体成员源图和侧车闭包。Web 清单 BLAKE3 与实际文件一致，Android 载荷位于 `app/src/main/assets/`。三端各 5 类坏槽构建按预期退出 1，诊断带场景、实体和槽号，尚未创建输出目录。可选法线的有效载荷与异常分支定向通过。

三端载荷首轮的 4 项测试通过。Cargo 自动链接的 CLI 指纹与冻结版不同，指纹核对退出 1。测试接线 `e4b4ada` 让 `crates/me-cli/tests/particle_build.rs` 和 `crates/me-cli/tests/sprite_normal.rs` 支持指定冻结 CLI，保持发布源码不变。复跑命令先设置 `$env:MENGINE_QA_CLI = (Resolve-Path 'target/particle-flipbook-release-e8ef297/bin/me-cli.exe').Path`。首轮详见 [指纹不匹配回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/cook-automatic-rejected.json)。

Mixed 冒烟首轮的 Editor 八项通过。附加脚本在已重存的场景上检查原 RON 字节，因归档升级退出 1。复跑让固定 Player 读取重存 RON，接入前 Player 读取原始 RON，并对账日志和全帧像素。

实机为 AMD Radeon RX 6800 XT／Vulkan，320×180 RGBA8。A～C 的 74 项图像对账及 C4 的 11 个接入前帧对照均为零差异。另有 Mixed F1 的两次全帧对照零差异。Editor 独立回执 14 项通过，含 UE-PF-01～06。

```powershell
$bin = (Resolve-Path 'target/particle-flipbook-release-e8ef297/bin').Path
$base = 'target/canvas-image-fill-76af5b2/bin/me-player.exe'
crew-build -- python -B assets/particles-2d-flipbook/verify.py --editor "$bin/me-editor.exe" --player "$bin/me-player.exe" --baseline-player $base --run-id task_ae14e91c-release-e8ef297
& "$bin/me-editor.exe" --mscene 'assets/particles-2d-flipbook/scenes/LifetimeLoop.mscene.ron'
& "$bin/me-player.exe" --project . --scene 'assets/particles-2d-flipbook/scenes/LifetimeLoop.mscene.ron' --width 320 --height 180 --frames 1 --headless-capture 'tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/visual-f1.png'
```

- Editor SHA-256 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。
- Player SHA-256 `e6486dd5f5e0f9814af654b084e18f715c9c4212f5557951e6ae112602f25a47`。
- CLI SHA-256 `c8cecda46ea407ed2b86116eab74c0cc1e68402c03e27ce2e319cdce743ad1c8`。
- 接入前 Player SHA-256 `e20826a3d135d6bf455cce87914fbc3f9ec49409efde8ee83d21b5ac6809dc12`。

[双端逐帧回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c-release-e8ef297/summary.json) SHA-256 为 `6ac8da19b07c6c212e53beb67960d600951c0f37b01faa6b5129fe857c701317`。[三程序清单](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/candidate.json)、[跨包回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/cross-package.json)、[三端载荷回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/cook-release.json) 和 [旧混排回执](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c/legacy-mixed.json) 保留。测试工程、烘焙页、导出包与离屏图已清理，固定候选供下游复用。

视觉接续 `task_db060a10` 使用分支 `codex/task-ae14e91c-particle-release` 和以上二进制。原生拖放、滑轨、跨窗失焦和窄栏实际窗口走查留该单。Web／Android 原生运行沿目标平台批次验证。依据 [系统规格](designs/particles-2d-flipbook.md) 与 [编辑器规格](designs/particles-2d-flipbook-ue.md)。

### 2D 粒子序列帧固定 Release 移交与平台待测（`task_21414115`）

沿用 `task_ae14e91c` 的源码 `e8ef2979a5e261fa020bb01d6be367ce7f215c44`（树 `87b0a613a4132dc388ba1aa5d60f63b381425672`）及 `d1f2c9c` 台账。`e4b4ada` 只接入冻结 CLI 的测试入口。历史构建使用 Rust/Cargo 1.100.1、`x86_64-pc-windows-msvc`、`--locked`、Release ThinLTO、16 个 codegen units，台账记载当时工作区附带未提交台账及未跟踪 Markdown 规格，构建后仅相机草案有变化。历史 `source-inputs.json` 缺件，具体未提交文件字节与外部配置的核对沿用台账记录。当前 `rustc -vV`、`cargo -vV` 的版本和宿主、候选树的 Cargo 配置及锁文件均已复核。

本次复算 `target/particle-flipbook-release-e8ef297/bin/` 下三份程序的 SHA-256，均匹配上节。Editor 指纹为 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`。三程序 `--engine-info` 均退出 `0`，返回各自角色和 Windows x86_64 宿主。冻结程序、实际命令和锁定输入见[移交候选清单](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_21414115/candidate-handoff.json)，清单 SHA-256 为 `04800ad333f5af9ddc36dc7d0252adb7d2be80d71865e4a4581f739d2c3aef1e`。

仓库登记的原始 A～C `tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_ae14e91c-release-e8ef297/summary.json` 在本次查验中缺件。前序 QA 工作台归档与会话保留文字交接和核对输出。原始 summary SHA-256 `6ac8da19b07c6c212e53beb67960d600951c0f37b01faa6b5129fe857c701317` 来自前序实算，本次未能复算原件。接单方可用 [前序 QA 复核日志摘录](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_21414115/historical-audit-excerpt.json)，摘录 SHA-256 为 `54b78f588a1246f44b6ebf697c01695403b92ab989d5dab1b68a95f75d9d0d8a`。摘录与 `d1f2c9c` 对照 [制作规格 §5.1～5.2](designs/particles-2d-flipbook-ue.md#5-映射夹具-ac-双端帧号与像素真值的可复现走查清单) 确认 A～C 98 项通过、0 失败、0 未执行，74 项图像对照零差异，Editor 14 项通过并含 UE-PF-01～06。71 个子进程中 70 个退出 `0`，C2 `MissingSlice_Emitter` 的 `frames[1]` 在 Player F0 前按预期阻断，退出 `1` 且无 PNG。本次复用这些结果、154 项跨包及 4 项固定 CLI 载荷结果。

下列各平台批次使用 `e8ef297` 的场景与冻结 CLI。平台运行入口以同一源码和产物指纹为准，运行场景位于 `assets/particles-2d-flipbook/scenes/`。

| 平台批次 | 场景、执行条件与运行判据 | Cook／载荷实测 | 原生运行实测 |
| --- | --- | --- | --- |
| Windows 桌面 | 交互式 Windows 桌面复用冻结 Editor／Player，用 `LifetimeLoop`、`CapacityPhase`、`NarrowPages` 按 §5.1～5.2 核对顺序、画面、拖放、滑轨、跨窗失焦与 200 px Inspector。作者操作接续 `task_1d8f56d7`。导出包运行用相同夹具核对首帧和固定步。 | `d1f2c9c` 已通过，含冻结 Player 暂存及坏槽预期阻断。 | 历史 Windows Vulkan 离屏 A～C 已通过。本单实际执行三程序 `--engine-info`，原生作者交互与导出包窗口运行待批次。 |
| Web 浏览器 | 同候选需具备可运行场景的 Web 宿主，在 HTTP(S) 源通过目标浏览器启动 `LifetimeLoop`、`CapacityPhase`，记录浏览器版本、实际图形后端、固定步和画面探针。 | `d1f2c9c` 已通过 `web-wasm` Cook、静态载荷与清单 BLAKE3 对账，含坏槽预期阻断。 | 未执行，待同候选可运行场景的 Web 宿主及浏览器批次。 |
| Android 真机 | 同候选经 Android SDK／NDK 与 Gradle 打成包含运行库的 APK，安装至目标设备后运行 `LifetimeLoop`、`CapacityPhase`，记录 APK 指纹、设备、ABI、图形后端及固定步与画面探针。 | `d1f2c9c` 已通过 Android Cook 与 `app/src/main/assets/` 载荷闭包，含坏槽预期阻断。 | 未执行，待同候选可安装 APK 及真机批次。 |

## v2 批次 14 · 蒙皮、Canvas 填充与粒子序列帧合并验证（`task_3a8f7d39`，接续 `task_722e1166`）

批次范围 **3/3**，首轮 Canvas CIFU-01 门禁失败，返工定向复测已通过。从 `e8ef2979a5e261fa020bb01d6be367ce7f215c44` 的隔离源码补测，冻结 Release 程序沿用 `task_ae14e91c`。以下三个集成锚点均已核实为候选祖先。分项提交及其与候选的关系见[范围与前置核对](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/provenance/summary.md)。

| 功能 | 锁定的实现与集成范围 |
| --- | --- |
| 蒙皮 `task_156a2747` | Rig `675d836`、场景 `b4a2e0a`、姿态 `85dc0d2`、渲染 `300ae0d`、Editor `24d7679`、夹具 `6b301e3` 经 `d5bdb31` 集成，台账 `f87a0d0`。 |
| Canvas `task_ddadaec2` | `57bf342 → e3c73ac → 8fe2731 → e77d2c7 → a2203ae → 796dc5a`，功能候选 `76af5b2`，台账 `e18e325`。 |
| 粒子 `task_d4443f11` | `b4e782b → 99a7df3 → 299e83e → 0fc8114 → bc70fe0 → 794ac9a`，集成台账 `6d2e12f`。 |

候选 Git 树 `87b0a613a4132dc388ba1aa5d60f63b381425672`，`Cargo.lock` blob `664f09a4e1123eb648f99bf84cedaee68612d30f`。复核 Rust/Cargo 1.100.1、`x86_64-pc-windows-msvc`、锁定依赖、Release ThinLTO 和 16 个 codegen units。历史构建未提交输入含台账与 Markdown 规格，构建后相机草案有变化，具体字节与外部配置沿用 `d1f2c9c` 记录，原 `source-inputs.json` 缺件。`e4b4ada` 仅改测试接线以绑定冻结 CLI。固定程序目录为 `target/particle-flipbook-release-e8ef297/bin/`，三份 SHA-256 本次复算均匹配：

| 程序 | SHA-256 |
| --- | --- |
| `me-editor.exe` | `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb` |
| `me-player.exe` | `e6486dd5f5e0f9814af654b084e18f715c9c4212f5557951e6ae112602f25a47` |
| `me-cli.exe` | `c8cecda46ea407ed2b86116eab74c0cc1e68402c03e27ce2e319cdce743ad1c8` |

复用 `d1f2c9c` 和 `task_21414115` 前序日志记录的粒子 A～C **98 通过、74 项图像零差异、Editor 14 项通过**，以及跨包 **154 通过**、冻结 CLI 三端载荷 **4 通过**。C2 缺槽在 F0 前预期退出 `1` 且无 PNG。A～C 原始 `summary.json`、跨包与载荷逐项 JSON 缺件，历史 summary SHA-256 `6ac8da19b07c6c212e53beb67960d600951c0f37b01faa6b5129fe857c701317` 沿用前序实算。本批未重复构建、粒子验收、跨包或 CLI 载荷。[候选移交清单](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_21414115/candidate-handoff.json) · [前序日志摘录](../tmp/docs-artifacts/testing-batches/particles-2d-flipbook/task_21414115/historical-audit-excerpt.json)

| 补测命令（隔离树 cwd） | 退出码 | 结果与证据 |
| --- | --- | --- |
| `crew-build -- python -B scripts/verify-sprite-skinning-2d.py --binary-dir G:/work/github/MEgine/target/particle-flipbook-release-e8ef297/bin` | `0` | 31 通过、0 失败。TwoJointArm F0／F15／F30 两端像素一致，六顶点对真值最大分量误差分别为 `0`／`4.67049e-5`／`1.78814e-7`。Editor 无效权重静态回退等于 F0，Player 按预期退出 `1` 且无 PNG，其余 16 个子进程退出 `0`。另有 `me-anim` 24 通过、0 失败。[逐项摘要](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/skinning/summary.md) · [逐命令报告](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/skinning/report.json) SHA-256 `ec0a3ce7a1a99b84ddefa468fa5e63a9638220cbc9d5a349e1e77f85749dc006` |
| `crew-build -- python -B scripts/verify-canvas-image-fill.py --binary-dir G:/work/github/MEgine/target/particle-flipbook-release-e8ef297/bin --report tmp/docs-artifacts/canvas-report.json` | `1` | 19 个子命令均退出 `0`。CIFU-02、03、05～10 通过，CIFU-12 离屏通过，CIFU-04、11 部分通过。填充矩阵、遮罩、输入回放、缺图恢复、脚本与动画及 Scene／Game 隔离均通过已执行探针，S0～S3 两端全屏最大通道差为 `0`。CIFU-01 原始基线五文件零净增断言失败。[逐项摘要](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/canvas/summary.md) · [逐命令报告](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/canvas/report.json) SHA-256 `e86baaf426d13a4c97824cc4c35695aa2dcc4dd80bd5d1f8a719f6c68573b39e` |
| `cargo test --locked -q -p me-base sprite_geometry`（共享主仓 `target/`） | `0` | 3 通过、0 失败，覆盖切片平铺镜像、压缩边框、空区域及非法边框回退。历史归档复核候选写 `MSCENE24`、保留旧档读取，并将蒙皮 v18～20、填充 v21、粒子 v22、相机 v22／23 对应到既有 `format::` 覆盖。独立复算十个冻结归档的候选 Git blob SHA-256。[共享渲染与归档摘要](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/shared/summary.md) · [归档指纹](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/shared/fixture-sha256.txt) |

CIFU-01 首轮归因。`git diff --numstat af8b921 76af5b2 -- <五个高水位文件>` 确认原功能五文件满足增删行数相等。`76af5b2 → e8ef297` 后续 `controls.rs` 增 19／删 55、`scene_ops.rs` 增 3／删 0、`me-scene/src/transaction.rs` 增 52／删 2。首轮脚本在 `controls.rs` 的累计增 27／删 63 处停止该断言，整体退出 `1`。[首轮失败报告](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/canvas/report.json)

#### CIFU-01 返工定向复测

以 `e8ef297` 干净隔离树为候选，仅用 `36da84527c63d0f4ca47b242c149489e3f665833` 的 `scripts/verify-canvas-image-fill.py` 覆盖工作树脚本，Git 索引保持候选字节。复测以 `af8b921 → 76af5b2` 核对五文件增删行数相等，祖先检查确认该功能范围包含在 `e8ef297`。复测命令如下，整体退出 `0`，8 个子命令均退出 `0`。

```powershell
python -B scripts/verify-canvas-image-fill.py --gates-only --baseline-ref af8b921 --feature-ref 76af5b2 --report tmp/docs-artifacts/cifu01-retest.json
```

CIFU-01 四项均通过，分别为架构、已暂存资产侧车、五文件零净增和 Editor 模块行数。本轮只运行定向门禁，复用原固定候选及其它已通过回执。脚本在此模式展示的 CIFU-02～12 待测字段表示本轮未运行。CIFU-11 关联实例与原生桌面余项沿原依赖。复测报告 SHA-256 `1d20f073850d607ce805503b3b7183e5016b19ce9519f4cea8b28eb46326c1c3`。[逐项复测报告](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/cifu01-retest/gates.json) · [脚本与命令复测清单](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/cifu01-retest/retest.json) · [控制台日志](../tmp/docs-artifacts/testing-batches/task_3a8f7d39/cifu01-retest/gates.log)

未执行项继续挂原依赖。CIFU-11 关联实例四键标记、菜单还原、源传播、覆盖集事务等待 `task_d56b1fda`／`task_d791b644` 的固定集成候选，见本台账 `task_a057d7e1`。Canvas 真实 Shift、Alt+Tab 和原生窗口盒模型由 `task_2a12d1fc` 补验。蒙皮保留真实键鼠／焦点／DPI、坏 Rig 就地修复、未知轨显式重绑和完整窄栏等未覆盖项。粒子原生拖放、滑轨、失焦与窄栏留 `task_db060a10` 及接续 `task_1d8f56d7`，Windows 导出包窗口、Web 浏览器和 Android 真机运行沿 `task_21414115` 登记的批次。隔离补测树已清理，冻结程序与精简回执保留。

## Hub 工程缓存 · 隔离夹具与验收驱动（`task_6ff02475`）

新增 scripts/verify-hub-project-cache.ps1，依据[系统规格 §4.1～4.3](designs/native-hub-project-cache.md)和[制作规格 §6](designs/native-hub-project-cache-ue.md)。Windows 上由 Hub 与 CLI 生成 2D、平铺、旧 3D 和恢复工程。每次运行分配独立 state-dir，同卷硬链接四程序并记录 SHA-256。每个缓存操作都记录受保护文件、只读位、侧车 GUID、外部诱饵与 Hub 工程清单的前后对照。进程退出后清理隔离工程、链接及抓图，回执与日志留在 tmp/docs-artifacts/testing-batches/hub-project-cache/<run_id>/。

固定候选运行命令为 `crew-build -- pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir <候选目录>`。逐项登记 HC-01～08、HCU-01～10 和子命令退出码。HC-02 分别量工程根和两轮新图集页的 UTF-16 长度，并在连续重建及重启恢复后核对匹配 Ready、截图尺寸和 last_opened_at。取消使用 HCU-08 的离屏逐项回执。超时、共享锁、文件句柄占用及日志恢复由脚本直接检查。

- PowerShell AST、RON 字段读取、扩展路径显示过滤及 UI 回执解析通过。回执解析使用 10 项齐全与缺项两组输入。首轮 target/debug 的 engine add 比对到不同构建 ID，退出 4，驱动退出 1，隔离目录与硬链接已清理。[身份拒绝回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/c1967c784d734f1e8fc3c40667a3ce8b/receipt.ron)
- 用 `pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir target/debug -FixtureOnly` 运行预建程序，退出 0。Hub 建立 5 个隔离工程，真实 CLI 烘焙得到 327 UTF-16 单元的中文工程根、507 单元的最深图集页。434 单元只读文件和 Junction 的清理探针通过，外部诱饵、宿主 .mengine 与候选程序指纹一致。回执状态为 FixtureOnly，18 个 HC／HCU 用例均为 NotRun。[冒烟回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/6ca387f73300427dbbed6cbf850893f7/receipt.ron) · [操作与文件指纹](../tmp/docs-artifacts/testing-batches/hub-project-cache/6ca387f73300427dbbed6cbf850893f7/hub-cache-verify.log)
- 正式矩阵待 task_8bfe1bd6 接通缓存命令及逐项 UI 回执，再由 task_34e6c02b 使用固定四程序 Release 执行。原生桌面 HCU-DESK-01 留 task_a11ee928。夹具工作随 Hub 功能计数。

## 3D 物理核心、场景归档与 QuickJS 集成（`task_9cac5b95`）

- 以 `rewrite/v2@746624d` 的 `MSCENE24` 为基线。合入 `0a06faa` 的 3D 固定步、查询、归档与事务，以及 `625e86c` 的 QuickJS 补丁。两个子任务的 `me-physics` 前置内容相同，沿用一份 `9fb7909` 内核。`crates/me-physics/src/{world3d,components3d,events3d,queries3d}.rs` 提供 F0 注册、双向句柄、32 层过滤、去重事件和过滤查询。
- `crates/me-scene/src/format/` 冻结 v24，写 `MSCENE25`。`camera_follow_v22.bin`、`camera_follow_v23.bin` 和 `physics_3d_v24.bin` 分别锚定 Canvas 填充、粒子翻页和正交相机／跟随字段。`physics_3d_transaction.rs` 支持三轴重力、刚体、碰撞体及掩码的事务往返。合入其他已升版候选时按实际落地布局继续递增。
- `crates/me-scene/src/script_host.rs` 在 `onAwake` 前注册查询几何，按固定子步消费有序事件。`crates/me-script/physics-3d.md` 记录 `raycast3D`、读写掩码和四类回调契约。Editor Stop 通过 `scene_ops.rs` 恢复作者快照和撤销历史，`scene_physics_3d_tests.rs` 走实际 Play／Step／Stop 入口。
- 按包定向通过 35 项，失败 0 项。`me-physics` 11 项覆盖 F0、固定子步、Layer 31、热改和删除唯一退出、重分类和查询。`me-scene` 15 项覆盖归档与相机见证、事务和真实脚本宿主。`me-script` 8 项覆盖 QuickJS 查询、掩码和去重，`me-editor` 1 项经实际 Play／Step／Stop 核对作者值、事件清空及撤销／重做。Editor 类型检查和架构门禁通过，架构报告 18 项长度软警告。[命令、退出码与见证指纹](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_9cac5b95/receipt.json)，SHA-256 `1481cb0b776288e225e380e2a80756f738b4f2ab57e8a443ce6ca837eedfea40`。
- `task_7f0a1bf2` 使用 `sync_bodies_and_colliders_3d`、`PhysicsEvents3D`、`QueryFilter3D` 和 `reset_physics_3d` 完成宿主 UI 与回放。固定 Release 双端四轨及 F45 热改对账进入 `task_c63bbb57`。风险为两端固定步边界、脚本启动前注册以及回放与生产宿主的一致性。依据 [3D 物理系统规格](designs/physics-3d-events-and-layers.md)。

## 世界 Sprite Mask 保序裁剪与冻结回放（`subtask_be75a010`）

- `crates/me-render/src/{sprite_mask.rs,sprite_mask/,sprite_pass.rs,extract.rs,frame_2d.rs,tilemap/pass.rs,frame_debugger.rs,frame_debugger/ordered.rs,shaders/world_sprite_mask*.wgsl}` 提供组件、闭区间、原画家序混排、原始 Alpha 二值并集和截断事件。遮罩段把同格式的当前世界色复制到绘制暂存，使用原颜色管线，按只读 R8 覆盖挑选写回像素。Light2D 与 Canvas Stencil8 保持各自的附件生命周期。无接收者沿原路径。
- `crates/me-render/src/sprite_assets{.rs,/vfs.rs}` 复用稳定切片和上传，`SceneRenderer::bind_sprite_mask_sample` 接受 `SpriteReference` 与不可变 Alpha 样本，空样本即时撤回。在同一引用的源、图集、源回退或页代际变化时更新采样代际。Frame Debugger 记录建立附件、范围、采样和接收模式，遮罩捕获保留颜色、法线、Tilemap 与遮罩的原绑定，并允许旧页重建。
- 按 `docs/designs/sprite-mask-2d.md` §1–3、SM-01～04 与 SM-06 定向检查。复现为 `cargo test --locked --offline -q -p me-render --lib --message-format=short -- sprite_mask canvas_stencil8`。固定双档 Release Editor／Player、Cook 与归档迁移留父单和 `task_310a3af8` 汇总。父单接线需为 `me-scene` 旧版 SpriteRenderer 转换填 `mask_interaction: None`，并沿合流时实际版本保留旧 BIN 见证。
- Windows 共享缓存单包离屏复测通过 4 项、失败 0 项。覆盖闭区间和同序裁决、透明孔和 Alpha 127／128、X／Y 镜像及负缩放和旋转、父级失活、无效范围及缺片诊断去重。Lit 通过点与控制色一致，拒绝点为黑，Tilemap、粒子及 Canvas 模板混排可见。截断可检查 R8 覆盖和接收结果，采样重绑后旧捕获仍能重建，同帧常规和冻结末步全帧最大通道差为 0。回执 `tmp/docs-artifacts/sprite-mask-2d/subtask_be75a010/me-render-final.log` 的 SHA-256 为 `6831de82e7e2743d00aeafe17e627a6c3099cac3497935d2c4c1ba83caadbe35`。

## Sprite 法线与 Light2D 方向光场集成（`task_49e1fe62`）

- 基线 `f48984e`，复用 `696b9e0` 的法线配对、线性图集、散图回退和 Cook。合入 `548e686`、`1eb86d2`、`0bac623`、`a74ca1f` 与 `487effb` 的实现及用例。归档冻结 `MSCENE24`，新写 `MSCENE25`，保留 v24 相机、v23 粒子翻页及历史读档。法线强度和点光高度默认 `1.0`。v24 固定见证 SHA-256 `decf7a1bc31a6c4207092686234b584671fc446fe35dc05b12bad86a1a508ee2`。
- `crates/me-{gpu,render}/` 接入四切片方向 LightMap、独立 UV 和双页相邻合批。`World2dDraw` 保持 Sprite、瓦片及粒子的画家序，Canvas Overlay 独立合成。`crates/me-{editor,player}/` 共用绘制路径，编辑器接通侧车、图集、Scene 预览、Inspector 事务和 Frame Debugger。`assets/sprite-normal-lighting-2d/` 提供四场景和十对资产及侧车。
- 静态检查通过 `git diff --cached --check`、`npm.cmd run check:asset-meta`、`python -B scripts/check-arch.py` 和 `python -B scripts/verify-sprite-normal-2d.py --fixtures-only --staged-fixtures`。39 个闭式像素真值与规格一致，架构门禁报告 17 项既有文件长度软警告。
- 集成提交 `d9391c0` 的按包定向检查通过 53 项、失败 0 项。`me-gpu` 8 项覆盖 MRT 与双页有序流，`me-asset` 15 项覆盖法线解析与存量侧车，`me-scene` 17 项覆盖归档、相机与光照事务，`me-render` 8 项覆盖共享世界绘制、镜像／旋转／负缩放、独立 UV、硬阴影、Overlay 及冻结图，`me-editor` 4 项覆盖实际控件和编辑历史，`me-player` 1 项覆盖预检。命令、退出码和原始日志指纹见 [定向回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_49e1fe62/receipt.json)，SHA-256 `f7c1db0d56bd2bd1aa8052002159e1f29a208b49682a03ba0ee1afe55e2d6c05`。
- 固定 Release 双端像素、pad 2／8 与缺页回退、旧光照零退化及原生操作进入 `task_da4d63c0`／`task_8aa1b31f`。风险集中在双端 GPU 后端一致性、重新导入和 200 px 原生交互。候选入口见下方。依据 [系统规格](designs/sprite-normal-lighting-2d.md) 与 [编辑器规格](designs/sprite-normal-lighting-2d-ue.md)。

```powershell
crew-build -- python -B scripts/verify-sprite-normal-2d.py --candidate (git rev-parse HEAD) --binary-dir $bin --baseline-editor $baselineEditor --baseline-player $baselinePlayer
```

## 3D 物理与 Sprite 法线联合归档 v26（`task_9cac5b95` 返工）

- 联合候选以 `07c9db0` 为首父，合入 `8d68261` 的 3D 原生物理、场景事务和 QuickJS。`me-physics` 与 `me-script` 源码与 `8d68261` 一致。原有 35 项定向回执保留，SHA-256 `1481cb0b776288e225e380e2a80756f738b4f2ab57e8a443ce6ca837eedfea40`。
- `crates/me-scene/src/format/legacy/v25.rs` 冻结 `07c9db0` 的 Sprite 法线归档，保留 Normal Scale、Point Height 和相机跟随。联合写出 `MSCENE26`，迁入旧档时 3D 重力使用默认值，刚体与碰撞体保持缺省。继续读取旧 RON、无前缀 v2 和原有冻结二进制。v22 Canvas、v23 粒子翻页与 v24 相机的固定见证沿用原样。
- 固定样本 `crates/me-scene/src/format/fixtures/sprite-normal-v25.{ron,bin}` 由 `07c9db0` 的 `me_scene::save_scene_bin` 写出，原写入器读回 Normal Scale `1.75`、Height `2.5`。BIN 的 SHA-256 为 `4d662816626cde84dc8600b58f44b68a6818474df91641106b71b3a7ef52d783`。写入器日志与薄入口源文件位于 `tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_9cac5b95-v26/`。
- 联合树定向通过 123 项，失败 0 项。`me-scene` 118 项覆盖历史迁移、非默认 Normal Scale／Height、3D 缺省、v26 RON 与 BIN 保存重开及 QuickJS 宿主。`me-editor` 5 项覆盖 Sprite 法线控件与实际 Play／Step／Stop，恢复法线强度、点光高度、3D 组件、重力和撤销历史。架构门禁通过，报告 18 项长度软警告。[定向命令、退出码和样本指纹](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_9cac5b95-v26/receipt.json)，SHA-256 `5cf666e32a3da6e5d9fc482e765bb2664a5d171245f672c21c2871b7136aaca2`。
- 后续由 `task_7f0a1bf2` 将该联合归档候选与 Editor／Player 四轨接线汇合，再交 `task_c63bbb57` 固定 Release 双端候选。主要回归点为联合档中的材质与物理字段、Stop 快照，以及两端生产宿主的固定步和回放。

## 3D 物理 Editor／Player 接线与四轨回放（`task_7f0a1bf2`）

- 以 `task_9cac5b95@8d68261` 为基线，合入 `60fc359` 的 Editor 作者态、项目设置与 Scene 3D 线框，以及 `829938a` 的四轨资产和双端入口。`crates/me-editor/src/physics_3d/` 提供三轴重力、层掩码与诊断修复。`crates/me-render/src/overlay_physics_3d.rs` 复用有效几何，在 Scene 3D 区分实心和传感器，保留拾取、Gizmo 与冻结 Pass 映射。
- `crates/me-editor/src/headless_physics_3d{.rs,/}` 与 `crates/me-player/src/physics_3d_capture.rs` 使用 `1/60 s` 固定步和同一份回放。无变更检查 F0／F30／F60。变更分支在 F45 末清零 `Gate_Platform` 的掩码并销毁 `Blocker_Wall`。F46／F90 各自输出位姿、累计有序事件、射线和句柄计数。F0 的断言为 9／11，删除后为 8／10。Editor 无窗口入口另执行真实 Inspector、项目设置、Layer 31 和 200 px 布局探针。
- 首轮 Editor 实跑发现，3D 物理实体没有继承场景 `HierarchyOrder`，同子步退出顺序和碰撞端点会随 ECS 句柄变化。在 `crates/me-scene/src/hierarchy.rs` 接入实际 3D 刚体和碰撞体层级排序，保留原事件及接触数据断言。复跑 Editor 无窗口验收 8 项通过、0 项失败。F0／F30／F60 为 9 刚体和 11 碰撞体，F46／F90 为 8／10。F46 按顺序各发一次平台 `CollisionExit` 和墙体 `TriggerExit`，射线命中 `Back_Target`、TOI `6.60`，F90 累计 8 条有序事件。
- 定向单测 12 项通过、0 项失败，含 Editor 7 项、渲染 3 项、场景层级 2 项。Player 类型检查、对账器错例、资产侧车与架构门禁通过，架构报告 18 项文件长度软警告。[回执、退出码与帧报告指纹](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_7f0a1bf2/receipt.json)，SHA-256 `3e1b9922077523f3fc71947b1295027dc68b907b5f9e16e0950fb592497ec867`。
- 固定 Release 双端位姿、事件及图像对账和旧 PBR 场景进入 `task_c63bbb57`，原生走查交 `task_31bc1357`。双端事件顺序须相同，位姿误差上限为 `1e-5`。风险集中于不同宿主的固定步边界与图形后端。依据 [系统规格](designs/physics-3d-events-and-layers.md) 和 [编辑器 UE](designs/physics-3d-events-and-layers-ue.md)。

```powershell
crew-build -- python -B assets/physics-3d-events-layers/verify.py --editor <候选Editor> --player <候选Player> --capture
```

## 3D 物理 MSCENE26 与四轨接线汇合（task_a005105b）

- 以 `a580d1a` 与 `60edd82` 为双亲合并。`crates/me-editor/src/main.rs` 同时保留 Sprite 法线和 3D 物理模块及命令分发。`docs/testing-batches.md` 保留两侧历史记录。已核对 `8d68261` 原核心、`a580d1a` 联合归档与 `60edd82` 宿主接线的三份回执 SHA-256。
- `crates/me-scene/src/format.rs` 与 `format/` 中的归档源码及固定样本与 `a580d1a` 一致。31 项归档和组件测试通过，覆盖 MSCENE22 Canvas、MSCENE23 粒子、MSCENE24 相机和 MSCENE25 法线及点光高度。Editor 实际保存二进制文件头为 MSCENE26，RON／BIN 重开通过。
- Editor Debug 构建与 Player 类型检查均退出 `0`。同一 Editor 的 `--verify-physics-3d` 通过 8 项并写出 F0／F30／F60／F46／F90，`--verify-sprite-normal-2d` 的 `scatter` 验证通过 4 项。两入口均退出 `0`。对账器自测和架构门禁通过，架构检查报告 18 条文件尺寸软告警。
- 回执位于 `tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_a005105b/`，汇合回执 SHA-256 为 `9961efb4f3d618b73d1f99fafa3963247c2624ff4efb641802ed3b616bab0208`。固定 Release Editor／Player 双端事件、位姿及帧对账交 `task_c63bbb57`。入口 `assets/physics-3d-events-layers/verify.py --editor <候选Editor> --player <候选Player> --capture`。

```powershell
cargo build --locked -q -p me-editor --bin me-editor --message-format=short
cargo check --locked -q -p me-player --message-format=short
cargo test --locked -q -p me-scene --lib --message-format=short -- format::camera_follow_tests format::particle_2d_tests format::lighting_2d_tests format::physics_3d_tests
python -B assets/physics-3d-events-layers/verify.py --self-test
python -B scripts/check-arch.py
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-physics-3d tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_a005105b-repro
$sprite = 'tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_a005105b-repro'
$assets = New-Item -ItemType Directory -Force (Join-Path $sprite 'scatter/project/assets')
Copy-Item -LiteralPath 'assets/sprite-normal-lighting-2d' -Destination $assets.FullName -Recurse
& $editor --nographics --verify-sprite-normal-2d $sprite --sprite-normal-2d-probe scatter
```

## 3D 关节固定步、归档与 Editor 接线（task_909ec6eb）

- 候选分支 `codex/task-909ec6eb-physics3d-joints` 基于 `88c35fd`，包含求解器 `e96807b`、归档与 QuickJS `28c6c29`、四工位夹具 `425e17c`。`crates/me-physics/src/{joints3d,joints3d_sync,joints3d_math}.rs` 提供 F0 注册、工具与求解共用的带符号锚点、马达、限位及同子步清理。`crates/me-scene/src/{format,joint_3d_transaction.rs}` 写 MSCENE27，并用原布局读取 MSCENE26。v26 固定 BIN SHA-256 为 `5e68c94a48e14be917eae95ec6ce5a1e0d0e594e5d0618fdbb20fac53b0d20d4`。QuickJS 通过 `crates/me-script/src/joints_3d_host.rs` 读写关节，沿用现有固定步宿主。
- `crates/me-editor/src/{inspector_joints_3d,inspector_joints_3d_popup,gizmo_joints_3d}.rs` 接通组件挂载、按名称／稳定 ID 搜索、Hierarchy 绑定、锚点与角限编辑。Scene 3D 绘制使用共享有效帧。摆锤预设同笔创建支点及摆臂，重做时同步恢复已归档的目标 ID。`controls.rs` 净行数变化为 0。`assets/physics-3d-joints/` 收录 Main、BrokenRef、成对侧车及复现矩阵。
- Debug Editor 构建和 Player 类型检查均退出 0。定向单测共 24 项通过，包含求解综合用例 1 项、场景事务和 2D／3D 归档 21 项、QuickJS 2 项。规范门禁、资产侧车、夹具静态检查及 11 条离屏命令计划通过。架构门禁报告 18 条既有长度软告警。
- Editor 无抓帧验证退出 0，8 组通过。覆盖组件挂载、锚点拖拽取消与单步撤销重做、目标删除后重连、200 px 拾取中心命中及取消返焦、RON／BIN 往返、`collide_connected` 同步发一次 Exit、主线与 BrokenRef、动态失效和 Stop。F31 句柄由 5 降至 3，两箱体同拍唤醒，竖直速度均为 `-0.16350 m/s`。F51 各进入传感器一次，F90 均为 `0.39993 m`。工位 B 稳态约 `179.98°/s`，工位 C 下限 `-30°`、上限 `+45°`。Stop 恢复作者快照、选择、脏标和事务历史。同一 Debug Editor 的旧 `--verify-physics-3d` 通过 8 项，退出 0。[定向回执](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb/editor-nocapture-final/editor-receipt.json)
- 双分辨率抓帧产生 10 张完整 Game RGBA PNG，J3D-08 有 52/138 条色度探针失败，整体退出 1，其余 8 组通过。48 条目标色探针命中为 0，另有 4 条背景探针命中。例：F0 的红箱中心为 RGBA `(212,145,146,255)`，规格要求 G/B 均 ≤95。静态复算亦记录 A 工位 8 个背景条件与理想网格覆盖相交，以及 D 工位箱体在落稳后与传感器仍重叠 `0.10 m`。素材与阈值沿用原规格。[离屏回执](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb/editor-20261202-020535/editor-receipt.json) · [逐点证据](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb/editor-20261202-020535/editor-pixel-probes.json)
- 固定 Release 双端位姿、色度和原生走查仍待候选批次。抓帧脚本在 Editor 已产出回执时继续采集 Player 证据，最后保留 Editor 门禁失败。原生重点包括轴向及角限拖柄、各窗口尺寸的键盘环、视口隔离和旧 PBR 场景。正式候选需先解决 J3D-08 的色度与背景条件。候选只在 `88c35fd` 的后继历史中占用 MSCENE27，后续如与独立升版布局汇合，按实际合入顺序冻结对应的历史布局。

```powershell
cargo build --locked --offline -q -p me-editor --message-format=short
cargo check --locked --offline -q -p me-player --message-format=short
cargo test --locked --offline -q -p me-physics --lib joints3d --message-format=short
cargo test --locked --offline -q -p me-scene --lib --message-format=short -- joints_3d joints_2d physics_3d
cargo test --locked --offline -q -p me-script --lib joints_3d --message-format=short
python -B scripts/check-arch.py
npm.cmd run check:asset-meta
python -B assets/physics-3d-joints/verify_static.py
pwsh -NoProfile -File assets/physics-3d-joints/capture.ps1 -Plan
$editor = '<共享 target>/debug/me-editor.exe'
$proof = 'tmp/docs-artifacts/testing-batches/physics-3d-joints'
& $editor --nographics --verify-physics-3d-joints "$proof/joints-repro"
& $editor --nographics --verify-physics-3d-joints "$proof/joints-pixels-repro" --physics-3d-joints-capture
& $editor --nographics --verify-physics-3d tmp/docs-artifacts/testing-batches/physics-3d-events-layers/joints-regression-repro
crew-build -- pwsh -NoProfile -File assets/physics-3d-joints/capture.ps1 -Editor <候选Editor> -Player <候选Player>

## Prefab 源链接、事务与 Editor 还原集成（task_57dd82a9）

- 集成基线为 Sprite 法线与 3D 物理联合候选 `a580d1a`。保留 `cc52826` 的源链接、拓扑和事务移植，以及 Editor 候选 `7dfee0c` 和事件接线。夹具来自 `5830f9f`，T0～T9 无窗口驱动来自 `8862fc8`。主入口为 `crates/me-editor/src/main.rs` 的 `--nographics --verify-prefab-overrides <空输出目录>`。
- `crates/me-scene/src/{prefab_instance*,prefab_diff*,prefab_transaction*,transaction/dry_run.rs}` 实现实例隔离、源恢复与撤销重做，`crates/me-editor/src/{inspector_prefab*,prefab_ops.rs,headless_prefab_overrides*}` 提供还原及验收入口。Canvas 四键采用同一覆盖集和还原事务。Project 拖入 Scene 后按单笔事务创建可撤销的关联实例。源失效日志在 Console 按源和状态去重。
- `crates/me-scene/src/format/legacy/v26.rs` 读取原 MSCENE26。新存档写 MSCENE27 并同时保存链接、覆盖集和物化值。历史 RON、无前缀 v2 与 v22～v25 读取见证同批验证。由 `a580d1a` 的写入器生成 `crates/me-scene/src/format/fixtures/prefab-legacy-v26.bin`，SHA-256 为 `5e68c94a48e14be917eae95ec6ce5a1e0d0e594e5d0618fdbb20fac53b0d20d4`。样本保留 Layer 31 掩码、3D 重力和碰撞体、Sprite Normal Scale 1.75、点光 Height 2.5 及正交相机跟随。
- 定向场景回归 `cargo test --locked -q -p me-scene --lib --message-format=short -- --test-threads=1 format:: prefab_diff:: prefab_transaction_tests`，124 项通过，退出 `0`。四组资产、侧车、引用、旧版及双档探针通过 `cargo test --locked -q -p me-scene --test prefab_override_fixtures --message-format=short`，4 项通过，退出 `0`。`npm.cmd run check:asset-meta` 和 `python -B scripts/check-arch.py` 均退出 `0`，架构门禁有 19 条文件软上限告警。
- Editor 定向无窗口命令 `cargo run --locked -q -p me-editor --message-format=short -- --nographics --verify-prefab-overrides tmp/docs-artifacts/task_57dd82a9/r2`，50 项通过，0 失败及跳过，退出 `0`。覆盖 T0～T9、PF-00～PF-10、CIFU-11。T7 重开为 0 撤销、0 重做、未置脏，导出含两个实例的 `summary.json`、物化 BIN 及 1280×720、1024×768 两档 Editor RGBA8，各档通过 10 个像素探针。回执位于 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_57dd82a9/t7-editor/`，`summary.json` 的 SHA-256 为 `466fda5fe7b6f8989cdef9e66142f3d6f511d37cc9955c17b175fdb68a025d93`，BIN 的 SHA-256 为 `5cbabb9d4dbb172ee2816f983df95bb58c7935d4fd07bc3b3d0dbc0c996dc3e3`。
- 风险集中在多种历史归档、共享输入路由和打包后的物化数据。固定 Release、无源独立 Player 的双档全帧核对由 `task_78bfcbd2` 执行。原生窗口 `PF-DESK-01` 由 `task_409695d1` 复核。源资产 Apply 写回入口待单独交付。

## Prefab Apply 源写回与实例同步（task_4c513352）

- 基于 `f41de27` 和 `prefab-instance-overrides-ue.md` §4。`crates/me-scene/src/prefab_transaction/apply.rs` 提供 `preview_prefab_apply`、`commit_prefab_apply`，覆盖字段、组件与整实例。按源 GUID 和稳定成员 ID 定位。整实例保留根名、根放置与场景附加对象。内部引用按源 ID 写回，再映射到各实例自身；外部引用在预检中按键报错。
- `crates/me-asset/src/{prefab_index,file,meta}.rs` 用同目录临时文件发布现有 `.prefab.ron`，发布前核对确认时的源与侧车字节。先在内存验证源和同场实例的补丁，再写当前 schema 并同步现有实体句柄。侧车字节及 GUID 保真，场景文件仍由显式保存写入。源版本或选区变化需重新审阅，跨文件历史保持原栈。
- `crates/me-scene/tests/prefab_apply.rs` 以隔离 BannerUnit 双实例实测字段与组件按键传播、组件新增和移除、整实例与内部引用、外部改写和异实例引用、Windows 文件占用及重试、同 GUID 移动并重新确认。源 schema 从 17 写到 27。六项通过，退出 `0`。原始回执位于 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_4c513352/`。
- 现有 `me-scene` Prefab 对账和事务 33 项、`me-asset` Prefab 索引 1 项通过，均退出 `0`。架构门禁退出 `0`，有 19 条文件长度软告警。`prefab-apply.log` SHA-256 为 `c3c01818b2eaec7617dfa49290bdcdf770950008bf376c57f321f0e779a4acce`。
- Editor 接线按 `task_f27e287d` 的 `docs/designs/prefab-apply-ue.md` 执行。属性、组件和 `Apply All…` 复用确认区，调用预检显示范围和兄弟实例影响。确认成功后由 Editor 置脏并同步视图，冲突和文件错误交由确认区审阅或重试。待界面批次验证 `PF-AP-01～06` 的实际控件、Play 门控、确认键盘、返焦和 200 px 命中。

```powershell
cargo test --locked -p me-scene --test prefab_apply --message-format=short
cargo test --locked -q -p me-scene --lib prefab --message-format=short
cargo test --locked -q -p me-asset --lib prefab_index --message-format=short
python -B scripts/check-arch.py
```

## Prefab Apply 三入口共用确认区（subtask_53a97af1）

- 以 `9c7e97a` 为基础，按 `docs/designs/prefab-apply-ue.md` §1～4 串接字段菜单、组件菜单和幽灵行、Apply All。Editor 在 `crates/me-editor/src/{prefab_apply.rs,prefab_ops.rs,inspector_prefab.rs,inspector_prefab_confirm.rs,inspector_prefab_popup.rs,inspector_prefab_fields.rs,scene_document.rs}` 组织确认、写回及返焦。确认快照由共享预检建立，源发生变化时先显示当前明细和影响，再等待用户重新审阅。
- `crates/me-scene/src/prefab_transaction/apply.rs` 提供原子替换后、发布场景补丁前的刷新故障注入。离屏驱动调用 `prefab::apply::fail_next_refresh_after_write` 后走正常确认，再用 `prefab::apply::finish_write` 推进一帧。已写入状态按源 GUID 冻结 Apply。Re-scan 只重读源与对账，只有刷新完成才发布成功反馈。
- 后台定向 `cargo test --locked --offline -q -p me-editor --message-format=short prefab_apply` 退出 0，5 通过、0 失败。验证三入口、192 px 浮层／180 px 内容、长路径与按钮命中、默认 Cancel、Play 门控、冲突重审和写盘重试。注入刷新故障后验证兄弟实例维持旧值、同源 Apply 禁用、损坏源重扫保留待刷新状态、重扫成功时源字节／修改时间及 sidecar 保持一致。
- `cargo check --locked --offline -p me-editor --message-format=short` 退出 0。架构检查覆盖 23 个 crate，提交钩子的资产配对检查为 0 错误。
- 后续按 PF-AP-01～06 汇总原生视觉与长路径、高 DPI、各类源故障的集成验证。风险集中在操作期间源再次变动及刷新错误后的同源状态。验证产物使用 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/`。

## Prefab Apply 确认与恢复集成（task_4c513352 返工）

- 本节所在候选在 `9c7e97a` 上合入确认区 `94b0b50` 和离屏驱动 `e21cea0`。确认区代码与驱动原联跑使用的 `5096621` 一致。保留 `9c7e97a` 的 40 项回执与 SHA-256。
- `crates/me-editor/src/{prefab_apply.rs,inspector_prefab_confirm.rs,prefab_ops.rs,scene_document.rs}` 接通字段、组件／幽灵行、整实例三入口。按 GUID 冻结待刷新的源，Re-scan 只重读并对账。`crates/me-scene/src/prefab_transaction/apply.rs` 恢复时只消解原实例中与确认内容及重扫源一致的新增脚本槽，保留兄弟实例的独立槽。回归位于 `crates/me-scene/tests/prefab_apply.rs`。
- 场景 Apply 测试 7 项通过。Editor Prefab 定向测试 7 项通过，4 项沿用已有忽略标记，两组退出码均为 `0`。`crates/me-editor/src/prefab_input/tests.rs` 以两次可撤销的实例创建为历史起点，校验同值零增量、离线覆盖与 Stop 恢复。架构检查退出 `0`，有 19 条既有文件长度软告警。共享缓存首次联编出现跨树导出不匹配，受管队列中刷新本候选编译输入时间戳后复跑通过。
- AMD Radeon RX 6800 XT／Vulkan 上，PF-AP-01～06 与 24 个子项全部通过，退出 `0`。覆盖三类写回、取消返焦、Play 门控、冲突重审、写盘失败重试及写后刷新失败。两次重扫前后源文件、侧车 SHA-256 和源修改时间一致。880×640 下 8 组几何采样验证 200 px Inspector、192 px 浮层、180 px 净宽、最小热区高度 24 px、横溢出 0 px、中心误命中 0。`summary.json` SHA-256 为 `7782c3586a7a1b6c9e7b5fd638ecbbe30ecc0f5f81410417aa90848186fb024e`。
- 离屏证据位于 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_4c513352/ue-integration/`。待原生批次复核真实窗口 DPI、Inspector 停靠与长路径可读性、键盘焦点环和操作期间失焦。使用同一固定候选复核，并记录实际逻辑尺寸和命中。

```powershell
cargo test --locked --offline -q -p me-scene --test prefab_apply --message-format=short
cargo test --locked --offline -q -p me-editor --message-format=short prefab
cargo run --locked --offline -p me-editor --bin me-editor --message-format=short -- --nographics --verify-prefab-overrides tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_4c513352-repro --prefab-apply-only
python -B scripts/check-arch.py
```

## 3D 关节 J3D-08 与 Prefab 联合归档返工（task_909ec6eb）

- 候选以 `f11af8c` 与 `4eff489` 汇合，保留原定向通过回执。原无抓帧与抓帧回执 SHA-256 分别为 `51033beacf83c7c0f8dbeb6da6b8658756dcfecfd58c32b0eafd80853fdd77a9` 与 `59873722f003138d8003c79544c2c5b3f09aa3641fad8ca5dc99c96deee39059`。
- `assets/physics-3d-joints/scenes/` 的五个目标网格改用纯色 Unlit，仍走正常 Game／Player 后处理。原 PBR 红箱中心 G/B 为 145/146，超出 IsRed 的 95 上限。`replay.json` 与系统规格表 4-2 同步工位 A 的实占投影。F0 和 F120 各采外缘，F30 与 F60 中段投影重叠，改按实占命中。工位 B 前向点沿 X 左移 0.06 m，前一尝试在 F60 和 BrokenRef F60 的两个邻域各擦到转子 10 像素。静态射线复算 A 和 B 在两档的命中与空置，保持 5×5 邻域、原五类色度谓词、正点至少 15、背景 0。
- Editor 实际抓帧退出 0，J3D 验证 9 组通过。1280×720 和 1024×768 各 69 点通过，每档 27 个正点均为 25/25，42 个背景点均为 0/25。共生成 10 张完整 Game RGBA PNG。每个点记录帧号、坐标、中心 RGBA、命中数和判定。[逐点回执](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb-v28/final/editor-pixel-probes.json)
- `crates/me-scene/src/format/{binary.rs,legacy/v27.rs}` 写 MSCENE28，保留 MSCENE26 及 Prefab／关节两种 MSCENE27 读档。MSCENE27 做结构校验，两个布局均能解释时用写入布局回编码消歧。合并后的事务重绑同时保留关节稳定 ID 和 Prefab 来源。
- 固定见证包含 `joints_3d_v26.bin`（原写入器 `a580d1a`，SHA-256 `5e68c94a48e14be917eae95ec6ce5a1e0d0e594e5d0618fdbb20fac53b0d20d4`）、`prefab_apply_v27.bin`（`4eff489` 原写入器写出的双实例干净场景，10 条链接，SHA-256 `f0628cab722e5889439c45b1979601ece03d250b5ffb40cb00d8b43cee26d574`）和 `joints_3d_v27.bin`（`f11af8c` 的 BrokenRef 往返，SHA-256 `d1793db84bd622034c7d44fc6f0f74d2eb1bd8415a45b9fd345c50dbae786533`）。联合样本在同一实体保存 Prefab 链接与铰链，BIN／RON 重开与作者数据全等。联合 BIN SHA-256 为 `a61f3fc4558f725106baaf464d629588fd9e3530e28637d678c2a7a35f9e54e9`。[联合样本](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb-v28/combined_v28.mscene.bin)
- 归档定向 12 项通过。Editor Debug 构建、Player 检查、原写入器和联合写入器、夹具静态校验及架构检查均退出 0。Prefab Apply 离屏回归 24 子项通过，旧 3D 物理离屏回归 8 项通过，两项均退出 0。完整命令日志、退出码、原始回执指纹和新旧样本见 [返工回执](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_909ec6eb-v28/receipt.json)。固定 Release 双端逐像素及原生走查进入下游批次。

```powershell
cargo test --locked --offline -q -p me-scene --lib --message-format=short -- joints_3d prefab_instance_tests
cargo build --locked --offline -q -p me-editor --message-format=short
cargo check --locked --offline -q -p me-player --message-format=short
python -B assets/physics-3d-joints/verify_static.py
python -B scripts/check-arch.py
$editor = '<共享 target>/debug/me-editor.exe'
$proof = 'tmp/docs-artifacts/testing-batches/physics-3d-joints/joints-v28-repro'
& $editor --nographics --verify-physics-3d-joints $proof --physics-3d-joints-capture
& $editor --nographics --verify-prefab-overrides "$proof/prefab-apply" --prefab-apply-only
& $editor --nographics --verify-physics-3d tmp/docs-artifacts/testing-batches/physics-3d-events-layers/joints-v28-regression
```

## 3D 关节双档离屏抓帧色差校准（`subtask_ea8df009`）

- 基线为 `9f01a7b`。Editor 工具初始化与后处理重置从共享 `SceneEnvironment` 取默认值。Game 离屏抓帧沿用生产视图准备和原接口，接入 Player 使用的共享颜色、深度和读回路径。
- `cargo test --locked -q -p me-editor --bin me-editor physics_3d_capture_color_receipt -- --ignored --exact --nocapture` 通过验证补丁调用原有无头探针，退出 `0`。1280×720、1024×768 各五组与冻结 Player 原图的全帧 RGBA 最大通道差均为 `0` LSB，原 `≤2` 门槛及 138 个色度探针全部通过。相同共享路径只把 IBL 从 `0.45` 恢复到 `1.0`，十帧均逐字节复现冻结 Editor 的 RGBA。
- 原图与配置取自 `task_38dad766`。本次只补抓 Editor；固定 Release 双端回归保留在 QA 批次。[命令、抓帧配置和逐帧指纹](../tmp/docs-artifacts/testing-batches/physics-3d-capture-parity/subtask_ea8df009/commands.json)

## Physics 2D 窄栏键盘焦点门禁（`task_429800da`）

- 在冻结 `9f01a7b` Release Editor 复现 1024×720 的旧 `--verify-physics-2d` 门禁，退出 101。Gravity Y 后的 Tab 由共用 Physics 设置导航处理，旧断言查看了 2D Inspector 的焦点槽。
- `crates/me-editor/src/headless_canvas/physics/author.rs` 验证共用设置焦点、可见粉色描边和按钮中心命中。按 Shift+Tab 回到 Gravity Y，再按 Tab 回到 Reset Earth。用 1024×720 的 Enter、880×640 的 Space 从零重力恢复默认重力，各提交一笔场景事务。
- 共享 Debug 构建在受管队列内刷新本工作树的资产、物理、场景和渲染源码时间戳，并用 `cargo rustc --locked --offline -p me-editor --bin me-editor -- -C link-arg=/STACK:8388608` 为验证程序预留 8 MiB Windows 主栈。随后同一二进制运行 `--nographics --verify-physics-2d <out>` 与 `--nographics --verify-physics-3d <out>`，均退出 0。2D 两档焦点和键盘激活通过，3D 8 项全过，含 200 px 设置页与正反向 Tab。架构和差异检查通过。[命令、退出码及指纹](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_429800da/receipt.json)

## 3D 关节与四轨抓帧、固定步取证交接（`task_37ca2b76`）

- 关节基线 `9f01a7b` 合入 `3fd00c6` 的抓帧校准、`92720ec` 的 Player 固定步回放和 `4c8fd27` 的旧 2D 窄栏探针修正。四轨从 `03a1698` 使用 `origin/codex/subtask-ea8df009-tracks` 的 `f3be914`。两线的 `crates/me-editor/src/{compositor,tool_state,tool_actions}.rs` 将 Game 离屏抓帧接到共享渲染器，并从 `SceneEnvironment::default()` 读取效果默认值。Editor IBL 从 1.0 对齐为 0.45。共享抓帧上的 IBL 1.0 对照逐帧重现旧 Editor 像素。
- `python -B <回执目录>/verify-evidence.py` 退出 0。修正后的 Debug Editor 对留存 Release Player，关节 1280×720／1024×768 共 10 组和四轨 F0／F30／F60／F46／F90 共 5 组的全帧 RGBA 最大通道差均为 0 LSB。J3D-08 在 Editor 与 Player 各通过 138 个原色度探针。保留 `retest-03a1698` 五组原始帧的独立哈希、原失败退出码和实测配置。
- `crates/me-player/src/{args,main,physics_3d_joints_replay}.rs` 提供 `--physics-3d-joints-replay` 与 `--physics-3d-joints-report`。复用指纹已核对的 Debug Player 在集成工作树运行生产入口，正例六次退出 0，错误步号和夹具各退出 1。与冻结 Editor 的五个定位检查点最大位置差为 0 m，F31 余 3 个关节，稳定 ID 41、43 按序进入传感器。新抓的两档 F30 也与校准 Editor 均为 0 LSB。回执保留原冻结 Release 位姿、句柄和事件证据及新的有序回放 JSON。
- `task_38dad766` 从关节候选固定同源 Release 双端，复跑 J3D-01～08、生产回放、旧 2D 两档正反向 Tab 和受影响的 3D 回归。四轨分支沿用 `assets/physics-3d-events-layers/verify.py --capture --pixel-threshold 2`。共同风险为 Editor 环境默认值和共享离屏路径对旧场景的影响。[配置、命令、退出码与指纹](../tmp/docs-artifacts/testing-batches/physics-3d-joints/task_37ca2b76/receipt.json)

## Canvas CIFU-01 批次差异范围修正（task_371f0f76）

- `scripts/verify-canvas-image-fill.py` 在指定 `--feature-ref` 时验证基线、功能提交与受验 HEAD 的祖先关系，并逐文件检查功能区间的五个高水位文件。架构、暂存资产侧车与模块行数继续检查受验工作树。省略 `--feature-ref` 时按原方式比较基线与工作树。
- 在受验候选检出目录使用新版脚本单独复验，命令无需 Editor、Player 或 CLI 二进制。

```powershell
python -B scripts/verify-canvas-image-fill.py --gates-only --baseline-ref af8b921 --feature-ref 76af5b2
```

- 在 `e8ef297` 的临时检出中，`af8b921 → 76af5b2` 的 CIFU-01 四项源码门禁全部通过，退出 `0`。以 `e8ef297` 作为功能终点时检出 `controls.rs +27/-63` 并退出 `1`。五个高水位文件的独立增删不等探针均被拒绝。无效功能引用、非祖先功能提交及逆向基线均退出 `1`。
- 临时将受验树的 Inspector 模块加至 398 行时，功能差异门禁仍通过，模块门禁退出 `1`。`76af5b2` 单功能检出省略 `--feature-ref` 通过，当前集成树的 `--self-test`、`--fixture-only` 及差异检查亦通过。
- 回执位于 `tmp/docs-artifacts/testing-batches/canvas-image-fill/task_371f0f76/`，`batch.json` 的 SHA-256 为 `1d20f073850d607ce805503b3b7183e5016b19ce9519f4cea8b28eb46326c1c3`。本次验证范围为 CIFU-01 源码门禁及脚本入口。

## Sprite 法线 Editor 验收失败修正（task_3aed457e）

- 从 `07c9db0` 隔离源码用 `task_da4d63c0` 固定 Release Editor／CLI 重放，pad2、ui 均退出 `1`，复现 NL-08、NL-01／11、NL-10 三个失败点。两份修正位于 `crates/me-editor/src/headless_sprite_normal_2d/ui.rs` 和 `ui/transactions.rs`。
- 探针通过生产 `inspect_asset` 加载已发布图集，实测 Next／Previous、sRGB／Linear 标签和线性页 `#8080FF`，命中实际 Padding 描边。导入草稿加载前准备好隔离侧车。窄栏在 1600×900、1024×720 和 880×640 验证，最后一档的 200 px Inspector 对 Importer 与 Atlas 预览各滚动 10 次后通过命中检查。
- NL-10 根据已保存的作者值选择不同的滑条终点，两个编辑各入一笔，实际 Ctrl+Z 建立 `(1, 1)`。干净和预脏场景均执行 Play／Pause／Stop，实测恢复作者快照、选择、脏标、历史及 Game RGBA。Stop 后再回放 Redo 和 Undo，验证历史内容与快照一致。
- 在无源码差异的 `07c9db0` 检出复跑 `MENGINE_QA_CLI=<原固定 Release CLI> cargo test --locked -q -p me-cli --test sprite_normal --message-format=short -- --nocapture`，2 项通过、退出 `0`。该轮未复现前次 E0425。记录了源码树、前后状态、固定 CLI 指纹，复用共享 `target/`。
- `cargo build --locked -q -p me-editor --bin me-editor --message-format=short` 构建的修正 Debug Editor 与原固定 Release Cook CLI 组合实跑，pad2 5 项通过、ui 6 项通过，两个进程均退出 `0`。夹具检查通过 10 对资产及 39 个像素点，架构门禁退出 `0`。定向范围为 Editor 探针及 Debug CLI 编译复核。
- 回执目录为 `tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_3aed457e/`。修正后 `fixed-r2.json` SHA-256 为 `1396f12d4c93556d13a62666ca43de24676921a95e111f2d6f3ed12faf269f5d`，其中含二进制、两份探针源码及逐进程命令指纹。可在候选源码根执行 `python -B <回执目录>/run-editor-probes.py <Debug Editor> <固定 Cook CLI> <新运行目录名>` 单独复验。固定 Release Editor 回归交 QA。

### Sprite 法线 Editor 返工定向复验（task_da4d63c0）

**NL-08、NL-01／11、NL-10 定向复验通过。** 从 `711f445c869a468a2eb1c777aa0850260d36dc5e` 的干净隔离树固定 Release Editor。Git 树 `d63348c9c140d43eec0a920877b293ea5c933086`，Windows x86_64 MSVC，Rust/Cargo 1.100.1，`--locked`、ThinLTO／16 codegen units，共享主仓 `target/`。`cargo build --locked --release -p me-editor --message-format=short -v` 及冻结 Editor `--engine-info` 均退出 `0`。构建前后无暂存、未暂存或未跟踪源码变化。

新 Editor 路径 `target/sprite-normal-release-711f445/bin/me-editor.exe`，SHA-256 `400ce88ef5c75114aeac325d4cf4966fe64c471f08e907ead688ca143a068b24`。Player 和 CLI 复用 `07c9db0` 冻结产物，SHA-256 分别为 `19ae961bf1c52d3eae96e0705370c52bf459d39ca885325a319c278271d6c552` 与 `771a83cae6ee5d63902d8d41c93bd879407e199c599d9d2f10608073cbfb5cc6`。[构建输入](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/source-inputs.json) · [新候选清单](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/candidate.json)

`git diff --name-only 07c9db0 711f445` 仅涉及 `headless_sprite_normal_2d/ui.rs`、`headless_sprite_normal_2d/ui/transactions.rs` 和台账。工具链、目标、Cargo 清单和锁文件、外部编译配置与原回执匹配。复算原两程序与回执指纹，复用 56 组阶段、30 组双端、15 组历史零像素差对照及 2 项固定 Release Cook 三端载荷。保留原全量及新副本复跑的两份 Editor 失败回执。[复用范围与指纹](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/reuse.json) · [首轮报告](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/full-run/receipt.json) · [首轮定向复跑](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retry/receipt.json)

在 `711f445` 隔离根运行 `crew-build -- python -B <task_3aed457e 证据目录>/run-editor-probes.py <新 Editor> <原 CLI> release-ui-711f445`。脚本复用 `task_3aed457e` 原件，SHA-256 `f2d669f24684cd35c856b3e63a5458fa64b2865a90d5b7d0a614d29253520659`。两次身份查询、pad2 烘焙、pad2 与 ui 三段实跑均退出 `0`，驱动 6 通过、0 失败、0 待执行。实测 AMD Radeon RX 6800 XT／Vulkan。[实际命令](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/probes-command.json) · [定向回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/receipt.json)

| 项目 | 返工实测 |
| --- | --- |
| NL-08 | pad2 共 5 条断言通过。图集 Inspector 显示 Published、Page 00 sRGB、Page 01 Linear 和 `#8080FF`，前后翻页可往返，Padding 轮廓保持直角。 |
| NL-01／11 | ui 共 6 条断言通过。1600×900、1024×720、880×640 三档命中通过，最窄 Inspector 200 px。窄栏两类预览均用实际滚轮路由滚动 10 步后进入视口并可命中。 |
| NL-10 | 干净和预脏两次 Play／Pause／Stop 恢复快照、选择、脏标、历史与 Game RGBA。预脏历史为 1 Undo／1 Redo，Stop 后实际重做、撤销均复现对应快照，验证四个运行期字段。 |

绑定及清除、环绕预览、Scene／Game 隔离、滑条取消与保存重开等同组回归均通过。`python -B <复验目录>/pad2-pixels.py <复验目录>/pad2-pixels.json` 退出 `0`，四场景 39 个闭式真值点最大偏差 `0 LSB`。`python -B scripts/check-arch.py` 退出 `0`，23 crate、17 项文件长度软告警。定向回执 SHA-256 `a3f3d0ced8a43d4ef1272030077003f402c87ed753b855fd4ac9e3665bb1c109`。[pad2 摘要](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/pad2-summary.json) · [ui 摘要](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/ui-summary.json) · [像素采样](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/pad2-pixels.json) · [架构日志](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/architecture.log)

`task_8aa1b31f` 使用上列新 Editor 和本轮定向回执。真实拖放和连续鼠标操作、窗口尺寸与 DPI 继续走原生批次。

## Sprite Mask｜双档图集与像素夹具（`task_6ca2c0c0`）

- `assets/sprite-mask-2d/` 提供固定 GUID 的六个纹理切片、图集、7 个场景、配对侧车和 SM-01～07 真值。用 `python -B scripts/generate-sprite-mask-2d-fixture.py check` 验证 25 个生成文件、6144 个纹素和每档 99 个取样记录，退出 0。四种隔离变异文件操作通过，作者原件指纹保持。
- 共享基线 Player 无头导入 Legacy／Mixed，320×180 与 640×360 跨档 8 个像素探针通过，Mixed 的 640×360 常规帧与 Frame Debugger 末步最大差为 0 LSB。这里只验证旧档像素及 Canvas／Tilemap／粒子混排夹具。命令、退出码和原始证据见 `tmp/docs-artifacts/sprite-mask-2d/task_6ca2c0c0/`。
- **待固定候选离屏验证。** 由 `task_310a3af8` 按集成的序列化接口接入无头回放，实测世界遮罩、光照、两档像素、Cook 实际换页、源回退与冻结回放；旧档与 Canvas 同帧检查随该批次执行。

## Sprite 法线与 Light2D 固定 Release 验收（`task_da4d63c0`）

固定候选 `07c9db03abad2e020ffa5e9358cd1e82ae16ec40`，实现 `d9391c0`，两提交仅差台账。Windows x86_64 MSVC，Rust/Cargo 1.100.1，`--locked`、默认 Release ThinLTO／16 个 codegen units。隔离源码构建前后无暂存、未暂存或未跟踪变更，Cargo 使用主仓共享 `target/`。采用 AMD Radeon RX 6800 XT／Vulkan 执行同机双端对账。实际命令、锁文件与配置指纹见[源码清单](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/source-inputs.json)和[候选清单](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/candidate.json)。

| 固定程序（`target/sprite-normal-release-07c9db0/bin/`） | SHA-256 |
| --- | --- |
| `me-editor.exe` | `c5fa558c612726ea8922f07ba8fdeb8df6765af616f72b54224eef40d6cf378a` |
| `me-player.exe` | `19ae961bf1c52d3eae96e0705370c52bf459d39ca885325a319c278271d6c552` |
| `me-cli.exe` | `771a83cae6ee5d63902d8d41c93bd879407e199c599d9d2f10608073cbfb5cc6` |

`cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short -v` 退出 `0`。三程序的 `--engine-info` 均退出 `0`，双端矩阵前后指纹一致。候选清单 SHA-256 `7dbf6944ac440d029d53ab53de07f6d2f4a620845863373d21669a767909aa3b`。

架构检查 `python -B scripts/check-arch.py`、资产检查 `npm.cmd run check:asset-meta` 及固定夹具检查 `python -B scripts/verify-sprite-normal-2d.py --fixtures-only --staged-fixtures` 均退出 `0`。架构门禁扫描 23 crate，有 17 项文件长度软告警。资产门禁检查候选索引的 25 项受支持资源，无缺件或错误。夹具检查独立验证四场景、十对资产与侧车、39 个闭式像素点。`d9391c0` 的 53 项跨包测试日志指纹均匹配前序回执，代码及锁文件在 `07c9db0` 相同，复用这些结果及 MSCENE23／24 冻结见证。[架构、资产和归档回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/gates/summary.md) · [前序跨包回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_49e1fe62/receipt.json)

基线复用功能合入前 `e8ef297` 的冻结双端，目录 `target/particle-flipbook-release-e8ef297/bin/`。Editor SHA-256 `668f6c2b0922f39ae5837aa16a51a8bace4999960ed02d98c31e3baca23102cb`，Player `e6486dd5f5e0f9814af654b084e18f715c9c4212f5557951e6ae112602f25a47`，均匹配 `d1f2c9c`。本机未找到匹配 `965faf9` 台账指纹的原程序。历史 Light2D 和旧图集夹具在 `965faf9`、`e8ef297`、`07c9db0` 内容一致。[旧双端基线核对](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/baseline/summary.md)

```powershell
$bin = 'G:/work/github/MEgine/target/sprite-normal-release-07c9db0/bin'
$old = 'G:/work/github/MEgine/target/particle-flipbook-release-e8ef297/bin'
crew-build -- python -B scripts/verify-sprite-normal-2d.py --candidate 07c9db03abad2e020ffa5e9358cd1e82ae16ec40 --binary-dir $bin --baseline-editor "$old/me-editor.exe" --baseline-player "$old/me-player.exe" --out tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/full-run
$env:MENGINE_QA_CLI = "$bin/me-cli.exe"
cargo test --locked --release -p me-cli --test sprite_normal --message-format=short -- --nocapture
```

| 验收项 | 实测判定 |
| --- | --- |
| FlipRotation 镜像与旋转、四种主图／法线驻留 | 通过。覆盖 X/Y 翻转、90°、负 X 缩放抵消与透明边。Editor 实测主图矩形与法线绑定，Player 实测主图散图／图集和两页缺失回退证据。覆盖散图／散图、图集／图集、图集／散图、散图／图集。独立纹理与 UV 的 GPU 读回复用同源码 `sprite_normal_samples_all_residency_combinations`。 |
| 四阶段像素、异常与修复 | 通过。散图、pad=2、pad=8、删线性页四阶段 48 组双端端内采样比较，另有 8 组删彩色页对照，最大通道差均为 `0 LSB`。缺失、异尺寸与 sRGB 法线均触发预期平面回退与单次诊断。GUID 改名、重导入和 Fix Now 恢复通过。 |
| MixedOrder、ScaleAndShadow、AtlasFallbackCompat | 通过。实际提交依次为 `BottomNormalGem → MidTranslucentFlat → TopNormalGem → TopUnlitBadge → HudTitleText`。四个世界图元同一 Pass，HUD 在后。硬阴影绘制与本影像素通过。开关灯与双端 Overlay 对照均为 `0 LSB`。 |
| 旧场景、旧图集与硬阴影 | 通过。两份 Editor 的旧 Light2D 自检各 16 通过，含 SelfShadowOn。11 个旧 Editor 整帧和 2 个旧 Player 整帧对 `e8ef297` 均为 `0 LSB`，另外 2 个新双端旧场景整帧为 `0 LSB`。旧 MSCENE08 及 RON 只读探针通过。 |
| 固定 Cook CLI 三端载荷 | Release 命令退出 `0`，2 通过、0 失败。验证 Windows／Web／Android 导出载荷、GUID、线性页、主资源严格失败与次资源回退。首轮 Debug 测试在 `me-render` 编译阶段报 `E0425` 缺 `me_asset` 符号，退出 `101`，未进入测试。Release 复跑继续使用同一冻结 CLI，运行前后 CLI／Player 指纹一致。[Debug 失败日志](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/fixed-cli.log) · [Release 回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/fixed-cli-release.json) |

完整矩阵退出 `1`，**232 通过、2 个探针失败、0 个脚本待测**。54 个子进程中 52 个退出 `0`，`pad2` 与 `ui` 两个 Editor 各退出 `1`。失败点如下：

- **NL-08**。图集 Inspector 缺 `Page 00 sRGB` 标签，实际双页烘焙、线性页格式与像素对照通过。
- **NL-10**。脏场景测试准备阶段未达到 Undo／Redo `(1, 1)`，本分支未进入 Play，无法判定脏态恢复。
- **NL-01／NL-11**。窄栏探针未找到 `SpriteAtlasPagePreview`，对应命中与滚动判据未通过。

从新隔离夹具仅复跑 `pad2` 和 `ui`，`crew-build -- python -B <证据目录>/retry-editor-probes.py <固定程序目录>` 退出 `1`，4 通过、2 个探针失败，三条失败点逐项一致。完整回执 SHA-256 `19c7b23da93981b95ee149db99d214e9f4d0bd27ba9fe0c5c0718d121b8b55bc`，复跑回执 SHA-256 `176189e4cf8b44aaa4d6e107baedbce68b6c2cd8a7171cd1d1e99a37b38f4e35`。精简证据保留逐进程命令、日志和 Editor 摘要。[完整回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/full-run/receipt.json) · [定向复跑](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retry/receipt.json)

**首轮验收结论：渲染、历史零退化和载荷通过，Editor 界面验收未整体通过。** `task_e3686917`／`task_8aa1b31f` 共用上述固定候选与回执。真实鼠标拖放／环绕、连续光源移动、原生窄栏及 DPI 走查（DESK-NL-01～03）待各自执行。本次实测后端为 Vulkan，DX12、WARP 和目标平台原生运行未执行。


### Sprite 法线 Editor 返工定向复验（task_da4d63c0）

**NL-08、NL-01／11、NL-10 定向复验通过。** 从 `711f445c869a468a2eb1c777aa0850260d36dc5e` 的干净隔离树固定 Release Editor。Git 树 `d63348c9c140d43eec0a920877b293ea5c933086`，Windows x86_64 MSVC，Rust/Cargo 1.100.1，`--locked`、ThinLTO／16 codegen units，共享主仓 `target/`。`cargo build --locked --release -p me-editor --message-format=short -v` 及冻结 Editor `--engine-info` 均退出 `0`。构建前后无暂存、未暂存或未跟踪源码变化。

新 Editor 路径 `target/sprite-normal-release-711f445/bin/me-editor.exe`，SHA-256 `400ce88ef5c75114aeac325d4cf4966fe64c471f08e907ead688ca143a068b24`。Player 和 CLI 复用 `07c9db0` 冻结产物，SHA-256 分别为 `19ae961bf1c52d3eae96e0705370c52bf459d39ca885325a319c278271d6c552` 与 `771a83cae6ee5d63902d8d41c93bd879407e199c599d9d2f10608073cbfb5cc6`。[构建输入](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/source-inputs.json) · [新候选清单](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/candidate.json)

`git diff --name-only 07c9db0 711f445` 仅涉及 `headless_sprite_normal_2d/ui.rs`、`headless_sprite_normal_2d/ui/transactions.rs` 和台账。工具链、目标、Cargo 清单和锁文件、外部编译配置与原回执匹配。复算原两程序与回执指纹，复用 56 组阶段、30 组双端、15 组历史零像素差对照及 2 项固定 Release Cook 三端载荷。保留原全量及新副本复跑的两份 Editor 失败回执。[复用范围与指纹](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/reuse.json) · [首轮报告](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/full-run/receipt.json) · [首轮定向复跑](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retry/receipt.json)

在 `711f445` 隔离根运行 `crew-build -- python -B <task_3aed457e 证据目录>/run-editor-probes.py <新 Editor> <原 CLI> release-ui-711f445`。脚本复用 `task_3aed457e` 原件，SHA-256 `f2d669f24684cd35c856b3e63a5458fa64b2865a90d5b7d0a614d29253520659`。两次身份查询、pad2 烘焙、pad2 与 ui 三段实跑均退出 `0`，驱动 6 通过、0 失败、0 待执行。实测 AMD Radeon RX 6800 XT／Vulkan。[实际命令](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/probes-command.json) · [定向回执](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/receipt.json)

| 项目 | 返工实测 |
| --- | --- |
| NL-08 | pad2 共 5 条断言通过。图集 Inspector 显示 Published、Page 00 sRGB、Page 01 Linear 和 `#8080FF`，前后翻页可往返，Padding 轮廓保持直角。 |
| NL-01／11 | ui 共 6 条断言通过。1600×900、1024×720、880×640 三档命中通过，最窄 Inspector 200 px。窄栏两类预览均用实际滚轮路由滚动 10 步后进入视口并可命中。 |
| NL-10 | 干净和预脏两次 Play／Pause／Stop 恢复快照、选择、脏标、历史与 Game RGBA。预脏历史为 1 Undo／1 Redo，Stop 后实际重做、撤销均复现对应快照，验证四个运行期字段。 |

绑定及清除、环绕预览、Scene／Game 隔离、滑条取消与保存重开等同组回归均通过。`python -B <复验目录>/pad2-pixels.py <复验目录>/pad2-pixels.json` 退出 `0`，四场景 39 个闭式真值点最大偏差 `0 LSB`。`python -B scripts/check-arch.py` 退出 `0`，23 crate、17 项文件长度软告警。定向回执 SHA-256 `a3f3d0ced8a43d4ef1272030077003f402c87ed753b855fd4ac9e3665bb1c109`。[pad2 摘要](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/pad2-summary.json) · [ui 摘要](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/ui-summary.json) · [像素采样](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/pad2-pixels.json) · [架构日志](../tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/task_da4d63c0/retest-711f445/architecture.log)

`task_8aa1b31f` 使用上列新 Editor 和本轮定向回执。真实拖放和连续鼠标操作、窗口尺寸与 DPI 继续走原生批次。

## 3D 物理 Editor 离屏抓帧尺寸（task_72fe6078）

- 基于 `88c35fd`。在 `crates/me-editor/src/headless_physics_3d.rs` 的共用抓帧入口设置探针 `render_scale = 1.0`。基线、F45 变更回放和旧 PBR 共用这一入口，并沿用 GameView 原尺寸与异于左上角像素数大于 100 的断言。
- Debug Editor 构建、`--physics-3d-capture` 和 PNG 独立解码均退出 0。Editor 报告 8 项通过、0 项失败。首轮命令误用含 `-and-` 的证据目录，按路径门禁退出 1，改用下面的目录后复验通过。
- 固定 Release Editor／Player 四轨事件、位姿、射线、句柄与图像对账交 `task_c63bbb57`。回归点是两端视口像素尺寸和原场景画面。候选分支为 `codex/task-72fe6078-physics3d-capture-scale`。

| PNG | 实际解码 | 异于左上角的像素数 |
| --- | --- | ---: |
| `editor-f0.png` | 1280×720 RGBA | 106158 |
| `editor-f30.png` | 1280×720 RGBA | 103363 |
| `editor-f60.png` | 1280×720 RGBA | 102838 |
| `editor-mutated-f46.png` | 1280×720 RGBA | 99360 |
| `editor-mutated-f90.png` | 1280×720 RGBA | 97653 |
| `legacy-pbr.png` | 1280×720 RGBA | 2852 |

在候选工作树根目录运行。重跑时使用新的 `$proof` 子目录，并将 `check-pngs.py` 复制到该目录。

```powershell
cargo build --locked --offline -q -p me-editor --bin me-editor --message-format=short
$proof = 'tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_72fe6078'
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-physics-3d "$proof/capture" --physics-3d-capture
python -B "$proof/check-pngs.py" $proof
```

[Editor 回执](../tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_72fe6078/capture/editor-receipt.json) · [PNG 指标](../tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_72fe6078/frame-metrics.json) · [命令、退出码与指纹](../tmp/docs-artifacts/testing-batches/physics-3d-events-layers/task_72fe6078/receipt.json)

## 3D 物理四轨离屏抓帧色差校准（`subtask_ea8df009`）

- 基线为 `03a1698`。Editor 工具初始化与后处理重置从共享 `SceneEnvironment` 取默认值。Editor Game 抓帧继续使用生产视图准备和原调用接口，离屏颜色、深度和读回由 Player 已使用的 `SceneRenderer::render_headless_capture_with_draws` 处理。
- `cargo test --locked -q -p me-editor --bin me-editor physics_3d_capture_color_receipt -- --ignored --exact --nocapture` 通过验证补丁调用原有无头探针，退出 `0`，Editor 八项通过。F0／F30／F60／F46／F90 的 1280×720 RGBA 与冻结 Player 原图最大通道差均为 `0` LSB；原门槛为 `≤2`。在相同共享路径只把 IBL 由 `0.45` 恢复到 `1.0`，五帧均逐字节复现冻结 Editor 的 RGBA。旧 PBR 内容门槛同时通过。
- 原图与配置取自 `task_c63bbb57/retest-03a1698`。本次只补抓 Editor；固定 Release 双端回归保留在 QA 批次。[命令、抓帧配置和逐帧指纹](../tmp/docs-artifacts/testing-batches/physics-3d-capture-parity/subtask_ea8df009/commands.json)

## Frame Debugger 固定 Release 双端捕获回归（`task_3e650705`）

**固定 Release 捕获、像素和同配置图对账通过。** 从干净隔离树 `576b1f76517fdef97ca685f3017f97786501e197` 构建，Git 树 `721c9d2c0bf0484560ee4f816316d0d126407556`。Rust／Cargo 1.100.1，`x86_64-pc-windows-msvc`，`--locked`，默认 Release ThinLTO／16 codegen units，复用主仓 `target/`。构建前后无未提交和未跟踪源码变动。`cargo build --locked --release -p me-editor -p me-player --message-format=short -v` 及双端 `--engine-info` 均退出 `0`。[构建输入](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/source-inputs.json) · [固定候选清单](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/candidate.json)

| 固定程序（`target/render-graph-release-576b1f7/bin/`） | SHA-256 |
| --- | --- |
| `me-editor.exe` | `c8393d5d770b02ea9c4a8e75a7bf092ae5d5a95eea8b336288827946e47832e1` |
| `me-player.exe` | `be560f3cc13ecb29175301a5d0187616ff0a7fc4a10e5fd7b257fdcbbe866c19` |

沿用本台账 `task_9dfcc2c0` 的 `582c67b` Debug 基线、Canvas 和旧 PBR 夹具及末步比常规的对账口径。前序 `task_f5a82fa6` 的 Editor 12 项及两档 Debug 回执保留，兼容性复核已匹配其日志指纹。本轮独立实测使用固定 Release。[前序证据核对](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/compat/coverage.md)

### SG-01～06 及实际图

`cargo test --locked --release -p me-gpu -p me-render --lib --message-format=short -- --test-threads=1 graph::inspect::tests frame_debugger::graph_tests` 退出 `0`。GPU 7 项、渲染 2 项通过，0 失败。[跨包日志](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/graph/release-cross-package.log)

| 用例 | Release 实测 |
| --- | --- |
| SG-01 | 5 节点中 2 存活、3 剔除，闲置原因和单槽符合断言。 |
| SG-02 | S4 读取 R_b 与 R_c，两者末步均为 S4。R_a [0,1] 与 R_c [2,4] 共槽，R_b [1,4] 单占，合计两槽。6,291,456 B 降至 4,194,304 B，节省 2,097,152 B。 |
| SG-03 | 闭区间在端点相接时使用两槽，节省 0 B。 |
| SG-04 | 不兼容描述各占独立槽，外部资源无瞬态槽。 |
| SG-05 | 两种 WAW 顺序场景通过。渲染包用真实 GPU 命令编码核对零／多 Pass、事件映射和截断重放冻结快照。 |
| SG-06 | 无输出、未知资源和依赖环均按预期拒绝。 |

实际 1280×720 PBR 捕获为 **7 个存活节点、0 剔除、9 个 Bloom 子 Pass、5 个槽**。Editor 半分 SSAO 复用 `ssao_raw [2,3]` 与 `bloom_mip0 [4,5]`，节省 1,843,200 B。RX 6800 XT／Vulkan 实测全分 SSAO 有效，Editor 全分及 Player 全分均由 `ssao_raw [2,3]` 与 `tonemapped_color [5,6]` 复用槽 2，节省 7,372,800 B。主深度为外部资源，不入瞬态池。真实报告包含 5 个阴影 Pass。[Editor 半分报告](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/reports/editor-hw-rgi-pbr-half.ron) · [Editor 全分报告](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/reports/editor-hw-rgi-pbr-full-request.ron) · [Player 全分报告](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/reports/player-pbr-hw.ron)

### RGI-01～08、报告与像素

在隔离树用 `crew-build -- python -B <证据目录>/capture/run-fixed.py <证据目录>/capture`，调用固定 Editor `--nographics --verify-frame-debugger <out>` 和固定 Player `--frame-debug-capture <out> --headless-capture <png>`。两端各跑硬件计时与 `--no-gpu-timestamps`，Player 另跑独立常规抓帧，PBR／混合用 F2，纯 2D 用 F1。驱动及 11 个子进程均退出 `0`。实际 argv、后端、帧尺寸、全帧 SHA-256 和最大通道差见回执，SHA-256 `593b44a6e347d2aa45b225b80081f7ed49c629e9e482617034b6153001517c85`。[逐命令和像素回执](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/receipt.json) · [复现驱动](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/run-fixed.py)

| 用例 | 固定 Editor 两计时模式均通过 |
| --- | --- |
| RGI-01 | 常规渲染 0 次图检视，捕获 1 次，34 个控件命中及几何断言。架构门禁退出 0、17 个文件长度软告警。集成提交 `controls.rs` 净增 0。 |
| RGI-02 | 筛选、搜索、闲置资源及原因显示。 |
| RGI-03 | 同尺寸半分和全分 SSAO 槽位、资源预览和分组。 |
| RGI-04 | 图／事件双向跳转、剔除与零 Pass、截断冻结不变。Editor 和 Player 均捕获混合 3D/2D 提交，后续的 2D 提交处于 3D 图之外。 |
| RGI-05 | 后台键盘输入及 Scene／Game 隔离。 |
| RGI-06 | 离屏窄栏、布局与缩放后的捕获。 |
| RGI-07 | 两种计时、纯 2D 无图、v1 兼容见证及重捕。 |
| RGI-08 | Resume、载入、Play／Stop、资产代际变化使旧会话失效，重捕恢复。 |

Editor 两种计时各 14 条 RGI 断言通过。Editor PBR 与 Canvas 的 4 组 `1298×426`、Player PBR／纯 2D／混合的 12 组 `1280×720` 对照，常规渲染对各自捕获末步全帧最大 RGBA 通道差均为 `0`，变化像素均为 `0`。Player 既和独立常规进程对照，也和捕获进程中的常规渲染路径对照。Editor 混合夹具记录提交、定位与冻结验证，混合分支没有单独导出 Editor 像素对。[Editor 硬件日志](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/editor-hw.log) · [Editor 禁用计时日志](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/editor-disabled.log) · [Player 混合夹具](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/mixed-player-fixture.ron)

### RON 回读、计时与交接

`cargo test --locked --release -p me-render --test qa_frame_graph_reports --message-format=short -- --nocapture --test-threads=1`，使用临时探针及 `MENGINE_QA_GRAPH_REPORTS=<证据目录>/capture/reports`。首轮对照错误选用了 Editor 半分报告与 Player 全分报告，资源和物理槽不一致，退出 `101`。同一批原始捕获改按双方全分配对后，2 项通过、0 失败，退出 `0`。以 `FrameCaptureReport` 回读并序列化再读回 16 份报告，结构完整相等。双端全分拓扑、资源、寿命、槽、内存总量、Pass／Event 映射同构。单宿主计时开关前后结构一致，禁用时 GPU 总计、Pass 及节点耗时全为空，CPU 耗时有限且非负。纯 2D 报 `NotApplicable(PureOrtho2DBypass)`，v1 缺图字段默认无捕获且可重捕。[首轮对照差异](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/compat/typed-reports.log) · [同配置复核日志](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/compat/typed-reports-r2.log)

固定 Editor、冻结报告和逐项回执供 `task_0c9c276a`／`task_6b925492`。原生拖拽、焦点、窗口停靠与 DPI 走查待视觉单，DX12／WARP 未执行。隔离抓帧、工程和临时测试树已清理。

## 3D 物理固定 Release 双端与四轨验收（task_c63bbb57）

**四轨事件、位姿与归档通过，Editor 抓帧门禁失败。** 同次构建的固定 Windows x64 Release 双端来自干净的 `88c35fdff8969d7200f0601b58a45ecf0036f94d`。远端合并分支 SHA 匹配，双亲为 `a580d1a`／`60edd82`，源码树 `444c5d2e9fbe41af914607065de1670c1a993c7a`，夹具树 `6ff1f207dd1cc28bb6132a249146020602ef1e68`。Rust／Cargo 1.100.1，`x86_64-pc-windows-msvc`，默认 Release ThinLTO／16 codegen units，使用共享 `target/`。构建前后源码干净。构建、双端 `--engine-info` 均退出 `0`，运行前后指纹一致。[构建输入](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/source-inputs.json) · [候选清单](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/candidate.json)

| 固定产物 | SHA-256 |
| --- | --- |
| `target/physics-3d-release-88c35fd/bin/me-editor.exe` | `9d82cbb257787cd5dd344715de2fbf40f4e9f925042883d9d78e86db496d44b5` |
| `target/physics-3d-release-88c35fd/bin/me-player.exe` | `6101256fc8799a365fda4a782817254a0e43700980d407170453687175490857` |

### 命令、逐帧对账与失败复现

在 `tmp/p3d-qa-c63` 的 `88c35fd` 隔离检出执行，下列占位符替换为实际绝对路径。抓帧输出必须位于此隔离树的 `tmp/docs-artifacts/testing-batches/physics-3d-events-layers/` 下。[构建日志](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/release-build.log) · [跨包命令](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/cross-package-command.json) · [抓帧命令](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/command-r3.json) · [四轨运行命令](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/command-runtime.json)

```powershell
cargo build --locked --release -p me-editor -p me-player --message-format=short -v
cargo test --locked -p me-physics -p me-scene -p me-script -p me-render -p me-editor -p me-player --lib --bins --message-format=short -- physics_3d format:: hierarchy::tests script_host:: sprite_normal_tests --test-threads=1
python -B scripts/check-arch.py
python -B assets/physics-3d-events-layers/verify.py --self-test
crew-build -- python -B <隔离树驱动绝对路径> --editor <Editor> --player <Player> --proof <fixed-replay> --capture --pixel-threshold 2
crew-build -- python -B <隔离树驱动绝对路径> --editor <Editor> --player <Player> --proof <fixed-runtime>
```

- 跨包定向测试退出 `0`，146 通过、0 失败。Editor 11、物理 11、渲染 3、场景 117、QuickJS 4。Player 包测试入口成功，过滤器命中 0 项，实际覆盖来自下列固定 Release 双端回放。架构门禁退出 `0`，18 条文件长度软告警。对账器正反例自测退出 `0`。[跨包日志](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/cross-package.log) · [架构日志](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/architecture.log) · [对账器自测](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/comparator-self-test.log)
- 两次抓帧命令先因 `--proof` 目录误用了带 `-and-` 的台账目录名，在启动宿主前退出 `1`。改用驱动要求的目录后，Editor 在 RX 6800 XT／Vulkan 抓帧时报 `Game capture expected 1280x720, got (1600, 900)`，Editor 退出 `1`，8 组断言中 5 通过、3 失败。复现点是 `crates/me-editor/src/headless_physics_3d.rs` 的 `capture_game` 尺寸断言，经 `crates/me-editor/src/game_input.rs` 的 `viewport_dimensions` 缩放路径。Player 五个抓帧进程均退出 `0`，双端像素门禁仍失败，五组差值均缺 Editor 帧。正式抓帧驱动退出 `1`。[首次路径失败](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/driver.log) · [第二次路径失败](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/driver-r2.log) · [抓帧失败对账](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/capture-failed/comparison.json) · [Editor 失败详情](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/capture-failed/editor-receipt.json)
- 同一对程序关闭抓帧后，驱动 6 通过、0 失败，Editor 8 通过、0 失败，Editor 和五个 Player 进程均退出 `0`。所有检查点的事件顺序、次数和接触数据逐项相同，最大位置误差、四元数符号等价误差及接触点误差均为 `0`，满足位姿阈值 `1e-5`。[运行对账](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/runtime-passed/comparison.json) · [Editor 运行回执](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/runtime-passed/editor-receipt.json)

| 双端检查点 | 刚体／碰撞体 | 累计有序事件 | D 轨射线 |
| --- | --- | ---: | --- |
| F0 | 9／11 | 0 | `Blocker_Wall`，TOI 2.60 |
| F30 | 9／11 | 2 | `Blocker_Wall`，TOI 2.60 |
| F60 | 9／11 | 6 | `Blocker_Wall`，TOI 2.60 |
| F46（F45 热改与删除） | 8／10 | 6 | `Back_Target`，TOI 6.5999999046 |
| F90（变更终态） | 8／10 | 8 | `Back_Target`，TOI 6.5999999046 |

F45 在双端使用同一共享回放，清零 `Gate_Platform` 掩码并删除 `Blocker_Wall`。F46 按顺序各产生一次碰撞退出 `301→302` 与触发退出 `402→401`，共享断言确认旧刚体、碰撞体句柄移除。F90 A、B 终态 y 分别为 `0.3999295`、`0.3999314`，C 为 `-2.1744728`，两端相同。F0 A 轨射线默认穿过传感器并命中地面 TOI `4.00`，显式包含传感器命中 TOI `1.60`。[F46 Player](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/runtime-passed/player-mutated-f46.json) · [F90 Player](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/runtime-passed/player-mutated-f90.json)

### P3D-01～12 与历史归档

| UE 项 | 本候选实测及边界 |
| --- | --- |
| P3D-01 | 通过。架构退出 0，三预设、重复挂载拦截及单笔撤销离屏通过。原生菜单与标签冒泡待走查。 |
| P3D-02 | 通过。负阻尼拦截，三子步 9／11 无重复，刚体运行回归通过。原生模式轮转和完整输入矩阵待走查。 |
| P3D-03 | 通过。胶囊转轴保留尺寸、撤销恢复，归档覆盖五种形态，渲染定向测试覆盖三轴线框。原生线框反馈待走查。 |
| P3D-04 | 运行通过。A 轨触发进入／退出各一次，落至地面，F0 射线开关通过。徽章、虚线及 Surface 只读外观待原生走查。 |
| P3D-05 | 通过。200 px 离屏弹层可达 Layer 31，取消与历史断言、`0x80000000` RON／BIN 重开及事件均通过。原生弹层输入待走查。 |
| P3D-06 | 通过。单向穿透并落至 B 轨下层，离屏冲突提示和单笔互认事务通过，互认后上层接住。 |
| P3D-07 | 部分通过。Layer 40 诊断与 Clamp to 31、非法字段保留通过。非法半径／退化缩放的原生修复反馈及 Console 去重次数待验。 |
| P3D-08 | 通过。双端 F46 两退出、旧句柄移除与同一步后排命中，Editor 附测组件单删、独立静态重分类。 |
| P3D-09 | 通过。三轴重力单事务、Moon、Pause 只读、2D 重力隔离、重开与撤销通过。原生预设流待走查。 |
| P3D-10 | 通过。定向测试覆盖有效几何、传感器线框、Scene 3D／2D 隔离及拾取与 Gizmo 等价。真实鼠标操作待原生走查。 |
| P3D-11 | 运行通过。双端五检查点零位姿差，Release clean F90 Stop 复原，单测验证预脏 Play／Pause／Step／Stop 及撤销。预脏 F90 连续原生流程待验。 |
| P3D-12 | 部分通过，抓帧失败。200 px、历史档及旧 PBR 提取一份 draw、零 3D 句柄通过；PBR 抓帧受尺寸门禁阻断。三档原生布局、混合 DPI、orca-bistro 和旧场景性能未执行。 |

复算并保留 MSCENE22 Canvas／蒙皮、MSCENE23 粒子、MSCENE24 相机及法线兼容、MSCENE25 法线强度 `1.75` 和点光高度 `2.5` 的固定见证。候选树的历史读取通过，Release 实际 RON／BIN 保存重开通过，BIN 头为 `MSCENE26`，SHA-256 `e42ee193494bbf24a3d2d719a86b11bd64270db09f4e640107063c0bb183e9ad`。前置 Debug 合并结果用于核对归档谱系，固定 Release 的 Editor／Player 为本轮实建。固定 Editor 与运行回执可交 `task_30fda6db` 继续原生走查，Editor 抓帧尺寸修复后只需补跑抓帧依赖项。[历史见证和指纹](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/archive/witnesses.json) · [Release 归档](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/replay/runtime-passed/archive/round-trip.mscene.bin) · [总回执](../tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/receipt.json)


### task_c63bbb57 · Editor 抓帧尺寸修正复验

**尺寸门禁通过。双端全帧 0/5 通过（≤2 LSB）。** 源码 `03a16987eb75fd9ff121ff3420f3ee680b1ef1ee` 构建前后均干净，从 `88c35fd` 到该提交，仅 `crates/me-editor/src/headless_physics_3d.rs` 和本台账变化。工具链、构建目标、锁文件、四轨夹具和原驱动指纹匹配。只重建 Editor，复用原 Player、146 项跨包与历史归档回执。首轮 77 项证据和候选 6 份固定历史见证的 SHA-256 均复核一致。

| 程序 | 源码 | 冻结路径 | SHA-256 | `--engine-info` 退出码 |
| --- | --- | --- | --- | ---: |
| Editor | `03a1698` | `target/physics-3d-release-03a1698/bin/me-editor.exe` | `b74f6df11a2db1912d6e621e5658f6b6689b283e2c48de0f84543d519debb2ba` | 0 |
| Player | `88c35fd` | `target/physics-3d-release-88c35fd/bin/me-player.exe` | `6101256fc8799a365fda4a782817254a0e43700980d407170453687175490857` | 0 |

| 1280×720 RGBA 帧对 | 最大通道差（LSB） | 差异像素 | 位置／旋转／接触误差 | Player 退出码 |
| --- | ---: | ---: | --- | ---: |
| F0 | 47 | 104098 | 0.0／0.0／0.0 | 0 |
| F30 | 47 | 101559 | 0.0／0.0／0.0 | 0 |
| F60 | 47 | 101028 | 0.0／0.0／0.0 | 0 |
| MUTATED-F46 | 22 | 97523 | 0.0／0.0／0.0 | 0 |
| MUTATED-F90 | 22 | 95854 | 0.0／0.0／0.0 | 0 |

Editor 离屏 8 组通过，退出 `0`。五个检查点的两端状态（共 10 份）均与首轮运行回执一致。F0 为 9／11。F45 修改后 F46 为 8／10，碰撞退出和触发退出各一次，旧句柄移除，当步射线命中 `Back_Target`。F90 累计 8 个事件，顺序与次数相同，双端位姿误差为 `0`。P3D-01～12 逐项沿用上节运行回执及原生范围，本轮补齐 P3D-11／12 的抓帧证据。旧 PBR 抓帧通过，`legacy-pbr.png` 为 1280×720 RGBA，2852 个像素异于左上角，提取 1 份 draw。MSCENE26 往返文件指纹与首轮一致，MSCENE22～24 固定见证沿用。

实际命令在 `03a1698` 隔离树执行。两端均在 AMD Radeon RX 6800 XT／Vulkan 下抓帧。证据根为 `tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/retest-03a1698/`。

| 命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `cargo build --locked --release -p me-editor --message-format=short -v` | 0 | `source-inputs.json`、`release-build.log`、`candidate.json` |
| `crew-build -- python -B <隔离树>/assets/physics-3d-events-layers/verify.py --editor <Editor> --player <Player> --proof <隔离树>/tmp/docs-artifacts/testing-batches/physics-3d-events-layers/retest-03a1698 --capture --pixel-threshold 2` | 1 | `command.json`、`driver.log`、`capture/comparison.json` |
| `python -B <证据根>/summarize.py <隔离树> <证据根>` | 0 | `receipt.json`，含独立 RGBA 复算和帧指纹 |

全帧门禁仍失败。最大差值在 F0 的 (921, 452)，Editor RGBA `[238, 118, 89, 255]`，Player `[191, 121, 108, 255]`。两端输出均为 1280×720 RGBA8，目标格式为 `Rgba8UnormSrgb`。Editor GameView 探针显式设 `render_scale = 1.0` 并传入视口深度。Player 保留 Ultra 默认 `render_scale = 1.25` 字段，离屏入口直接指定 1280×720，由渲染器管理深度。这些配置来自冻结源码，GPU 后端和输出尺寸由运行回执确认。将配置、五对原始 PNG 和逐帧差值交 `task_37ca2b76` 核对共享抓帧路径。原生走查沿用既有可运行候选，本轮全帧复验尚未放行。

首轮驱动退出 `1` 的原始回执保留于 `replay/capture-failed/comparison.json`。本轮 `receipt.json` SHA-256 为 `96e41281e0b1e117ae9e78b9de50dfee2f35a96e7412990e2133a32348569d0d`。

### 四轨抓帧照明校准 Release 复验（task_c63bbb57）

候选 `f3be914015bf902d1cf85dae43574f16d38444dd` 已核对远端。在干净树由 PATH 中受管 Cargo 使用共享 `target/` 构建 Windows x64 Release Editor。相对 `88c35fd` 仅变更 Editor 的四个源文件和本文档，工具链、配置、Cargo 锁文件及四轨夹具树 `6ff1f20` 一致。复用 `88c35fd` Player，复算双端程序、首轮 77 份证据与 MSCENE22～25 固定见证指纹。沿用 146 项跨包回归，退出 `0`。本轮 Editor 与 Player 两端 `--engine-info` 均退出 `0`。

| 程序 | 冻结路径 | SHA-256 |
| --- | --- | --- |
| Editor | `target/physics-3d-release-f3be914/bin/me-editor.exe` | `66c0abc70aabcdeeb9039c787eb1ca2c40f238b8a377f10fbc0d85ef95f3152b` |
| Player | `target/physics-3d-release-88c35fd/bin/me-player.exe` | `6101256fc8799a365fda4a782817254a0e43700980d407170453687175490857` |

两端运行于 AMD Radeon RX 6800 XT／Vulkan，输出 1280×720 RGBA8，使用 `Rgba8UnormSrgb` 和渲染器管理的 `Depth32Float`，环境默认 IBL 强度为 0.45。Editor 探针设 Ultra 档和 1.0 缩放，Player 离屏入口显式指定 1280×720。GPU、后端与尺寸来自运行回执，其余来自冻结源码。

| 检查点 | 最大 RGBA 通道差（LSB，门槛 ≤2） | 变化像素 | 累计事件 | 双端最大位姿误差 |
| --- | ---: | ---: | ---: | ---: |
| F0 | 0 | 0 | 0 | 0 |
| F30 | 0 | 0 | 2 | 0 |
| F60 | 0 | 0 | 6 | 0 |
| F46（F45 删除） | 0 | 0 | 6 | 0 |
| F90（F45 删除） | 0 | 0 | 8 | 0 |

五对帧全部通过。十份运行快照均与首轮一致。F0 为 9 刚体／11 碰撞体，F46 为 8／10，唯一的碰撞退出和触发退出各一次，旧句柄移除，射线当步命中 `Back_Target`。F90 终态和有序事件完全对齐，接触载荷零差值。Editor 离屏八组通过，MSCENE26 往返样本 SHA-256 与首轮相同。P3D-01～12 的自动门禁见 `receipt.json` 各项，原生拾取、混合 DPI、诊断计数和旧场景视觉／性能交 `task_30fda6db` 复审。

旧 PBR 的 MSCENE03～08 默认值及 `pbr-showcase` 离屏检查通过。抓帧提取 1 份 draw，1280×720 RGBA8 图中 2852 个像素与角点颜色不同。与 `03a1698` 的旧探针图最大差为 15 LSB，已保留两份抓帧供视觉核对。

| 实际命令（候选树） | 退出码 | 证据 |
| --- | ---: | --- |
| `cargo build --locked --release -p me-editor --message-format=short -v` | 0 | `source-inputs.json`、`release-build.log`、`candidate.json` |
| `crew-build -- python -B assets/physics-3d-events-layers/verify.py --editor <冻结 Editor> --player <冻结 Player> --proof <候选树>/tmp/docs-artifacts/testing-batches/physics-3d-events-layers/retest-f3be914 --capture --pixel-threshold 2` | 0 | `command.json`、`driver.log`、`capture/comparison.json` |
| `python -B <证据根>/summarize.py <候选树> <证据根>` | 0 | `receipt.json` |

证据根为 `tmp/docs-artifacts/testing-batches/physics-3d-events-and-layers/task_c63bbb57/retest-f3be914/`。正式回执 SHA-256 `2b6e35f0a3799d6ab9a1b86733716a31b503acb6fbb9fa8bce2ac990d412708c`。首轮尺寸失败与第二轮像素失败均退出 `1`，原回执及指纹见 `receipt.json` 的复用记录。本轮初次调用因证据目录名与驱动要求不符在抓帧前退出 `1`，保留于 `proof-root-rejected-*`，更正目录后正式复验通过。

## Prefab 固定 Release 与 T7 无源独立包验收（`task_78bfcbd2`）

**固定 Release 验收通过。** 从 `f41de2775ab6d67c16aeb4d46417e6d03930fab2` 的干净隔离树统一构建。Git 树 `20e5af1718e479dbce9149f57b14f081c42e492a`，Rust／Cargo 1.100.1，`x86_64-pc-windows-msvc`，锁定 Cargo 依赖，默认 ThinLTO／16 codegen units。构建前后无暂存、未暂存或未跟踪代码变化，使用主仓共享 `target/`。`cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short -v` 和三程序 `--engine-info` 均退出 `0`。[源码、工具链与配置清单](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/source-inputs.json) · [冻结候选清单](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/candidate.json)

| 固定程序（`target/prefab-instance-overrides-f41de27/bin/`） | SHA-256 |
| --- | --- |
| `me-editor.exe` | `4943d91e63f1599979329e02dacda7cb7f2980da22fca254ac9aebe79479bba1` |
| `me-player.exe` | `fc099f2f67c6a4ac3232fdc199fc530ffaea99c46aec38a8106dffa94f7ce91a` |
| `me-cli.exe` | `087288567bf0f07c124f48fe963f6cec7aa70f28c0dd307886459fce224aa1ac` |

### 固定 Editor、打包与双档像素

在候选树运行 `crew-build -- python -B <证据目录>/t7/run-fixed.py <证据目录>/t7`，AMD Radeon RX 6800 XT／Vulkan。驱动、Editor、CLI、两次 Player 均退出 `0`。逐进程的绝对 argv、cwd 与退出码可复核。[逐命令回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/fixed-run.json) · [验收驱动](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/run-fixed.py)

- 冻结 `me-editor --nographics --verify-prefab-overrides <out>` 重新导出 T7 物化 MSCENE27 BIN 与两档 RGBA8。T0～T9、PF-00～PF-10 和 CIFU-11 共 50 个检查条目全部通过，0 失败、0 跳过。`editor-fixed.json` SHA-256 `466fda5fe7b6f8989cdef9e66142f3d6f511d37cc9955c17b175fdb68a025d93`，与前序 Debug 回执字节一致。T7 重开后 Undo／Redo 为 0／0、场景未置脏。左根位置 -2、缩放 1.5，黄 Banner 继承源且无覆盖。右根位置 +2、缩放 1，绿 Banner 保留 `sprite.color` 覆盖。[逐项 Editor 回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/editor-fixed.json) · [T／PF 覆盖映射](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/coverage.md)
- 冻结 `me-cli build <BIN-only-input> --target windows --out <package>` 启动正式 Windows 打包。包递归清单为 `meproject.ron`、`build-manifest.ron`、`me-player.exe` 和 `assets/prefab-instance-overrides/scenes/DualInstances.mscene.bin` 共四个文件，Prefab 源及其侧车数量均为 0。BIN 的 SHA-256 `5cbabb9d4dbb172ee2816f983df95bb58c7935d4fd07bc3b3d0dbc0c996dc3e3`，匹配 Editor 当次导出。打包 Player SHA-256 匹配冻结 Player。[递归包清单与指纹](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/package-files.json) · [构建清单](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/build-manifest.ron)
- 从隔离包根启动包内 `me-player.exe --project <package> --scene assets/prefab-instance-overrides/scenes/DualInstances.mscene.bin --width <w> --height <h> --frames 1 --headless-capture <png>`，两档各 10 个独立坐标均命中预期颜色。1280×720 共 921,600 像素、1024×768 共 786,432 像素，各档全帧 RGBA 最大通道差为 `0`、变化像素数为 `0`。[双档采样及原始 RGBA SHA-256](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/t7/fixed-run.json)

### CIFU-11 四键交接

固定 Editor 对 #104／#204 验证独立标记、单项右键菜单，以及每笔还原的值与覆盖集同步 Undo／Redo（5/0 → 4/1 → 5/0）。结合相同生产源码的 `PrefabSourceRegistry::reload` 和 `reconcile_live_prefabs` 额外测试，每次独立变化一个源字段，复核两个存活实例的值与覆盖集。补测仅临时添加测试入口，冻结三程序在此前已构建并保留同指纹。[四键总回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/cifu11-four-keys.json) · [源重载实测日志](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/editor/qa-cifu11-propagation.log)

| 键 | 固定 Editor 标记、菜单与事务 | 两实例独立源传播 |
| --- | --- | --- |
| `ui_image.fill.method` | 通过 | 左覆盖保持 Radial180，右继承 Radial90，左仅此键保留。 |
| `ui_image.fill.origin` | 通过 | 左保留 2，右继承 3，左仅此键保留。 |
| `ui_image.fill.amount` | 通过，另验单独标记 | 左保留 0.35，右继承 0.625，左仅此键保留。 |
| `ui_image.fill.clockwise` | 通过 | 源由 true 变 false，未覆盖的右侧继承，左侧保持 false 并在与源值相等时清除覆盖。下一次源变 true 后两侧均继承。 |

`cargo test --locked --release -p me-scene --test qa_cifu11_propagation --message-format=short -- --nocapture` 退出 `0`，1 项测试覆盖上表四个独立场景。默认字段和 QuickJS／动画 Play／Stop 的冻结 Editor 断言通过，旧档和早期回执沿用 `76af5b2`。四键结果供 `task_a057d7e1`，冻结 Editor 供 `task_33a7fd36`／`task_409695d1`。真实原生桌面 PF-DESK-01 留走查批次。

### 跨包门禁与历史归档

- `python -B scripts/check-arch.py` 退出 `0`，23 crate、19 个文件长度软告警。`npm.cmd run check:asset-meta` 退出 `0`，候选索引的 27 项受支持资源无缺件或错误。[门禁输出](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/provenance/architecture.log) · [侧车输出](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/provenance/asset-meta.log)
- `cargo test --locked --release -p me-scene --lib --test prefab_override_fixtures --message-format=short -- --test-threads=1 format:: prefab_diff:: prefab_transaction_tests asset_pairs_and_fixed_guids banner_topology_components_and_instance_local_references frozen_v4_migrates_without_diffs_or_writes orthographic_projection_matches_twenty_probe_coordinates` 退出 `0`，场景 124 通过、夹具 4 通过、0 失败。覆盖旧 RON、无前缀 v2、MSCENE22～26 和写入 MSCENE27。v26 原写入器样本 BIN SHA-256 `5e68c94a48e14be917eae95ec6ce5a1e0d0e594e5d0618fdbb20fac53b0d20d4`，保留相机跟随、Normal Scale 1.75、点光 Height 2.5、3D Layer 31。v4 Prefab 源只读迁移无磁盘改动。[Release 回归日志](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/provenance/release-scene-regression.log) · [历史见证指纹](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_78bfcbd2/provenance/sha256.txt)

隔离包与原图已回收。保留冻结程序、两份包内清单、逐项回执和精简日志。

## Hub 缓存固定四程序 Release 与恢复验收（task_34e6c02b）

**正式矩阵退出 `1`。定向复核确认锁阻断、重启恢复、四个匹配 Ready；Hub 启动回执仍外露扩展路径前缀。** 从干净的合并提交 `bfa2df211306f08f7118df1f5947aca6906d71f5` 一次构建 Release Hub／CLI／Editor／Player，Git 树 `2744724c3cbda09d007b8cf22ab5a7f86f801f58`。Windows x64 MSVC，Rust／Cargo 1.100.1，锁定 Cargo 清单与锁文件，复用共享 `target/`。前置 Debug 回执仅用于溯源。本轮正式驱动从 `46265982c8fdad664b66230a13cf9b7cafaba98d` 按原 Git blob `62d0bcf10487a8feea8bfeebd2a2e4ed0278ca78` 提取，候选源码及夹具原样。[构建输入](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/source-inputs.json) · [候选清单](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/candidate.json)

| 固定目录 `target/hub-cache-release-bfa2df2/bin/` | SHA-256 |
| --- | --- |
| `me-hub.exe` | `e8ffb04b3e9fdbe0e5ed1de62948ba4935a9848206ad7a9885cff3eb488cfd56` |
| `me-cli.exe` | `c1725de4c887eb0094895e6b3de41861f453421a42ad032b6ae30b4c3e6613c9` |
| `me-editor.exe` | `a4e32696966dbd642f88926b0c6f72143e8ca6f0f83d4143518ca286e5163c0d` |
| `me-player.exe` | `f7d3e7864edfc95330cfefce3533ed79e787d8a635d7cff3007a7fc88b8b7039` |

### 实际命令与退出码

在 `tmp/hub-qa-34e6` 的候选隔离树执行。构建退出 `0`。CLI、Editor、Player 的 `--engine-info` 均退出 `0`。Hub 的该参数退出 `2`，正式身份入口 `me-hub --state-dir <隔离路径> engine describe` 退出 `0`，版本／build ID 与其余三端一致。架构检查退出 `0`，17 条软告警。跨包命令退出 `0`，Hub 11、工程 10、CLI 2，合计 23 通过、0 失败。[构建日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/release-build.log) · [Hub 身份](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/hub-identity.json) · [跨包日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/cross-package.log) · [架构日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/architecture.log)

```powershell
cargo build --locked --release -p me-hub -p me-cli -p me-editor -p me-player --message-format=short -v
cargo test --locked -p me-project -p me-hub -p me-cli --lib --bins --test project_templates --test sprite_normal --message-format=short -- cache active_lock activity launch_runner startup delegat --test-threads=1
python -B scripts/check-arch.py
crew-build -- pwsh -NoProfile -File <隔离树原版驱动绝对路径> -BinDir <冻结目录>
crew-build -- pwsh -NoProfile -File <隔离树定向驱动绝对路径> -BinDir <冻结目录>
```

正式驱动逐步命令、退出码、前后指纹见原始日志，观察器仅在自动清理前留存原始 Ready 和离屏 UI RON。定向驱动第一条命令误传了隔离树自身 `target`，在解析目录处退出 `1`。改用共享冻结目录原件复跑，选中的 HC-02／04／06／08 与 HCU-01～10 执行完毕。该次隔离驱动的汇总仍退出 `1`，因为另外四个 HC 有意跳过，且 Ready 前缀门禁降为仅记录供独立取证。附加驱动只在临时树，原版脚本未变。[正式命令](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/matrix-command.json) · [正式逐步日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/formal/hub-cache-verify.log) · [首次定向路径失败](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/focused-console.log) · [定向命令](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/focused-r2-command.json) · [定向逐步日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/focused/hub-cache-verify.log)

### HC-01～08

| 用例 | 原版 | 同候选定向核对 |
| --- | --- | --- |
| HC-01 | 通过 | 四类缓存字节与未管理目录守恒，清空后复查和再次清理均退出 0。 |
| HC-02 | 失败 | 两次重建分别生成新图集，工程根 343、深页 523 UTF-16 单元。两次 Player Ready 身份、工程、场景和 1280×720 PNG 校验通过，`project open` stdout／原始 Ready 的 `project` 仍含 Windows 扩展路径前缀 `\\?\`。 |
| HC-03 | 通过 | 平铺和旧只读 3D 工程查验零写入，重建、清理退出 0，未创建 `assets`。 |
| HC-04 | 失败 | 原驱动用错侧车 `mode: SharedSession` 和未加引号的 `operation`，字段校验未通过。按真实类型改为 `Shared` 和字符串后，持有者 PID／Editor 角色匹配。共享锁和外部句柄持有时，清理与重建均退出 5，四次缓存清单前后恒等。释放后重建、孤儿侧车清扫和清理通过。 |
| HC-05 | 通过 | 只读、缓存根及子图集 Junction 阻断均退出 3，缓存与外部诱饵未变。显式只读授权清理退出 0。 |
| HC-06 | 失败 | 原驱动 33 位事务 ID 使恢复场景未进入预期状态，改用 32 位合法 ID 后，重启回滚、提交中只准清除、孤儿清除保留新缓存、准备态重建均通过。坏图与 1 ms 超时均退出 5、旧缓存逐字节恢复。恢复后两次匹配 Ready 已取证，输出仍有前缀。 |
| HC-07 | 失败 | 受 HC-02／04／06 未完影响，原版覆盖汇总失败。两次共 203 条实际指纹比较均恒等，其中 57 条是维护／错误前后完整 Hub 工程清单比较。受保护路径、长度、只读位、SHA-256、侧车 GUID、外部诱饵、宿主 `.mengine` 和候选文件无观察到差异。 |
| HC-08 | 失败 | 原版同目录硬链接布局下，十项 UI 真实执行，9 通过、HCU-07 失败，进程退出 5，原版汇总中的 HCU 行为 NotRun。定向从冻结 Hub 目录启动并将注册引擎放在单独隔离目录，十项通过、12 张离屏截图，UI 退出 0。 |

### HCU-01～10 与 Ready 交接

| 用例 | 原版候选实际 | 定向 |
| --- | --- | --- |
| HCU-01 空工程预检 | 通过 | 通过 |
| HCU-02 管理入口、Esc、清理与保护 | 通过 | 通过 |
| HCU-03 长路径重建与日志 | 通过 | 通过 |
| HCU-04 活动锁、外部句柄与重试 | 通过 | 通过 |
| HCU-05 只读确认 | 通过 | 通过 |
| HCU-06 重解析点与重查 | 通过 | 通过 |
| HCU-07 绑定 CLI | 失败，初始引擎门禁假设受 Hub 同目录自动发现影响 | 通过，独立放置 Hub 与引擎夹具 |
| HCU-08 重建失败与取消排空 | 通过 | 通过 |
| HCU-09 日志回滚与清除 | 通过 | 通过 |
| HCU-10 窄抽屉、DPI 与焦点 | 通过 | 通过 |

| Ready 检查点 | `last_opened_at` 前 → 后 |
| --- | --- |
| 首次中文长路径重建 | 未打开 → 1796145304610 |
| 再次中文长路径重建 | 1796145304610 → 1796145306378 |
| 重启后回滚 | 未打开 → 1796145311098 |
| 重启后重建 | 1796145311098 → 1796145313607 |

四条 `result.ron` 均有 schema、PID、Player 角色、engine_version、build_id、project、scene 与 Ready，逐字段匹配对应 stdout，PNG 哈希及时间戳见总回执。两轮均完成隔离工程、state-dir、硬链接和抓帧临时数据清理。向 `task_f47f1395`／`task_a11ee928` 交同一冻结 Hub、恢复后的 Ready 与时间戳回执。真实窗口持锁、资源管理器跳转和混合 DPI 归 HCU-DESK-01。正式门禁待 Hub 启动回执路径显示修正及原版驱动夹具校正后复审。[原版回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/formal/receipt.ron) · [原版 UI 实测](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/observed/5bac74267ae64497b767c2855aaee9b9-hub-cache-ui.ron) · [定向 UI 实测](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/focused-r2-raw/hub-cache-ui.ron) · [定向驱动](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/verify-hub-cache-focused-qa.ps1) · [Ready 和文件指纹总回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/receipt.json)

### Hub 缓存返工候选核对（task_34e6c02b）

本轮复核确认两项修正尚无可读集成交付。远端 `codex/task-8bfe1bd6-hub-cache` 仍为 `bfa2df211306f08f7118df1f5947aca6906d71f5`。检查远端 37 个分支头，均已有本地提交对象。按启动回执、Hub 启动和正式驱动路径核对 Git 历史。原实现检出干净，主工作区未跟踪的 `scripts/verify-hub-project-cache.ps1` 与 `4626598` 同一 blob `62d0bcf10487a8feea8bfeebd2a2e4ed0278ca78`。本轮 `git ls-remote`、`git status`、`git rev-parse`、`git hash-object` 和工具链核对均退出 `0`。[实际命令及候选核对](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/retest-preflight.json)

复算原构建源码树、清单、锁文件、四程序与 134 份证据的 SHA-256，核对 Rust／Cargo 版本及 `x86_64-pc-windows-msvc` Release 构建记录。原版正式矩阵退出 `1`，回执 SHA-256 `46a2b38db8b50d7638301189deb438bd9d91f1e30b71aa1d754b44c333f19883`。四份原始 Ready 均在 `project` 字段保留 Windows 扩展路径前缀，原版驱动仍含错误的锁侧车类型、33 位恢复 ID 和同目录引擎自动发现干扰。该结论来自原始回执复核。本轮新 Release 构建、正式 HC-01～08／HCU-01～10 和返工候选交接均未执行。仍需同时交付启动回执修正和正式驱动修正，届时从同一集成提交固定四程序并重验正式矩阵。[原版退出 1 回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/formal/receipt.ron)

## 动画片段事件夹具与顺序对账联合审查（task_73fe7b36）

**验收未通过，两个交付阻塞项。** 两份子 QA 的缺件结论经主工作区与 Git 历史交叉复核。基线 `746624d7ca717fa26368e36287b186b044d1d804`，Git 树 `0944d6e48451aac7235d0606a8352cb35eabc5b8`。验收依据为工作区未提交的 [规格 §5.1～5.6](designs/animation-clip-events.md#51-原创确定性夹具包assetsanimation-clip-events)，SHA-256 `17e6ebeb6e361a8062340eebe7ec005bc290bc792c10b72693823b3d024648a9`。本地已有片段扫掠和 QuickJS 的分支提交，尚未取得含完整入口的固定双端候选。[实际命令及回执](../tmp/docs-artifacts/testing-batches/animation-clip-events/task_73fe7b36/review.json)

| 编号与级别 | 去重后的审查结论 | 收口判据 |
| --- | --- | --- |
| AE-QA-01 · 阻塞 | `assets/animation-clip-events/` 缺件，Git 跟踪清单与该路径历史为空。23 对资产／侧车、9 个场景文件和稳定 `record_id`／脚本槽绑定归同一交付。 | 资产及 schema v2 侧车完整性退出 0。3A、3B 分场景，Edit 复用 ForwardOnce，G1 使用隔离副本。清单可供对账器锁定实体与槽位。 |
| AE-QA-02 · 阻塞 | 独立固定日志真值及双端逐行驱动缺件。源码扫描未找到 `--verify-animation-events` 或对应结构化追踪入口。 | 固定双端与 Edit 入口实跑，四类追踪行按原顺序逐字符对账。漏行、增行、换序、重复和计数差各有独立错例且退出非零。 |

只读命令正常完成，`rg` 无匹配退出 `1`。按规格独立静态复算，3B 的 F0～F3 分别为 1／3／4／5 共 13 次，Animator G2／G1 各 6／5 次，F42 为 Attack T12，InvalidTargets 三圈跳过 15 次、5 类首次告警。以上均为规格真值。资产完整性、对账器正反例、Editor Edit 零派发与双端运行均未执行，未产生功能通过判定或实测失败用例。本轮仅提交台账，未派新子任务。

## Prefab Apply 固定 Release 与写回回归（task_5806975d）

**PF-AP-01～06、写回归档及 Player 加载通过。** 从干净的 `4eff489446ca429890cab85738318e401364feed` 同次构建 Release Editor／Player，Git 树 `fbd46e807094acaf3665c8b7efb4290d1a8d3abf`。Windows x86_64 MSVC、Rust／Cargo 1.100.1、`--locked`、Release ThinLTO／16 codegen units，使用共享 `target/`。构建前后无未提交源码变更。两程序 `--engine-info` 与构建均退出 `0`。前置 `4eff489` 的五份证据复算匹配，`9c7e97a` 的 40 项回执保留。本轮在 Release Editor 重新执行受影响交互，并实际覆盖写回后归档与双格式 Player 加载。[构建输入](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/source-inputs.json) · [候选清单](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/candidate.json)

| 固定目录 `target/prefab-apply-release-4eff489/bin/` | SHA-256 |
| --- | --- |
| `me-editor.exe` | `9f3eb6f1253e74a0b7f9097a6cce585081d7f716af46d1791d50cba0d643002f` |
| `me-player.exe` | `fc5a6eb2d91bf499074b07ff3cbaf1e2676b0bc0d1a92d04b5fefd79bdbc41f2` |

在 `tmp/pfa-qa-5806` 的 `4eff489` 隔离检出运行下列命令。归档探针仅作为临时集成测试，在冻结完成后加入 `crates/me-scene/tests/qa_prefab_apply_archive.rs`，调用相同场景读写和 Apply 事务。二进制与业务源码未被探针修改。归档命令的 `MENGINE_QA_PREFAB_PROOF` 指向证据目录下的 `archive/`。[Editor 命令](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/editor-command.json) · [归档命令](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/archive-command.json) · [Player 命令](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/player-command.json) · [归档探针源码](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/qa_prefab_apply_archive.rs)

```powershell
cargo build --locked --release -p me-editor -p me-player --message-format=short -v
crew-build -- <冻结Editor> --nographics --verify-prefab-overrides <隔离树内输出> --prefab-apply-only
cargo test --locked -p me-scene --test prefab_apply --test qa_prefab_apply_archive --message-format=short -- --nocapture --test-threads=1
crew-build -- python -B <证据目录>/run-player.py <证据目录>
python -B scripts/check-arch.py
```

| 条目 | Release Editor 离屏实测 |
| --- | --- |
| PF-AP-01 | 2 项通过。字段范围、消解、无覆盖继承和已有颜色覆盖保留。 |
| PF-AP-02 | 4 项通过。组件属性组、新增、移除和不可映射引用阻断。 |
| PF-AP-03 | 1 项通过。整实例写回，根名、放置及场景附加对象保留。 |
| PF-AP-04 | 8 项通过。取消、Esc、外点、选区、Play、离屏失焦、键盘确认和返焦回退。 |
| PF-AP-05 | 4 项通过。只读、重试、冲突重审、写盘后仅重扫。 |
| PF-AP-06 | 5 项通过。三入口及错误重试／重扫。880×640 下 8 次几何采样均为 200 px Inspector、192 px 浮层、180 px 净宽，目标高度至少 24 px，横溢出和中心误命中均为 0。 |

Editor 退出 `0`，24 个子项通过、失败／跳过均为 0。PF-AP-05 与 PF-AP-06 的两次重扫，源文件 SHA-256、修改时间、侧车指纹和 GUID 均与源已发布时一致。场景 Apply 7 项和归档探针 1 项通过，命令退出 `0`。两组双实例的源 GUID 均为 `637faf51-0515-5897-8d7a-b7b96c6614a3`，侧车字节保持。写出 RON 和 MSCENE27 BIN、各自重开并恢复 ECS 后，左均红且颜色覆盖消解，右分别继承红色或保留绿色及唯一颜色覆盖。[Editor 回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/editor-summary.json) · [场景归档日志](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/archive.log)

Player 从两个隔离工程根加载各自 RON／BIN，工程均无 `.prefab.ron`。四次后台 1280×720 启动退出 `0`，实际像素均命中对应实例颜色。同场景 RON／BIN 全帧 RGBA 最大通道差与变化像素均为 `0`。回执含四次独立 argv、场景和抓帧指纹。架构检查退出 `0`，保留 19 条文件长度软告警。真实窗口 DPI、停靠拖拽、长路径可读性、键盘焦点环与外部窗口失焦留原生走查，复用本轮固定 Editor。[Player 逐帧回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/player-receipt.json) · [总回执](../tmp/docs-artifacts/testing-batches/prefab-instance-overrides/task_5806975d/receipt.json)
### task_38dad766 · 3D 关节 Release 双端与四工位验收

**验收未通过。** 候选 `9f01a7bad0154ab9eaccd756776ea70a289e9080` 由 `f11af8c` 与 `4eff489` 汇合，源码树 `baa6f8359dcef9b43d5ed43d74f4fd011057150d`，四工位夹具树 `56efa9f1a15edee389aa8c840384596b2bbf8d39`。隔离工作树构建前后均干净。已核对已有回执，相关 Release 产物的源码输入均与本候选不同。以 Rust/Cargo 1.100.1、`x86_64-pc-windows-msvc`、Release、锁定依赖和共享 `target/` 同次构建双端，实机为 AMD Radeon RX 6800 XT / Vulkan。

| 冻结程序 | 路径 | SHA-256 | `--engine-info` 退出码 |
| --- | --- | --- | ---: |
| Editor | `target/physics-3d-joints-release-9f01a7b/bin/me-editor.exe` | `1295873010ce2544aeecfa186631f46e96a548f55d143229166b5a52649db027` | 0 |
| Player | `target/physics-3d-joints-release-9f01a7b/bin/me-player.exe` | `c6d144689f4364255e0d398406ca9313f02c6bc119d16f5215fd2bf9661335f2` | 0 |

| 验收项 | 实测 |
| --- | --- |
| J3D-01 | 自动补刚体和连续拖柄各 1 个 Undo 事务，Undo／Redo 通过。 |
| J3D-02 | 支点 42 删除后变为 `Missing(42)`，Undo 重连 42。 |
| J3D-03 | 负缩放及非均匀父缩放下 Gizmo／求解锚点通过 `1e-5` 门槛。 |
| J3D-04 | RON、MSCENE28 往返并复核侧车恒等。冻结 MSCENE26、Prefab MSCENE27、关节 MSCENE27 的迁移测试通过。 |
| J3D-05 | Main F0／30／60／120 各 5 关节，BrokenRef F60 为 3。五个检查点的四工位最大位置分量差均为 0 m。F31 余 3 关节，旧句柄移除，两箱体唤醒且垂直速度均为 −0.1635000 m/s。传感器对 41／43 均在 F51 各产生一次 Enter，F90 高度均为 0.3999311 m。Editor 正马达上限位为 +45°。数值对账使用冻结 Editor 和调用生产入口的同源 Player Debug 临时探针。 |
| J3D-06 | Editor 热切换在 F2 产生唯一 CollisionExit3D，关节句柄保留。 |
| J3D-07 | Editor Stop 恢复支点、变换、选中项及历史，场景维持未修改，运行时句柄清空。 |
| J3D-08 | Editor 色度探针 138/138 通过。Release 两端全帧门禁 **0/10 通过**。1280×720 最大 RGBA 通道差 42，1024×768 最大差 42，门槛均为 2。 |

全帧差值按 Main F0／F30／F60／F120／BrokenRef F60 顺序为 720p **30／30／30／30／42**，768p **34／34／26／34／42**。BrokenRef F60 720p 的首个峰值在 (878, 429)，Editor RGBA 为 (135, 101, 160, 255)，Player 为 (93, 109, 131, 255)。`crates/me-editor/src/headless_joints_3d.rs` 抓帧将渲染比例设为 1.0，Player 渲染入口使用 `crates/me-render/src/pipeline_asset.rs` 的默认 Ultra 比例 1.25。完整帧差的原因待用同配置复验确认。

跨包定向 169 通过、0 失败（Editor 13、Physics 19、Player 探针 1、Scene 128、Script 8），另有旧 Rapier 箱体与射线 1/1。Prefab Apply PF-AP-01～06 及 24 子项通过。旧 3D 四轨 6 个运行对账检查通过，旧 2D 关节驱动通过。五套旧 PBR 场景 Player 320×180 加载／渲染冒烟均退出 0。旧 3D 四轨可选全帧比对和 PBR 历史像素基线本轮未运行。

**旧 2D MVP 门禁失败。** 冻结 Editor `--nographics --verify-physics-2d` 退出 101。1024×720 的 Gravity Y 按 Tab 后，`headless_canvas/physics/author.rs:408` 实测 `physics_ui.keyboard_target = None`，断言期望 `Some("P2ResetEarth")`。相同夹具以 `4eff489` 固定 Editor 复跑退出 0。候选的 `keyboard.rs` 优先调用 3D 焦点导航，`physics_3d.rs` 将设置面板目标写入 `physics_3d_ui.keyboard_target`。当前回执确认既有门禁退化，按钮实际焦点和激活仍待定向核验。

实际命令与退出码如下。运行目录为当时的隔离源码树。证据根为 `tmp/docs-artifacts/testing-batches/physics-3d-joints/task_38dad766/`，脚本使用其绝对路径。完整 argv、产物指纹和逐项回执见 `receipt.json`，SHA-256 为 `667d7f275c90c9cccded10291e57894e70a79db7fa59d8df07707ab83fd5391f`。

| 命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `cargo build --locked --release -p me-editor -p me-player --message-format=short -v` | 0 | `source-inputs.json`、`release-build.log`、`candidate.json` |
| `crew-build -- python -B <证据根>/run-fixed.py <隔离源码树> <证据根>` | 1 | `run-receipt.json`、`capture/`、`pixel-peaks.json`。其中 `pwsh -NoProfile -File assets/physics-3d-joints/capture.ps1 -Editor <Editor> -Player <Player>` 及 11 个双端进程均退出 0。 |
| `cargo test --locked -p me-physics -p me-scene -p me-script -p me-editor -p me-player --lib --bins --message-format=short -- joint physics_3d format:: qa_3d_joint_player_host_checkpoints --test-threads=1` | 0 | `cross-package-inputs.json`、`cross-package.log`、`player-joints-probe.json` |
| `python -B <证据根>/compare-hosts.py <证据根>` | 0 | `host-comparison.json` |
| `<Editor> --nographics --verify-prefab-overrides <隔离输出> --prefab-apply-only` | 0 | `prefab-apply-summary.json` |
| `python -B assets/physics-3d-events-layers/verify.py --editor <Editor> --player <Player> --proof <隔离输出>` | 0 | `old-physics/comparison.json` |
| `python -B scripts/verify-physics-2d-joints.py --editor <Editor> --player <Player>` | 0 | `old-2d-joints/` |
| `<Editor> --nographics --verify-physics-2d <隔离输出>` | 101 | `old-2d-mvp.log`，父版对照 `old-2d-mvp-parent.log` 退出 0 |
| `cargo test --locked -p me-physics --lib --message-format=short rapier_3d_box_falls_onto_floor_and_raycast_hits` | 0 | `old-rapier.log` |
| `python -B assets/physics-3d-joints/verify_static.py`、`python -B scripts/check-arch.py` | 各 0 | `static.log`、`architecture.log` |

两项失败保留原始回执。待门禁复验通过后，`task_90092a0b` 从本单获取固定 Editor 与正式回执。

### 3D 关节校准抓帧与生产回放 Release 复验（task_38dad766）

- 签收远端 `d2dfd15c82bdd0df0af067a1b2bfdf7d69516073`，已核对 `4c8fd27` 焦点改动的稳定补丁指纹、夹具树和原始冻结程序指纹。Editor 共用抓帧和 Player 生产回放均有变更，使用共享 `target/` 一次构建 Windows x64 Release 双端。命令 `cargo build --locked --release -p me-editor -p me-player --message-format=short` 及两端 `--engine-info` 均退出 `0`。
- Editor `target/physics-3d-joints-release-d2dfd15/bin/me-editor.exe` SHA-256 `300af09f445a48d0d01ada491bdc6d8bbc8b1430e8c650fdb050f34a91d9b598`。同目录 Player SHA-256 `df87bea7ce98e455c6a6d932984dec2e3196fb50886c33f54fe793bbcd8db898`。实机为 AMD Radeon RX 6800 XT／Vulkan。冻结源码配置为 `Rgba8UnormSrgb`、`Depth32Float`、默认 IBL 0.45。
- J3D-01～08 离屏断言通过。1280×720、1024×768 两档的 Main F0／F30／F60／F120 与 BrokenRef F60 共十对全帧，每对最大 RGBA 通道差和变化像素均为 `0`。原阈值下 138 个色度探针零失败，独立复算一致。
- 四种 Player 生产回放及两档 F30 抓帧六个正例退出 `0`，非法 F31 与错误 BrokenRef 夹具各退出 `1`。与冻结 Editor 的五个检查点最大位置差为 0 m，两档生产 F30 抓帧与 Editor 也零差。F30 变更后 F31 剩 3 个关节，F51 按稳定 ID 41、43 记录两条 Sensor Enter，F90 两箱约 0.39993 m。上限终态 45°。Main／BrokenRef／失效／上限有序事件数分别 0／4／4／0。
- 旧 2D MVP 的 1024×720／880×640 焦点往返、焦点环、Enter／Space 和单事务均通过，旧 2D 关节、旧 3D 四轨、五套旧 PBR 抓帧及 Prefab Apply 也退出 `0`。MSCENE26／27 固定见证及新写入的 MSCENE28 往返样本指纹均与首轮一致。原 169 项跨包证据按源码差异沿用，本轮实跑受入口改动影响的门禁。
- 实际命令及逐项退出码见 `tmp/docs-artifacts/testing-batches/physics-3d-joints/task_38dad766/retest-d2dfd15/` 中的 `commands.json`、`run-receipt.json` 和 `receipt.json`。受管正式抓帧、生产回放、架构及独立复算均退出 `0`。回放对账首次因传反证据目录退出 `1`，纠正目录参数后退出 `0`。保留 `978b779` 首轮失败回执及旧 2D 退出 `101`。复验 `receipt.json` SHA-256 `d7ad4770e09bff60d7024a6153337fcb0b41ced363af978783bd76bd19e07b0a`，同一冻结 Editor 交 `task_90092a0b` 继续原生走查。

## Frame Debugger 渲染图集成与无窗口回执（task_f5a82fa6）

- 在 `746624d` 上合入 `3aa4188`，沿用 `f48984e` 的冻结报告 v2、实际 Pass 外键和 `set_step`。从 `b3afc38` 合入真实离屏驱动与同线程检视计数。主要路径为 `crates/me-editor/src/frame_debugger_graph_*.rs`、`crates/me-editor/src/headless_frame_debugger/graph_checks*`、`crates/me-gpu/src/graph_inspect.rs`。
- 相邻复用占用段为 1 px 安全交接刻度预留独立命中区域。刻度仍支持悬停提示，资源占用条边缘点击通过。真实 PBR 布局验证了 34 处控件命中，包括中心与边缘，附加验证刻度可悬停及细线零圆角。
- RX 6800 XT／Vulkan 的硬件计时和强制无计时各通过 RGI-01～08 的 14 条断言，均退出 `0`。两帧常规渲染检视 0 次，捕获正对照检视 1 次，截断重放检视 0 次且冻结图全等。零 Pass／剔除保持当前步和附件，图外 2D 事件保留原图，纯 2D 与 v1 缺图区分正确。失效清空旧选择，按钮和 F5 可重捕。
- 1280×720 PBR 捕获均为 7 个图节点、9 个 Bloom 子 Pass 和 5 个物理槽。半分 SSAO 节省 1,843,200 B，全分 SSAO 节省 7,372,800 B。Editor 的 Canvas 与 PBR 回放末步对实时画面最大通道差均为 0。
- Editor 定向 12 项、GPU 编译图 7 项全部通过，架构门禁 0 错误、17 条文件尺寸软告警。命令与 SHA-256 回执保存在 `tmp/docs-artifacts/testing-batches/render-graph-inspection/task_f5a82fa6/`，其中 `receipt.json` 的 SHA-256 为 `99da4d72dda4ba7ebc8918b4ef0c438feb3c6d9c2131e1b6d763210211b00563`。
- 待验证风险为 Release Player 的报告和像素对账，以及原生停靠、键盘与窄窗操作。固定 Release 双端交 `task_3e650705`，原生走查交 `task_6b925492`。

```powershell
python -B scripts/check-arch.py
cargo test --locked -q -p me-editor --bin me-editor --message-format=short -- frame_debugger
cargo test --locked -q -p me-gpu --lib --message-format=short -- graph::inspect::tests
$proof = 'tmp/docs-artifacts/testing-batches/render-graph-inspection/task_f5a82fa6-repro'
cargo run --locked -q -p me-editor --message-format=short -- --nographics --verify-frame-debugger "$proof/editor-hw"
cargo run --locked -q -p me-editor --message-format=short -- --nographics --verify-frame-debugger "$proof/editor-no-ts" --no-gpu-timestamps
```

## Frame Debugger 混合 GameView 全帧回执（task_292a2bff）

- 基于 `576b1f7` 扩展 `crates/me-editor/src/headless_frame_debugger/graph_checks.rs` 的 RGI-04 混合分支。同场景、同配置和 1280×720 GameView 用现有常规渲染和捕获末步路径输出两张 RGBA8 PNG。加入精灵前的 3D 帧作为内存对照，实际两档均有 19,598 个像素因精灵改变，另有 902,001 个非背景 3D 像素保留。
- 保留 Pass 树双向定位、图外标记和冻结图不变性断言。混合报告核对 Submit #0 的图外键与 Submit #1 的 Direct Pass。硬件计时与禁用计时均通过，Editor 验收各退出 `0`。末步为 193，两档最大通道差及变化像素数均为 `0`。独立读取 PNG 核对两档均为 1280×720 RGBA，两个完整像素缓冲逐字节相同。
- Editor Debug 构建、架构门禁及差异检查退出 `0`。回执及两档 PNG／RON 位于 `tmp/docs-artifacts/testing-batches/render-graph-inspection/task_292a2bff/`，`receipt.json` SHA-256 为 `934430b70b98564019a56716fd2f8a29a86e83da899caf2b51049feabf92b788`。验证范围为 Editor。固定 Release 双端继续沿既有 QA 批次执行。

```powershell
cargo build --locked -q -p me-editor --bin me-editor --message-format=short
python -B scripts/check-arch.py
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$proof = 'tmp/docs-artifacts/testing-batches/render-graph-inspection/task_292a2bff-repro'
& $editor --nographics --verify-frame-debugger "$proof/editor-hw"
& $editor --nographics --verify-frame-debugger "$proof/editor-no-ts" --no-gpu-timestamps
```

### Frame Debugger 混合场景 Release Editor 定向复验（task_3e650705）

**RGI-04 两组混合 GameView 全帧通过。** 首轮 `576b1f7` 的混合 Editor 分支通过提交和定位断言，缺独立的常规／重放帧对。返工从干净隔离树 `594b0a8ccf281a7bfa550e09b3ab6e7a082e30b1` 固定 Editor，Git 树 `dce2ebaa572f652d584f984dd634d568482a3ffb`。Rust／Cargo 1.100.1、`x86_64-pc-windows-msvc`、Release ThinLTO／16 codegen units，共享主仓 `target/`。构建前后无暂存、未暂存或未跟踪源码变更。构建和冻结程序 `--engine-info` 均退出 `0`。[构建输入](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/source-inputs.json) · [候选清单](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/candidate.json)

- 新 Editor 为 `target/render-graph-release-594b0a8/bin/me-editor.exe`，SHA-256 `bcaaa3df82b35d30e1c6956a5450e9e5e8c2d5614310b58d25aeebfee7fbe5ea`。
- 复用 Player 为 `target/render-graph-release-576b1f7/bin/me-player.exe`，SHA-256 `be560f3cc13ecb29175301a5d0187616ff0a7fc4a10e5fd7b257fdcbbe866c19`。差异仅有 `crates/me-editor/src/headless_frame_debugger/graph_checks.rs` 与台账。Rust／Cargo、目标、Cargo 清单、锁文件及编译配置匹配，原双端程序和 18 份原生 RON 文件均已复算指纹。沿用原 SG-01～06、RGI-01～08、跨包和同配置 RON 往返，以及 16 组零差异对照。原 RON 配对失败与修正记录分别保留退出 `101` 和 `0`。[复用依据](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/reuse.json) · [原捕获回执](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/capture/receipt.json) · [同配置 RON 回执](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/compat/typed-reports-r2.log)

工作目录为 `tmp/qa-rgi-3e650705`（`594b0a8` 的隔离检出）。实际构建与定向驱动如下，尖括号处为主仓绝对路径。驱动调用该 Editor 的现有 `--nographics --verify-frame-debugger <out>` 入口，第二档追加 `--no-gpu-timestamps`，只对混合场景的两组新增全帧取证。驱动及两次 Editor 进程均退出 `0`。[实际命令](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/retest-command.json) · [运行驱动](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/run-mixed.py) · [构建日志](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/release-build.log)

```powershell
cargo build --locked --release -p me-editor --message-format=short -v
crew-build -- python -B <证据目录>/run-mixed.py <证据目录>
```

| 计时档 | RGBA8 常规／末步 | 最大通道差 | 变化像素 | Editor 退出码 | Pixel／RON 证据 |
| --- | --- | ---: | ---: | ---: | --- |
| 硬件计时，实测启用 | 1280×720／193 | 0 | 0 | 0 | [常规](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/hardware/rgi-mixed-live.png) · [末步](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/hardware/rgi-mixed-last.png) · [RON](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/hardware/rgi-mixed.ron) |
| 禁用计时，实测关闭 | 1280×720／193 | 0 | 0 | 0 | [常规](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/timestamps-disabled/rgi-mixed-live.png) · [末步](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/timestamps-disabled/rgi-mixed-last.png) · [RON](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/timestamps-disabled/rgi-mixed.ron) |

RX 6800 XT／Vulkan 下，两档均确认精灵改变 19,598 个像素，并保留 902,001 个非背景 3D 像素。Editor 内部断言与独立解码的全帧结果一致，四个 RGBA 缓冲 SHA-256 均为 `e31d8c3c83601293ccadf90f0d79a8154e05d5d86966952237cf3968f2fac49e`。本轮定向 2 通过、0 失败、0 未执行，DX12／WARP 未执行。新 Editor 和本次证据交 `task_6b925492` 原生走查。[逐命令及逐帧回执](../tmp/docs-artifacts/testing-batches/render-graph-inspection/task_3e650705/retest-594b0a8/receipt.json)

## Hub 缓存事务内核与活动锁（`subtask_597adbd3`）

- 变更路径为 `crates/me-project/src/{cache_paths,cache_inspect,active_lock,cache_journal,cache_platform,cache_verify}.rs`、`crates/me-hub/src/{cache_tx,cache_process,cli,launch_runner}.rs`、`crates/me-cli/src/{cook,main}.rs`、`crates/me-asset/src/cooker/sprite.rs` 及 Editor／Player 的启动入口。维护命令复用同一排他事务，供原生 Hub 状态层接入阶段回调与取消标志。Cook 同时校验父进程、排他锁侧写与事务日志，并在自身仍存活时持有可探测的租约。
- 单包定向场景覆盖四类统计和字节守恒、旧工程无 Library 零落盘、联接点和共享句柄阻断、只读硬链接保护、四种重启形态，以及子进程必先退出的取消／超时／失败回滚。命令为 `cargo test -q -p me-project --lib cache_`、`cargo test -q -p me-hub --bin me-hub cache_tx::tests`，CLI／Editor／Player 分别做 `cargo check -p <包名> --message-format=short`。本地回执路径为 `tmp/docs-artifacts/testing-batches/hub-cache-subtask-597adbd3/receipt.ron`。
- 待批次用集成后的固定四程序执行 HC-01～08、HCU-01～10。重点覆盖真实 Cook 连续两轮生成图集、超长路径、匹配 Ready 后才写入最近打开时间、离屏界面取消和重启后的启动回归。回收一旦进入物理删除阶段，再启动时只允许继续清退该隔离树。

## 四端工程活动锁与 Ready 交接（`subtask_3024a5fd`）

变更涉及 `crates/me-project/src/{lib,startup}.rs`、`crates/me-hub/src/{launch_runner,state/retry_child,state/retry_tests}.rs`、`crates/me-editor/src/{main,project_startup}.rs`、`crates/me-player/src/main.rs` 和 `crates/me-cli/{src/main.rs,src/cook.rs,src/sprite_normals/authored.rs,tests/project_templates.rs,tests/sprite_normal.rs}`。Hub 在 spawn 前持共享锁。子进程先取得共享锁再发布 Ready，并在等待 Hub 确认时保持持锁。Hub 核对 Ready 身份及存活会话后写入确认文件并释放活动锁，原 Attempt 串行锁保留至尝试结束。启动失败或取消时，Attempt 先排空子进程再释放活动锁。维护 Cook 校验实际父进程、排他锁侧写和事务日志，必需资产烘焙失败汇总并返回非零，可选 Sprite 法线允许平面回退。

- `cargo test -p me-project --lib startup_activity_survives_ready_for_both_runtime_roles` 通过 1 项。验证两个运行角色在 Ready 后持锁至报告器释放。
- `cargo test -p me-hub state::retry_tests` 通过 8 项。验证两种角色在 Ready 前与 Hub 重叠持锁，交接后继续阻止排他维护，进程退出后可获取排他锁。无活动锁或身份不匹配的 Ready 被拒绝，最近打开时间保持原值。
- `cargo test -p me-cli --test project_templates activity_` 通过 2 项。共享与排他冲突均返回 `5` 并保全缓存，匹配的维护委托成功，无效阶段、事务 ID、父进程或缺少活跃锁的委托被拒绝。外部和委托 Clean Cook 均汇总损坏贴图、网格与 Sprite 并返回 `1`。`cargo test -p me-cli --test sprite_normal sprite_normal_build_keeps_main_failure_strict_and_secondary_failures_nonblocking` 通过 1 项，覆盖外部与委托 Cook 的可选法线回退。
- 单包 Debug 构建 Hub、Editor、Player、CLI 均通过。固定四程序用 `crew-build -- pwsh -NoProfile -File ../../tmp/docs-artifacts/testing-batches/hub-project-cache/subtask_3024a5fd/run-activity-checks.ps1` 完成隔离工程无头验证。Hub 对两端均收到了匹配 Ready 并确认交接，真实 Editor／Player 持锁期间外部 Clean Cook 退出 `5` 且缓存字节保持，进程退出后工程恢复未加锁。委托重建清除了旧图集目录，坏贴图触发失败回滚并恢复原缓存。程序 SHA-256 见 `debug-binaries.sha256`，实测见 `native-activity.log`。
- `python scripts/check-arch.py` 通过，报告 17 项既有文件长度告警。回执与复现驱动位于 `tmp/docs-artifacts/testing-batches/hub-project-cache/subtask_3024a5fd/`。
- 固定 Release 候选的 HC-01～08 与 HCU-01～10 使用本节上方命令按批次执行，重点覆盖超长路径、连续图集重建、占用与恢复。实体窗口生命周期由 QA 独立验证。

## Hub 缓存命令、后台状态与离屏验收（`subtask_68753b71`）

- `crates/me-hub/src/{cli/cache,cache_backend,state/cache,cache_view,projects_view,input}.rs` 接通四个缓存命令、每工程扫描代际、清理／重建确认、进度、取消排空和恢复卡。CLI 与 Hub 复用 `cache_tx`，界面复用详情滚动与路径格式化。`state/retry.rs` 在项目维护期间阻断同工程启动。作业与近期打开记录分别更新。
- 单包 `cargo test --locked -p me-hub --bin me-hub -- --test-threads=1` 首轮 24 项通过。两项既有焦点顺序断言增加 `Manage Cache` 和 `Re-scan`，定向复跑 `shell::detail_scroll::input_tests` 后 3 项通过、0 项失败。覆盖过期扫描、同工程双向互斥、跨工程可用、取消等待完成、恢复和 `last_opened_at` 保持。[单包回执](../tmp/docs-artifacts/subtask_68753b71-hub.log) · [焦点复跑](../tmp/docs-artifacts/subtask_68753b71-focus.log)
- 隔离工程直接调用 CLI，9 个探针全部通过。检查、只读授权清理、重建和回滚返回规格 RON。实测成功 `0`、参数错误 `2`、只读阻断 `3`、引擎不可用 `4`、外部句柄占用 `5`。[CLI 回执](../tmp/docs-artifacts/subtask_68753b71-cli.log)
- `me-hub --state-dir <隔离状态目录> --verify-hub-cache-ui <输出目录>` 复用固定 Debug CLI 实跑，HCU-01～10 全通过，退出 `0`。覆盖 360+ UTF-16 路径、真实 NTFS Junction、句柄占用、坏图与取消后原字节回滚、三种隔离恢复及 `640×480`、`680×560`、`840×600`、`1260×900 @ 150%` 焦点与滚动。`4626598` 的原版 `Test-Ui` 拒绝有失败的回执，接受最终十项和 12 张离屏抓帧。[HCU 回执](../tmp/docs-artifacts/subtask_68753b71-hcu-verified/hub-cache-ui.ron) · [脚本复核](../tmp/docs-artifacts/subtask_68753b71-driver.log)
- HCU RON SHA-256 `922a60c255d726ce0f4af3b5cdd09eb08d4f1a7b9c75052831e4cd580558216f`，CLI 回执 SHA-256 `6d8d46b77e9d1481e92a662dd1553a655aa16c973891d9fceae400630d98b7da`。
- 后续批次用 `4626598` 的 `scripts/verify-hub-project-cache.ps1` 对固定四程序 Release 执行 HC-01～08 与 HCU-01～10。原生跨屏 DPI、资源管理器定位和有窗口 Editor 占用留 HCU-DESK-01 人工复核。

## Hub 缓存事务、工程活动锁与维护入口集成（task_8bfe1bd6）

- 合入共享事务 `4439b03`、活动锁与 Ready 确认 `bd0a43b`、维护状态与入口 `cf3084b`。共享扫描、锁和日志位于 `crates/me-project/src/{cache_*,active_lock.rs,startup.rs}`，事务和进程排空位于 `crates/me-hub/src/{cache_tx.rs,cache_process.rs}`。Hub 的 `cli/cache.rs`、`state/cache.rs`、`cache_view.rs` 与 `headless_cache_ui*` 共用后端。四端接线见 `crates/me-hub/src/launch_runner.rs`、`crates/me-editor/src/project_startup.rs`、`crates/me-player/src/main.rs`、`crates/me-cli/src/{main,cook}.rs`。
- 检视旧工程保持零写入。清理与重建持排他锁，先做路径和句柄预检，再同卷隔离受管缓存。取消、超时和失败按子进程排空后回滚。四种重启形态均有定向用例。Hub 持共享锁等待匹配 Ready 和存活侧写，确认交接后运行端继续持锁。维护、跨工程切换和重试保留 `last_opened_at`，仅匹配 Ready 更新。
- 集成树的 me-project 10 项、me-hub 26 项通过。Editor／Player 单包检查、Hub Debug 构建、架构门禁和差异检查均退出 `0`。架构门禁有 17 条文件尺寸软告警。CLI 代码、依赖及验证输入与 `bd0a43b` 一致，复用其 2 项锁／委托和 1 项 Sprite 法线回退回执，以及真实离屏 Editor／Player Ready 交接回执。集成 Hub 使用同指纹 Debug CLI 重新实跑业务入口。
- HCU-01～10 全部通过并退出 `0`，覆盖重解析点、原字节恢复、取消排空、跨工程互斥、超长路径及窄窗焦点。9 项真实 CLI 探针核对退出码 `0 / 2 / 3 / 4 / 5` 及受保护源文件 SHA-256。回执位于 `tmp/docs-artifacts/testing-batches/hub-project-cache/task_8bfe1bd6/`，`receipt.json` 的 SHA-256 为 `00ecfef1fd552265c1ca54e83bec7959f68fcb63fe7d29000ecd5296399cfabf`，`hcu/hub-cache-ui.ron` 的 SHA-256 为 `922a60c255d726ce0f4af3b5cdd09eb08d4f1a7b9c75052831e4cd580558216f`。
- 固定四程序 Release 及 HC-01～08 全矩阵由 `task_34e6c02b` 使用 `4626598` 的 `scripts/verify-hub-project-cache.ps1` 执行。重点保留连续两次重建、重启后真实 Ready 和逐步源数据守恒。原生 `HCU-DESK-01` 交 `task_a11ee928`。

```powershell
cargo test --locked -q -p me-project --lib --message-format=short -- --test-threads=1 cache_tests:: startup::tests::
cargo test --locked -q -p me-hub --bin me-hub --message-format=short -- --test-threads=1
cargo check --locked -q -p me-editor --message-format=short
cargo check --locked -q -p me-player --message-format=short
cargo build --locked -q -p me-hub --bin me-hub --message-format=short
python -B scripts/check-arch.py
```

真实入口使用同批回执目录中的 `verify-hub-cli.ps1`。将脚本放入空验证目录，用 `pwsh -NoProfile -File <脚本路径> -HubExe <Debug Hub> -CliExe <Debug CLI> -FixtureImage assets/tilemap-grid/Textures/Green.png` 复现。脚本启动 `--state-dir <隔离目录> --verify-hub-cache-ui <输出目录>`，随后逐条调用 `project cache-*`。

## Hub 启动回执路径（task_d353b1bc）

- 基于 `bfa2df2`。在 `crates/me-project/src/startup.rs` 的 LaunchReport 序列化边界调用 `to_display_path`。`crates/me-hub/src/{cli,launch_runner,headless_ui}.rs` 输出可读启动日志目录，并按同一契约匹配规范工程路径或其展示形式及确切的工程相对场景。内部文件访问、锁和启动参数继续使用规范路径。
- Windows 定向测试 4 项通过。覆盖本地盘与 UNC 的 RON 往返、中文与空格、不同共享或场景拒绝、旧回执兼容。Hub 回归测试拒绝错误的 schema、PID、角色、引擎版本、构建 ID、工程或场景。活动锁实测 Hub 与子进程先重叠，再由子进程单独持有。两阶段均保持 `last_opened_at`，无头子进程成功退出后更新。
- HC-02 与 HC-06 定向驱动退出 0。345 UTF-16 单元中文工程连续重建两次，最深图集页 525 单元。两次重建、重启回滚与重启重建各得到一份真实 Player Ready。四次 `project open` 均退出 0，四对原始 stdout／result.ron 的身份字段一致、无扩展前缀，与预期工程及场景匹配，均生成 1280×720 PNG。显式以扩展状态目录启动，核对 ACK 与进程退出后的活动侧写清理。维护前后工程受保护文件、外部对照夹具与 Hub 台账指纹一致。
- 定向组装使用本提交的 Debug Hub／Player，复用 `bfa2df2` 固定候选的 Release CLI 执行 Cook，并用同候选 Editor 核对工具链身份。UNC 使用序列化与匹配用例。风险集中于原生启动展示与固定四程序的完整矩阵，由 `task_34e6c02b` 从本修正提交重新固定候选，并交 `task_a11ee928` 原生走查。

```powershell
cargo build --locked --offline -q -p me-hub --bin me-hub --message-format=short
cargo build --locked --offline -q -p me-player --bin me-player --message-format=short
cargo test --locked --offline -q -p me-project --lib --message-format=short startup::tests
cargo test --locked --offline -q -p me-hub --bin me-hub --message-format=short -- retry_uses_one_scene_override_and_only_matching_ready_updates_recency activity_lock_overlaps_matching_ready_and_survives_through_child_exit
$proof = (Resolve-Path 'tmp/docs-artifacts/testing-batches/hub-project-cache/task_d353b1bc').Path
$env:MENGINE_QA_HUB_DIAG = Join-Path $proof 'raw-repro'
crew-build -- pwsh -NoProfile -File "$proof/verify-ready-hc02-hc06.ps1" -BinDir "$proof/verification-bin"
```

[退出码、指纹及原始证据索引](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_d353b1bc/receipt.json) · [定向驱动结果](../tmp/docs-artifacts/testing-batches/hub-project-cache/0a8b5d86c3294a5892a0944d6c60a2f8/receipt.ron)

## Hub 缓存正式矩阵夹具校正（task_263f74d4）

`scripts/verify-hub-project-cache.ps1` 以 `4626598` 为基线，使用 `mode: Shared` 和字符串 `operation: "EditorSession"` 生成活动锁侧车，恢复日志使用 32 位小写十六进制事务 ID。Hub 单独硬链接至 `work/hub-bin`，CLI／Editor／Player 和引擎清单位于注册引擎目录，避免 HCU-07 被 Hub 同目录自动发现提前启用。两个硬链接目录均纳入只读属性保护，沿用逐操作指纹和隔离树清理。路径前缀检查保持硬失败，语法检查与普通路径、原始和转义前缀测试退出 `0`。[静态检查](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_263f74d4/gate-self-check.json)

复用同源 `bfa2df2` 的四个冻结 Release，核对源码树、未提交状态、构建清单、锁文件、工具链和四程序 SHA-256。实际运行 `crew-build -- pwsh -NoProfile -File <校正版脚本绝对路径> -BinDir <bfa2df2 冻结目录>`，退出 `1`。校正版脚本 SHA-256 `a98cd43b1b9f7af6e5035f0a601677b6637573682b2b12e5dcba77c03bfd3e2c`。本轮未构建新程序。[命令与候选指纹](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_263f74d4/matrix-command.json)

| 项目 | 校正后同候选实测 |
| --- | --- |
| HC-04 | 通过。共享锁活跃时识别 PID／Editor 角色。共享锁和外部句柄分别阻断清理与重建，退出 5，四次缓存清单均恒等。释放后重建、孤儿侧车扫除和清理通过。 |
| HC-06 | 坏图与 1 ms 超时均退出 5，重启识别隔离状态并成功回滚，三次恢复指纹均与原缓存一致。首次回滚后的 `project open` 退出 0，Ready 输出仍含扩展路径前缀，HC-06 硬失败，本轮后续清除、重建及 Ready 未执行。完整后续恢复沿用同程序的先前定向证据。 |
| HCU-07 | 通过。独立部署复现引擎绑定流程，HCU-01～10 全部通过，12 张离屏抓帧，离屏入口退出 0。 |
| 其余 HC | HC-01／03／05／08 通过。HC-02 在首次中文长路径重建后撞到同一 Ready 前缀门禁，工程根 343、图集页 523 UTF-16 单元。HC-07 因 HC-02／06 未走完而失败。 |

137 条实际指纹对照全部相同，含 39 条工程清单对照。隔离工程、state-dir 与硬链接已清理。保留首轮退出 `1` 回执。脚本修正可并入后续 Hub 启动回执修正候选，正式矩阵需在该集成候选再验。[首轮回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/formal/receipt.ron) · [先前恢复定向证据](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/focused/hub-cache-verify.log) · [本轮逐操作日志](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_263f74d4/formal/hub-cache-verify.log) · [本轮总回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_263f74d4/receipt.json)

## Hub Ready 路径及正式矩阵汇合（task_d5508b7f）

- 基于 `33a162a` 汇入 `904d8ed` 的 `scripts/verify-hub-project-cache.ps1` 与上节 QA 原始验收记录。脚本 Git blob 为 `397f8c11319e66a18a087696083bb597683c710b`。保留旧候选矩阵退出 1 与 137 项一致的指纹证据。
- PowerShell AST 语法与路径门禁定向检查退出 0。普通盘符及 UNC 路径通过，原始和序列化的扩展盘符／UNC 前缀均拒绝。`git diff --cached --check` 退出 0。[定向回执](../tmp/docs-artifacts/testing-batches/hub-project-cache/task_d5508b7f/receipt.json)
- 由 `task_34e6c02b` 从本候选四程序同源冻结后运行 `crew-build -- pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir <冻结目录>`。重点复验 HC-02、HC-06 后续清除与重建、HC-07 以及 HCU-01～10，继续核对 Ready 路径、身份、指纹和隔离清理。静态验证已通过，正式矩阵待同源候选。

### Hub 项目缓存四程序 Release 正式复验（task_5e17ed21）

- 候选为远端已核对的 `b8b74382c87a96697eae849b82c50107ffc2df9d`。与原候选 `bfa2df2` 的工具链、配置、锁文件及目标一致，旧产物四份 SHA-256 均复算相符。Hub 启动与共享项目初始化源码已有差异，本轮在干净隔离树使用共享 `target/`，执行 `cargo build --locked --release -p me-hub -p me-cli -p me-editor -p me-player --message-format=short -v`，退出 `0`。冻结目录为 `target/hub-cache-release-b8b7438/bin`。Hub `engine describe` 与 CLI／Editor／Player `--engine-info` 均退出 `0`，矩阵核对身份一致。
- 冻结程序 SHA-256：Hub `881c8895e57e9352412b48647fc7de5c66fe96f4d69151672ae47c9759cb7748`，CLI `c5f991ef828aab5f38bf2eaa30b764d9abaf9976b969f264fa9c60cef6deadd8`，Editor `eb303c180fc8db6038d4c46ae382006f3a58ecd0927b7a5802c618100973ec39`，Player `f586f788afe75da324a828738092e496e41678614f2383e43d32ec727cfab3a6`。候选清单 SHA-256 `651cda825766ba9bf53346614bdef6709e67213778b598daba8abe2bb1343136`。
- 在候选根执行 `crew-build -- pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir G:/work/github/MEgine/target/hub-cache-release-b8b7438/bin`。HC-01～08 与 HCU-01～10 共 18 项逐项通过。HC-02 两代图集路径均 523 个 UTF-16 单元，工程根为 343；两次重建后、重启回滚后及重启重建后共四次核对 Ready 路径、场景、身份及相应的 `last_opened_at` 推进。HC-04 锁占用拦截及释放重试通过，保留的 173 组指纹比较均相同，离屏 UI 生成 12 张抓帧并逐项报告 HCU 通过。
- 正式矩阵退出 `1`，唯一失败为脚本收尾的 `Evidence log exceeded 64 KB.`。截减后的日志为 39,128 B，逐文件清单已由脚本省略。失败归入矩阵证据输出，原脚本与回执保留，`task_a11ee928` 的放行条件仍未满足。首轮退出 `1` 回执保存在 `tmp/docs-artifacts/testing-batches/hub-project-cache/task_34e6c02b/receipt.json`，SHA-256 `c1c708c615755b9630d5f464655860aa57068ead66990e69064d7e3141c9e5b4`。
- 本轮证据位于 `tmp/docs-artifacts/testing-batches/hub-project-cache/task_5e17ed21/`，包含实际命令、工具链、源码差异、复用判断、逐项退出码及原生 `formal/receipt.ron`。独立汇总退出 `0`，`receipt.json` SHA-256 为 `98e8b04e84ca1a0f8a3ff8ca28224e6786f5b006b3ee7f558cbb2f66bfb5d20e`。

### Hub 正式矩阵留档收口（task_5e17ed21）

- 修正提交 `e4930c17d8e9078072ce4479cae789415fdbed80` 调整 `scripts/verify-hub-project-cache.ps1`。仍逐文件计算 SHA-256、大小、只读属性与侧车 GUID，逐操作比较完整清单的摘要，留档记录前后条目数、摘要与结果，同步保留失败诊断、命令退出码、Ready 与 `last_opened_at`。两份留档各自以 UTF-8 字节数执行严格小于 65,536 B 的硬门禁。
- 修正树干净，与原冻结候选 `b8b7438` 的差异仅为矩阵脚本和台账。Windows x64 Release 工具链、构建设置和四程序 SHA-256 复核匹配，复用 `target/hub-cache-release-b8b7438/bin` 中同源 Hub／CLI／Editor／Player。实际命令为 `crew-build -- pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1 -BinDir G:/work/github/MEgine/target/hub-cache-release-b8b7438/bin`，退出 `0`。
- HC-01～08、HCU-01～10 共 18 项全部通过。中文长路径、重启恢复、锁交接及 4 次 Ready／`last_opened_at` 对账通过，173 组前后摘要和条目数相等。隔离工作目录已清理，仅留 `hub-cache-verify.log` 44,749 B、`receipt.ron` 1,185 B。定向检查通过同长度内容变更、条目新增和 65,535／65,536 B 阈值，独立汇总退出 `0`。
- 两轮退出 `1` 回执保留于 `task_34e6c02b/receipt.json` 和 `task_5e17ed21/receipt.json`。复验原始留档、命令、逐项回执和清理见证位于 `tmp/docs-artifacts/testing-batches/hub-project-cache/task_5e17ed21/retest-e4930c1/`，汇总 `receipt.json` SHA-256 为 `40c15219f9a11138a9aed70b1733936cc75e859dc29b34a10bba1bc418fd565e`。同一冻结四程序交 `task_a11ee928` 复用。

## 动画瓦片创建与资产 Inspector（`subtask_8b05d152`，归入 `task_5240ef4f`）

- **变更路径**　`crates/me-editor/src/tile_inspector_*.rs`、`inspector_panel.rs`、`context_menus.rs`、`sprite_slice_editor.rs`、`tile_palette.rs` 和 Inspector 命令、焦点、文本及选色接线。动画采样与资产编辑 API 依赖 `8ee8902`。
- **本地检查通过**　`cargo check --locked --offline -p me-editor --message-format=short`、`cargo test --locked --offline -q -p me-editor tile_inspector_actions::tests`、`python scripts/check-arch.py`、`npm run check:asset-meta`。定向用例 4 通过、0 失败，覆盖 UiTree 命中、创建与重名、原字节保存、独立撤销和缺帧恢复。测试从隔离工作树的 `tmp/docs-artifacts/tile-inspector-tests/` 创建临时工程，随回执清理。
- **待集成验证**　应用隔离工作树的 `tmp/docs-artifacts/subtask-8b05d152/shared-hooks.patch`（Palette/Scene 指针与创建弹窗接线）后执行 `AT-01～04、AT-08、AT-10～12`。重点核对 Project 源图拖入保留被检视瓦片、200 px 窄栏控件命中、资产与场景撤销隔离、图集缺页回退及跨端场景采样。完整验收使用 `--nographics --verify-animated-tiles` 和独立 `me-player` 离屏；物理输入、IME、混合 DPI 与窗口化预览帧率登记为 `DESK-AT-01～04`。
- **批次状态**　子项待父任务集成与验证。父任务统一登记功能批次计数，此子项计数 `+0`。

## 矩形 TileAsset 帧动画集成 · task_75a6d39a

- **候选范围**　`codex/task-75a6d39a-animated-tiles` 自 `746624d` 汇合资产与 Cook `8ee8902`、共享渲染 `9c67da8`、Player `305362c`、Editor 探针 `6e2b14f` 和对账器 `00f88f4`。移植 `5d2695d` 的 Inspector 及 `bd5cc0d` 的 Palette／Scene 编辑入口。九对夹具与 `77419ec` 字节一致。
- **路径与取证**　`crates/me-asset/src/tile/`、`crates/me-cli/src/cook.rs` 接通资产采样和 Cook 依赖；`crates/me-render/src/tilemap/` 记录可见块真实上传；`crates/me-editor/src/{tile_inspector_actions.rs,tile_palette.rs,tile_anim_scene_preview.rs,headless_canvas/animated_tiles.rs}` 与 `crates/me-player/src/animated_tiles_report.rs` 接通两个入口。Editor 共享固定步、Edit Scene 独立预览，Play 启动先注册碰撞。在阴影轮廓修订相同时保留组件。风险集中在热重烘焙时的采样切换、原生滚动拖放及 DPI 命中。
- **状态**　集成功能批次计数 `+1`。下游 `task_b6654b4e` 从该分支固定同源码 Release Editor／Player／CLI 后，执行 `python -B scripts/verify-animated-tiles.py --binary-dir <固定程序目录> --candidate <集成提交>`。按规格复核双端 F00～F60 全图 RGBA、块上传与字节、图集重烘焙／缺页、缺基底预检及旧静态路径。`task_11c9133c` 复用 QA 候选完成原生 AT 与 DESK-AT 走查。
### 定向验证

以下命令从集成工作树根目录执行，复用主仓 `target/`。证据目录为 [本次回执](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_75a6d39a/receipt.json)。

| 命令 | 退出码 | 实测 |
| --- | ---: | --- |
| `cargo build --locked --offline -q -p me-editor --bin me-editor --message-format=short`；`me-editor.exe --nographics --verify-animated-tiles <证据目录>/editor-final` | 0 / 0 | 18 项通过，含创建、拖放重排、草稿撤销、Scene 保存与重开、缺帧重绑、200 px 命中。源图主轨迹 61 帧通过。 |
| `cargo check --locked --offline -q -p me-player --message-format=short` | 0 | 连续报告入口类型检查通过。 |
| `cargo test --locked --offline -q -p me-asset animated_tile`；`cargo test --locked --offline -q -p me-cli --test tile_cook` | 0 / 0 | 4 项资产测试、1 项 Cook 集成测试通过。 |
| `me-cli.exe cook <隔离工程>` | 0 / 0 / 1 | 正常、缺帧、缺基底。缺帧 4 条去重告警，删除的可选切片使受影响图集走源图。保留图集作者文件。插入无关错误切片 #777 的对照用 `cargo run --locked --offline -q -p me-cli -- cook <对照工程>` 退出 1，继续阻断。 |
| `python -B scripts/verify-animated-tiles.py --fixture-only`；`python -B scripts/verify-animated-tiles.py --self-test` | 0 / 0 | 九对夹具，61 步正例，14 个反例均被拒绝。冷抓缺帧告警按请求刻度实际命中的 Tile／帧索引核对。 |
| `python -B scripts/check-arch.py`；`npm run check:asset-meta`；`git diff --cached --check` | 0 / 0 / 0 | 资产侧车无错误。架构检查 17 条软告警，含现有 `sprite_atlas.rs` 增至 613 行。 |

Editor F00 上传 10 块，其中 AnimLayer 8 块。AnimLayer 在 F05／F10／F30 上传 3／6／4 块。主轨迹中屏外 `(20,0)` 零逐格求值、构建和上传，入屏即追帧，静态 `(1,0)` 在 F01～F60 零重传。碰撞与阴影重建均为 0，首次入碰撞在 F01，额外接触事件为 0，箱体最大 Y 偏移为 `0.00002146 m`。见 [逐项结果](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_75a6d39a/editor-final/editor-cases.json) 和 [逐帧上传](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_75a6d39a/editor-final/frames.json)。

## Tile Palette 静态保存副本交接（`subtask_080853c1`）

基于 `aa7a412`。在 `crates/me-editor/src/headless_canvas/tilemap/widgets.rs` 中，TP-02 先把指针移进 Sprite Editor 属性区，经 Editor 滚轮分发使创建按钮进入裁剪区，再检查按钮全框和中心命中并点击。保留原有 Tile 创建、重名、搜索、缩略图和 Ping 断言。

已在共享 target 上用 `cargo build --locked --offline -p me-editor --bin me-editor --message-format=short` 构建 Debug Editor，退出 0。运行 `--nographics --verify-tilemap-editor`，TP-01～TP-12 全过，覆盖画笔、撤销重做、保存重开及 Play／Stop 重绑。冻结 Player 以 `--frames 0` 和 `--frames 60` 对同一保存副本执行 `--headless-capture`，各退出 0。320×180 的 57,600 个 RGBA 像素零差异，两帧的 10 个颜色点全部匹配。实际命令、场景与侧车指纹见[定向回执](../tmp/docs-artifacts/testing-batches/tilemap-grid/subtask-080853c1/run-02/receipt.json)。

旧静态运行矩阵 `scripts/verify-tilemap.py --skip-targeted-tests` 退出 0，PL-01～PL-07 与 REG-01 全过。覆盖图集采样、整数像素相机、缺 Tile／切片／页、GUID 资产迁移，以及 Canvas 和旧 3D 场景回归。ARC-01 和 GPU-01 留批次定向测试。本条随矩形动画瓦片母任务计数。[矩阵退出码及日志索引](../tmp/docs-artifacts/testing-batches/tilemap-grid/subtask-080853c1/handover.json)

## 矩形动画瓦片逐帧对账与旧静态回归（`task_d9e2285b`）

- 基于 `aa7a412` 汇合 `2f49541` 和 `79cafd7`。`scripts/verify-animated-tiles.py` 接收冻结发行端平铺 `frames.json` 和原分层格式。两种报告共用独立逐步真值，检查帧序、块坐标、每层精确上传字节、单块预算及 RGBA。
- 用合入版正式入口 `python -B scripts/verify-animated-tiles.py --editor-report <冻结 Editor frames.json> --player-report <冻结 Player frames.json> --evidence-root <输出>` 校验首轮 F00～F60，退出 0。61 对帧的上传集合与字节吻合，逐图最大通道差 0。缺步、错块、32769 B 超预算、冷抓冒充连续报告、单通道差 1 五例分别退出 1。分层格式自测退出 0，原有 14 个反例均被拒绝。首轮 124 份输入指纹保持一致。[逐项命令与退出码](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_d9e2285b/commands.json)
- `crates/me-editor/src/headless_canvas/tilemap/widgets.rs` 在 TP-02 先向 Sprite Editor 属性区分发真实滚轮事件，再检查按钮完整进入裁剪区和中心命中。滚动把按钮从 y=526 移到 y=415，属性区裁剪范围为 y=306～472。
- 合入树使用经指纹核对的 `f9d83cf` Debug Editor 复跑 `--nographics --verify-tilemap-editor <out>`，TP-01～12 全过，退出 0。按网格规格 §6.2 完成画笔事务和保存重开后，将该 Main 场景副本直接交冻结 `aa7a412` Player，用 `--frames 0` 和 `--frames 60` 分别抓帧，均退出 0。320×180 全图 57,600 个像素零差异，每帧 10 个颜色点均匹配，场景和侧车指纹与 Player 启动前一致。[复跑命令与保存副本](../tmp/docs-artifacts/testing-batches/tilemap-grid/task_d9e2285b/replay/receipt.json)
- PL-01～07 与 REG-01 复用上述已核验的静态矩阵，合入树的 Editor 编译输入和静态驱动与该实测一致。候选与回执交 `task_b6654b4e` 更新冻结 Release 验收。[集成回执](../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_d9e2285b/receipt.json)

### task_b6654b4e · 矩形动画瓦片固定 Release 双端验收

**失败。** 固定源码 `aa7a4125e30cf88afc8a8ee5d69f911fe6fdbc66`，源码树 `a7b9d469603a7a5905b4f57298b8003a586e10c0`，夹具树 `546635189dd02321be51478a0432383709b2529b`。构建前后工作树干净。核对已有五份 Release 清单均无同源码候选，使用 Rust/Cargo 1.100.1、Windows x64 MSVC、Release、锁定依赖与共享 `target/` 一次构建 Editor／Player／CLI。

| 程序 | 冻结路径 | SHA-256 | `--engine-info` 退出码 |
| --- | --- | --- | ---: |
| Editor | `target/animated-tiles-release-aa7a412/bin/me-editor.exe` | `04cbe7bea02896fde1ebf01e3cd2f36d8c6eae23b332c81d05c8e4fc22091ed3` | 0 |
| Player | `target/animated-tiles-release-aa7a412/bin/me-player.exe` | `819b41399bc3b7af11d3c7fbf2e14c54fb3bc570ece72156b527232b99673bdd` | 0 |
| Cli | `target/animated-tiles-release-aa7a412/bin/me-cli.exe` | `910208a6c43e321e358006f848f165ada406ff505f07680eefd9b259f1eef65a` | 0 |

| 用例 | 结论 | 离屏覆盖 |
| --- | --- | --- |
| AT-01 | 通过 | 架构、九对资产和侧车、控件命中与样式 |
| AT-02 | 通过 | 创建入口 |
| AT-03 | 通过 | 帧表编辑 |
| AT-04 | 通过 | Inspector 播停与相位预览 |
| AT-05 | 通过 | Palette 混排、筛选与角标 |
| AT-06 | 失败 | 播放联动与旧静态瓦片 |
| AT-07 | 通过 | 跨块画笔预览 |
| AT-08 | 通过 | 保存重开、资产与场景撤销 |
| AT-09 | 失败 | 连续帧像素与上传集合 |
| AT-10 | 通过 | 缺帧、缺基底与重绑 |
| AT-11 | 首轮跳过，定向补验通过 | 图集烘焙、重烘焙、缺页回源和资产守恒 |
| AT-12 | 通过 | 三档离屏布局与 200 px 窄栏 |

F00～F60 双端全帧 RGBA 零差异 61/61，上传块坐标与字节对齐 61/61，图集三路双端四检查点 ≤1 LSB 为 24/24。逐步记录、图集页指纹、命令与每项诊断见 `receipt.json`。
离屏设备记录为 `Animated Tiles Editor GPU AMD Radeon RX 6800 XT / Vulkan`。
`atlas` 实测 8/8，最大通道差 `0 LSB`。
`rebake` 实测 8/8，最大通道差 `0 LSB`。
`fallback` 实测 8/8，最大通道差 `0 LSB`。
F00 全图上传 10 块，F05／F10／F30 AnimLayer 分别上传 3／6／4 块。静态块后续零上传，屏外块全程剔除，入屏帧及重复运行在 Editor 离屏检查通过。
散图实测 61 步，碰撞重建 0、阴影重建 0、额外接触 0，CrateBox 最大 Y 偏差 `2.145767212e-05`，碰撞句柄及阴影轮廓保持等值。
缺帧实测 61 步，碰撞重建 0、阴影重建 0、额外接触 0，CrateBox 最大 Y 偏差 `2.145767212e-05`，碰撞句柄及阴影轮廓保持等值。
- `legacy-static` 失败。legacy-editor: exit 1, see legacy-editor.log
- `dual-source` 失败。editor: expected continuous report
- AT-06 旧 Editor `--verify-tilemap-editor` 的 TP-02 命中实际得到 `game_view`，期望 `SpriteSliceCreateTileBtn`。旁系冻结 Editor `4eff489` 使用相同的 `assets/tilemap-grid` 夹具复现该断言，退出 101。旧 Player 静态像素另行补查。
- AT-09 原驱动期望顶层 `mode`／`host` 和逐层记录，冻结产物实际输出 `frames[].uploads[{layer,coord,bytes}]`。保留原始帧报告与退出 1，独立直接读取平铺记录并逐步与真值核对。两端色度探针符合真值 61/61。
- 定向补验 `legacy-player-static` 失败。legacy static pixel probes
- 定向补验 `atlas` 通过。four both-host checkpoints; maximum RGBA delta 0
- 定向补验 `fallback` 通过。four both-host checkpoints; maximum RGBA delta 0
- 定向补验 `rebake` 通过。four both-host checkpoints; maximum RGBA delta 0
- 定向补验 `author-assets` 通过。18 byte-identical author files
- 旧 Player 隔离工程的 `Main` 与 `Pixel` 各自 F00／F60 全帧差都是 `0／0 LSB`。静态色度探针分别差 3／0 个，两次 `Pixel` 进程均退出 0。`Main` 的三处探针在 y=94 期望红色，原始场景行实为黑色。原驱动的旧 Editor 按钮命中门禁仍失败。
冻结 CLI 的正常／缺帧／缺基底 Cook 退出 `0／0／1`，回执见 `cook-faults/summary.json`。

实测命令在隔离源码树执行。证据根为 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/`。

| 命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short -v` | 0 | `source-inputs.json`、`release-build.log`、`candidate.json` |
| `crew-build -- python -B <证据根>/run-driver.py <隔离源码树> <证据根> matrix` | 1 | 调用原 `scripts/verify-animated-tiles.py`，原始 argv 与退出码见 `matrix-commands.json`，逐项见 `matrix\acceptance-f91ec99d2df6\summary.json` |
| `python -B <证据根>/run-driver.py <隔离源码树> <证据根> self-test` | 0 | `self-test-commands.json` 与 14 个反例 |
| `cargo test --locked -p me-asset -p me-ecs -p me-scene -p me-render -p me-editor -p me-player --message-format=short -- --test-threads=1` | 0 | `cross-package.log`，485 通过、0 失败、2 忽略 |
| `cargo test --locked -p me-cli --test tile_cook --message-format=short -- --test-threads=1` | 0 | `cli-test.log`，1 通过、0 失败、0 忽略 |
| `crew-build -- python -B <证据根>/cook-faults.py <隔离源码树> <证据根>` | 0 | `cook-faults/summary.json` |
| `crew-build -- python -B <证据根>/complete-matrix.py <隔离源码树> <证据根>` | 1 | `followup/summary.json`、旧静态 Player 和图集补验 |
| `<4eff489 Editor> --nographics --verify-tilemap-editor <证据根>/legacy-reference-output` | 101 | `legacy-reference-command.json`、`legacy-reference.log` |
| `python -B <证据根>/summarize.py <隔离源码树> <证据根>` | 1 | `receipt.json` 与独立复算 |

总回执 SHA-256 `9ce0ce29906b91d2157807538dc641200e932537703498633540d32be85233d7`。原始夹具在 `assets/tilemap-animated-tiles/`，隔离工程在 `matrix\acceptance-f91ec99d2df6\editor\project`（相对于证据根）。
DESK-AT-01～04 尚未放行。


### task_b6654b4e · AT-06 与 AT-09 Release 返工复验

**AT-01～12 12/12 通过。** 修正提交 `e44e3e4a1d5c4351804757afb4e14e52d3525f2e` 与远端核对一致。相对 `aa7a412` 仅 `crates/me-editor/src/headless_canvas/tilemap/widgets.rs`、`scripts/verify-animated-tiles.py` 和台账变化。源码、夹具、锁文件、工具链和目标已核对。只重建 Windows x64 MSVC Release Editor，沿用原 Player、CLI 和已通过证据。原驱动退出 1 的回执与指纹保留。

| 程序 | 源码 | 冻结路径 | SHA-256 | `--engine-info` 退出码 |
| --- | --- | --- | --- | ---: |
| Editor | `e44e3e4` | `target/animated-tiles-release-e44e3e4/bin/me-editor.exe` | `ea4a3dac7a2e06edf6b2b5817d3e3e025d59e63061b7f17e3e31c80a4cef7dbe` | 0 |
| Player | `aa7a412` | `target/animated-tiles-release-aa7a412/bin/me-player.exe` | `819b41399bc3b7af11d3c7fbf2e14c54fb3bc570ece72156b527232b99673bdd` | 0 |
| Cli | `aa7a412` | `target/animated-tiles-release-aa7a412/bin/me-cli.exe` | `910208a6c43e321e358006f848f165ada406ff505f07680eefd9b259f1eef65a` | 0 |

| 用例 | 结论 | 验证依据 |
| --- | --- | --- |
| AT-01 | 通过 | 沿用首轮实测。架构、资产侧车、命中与样式 |
| AT-02 | 通过 | 沿用首轮实测。创建入口 |
| AT-03 | 通过 | 沿用首轮实测。帧表编辑 |
| AT-04 | 通过 | 沿用首轮实测。Inspector 播停与相位预览 |
| AT-05 | 通过 | 沿用首轮实测。Palette 混排与筛选 |
| AT-06 | 通过 | 本轮复验。旧静态 TP-01～12 与保存副本 F00／F60 |
| AT-07 | 通过 | 沿用首轮实测。画笔预览 |
| AT-08 | 通过 | 沿用首轮实测。保存重开与双轨撤销 |
| AT-09 | 通过 | 本轮复验。F00～F60 正式像素和上传对账 |
| AT-10 | 通过 | 沿用首轮实测。缺帧、缺基底与重绑 |
| AT-11 | 通过 | 沿用首轮实测。图集、重烘焙、缺页回源与资产守恒 |
| AT-12 | 通过 | 沿用首轮实测。三档布局及 200 px 窄栏 |

AT-06 新 Editor 的 TP-01～12 通过 12/12，退出 `0`。滚轮把 TP-02 创建按钮从 Y=526 移至 415，TP-02 点击通过。原 Player 的保存副本 F00／F60 目标为 320×180，实测最大 RGBA 通道差 `0`，变化像素 `0`。逐点和保存副本指纹见 `at06-receipt.json`。
AT-09 复核 124 份首轮原始报告和帧指纹。修正驱动直接比较留存的 61 帧，RGBA 最大差 `0`，各步上传坐标和字节与真值相同。F00 全图 10 块，F05／F10／F30 AnimLayer 为 3／6／4。静态块后续零上传，屏外块全程剔除。
沿用图集初烘、重烘、缺页回源 24/24，最大差 0 LSB。缺帧、缺基底和碰撞／阴影稳定性回执沿用。CrateBox 最大 Y 偏差 `0.00002146`，额外接触为 0。首轮跨包及 CLI 486 项通过、2 忽略，本轮范围为两项返工门禁。

证据根为 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/retest-e44e3e4/`。命令在隔离源码树执行。

| 命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `cargo build --locked --release -p me-editor --message-format=short -v` | 0 | `source-inputs.json`、`release-build.log`、`candidate.json` |
| `<新 Editor> --nographics --verify-tilemap-editor <隔离输出>` | 0 | `at06/legacy-editor.log`、`at06/editor/ue/input.tsv` |
| `<原 Player> --project <隔离输出>/project --scene assets/tilemap-grid/scenes/Main.mscene.ron --width 320 --height 180 --frames 0 --headless-capture <F00.png>` | 0 | `at06-receipt.json` |
| `<原 Player> --project <隔离输出>/project --scene assets/tilemap-grid/scenes/Main.mscene.ron --width 320 --height 180 --frames 60 --headless-capture <F60.png>` | 0 | `at06-receipt.json` |
| `python -B scripts/verify-animated-tiles.py --repo <隔离源码树> --evidence-root <证据根>/at09 --editor-report <首轮 Editor frames.json> --player-report <首轮 Player frames.json>` | 0 | `at09/acceptance-cc20f3a6bd31/summary.json` |
| `python -B scripts/verify-animated-tiles.py --repo <隔离源码树> --evidence-root <证据根>/self-test --self-test` | 0 | `self-test/acceptance-c1fbfea6494b/summary.json` |

完整回执 SHA-256 `74667984f63efca299bac96a07e6576f33e822a456af46361dd07e544f095975`。首轮退出 1 的矩阵回执保留于上一节。
`task_11c9133c` 从本单复用冻结 Editor 和 `native-fixture/meproject.ron`，执行 DESK-AT-01～04。

## WAV／OGG 资产准入与有界 Cook（`subtask_3fdf553e`）

- `crates/me-asset/src/{meta,audio_index,server}.rs` 与 `crates/me-asset/src/cooker/audio{.rs,/}` 接入版本 2 侧车、音频准入、三种驻留载荷、MECOOK02 和按 GUID 挂载。开发及短音频发布包使用 `Library/Cache/audio-index/<guid>.key` 指向内容分片，长流发布包使用 `Library/AudioStreams/<guid>.mcook`。双端可将返回的 `header`、`path` 和 `payload_offset` 传给 `AudioFileClip::new`。载荷保留原始 Ogg 字节，页长、包长和起始头范围与 `cd22abe` 播放器限额对齐。
- 本次执行 `cargo test --locked --offline -q -p me-asset --lib cooker::audio::tests -- --nocapture`，10 项通过、0 失败。AI-01～11 覆盖四种 WAV、单流 Vorbis、非法输入零产物、首次默认、GUID 和侧车逐字节保留、混缩、偏移 44 对齐与 GUID 挂载。原创 64 秒 Ogg 的 3,072,000 帧生成 64 个定位项，峰值为 -2.7845 dBFS。挂载读取 1,668 字节信封与音频头，读取载荷为 0 字节，载荷大小为 214,812 字节。本地回执位于 `tmp/docs-artifacts/testing-batches/audio-asset-subtask-3fdf553e/receipt.ron`。
- 待 `task_9665605b` 接通 CLI、Editor 和 Player，随后按固定候选批次验证实际分块播放、场景切换释放句柄、Windows 发布目录和 AUD-01～12。单包定向结果覆盖资产层。

## WAV／OGG 场景作者归档与换场清理（`subtask_4fa0a9fe`）

- 范围为 `crates/me-scene` 的音频作者镜像、归档、事务和快照。基线 `746624d` 写 `MSCENE24`，本单冻结原布局并写 `MSCENE25`。联合合入时核对实际主线的 schema `N`，保留所有已发布读档映射，冻结当时的 `N` 布局后用 `N+1` 写入音频字段；历史音频 RON 夹具需标记最终音频版本。
- 单包指令为 `cargo check --locked -p me-scene --message-format=short` 与 `cargo test --locked -q -p me-scene audio_scene_authoring_and_restore_contract -- --nocapture`。覆盖 MSCENE22 Canvas、MSCENE23 粒子、MSCENE24 相机旧档，RON／二进制的作者值与缺失 GUID 保留，撤销重做、Stop 快照、离屏换场同调用栈释放旧语音和文件句柄。需在音频导入及 `cd22abe` 接入后执行。Editor／Player 保存入口、Play 会话与实际平台导入矩阵由集成批次对账。

- 本单离屏验证中，检查和定向测试均退出 `0`，1 通过、0 失败。真实 `cd22abe` 运行时与导入候选在验证树合跑，导入候选需 OGG 校验 trait 导入和可变切片重借用。切场景前后语音／流槽／文件句柄为 `3/2/2 → 0/0/0`，调用返回后立即删除了实际流文件。[单包回执](../tmp/docs-artifacts/testing-batches/audio-streaming/subtask_4fa0a9fe/me-scene-audio-test.log)

## WAV／OGG · Player 会话与定步报告（`subtask_6287d5a2`）

- Player 实现位于 `crates/me-player/src/{main.rs,args.rs,audio_session.rs,audio_report.rs,audio_report/}`，复用 `cd22abe` 的共享引擎、`a2cc083` 的 backing 定位和 `7c4baf2` 的归档。启动读取 GUID 对应的缓存分片或发布长流，开发缺缓存时复用 Cook。换场、Stop、基准重播和进程退出释放当前会话。锁文件同步实际依赖。
- 无头入口为 `me-player --nographics --project <工程或发布目录> --audio-report <报告.json>`，兼容 `a7b97d2` 的 `ME_AUDIO_UE_REPORT`。使用 48 kHz Mock 与固定步。长流只挂 Horizon，Pulse 另用生产播放请求录制。路径、读量、容量、句柄和 RMS 取自实时引擎。覆盖与删除只在隔离副本内执行。
- `cargo test --offline -q -p me-player --bin me-player audio_report_ -- --nocapture --test-threads=1` 退出 0，3 通过、0 失败。两种布局的 S0～S5 和 Step 实测一致。S2 游标 480,000 且读取 111,819 B 不变，Step 到 480,800，S3 到 576,800。S4 一圈后归到 144,000，单流峰值 524,288 B。Stop／Switch 返回时语音、流槽、句柄为 0／0／0，立即独占覆写并删除 backing，下一步无重开。WAV 76,800 输出帧后回环 3 次、游标 4,800，静态缓存 192,000 B。
- 定向夹具在隔离副本把 `a7b97d2` 的 v19 场景标记改为当前音频 schema。开发版使用原 Switch，发布布局使用启动场景的二进制归档、GUID 长流和短音频缓存，缺少发布 Switch 时通过同一换场路径加载空场景文档。源文件及原夹具保留。回执位于 `tmp/docs-artifacts/testing-batches/audio-streaming/subtask-6287d5a2/`，包含定向探针和两份报告。
- 正式候选由 `task_9665605b` 合入后交 `task_2593f37f` 固定 Release 双端和 Windows 发布包复验。集成时同步夹具场景版本，再用同一报告协议对账。本项随音频母任务汇总。

## WAV／OGG 流式音频集成 · task_9665605b

以 `0dbc649` 的 Player 会话为基础，保留 `493ca7c` 对 `cd22abe` 的等价移植、`a2cc083` 的导入和 `7c4baf2` 的归档。合入 CLI `a524fd6`、Editor `0413755` 和夹具／驱动 `a16a120`。MSCENE24 基线上新增 MSCENE25，夹具源保留原字节，实际挂载使用隔离副本迁移。

- `crates/me-asset/src/cooker/audio/` 和 `crates/me-cli/src/audio_assets/` 接通准入、侧车、MECOOK02 和按 GUID 暂存的 Windows 载荷。开发缓存与包内共用头部及 backing 区间。
- `crates/me-audio/src/{residency,streaming,voice}.rs` 记录实际文件读取区间与故障淡出帧。读取追踪仅在验收入口启用，生产音频继续走有界流槽。数据以读取前的位置记录并与实际字节计数互核。
- `crates/me-scene/src/{format,hierarchy}.rs` 和 `crates/me-editor/src/{editor_audio_host,headless_audio_ue}.rs` 接通快照、撤销、监听器排序、真实控件及 48 kHz Mock 证据。数值栏提交后可继续使用场景撤销。
- `crates/me-player/src/audio_report.rs` 和 `scripts/verify-audio-streaming.py` 共用 schema 2 报告合同。Horizon／Pulse 隔离运行，从真实 Kira 数据核对 S0～S5、短 WAV 以及 Stop／换场清理。
- Editor 的相同目标 Seek 在一次拖拽内只提交一次。Stop 重置游标与循环计数。换场探针同时启动流式 Horizon 与静态 Pulse，独立核对语音、流槽、文件句柄和活动静态 PCM。

| 定向命令 | 退出码 | 判定 |
| --- | ---: | --- |
| `cargo test --locked --offline -q -p me-asset cooker::audio::tests -- --test-threads=1` | 0 | 10 通过，含四种 WAV、OGG、侧车往返及非法输入零新增产物。 |
| `cargo test --locked --offline -q -p me-audio --lib -- --test-threads=1` | 0 | 13 通过，覆盖实际有界读取、8 槽 4 MiB 池、循环、停播清理和设备降级。 |
| `cargo test --locked --offline -q -p me-scene --lib audio -- --nocapture --test-threads=1` | 0 | 1 个定向用例通过。MSCENE22～24 见证、MSCENE25 往返、同值事务与撤销验证。换场声源／流／句柄 `3/2/2 → 0/0/0`。 |
| `cargo check --locked --offline -q -p me-cli --message-format=short` 与 `cargo test --locked --offline -q -p me-cli --test audio_cook -- --test-threads=1` | 0 / 0 | CLI 联编与 3 个 Cook、Windows 暂存及非法输入用例通过。 |
| `cargo check --locked --offline -q -p me-player --message-format=short` | 0 | Player 播控与报告入口联编通过。 |
| `python -B scripts/verify-audio-streaming.py --fixture-only` 与 `--self-test` | 0 / 0 | 四对资产完整，固定样本覆盖 AUD-01～12 和 24 个拒绝分支。 |
| `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-audio-streaming-editor "$e/editor-verified"` | 0 | 离屏控件 AUD-01～12，12 通过、0 失败。 |
| `cargo run --locked --offline -q -p me-player --bin me-player -- --nographics --project "$e/player-projects/$profile" --scene assets/audio-streaming-mvp/scenes/Main.mscene.ron --width 320 --height 180 --audio-report "$e/player-$profile.json"` | 0 / 0 | 在两个隔离工程分别设置 `ME_AUDIO_UE_PROFILE=Horizon` 与 `Pulse`，报告均通过。 |
| `python -B "$e/compare-debug.py" editor-verified` | 0 | 严格判据 24 通过、0 失败，含双端 WAV／OGG Kira PCM RMS 对账。 |
| `python -B scripts/check-arch.py`；`npm run check:asset-meta`；`git diff --cached --check` | 0 / 0 / 0 | 架构门禁通过，17 条既有软告警。暂存资产检查和差异检查通过。 |

`$e` 是 `tmp/docs-artifacts/testing-batches/audio-streaming/task_9665605b`。双端 Horizon 在 S0／S1 累计读取 78,145／111,819 B，S2 维持 111,819 B，Step 至 480,800 帧，S4 回绕一次至 144,000 帧，S5 语音、流槽和文件句柄同栈归零。Editor 切场景时语音／流槽／文件句柄由 2／1／1 归零，活动静态 PCM 由 192,000 B 归零，原 backing 当栈可覆写和删除。[回执与指纹](../tmp/docs-artifacts/testing-batches/audio-streaming/task_9665605b/receipt.json)

候选交 `task_2593f37f` 固定 Release Editor／Player／CLI，再运行 `crew-build -- python -B scripts/verify-audio-streaming.py --candidate <完整提交> --bin-dir <固定程序目录> --legacy-bin-dir <v02～v24 原始档案目录>`。该批次需验证三程序构建身份、正式 Windows 发布包与 AUD-11 全量旧二进制矩阵。本轮 Editor 已跑旧 RON v2～24、旧二进制 v8 和当前 MSCENE25 往返，场景单测另覆盖 MSCENE22～24。原生控件走查及物理设备听测、热拔插分别交 `task_b5dee2bf` 和 `task_5f9e0128`。


### task_2593f37f · WAV／OGG 固定 Release 双端与 Windows 发布包验收

**通过。** 源码 `72379da0d700584688f285141c4794478a23fc94`，Git 树 `2b46a1c0b72392479fe1108929dc6976b9c7ab29`，隔离源码树构建前后均干净。已有 Release 清单源码均不匹配。使用 Rust／Cargo 1.100.1、Windows x64 MSVC、Release、锁定依赖和共享 `target/` 构建，`MENGINE_BUILD_ID` 为完整提交号。前一启动尝试因缺该参数已取消，留存 `superseded-build.log` 与其输入。

| 程序 | 冻结路径 | SHA-256 | `--engine-info` 退出码 |
| --- | --- | --- | ---: |
| Editor | `target/audio-streaming-release-72379da/bin/me-editor.exe` | `9d6d94ded9944aa2db3b8b167da6ff8666f36fe833839a0223f8b5c57dc8462b` | 0 |
| Player | `target/audio-streaming-release-72379da/bin/me-player.exe` | `0dc29af5b6879520cfe476c677ad0b016b35c3379b60e841a9c2b95b3a48329d` | 0 |
| Cli | `target/audio-streaming-release-72379da/bin/me-cli.exe` | `45bf91cdb50749ff502efc1254e0cda785e7b42fb71df7b5658d3a07a172764a` | 0 |

| 用例 | 结论 | 实测范围 |
| --- | --- | --- |
| AUD-01 | 通过 | 非法导入拒绝、零残留 |
| AUD-02 | 通过 | Importer 侧车与 Force Mono |
| AUD-03 | 通过 | 预览、拖拽定位及文件解锁 |
| AUD-04 | 通过 | 组件事务与撤销 |
| AUD-05 | 通过 | 作者态边界和非法区间回退 |
| AUD-06 | 通过 | 短 WAV 解码、驻留与循环 |
| AUD-07 | 通过 | 长 OGG 固定步、热切换及会话还原 |
| AUD-08 | 通过 | 四总线和游戏静音 |
| AUD-09 | 通过 | 监听器仲裁 |
| AUD-10 | 通过 | 缺失引用、损坏淡出、场景切换及文件释放 |
| AUD-11 | 通过 | 双端与 Windows 发布包、历史归档、无设备回退 |
| AUD-12 | 通过 | 三档布局与窄栏几何 |

历史二进制实读 23/23，缺口 0。`archive-inputs.json` 按 v02～v24 记录候选树的原件路径、历史提交、字节数与 SHA-256。`legacy-bin/` 用原始字节，无重写。当前归档见 `release/editor/` 中的 MSCENE25 实际保存文件。
`editor` 短 WAV 缓存净增 `192,000 B`，循环 `3` 次、游标 `4,800`，PCM 帧数 `76,800`。
`player-pulse` 短 WAV 缓存净增 `192,000 B`，循环 `3` 次、游标 `4,800`，PCM 帧数 `76,800`。

| Horizon 宿主 | 挂载读取 | S0／S1／S2 读取 B | S4 游标／循环 | 峰值预留 B | S5 实际背板改写并删除 |
| --- | ---: | --- | --- | ---: | --- |
| editor | 0 | 78145／111819／111819 | 144000／1 | 524288 | 通过 |
| player-horizon | 0 | 78145／111819／111819 | 144000／1 | 524288 | 通过 |
| packaged-player | 0 | 78145／111819／111819 | 144000／1 | 524288 | 通过 |

单路真实 OGG 保留内存与分块读取探针 `..ogg_actual_heap=444847 startup_reads=78145 playing_reads=111819`。
八路真实 OGG 定向测试 `ogg_eight_heap=3553648 reserved=4194304 handles=8 start=625160 playing=894552 payload=214812`，使用隔离检出中的临时测试代码。冻结程序产自干净源码。
场景切换前后语音、流槽、实际文件句柄、活动静态 PCM 由 `2／1／1／192000` 降至 `0／0／0／0`。同栈独占打开、覆盖和删除背板文件成功。
Editor 对开发 Player Horizon／Windows 包 Horizon／Player Pulse 的最高声道 RMS 差 `0.0／0.0／0.0`。
无设备打开注入回落至 `48000 Hz`，产生 `1` 条告警。运行丢失注入的游标 `576000` 切换后仍为 `576000`，下一固定步到 `576800`，循环计数不变。
正式 Windows 包的实际流载荷 `Library/AudioStreams/a4675a86-7d3e-50d3-937d-601531010002.mcook`，`216480 B`，SHA-256 `b14d576d465e413b0e8697141545bf8f74cc80f7d211649f571733495a0a4f09`。发布包清单和 GUID 载荷副本保存在 `package-evidence/`。发布包使用同指纹 Player，清单验证源 WAV／OGG 未打入。

证据根为 `tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/`。命令在隔离源码树执行。

| 命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `$env:MENGINE_BUILD_ID = (git rev-parse HEAD)` 后执行 `cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short -v` | 0 | `source-inputs.json`、`candidate.json`、`release-build.log` |
| `crew-build -- python -B <证据根>/run-driver.py <隔离源码树> <证据根> release` | 0 | `release-command.json`、`release/report.json`（子进程 argv、退出码和环境）、`driver.log` |
| `python -B <证据根>/index-archives.py <隔离源码树> <证据根>` | 0 | `archive-inputs.json`、`legacy-bin/` |
| `python -B <证据根>/run-driver.py <隔离源码树> <证据根> self-test` | 0 | `self-test/report.json`，24 个反例 |
| `python -B scripts/check-arch.py`、`npm.cmd run check:asset-meta` | 0／0 | `architecture.log`、`asset-meta.log` |
| `cargo test --locked -q -p me-asset cooker::audio::tests -- --test-threads=1` | 0 | `test-asset.log`，10 通过、0 失败 |
| `cargo test --locked -q -p me-audio --lib -- --nocapture --test-threads=1` | 0 | `test-audio.log`，13 通过、0 失败 |
| `cargo test --locked -q -p me-scene --lib audio -- --nocapture --test-threads=1` | 0 | `test-scene.log`，1 通过、0 失败 |
| `cargo test --locked -q -p me-cli --test audio_cook -- --test-threads=1` | 0 | `test-cli.log`，3 通过、0 失败 |
| `cargo test --locked -q -p me-player audio_report -- --test-threads=1` | 0 | `test-player.log`，2 通过、0 失败 |
| `cargo test --locked -q -p me-audio --lib qa_original_ogg_eight_live_backings_under_pool_budget -- --nocapture --test-threads=1` | 0 | `eight-ogg.log`、`eight-ogg-command.json` |
| `<Editor> --nographics --project <证据根>/native-fixture --scene assets/audio-streaming-mvp/scenes/Main.mscene.ron` | 0 | `native-fixture-smoke.json` |


完整回执 SHA-256 `233f3e827001c48958ad511142b153d5bc70bbc88f2cee35160cb9bfd2866dc1`。保留原始夹具的 `native-fixture/` 可作为下游工程。
`task_b5dee2bf` 与 `task_5f9e0128` 从本单复用冻结 Editor／Player 和夹具，执行原生交互、实听与物理设备热拔插。此次为后台离屏和注入验证。

## Canvas 字体帧内布局与输入共享（`subtask_1dd49fce`）

代码位于 `crates/me-ui-bridge/`。桥接以 `CanvasFontAssets` 发布字体索引及工程设置，`CanvasFrame` 固定目录纪元和节点局部栈。Fitter、绘制和输入使用同一个排版引擎。宿主在帧首以 Canvas 图集发布，使用 `shape_command_text`、`missing_font_assets`、`missing_glyphs` 和 `input_state` 读取证据。项目字体在缩放视口按逻辑单位排版，再将几何映射到绘制目标。

定向检查使用 `cargo check --locked --offline -p me-ui-bridge --message-format=short`，以及 `cargo test --locked --offline -q -p me-ui-bridge --lib -- canvas_font canvas_controls_text canvas_controls_password canvas_content_fit_tests`。组合依赖为字体资源 `41cece8`、场景字段 `42c61b7` 与排版 `ff303aa`。 锁定依赖类型检查与 12 项定向测试均退出 0。架构检查退出 0，软限行数告警与基线均为 17 项。[命令、退出码及日志指纹](../tmp/docs-artifacts/subtask-1dd49fce/receipt.json)

宿主需在布局前安装同一字体发布资源，并将辅助 Scene 绘制接到 `emit_command_text`。待集成批次验证 Editor／Player 双端像素、诊断对账和旧场景截图。重点检查热发布是否早于所有 Canvas 文本提交，以及多个视口是否使用当帧目录纪元。本条随 Canvas 项目字体母任务计数。

## Canvas 字体 Editor 导入、字体栈与热发布（`subtask_3bb8a532`）

- 以共享候选 `4161924` 为验证基线。Editor 复用 `FontAssetIndex`、`ProjectFontSettings`、`CanvasComponentEdit::Text` 和 `CanvasFontAssets`。代码位于 `crates/me-editor/src/{font_importer,font_settings_ui,font_watcher,inspector_font_ui,headless_font_assets}.rs` 及其子模块，现有 Inspector、模态窗和合成器转发到这些入口。`controls.rs` 行数净增 0。
- Font Importer 使用真实 TTC 验证字面 0→1、GUID 不变及失败 Apply 侧车字节一致。工程配置撤销与场景历史独立，首次写盘后撤销恢复无文件。局部主槽和回退调序经单笔事务，原值重选保持空脏标。200 px 的 Importer 与 UiText 控件共 18 个中心命中，横向溢出 0 px。880×640 下 16 项满栈滚动行程为 527 px，滚到底仍能命中系统回退开关。
- 共用字体快照在 Scene／Game 前发布。真实 GPU 离屏见证在半写期保留相同 RGBA 和光标，发布帧两视图读取纪元 2，拟合宽 48.00→74.00 px，光标 x 129.00→154.60 px，584 个像素变化。重复输入保持纪元，Editor 外壳图集代际稳定。样张使用单字面独立图集。样张与拾取器均通过原生 IME 事件路由回放，覆盖预编辑和中文提交。缺字卡按当前字面链筛选，局部回退改动后排除历史链诊断。
- 定向命令为 `me-editor --nographics --verify-canvas-font-assets <out>`、`cargo test --locked --offline -p me-editor --bin me-editor --config profile.dev.package.me-base.debug=1 --message-format=short -q font_ -- --nocapture` 与 `python -B scripts/check-arch.py`。实际退出码和离屏回执位于 `tmp/docs-artifacts/testing-batches/canvas-font-assets/subtask_3bb8a532/`。
- 固定 FA-01～08、双端 Release 和 Windows／Web 独立包对账由 `task_4bbc6c87` 验收，原生操作由 `task_fdf19896` 复用同一候选。本条随 Canvas 字体母任务计数。

## Canvas 项目字体共享回退与编辑入口（`task_94a94082`）

集成基线为 `746624d`。以 Editor 候选 `5cd4169` 为第一父提交，保留其已合入的字体资产 `41cece8`、逐簇排版 `ff303aa`、场景归档 `42c61b7`、桥接 `1e28827` 和 Player `9863273`，合入 CLI `8cfadab`。

- `crates/me-asset/src/{font,font_index}.rs` 和 `crates/me-project/src/font_settings.rs` 提供保 GUID 的字面选择、索引冲突诊断和工程字体配置。场景与 Prefab 经 `crates/me-scene/src/format/` 和 Canvas 事务保存，新增 `MSCENE25`，保留 `MSCENE22～24` 读取见证。
- `crates/me-ui/src/{canvas_font,font_fallback}.rs` 和 `crates/me-ui-bridge/src/canvas_font.rs` 共享逐字素簇回退、主字面基线、缺字几何和帧内目录。Scene、Game 与 Player 以同一布局入口供 Fitter、绘制和编辑。Editor 在帧首处理热重导入和工程设置变更。
- `crates/me-editor/src/{canvas_scene_camera,canvas_clip_ghost}.rs` 将相机平面和遮罩外文字绘制接到帧快照。离屏热发布探针使用 Scene 和 Game 的生产绘制命令，对比发布前后两视图的文字 RGBA。
- `crates/me-editor/src/{font_importer,font_watcher,font_settings_ui,inspector_font_ui,headless_font_assets}.rs` 接通导入、工程字体栈、局部事务和离屏验证。`crates/me-player/src/canvas_events.rs` 新增默认空值的 `text_metrics`、`font_diagnostics`、`input_state` 检查字段，兼容原回放。
- `crates/me-cli/src/{font_pack,build_cmd,export}.rs` 共用字体引用闭包，复制 Windows 载荷，登记 WebGPU 的 `required`、`vfs`、字节数及 BLAKE3。Windows 与 WebGPU 的最终启动验证跟随固定候选。当前仓库 Web 导出入口只生成启动壳，首帧 Canvas/VFS 运行见证依赖实际 Web 运行器。

离屏入口 `me-editor --project <隔离工程> --nographics --verify-canvas-font-assets <out>` 读取工程启动场景，并生成 `game-1280x720.png` 和 `game-1024x768.png`。Player 使用已有 `--canvas-event-script` 与 `--headless-capture` 消费 FA 回放。正式批次待 `task_47d99a79` 提供 FA 夹具与度量真值，由 `task_4bbc6c87` 按系统规格 §4.3.2～4.4 固定 Release Editor／Player／CLI，核对 FA-01～08、旧场景像素和独立包。Importer 与字体栈原生走查交 `task_fdf19896`。

本次 Editor 离屏运行退出 `0`，实测 TTC 字面 0→1 保持 GUID，失败 Apply 保留原侧车字节。200 px 两面板共 18 个中心命中，横向溢出 0 px。半写期 RGBA 保持一致，正式发布当帧拟合宽度 48→74 px、光标 x 129→154.60 px、文字 RGBA 变化 528 像素。Scene 与 Game 在发布前后两点分别逐字节相等。隔离冒烟工程产生的两档 Game PNG 通过 IHDR 尺寸核对。[候选定向回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_94a94082/receipt.json)

| 定向范围 | 判定 |
| --- | --- |
| `cargo test --locked --offline -q -p me-asset --lib font` 与 `-p me-project --lib font_settings` | 4＋2 通过，退出 0。覆盖 GUID、冲突、VFS 索引和四态工程配置。 |
| `cargo test --locked --offline -q -p me-scene --lib format::font_tests`，以及 `-p me-ui --lib canvas_font`、`-p me-ui-bridge --lib canvas_font` | 4＋4＋2 通过，退出 0。覆盖旧档、Prefab、整簇回退、基线、缺字编辑几何和帧内发布。 |
| `cargo test --locked --offline -q -p me-editor --bin me-editor --config profile.dev.package.me-base.debug=1 font_ -- --nocapture` | 3 通过，退出 0。 |
| `cargo test --locked --offline -q -p me-player --bin me-player canvas_events::tests -- --test-threads=1` | 首轮退出 101，命中缺少字体类型的旧共享缓存。刷新工作树源码时间戳后原命令 6 通过，退出 0。 |
| `cargo test --locked --offline -q -p me-cli --test font_pack -- --nocapture` | 2 通过，退出 0。Windows／WebGPU 的四类引用闭包、载荷指纹及拒绝时输出守恒通过。 |
| `python -B scripts/check-arch.py`、`npm run check:asset-meta` 和暂存差异检查 | 均退出 0。架构检查有 17 条既有软告警。 |

## Canvas 字体几何夹具与 FA-07 宽体（`subtask_3d281ac9`）

- 在 `crates/me-asset/src/font_fixture_builder.rs` 增加显式调用的 Rust 生成入口，`font_fixture_builder/geometry.rs` 写入确定性 SFNT／TTC 和整数轮廓。基线四个字体、固定侧车及 CC0-1.0／MIT 双许可位于 `assets/canvas-font-assets/assets/Fonts/`。
- 设置 `ME_CANVAS_FONT_FIXTURE_OUTPUT` 为新的空目录，再运行 `cargo test --locked -q -p me-asset font_fixture_builder::generate_canvas_font_fixtures -- --exact --ignored --nocapture`。默认 `baseline` 生成四套字体。设置 `ME_CANVAS_FONT_FIXTURE_VARIANT=wide` 仅生成同名 `MeTestLatin.ttf`；热重导入仅替换隔离项目的字体文件并保留项目副本侧车。
- 单包验证逐文件对账独立输出的 SHA-256，解析两个 TTC 字面、固定 GUID／默认字面、嵌入标志、完整字符覆盖、轮廓绕向与推进。FA 场景装配、热重导入的双端同帧发布和打包归入 Canvas 字体集成批次。

- 本次 `cargo check --locked -p me-asset --message-format=short`、`font_fixture_builder::font_import_summary_and_ordered_failures` 定向测试、四次生成和 `npm run check:asset-meta` 均退出 `0`。基线两次的九个文件及宽体两次的单个文件逐项同 SHA-256。最大字体 TTC 为 11,712 B，默认字面 1。FA-07 隔离替换保留原侧车，FA-01 宽度 100→130 px，FA-03 宽体断行推进为 85／60／30 px。[命令和指纹回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/subtask_3d281ac9/commands.json)

## Canvas 字体几何与闭包夹具（`task_9f8c1edc`）

- 以 `15de481` 为基线汇合 `0271542` 与 `fa9f73d`，主夹具字体位于 `assets/canvas-font-assets/assets/Fonts/`。合入树用 Rust 入口分别生成两批基线和两批 FA-07 宽体，四次退出 0。独立解析检查退出 0，核对基线四文件五字面、9 个发布文件和宽体的逐字节一致性、固定 GUID、轮廓和推进、`fsType=0` 及 TTC 0 窄／1 宽。宽体隔离替换保留侧车，基线指纹一致。[生成命令](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_9f8c1edc/generator-commands.json) · [生成指纹](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_9f8c1edc/font-sha256.json)
- `assets/canvas-font-assets-closure/font-closure.json` 逐文件标明工程默认与回退、非激活实体 41、仅 Prefab 实体 99、游离字体及两端纳入预期。复用已核对指纹的集成 Debug CLI，在隔离副本实跑 Cook、Windows Build 与 WebGPU Build，均退出 0。两端各纳入 4 对字体及侧车（字体 57,568 B）和一份配置，游离字体与侧车均排除。侧车检查退出 0。[闭包实测回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_9f8c1edc/closure-check.json)
- 候选交 `task_dfdcaa33` 汇合 FA 场景与度量真值，正式双端固定 Release 与包验收由 `task_4bbc6c87` 执行。[集成回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_9f8c1edc/receipt.json)

## Canvas 字体 FA 场景、双档真值与隔离变异（`task_dfdcaa33`）

- 以 `a87c24d` 汇合场景 `848e8a6`、回放真值 `9a65a51` 和变异工具 `5a16955`。`assets/canvas-font-assets/` 提供主场景、项目字体栈、固定实体绑定、1280×720／1024×768 回放及 FA-01～08 独立真值。逐文件 SHA-256 核对 21 项通过，涵盖字体、许可、侧车、主场景和回放。复用同输入的三次 Debug Player 回放与 3 项 RON 契约检查，均退出 0。
- 运行 `python -B <前置回执目录>/derive_truth.py assets/canvas-font-assets/scripts/fa_truth.json`，33 个几何探针及折行真值通过，退出 0。定宽 85 px 下标准体首选 150×50，宽体首选 180×75。FA-05b 焦点态像素取字形内部，失焦后复核规范探针，避免光标覆盖。
- 运行 `python -B scripts/prepare-canvas-font-mutations.py --wide-font <前置宽体>/MeTestLatin.ttf`，真实夹具七个隔离状态生成成功，退出 0。基线、FA-04 调序还原、FA-06 字体恢复三者指纹相同，FA-07 只替换字体并保留 Latin GUID 与侧车字节。`python -B scripts/test-canvas-font-mutations.py` 退出 0，固定样本退出 0，七个非法输入各退出 1。`npm run check:asset-meta`、`git diff --cached --check` 均退出 0。
- 交 `task_47d99a79` 复核夹具。由 `task_4bbc6c87` 固定 Release 后验证字面切换、撤销、缺失恢复、热重导入发布帧和 FA-08 双端像素与独立包。当前风险集中在这些运行时状态转换。[命令、退出码和指纹](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_dfdcaa33/receipt.json)

## Canvas 字体候选的旧 Editor 复合抓帧（`subtask_13aea16e`）

- 在 `0a0a2c7` 应用与旧基线 `746624d` 相同的捕获修正。旧 `--verify-canvas-editor` 夹具以日志序号和稳定根路径、耗时占位值构建 UI 树。保留真实编辑器日志、状态变化、旧夹具断言和 1600×900 全窗口合成。
- `python -B scripts/verify-canvas-editor-legacy.py --baseline <旧端两次目录> --candidate <候选两次目录> --report <新回执>` 核对 16 个完整 RGBA 帧，包含原失败的 00、05、10～15。两端各自复抓和两轮跨版本均以最大通道差 `0` 为门槛。旧冻结四轮复算退出 `1`，8 组失败与原指纹一致；修正后的首轮跨版本 16／16 达到 `0`。完整复抓结论、原图指纹和命令保存在回执中。[定向复抓与逐组回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/subtask_13aea16e/commands.json)

## Canvas 字体正式夹具动态取证（`subtask_d1c19e82`）

- 基于 `0a0a2c7`，在 `crates/me-editor/src/headless_font_assets.rs` 与 `headless_font_assets/formal{.rs,/truth.rs}` 增加显式 `--fa-dynamics` 模式。按 `assets/canvas-font-assets/scripts/fa_truth.json`，在独立工程副本回放生产 Importer、字体帧首发布、Inspector 事务和 Game 输入。原工程与宽体输入指纹保持一致。
- 定向命令为 `cargo run --locked --offline -p me-editor --bin me-editor --config profile.dev.package.me-base.debug=1 --message-format=short -q -- --nographics --verify-canvas-font-assets <out> --fa-dynamics --project assets/canvas-font-assets --wide-font <已签收宽体>/MeTestLatin.ttf`。最终退出 0，1280×720／1024×768 共 10 项通过，采集 34 帧、核对 86 个像素。架构检查和暂存差异检查退出 0。
- 两档均实测 TTC 字面 1→0 保持 GUID，首帧 130→100 px。调序增加一笔事务，一次 Undo 恢复 40 px 和基线像素。输入由 `A龘B` 改为 `AB`，退格后光标索引为 1，Stop 恢复原文本、字体链、作者历史、脏标和基线像素。移除／恢复 Latin 帧的纪元为 2／3，宽体替换首帧 150×50→180×75，半写与重复写入保持纪元、图集和像素。
- 固定 Release 双端、旧档和独立包回归由 `task_4bbc6c87` 验收。本条随 Canvas 字体母任务计数。[命令、退出码与报告指纹](../tmp/docs-artifacts/testing-batches/canvas-font-assets/subtask_d1c19e82/receipt.json)

## Canvas 旧 Editor 复合帧与正式字体取证汇合（`task_07beb6da`）

- 以 `0a0a2c7` 汇合 `462fb9f` 与 `e6a6a9b`。旧基线使用 `origin/codex/subtask-13aea16e-legacy` 的 `613c6a3`。`headless_canvas{.rs,/legacy_composite.rs}` 在构建取证树时固定 Play／载入耗时、Console 时间和两种机器路径，保留完整 1600×900 RGBA 复合帧及事件语义。用 `scripts/verify-canvas-editor-legacy.py` 重算原冻结 PNG，原始八组失败，退出 1。修正后的两次自复抓与两次跨版本共 64 项比较全部零差，退出 0。
- `headless_font_assets{.rs,/formal.rs,/formal/truth.rs}` 对正式 FA 场景执行生产发布和事务。两档均记录 TTC Face 1→0 的首发布帧（130→100 px）、调序一笔事务和单步 Undo（40→50→40 px）、`A龘B` 退格后索引 1 与 Stop 恢复、Latin 移除／恢复帧（纪元 2／3），以及宽体首发布帧（150×50→180×75）。半写和重复通知保持像素与纪元。`docs/designs/canvas-font-assets.md` 的 FA-07 宽度已同步为批准的 180 px。
- 集成 Debug Editor 单包构建退出 0，验证程序使用 16 MiB Windows 主线程栈。复跑 `--nographics --verify-canvas-editor <out>` 和 `--nographics --verify-canvas-font-assets <out> --fa-dynamics --project assets/canvas-font-assets --wide-font <已签收宽体>`。原夹具和引用闭包未改动。候选交 `task_4bbc6c87` 固定同源 Release 复跑两条入口及受影响回归。[命令、退出码与指纹](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_07beb6da/receipt.json)
### Canvas 项目字体 Release、双端与独立包验收（task_4bbc6c87）

- 签收含实现与夹具的干净候选 `0a0a2c7c670d8d5e90d8d95d6f2d7340b31484b7`，祖先 `15de481`、远端和 `task_47d99a79` 夹具回执 SHA-256 已核对。通过共享 `target/` 执行 `cargo build --locked --release -p me-editor -p me-player -p me-cli --message-format=short`，构建和三端 `--engine-info` 均退出 `0`。Windows x64 产物在 `target/canvas-font-release-0a0a2c7/bin`，Editor SHA-256 `5ef60a6cb4b6d25206487a1f2e9bfa3ae806fe86fe8b3f670c6a2d115a789f1a`，Player `22d2412f3118bc8a5956f7c8c88d478b19fe5fc11c0c4683cc76ef17f97fc17c`，CLI `0275d49e9539221819b2907b4fac297dd90104c7c00723f0b7554b9f0a11bbb9`。
- FA-01～07 固定状态实测通过。两档各 9 项 RON 真值通过，FA-05 六步 Player 输入回放通过，六种变异各两档共 12 对 Editor／Player 全帧零差。85 px 约束下，FA-03 首选 150×50，FA-07 宽体按获批真值为 180×75。失效序列中的隔离缺失状态实测顺延，恢复副本复测通过。通用 Editor 无头输入、导入与发布探针退出 `0`，含真实半写延期及同帧 epoch、布局、光标与像素更新。正式 Main 场景的动态首发布帧、FA-04 调序后的实际 Undo、FA-05 的 Editor Stop 回放仍缺直接取证。
- FA-08 Windows 独立包的两档均从空 CWD 正常启动，各 9 项通过，与 Editor Game RGBA 最大差均为 `0`。包内 Player 与冻结文件 SHA-256 相同，四字体／五字面及侧车、工程设置均匹配。主夹具及独立闭包的 Windows／WebGPU 清单通过。同一冻结 CLI 的隔离闭包补验退出 `0`，覆盖工程设置、非激活记录 41、Prefab 独占记录 99 和游离字体排除。限制嵌入和缺失资产在两目标均准确退出 `1`（`FontEmbeddingRestricted`、`FileMissing`），无半成品。Web 包实际缺少 `pkg/me_web_player_bg.wasm`，首帧 VFS 未验证。
- 旧档读取与写盘定向检查通过。跨包 21 项通过，生成器 1 项按标记忽略，沿用夹具签收。架构和侧车检查通过。与干净的功能前 `746624d` 同工具链 Release 基线对账，Player 旧两场景两档共 4 对帧零差。Editor／Player 合计 31 对中 23 对零差，旧 Editor MVP 8 对复合抓帧超差，最大 215 LSB。相同程序自比也出现差异，重复检查 8 项仍超差，当前证据尚不能归因于字体渲染。旧档源目录指纹完整且无自动字体设置文件。FA-08 总体未放行。
- 实际命令、源码与产物指纹、退出码、FA 逐项结果和独立重算在 `tmp/docs-artifacts/testing-batches/canvas-font-assets/task_4bbc6c87/release-0a0a2c7/`。汇总 `receipt.json` SHA-256 `7c63616a5435d11a864c702e2287f22761e0b65349aad0a699e81f334c5f9a1e`。保留 QA 首次真值引用处理、闭包工作目录和参数错误的退出 `1` 记录，闭包隔离补跑通过。保留跨包初次共享缓存失效退出 `101`，刷新隔离树已变更源码的时间戳后相同测试通过。保持 `task_fdf19896` 的放行条件。

### Canvas 字体旧 Editor 与正式动态证据复验（task_4bbc6c87）

- 从干净的修正候选 `ef9ce8a6b7a50d8bf3d7c576b5ebe0e70244adda` 与配套旧基线 `613c6a333a1b78c6f2a00c22fa2d991698e116e5`，分别使用共享 `target/` 执行 `cargo build --locked --release -p me-editor --message-format=short`。两次构建与两个 `--engine-info` 均退出 `0`。冻结 Editor 为 `target/canvas-font-editor-release-ef9ce8a/bin/me-editor.exe`，SHA-256 `6137aa608709c9f96fa68e0aba26e54267a8a1af17676d8f79ce688d19835cb8`。旧基线目录为 `target/canvas-font-editor-release-613c6a3/bin`，Editor SHA-256 `68b889c853a3365a19f8fa3672daa6427ec81349a3e097204d6e610492067447`。
- 在 AMD Radeon RX 6800 XT／Vulkan 上，各候选两次执行 `crew-build -- <冻结 Editor> --nographics --verify-canvas-editor <输出>`。四次均退出 `0`，每次 16 帧。实际 `scripts/verify-canvas-editor-legacy.py` 对账退出 `0`，1600×900 RGBA 的 16 组、64 次复抓或跨基线比较全部 0 LSB，每组四帧 PNG SHA-256 相同。保留原八组超差、最大 215 LSB 和退出 `1` 回执。
- 修正 Editor 的 `--nographics --verify-canvas-font-assets <输出> --fa-dynamics --project assets/canvas-font-assets --wide-font <已签收的宽体>` 退出 `0`，独立校验也退出 `0`。两档共 10 例、34 帧、86 个像素探针通过。FA-02 TTC 首发布帧、FA-04 调序与 Undo、FA-05 输入与 Stop、FA-06 失效顺延和恢复、FA-07 半写延期及 150×50 到 180×75 的首发布帧均按真值通过，源工程指纹一致。
- Player、CLI、共享渲染、夹具与锁文件未变，构建工具链和配置与 `0a0a2c7` 匹配。复算原冻结程序和 469 份留档，复用已签收的固定状态、两档 Windows 独立包、旧档、字体闭包、打包负例和 WebGPU 清单。证据根 `tmp/docs-artifacts/testing-batches/canvas-font-assets/task_4bbc6c87/retest-ef9ce8a/` 记录实际命令、各退出码和指纹。汇总退出 `0`，`receipt.json` SHA-256 `23130b5913ac00da3ad533d396f9858d1ed08789f002fbac208b88c44220779c`。
- 桌面修正门禁已通过。已查到 Web 启动和挂载组件提交、Debug 原始 WASM 及合成驱动回执，生产导出包的实际 Web Canvas 帧 0 报告和 PNG 尚缺。FA-08 Web 首帧结论未验证，`task_fdf19896` 整体移交条件仍待 `task_8c24640e` 的生产证据。

### FA-08 生产 Web 首帧补验签收（task_4bbc6c87）

接续 `e5008f6` 桌面门禁，签收 `task_8c24640e` 的同源 Release WebGPU 候选 `85ae498` 以及已推送台账 `c370012`。生产无头 Edge 两档帧 0 和四项故障注入均通过，浏览器驱动退出 `0`。四字体／侧车／设置的 BLAKE3 与 `0a0a2c7` 原清单一致。独立 Windows WGP-05 四组和受影响 PBR 五组均 0 LSB。回执 `tmp/docs-artifacts/testing-batches/webgpu-player/task_8c24640e/receipt.json` SHA-256 `c60b85cdf51fd521886d05d1fe203bc68f38be30fc34c0e6bad1e150ca230adb`。

FA-08 Web 首帧门禁结案，`task_fdf19896` 复用原签收桌面 Editor `target/canvas-font-editor-release-ef9ce8a/bin/me-editor.exe`，已复算 SHA-256 `6137aa608709c9f96fa68e0aba26e54267a8a1af17676d8f79ce688d19835cb8`。

### Canvas 字体 FA-01～08 整单复审（task_4bbc6c87）

复核 `0a0a2c7` 固定状态及 Windows 包、`ef9ce8a` 桌面动态与旧像素修正、`85ae498` 生产 Web 首帧。核对三条源码树、构建配置、冻结产物和留存证据。原八组旧 Editor 超差及退出 `1` 证据保留。整单复审退出 `0`，逐项行文本、度量、矩形、诊断、动态发布帧和浏览器两档帧 0／四项故障收录于 `tmp/docs-artifacts/testing-batches/canvas-font-assets/task_4bbc6c87/final-review/receipt.json`，SHA-256 `6503f2b0008a39ff146d5523301e0a5ee9dba01efa542cc38186958735369400`。

FA-01～08 放行。原生走查 `task_fdf19896` 复用 `target/canvas-font-editor-release-ef9ce8a/bin/me-editor.exe`，SHA-256 `6137aa608709c9f96fa68e0aba26e54267a8a1af17676d8f79ce688d19835cb8`，本轮复算一致，`--engine-info` 退出 `0`。
### WebGPU Player Canvas 字体首帧驱动（task_142115e6）

- `scripts/verify-webgpu-font-first-frame.py` 复用 `0a0a2c7` 的 `assets/canvas-font-assets/scripts/fa_truth.json`，锁定其 SHA-256 `1c6e1dc9bbe0c93dcd05e5f23a3132ee8ed2a01cebe47732a7cf404b85048193`。从本地 HTTP 启动无头 Chromium，采集 `frames=0`、DPR=1 的 1280×720 和 1024×768 PNG 和回执。两档各对账八个首帧节点，包括行文本、行宽、行高、首选尺寸、实际矩形、字面顺序、逐点 RGBA 和缺字诊断。生产端在同一 `Ready` 回执的 `canvas_font_first_frame` 提供挂载、快照、帧顺序和实际字体 epoch，具体字段见脚本文件头。
- 每个用例运行于独立包副本和浏览器配置。缺失字体、侧车、清单列出的工程设置文件，以及等长篡改分别核对失败代码、路径、阶段和零已渲染帧。验证启动属性、事件、控制台和覆盖层的一致性，保留包、WASM、脚本、PNG 和回执指纹。超时、缺项或真值不符均退出非零。
- 复现命令示例为 `python -B scripts/verify-webgpu-font-first-frame.py --bundle <导出目录> --candidate <候选提交> --build-receipt <构建回执> --out tmp/docs-artifacts/testing-batches/webgpu-player-build/<独立运行目录>`。Python 3.13、无头 Edge 158.0.4370.45 的合成包自测退出 `0`，两档首帧和四个故障注入均符合预期。行宽、首选尺寸、矩形、像素、缺项、次序、超时及缺 WASM 八个外层反例均退出 `1`。源包指纹一致且隔离目录自动清理。
- 自测回执 `tmp/docs-artifacts/testing-batches/webgpu-player-build/task_142115e6/final/selftest-receipt.json`，SHA-256 `8193b6945bbd376cb9009e234ab44bf49d26ea5cb5f6e2290830cd1be0d492d8`。早期 CDP 事件监听及证据路径自测失败日志均保留。合成包验证驱动门禁，实际 WebGPU 渲染、BLAKE3 校验与 VFS 首帧由 `task_8c24640e` 在生产候选上执行。

## WebGPU CLI 生产导出与浏览器宿主（`subtask_b27c9742`）

- 范围包括 `crates/me-cli/src/{web_build,web_cook,web_manifest,toolchain_check,package_output}.rs`、`crates/me-cli/src/web_host/`、FontPack 与 Sprite 入口，以及 `crates/me-asset/src/sprite_atlas.rs` 的 Web 缓存接线。原生和 Web 图集复用布局与校验，Web Sprite 使用 `Library/WebCache` 和未压缩 RGBA8 容器。
- `cargo check -p me-cli --tests --locked --message-format=short` 和两个宿主脚本的 `node --check` 均退出 0。CLI 定向检查的缺失 `--out`、输出在工程内、构建配置冲突各退出 2，`--scene ../bad.mscene.ron` 退出 3。以生产运行时集成副本设置 `ME_ENGINE_ROOT` 和锁定的 `ME_WASM_BINDGEN_BIN`，执行 `crew-build -- cargo run --locked -q -p me-cli -- build <FA 工程隔离副本> --target web-wasm --debug --out <site>`，退出 0。清单核对退出 0，真实 JS 106,856 B、Wasm 70,634,346 B，启动归档与侧车和 9 个字体闭包文件均为必需 VFS。清单 SHA-256 为 `538eadece8c7b36c1e0d25b9bb20783d131049cd62f210db3a8a76bcdd88a289`。[导出与清单回执](../tmp/docs-artifacts/testing-batches/subtask-b27c9742/manifest-check.log)
- 使用相同 Debug 导出命令验证隔离的 `assets/canvas-2d-mvp`，退出 0。四张可达 Sprite 逐一核对 `MECOOK2R`、`required=true` 与 `vfs=true`，工程写入 `Library/WebCache`，原生缓存目录未生成。[Sprite 缓存回执](../tmp/docs-artifacts/testing-batches/subtask-b27c9742/sprite-cache.log)
- 无头 Edge 访问同一真实包。字体缺件和已有其他文件暂存后缺侧车都收到 `AssetMissing`，等长翻转字节收到 `AssetIntegrityMismatch`，三组均零呈现帧。完整包到达 `first_frame`，Dawn 拒绝 `crates/me-render/src/shaders/shadow.wgsl:62` 的非一致控制流采样，回执为 `DeviceRequestFailed`、零呈现帧，生产浏览器验证退出 1。复现为 `node <回执目录>/host-smoke.mjs <回执目录> <site>`，前置集成包含 `0d3266c`、`1bbf039`、`a35432e`、`ea796db`。宿主协议的替身检查四组通过，退出 0。[生产浏览器回执](../tmp/docs-artifacts/testing-batches/subtask-b27c9742/browser-production.log)
- 正式批次待渲染侧修复后重测生产 Ready、固定 Release 包及两档字体度量。脚本预链接采用浏览器原生模块和 import-map integrity 保留相对路径与循环依赖。已有 Web 输出使用同卷整目录移交和失败回滚，替换有短暂的目录切换间隔。

## WebGPU Player 生产 WASM 启动与 Canvas 字体挂载（`task_6b7f1768`）

- 以 `0a0a2c7` 汇合 WASM/VFS `0d3266c`、GPU 与回读 `1bbf039`、场景与字体 `05008d0`、原子挂载 `8726da6`、浏览器启动 `ea796db` 和 CLI 导出 `96de634`。`crates/me-web-player/src/{bundle,runner}` 在全部必需资源通过字节数与 BLAKE3 校验后发布共享 `MemoryMount`。场景和 Canvas 字体快照从该挂载读取。设备验证、首帧提交和呈现完成后，宿主发布 Ready 及只读度量，固定步可离屏回读 PNG。
- Dawn 先后拒绝阴影裁切、PBR 阴影比较和后处理的非一致控制流纹理采样。`crates/me-render/src/shaders/` 将裁切 UV 导数移到分支前，并把单 mip 的阴影、SSAO 和 FXAA 分支采样固定到第 0 层。无头 Edge WGSL 编译 9/9 通过。保留完整包的两阶段失败和原始导出失败回执。
- 设置 `ME_ENGINE_ROOT` 为候选源码根，`ME_WASM_BINDGEN_BIN` 为 `wasm-bindgen 0.2.130`，通过 `crew-build` 运行 `cargo run --locked --offline -q -p me-cli -- build <FA 工程副本> --target web-wasm --debug --out <site>`。生产导出与清单核对退出 0。绑定 JS 106,856 B、WASM 70,702,635 B。启动归档和侧车、四对字体及侧车、字体设置均列为必需 VFS 条目。
- 复用 `a157a25` 的 `scripts/verify-webgpu-font-first-frame.py` 对该生产包运行无头 Edge。1280×720 和 1024×768 均呈现 1 帧并发布 Ready，挂载、快照、帧顺序为 1→2→3，当前快照和绘制字体纪元均为 1。每档 8 组节点度量与 20 个像素探针通过。缺字体、缺侧车、缺设置及等长篡改均在 0 帧阻断，驱动退出 0。辅助 HTTP 注入已暂存其他文件后返回侧车 404，仍以 AssetMissing 阻断，四组生产探针退出 0。[首帧与资源故障回执](../tmp/docs-artifacts/testing-batches/webgpu-player/task_6b7f1768/fa-wgsl/receipt.json)
- WASM 类型检查、WebBundle 10 项单测、CLI 测试目标类型检查、宿主语法、架构及差异检查均退出 0。CLI 本机快检首轮因共享缓存读到旧的 `me-base` 元数据退出 101，受管队列内刷新本树入口时间戳后通过。正式批次由 `task_8c24640e` 从新候选冻结 Release，复跑浏览器正式矩阵并覆盖原生 Windows 构建回归。共享着色器兼容性修正纳入该回归。[复现、指纹与退出码](../tmp/docs-artifacts/testing-batches/webgpu-player/task_6b7f1768/receipt.json)

### WebGPU Player 生产 Release 首帧验收（task_8c24640e）

- 干净候选 `85ae49869add58875a5d196baf064d80f948d7fc` 已核对远端。共享着色器和 CLI 导出有变，使用共享 `target/` 执行 `cargo build --locked --offline --release -p me-cli -p me-player --message-format=short`，构建与两端 `--engine-info` 均退出 `0`。冻结目录为 `target/webgpu-release-85ae498/bin`，CLI SHA-256 `20daff4d0734964324d2abdabcd0005d883e4e7ab5698b5b7625d5b60e2f5e5a`，Player SHA-256 `f3b7eec4a52aca443abc597c15cd04bce15711b8a6cc66cba67c40b10e06b6e0`。保留并复算生产 Debug 回执及既有失败证据。
- 用同源冻结 CLI 执行 `crew-build -- <CLI> build <FA 隔离副本> --target web-wasm --release --out <fa-site>` 退出 `0`。实际内层 `cargo build -p me-web-player --lib --target wasm32-unknown-unknown --locked --message-format=short -q --release`，绑定工具 `wasm-bindgen 0.2.130`。正式包位于 `target/webgpu-release-85ae498/fa-site/`。绑定 `pkg/me_web_player_bg.wasm` 13,456,098 B、SHA-256 `34f4270d0cd4cfc9de7a4f2d067904e72a66b08b7bb57bfc4ee390f810c7e11e`，`pkg/me_web_player.js` 94,092 B、SHA-256 `d1365ae425c1221547c9698202444a38900b2527750c2f358d14dd3b6cd8c93f`。四字体、侧车和设置的 BLAKE3 清单与 `0a0a2c7` 受签收清单一致。
- 按 `a157a25` 驱动在本地 HTTP、无头 Edg 158.0.4370.45 / BrowserWebGpu 实测，驱动退出 `0`。浏览器报告 `is_fallback_adapter=false`，名称和描述为空，原始设备能力完整保留。1280×720、1024×768 两档均为 DPR 1、frame 0、1 帧已呈现，四字体、侧车、设置挂载→字体快照→帧 0 次序为 1→2→3，实际布局 epoch=1。两档各八个 FA 节点和 20 个像素探针通过。缺字体、侧车、工程设置均报 `AssetMissing`，等长篡改报 `AssetIntegrityMismatch`。四个反例的路径、`asset_preload` 和 `rendered_frames=0` 均通过。
- WGP-05 使用新冻结同源 Windows 发布包，四组源工程对独立包的两档首帧及点击均 0 LSB，包启动于空工作目录。受共享着色器影响的五套 Windows PBR 用原 `0a0a2c7` 冻结 Player 作为同输入基线，AMD Radeon RX 6800 XT／Vulkan 下五组 1280×720 全帧零差。Windows 驱动退出 `0`。
- 回执根 `tmp/docs-artifacts/testing-batches/webgpu-player/task_8c24640e/` 保留实际命令、源码、指纹、逐项退出码及两档 PNG，独立汇总退出 `0`，`receipt.json` SHA-256 `c60b85cdf51fd521886d05d1fe203bc68f38be30fc34c0e6bad1e150ca230adb`。签收 FA-08 实际生产 Web 首帧，回填 `task_4bbc6c87`。

## Canvas 项目字体 FA 夹具与度量真值联合审查（task_47d99a79）

**验收未通过，两个交付阻塞项。** 已交叉复核两份只读子 QA 结论、工作区、Git 跟踪状态和本地历史。核对基线为 `746624d7ca717fa26368e36287b186b044d1d804`，Git 树 `0944d6e48451aac7235d0606a8352cb35eabc5b8`。依据工作区未提交的 [Canvas 字体规格](designs/canvas-font-assets.md) §4.1～4.3，SHA-256 `6ccac3d1ddcfce7aeb89ba8b02dfa85524100037eff484e23772b8a77d7445f5`。[实际命令、退出码与审查回执](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_47d99a79/review.json)

| 编号与级别 | 去重结论 | 收口判据 |
| --- | --- | --- |
| FA-QA-01 · 阻塞 | `crates/me-asset/src/font_fixture_builder.rs` 与 `assets/canvas-font-assets/` 缺件。四字体及五字面、固定 GUID 侧车、许可、宽体生成入口和独立包闭包无实物证据。 | 提交可复生成字体、许可及侧车，核对 <16 KB、字面和 fsType；为工程设置、非激活实体、仅 Prefab 引用与游离字体排除提供闭包清单。 |
| FA-QA-02 · 阻塞 | 同一主夹具缺少工程配置、场景、FA-01～08 两档事件真值、编辑输入和隔离变异脚本，归为一项待交付。 | 提交 1280×720／1024×768 的真值与输入，检查热重导入、缺字和回退用例。变异只在派生副本执行，并以基线前后指纹见证。 |

独立静态复算 85 px 折行。标准字面行宽 85／65 px，首选 150×50。宽体行宽 85／60／30 px，首选 180×75。以上为规格预期值。当前 `crates/me-player/src/canvas_events.rs` 尚无 `text_metrics`、`font_diagnostics`、`input_state` 三个 Checkpoint 字段，源码搜索无匹配退出 `1`，作为下游实跑依赖登记。字体复生成、侧车完整性、事件重放、变异隔离、闭包及双端像素均未执行。本轮仅提交审查台账，未新建子任务。

### Canvas 项目字体返工交付核对（task_47d99a79）

签收 `b432e76` 缺件审查，原回执 SHA-256 与工作区规格指纹均匹配。当前核对基线仍为 `746624d`。远端 45 个分支头均有本地提交对象，按交付路径查阅本地 Git 历史与跟踪清单均无命中。工作区中 `assets/canvas-font-assets/` 和 `crates/me-asset/src/font_fixture_builder.rs` 仍缺件，几何字体／闭包与 FA 场景／度量真值两项修正尚无可复验提交。Player Checkpoint 的三项字段查询仍无匹配，退出 `1`。[返工核对](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_47d99a79/retest-preflight.json) · [原联合审查](../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_47d99a79/review.json)

维持 FA-QA-01／02 阻塞级别。字体复生成、资产配对、两档真值和隔离变异复验本轮未执行。两项修正交付并通过上述检查后，再向 `task_4bbc6c87` 移交以汇合实现候选。本轮没有新建子任务。

### task_47d99a79 · FA-QA-01／02 补件复审

**两项缺件阻塞关闭。** 已核对远端 `0a0a2c7c670d8d5e90d8d95d6f2d7340b31484b7`，源码树 `6ba209a4d0163e9644f335598619db2e6f742f15`，隔离树无未提交变更。保留 `b432e76` 缺件回执和 `28c165d` 预检。相对 `a87c24d`，构造器、字体、侧车与许可、闭包工程及 CLI 源码字节无变化。复核并沿用已签收的复生成、配对和闭包构建证据。

| 编号 | 结论 | 核对结果 |
| --- | --- | --- |
| FA-QA-01 | 通过 | 四字体、五字面，最大 11,712 B，逐字面 `OS/2.fsType=0`，四 GUID、默认字面与 CC0-1.0／MIT 声明吻合。两次基线生成均与候选原件同 SHA-256，两次宽体文件指纹相同。闭包见证涵盖工程主槽与回退槽、非激活实体 41、仅 Prefab 引用实体 99。沿用 Cook、Windows 与 WebGPU 发布回执，Windows 和 Web 清单各纳入四对字体与侧车及一份设置，排除游离字体和侧车。 |
| FA-QA-02 | 通过 | 21 份交付输入与上游指纹一致。1280×720 和 1024×768 各 9 个 RON 检查与 JSON 真值一致。独立复算 33 个几何探针，85 px 折行的标准体行宽 85／65、首选 150×50，宽体行宽 85／60／30、首选 180×75。核对场景 GUID、九个节点 ID、输入 510→正文 511 与六帧编辑脚本。七种隔离状态的实际文件差异符合预期，基线及两份恢复件字节相等，宽体覆盖只改 Latin 字体，GUID 侧车保持原字节。 |

低优先级文档同步项。候选内 `docs/designs/canvas-font-assets.md` 的 FA-07 表仍列 185 px，采用本轮批准的 180 px 和主夹具真值 (180×75)。工作区规格已写 180 px，两个规格指纹均入回执。

证据根为 `tmp/docs-artifacts/testing-batches/canvas-font-assets/task_47d99a79/review-0a0a2c7/`。下列命令在干净候选树执行，完整绝对路径和退出码见 `commands.json` 及 `receipt.json`。

| 本轮命令 | 退出码 | 证据 |
| --- | ---: | --- |
| `python -B <真值复算脚本>/derive_truth.py assets/canvas-font-assets/scripts/fa_truth.json` | 0 | `truth.log` |
| `python -B scripts/prepare-canvas-font-mutations.py --project <主夹具> --wide-font <已签收宽体> --output <隔离输出>` | 0 | `mutations/summary.json` |
| `python -B scripts/test-canvas-font-mutations.py` | 0 | `mutation-self-test.json`，正例退出 0，越界及重解析点等七个反例各退出 1 |
| `npm.cmd run check:asset-meta` | 0 | `asset-meta.log` |
| `git diff --check a87c24d HEAD` | 0 | `diff-check.log` |
| `python -B <证据根>/cross-review.py <主仓库> <隔离源码树> <证据根>` | 0 | `receipt.json` |

初次 QA 汇总的空日志和缺省 face_index 处理已修正，原输出留在 `first-attempt/`。本轮回执 SHA-256 为 `65d410604bc4432e2ad8c82975de0708ba92a3ce9b35d822cb1ceaf3c2c20223`。将 `0a0a2c7`、原始夹具、宽体指纹和隔离变异证据交 `task_4bbc6c87`，由其汇合实现候选后验证运行时状态切换、发布帧和 FA-08 独立包。

## task_505276d7 · 第 1／2 轮签收候选集成

- 基线为 `746624d7ca717fa26368e36287b186b044d1d804`。按两轮看板、HANDOVER_MANIFEST 及各正式回执核对依赖和新增历史。Canvas 填充、2D 相机和粒子序列帧沿用基线。依序纳入 3D 物理／关节、Prefab／Apply、Sprite 法线、Frame Debugger、Hub 缓存、动画瓦片、WAV／OGG、桌面字体和 WebGPU 签收提交。
- `crates/me-scene/src/format/` 保留 MSCENE25 并行候选的严格读取与既有 MSCENE27／28 兼容。合并音频及字体属性后的归档写入 MSCENE30。Editor、Player 和 CLI 接线保留共享抓帧、场景生命周期、Cook 资产闭包及 Hub 工程锁。Web 导出保留独立缓存、原子挂载与首帧 Ready 门禁。
- 复验使用同一干净源码和共享 `target/`。设置 `MENGINE_BUILD_ID` 为完整候选 SHA，执行 `cargo build --locked --offline --release -p me-editor -p me-player -p me-cli -p me-hub --message-format=short`、`python -B scripts/check-arch.py`、`npm run check:asset-meta` 和定向无头回归。验证重点为旧归档、Editor／Player 固定步与抓帧、缓存锁、项目音频与 Canvas 字体首帧。Web 包使用同源 CLI 的 `build --target web-wasm --release` 生成，并执行 `scripts/verify-webgpu-font-first-frame.py`。
- GP-07 子修正已签收，GPU Profiler 同源 Release 双端与 Frame Debugger 交替的正式门禁仍在 `task_35205c5e` 执行。动画片段事件、Canvas 投影描边及粒子碰撞继续跟踪各自实现和验收。原生走查余项沿用各自冻结候选。
- 合并过程、依赖清单、命令、退出码、产物指纹及验证报告见 `tmp/docs-artifacts/testing-batches/integration/task_505276d7/`。

- 首轮 Release 的 2D 焦点、3D 四轨、动画瓦片和字体动态用例通过，Prefab 与音频使用各自规定的证据目录复跑通过。保留旧字体二进制读档、关节版本断言、Frame Debugger Canvas 回放和 HC-08 首次失败回执。修正冻结旧 Sprite／Light 布局、当前格式门禁、回放字形图集和 Hub 夹具场景后，重新冻结同源候选复验。

## 实时 GPU Profiler 固定 Release 采样与捕获回归（task_35205c5e）

**GP-07 两次失败，其他 GP 用例和捕获回归通过。** 从干净的 `a20f2250fdbcf4e2bdb41bc3b8b4dff2f62ceb89` 同次构建并冻结 Release Editor／Player，Git 树 `3d85be4ad8a73fa0013bcdf265b3d6a919284702`。Rust／Cargo 1.100.1，Windows x86_64 MSVC，`--locked`，Release ThinLTO／16 codegen units，使用共享 `target/`。构建及双端 `--engine-info` 退出 `0`，构建前后源码干净。复算前置 18 份证据，沿用历史 Debug 结果及 `task_9dfcc2c0` 的 Frame Debugger 对照口径，本次 Release 实跑独立取证。[构建输入](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/source-inputs.json) · [候选清单](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/candidate.json) · [前置证据核对](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/prior-evidence.json)

| 固定产物 | SHA-256 |
| --- | --- |
| `target/gpu-profiler-release-a20f225/bin/me-editor.exe` | `a34000927c646e08889a738e086915ac8da6f0e7c037fcac55f1f061fcf79d1a` |
| `target/gpu-profiler-release-a20f225/bin/me-player.exe` | `3d4a5bdd339e1f06ceb54fb0c510f9fec6effb0db1be2470dbde05679e7dc203` |

隔离工作目录 `tmp/gp-qa-3520`。实际构建、测试与驱动命令如下。驱动保存每个宿主的完整 argv、退出码和日志 SHA-256。首轮驱动退出 `1`，唯一非零子进程为 GP-07。余下 7 个离屏子进程均退出 `0`，4 组独立像素比较通过。单独复跑 GP-07 亦退出 `1`。[构建日志](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/release-build.log) · [逐命令与像素回执](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/run-receipt.json) · [GP-07 复跑 argv](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/overhead-r2-command.json)

```powershell
cargo build --locked --release -p me-editor -p me-player --message-format=short -v
cargo test --locked -p me-gpu -p me-render -p me-editor -p me-player --lib --bins --message-format=short -- timestamp gpu_profiler gpu_profile_runner args::tests frame_debugger::graph_tests --test-threads=1
python -B scripts/check-arch.py
crew-build -- python -B <证据目录>/run-fixed.py <证据目录> <隔离源码根>
crew-build -- <冻结Player> --project <隔离源码根> --scene assets/lighting-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --gpu-profile-report <证据目录>/player-overhead-r2.json --benchmark-overhead
```

### GP-UT 与运行矩阵

跨包退出 `0`，35 通过、0 失败，1 个既有 GPU smoke 保持忽略，实际离屏验证由冻结 Editor 入口完成。架构退出 `0`，17 条文件长度软告警。GP-UT-01 乱序回填及轮询上限、02 区间并集、03 迟到／中止与世代隔离、04 四槽耗尽和复用、05 回绕／异常／截断、06 分位数均通过。[跨包逐项日志](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/cross-package.log)

| 用例 | 固定 Release 实测 |
| --- | --- |
| GP-01 | 通过。Editor 180／180 就绪，180 次轮询、零等待、零槽耗尽。Player 硬件档 180 帧，179 就绪、1 收尾中止、182 次含收尾轮询，映射请求与结算数相等。 |
| GP-02 | 通过。SSAO 开启／关闭各 60 帧，关闭时两节点均剔除、零 SSAO 查询。仅雾效 8 帧均有独立 `depth_coverage_pass`，两 SSAO 节点仍剔除。 |
| GP-03 | 通过。两种窗口尺寸固定 Game 目标时 Pass 序列一致，Game 隐藏／复现及 Scene 切换世代隔离。 |
| GP-04 | 通过。暂停只收割 1 次，冻结 F399、前向 F398 和 Clear 世代 17→18 通过。同目标捕获 F453 实时写入 0，旧冻结报告及预览相同，随后恢复实时采样。 |
| GP-05 | 通过。双端硬禁用零 QuerySet／Buffer 创建、写入、解析、拷贝、映射、轮询及等待，Player 保留 180 条 CPU 样本，GPU 耗时为空。 |
| GP-06 | 通过。真实未启用 TIMESTAMP_QUERY 的注入设备降级为 AdapterFeatureMissing，零 GPU 采样交通，CPU 继续工作。Compute 缺失对照保留 Render 计时。 |
| GP-07 | 失败。两轮录制工况均出现槽耗尽丢样，详见下表。 |
| GP-08 | 通过。880×640／180 px 面板内两条 Pass 行完整，4 处中心命中及 6 个键盘操作通过。 |

实机为 AMD Radeon RX 6800 XT／Vulkan，AMD 驱动 26.11.2。启用档设备具有 TIMESTAMP_QUERY，硬禁用档没有。原 Frame Debugger Editor Canvas／PBR 两组 1298×426，以及 Player 1280×720 PBR 常规对捕获末步、常规对捕获进程常规输出，共四组最大 RGBA 通道差及变化像素均为 `0`。原捕获 RON 与 PNG 已留存。[Editor 采样明细](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/editor-hardware/summary.json) · [禁用回执](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/editor-disabled/summary.json) · [Player 冻结报告](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/player-frame-debugger/report.ron)

### GP-07 两轮证据

两轮都每工况预热 60 帧，按 A→B→C→C→B→A 交错 5 轮，每段 150 帧，A／B／C 分别实测 1500 帧。A／B 的初始化及稳态采样交通均为零，C 两轮各轮询 1500 次，稳态分配与等待均为零。复跑预热另有 1 次槽耗尽，表中只计测量段。

| 轮次 | 直接开销 P50／P95（µs） | B−A 绝对差（µs） | C−B CPU 差（µs） | 稳态槽耗尽丢样 | 退出码 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首轮 | 31.4／49.2 | 1.1 | 53.9 | 23 | 1 |
| 复跑 | 31.3／55.4 | 8.1 | 69.4 | 5 | 1 |
| §3.3 门槛 | ≤50／≤150 | ≤15 | ≤100 | 0 | 0 |

保持 GP-07 门禁失败，冻结候选及回执供修复复现，`task_87127957` 的通过后正式交接暂未执行。真实停靠与 DPI 归原生批次。自动审批拦截本单抓帧工程的递归删除，已从证据目录移至 `tmp/gpu-profiler-35205c5e-capture-scratch`，约 867 MiB，尚未删除。[首轮基准](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/player-overhead.json) · [复跑基准](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/player-overhead-r2.json) · [总回执](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_35205c5e/receipt.json)

## 动画片段事件共享运行时与原夹具（`subtask_c108cf8a`）

- 在 `59977ba` 上移植 `2b0d06e` 的 `crates/me-base/src/script_hooks.rs`、`crates/me-anim/src/anim2d/`、`crates/me-scene/src/animation_2d/`、Editor Timeline／Inspector／无头入口与原生 Player 事件入口。共享保留名覆盖基线已有的 3D 碰撞及触发器回调。场景归档文件未改动，仍为 `MSCENE30`。
- `crates/me-asset/src/animation_index.rs` 按显式挂载清单索引动画侧车，沿用 GUID 优先级和冲突诊断。浏览器使用 `AnimationAssets2D::load_from_vfs(world: &mut World, vfs: &Vfs, mounted_paths: &[String]) -> Result<Self, String>`，再通过 `sprite_references()` 预检 Timeline 和 Animator 可达片段中的未来帧。缺失片段错误留在对应引用，其他片段仍可加载。
- `assets/animation-clip-events/` 的 23 对资产与侧车逐文件一致，目录树为 `1d979cc0b57d281d87dee0c894b0d467250468db`。保留 `scripts/{animation_event_truth,verify-animation-events,run-animation-event-verification}.py` 原有离屏对账入口。
- 本次快检中，`cargo test --locked -q -p me-anim --lib anim2d` 37 项通过，`cargo test --locked -q -p me-asset --test animation_index_vfs` 1 项通过。对账器 `python -B scripts/verify-animation-events.py --self-test`、资产配对检查、架构检查和暂存差异检查均退出 0。用 `8d91477` 的脚本增量及源方法索引临时组合，`cargo check --locked -q -p me-editor --message-format=short` 与 `cargo check --locked -q -p me-player --message-format=short` 均退出 0。
- 同一临时脚本组合下，`cargo test --locked -q -p me-scene --lib animation_2d --message-format=short` 15 项通过、0 失败。覆盖 F0 发布顺序、Animator 切换与混合、暂停重播、槽位故障隔离，以及用原场景在 MemoryMount 中加载 Timeline、Animator 可达剪辑与未来帧。脚本快照树为 `4f69d2d4d2049b73b7a587f1f20cb6e0d84ab76f`，测试结束后已从工作树清除。
- 基线独立故障可用 `cargo test --locked -q -p me-asset --lib animation_index` 复现。音频测试 `crates/me-asset/src/cooker/audio/tests.rs:299` 读取私有字段 `CookCache::root`，编译报 E0616，需用现有 `root()` 访问器。动画索引的独立集成用例已通过。
- Editor 方法拾取还依赖 `RawJsSourceLoader::{event_methods,event_source_path}`。截至 `8d91477`，脚本候选已有事件派发。脚本负责人需补入 `2b0d06e` 的 `crates/me-script/src/loader.rs` 增量与 `crates/me-script/src/loader/event_methods.rs`，合并后用 `cargo check --locked -p me-editor --message-format=short` 复核。
- 待集成批次合并同批脚本、浏览器和 CLI 接线，在同一固定候选用 `crew-build -- python -B scripts/run-animation-event-verification.py --editor <Editor> --player <Player>` 执行九类场景、Edit 零副作用及 G1／G2 双端逐行对账。另验三端打包与浏览器未来帧预载，风险点是事件派发接口、场景启动顺序和构建载荷完整性。

## 动画事件生产 Web 闭包（`subtask_db32cd5f`）

- 变更位于 `crates/me-cli/src/sprite_normals/authored{.rs,/motions.rs}`、`web_build.rs` 和 `web_manifest.rs`。预检按启用场景与启动覆盖项枚举 Timeline、控制器默认状态及可达转换，按 GUID 解析当前资产路径。源 Sprite 校验切片并完整解码，发布清单核对片段、控制器、Sprite 及侧车挂载项。脚本、字体、纹理和原子发布沿用现有 Web 构建。
- 单包检查命令为 `cargo check --locked -p me-cli --message-format=short`。定向用例 `cargo test --locked -q -p me-cli --bin me-cli web_animation_closure_preflight_and_manifest -- --nocapture` 使用真实场景选择、预检、Sprite cook、脚本暂存和清单发布，正例仅替换 Wasm 绑定生成。单包检查和定向用例均退出 0。16 个原始载荷文件字节数与 BLAKE3 一致，11 个缺失、损坏和像素流截断反例均返回错误码 3，发布目录不存在。
- 待集成批次使用同源 CLI 的 `build --target web-wasm --debug` 验证实际 Wasm／JS ABI、脚本预链接和浏览器首帧。风险集中在当前集成分支与动画事件分支的解析器版本差异。[回执](../tmp/docs-artifacts/testing-batches/animation-clip-events/subtask_db32cd5f/receipt.json)

## 浏览器动画事件槽与 VFS 启动（`subtask_0452afbe`）

- 基于 `59977ba`，在 `crates/me-script/src/` 的事件入口、槽调用和两端 VM 接入 `2b0d06e` 的事件参数与事务回执。Web JS 从既有预链接命名空间获得行为模板，按实例自有属性查找事件方法，直接传递 JS 原类型并冻结事件上下文及玩家句柄。Promise 与异常按槽回滚，已提交写入对后续槽可见。
- `crates/me-web-player/src/runner{.rs,/frame.rs,/sprites.rs,/hooks.rs,/evidence.rs}` 从共享 `AnimationAssets2D::load_from_vfs` 加载运动资产与可达帧 Sprite。脚本会话建立后派发 F0，后续沿用固定步。启动回执及 `__MENGINE_ADVANCE_FRAMES__(n)` 的返回值含 `animation_events`，提供步骤、派发、提交、回滚、跳过、告警及按场景 ID 排序的文本。
- `cargo test --locked --offline -q -p me-script --lib anim_events_tests -- --nocapture` 通过 4 项。独立 `me-script` 和合并共享运行时快照的 `cargo check --locked --offline -p me-web-player --target wasm32-unknown-unknown --message-format=short` 均退出 0。Node 使用现有 JS 绑定桥调用两个真实夹具模块，核对 ForwardOnce 五笔文字写入。输入指纹和日志位于 `tmp/docs-artifacts/testing-batches/animation-clip-events/subtask_0452afbe/`。
- 待批次合并动画运行时、夹具和 Web 导出闭包，使用生产包与无头浏览器核对 ForwardOnce F0／F15／F30／F60。预期依次观察 ClipStart、ComboWeight、Banner Pulse、ClipTail，F60 累计派发与提交各 5 次、回滚为 0。验证风险集中在打包侧车与可达帧 Sprite 是否全部进入必需 VFS，及浏览器的预链接与渲染收到同一份会话状态。

## 动画片段事件 WebGPU 导出与浏览器验收驱动（subtask_2dbaca52）

- `scripts/verify-webgpu-animation-events.py` 从 `2b0d06e` 读取原资产、侧车和事件真值。每次导出用隔离项目，启用 `ForwardOnce` 和 `AnimatorSwitch`，覆盖直接剪辑与控制器可达状态闭包。独立复算清单、WASM、绑定 JS、归档及 VFS 文件的字节数与 BLAKE3，并核对素材原样打包、启动场景和延迟场景的清单标记。
- 预检矩阵包括正常包、缺剪辑、缺控制器、缺控制器可达剪辑、缺源 Sprite、Clip 头损坏、RON 语法损坏、单条坏事件、未绑定槽和有目标无脚本。缺损组要求退出 3、诊断包含目标资产且无发布目录。正常与容错组要求退出 0 且产出通过清单核对。
- `scripts/verify-webgpu-font-first-frame.py` 的无头浏览器入口提供导航前和 Ready 后回调。验收在原接收模块及固定更新回调取实参和只读文本状态，通过 `__MENGINE_ADVANCE_FRAMES__` 在同一会话检查 F0、F1、F15、F30、F60 等边界。F61 读取尾点提交后的文本并检查无额外回调。正式批次重点关注 Web 脚本派发、F0 首事件和 F15 同刻度两次提交。
- 安装 Python `blake3` 后，从已集成源码运行 `python -B scripts/verify-webgpu-animation-events.py --cli <同源冻结CLI> --engine-root <集成源码目录> --candidate <完整SHA>`。驱动在内部用 `crew-build` 调生产导出，默认 Release，按需传 `--browser` 和 `--out`。清单、命令、退出码、浏览器原始观测和摘要默认留在 `tmp/docs-artifacts/testing-batches/animation-clip-events/webgpu/<运行ID>/`。
- 本次 Python AST 与合成驱动自测退出 0。合成清单正例通过，WASM、JS、剪辑和脚本侧车的等长改写均被拒绝。无头 Edge 执行原接收模块的合成正例通过，F15 倒序和 F60 写入未提交两例均被拒绝。复用原字体冻结包 `85ae498` 检查旧调用，Edge 到达 Ready、1 次呈现、0 固定步，退出 0。证据为 `tmp/docs-artifacts/testing-batches/animation-clip-events/subtask_2dbaca52/` 的 `selftest-confirm/receipt.json` 和 `font-helper-smoke/launch.json`。正式导出矩阵与生产 WebGPU 运行待集成候选实跑。

## v2 · Android APK 工具链、签名与发布（`subtask_c954e5bf`）

- `crates/me-cli/src/lib.rs` 和 `crates/me-cli/src/android_apk/` 提供项目级只读预检与打包接口。调用方先预检、再生成 VFS 载荷，并在打包成功后原子发布暂存目录。Cargo 继承受管共享 target 并按 ABI 三元组隔离，Gradle 源树按项目加锁。APK 通过各 ABI 的 ELF64 机器码、全部 `PT_LOAD` 的 `0x4000` 对齐、`DT_NEEDED`、签名与最终 ZIP 检查后，才写入发布暂存目录并生成 SHA-256、BLAKE3 构建标识和逐文件清单。规格见 [Android Player §1.1–1.4](designs/android-player-build.md)。
- 本机 Rust/Cargo 均为 1.100.1，复探确认 `aarch64-linux-android` 和 `x86_64-linux-android` 都有 `libcore`、`libstd`。JDK 可指向 `%USERPROFILE%/.jdks/jbr-21.0.11`（Java 21.0.11、keytool 存在）。Android Studio 登记的 SDK 为 `F:/unity_official/Client/2022.3.62f3c1/Editor/Data/PlaybackEngines/AndroidPlayer/SDK`，API 35 与 ADB 37.0.0 可用，缺 Build-Tools 35.0.0。该 SDK 可核实的完整 NDK 为 `ndk/29.0.14206865`，相邻 Unity `NDK` 为 23.1.7779620，缺锁定的 r27c（27.2.12479018）。Gradle 缓存有 8.7 与 8.11.1，缺 8.10.2。AGP 模块 8.7.2 已缓存。两个 ABI 的 Rust target 可用，完整 APK 工具链预检可通过的 ABI 为 0。
- `emulator -list-avds` 返回登记名 `Medium_Phone_API_37.0`。其 `abi.type=x86_64`，SDK 下配置指向的 `system-images/android-37.0/google_apis_playstore/x86_64/system.img` 缺失。独立执行 `adb devices -l` 和 `adb -s emulator-5554 shell getprop` 查到在线端点 `emulator-5554`，SDK 35、`sys.boot_completed=1`、ABI 列表 `x86_64,arm64-v8a,x86`、分辨率 1440×2560。其 ADB 控制台连接失败，登记 AVD 与该端点的对应关系未确认。
- `cargo test --locked -q -p me-cli --lib android_apk` 通过 6 项，覆盖 ABI 入参、Gradle 属性和应用名转义、ELF 机器码和全段对齐、动态依赖白名单、ZIP 偏移／免压缩／内容校验以及 SHA-256 标准向量。
- 离线定向夹具 `crew-build -- python tmp/docs-artifacts/subtask_c954e5bf/host_fixture.py` 使用本机 Build-Tools 36.1.0、NDK 29 和 API 35 编译 SDK Activity 与双 ABI 最小原生库，两个 ABI 各 2 个 `PT_LOAD` 均为 `0x4000`，动态依赖均为 `liblog.so,libdl.so,libc.so`，最终 `zipalign -c -P 16 -v 4` 及 10 个 STORED 条目通过。普通 `apksigner verify --verbose` 根据 APK 的 minSdk 26 只报告 V2，显式加 `--min-sdk-version 23` 验证 V1、V2 均为 true。夹具 APK 50,280 B，SHA-256 为 `ac15124d6959a5243fc65aca1e3f966ebe49d469dbca65f1f112b30c8fc256b7`。
- **待 QA `candidate-validation`。** 在同一集成候选补齐工具链后，用 `me-cli build <project> --target android-apk --out <out> --release --abi arm64-v8a,x86_64` 验证固定 Release，复核输出目录与 manifest 指纹、双 ABI ELF、ZIP 对齐及 V1/V2。再按 §4 的 `AND-01` 至 `AND-06` 以已授权设备或可启动无头 AVD 验证安装、冷启动、恢复及坏包诊断，并验证错误码 4/5 下旧发布目录完整。风险集中在集成候选的 Rust Android 链接和锁定 Gradle 环境。

## subtask_b06bdf4a · Android NativeActivity 与固定步事件

- 实测回执为 Windows Player 定向离线测试 6 通过、1 个整合后事件用例未运行，`cargo test --locked --offline -q -p me-asset --lib cooker::audio::tests` 的 11 项通过，ARM64 Debug 链接和 x86_64 类型检查退出 0。两 ABI 的运行／构建依赖树中，四组禁止依赖命中均为 0。ARM64 库位于共享 `target/aarch64-linux-android/debug/libme_android_player.so`，四个 `PT_LOAD` 段均为 `0x4000`，两个 NativeActivity 入口均已导出，SHA-256 为 `5b0b2edfca6ca7b88c041bf7b5ffbb967d93cc8416a3e20efd4eede03939de26`。
- 实现路径为 `crates/me-android-player/`。共享接线在 `crates/me-platform` 的 APK／Save VFS、`crates/me-gpu` 与 `crates/me-render` 的移动图形和表面附件、`crates/me-audio` 与 `crates/me-asset` 的 MECOOK2R 音频、`crates/me-scene` 与 `crates/me-script` 的挂载态动画和 QuickJS。启动索引对每条文件做长度及 BLAKE3 核验。场景、脚本 VM 和 GPU 设备在 Surface 释放及重建期间保留。
- Windows 离线检查使用 `cargo test --locked --offline -q -p me-android-player --lib`。覆盖索引缺失、格式错误、路径重复、场景缺失、相同长度篡改、长度不匹配和错误 Cook 魔数，以及 VFS 场景和 TypeScript 模块的 F0 初始化、固定步与脚本故障。便携音频检查使用 `cargo test --locked --offline -q -p me-asset --lib portable_audio_uses_raw_bounded_payload_for_each_load_type`。
- 两个 Android 目标均须运行 `cargo check --locked --offline -q --message-format=short -p me-android-player --target <triple>`，并用 `cargo tree --locked --offline -p me-android-player --target <triple> -e normal,build` 审计缺失 `intel_tex_2`、`zstd`、`memmap2`、`tiny_http`。适用三元组为 `aarch64-linux-android` 与 `x86_64-linux-android`。交叉编译用 NDK r27c 的 clang 加 `--target=<triple>26`，链接附加 `-Wl,-z,max-page-size=16384` 与 `-Wl,-z,common-page-size=16384`。QuickJS 0.15.0 的发行包缺少 Android 预生成绑定，Android 构建需通过 `LIBCLANG_PATH` 定位主机 libclang，并将 NDK 的 `--sysroot` 与 `-resource-dir` 传入 `BINDGEN_EXTRA_CLANG_ARGS`。锁表新增依赖只用于生成 QuickJS 绑定。
- 主程序集成 `58cc7e0` 的事件实现后，执行 `cargo test --locked --offline -q -p me-android-player --lib packaged_clip_dispatches_f0_once_and_f1_through_quickjs -- --ignored`。该用例通过挂载的含事件 Clip 检查回调发生在 `onEnable` 之后，F0 只发一次，F1 通过共享固定步派发。合入 APK 载荷侧时，音频暂存调用 `me_asset::cook_audio_portable` 生成 MECOOK2R。播放器按 `Library/AudioStreams/<guid>.mcook` 或 `Library/Cache/audio-index/<guid>.key` 解析零拷贝范围。外层 CLI 需传递上述 bindgen 环境。
- 设备状态为 ADB 枚举到 `emulator-5554`，API 35，`sys.boot_completed=1`，ABI 顺序为 `x86_64,arm64-v8a,x86`。枚举和参数探测已完成。该设备由当前桌面模拟器提供，APK 安装、启动、挂起恢复、真实首帧及帧事件日志留 QA 的无头 Android 批次验证。应在独立的 headless emulator 或专用真机执行以下命令，记录实际 ABI 与 `MENGINE_LAUNCH_REPORT`。

```powershell
$serial = '<headless-device-serial>'
$package = 'com.mengine.verify.canvas2d'
$activity = "$package/com.mengine.player.MEngineActivity"
$apk = '<signed-debug.apk>'
adb -s $serial shell getprop ro.product.cpu.abilist
adb -s $serial shell getprop ro.build.version.sdk
adb -s $serial install -r -t $apk
adb -s $serial shell am force-stop $package
adb -s $serial logcat -c
adb -s $serial shell am start -W -n $activity
$playerPid = (adb -s $serial shell pidof -s $package).Trim()
$deadline = (Get-Date).AddSeconds(5)
do {
    $records = adb -s $serial logcat -d --pid=$playerPid -v raw -s MEnginePlayer:I RustStdoutStderr:I |
        Select-String 'MENGINE_LAUNCH_REPORT|AnimEvent2D.*\bstep=(0|1)\b|AnimEventSlot2D.*\bstep=(0|1)\b'
    if (($records -match '"status":"Failed"') -or (($records -match '"status":"Ready"') -and ($records -match 'AnimEvent2D.*\bstep=1\b'))) { break }
    Start-Sleep -Milliseconds 100
} while ((Get-Date) -lt $deadline)
$records
adb -s $serial shell input keyevent KEYCODE_HOME
Start-Sleep -Milliseconds 1500
adb -s $serial shell am start -W -n $activity
Start-Sleep -Milliseconds 1000
$restoredPid = (adb -s $serial shell pidof -s $package).Trim()
if ($restoredPid -ne $playerPid) { throw "Activity process changed from $playerPid to $restoredPid" }
adb -s $serial logcat -d --pid=$playerPid -v raw -s MEnginePlayer:I RustStdoutStderr:I |
    Select-String 'MENGINE_LAUNCH_REPORT|MENGINE_LIFECYCLE|AnimEvent2D.*\bstep=(0|1)\b'
```

QA 事件包使用在 tick 0 与 tick 1 各放一个标记的剪辑及带对应接收函数的脚本。冷启动应出现一条 `Booting`、一条 `Ready` 且 `rendered_frames >= 1`。逐行核对 F0 和 F1 接收槽各一次。恢复后 PID 相同、`surface_dropped=true`、`frame_restored=true`，呈现帧计数继续增长，F0 不重复派发。缺文件及等长篡改包在重新对齐签名后分别验证 `AssetMissing` 和 `AssetIntegrityMismatch`。

## Android CLI 与动画事件载荷（`subtask_9b35278d`）

- 范围为 `crates/me-cli/src/{android_build*,android_payload*,export.rs,main.rs,package_output.rs,build_cmd.rs,web_*.rs,sprite_normals/}`、CLI 定向测试及现有脚本解析依赖登记。Android 四个别名共用参数校验，启用场景和动画／脚本依赖只读预检通过后才调用打包组的 `android_apk::preflight_for_project`。随后用 `Library/AndroidCache` 暂存 `assets/mengine`，将已验证参数和载荷交给签名组装接口，在同卷事务中发布。
- 从 `58cc7e0` 复用 Timeline／Animator 可达闭包语义，按 `2b0d06e` 的事件隔离真值覆盖未绑定槽。跟踪源字节、侧车、脚本相对依赖、兜底字体、原始 RGBA8 Sprite 与图集页，按 VFS 路径写入 BLAKE3 索引。过时 Android 脚手架的粒子和法线覆盖转入 `android_payload/tests.rs`。
- 本轮验证命令为 `cargo check --locked -p me-cli --message-format=short`、`cargo test --locked -q -p me-cli --bin me-cli android_` 与 `python -B scripts/check-arch.py`。测试夹具在 `tmp/docs-artifacts/` 下使用自动清理的临时目录。双端 Release、设备安装和首帧归并后验证。
- 本轮定向测试与打包组模块联编，4/4 通过。覆盖别名和 ABI 排序、逐文件原字节与摘要、损坏资产退出 3 和发布失败保留旧 APK。架构检查通过，保留基线 19 项行数软警告。
- Android 音频待接入原始 Cook 编码。现有 `cook_audio` 写 `MECOOK02`，启动校验要求 `MECOOK2R`。在工具链预检通过的环境执行 `me-cli build <含有效WAV和AudioSource的工程> --target android-apk --debug --out <工程外目录>` 会在暂存阶段报 `AssetCookFailed` 并退出 3。桌面音频继续使用现有封装。

## task_50e56739 · Android APK 生产入口与动画事件

- 基线 `59977ba` 合入 WebGPU 动画事件候选 `e12af63`，再集成 Android CLI `bdfb9ce`、APK 工具链 `7d0b749` 和 NativeActivity `c2c9774`／`d21c50e`。依据 `docs/designs/android-player-build.md` §1～2 和 `docs/designs/animation-clip-events.md` §1.4。
- `crates/me-cli/src/{android_build,android_payload,android_apk,sprite_normals}/` 接通生产构建、依赖闭包和 VFS 索引，按 ABI 验证 ELF、APK 对齐与 V1/V2 签名后原子发布。动画校验直接复用运行时解析器，音频调用共享 `cook_audio_portable`。运行入口在 `crates/me-android-player/`，使用 APK VFS 及 QuickJS 复用 F0 与固定步派发。
- 本轮用 `cargo build --locked --offline -p me-cli` 构建 Debug CLI。定向命令为 `crew-build -- <CLI> build <隔离夹具> --target android-apk --debug --abi arm64-v8a,x86_64 --out <发布目录>`、`cargo test --locked --offline -q -p me-cli android_`、`cargo test --locked --offline -q -p me-android-player --lib`。产物解包、退出码、设备覆盖和指纹记录至 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/`。固定 Release 和三端批次回归交 `task_51e958a6`。
- Windows 宿主为 QuickJS bindgen 提供可加载的 `LIBCLANG_PATH`，并将其 DLL 依赖所在目录加入进程 `PATH`。NDK 编译、ELF 检查和 `llvm-strip --strip-debug` 均使用锁定的 r27c。剥离限于 APK 中的原生库副本，Cargo 调试符号保留在共享 `target/`，APK 的 ELF 和字节指纹按剥离后的实物核对。
- 16 KB x86_64 AVD 的首次安装成功，冷启动在 `vulkan.ranchu.so!vk_common_SetDebugUtilsObjectNameEXT` 发生 SIGSEGV。`crates/me-gpu/src/device.rs` 的 Android 实例禁用 `InstanceFlags::DEBUG`，保留 Vulkan 优先、GLES 回退和其余实例标志。复跑同一 AVD 的冷启动与固定步事件。
- 修复 `HardcodedDebugMode`。`crates/me-cli/src/android_apk/gradle.rs` 和 `templates/AndroidManifest.xml` 由 Gradle 变体生成调试属性。使用锁定的 Gradle 8.10.2／AGP 8.7.2 和 `e52d668` 留存的双 ABI 库、生产 CLI Cook 载荷复跑 `:app:processDebugManifest :app:assembleRelease`，退出 0。Debug 合并 Manifest 为 `true`，Release 省略属性，`lintVitalRelease` 通过。
- 重组 Release APK 经 `zipalign -c -P 16 -v 4` 和 `apksigner verify --verbose --min-sdk-version 23` 验证，V1／V2 均通过。独立解包核对索引 26 项的实际长度、BLAKE3 和路径集合。16 个动画、控制器、Sprite、脚本及 `.meta` 字节与夹具对应，其中 15 个文本为原 QA 工程的 CRLF。两个 ABI 的 APK 偏移及各 4 个 `PT_LOAD` 均为 16 KB 对齐。APK SHA-256 `85ea910d1a63705092fe747a7992919fb3d362efde546354b2341c3b8a9bbff7`。
- 用 `e52d668` 冻结 CLI 执行 `build <隔离夹具> --target android-apk --debug --out <工程外目录>`，六项缺失或损坏均退出 3 且无发布目录。正常、容错事件、未绑定槽、无脚本目标均通过资源预检，到未配置 JDK 的工具链门禁退出 4。该矩阵的正例最终退出 0 待生产端复跑。`cargo check --locked --offline -p me-cli --message-format=short` 退出 0，`me-cli` 的 `android_payload_indexes_original_motion_sprite_and_script_closure` 与 `me-android-player` 的 `packaged_clip_dispatches_f0_once_and_f1_through_quickjs` 两个定向单测各 1/1 通过。
- 无头 AVD 为 API 36／x86_64／16 KB，重组包两次 `adb install -r -t` 成功。使用 `-gpu swiftshader_indirect` 时 Vulkan 初始化、F0 槽提交成功，30 秒内停在 Booting。使用 `-gpu swangle -feature -Vulkan` 时 F0 槽提交成功，随后 `Failed`。错误码为 `GpuDeviceRequestFailed`，`crates/me-render/src/shaders/post_bloom_ssao.wgsl` 的 `fs_ssao` 通过 `textureLoad` 读取深度纹理，GLSL 后端拒绝创建 `me-render-ssao-pipe`。设备端固定步后续事件、恢复及 arm64 真机仍待验证。
- 回执与复现脚本位于 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/manifest-recheck/`。交 `task_51e958a6` 用当前候选的生产入口 `me-cli build <隔离夹具> --target android-apk --release --abi arm64-v8a,x86_64 --out <工程外目录>` 复跑完整签名与退出码矩阵，并分别复核 Vulkan 首帧与 GLES 管线错误。留存的重组包使用 `e52d668` 原生库，仅用于定位 Manifest 门禁、包内载荷及设备问题。

### GLES 首帧返工与 `task_c7880027` 交接

- 集成基线为 `29af579`，保留 `2cfb79e` 的 Manifest 修正及 `manifest-recheck/`。`crates/me-cli/src/main.rs` 保留 Windows 专用退出码，`sprite_normals/authored.rs` 和 `authored/motions.rs` 保留 Windows 启用场景预检与共用严格依赖收集，`web_build.rs` 用动画与 Sprite 闭包核对生产清单。合流保留两边台账。合入 `838195f` 时以主线去重后的正文为底稿，追加完整 Android 章节以解决台账冲突。
- `crates/me-render/src/{pbr_resources.rs,pbr_pipeline.rs,pbr_pipeline/urp.rs,passes/layouts.rs,passes/post.rs,shaders/post_bloom_ssao.wgsl}` 在 GLES 以深度比较提供覆盖度及中性 AO，Android 2D 启动把 PBR 管线推迟到实际 3D 绘制。`crates/me-gpu/src/{resources.rs,ordered_quad.rs,ordered_quad/normal.rs,lightmap_2d.rs}` 分离两种采样器的 GLES 绑定视图，通过物理层数修正 GLES 数组纹理类型推断。`crates/me-android-player/src/{runner.rs,presentation.rs}` 记录首帧阶段并保留首个 GPU 错误。
- 生产命令为 `me-cli build <隔离夹具> --target android-apk --debug --abi x86_64 --package-id com.mengine.verify.animation50e56739 --out <工程外目录>`。夹具沿用 `2b0d06e`，仅在隔离工程把 `onComboWindow` 移至 tick 1。`cargo check --locked --offline -p me-cli --message-format=short` 和 `-p me-render` 均通过。冻结 CLI `29f2c2d` 的 Android 六项和 Windows／WebGPU 各三项缺损输入均退出 3 且无发布目录。`d148b0b` CLI 的单条容错事件、未绑定槽和无脚本目标各自出包退出 0。容错驱动随后在清理 Gradle 临时目录时遇 `WinError 145`，三个子命令的 APK 指纹均已留存。
- 同一无头 `sdk_gphone16k_x86_64` 为 API 36、x86_64、16 KB。Vulkan 使用 `-gpu swiftshader_indirect` 的 `d148b0b` 在 `surface_acquire` 停留超过 30 秒。`25af06f` 使用 `-gpu lavapipe` 获取纹理后停在 `frame_submit`，两个模式均已安装并提交 F0，均无 `Ready` 或 F1。GLES `-gpu swangle -feature -Vulkan` 的 `25af06f` 在 1.515 秒呈现首帧回执，F0／F1 各提交一次，挂起恢复 PID 不变。无头采样帧全黑并伴随 `D2`／`D2Array` 类型错误，后续提交修正数组纹理分配。
- 原生候选 `242dcffbeb78cbbc6638af8f9e47684aaba90972` 使用冻结的生产 CLI `29f2c2d` 单 ABI 出包退出 0。APK 130,682,500 B，SHA-256 `3c732aab8d0a5906e0a28b7bd2e61c2ea68d6a722cb70401a7149c609679a38f`。独立验证 V1／V2 签名、16 KB ZIP 与 ELF 对齐、26 项资产索引及 16 项动画相关源文件和侧车指纹均通过。
- 在 API 36／x86_64／16 KB AVD 使用 `-gpu host -feature -Vulkan`，宿主为 Radeon RX 6800 XT。设置虚拟设备 `wm size 720x1280`、`wm density 320`、`wm user-rotation lock 1`。`adb install -r -t` 和设备驱动均退出 0，GLES 于 1.001 秒报告 `Ready`、`rendered_frames=1`。1280×720 采样帧平均亮度 21.83、洋红像素 0。F0 `onClipStart` 和 F1 `onComboWindow` 各提交一次，恢复 PID 3905 不变，帧数 36→37，日志无 wgpu 错误。设备回执 SHA-256 `9bf8c8861b50a1cbb48e3b4405fe8ba091999d4f8609e969d4666ce90ab79faa`。
- 同一个 `242dcff` 包在 `-gpu swangle -feature -Vulkan` 下消除了纹理视图错误，1.768 秒报告 `Ready`，F0／F1 和恢复均正常。采样帧仍为全黑，系统桌面采样平均亮度 84.41。保留该后端呈现阻塞，交 `task_c7880027` 复核 SwANGLE 呈现和两种 Vulkan 软件路径。
- 完整逐次命令、APK 审计与设备回执保存至 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/rework-x86_64/`。设备覆盖限本轮 x86_64 无头 AVD。固定 Release、arm64 真机及 §4.3 其他 Canvas 像素对照交下游批次。
- 合入 `838195f` 后，`cargo check --locked --offline -p me-cli --message-format=short` 退出 0，`cargo test --locked --offline -q -p me-android-player --lib packaged_clip_dispatches_f0_once_and_f1_through_quickjs --message-format=short` 复跑 1/1 通过。首次单测命中旧的 `me-platform` 增量产物，刷新单包输入时间戳后通过。日志在 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/merge-838195f/`。APK 和设备回执沿用原生候选 `242dcff` 的实测。
- 主线随后推进到 `17fc6d5`。以最新主线台账为底稿，将完整 Android 章节移至动画生产记录旁，保留主线所有条目。刷新 `me-asset` 和 `me-platform` 的增量输入后，重跑同一 `me-cli` 检查及 Android F0／F1 单测，均退出 0，单测 1/1 通过。日志在 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/merge-17fc6d5/`。

## Prefab 变体｜Android 首帧对照与定向修正（`task_0eb24604`）

- 复用 `task_1437de99` 的 PV-06 Release APK 和两份设备回执。普通对照是在同一 APK 内替换同版 `MSCENE36` 启动场景和对应索引校验值，场景仅含正交 Camera 与普通 Sprite。V1／V2 证书和原生库逐字节等同，16 KB 对齐校验通过。PV-06 APK SHA-256 `8a01056c8e956915072f8dc4965f073091713c216046775d33abcde47291de40`，对照 APK SHA-256 `b21bb0257547419035fd7d8da81f6c276d4a544df191f29368e2cd2b4a839905`。
- 同一 `MEgine_PV_QA_1437` API 36 x86_64 AVD 用两种无头配置各跑普通场景和 PV-06。每次 `adb -s <serial> install -r -t <apk>`、`adb -s <serial> shell am start -W -n com.mengine.prefab_variant_replay/com.mengine.player.MEngineActivity` 与 `adb -s <serial> logcat -d -s MEnginePlayer:V` 都退出 0，四次首帧门禁均退出 1。两种场景都完成恢复、初始化和表面取得，最后阶段为 `frame_submit`。`-gpu host` 的 Vulkan 在 `vulkan.ranchu.so` 的 `on_vkQueueSubmit` 空指针崩溃，`-gpu host -feature -Vulkan` 的 GLES 由 `me-gpu-ordered-quad-pipeline` 报同纹理多采样器验证失败。未观察到 `Ready` 或成品首帧，失败在各后端内均随同一共享路径复现。
- `crates/me-gpu/src/ordered_quad.rs` 将 GLES 的 nearest 普通与显式 LOD 采样统一绑定到专用视图。定向测试使用 `cargo test --locked --offline -q -p me-gpu --lib --message-format=short ordered_quad_fragment_shaders_translate_to_gles_with_nearest_and_linear_samplers`，用 Naga GLES writer 检查 `fs_main` 和 `fs_mask`。风险集中在 GLES Quad 合成与模板遮罩。原 QA `task_1437de99` 使用包含本修正的正式 APK，在该 AVD 的 `-gpu host -feature -Vulkan` 路径重跑 PV-06，门禁要求 `Ready`、目标启动场景、`rendered_frames >= 1` 及设备截图确认有效画面。宿主 Vulkan 另用可用 arm64 真机或修复后的 AVD 驱动复核。
- Naga 定向回归 **1/1**，退出 0。构建命令追加单包 Debug 配置以刷新首轮遇到的共享 `proc_macro2`／`quote` 缓存。测试按 wgpu GLES 实际流程先解析管线 override，再转译两个片元入口。`gles-shader-pipeline.json` 保留完整命令、退出码和受测源码指纹，SHA-256 为 `ef0a638cdf53281c16bb4cc972dce38994e73a09a02906396c7dc189c07c02ec`。
- 实际 AVD 启动参数、四组设备回执及阶段／崩溃日志在 `tmp/docs-artifacts/testing-batches/prefab-variants/task_0eb24604/`。对照汇总 `comparison.json` 的 SHA-256 为 `28ab4ac9c098a4a2b8b0cb7a40afa292c3c0bbd89feba87991a381d0463f61b8`。

## 动画片段事件接入 WebGPU 生产导出（`task_c70de63c`）

- 集成基线 `59977ba` 包含 WebGPU 生产运行时 `85ae498` 及签收 `c370012`。合入 `bbf527e`、`83ebcc8`、`8d91477`、`a83e7c2`，补齐 `crates/me-script/src/loader{.rs,/event_methods.rs}` 的原方法索引。主要路径为 `crates/me-{base,anim,asset,scene,script,editor,player,cli,web-player}/`、`assets/animation-clip-events/` 和 `scripts/verify-webgpu-animation-events.py`。原夹具目录树指纹为 `1d979cc0b57d281d87dee0c894b0d467250468db`。
- 定向验证使用 `cargo build --locked -p me-cli --message-format=short` 冻结 Debug CLI，配置 `ME_WASM_BINDGEN_BIN` 指向 `wasm-bindgen 0.2.130`，执行 `python -B scripts/verify-webgpu-animation-events.py --cli <冻结CLI> --candidate <集成SHA> --profile debug --out tmp/docs-artifacts/testing-batches/animation-clip-events/task_c70de63c/<新运行目录>`。`cargo check --locked -p me-editor --message-format=short`、资产侧车检查和动画对账器自测退出 0，架构检查 0 错误、19 项文件长度提示。
- 真实生产导出矩阵 10/10 通过。正常、单条容错事件、未绑定槽及目标无脚本均退出 0，6 项缺损均退出 3，诊断定位输入且均未生成发布目录。正常包 `web-wasm-debug-3995857463a7e4f9` 索引 32 项，独立复算字节数与 BLAKE3 一致。WASM 80,733,880 B，绑定 JS 112,374 B，清单包括剪辑、控制器、Sprite、接收脚本及侧车。
- 无头 Edge 到达 Ready，F0／F15／F30／F60 累计回调 1／3／4／5 次，F61 仍为 5 次。原接收脚本实参和前一笔已提交文本均与真值吻合。F60 槽提交 5 次，回滚、跳过、告警和 GPU 错误均为 0，终态 `Player:ClipTail@T60`。
- 成功回执位于 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_c70de63c/webgpu-r2/receipt.json`（SHA-256 `ff502115ac9c7dfbf86aa5bf536c78adb4235ad10bd0942e6ac16493bbfbf8fc`）。冻结 CLI 与 WASM 源码对应 `1bfcbeb08ae5d5c99cc5ad9e32594ddfd010077e`。首轮记录在同父目录的 `webgpu/`，驱动生成的 RON 项目清单缺少可选 `scenes` 的 `Some` 包装。成功重跑使用本提交同字节驱动，其 SHA-256 为 `589735b522e2a3c53964a167ee06f1f2557e457e3a5b14a61b29ce4de9cdfa1a`。
- 交 `task_51e958a6` 使用当前分支候选复验 Release 生产包及受影响的原生动画事件回归。关注启动前资产加载、脚本槽回滚与固定步序列，并保留 `MSCENE30` 旧场景读档覆盖。

## Windows 动画事件打包预检（`task_1a8f3d2e`）

- 范围为 `crates/me-cli/src/` 的 Windows 打包入口、场景清单及 Sprite／动画载荷收集，以及 `scripts/verify-windows-animation-preflight.py`。按动画片段事件规格 §1.4 检查启动场景和清单中全部启用场景，使用运行时的 Animator 可达状态遍历。发布前报告 `AnimationAssetPreflightFailed` 和退出码 `3`。
- Debug CLI 定向实测 13/13 通过。非启动场景缺控制器、缺可达剪辑，切到启动场景后的两项对照，缺源 Sprite、缺直接剪辑、无效剪辑头部和损坏 RON 均退出 `3`，发布目录均未创建。完整输入、容错事件、未绑定槽、无脚本目标，以及禁用场景缺控制器均退出 `0`。正例同时核对两份场景归档和依赖文件及侧车的原字节。
- 复现命令为 `cargo build -p me-cli --message-format=short`，再执行 `crew-build -- python scripts/verify-windows-animation-preflight.py --cli <共享 target>/debug/me-cli.exe --out <新证据目录>`。Web 动画闭包和 Windows TypeScript 脚本打包两项定向测试各通过 1 项。
- 本地证据为 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_1a8f3d2e/windows-debug/windows-repro.json`，SHA-256 `7761929b395a80369373586dc7a42230df5161dccdac2bf0610569f0d1c94c4d`。同父目录的 `baseline-e52d668/windows-repro.json` 保留原缺陷复跑。待 `task_51e958a6` 在集成 Release 候选复验 Windows 载荷及跨包回归。

## 动画事件三端打包合流（`task_c7880027`）

- 合流基线 `ef9d952` 同时包含 Windows 修正 `9e6ef3a`、Android 签收 `865d0db` 及 WebGPU 生产入口。`9e6ef3a` 已是 `865d0db` 的祖先，`git diff --quiet 865d0db HEAD -- crates/me-cli` 退出 `0`。`crates/me-cli/src/main.rs`、`sprite_normals/authored.rs`、`sprite_normals/authored/motions.rs` 保留 `d148b0b` 的合流及 `29f2c2d` 的诊断修正，Windows 与 Android 台账沿用已解冲突的版本。本单新增记录遵循 LF。
- Windows 保留启动及全部启用场景预检和动画错误码 `3`。WebGPU 与 Android 保留共用可达剪辑、源 Sprite 解码、原始字节／侧车闭包。Android APK 发布仍从 `android_build.rs` 进入，先做资产预检，再探查工具、组包、签名、16 KB 校验并原子发布。
- 从 `865d0db` 到本检出的 Rust 差异仅为两个独立夹具的测试入口。复用签收点的 `cargo check --locked --offline -p me-cli --message-format=short`（退出 `0`）和 `cargo test --locked --offline -q -p me-android-player --lib packaged_clip_dispatches_f0_once_and_f1_through_quickjs`（退出 `0`，1/1）。Windows 脚本 `scripts/verify-windows-animation-preflight.py` 的 13 项回执、签收 Android 合流的 12 项三端负例与 3 项 Android 容错出包回执均已复算。共享缓存中签收的 Debug CLI SHA-256 `94be5ed750412d28eeafbd8b677138c590f1fc80578b1f8cf3cef00c062d63fe` 对应 `29f2c2d`，其 CLI 源码与当前检出一致。
- WebGPU 生产矩阵 10/10 为 `task_51e958a6/recheck-e52d668-retained/receipt.json` 留存结果。当前轮确认源码和证据等价性后撤回未获执行槽的重复命令。原始 argv、退出码和取证指纹索引在 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_c7880027/receipt.json`。
- 以设备实测树 `242dcff` 为参照，`crates/{me-gpu,me-render,me-ui,me-ui-bridge}` 有 42 个文件差异，包含 CGE 投影／描边，Stencil8 遮罩图元流与截断回放，Sprite 原始 Alpha 驻留与共享输入裁剪。GPU 绑定数组预算为两个 Canvas 遮罩纹理预留槽位。Android Player 入口、GLES PBR 与光照贴图修复仍在。上述变化需要在最终同源包上复验。
- 沿用 `task_50e56739` 的 x86_64 Debug APK 审计和宿主 GPU GLES 见证。APK SHA-256 `3c732aab8d0a5906e0a28b7bd2e61c2ea68d6a722cb70401a7149c609679a38f`，宿主 GPU GLES 首帧 1.001 秒，F0／F1 各一次，挂起恢复 PID 不变。证据根为 `tmp/docs-artifacts/testing-batches/android-player-build/task_50e56739/rework-x86_64/`。保留 SwiftShader Vulkan 的 `surface_acquire`、lavapipe Vulkan 的 `frame_submit` 停点，以及 SwANGLE GLES 的 Ready 后全黑采样。历史文件指纹和共享渲染路径清单见本单 `prior-device-evidence.json`。
- 交 `task_51e958a6` 冻结同源 Release，补验双 ABI 签名与对齐、设备首帧及挂起恢复，分后端记录 Vulkan 停点和 SwANGLE 呈现。Windows 和 WebGPU 执行原生产门禁。

## 实时 GPU Profiler 帧时间线与 Pass 明细走查（`task_87127957`）

复用 `0bab626` 冻结 Release Editor 和 QA 场景。后台硬件档 8 项、禁用档 1 项通过，均退出 `0`。880×640／180 px 离屏布局四处中心命中并完整显示两行 Pass。Frame Debugger 在 F453 捕获时零实时查询写入，冻结报告及 RGBA 一致，F479 恢复 Game 采样。迟到回填复用已核对的 UI 单测及 GP-UT-01。逐项判定与复现命令见原视觉单 §6.1。交互式 Windows 桌面可用时恢复原生补测，复用同指纹 Editor 和隔离夹具，按 UE §5.2／§6.1 登记实际 880×640 客户区、DPI、180 px 停靠栏、真实键鼠及同目标捕获恢复的结果和证据路径。本条随 GPU Profiler 母任务登记。[原视觉单](designs/gpu-profiler-live-ue.md#61-固定候选走查回填task_87127957) · [复验索引](../tmp/docs-artifacts/testing-batches/gpu-profiler-live/task_87127957/evidence-index.json)

## task_51e958a6 · 动画片段事件固定 Release 双端与三端载荷验收

候选 `2b0d06ec2019987efa74691c69a4c0ee3c5efb68`，源码树 `f46205da825189463813e9f1dced149580803831`。现有检出 `tmp/task-cd735ddf` 构建前后均干净，包含运行时 `58cc7e0` 和 Timeline `97a161a`。本单只改验收台账。验收对照 `docs/designs/animation-clip-events.md` §1.4、§5.3～5.4、制作人补充要求及 `docs/designs/animation-clip-events-ue.md` §5。候选书面规格止于 §5.4。Attack 按批准的 **F42→T12** 判定，§5.3 的 `25` 仍为 P3 文档偏差。

受管 PATH Cargo 使用共享 `target/` 执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player -p me-cli`。首轮退出 `101`，`me-scene` 引用的动画及脚本导出在候选源码中存在，首轮编译读到其他树的共享缓存。刷新候选编译输入的时间戳后原命令退出 `0`。Windows x64 MSVC，rustc/Cargo 1.100.1，Release `lto=thin`、`codegen-units=16`，`Cargo.lock` SHA-256 `e658b12cdc2589464af8d7d4f1e87a4e65daa80ae241baebd2f16a1d6eed4930`。三个程序的 `--engine-info` 均退出 `0`，内嵌默认开发 ID，源码归属由干净检出、同一次编译日志、产物时间戳和复算 SHA-256 共同确认。

| 冻结产物（`target/animation-events-release-2b0d06e/bin/`） | SHA-256 |
| --- | --- |
| `me-editor.exe` | `d90c5849f299ab0d0fa8f6cef24391cd5ef8bdb686f4f15f09f4d9957f21aeb3` |
| `me-player.exe` | `5f5442fee2d22cea1806bf3eab392b038536ef9738646019ce5953b63ede1a09` |
| `me-cli.exe` | `78de7f3ad171fb0063345bfea1b4759beb07d97b4d54b21a68d0bb33fe8247d4` |

从候选根执行 `python -B scripts/run-animation-event-verification.py --editor <冻结Editor> --player <冻结Player> --out-dir <证据根>/replay`，退出 `0`。42 个子命令均退出 `0`。Editor、320×180 离屏 Player 与独立真值逐行一致。下表的数值依次为派发、槽提交、回滚、跳过和告警。

| 用例 | 实测结果 |
| --- | --- |
| 1 正向 | F0 `1/1/0/0/0`，F60 `5/5/0/0/0`，F1 无重触 |
| 2 多圈回环 | F125 `11/11/0/0/0`，F60、F120 均尾先首后 |
| 3A 四倍速、3B 单步跨多圈 | F32 `11/11/0/0/0`，F3 `13/13/0/0/0`，3B 的 F3 单步 5 次 |
| 4 钳制停火与重播 | F90 `5/5/0/0/0`，F160 `10/10/0/0/0` |
| 5 暂停与零速 | F30 `3/3/0/0/0`，F80 `5/5/0/0/0` |
| 6 Editor Edit | 往返 Scrub、步进和两次本地预览，派发、Play VM、写盘均为 0 |
| 7 Animator 硬切 | G1 F70 `5/5/0/0/0`，G2 F70 `6/6/0/0/0`，两轨均在 F42 命中 T12 |
| 8 失效目标去重 | F95 `7/7/0/15/5`，重复失效静默跳过 10 次 |
| 9 单槽故障隔离 | F60 `4/4/1/0/0`，F15 回滚 2 个操作，健康槽继续提交 |

直接执行 `<冻结Editor> --nographics --verify-animation-events <证据根>/ue`，退出 `0`。`UE-AE-01` 事件定位和底栏互斥，`02` 同刻度换序与追加撤销，`03` 五类非法草稿阻断及 `+0.0`，`04` 槽修复和撤销重连，`05` 双域历史与 Stop 恢复，`06` 极窄布局均通过。`06` 实测 880×640、200 px Inspector、横向溢出 0、控件中心命中 50/50。`python -B scripts/verify-animation-events.py --self-test` 退出 `0`。

运行 `crew-build -- python -B <证据根>/verify-exports.py <证据根> <冻结bin目录> <历史MSCENE24样本>`，退出 `0`。驱动在隔离工程启用九个场景，逐端执行 `<冻结CLI> build <隔离工程> --target windows|web-wasm|android --out <隔离输出>`，均退出 `0`。三端分别逐字节复算 9 对场景、7 对剪辑、1 对控制器、1 对 Sprite 纹理和对应侧车。历史样本 `crates/me-scene/src/format/fixtures/canvas_font_v24.bin` 来自 `42c61b7`，SHA-256 `f14fb1b84f5aa256dc7babcf53400de1c6de900e564af6a9a7230e4277830d6a`。三端 CLI 成功读取并原字节导出，源样本未改写。

| 目标 | 载荷校验与实际运行 |
| --- | --- |
| Windows | `build-manifest.ron` 的 18 条动画资源及侧车精确匹配，包内 Player 与冻结品同指纹。新归档为 MSCENE24，独立 Player 从空工作目录以 `--headless-capture --frames 60` 运行，退出 `0`，F60 与真值一致，五个事件脚本齐备。 |
| WebGPU | 38 条 `mengine-web-manifest.json` 记录逐文件复算长度及 BLAKE3，一致。导出零 `.wasm`、零事件脚本，为 **P1** 发布阻断。浏览器运行未执行。 |
| Android | 工程暂存 `app/src/main/assets/mengine/asset-index.ron` 36 条逐文件复算长度及 BLAKE3，一致。导出零 APK、零事件脚本，为 **P1** 发布阻断。Gradle 描述仅含注释。APK 内部验收和真机运行未执行。 |

WebGPU 和 Android 两项 P1 均可用上述目标 `build` 命令复现，退出 `0` 但缺生产产物。涉及候选 `crates/me-cli/src/export.rs` 的 `export_web_wasm`、`export_android` 和 `stage_export_assets`。本轮追踪覆盖单次 FaultIsolation Play 的熔断与后续提交，另以 UE-AE-05 覆盖普通 Stop 恢复。同一 Editor 进程连续两次 FaultIsolation Play→F15→Stop 的专门自动断言未覆盖。

跨包定向回归 49 项通过。受管 `cargo test --locked --offline -q --message-format=short` 分别执行 `-p me-anim --lib anim2d`（37）、`-p me-scene --lib clip_event`（5）、`-p me-script --lib animation_events`（4）、`-p me-editor --bin me-editor legacy_same_value_save_keeps_clip_and_sidecar_bytes`（1）、`-p me-cli --test animation_payload -- --nocapture`（2），均退出 `0`。脚本组首轮过滤名 `anim_events_tests` 匹配 0 条，已按实际模块名复跑。旧 v1 片段解码无派发事件和告警，Editor 同值保存保留片段、GUID 及侧车原字节。

CLI 测试以 `MENGINE_QA_CLI` 指向冻结 CLI。每端另验 14 个原文件及索引，覆盖直接剪辑、控制器可达及 Any State 剪辑、Sprite、侧车以及不可达资源排除。容错事件与未绑定槽三端均退出 `0`。缺少直接或可达剪辑、缺少控制器或侧车、缺少 Sprite 或侧车、损坏 Sprite、片段版本／RON／事件类型损坏和控制器损坏，11 类 × 3 端共 33 次均退出 `3`，报预期诊断且无输出目录。

**整单发布验收不通过。** Windows、双端动画和六项 Editor 离屏门禁通过。WebGPU 与 Android 两项 P1 退回程序修复。冻结 Editor 和逐项 UE 回执留给 `task_4a474137` 复用。证据根 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/release-2b0d06e/`，保留首轮失败、构建和运行命令、各包及资源指纹和逐项日志。总回执 `receipt.json` SHA-256 `49a4d50b3f824b308b28a9cdcd6fd64c568f9692dd8d1b9dc6168a8092211614`。

### 返工复验（e52d668）

保留 `2b0d06e` 的首轮结果。平台本地已合并台账，最新远端 `rewrite/v2` 提交 `59977ba` 为本分支祖先，`git merge-tree --write-tree refs/remotes/origin/rewrite/v2 HEAD` 退出 0。将本单记录放在动画事件夹具联合审查之后，以便其他验收继续在台账末尾追加。签收规格 §5.5～5.6 已补齐，§5.3 已订正为 F42→T12。

原 WebGPU 证据来自 `1bfcbeb`，Android Debug 证据来自 `e52d668`。因版本或构建配置不同，本轮固定 Release 从 `e52d6680d750028ceadd7d401d5714524198d6c8` 的 Git 快照取源，排除上游检出的未提交修改。共享 `target/` 执行 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli`，退出 0。Windows x64 MSVC，Rust／Cargo 1.100.1，三程序 `--engine-info` 均退出 0 且内嵌完整提交。

同源 Release 执行 `scripts/run-animation-event-verification.py` 和 `--nographics --verify-animation-events`，13 个运行检查点、Edit 零派发及 UE-AE-01～06 通过。证据根 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/release-e52d668/`，冻结程序位于 `target/animation-events-release-e52d668/bin/`。

- Windows 九场景独立包导出、包内冻结 Player 的 F60 真值对账及历史 MSCENE24 原字节导出均退出 0。候选正常写出同期 MSCENE30。WebGPU 首轮因绑定工具未登记退出 4。设置已签收的 wasm-bindgen 0.2.130 后，生产 WebGPU Release 共 10/10 通过。ForwardOnce 浏览器回执为 Ready，F0～F61 采样和事件证据已保存，另 9 个预检与容错用例见 `web-final/receipt.json`。
- Windows 固定 CLI 补测矩阵 6/9。启用的非启动场景缺控制器或控制器可达剪辑时，`build --target windows` 错误退出 0 且生成发布目录，合并为一项 P1。缺源 Sprite 阻断发布，退出 1，与规格要求的 3 不符，登记 P2。三种容错输入均退出 0。将 `AnimatorSwitch` 设为启动场景的 2/2 对照均正确退出 3 且无输出目录，定位至 `crates/me-cli/src/sprite_normals/authored.rs` 的 Windows 场景收集。逐项证据见 `windows-preflight.json` 与 `windows-startup-control/windows-preflight.json`。
- Android AGP 8.7.2 缓存补齐命令退出 0，固定 CLI 的六个缺件或损坏用例均退出 3，未创建发布目录，详见 `android-preflight-final/receipt.json`。上游后续提交 `bddd0f4` 的 Debug APK 模拟器回执停在 Booting，`f4444eb` 补交 Vulkan 调试标签调整，尚待同候选的完成回执。同源 Release 的两个 Android ABI 已编译，正例首次打包在 Gradle 组装阶段缺少离线 `com.android.tools.lint:lint-gradle:31.7.2`，退出 5 且无发布目录，见 `android-forward-final/receipt.json`。用已安装 Build-Tools 35.0.0 完成独立 `assembleRelease` 缓存预热，退出 0。固定 CLI 复跑 `build <隔离工程> --target android-apk --release --abi arm64-v8a,x86_64 --out <隔离输出>`，Gradle 因 Manifest 显式设置 `android:debuggable` 触发 `HardcodedDebugMode`，CLI 退出 5 且无发布目录，登记 P1。APK 内部校验、Android 容错正例和模拟器运行因正例构建失败未执行。完整命令及日志见 `android-forward-warm/receipt.json`、`android-forward-warm/forward.log`。
- 构建、复算和逐项证据见同目录 `candidate.json`、`replay/verification.json`、`ue/ue-animation-events.txt`、`exports.json`、`web-bindgen/forward/`。冻结清单 SHA-256 `09dd05be4e5e390d7e0ea7c6ea55e32af5d0a14e76c6171d9e1586fac7b41ef5`。

跨包定向回归 47 项通过，分别为 `me-anim --lib anim2d` 37 项、`me-scene --lib clip_event` 5 项、`me-script --lib anim_events_tests` 4 项、Editor 同值保存 v1 片段及侧车 1 项。实际命令及退出码见 `cross-commands.json`、`cross-final.json`。同一 Editor 进程连续两轮故障场景 Play→F15→Stop 仍未覆盖。

**本轮整体发布不通过。** 同源双端、Windows 正例和生产 WebGPU 正例已通过。Windows 启用场景收集 P1 与 Android Release Manifest P1 退回修复。总回执 `final-receipt.json` SHA-256 `2cc5831074105aa0637d386e7b8e3b6e1c6d6678720fbb82582d415a5d4c4b42`。

### 冻结候选留存复核（e52d668）

远端 `rewrite/v2` 仍为 `59977ba`，当前分支再次执行 `git merge --no-edit refs/remotes/origin/rewrite/v2` 已同步，`git merge-tree --write-tree refs/remotes/origin/rewrite/v2 HEAD` 退出 0。上一轮总回执文件已不在原证据目录，保留此前台账与回执哈希，以下为新取证。

- 使用 `e52d668` 固定提交的 Git 资产与脚本快照，复算 Cargo.lock、Windows x64 Release 三程序 SHA-256 和内嵌提交，均与原记录一致。复用冻结产物，双端 `scripts/run-animation-event-verification.py` 与 Editor `--nographics --verify-animation-events` 分别退出 0，13 个检查点、Edit 零派发及 UE-AE-01～06 全过。
- 受管冻结 CLI 重新执行 Windows 五个最小复现实例。启用的非启动场景缺控制器或可达剪辑均退出 0 并出包，P1 仍成立。将该场景设为启动场景后两个对照均退出 3，无输出目录。缺源 Sprite 退出 1，无输出目录，P2 仍成立。
- Android 保留的 Release lint 中间报告确认 `HardcodedDebugMode`，归档 Manifest 为 `android:debuggable="false"`，暂存目录无 APK。Android P1 仍成立。本轮为原始中间证据复核，Android 未重建，模拟器未运行。WebGPU 10/10 和跨包 47 项沿用上一轮已记录结果。
- 复核证据位于 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/recheck-e52d668-retained/`，含冻结身份、逐项命令、退出码及原始 lint 摘要。总回执 `receipt.json` SHA-256 `19793d69a26685b142251259c209e2b52a17fc15b146a4f3adc49496161ffe33`。发布不通过，两项 P1 需提交修复候选后再复验。

### 固定 Release 收口复验（79a0539）

- 同提交冻结 Editor／Player／CLI。复跑九场景 13 个检查点，Edit 派发、Play VM 实例化、作者写入均为 0，UE-AE-01～06 全过。同 PID `26156` 两轮 Play → F15 → Stop 均记录故障槽 `ROLLBACK ops=2`、健康槽 `COMMIT ops=1`、零事件告警与作者恢复。
- Windows 正式扫描与出包矩阵 13/13 通过。启用次场景与启动场景的八条拒绝输入均退出 3，无发布目录。正常出包核对 18 项闭包。独立包 Player 指纹匹配，实际启动生成 320×180 画面，原始夹具 F0 派发一次。WebGPU Release 矩阵 10/10 通过，无头浏览器正例达到 Ready，F0 和 F60 对账通过。
- Android 生产负例六项均退出 3，无发布目录。解决主机 libclang 和 NDK 资源头配置后，冻结 CLI 生产双 ABI Release APK 退出 0，Release lint、v2 签名、16 KB 对齐及 26 项索引载荷通过。宿主 GLES 在同一 APK 上通过可见首帧、F0／F1 和同 PID 恢复。宿主 Vulkan 停于 `frame_submit`，SwANGLE 达到 Ready 并派发、恢复，但应用前台黑帧。整单暂不放行。历史重组 Release 和 x86_64 Debug 的设备证据分别保留。逐项命令、指纹及发布覆盖见 [独立验收记录](test-records/task_51e958a6.md)。

## task_1b5490a4 · Canvas 图像遮罩夹具返工复核

静态验收通过。复核远端和干净源码 `417b4afb39c5002bdbc0d087a9a5ffa55f7e4e91`。制作人签收的 `docs/designs/canvas-image-mask.md` §6 与该候选 §6 正文一致。原 P1 缺件已关闭，保留 `6bde89a` 和 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_1b5490a4/review.json`。

- 在实现检出执行两次 `python -B scripts/generate-canvas-image-mask-fixture.py --out <空目录>`，再执行 `python -B scripts/generate-canvas-image-mask-fixture.py --out assets/canvas-image-mask --check`，均退出 0。生成与入库 14 文件逐字节一致，夹具 SHA-256 `87f2a84a167aaf4dcb9f4a2301832c1e717f0ecedcfb88fbbf183b464924c385`。`npm run check:asset-meta` 退出 0，独立校验另外覆盖此夹具的 7 对文件、导入器及 UUIDv5 URL GUID。纹理 GUID 为 `64381239-5983-52ec-aef0-f8ee9d203d89`。
- 独立脚本逐个核对 `Textures/mask_sheet.png` 的 32,768 个 RGBA8 纹素、3 个切片和 `MaskUiAtlas.spriteatlas.ron` 的零内边距及 Linear 引用。两档静态真值 49 个样本完全匹配 §6，含 Main 的旋转、四层混合、显隐、邻片隔离、透明孔、失效闭锁及 WorldTilt 透视。将 `repros/mask_flow.ron` 与两档 `repros/truth-*.json` 逐步对照，21 步预期为 17 Click、2 Cancel（Wheel、Host），泄漏按钮与取消目标均为零点击。
- 从 `42cfd2c` 原样提取 `assets/canvas-graphic-effects/` 和原脚本，`python -B scripts/verify-canvas-graphic-effects.py --fixture-only` 和 `--self-test` 均退出 0。35 对资产、28 个场景和 11 项对账器自测通过。原版对账器 SHA-256 `f1205bfc4a9bbabb1bb929ad7b75ea11a015957749316f076f0c10b39f93fd7e`。本单复用既有对账器并保留原夹具内容。
- 交 `task_3f81d152` 使用 `417b4af` 夹具和 `42cfd2c` CGE 基线，在同源 Release Editor／Player 复验两档像素、事件及 CGE-03／CGE-UE-06。CGE 使用 `python -B scripts/verify-canvas-graphic-effects.py --compare <captures.json> --candidate <Release提交>`。上游 Debug 基线的 18 次点击和第 21 步泄漏保留为负例。本轮范围为静态夹具和对账器验收。

新证据目录为 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_1b5490a4/recheck-417b4af/`，总回执 `receipt.json` SHA-256 `6727bd40bc6e839282cdb3afd72560b10094341a15cd57b4b1112cc087df107f`。

## task_478eb222 · Canvas 图像遮罩双端验收夹具

- 规格为 `docs/designs/canvas-image-mask.md` §6，基线 `ac3d1cd0af90fe87d5ab7f156e04e60bfb8f3d8f`。制作人交接的工作区版本 SHA-256 为 `d1d95c79cc222fbcb5c64547bacf5febf9a4a6b214c9006b2d4a4723823c8179`，与 `task_1b5490a4` 静态复审一致。
- `scripts/generate-canvas-image-mask-fixture.py` 生成 `assets/canvas-image-mask/` 下的 RGBA8 纹理、三切片图集、Main 与 WorldTilt、回放及 1280×720／960×540 真值。图集源切片使用 `Linear`、`padding_px: 0`。Main 的 D2 采样阈值取 `0.20`，将双线性采样的孔边界放在 0 与 0.40 的中点。真值将拖拽接管及 Editor 运行时失效／IME 探针列为独立用例。
- §6.3 主回放固定为 21 个帧项。前 16 步预期累计 13 次点击与 2 次取消，终态累计 17 次点击与 2 次取消。第 15 步 `Wheel` 取消 `Btn_CancelTarget`，第 16 步 `Host` 取消 `Btn_DeepTarget`。`Btn_LeakedIfOpen` 与 `Btn_CancelTarget` 全程各零点击。

| 快速检查命令／操作 | 退出码 | 结果 |
| --- | ---: | --- |
| `python -B scripts/generate-canvas-image-mask-fixture.py --out tmp/docs-artifacts/canvas-image-mask/task_478eb222/run-a` | 0 | 独立生成 14 个文件 |
| `python -B scripts/generate-canvas-image-mask-fixture.py --out tmp/docs-artifacts/canvas-image-mask/task_478eb222/run-b` | 0 | 同一夹具指纹 |
| `python -B scripts/generate-canvas-image-mask-fixture.py --check` | 0 | 入库字节一致，夹具 SHA-256 为 `87f2a84a167aaf4dcb9f4a2301832c1e717f0ecedcfb88fbbf183b464924c385` |
| 独立解码与 `git ls-files` 核对 | 0 | 32,768 个 RGBA 纹素、三个切片、三个图集成员及七组 Git 暂存配对一致，回放与真值逐步匹配 |
| `npm.cmd run check:asset-meta` | 0 | 仓库检查覆盖 43 项，缺失、未跟踪及错误各 0 |
| `python -B scripts/check-arch.py` | 0 | 24 crate，19 条既有文件行数告警 |

| `assets/canvas-image-mask/` 下的资产 | 配对侧车 GUID |
| --- | --- |
| `Textures/mask_sheet.png` | `64381239-5983-52ec-aef0-f8ee9d203d89` |
| `MaskUiAtlas.spriteatlas.ron` | `a7ba17fa-fa14-5c9f-a7f2-2c43abd96c11` |
| `scenes/Main.mscene.ron` | `3cd88c91-abde-58ba-93c1-39a8d5a9bba9` |
| `scenes/WorldTilt.mscene.ron` | `4f1c1677-9336-5f88-9e33-af31a4c84fa2` |
| `repros/mask_flow.ron` | `0abeaa73-d9cd-5537-b49c-1a2f4d28dad2` |
| `repros/truth-1280x720.json` | `fc3e8eb9-144e-5cdf-8153-9cee1a9b3156` |
| `repros/truth-960x540.json` | `50e6bba4-7744-5410-87d4-201d706ab306` |

**夹具静态检查通过，待双端候选验证。** 基线 `59977ba` 缺少 `UiMask` 场景字段，且 `SpriteAtlas::load` 仅允许 2～8 px 内边距。保留规格的 0 px 压力用例。上游归档和零内边距导入合入后，交 `task_3f81d152` 在同源候选运行 Editor `--nographics --verify-canvas-image-mask` 与 Player `--headless-capture`。两档颜色及命中按 JSON 对账，另行核对 WorldTilt 五点、运行时失效与 CGE 联验。

补跑本机 Debug Player 阴性对照。二进制 SHA-256 为 `a250022c854c6a30ed0a9cddf4622351ebdbc7ee783f875b2014cd57da4f3707`。进程退出 `0` 并完成 21 个帧项与 `1280×720 → 960×540` 缩放，功能对账失败。实测 18 次点击，第 21 步落到 `Btn_LeakedIfOpen`，D1 终态 `(600,396)` 为 `[255,0,0,255]`，真值为 `[0,128,255,255]`。复现时将 `$out` 设为 `tmp/docs-artifacts/canvas-image-mask/task_478eb222`，使用以下命令。

```powershell
python -B scripts/generate-canvas-image-mask-fixture.py --out "$out/native/assets/canvas-image-mask"
& G:/work/github/MEgine/target/debug/me-player.exe --project "$out/native" --scene assets/canvas-image-mask/scenes/Main.mscene.ron --width 1280 --height 720 --headless-capture "$out/baseline-player.png" --frames 0 --canvas-event-script assets/canvas-image-mask/repros/mask_flow.ron
```

Debug CLI 的 `crew-build -- G:/work/github/MEgine/target/debug/me-cli.exe cook "$out/native"` 在队列中取消，包装器退出 `-1`。零内边距门禁结论来自基线 `SpriteAtlas::load` 的源码检查。

## task_676ed198 · Canvas 图像遮罩 0 px 图集 Cook 与加载

- 按 `docs/designs/canvas-image-mask.md` §3.2、§6.1 接通 `417b4afb39c5002bdbc0d087a9a5ffa55f7e4e91` 的 `MaskUiAtlas`。`crates/me-asset/src/sprite_atlas.rs` 的加载、写入及草稿校验共用 0 或 2～8 px 规则。`crates/me-editor/src/sprite_atlas_ui.rs` 与 `sprite_atlas_ui/draft.rs` 同步接受 0。缺省 2 px，1 px 仍属非法。打包沿用原页布局和边缘扩展算法，Canvas 复用现有半纹素钳制。
- `scripts/verify-canvas-image-mask-atlas.py` 从指定提交提取原夹具，在三个隔离工程实际 Cook 0／2／8 px 版本，并用 Player 无头验证真实页、切片范围和边缘像素。运行验证使用独立探针场景，原夹具 Main／WorldTilt 和完整交互真值由 `task_3f81d152` 验收。零内边距修正供 `task_78a46785` 与 `417b4af` 一起纳入集成候选。

- 定向结果为 **通过**。0／2／8 px 三次 `me-cli cook` 和三次 `me-player --headless-capture` 均退出 `0`。每档发布一页，切片 1／2／3 均在 Player 绑定页 0 的同一 GPU 纹理。0 px 页中金环右缘紧贴品红，金环下缘紧贴菱形上缘。金环最右像素为 `[255,200,0,255]`，菱形上缘前两行探针为背景 `[24,28,36,255]`。三档 768×288 RGBA 帧逐字节相同，SHA-256 为 `b28c77e957c1ece75806f512d63748e8dc3bcda664f3d904d66ab240ac3fdf43`。
- 受管 Debug 构建、Editor 快检及定向脚本均退出 0。实际命令如下，输出目录需使用尚未创建的路径。

```powershell
cargo build --locked -p me-cli -p me-player --message-format short
cargo check --locked -p me-editor --message-format short
crew-build -- python -B scripts/verify-canvas-image-mask-atlas.py --cli "$env:CARGO_TARGET_DIR/debug/me-cli.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --out tmp/docs-artifacts/canvas-image-mask/task_676ed198/verified
```

共享仓回执为 `tmp/docs-artifacts/canvas-image-mask/task_676ed198/receipt.json`，SHA-256 为 `cb482a43167481fbe6cfda4ccc3f6d448dfa5297e4cdb0243b00e7a523716213`。回执记录六个进程的完整命令、退出码、切片页坐标、像素和二进制指纹，同目录保留 Cook 与 Player 日志。

## 第 183 次调度｜受阻分支交付复核

复核 `rewrite/v2@599c628` 的本地与远端 Git 祖先关系，四项候选均已纳入。沿用各任务既有回执，保留原失败和待测记录。

| 任务 | 纳入的候选 | 已验证范围与结果 | 待测或后续记录 |
| --- | --- | --- | --- |
| `task_478eb222` | `417b4af` | 14 个生成文件两次一致，七对资产及两档事件真值静态检查通过。历史 Debug 对照 18 次点击，保留第 21 步泄漏失败。 | `task_3f81d152` 的 `f926fc8` 双端复验已补齐，双端各 17 Click／2 Cancel。 |
| `task_1b5490a4` | `6100510` | 夹具复核 49 个样本匹配，21 步真值对账及 CGE 对账器 11 项自测通过。证据为 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_1b5490a4/recheck-417b4af/receipt.json`。 | `task_3f81d152` 已补齐双端离屏及 CGE 联验。原生 IME、跨窗释放见 `task_0400124b` 待测记录。 |
| `task_676ed198` | `ce8c5c3` | 0／2／8 px 三次 Cook 与三次 Player 离屏均退出 0，三档全帧逐字节一致。证据为 `tmp/docs-artifacts/canvas-image-mask/task_676ed198/receipt.json`。 | 原夹具 Main／WorldTilt 和交互由 `task_3f81d152` 的双端复验覆盖。 |
| `task_c70de63c` | `e12af63` | WebGPU Debug 生产导出 10/10 通过，六项缺损均退出 3，Edge 启动派发通过。证据为 `tmp/docs-artifacts/testing-batches/animation-clip-events/task_c70de63c/webgpu-r2/receipt.json`。 | Release 三端最终判定沿 `task_51e958a6`，保留已有结果与定向待测项。 |

## Canvas 遮罩 Alpha 驻留与 CPU 采样（`subtask_0c924f28`）

- 基线 `42cfd2c`。`crates/me-render/src/sprite_assets.rs` 的 `SpriteAssets::resolve_with_alpha` 返回实际绘制绑定、采样来源和上传数据的逐行原始 Alpha，每像素一个字节。源图按文件指纹重载，图集按发布页更新。同页切片共享字节，帧可持有独立快照。
- `crates/me-ui/src/{lib.rs,image_mask.rs,image_mask/tests.rs}` 提供 `canvas_mask_geometry`、`CpuMaskSampler` 和 `effective_alpha_cutoff`。绘制与命中可消费同一组分块，采样接口使用绑定的 `texture_size`、`rect_px` 与 `filter`。输入为左上原点坐标，局部 Y-up 点使用 `[x, -y]`。
- 定向命令为 `cargo test --locked -q -p me-ui --lib image_mask::tests` 和 `cargo test --locked -q -p me-render --lib sprite_assets::tests::sprite_alpha_follows_source_atlas_and_fallback_bindings`。后者的夹具随测试清理，路径为 `tmp/docs-artifacts/sprite-alpha-*/`，用例位于 `crates/me-render/src/sprite_assets/tests.rs`。
- 定向检查通过，`me-ui` 4/4，`me-render` 无窗口 1/1。`python -B scripts/check-arch.py` 通过，保留基线的 20 个文件行数软警告。
- 零间距邻片由纯算法用例覆盖。生产图集门禁实测拒绝规格 §6 的 `padding_px: 0`。在驻留用例的 `SpriteAtlas { entries, ..Default::default() }` 中加上 `padding_px: 0` 后重跑上面的 `me-render` 命令，可复现 `Padding is 0 px; enter an integer in 2..=8 px`。驻留用例使用当前允许发布的图集配置。
- 待批次验证 Editor／Player 的模板绘制与命中一致性，重点覆盖画布逆投影、像素对齐、几何接缝以及图集热更新后命中帧的绑定同步。

## CGE Inspector、交互草稿与 Scene 导引（`subtask_731afb5a`）

基于固定规格 `02f46e2`，候选接入场景事务与 Prefab 契约 `821fc94`，本单提交范围为 `crates/me-editor/src/` 与此台账。控件主体位于 `inspector_graphic_effects.rs` 和同名子目录。可按 `Add2D_Shadow`、`Add2D_Outline`、`CgeOffsetX`／`CgeOffsetY`／`CgeWidth`、`OpenColor_UiShadow`／`OpenColor_UiOutline` 和 `scene_view::cge::` 定位。

- `cargo test --locked -q -p me-editor cge_editor_` 6 通过、0 失败，退出 0。880×640 停靠树的 200 px Inspector 内容净宽 184 px，控件零重叠、零横溢且中心命中。覆盖 Tab／Shift+Tab、Enter 打开取色器与 Esc 返焦，非法数字／颜色保留最后合法预览，负零规范化，Reset 和 Undo 恢复异常值。
- 同组回执覆盖拖动松手单笔、Esc／失焦／跨窗口／切选取消及迟到松手、Play／Stop 恢复、双实例 Offset 覆盖共键、字段与整组件分别还原、Game UI 树零 Scene 导引。共享输入回归 `cargo test --locked -q -p me-editor image_fill_` 8 通过、0 失败，退出 0。
- 两条命令复用主工作区 `target/`。日志位于 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/subtask-731afb5a/editor-tests.log`。待固定渲染候选完成 CGE-UE-01～06 全矩阵，包含 CGE-UE-04 的源传播与保存重开、CGE-UE-05／06 像素和双端对账，以及系统规格性能预算。200 px 签收需记录原生 DPI，局部预览与合成风险随渲染单覆盖。

## Canvas 投影与描边共享绘制（`subtask_e9ae816c`）

- 基于 `02f46e2`。`me-ui-bridge/src/canvas_draw` 复用 Image 区域和 Text 字形，在 CanvasGroup 与祖先裁剪之前收集每宿主覆盖。`me-gpu/src/ordered_quad/canvas_effect` 生成共享覆盖图并过滤描边，按 Shadow → Outline → 原图保序。`me-render/src/frame_2d.rs` 记录每目标样本、临时显存、空覆盖、颜色层、pass 及预算旁路。冻结基线缺少组件定义，`me-scene` 通过独立提交提供字段和校验契约，场景归档和事务由集成单承接。
- 局部命令为 `cargo check --locked -p me-ui-bridge --message-format=short` 及 `cargo test --locked -q -p me-ui-bridge --lib canvas_graphic_effects_local_coverage_and_order_offscreen -- --nocapture`。[快检回执](../tmp/docs-artifacts/testing-batches/canvas-graphic-effects/subtask_e9ae816c/receipt.json)
- 待合入 Canvas UiMask 模板路径后核对祖先模板只读，以及自身遮罩隐藏或在父深度先画效果的顺序。冻结基线只有矩形 ClipChain。CGE-01～06 的固定候选双端像素、旧档与默认／满参数／压力组 Release 性能由集成批次执行。性能风险集中在多字形宿主的二次提取和满宽过滤。

## Canvas 投影与描边夹具与对账器（subtask_d57edb48）

- 基于 `02f46e205`，提交 `assets/canvas-graphic-effects/` 与 `scripts/{canvas-graphic-effects-fixture,verify-canvas-graphic-effects}.py`。包含 35 对资产／侧车、28 个 RON 场景、30 个捕获任务及 51 个任务／尺寸组合。像素真值使用 320×180 与 1280×720，Inspector 使用 880×640／200 px。固定 GUID、稳定节点 ID、共享输入回放、旧 MSCENE30 RON／BIN 和双实例用于集成接线。
- 证据根为 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/subtask-d57edb48/`。生成器字节核对、Python AST、配对检查和 `--fixture-only` 均退出 0。`--self-test` 退出 0，其中正例退出 0，10 个负例各退出 1。负例覆盖整数像素、半透明与纯 Alpha 差、Scene ROI、Gizmos、图集邻片、预算越界、负零、漏交旧档和合成证据误交。合成回执 SHA-256 为 `69fc47a2a8a8d23a12df1d67c61177711fcf1d916aeb4fd375a123072141801e`。
- 固定基线 Debug Player 实际离屏冒烟退出 0。12 次捕获各退出 0，两档旧 RON／BIN RGBA 零差，四组按钮回放、四处投影内点通过。首轮因夹具按钮未启用射线命中退出 1。更正后复跑回执 SHA-256 为 `fddf4469e54d1da0030a2ccbfdf33c3978d7f168793d01756d195c4c721547cf`。旧归档 SHA-256 为 `099ccd7e86ae7716e0e8d20790a955f0caec2507e468b7f468b4395bca1a6d11`。

| 定向命令（`$e` 指证据根） | 退出码 | 证据 |
| --- | ---: | --- |
| `python -B scripts/canvas-graphic-effects-fixture.py` | 0 | `generator-final.log` |
| `python -B scripts/verify-canvas-graphic-effects.py --fixture-only --out "$e/delivery-fixture"` | 0 | `delivery-fixture/receipt.json` |
| `python -B scripts/verify-canvas-graphic-effects.py --self-test --out "$e/delivery-self-test"` | 0 | `delivery-self-test/receipt.json` |
| `npm run check:asset-meta` | 0 | `asset-meta-final.log` |
| `crew-build -- python -B "$e/baseline-smoke.py" . <冻结DebugPlayer> "$e/baseline-smoke-confirm"` | 0 | `baseline-smoke-confirm/receipt.json` |

待集成批次用同一候选冻结 Release Editor／Player，按夹具 README 生成 `captures.json`，执行 `python -B scripts/verify-canvas-graphic-effects.py --compare <captures.json> --candidate <完整SHA> --out <证据根下的新目录>`。CGE-UE-01～06 各自登记实测结果，覆盖 Inspector 窄栏和事务、Prefab 往返、遮罩模板、文本链接、Scene ROI 与双端 RGBA。预算组另录 120 帧预热、300 帧采样、关闭基线、峰值与压力旁路。运行风险集中在双端投影和图集一致性、遮罩显隐以及压力组接纳顺序。

## Canvas 投影与描边集成（`task_6cb0982d`）

- 从 `59977ba` 固定系统和 UE 规格到 `02f46e2`。系统 blob 为 `2f78857b0ddfbd6e862ff99aa8c05003b6e8b980`，UE blob 与 `bd84ee1` 一致。合入归档 `821fc94`、Inspector `425dd41`、共享绘制 `cc5e9df` 和夹具 `116b3f0`。绘制提交复用集成后的正式组件契约。
- `crates/me-scene/src/format`、`canvas_transaction.rs` 和 Prefab 字段注册保留 MSCENE30／旧 RON 默认并写入 MSCENE31。`crates/me-ui-bridge/src/canvas_draw` 与 `crates/me-gpu/src/ordered_quad/canvas_effect` 复用 Image 与 Text 覆盖、投影和矩形 ClipChain，按 Shadow → Outline → 原图保序。`crates/me-editor/src/inspector_graphic_effects` 提供草稿预览、命中、事务与取消，Scene 引导独立于 Game。
- `crates/me-editor/src/headless_canvas_graphic_effects.rs` 新增 `--nographics --capture-canvas-graphic-effects`，通过生产路径记录 Scene／Game、事件检查点和预算计数。物化与图集使用独立工程。图集夹具采用生产烘焙允许的 2048 px 页上限，实际验证切片 1／3／6 的 sRGB 页和子矩形绑定。两处 4× 边缘探针按对应像素中心计算。原容差保持，回执保留首轮原始失败。
- Debug 硬件为 AMD Radeon RX 6800 XT／Vulkan。首轮对账退出 1，334 项中 26 项失败。确认轮对账退出 1，340 项中 320 项通过，剩余 20 项均在 `mask_shown`、`mask_hidden`、`mask_control` 或其阴性对照。确认轮 56 条捕获／回放命令均退出 0。

| 用例 | 定向实测 | 待补项 |
| --- | --- | --- |
| CGE-UE-01 | 单 Image／Text、缺宿主、双宿主、Canvas 外及宿主休眠／恢复、效果事务和 Undo／Redo 定向通过 | 同源 Release 复验 |
| CGE-UE-02 | 880×640 停靠树、200 px 栏、184 px 净宽、热区中心点击、窄栏边界及取色器键盘操作定向通过 | 原生 DPI 和实际逻辑宽度回执 |
| CGE-UE-03 | 非法数值及 RGBA 草稿、最后合法预览、负零、Reset、异常值 Undo 定向通过 | 同源 Release 复验 |
| CGE-UE-04 | 拖动单笔、取消、Play／Stop、双实例键、源传播和往返定向通过。两档链接／无源物化及旧 RON／BIN 在双端各自零差 | 正式工程的编辑、保存重开操作回执 |
| CGE-UE-05 | 层序、关描边、矩形裁剪、后绘同级像素通过。两档效果／对照各有 4 个输入检查点，每端合计 16 个通过 | 正式回执中的文本链接命中观察 |
| CGE-UE-06 | 51 对 Editor Game／Player 全帧、两档 Scene／Game ROI、Game 选中／Gizmos 对照和两档散图／图集均为 0 LSB。独立 Shadow Alpha 为 16/255 | 祖先 `UiMask` 模板、隐显与孔径 20 项失败。基线缺少 `UiMask`、`MaskPush` 和 `MaskPop` 运行路径 |
| CGE-06 | 关闭组样本、临时显存、效果层和 pass 均为零。压力组 3,830,912 样本，15,323,808 B，8 宿主旁路，原图 ROI 通过 | 同源 Release 按 120 帧预热、300 帧采样执行 CPU／GPU p95 和诊断去重门槛 |

命令、退出码和二进制指纹见 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/task_6cb0982d/reproduce.md`。从本集成检出的同名证据目录读取 `debug-matrix-r1/debug-comparison.json` 与 `debug-matrix-r2/debug-comparison.json`。确认轮回执 SHA-256 为 `c2e08b5a67633b753601201931dfe10b7ca28e87ce3ac88f6cb08e09068f64db`。夹具复生成对比、35 对资产侧车、对账器正反例、WASM 类型检查、架构、暂存区资产配对及差异检查均完成，退出 0。同源 Release 以同一候选继续执行，保留图像模板遮罩判据和两轮 Debug 回执。

## Canvas 图像遮罩组件与历史归档（`subtask_235ab021`）

- 基于 `42cfd2c`，固定 `docs/designs/canvas-image-mask.md` 至批准 blob `e40626880a43662fa104776def4f5caedd58fcf3`。`crates/me-scene/src/{canvas_controls,canvas_transaction,lib}.rs` 导出 `UiMask`、`MAX_UI_MASK_DEPTH`、`SerializedUiMask`、`EntityRecord::ui_mask` 与 `CanvasComponentEdit::UiMask`。
- `crates/me-scene/src/format/` 写入 `MSCENE32` 并冻结 `MSCENE31`。历史见证位于 `crates/me-scene/src/format/fixtures/`。`canvas_effects_v30.bin` 沿用 CGE 的旧写入器见证，SHA-256 为 `38c91d8549f2136953aed70f84c9490a6a5bce633efc763baccaeaca16838104`。`canvas_mask_v31.bin` 由 `42cfd2c` 的 `encode_scene_bin` 生成，以旧 RON 为输入并在 Label 上写入 Shadow（禁用、偏移 `[-7, 12]`）和 Outline（宽度 `3.5`），SHA-256 为 `a94a179aab33e91c9bee78f1403b49576aa03a8620466ecb061da252ed41f354`。
- 本次快检 `cargo test --locked -q -p me-scene --lib format::` 139 通过、0 失败，覆盖历史 BIN／RON、新档往返、链接 Prefab 字段还原、组件与子树撤销重做，以及作者快照的持久 ID、RectTransform 和历史栈恢复。`python -B scripts/check-arch.py` 退出 0，报告 20 条文件行数软警告。
- 待集成批次在同一候选执行离屏 Editor／Player 遮罩验收，核对 `UI > Mask`、Play／Stop 的 `scene_dirty` 与历史恢复，以及旧版矩形裁剪、CGE 投影描边和双端像素／事件真值。归档风险集中在版本升序及后续共享裁剪接线。

## Canvas Stencil8 绘制与截断回放（`subtask_755687c3`）

- 基于 `42cfd2c` 实现[图像遮罩规格](designs/canvas-image-mask.md) §2、§3.3、§7 的渲染侧契约。图元入口为 `crates/me-gpu/src/ordered_mask.rs` 的 `CanvasMask::new(projected_pieces, alpha_cutoff)?.pair(parent_depth, show_graphic)` 和 `ordered_quad/primitive.rs` 的 `OrderedPrimitive::with_stencil_depth(depth)`。共享 Canvas 将同一对边界插入子树前后，给宿主效果、同实体文本与后代颜色传入各自的只读深度。
- `crates/me-render/src/frame_2d.rs` 在 Overlay、Camera、World 共享通道中按需清零 Stencil8。常规帧使用 `Discard`，调试帧使用 `Store`。Frame Debugger 以 `canvas_mask_push`、`canvas_mask_pop` 记录边界，通过 `InspectAttachmentKind::Stencil` 回放 `canvas_mask_stencil`。模板深度 0～8 映射为 0～255 的灰阶。
- 局部命令为 `cargo check --locked --offline -p me-render --message-format=short` 和 `cargo test --locked --offline -q -p me-render --lib canvas_stencil8_orders_masks_and_inspects_replay_without_color_side_effects -- --nocapture`。测试位于 `crates/me-render/src/frame_debugger/canvas_mask_tests.rs`，覆盖多页边界原子性、重叠分块、源 Alpha 阈值、八层回零、隐显、效果色层只读和无遮罩附件旁路。
- **局部通过。** `me-gpu`、`me-render` 单包类型检查和架构门禁通过。AMD Radeon RX 6800 XT／Vulkan 无头定向测试 1 通过、0 失败，耗时 1.38 秒。Overlay、相机平面和旋转世界平面的常规捕获与末步回放颜色差均为 0 LSB。并行工作树覆盖共享缓存时，在 `crew-build` 队列内刷新本工作树的 `me-gpu/src/lib.rs` 与 `me-render/src/lib.rs` 时间戳后执行同一定向测试。
- **待集成批次验证。** 共享 Canvas、Inspector、Frame Debugger 面板及夹具接线后，在同一候选上执行 IM-01～14、CGE-03 和 CGE-UE-06。主要联调风险为源图效果及同实体文本的模板深度、图集回退和双端冻结时的资源一致性。

## 共享 Canvas 遮罩树、输入与 CGE 接线（`subtask_4ae13edc`）

- 基于 `42cfd2c` 合入 `e3ff000`（归档）、`7e2f97c`（Stencil8）及 `e1374f6`（Alpha 驻留）。`crates/me-ui-bridge/src/` 的遮罩链与现有矩形裁剪正交。绘制、命中和捕获可见性共用 Sprite 分块、Alpha 阈值和投影。资源缺失或第九层闭锁时跳过子树，恢复后重新进入正常深度。Dropdown 在模板归零后绘制，宿主全裁空时关闭。
- `crates/me-ui-bridge/src/canvas_draw/` 复用 CGE 覆盖提取及投影。可见遮罩源 Image 的效果读取父深度，同实体 Text 与后代效果读取各自深度。GPU 模板片元与 CPU 采样均读取原始 Sprite 的 mip 0。`crates/me-editor/src/canvas_preview.rs` 和 `crates/me-player/src/presentation.rs` 发布同一 Sprite 绑定及 Alpha 快照，Player 对仅作 Canvas 图形用途的失效 Sprite 继续启动。
- `cargo test --locked -q -p me-ui-bridge --lib canvas_` 84 通过、0 失败，覆盖捕获取消、IME、Dropdown、旧矩形裁剪、图形效果和投影视图。离屏断言核对 2 对 Push／Pop、CGE 深度 1／2、CGE 模板零写入、隐藏源图和下层命中。`cargo test --locked -q -p me-render --lib sprite_assets::tests::sprite_alpha_follows_source_atlas_and_fallback_bindings` 1 通过、0 失败，验证默认内边距的图集、源图及回退绑定。
- `cargo test --locked -q -p me-player player_image_mask_missing_slice_blocks_subtree_and_rebind_recovers` 1 通过、0 失败，使用真实 PNG 与 sidecar 核对 Player 无头启动、缺失切片的结构化诊断、重绑后只命中有效 Alpha。`cargo check --locked -p me-editor --message-format=short` 与 `cargo check --locked -p me-player --message-format=short` 通过。`python -B scripts/check-arch.py` 通过，保留 19 条文件行数软警告。
- **零内边距图集 Cook 失败。** 从 `417b4af` 提取 `assets/canvas-image-mask/` 下的图集、纹理及 sidecar 至 `tmp/docs-artifacts/canvas-image-mask/subtask_4ae13edc-padding-0/project`。执行 `crew-build -- (Join-Path $env:CARGO_TARGET_DIR 'debug/me-cli.exe') cook tmp/docs-artifacts/canvas-image-mask/subtask_4ae13edc-padding-0/project` 退出 1。`crates/me-asset/src/sprite_atlas.rs` 的 pack 校验仅接受 2～8 px，拒绝规格夹具的 `padding_px: 0`。共享 Debug CLI SHA-256 为 `340f856549aa7393590d448190b55514becc6bec29bba1d48b22dd2e786b4b36`，同目录 `cook.log` SHA-256 为 `17ad59c933820bf2d98579c3b4fd274cc9689024dccde26082baa5506866f484`。需图集导入修复后复验紧邻子图的 GPU 双线性采样。
- **待同源 Release 批次验证。** 由 `task_3f81d152` 在同一 Editor／Player 候选上执行 IM-01～14、CGE-03 和 CGE-UE-06。重点核对三投影视图的模板截断、模板归零、隐藏源图差分、真实图集边沿和输入回执。

## task_78a46785 · Canvas 图像遮罩共享运行时集成

- 从 `59977ba` 合入 `1b2dba081f64ae1b9e2d1977e1376036bf7ed47d`。其历史包含 CGE `42cfd2c`、归档 `e3ff000`、模板 `7e2f97c` 和 Alpha 驻留 `e1374f6`。候选同时纳入原夹具 `417b4af` 与零内边距图集 `ce8c5c3`。采用 `docs/designs/canvas-image-mask.md` §2～5、§7，规格 SHA-256 为 `d1d95c79cc222fbcb5c64547bacf5febf9a4a6b214c9006b2d4a4723823c8179`。
- `crates/me-scene/src/{canvas_controls.rs,canvas_transaction.rs,format/}` 暴露 `UiMask`、事务及归档。先纳入 MSCENE31 的 CGE 布局，再写 MSCENE32。`format/fixtures/canvas_effects_v30.bin` 与 `canvas_mask_v31.bin` 的旧写入器见证均收入候选。
- `crates/me-render/src/sprite_assets.rs` 与 `crates/me-ui/src/image_mask.rs` 共享实际绘制来源和原始 Alpha。`crates/me-ui-bridge/src/{canvas_mask.rs,canvas_pointer.rs,canvas_draw/}` 把遮罩树、命中、捕获状态与效果绘制接入同一裁剪语义，并通过 `CanvasFrame::diagnostics()` 暴露遮罩诊断。`crates/me-gpu/src/ordered_mask.rs` 与 `crates/me-render/src/frame_debugger/` 提供成对模板流和 `canvas_mask_stencil` 截断附件。
- 静态夹具检查 `python -B scripts/generate-canvas-image-mask-fixture.py --check`、`npm.cmd run check:asset-meta`、`python -B scripts/verify-canvas-graphic-effects.py --fixture-only` 分别退出 `0`。当前零边距 Cook 和烘焙页探针沿用 `task_676ed198` 的同修正回执。

| 定向命令 | 实际结果 |
| --- | --- |
| `cargo test --locked --offline -q -p me-scene --lib canvas_mask -- --nocapture` | 退出 0，6 项通过。MSCENE30／31 历史读取、MSCENE32 与事务往返 |
| `cargo test --locked --offline -q -p me-ui-bridge --lib image_mask -- --nocapture` | 退出 0，6 项通过。第九层闭锁恢复、透明孔、旋转逆投影、失效／滚轮／拖动取消、IME／浮层和 CGE 模板归属 |
| `cargo test --locked --offline -q -p me-render --lib canvas_stencil8_orders_masks_and_inspects_replay_without_color_side_effects -- --nocapture` | 退出 0，1 项通过。Vulkan 离屏验证八层模板配对与归零、显隐、效果只读及截断模板读取 |
| `cargo test --locked --offline -q -p me-player --bin me-player player_image_mask_missing_slice_blocks_subtree_and_rebind_recovers -- --nocapture` | 退出 0，1 项通过。缺片闭锁、有效切片重绑恢复 |
| `cargo check --locked --offline -p me-editor --message-format=short` | 退出 0 |

输入／CGE 和 Player 首轮共享缓存提供了旧接口，均退出 `101`。在受管队列内刷新本工作树相关 crate 入口的文件时间后，仅复跑两个失败用例，均退出 `0`。实际命令、首轮退出码、复跑状态和日志见共享仓 `tmp/docs-artifacts/canvas-image-mask/task_78a46785/`。该提交交给 `task_ba011f6d` 接入 Inspector、Scene 探针与模板检视，并供 `task_3f81d152` 在同源 Release 候选上复验 IM-01～14 和 CGE-03／CGE-UE-06。

### 复审补件 · 两种 MSCENE31 与统一写入

- 在 `a8403cc` 上合入粒子碰撞 `1d6d721`。`crates/me-scene/src/format/{binary.rs,legacy/}` 对 CGE 和粒子两种 MSCENE31 布局分别解码并验证原字节重编码。两种布局都可认领且解出不同场景时拒绝该档。保留 MSCENE30 和遮罩候选 MSCENE32，统一使用 MSCENE33 保存投影、描边、UiMask 和粒子碰撞。
- `docs/designs/sprite-atlas-pixel-perfect.md` 和 `docs/designs/sprite-atlas-pixel-perfect-ue.md` 对齐 `SpriteAtlas` 校验，允许 Padding 为 0 或 2～8 px，默认 2 px。
- 沿用 `a8403cc` 已核对的 14 项定向结果，原回执 SHA-256 `95a4e4d3f664b21c054c77d175b33ff8d38e6444472676bcbee945822218c700`。证据目录为 `tmp/docs-artifacts/canvas-image-mask/task_78a46785/dual-v31/`，本轮限于受影响的归档和 Editor／Player 接线。

| 固定样本（`crates/me-scene/src/format/fixtures/`） | 来源 | SHA-256 |
| --- | --- | --- |
| `canvas_mask_v31.bin` | `42cfd2c` 原写入器，沿用已核对的 CGE 见证 | `a94a179aab33e91c9bee78f1403b49576aa03a8620466ecb061da252ed41f354` |
| `particle_collision_v31.bin` | `1d6d721` 原写入器，输入为原分支的 `assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron` | `04cb31b324d9411e616ee99196836f64391e3c62a2d6ed9c26c82a0ef5cc7af5` |
| `canvas_mask_v32.bin` | `a8403cc` 原写入器，使用原 Canvas 夹具并加入指定 UiMask 值 | `1cc223393d46e870148d9568c8aa3ca92a0321ec3b270ff3415cbd1f687dfbc7` |
| `canvas_effects_v30.bin` / `particle_collision_v30.bin` | 两条分支保留的前代见证 | `38c91d8549f2136953aed70f84c9490a6a5bce633efc763baccaeaca16838104` / `ad4b34d96b2cb5c12387727296525d0c4801157058ac58de366b5c65bb971e4f` |

- 在 `git archive` 生成的历史源码副本中，使用回执目录的示例执行 `cargo run --locked --offline -q -p me-scene --example write_v31` 和 `cargo run --locked --offline -q -p me-scene --example write_v32`。两条命令最终均退出 `0`。旧 MSCENE32 写入器首轮命中共享缓存旧 Stencil 接口，退出 `101`，在受管队列刷新对应源码时间戳后定向重跑通过。
- `cargo check --locked --offline -p me-editor --message-format=short`、`cargo check --locked --offline -p me-player --message-format=short` 均退出 `0`。提交门禁的资产侧车检查退出 `0`，架构检查 0 错误、19 项文件长度提示。
- `cargo test --locked --offline -q -p me-scene --lib -- canvas_mask_reads canvas_mask_roundtrips_new_scene particle_collision_frozen_mscene30` 退出 `0`，5 通过、0 失败。两种 MSCENE31 均经 `decode_scene_bin` 读入并逐字段核对投影、描边和粒子碰撞。两份 MSCENE30、旧 MSCENE32 和统一 MSCENE33 往返通过。新档同实体保存 UiMask、投影、描边与粒子碰撞，测试核对二进制、RON 及 ECS 恢复。
- 代码候选 `8d07c1d80fa66472d26b1f7449a7e5f6d02f8906`。实测回执 `tmp/docs-artifacts/canvas-image-mask/task_78a46785/dual-v31/receipt.json` 的 SHA-256 为 `f55ce428559f6d91196ed1988ca6f911aadc84c172349af7696743c01c647253`。供制作人复审后放行 `task_ba011f6d`。

### 与 rewrite/v2 合流复验

- 在任务分支合入平台 `rewrite/v2` 的 `2ceb90d`。`crates/me-editor/src/main.rs` 同时保留 CGE 和动画事件的无头入口。`crates/me-editor/src/scene_ops.rs` 在共用 Play 启动入口取消 CGE 草稿，沿用启动脚本成功后派发初始动画事件的顺序。
- 沿用 `a8403cc` 的 14 项定向结果。合流后复算上述五个归档见证的 SHA-256 并与签收回执比对。按上一节命令复跑归档 5/5 通过，Editor、Player 单包检查均退出 `0`。日志及逐条命令在 `tmp/docs-artifacts/canvas-image-mask/task_78a46785/merge-2ceb90d/`。
- `task_ba011f6d` 以已签收的 `0e41302` 为接线基线，按遮罩 UE §2～5 交付。编辑器接线签收后，由 `task_3f81d152` 冻结同源 Release，沿用已签收夹具与原版 CGE 对账器执行原矩阵和受归档合流影响的旧档复验。

## 2D CPU 子发射固定步、出生与预算（`subtask_de09fe6b`）

- `crates/me-vfx/src/{config.rs,sub_emitters.rs,runtime.rs,simulation.rs,simulation/}` 增加稳定记录引用、`trigger_only`、固定步出生及预算。`collision.rs` 保留首个有效命中，致死回退沿用碰撞求解器发布的终止点。普通出生先占容量，子请求按父层级和出生序号消费，预算尾部只推进目标序号。
- `crates/me-ecs/src/{lib.rs,scene_hierarchy.rs}` 公开 `SceneRecordId`。`crates/me-scene/src/record_keys.rs` 沿用同一组件，使运行时按当前场景记录投影。旧 `EmitterInput2D` 调用保持可用，独立预览使用 `sync_inputs_with_record_ids(inputs, [(record_id, key), …])`。对账使用 `capture_sub_emitter_trace(true)`、`sub_emitter_step()`、`sub_emitter_requests()`、`sub_emitter_births()` 与 `set_max_sub_emitter_births_per_step()`。每步回执中的 `alive` 为存活子粒子数，`rejected` 统计拒绝批次，`requested` 统计目标和位姿校验通过后的粒子数。没有稳定记录的临时来源在跟踪中以 `parent_id = None` 表示。
- 快检命令为 `cargo test --locked --offline -q -p me-vfx --lib -- --nocapture` 与 `python -B scripts/check-arch.py`。定向模块 `crates/me-vfx/src/simulation/sub_emitter_tests.rs` 覆盖二次命中致死、首击与终止点、初始重叠、查询截断、层级与 ordinal、Local／World 形状偏移、容量原因、普通发射优先、无补发、目标失效、单层、Stop 和 ECS 记录投影。无槽路径复用原碰撞、PCG 和旧轨迹测试。
- **单包快检通过。** `me-vfx` 39 通过、0 失败，包含新增定向用例 10 项。架构检查通过，有 19 项既有行数提示。主工作区回执 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/subtask_de09fe6b/me-vfx.log` 的 SHA-256 为 `4c1a6a7e7fb78cf1938440c019a59faf348ff1d17853cb92128b8f1653ede2a8`。
- **归档合流门禁失败。** `cargo check --locked --offline -q -p me-scene --message-format=short` 退出 101。`crates/me-scene/src/format/legacy/{v14.rs,v14/particle_v17.rs,v14/particle_v23.rs}` 的三处旧档转换器缺 `trigger_only` 和 `sub_emitters`，均报 E0063。由归档单补旧档默认值，并与冻结 MSCENE33 布局一起合入。回执 `me-scene-check.log` 位于同一证据目录，SHA-256 为 `d8df3d7955d2808780dcb219804b294cff5ce6149036d1ec8df8b818db3f94c6`。
- 合入时与粒子归档候选一起验证 MSCENE33 前序冻结、新版存盘和 Prefab 引用映射。待固定版本 Editor／Player 验证 SE-01～06 及预览 Stop 恢复，重点是两端逐步序号、会话预算和源记录重映射。

## 2D CPU 子发射场景与 Prefab 引用归档（`subtask_04a19e38`）

- 依赖 `ab63bd1` 的作者类型和共享 `me_ecs::SceneRecordId`。归档在 `crates/me-scene/src/format/` 写 `MSCENE34`，用 `17fc6d5` 的实际写入器生成并保留 `fixtures/subemitters_v33.bin`，同时保留 MSCENE31 碰撞读档见证。旧档缺省为空槽与 `trigger_only = false`。
- `particle_references.rs`、`record_keys.rs`、`scene_copy.rs` 和 Prefab 投影、事务路径共用作者记录 ID。普通场景保留坏槽，目标身份预留。模板拒绝跨边界目标，实例按独立映射投影两槽。跨场景剪贴板遇到复制树外的子发射目标时拒绝粘贴，防止相同数值的记录 ID 在目标场景误绑。
- 在同一源码组合上复跑 `cargo test --locked --offline -p me-scene --lib --message-format=short -q format::`、`particle_2d_transaction::` 和 `prefab_transaction::`，分别通过 150、5、7 项，均退出 0。覆盖保存重开、复制与重做、Play／Stop 快照、模板封闭、双实例隔离和同一会话中删除后恢复原身份。固定 Release 双端与旧轨迹归入 `task_d35f1849`。[命令与实测回执](../tmp/docs-artifacts/subtask_04a19e38/receipt.json)

## Hub 离线安装登记提交与重启恢复（`subtask_a0135951`）

- `crates/me-hub/src/{offline_install.rs,offline_install/,catalog.rs,install.rs}` 负责独立操作锁、暂存、包校验接线、身份冲突、登记及恢复。`crates/me-project/src/{publish.rs,publish/guard.rs,paths.rs,lib.rs}` 提供独占重命名、无跟随的文件访问和同卷目录文件 ID。`hub_projects.ron` 原子替换是唯一正式提交点。
- CLI／UI 共用 `preview`、`import`、`recover`。`check_manual_registration(&Catalog, &Install)` 供 `engine add` 在 Store 锁内复核。检查点 `Extracting`／`Verified` 可取消，`Renamed`／`Registered` 只用于观测。包指纹在流式校验完成时写入回执，载荷指纹在包清单解析完成时可用。
- 复现命令为 `cargo test --locked --offline -q -p me-hub --bin me-hub --config profile.dev.package.me-hub.debug=1 --config profile.dev.package.me-project.debug=1 offline_install::tests`。测试使用真实 ZIP、解压校验、目录标识和原子登记。成功发布场景注入角色结果，损坏载荷与不可运行的角色文件经过真实导入入口。三处中断使用无窗口测试子进程直接退出，父进程重复调用恢复并比较登记文件字节。
- **Windows 单包快检通过。** 在包校验候选 `bf57d80` 上 10 通过、0 失败。通过同载荷重压缩幂等、不同构建并存、登记写失败回滚、早到及迟到取消、三个中断点、可疑目录保全和重解析点隔离。主工作区回执 `tmp/docs-artifacts/testing-batches/hub-offline-install/subtask_a0135951/hub-offline-tests.log` 的 SHA-256 为 `47761f34f1d8da7eccab2051eefa5e5b14fd21279ebefdfb5130d1068b7287d9`。架构门禁通过。
- 待固定双构建候选验证 HI-01～07，重点为真 Editor／CLI／Player 身份、真实包导入与匹配 Ready，以及 UI 进度、取消和恢复回执。

## 2D CPU 粒子碰撞归档与编辑事务（`subtask_87ce0810`）

- 以 `746624d` 为基线，`crates/me-scene/src/format/` 冻结实际 `MSCENE24` 布局，保留旧 RON、无前缀 v2 和已发布二进制读档。该基线的碰撞写档版本为 `MSCENE25`。合入时须按已落地写档版本顺延，Canvas 字体候选 `0a0a2c7` 也占用 `MSCENE25`。
- 复用 `ParticleEdit::Replace`。`crates/me-scene/src/particle_2d_transaction.rs` 验证关闭态预配开启后的一次 Undo／Redo，以及同值／非法更新保留 Redo。`format/particle_2d_tests.rs` 核对无效 Prefab 拒绝前后的实体数、关闭态预配 RON／BIN 往返和 Reset 省略 `collision`。
- 在隔离工作树应用规格 §1.2 作者模型契约补丁后，`cargo test --locked --offline -p me-scene --lib --message-format=short -q format::` 通过 102 项，以同命令运行 `particle_2d_transaction::` 通过 5 项，均退出 0。旧档见证检查 MSCENE22 Canvas、MSCENE23 序列帧与 MSCENE24 相机字段，以及补入的关闭默认。
- 生产依赖复跑项保留在本批次。当前 `me-vfx` 缺 `ParticleSystem2D::collision`，直接运行候选退出 101（E0560／E0609）。集成正式作者模型后复跑两组命令，再交固定 Release 双端验收 `task_a98d2be4`。[命令、退出码与指纹](../tmp/docs-artifacts/subtask_87ce0810/rework/receipt.json)

## 2D CPU 粒子碰撞共享求解与编辑接线（`task_4c0ace14`）

- 在 `59977ba` 上合入只读扫掠 `4dfd008` 与归档事务 `f93165d`。`crates/me-physics/src/queries2d_sweep.rs`、`crates/me-vfx/src/{collision,simulation,runtime}.rs` 统一处理射线、圆盘、接触响应和发射器／会话预算。Editor、Player 和 Web Player 的粒子固定步在 2D 物理回写后、脚本物理事件前执行。
- `crates/me-scene/src/format/` 写入 `MSCENE31`，冻结 `MSCENE30` 及早期粒子布局。旧档补关闭默认。既有归档、保存校验和 `ParticleEdit::Replace` 事务继续用于新字段。`crates/me-editor/src/inspector_particle_2d_collision*` 与 `particle_preview*` 接入层位、滑轨、独立快照和 Scene 触点叠加，Stop 恢复暂停步号、种子、统计和 Contacts。
- `assets/particles-2d-collision/` 交付三份场景、固定 GUID 侧车、跨块瓦片及 CPU／像素真值。空曲线字面会触发既有保存校验，夹具省略曲线字段并使用恒定单位默认曲线。SeamTilemap 通过父 Grid 放置，保留瓦片本地单位矩阵和规格中的世界坐标。T5b 由验收入口在隔离工程改预算为 3。
- Debug 定向验证覆盖六项物理扫掠、29 项 VFX、132 项归档、五项事务和两项层级调度。两端离屏实测使用 AMD Radeon RX 6800 XT／Vulkan，五组 F0～F2 的 CPU 轨迹通过，五张 F2 抓帧全帧 RGBA 最大通道差均为 0。Editor 两轮各 32 个检查点，复跑轨迹及像素一致。T5 F2 为 4 查、2 命中、2 跳过、0 钳制，F3 触顶且无降级。T5b F2 为 3 查、2 命中、2 跳过、1 钳制，ordinal 1 停在 x=0.3999，vx=-30。
- 命令、退出码、首轮失败、指纹及 Debug 取证见 `tmp/docs-artifacts/testing-batches/particles-2d-collision/task_4c0ace14/`。`scripts/verify-particles-2d-collision.ps1` 以冻结的 Editor、Player 和旧基线两端抓帧目录为输入，执行固定步回放和 `assets/particles-2d-collision/verify.py` 硬门禁。正式同源 Release 双端与旧基线全帧零差交 `task_a98d2be4`，同候选原生走查交 `task_7609bf88`。

## 2D CPU 子发射触发夹具与逐步真值（`task_cb8ffccb`）

- [夹具说明](../assets/particles-2d-subemitters/README.md)、[独立逐步真值](../assets/particles-2d-subemitters/truth.json)覆盖 SE-01～06。入库 6 个场景及 6 个固定 GUID 侧车，登记 18 条新轨迹与 1 项旧轨迹控制。固定步、目标、会话三种容量限制各自预期 F2 请求／出生／丢弃为 3／2／1，F3 无补发，F4 在 `(2,4,0)` 出生 ord 3。断链、自引用、换序、目标容量及无碰撞槽共 5 种磁盘变体写入隔离目录。运行会话中的删除、恢复、停止、停用单列逐步操作。
- 本次快速检查通过。`python -B assets/particles-2d-subemitters/fixture.py --check`、`--stage <证据目录>/variants`、独立侧车／计数审计、`npm.cmd run check:asset-meta` 和暂存差异检查均退出 0。使用共享 Debug Player 的离屏 `--particle-2d-collision-report` 完成场景加载与 F0 空池检查 6/6。另复算 `task_a98d2be4` 冻结双端指纹，复用 `1d6d721` Player 从原始 `BudgetAndRegression.mscene.ron` 采集 F0～F5，退出 0。该次旧 RON 轨迹 SHA-256 为 `6fba3996b6b97cc8b6b0e3e22e05d9d5d2e7ca033ff6dac35884b8316426b650`。
- 证据路径为 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_cb8ffccb/`，命令与退出码见 `runs.json`，清单见 `fixture-audit.json`。真值 SHA-256 为 `8a59c348bbd6df26c50b9383c7d294523661ee571ee735931beebf05c282aab1`。待 `task_d35f1849` 在包含子发射实现的同源 Release 双端各跑两轮，完成新轨迹逐步对账、旧 BIN 兼容、动态身份恢复和 Edit／Play 会话恢复。

## Canvas 读屏共享语义与回放（`subtask_ebe0fbc4`）

- `crates/me-ui-bridge/src/canvas_a11y.rs`、`canvas_a11y/`、`canvas_replay.rs` 与共享 Canvas 输入、焦点、遮罩及控件通道提供 Overlay AccessKit 树、线程安全门禁、无载荷回执和兼容输入脚本的跨帧回放。[Editor 与 Player 接线和 RON 协议](designs/canvas-screen-reader-bridge.md)
- 单包无头验证 `cargo test -p me-ui-bridge --lib --message-format=short -q -- canvas_a11y:: canvas_focus_tests:: canvas_mask::tests:: canvas_controls_tests:: canvas_slider::tests:: canvas_toggle::tests::` 退出 0，38 项通过，其中新增读屏用例 7 项。覆盖四类控件和密码、阅读序、客户端偏移及 DPI、Alpha 裁剪和失效闭锁、焦点恢复、确认去重、滑条合并及 IME。夹具边界断言容差为 0.0001 物理像素。
- 合流待测为 Windows Editor／Player 同源离屏 SR-01～06，核对 Game 捕获、UIA 客户区换算和撤树、双端请求回执及真实事件计数。原生属性映射与 Narrator 双端由对应宿主及验收单核对。风险集中在宿主门控切换时序、坐标系转换和动作派发阶段。主程序在合流更新 `Cargo.lock`。

## Canvas 读屏共享 Overlay 夹具（`task_486772b9`）

- 范围为 `assets/canvas-screen-reader/` 和 `crates/me-ui-bridge/tests/canvas_screen_reader_fixture.rs`。双端共用 [SR-01～06 输入](../assets/canvas-screen-reader/repros/sr-truth.json)和[驱动约定](../assets/canvas-screen-reader/README.md)。`cargo test -q -p me-ui-bridge --test canvas_screen_reader_fixture` 无头通过 1/1，核对 RON、四组侧车、昵称从 32 px 裁到 24 px、隐藏／禁用／滚动后的焦点恢复和遮罩缺资源闭锁。`npm run check:asset-meta` 退出 0。结构检查覆盖 24 个用例、122 步及 PNG 透明孔和不透明边带。
- 待固定候选验证（`task_9dd47f47`）。同源 Windows Release Editor／Player 各从同一 JSON 回放适用用例，比较规范化语义节点、真实回调和回显，并复用 `python scripts/check-canvas-focus.py` 回归。宿主接线后确认离屏入口及候选命令。重点核对 DPI、同帧确认仲裁、驻留 Alpha 遮罩和窗口／会话迟到请求。证据写入 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/`。Narrator 实测由 `task_2ae2afaf` 承接。
- 合流复验基线为 `rewrite/v2@af29f1b`，实测合流提交 `1154df5`。原夹具和真值与 `7bc9a36` 字节一致，指定夹具测试再次无头通过 1/1，退出 0。日志位于 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_486772b9/1154df5/fixture-test.log`。

## Canvas 读屏固定 Windows 双端与语义机测（`task_9dd47f47`）

- **候选已冻结，机器验收未放行。** 从干净的 `6da5723be16d6d72361bd021574317d96674808c` 复用共享 target，执行 `cargo build --locked --offline --release --message-format=short -p me-editor -p me-player`，退出 0。两端 `--engine-info` 均为 Windows x64、退出 0。内嵌身份为默认开发 Build ID，候选提交由同次受管构建、构建前后 Git 快照及已冻结产物 SHA-256 关联。夹具及其静态测试与 `e1b16b2` 字节一致。
- SR-01 基线名称、角色、顺序、初焦、值和节点 ID 双端通过。**P1 放行阻断**为 Editor 物理语义边界偏移。150% DPI 的「开始」「音乐」宽为 150.4 px，Player 与真值均为 150 px。SR-05 图像遮罩「边」的 Editor x 为 350.4 px，Player 与真值均为 350 px。最小复现用冻结两端回放归档的 `sr-controls/tree.ron` 或 `reports/inputs/image-mask.ron` 与同名隔离场景，640×360，程序退出 0，边界断言失败。
- SR-02 三路径同帧确认、去重、Toggle 及组约束通过。SR-03 夹紧、无变化与非有限值拒绝通过。SR-04 编辑、只读、IME、两种长度密码的规范化树与日志负检通过。SR-05 的禁用、有效轮滚焦点回退与缺图遮罩闭锁通过。SR-06 窗口、视口守卫、换场景和 Editor Pause／冻结／Stop／外壳焦点回放通过。完整动态组件变异、逐回调载荷和原始 UIA TreeUpdate 尚缺正式证据。
- `python -B scripts/check-canvas-focus.py <冻结 Editor> <冻结 Player> <回执目录>/focus` 退出 0。每端 4＋47 步通过，四对画面差异像素均为 0。保留原回放及经校准的组约束、窗口、外壳及滚轮补跑；实际命令、退出码、候选、原报告和 SHA-256 位于 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_9dd47f47/release-6da5723/receipt.json`。同一 Editor 待放行后交 `task_2ae2afaf`。

## Canvas 图像遮罩固定双端候选与 CGE 联验（`task_3f81d152`）

- **验收未通过。** 源码 `ef9d952a0347a3e954c878ff0809894e77653558` 为干净工作树，Windows x64 Release 走共享 Cargo 队列，`cargo build --locked --release --message-format=short -p me-editor -p me-player -p me-cli` 退出 0。两端及 CLI 的 `--engine-info` 均退出 0。冻结路径、工具链、配置与三份 SHA-256 见 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_3f81d152/ef9d952/candidate.json`。
- Editor `--nographics --verify-canvas-image-mask` 通过 10/10。1280×720 和 960×540 共四对 Main／WorldTilt 全帧最大 RGBA 差为 0 LSB，49 个真值采样及 WorldTilt 双端命中通过。IM-12 截断 #6/#7/#8 的 Color0 改变像素为 0/9860/0，Zone C 模板深度 1→2→1→0，末帧模板全零。Release Editor 成功读取五份 MSCENE30／双 MSCENE31／MSCENE32 归档，沿用 `0e41302` 的 MSCENE33 精确往返回执。
- IM-01～09、IM-11～13 通过。**P1 IM-10／14** 共用失败点为 Player 原 21 步回放第 16 步。Editor 17 Click／2 Cancel，Player 17 Click／1 Cancel，泄漏按钮和取消目标均零点击。Player `--headless-capture --frames 0 --canvas-event-script` 进程退出 0，逐步对账失败。最小复现使用 `player/focus-grouped.ron`。将同一 Press 放到前一帧的 `player/focus-split.ron` 后实测收到 1 次 Host Cancel，零点击。Player 的 `crates/me-player/src/canvas.rs` `apply_frame` 先处理帧中任意 FocusLost，再跳过整帧的指针输入。
- CGE 双端 30 对全帧最大 RGBA 差为 0 LSB，分项 121/123 通过。三组 Frame Debugger 报告仅 Push／Pop 写模板，隐藏组效果层数为 0，`mask_hidden`／`mask_control` 两端两档全帧相同。**P1 CGE-UE-06** 原版 `--compare` 退出 1，`mask_shown` 两档的双端探针实测红色 `[255,0,0,255]`，旧真值为黑色 `[0,0,0,255]`。坐标为 320×180 的 (44,46) 和 1280×720 的 (178,186)。只关闭 Shadow 的隔离对照四点均为黑色，定位为遮罩源在父深度绘制的投影。按系统 §2.1／§7 复核旧探针预期，原真值维持原样。
- 历史确认轮原始 20 条失败明细未在可读存档中找到，本轮保留原汇总以及可复现的新断言结果，验收门禁保持失败。实际命令、退出码、证据路径和逐项结果见同一证据目录的 `receipt.json`、`im-result.json` 和 `cge-result.json`。候选可供定位，`task_0400124b` 的正式放行条件仍须满足。

### f926fc8 同源 Release 复验

- **本轮可执行遮罩范围通过。** `f926fc8` 与已冻结的 `6da5723` 仅相差本台账，均为干净检出。复算 Cargo.lock、Rust／Cargo 1.100.1、Windows x64 MSVC Release 配置、双端 SHA-256 和 `--engine-info`，复用同一次受管构建产物。候选及两端路径登记在 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_3f81d152/f926fc8/candidate.json`，SHA-256 `fab6e520d43a420ddf3f2d6b88b185f78c3c0449b67fff50a9bcb71a76fb893c`。`ef9d952` 首轮失败和通过回执原样保留。
- IM 的 Editor 离屏入口退出 0，10/10；逐步输入和透视命中 31/31，21 步均匹配。两端各 17 Click／2 Cancel。Step 15 为 Wheel，Step 16 为 Host，Step 17 切换到 960×540。grouped／split 均为零点击、一次 Host Cancel。1280×720／960×540 的 Main 和 WorldTilt 四对全帧最大差为 0 LSB，五份旧 BIN 读取和 IM-12 模板截断通过。
- CGE-03／CGE-UE-06 的 124 条当前断言通过。320×180／1280×720 共 30 对全帧最大差为 0 LSB，两档 MaskShown 的投影探针在两端均为红，独立关闭 Shadow 后均为黑。分主体层数两档均为 `0／0／0／1`，依次对应 ZeroFill、EmptyText、ZeroGroupImage、ZeroParameters。六组截断均为 Push／Pop 独占模板写入，效果写入零，Pop 无颜色变化，隐藏源 Push 无颜色变化。
- 当前 `--compare` 的 CGE-UE-06 判定通过。原版全组命令退出 1，记录的其他分组缺少本单范围外的观测。历史 20 条的原始索引仍缺失，按 `task_18023c95` 恢复了三种遮罩显隐／对照、孔径、隐藏颜色及模板零写入的断言范围，当前复验均通过。另保留 `task_caf3f237` 与 `task_b6c4a67f` 定向回执。实际命令、退出码、镜像与截断指纹及同一 Editor 的 `task_0400124b` 交接见该目录 `receipt.json`。

## Canvas 读屏共享语义与 Windows 宿主集成（`task_06544e33`）

- 合流范围为 `crates/me-ui-bridge`、`crates/me-editor`、`crates/me-player`、`Cargo.lock` 和 [Canvas 读屏规格](designs/canvas-screen-reader.md)。四类 Overlay 控件共享语义、焦点和动作通道。Windows Player 挂窗口根，Editor Game Play 挂现有 Game 分支。合流补足控件重新显现后的 ID 稳定性、旧授权失效以及 Editor 离屏回放的语义先发阶段。
- 合流代码 `87a1d5d` 的共享定向检查 `cargo test -q -p me-ui-bridge --lib --message-format=short -- canvas_a11y:: canvas_focus_tests:: canvas_mask::tests:: canvas_controls_tests:: canvas_slider::tests:: canvas_toggle::tests::` 通过 38/38。覆盖四类属性、裁剪和失效闭锁、焦点恢复、确认仲裁、旧请求拒绝及密码负检。Windows 双端单包检查 `cargo check -p me-editor --bin me-editor --locked --message-format=short` 与 `cargo check -q -p me-player --bin me-player --locked --message-format=short` 均退出 0。
- `cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc` 与 `python scripts/check-arch.py` 通过，结构检查有 20 项行数软提示。复用子单 Debug 双端执行[无窗口烟测](designs/canvas-screen-reader-bridge.md)，均退出 0，四类角色一致，昵称裁后高 `24 px`，点击 `0 → 1 → 2 → 2`，末值 `10`。历史 Debug 回执在 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_06544e33/baseline/`。
- 待批次验证由 `task_9dd47f47` 固定同源 Windows 候选，从共享真值执行 SR-01～06 和焦点回归。使用 [双端 CLI 与 RON 协议](designs/canvas-screen-reader-bridge.md)，重点核对 UIA 客户区坐标、Game 捕获与撤树、两种确认顺序、场景模态过滤及密码原始树／差分负检。Narrator 双端语音由 `task_2ae2afaf` 复用候选取证。

### Editor 物理语义边界修正（`task_62f14019`）

- 范围为 `crates/me-editor/src/{screen_reader.rs,headless_screen_reader.rs,headless_screen_reader/tests.rs}`、`crates/me-editor/Cargo.toml`、`Cargo.lock` 和 `crates/me-ui-bridge/src/{canvas_a11y/,canvas_mask.rs,canvas_actions.rs,canvas_standard_controls.rs,canvas_input_field.rs}`。语义树使用 Game 内容槽的客户区物理像素，裁后 Pixel Perfect 边缘落在客户区像素网格。纹理遮罩沿用驻留 Alpha、矩形裁剪和闭锁判定。Editor 增加[原始树、差分和逐回调证据开关](designs/canvas-screen-reader-bridge.md#ron-扩展)。
- 冻结 `release-6da5723` 的 SR-01／05 Editor 离屏重放均退出 0，报告 SHA-256 与原 QA 一致。`cargo check -p me-editor --message-format=short` 退出 0。`cargo test --locked --offline -q -p me-editor --bin me-editor sr_editor_physical_semantics_and_private_evidence -- --nocapture` 退出 0，1 通过、0 失败。开始／音乐在 150% DPI 下的宽由 `150.4 → 150 px`，遮罩边缘 `x=350.4 → 350 px`。原始节点 ID 与焦点在视口移位后保持，昵称裁后高度 `24 → 36 px`，旧请求返回 `stale`，滚动后焦点从音乐移到音量。两种密码长度均通过原始树、差分、逐回调载荷、控制台和日志负检。报告、退出码与指纹在 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_62f14019/receipt.json` 所在目录。
- Player 返工范围为 `crates/me-player/src/{args.rs,headless_capture.rs,headless_screen_reader.rs,main.rs,native_screen_reader.rs,screen_reader_tree.rs}`、`crates/me-player/Cargo.toml`、`crates/me-player/tests/canvas_screen_reader_evidence.rs`。原生 UIA 与离屏共用 Player 窗口树，复用共享逐回调记录。`--canvas-screen-reader-evidence` 在版本 1 报告中按需附加原始树、差分、视口及回调载荷，默认报告与去掉证据块的取证报告逐帧等值。
- `cargo check --locked --offline -p me-player --message-format=short` 退出 0。Player 正式离屏 CLI 四次运行均退出 0。同帧语义先发和物理先发分别只触发一次，累计点击为 `1 → 2 → 3`，重投补发为 0。原始树确认 150% DPI 客户区边界及节点 ID，撤窗差分记录撤销节点和窗口根焦点。短／长密码语义写入均为 `unsupported`，合法编辑的值变和提交只记录事件元数据，原始树、差分、回调载荷及标准输出／错误日志通过负检。命令、退出码和指纹在 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_62f14019/player-evidence/receipt.json` 所在目录。
- 待复审后由 `task_9dd47f47` 固定同源 Windows Release 候选，复用原始 RON、遮罩资产和既有对账器复验 SR-01～06。两个宿主的回放命令均可追加 `--canvas-screen-reader-evidence`。重点复核非 1:1 目标的遮罩、视口移位后的请求失效和焦点恢复、两种同帧确认顺序、短／长密码原始证据。

## Canvas 读屏 SR-05 Editor Game 滚动裁剪（`task_5f021b50`）

- `crates/me-editor/src/headless_screen_reader.rs` 将 Game 槽、父级裁剪区和编辑器覆盖层一并映射到回放客户区，滚轮走正式 `EditorInputController::handle_wheel`。`game_input.rs` 复用原有 Game 命中和焦点门控，按证据开关输出 `evidence.game_wheel`。`headless_screen_reader/tests.rs` 同时覆盖默认及移动槽，核对 F3 撤树和 F4 陈旧请求。
- 原失败回执为 `tmp/docs-artifacts/sr164-132908915989/receipt.json`。在 `05a3a49` 上使用同一场景、同一指针 RON，再次得到 F3 音乐留树、F4 开关回调 +1。滚轮 `[80,120]` 落在回放 Game 槽 `[0,0,640,360]`，Game 舞台仍为 `[228,98,754,385]`。宿主 hover 为 `HierSceneRoot`，Game 门控返回 `false`，未进入 Canvas。基线报告 `baseline-pointer.json` 的 SHA-256 为 `82daba8ad0766a8f310fe8dd78533951f1f2b0919c0b85ca638db0c9d44205bb`。
- 修正后 Editor Debug 离屏回放六组均退出 0。原指针、原键盘和移动槽在 F3 命中 `game_view`，门控和 Canvas 消费均为 `true`，滚动偏移为 112 逻辑单位。音乐离树，焦点转音量，按名称提交的请求返回 `unknown_target`。默认及移动槽的预先排队样本在 F4 返回 `stale`，松键新增开关回调为 0。槽外与模态覆盖均未进入 Canvas。
- 复现使用 `cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.dev.package.me-editor.debug=1 -- --nographics --mscene assets/canvas-screen-reader/scenes/Main.mscene.ron --width 640 --height 360 --canvas-screen-reader-script <输入.ron> --canvas-screen-reader-report <输出.json> --canvas-screen-reader-evidence`。输入、命令、退出码和逐帧证据见主工作区 `tmp/docs-artifacts/canvas-screen-reader/task_5f021b50/receipt.json`。`python -B <证据目录>/compare-sr05.py` 退出 0，`comparison.json` 的 SHA-256 为 `072956716bdd0c126c8172a35e27a7ac1ee012089d23d091666b2c9e2a4fb0a8`。
- **SR-05 定向验证通过。** 固定 Release 的整组读屏验收沿既有批次执行。

## Canvas 图像遮罩 Inspector、Scene 探针与模板检视（`task_ba011f6d`）

- 在已签收共享实现 `6545a06` 的后继 `84a0a54` 上合入 Inspector／Hierarchy `54f3822`、Scene 探针 `e7ecc37`、Frame Debugger `10e8a40`。保留 `canvas_ops.rs` 的创建补建 EventSystem 与 Scene 调色函数。按 `docs/designs/canvas-image-mask-ue.md` §2～5 接入 `crates/me-editor/src/{inspector_ui_mask*,canvas_image_mask_*,frame_debugger_*,keyboard.rs}`。共享裁剪观测在 `crates/me-ui-bridge/src/canvas_mask.rs`，独立模板预览在 `crates/me-render/src/{frame_debugger*,frame_debug_preview.rs,shaders/frame_debug_preview.wgsl}`。
- `crates/me-editor/src/headless_canvas_image_mask.rs` 汇总正式编辑器控制、离屏 Game 采样、共享输入及 Frame Debugger 捕获。创建与挂载防重、显隐和阈值事务、断链重绑及撤销、深度转换／降深、Play／Stop 和 200 px 栏中心命中通过。五处 Scene 探针与真实命中赢家一致，115,636 个放行域像素及 Game 全帧前后通道差均为 0。
- `cargo build --locked --offline -p me-editor --message-format=short` 退出 0。执行 `crew-build -- <共享 target>/debug/me-editor.exe --nographics --verify-canvas-image-mask <新证据目录> --no-gpu-timestamps`，退出 0，Editor Debug 10/10 检查组通过。AMD Radeon RX 6800 XT／Vulkan，两档分辨率的固定真值采样最大通道差为 0，21 步得到 17 Click、2 Cancel，WorldTilt 10 个命中点一致。另核对运行期 ReceiverInvalid、IME 清理和松手零点击、Dropdown 越过祖先裁剪及闭锁收起、旧档默认。
- IM-12 截断 #6／#7／#8，Color0 改变像素 0／9860／0，Zone C 模板 1→2→1→0，末步全幅归零，无遮罩帧 Stencil 页签置灰。原始回执位于 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_ba011f6d/editor-debug/receipt.json`，SHA-256 `c319f2385d57ae4e96fa50124ec82af8af1366e7a8c1ea7942be6255cd757fb4`。
- `cargo check --locked --offline -p me-player --message-format=short` 退出 0。`cargo test --locked --offline -q -p me-ui-bridge --lib image_mask` 首轮共享缓存引用旧粒子接口，退出 101。通过受管队列刷新当前工作树的 `me-app` 与 `me-physics` 入口时间戳后复跑，退出 0，6 通过、0 失败。日志及退出码与 Editor 回执同属本任务证据目录。
- 同源 Release 双端与原版 CGE 对账由 `task_3f81d152` 执行 IM-01～14、CGE-03、CGE-UE-06、原确认轮 20 项失败关闭及归档回归。当前回执为 Editor Debug 与真值对照。

## 2D CPU 子发射离屏逐步探针（`subtask_72185cba`）

- `crates/me-scene/src/particle_subemitter_evidence.rs` 统一双端报告。根对象含 `fixed_dt`、`budgets`、`frames`。各帧保留原碰撞投影的 `frame` 与 `emitters`，并附 `subemitters` 的 `requested`、`born`、`rejected`、`dropped`、`alive`、原因计数和顺序固定的 `requests`、`births`。拒绝计的是未取得目标序号的批，丢弃计的是已请求但未出生的粒子，`requested = born + dropped`。出生保留稳定父子 ID、双方 ordinal、触发类型、实际 seed、未舍入世界坐标和出生年龄。旧碰撞报告继续使用原入口与结构。
- `crates/me-editor/src/headless_particles_2d/subemitters.rs` 走 Editor 的真实场景载入、Play 固定步与 Stop，可选末步 Game PNG。`crates/me-player/src/{args,headless_capture}.rs` 走同一 Player 离屏固定步路径。两个主机按 F0 至 `--frames`（包含末步）逐行取样。预算旗标只对该次探针会话生效，省略时沿用运行时默认值。场景路径相对于 `--project`，输出相对于调用工作目录的 `tmp/docs-artifacts/`。
- 给 `task_cb8ffccb` 和 `task_d35f1849` 的 SE-03 复跑模板如下。从仓库根调用，`$project` 指 QA 隔离工程，`$scene` 指该工程的 SE-03 场景相对路径，`$out` 指独立证据目录。可将场景替换为同夹具的 RON 或 BIN。目标容量变体使用场景中的 `max_particles`。会话容量变体只传 `--particle-2d-session-capacity N`，按当步普通粒子占用量配置 N。SE-05 无扫掠变体传 `--particle-2d-collision-query-budget 0`。各变体单独用新路径输出。

```powershell
$project = '<隔离工程>'
$scene = 'assets/particles-2d-subemitters/scenes/Capacity.mscene.ron'
$out = 'tmp/docs-artifacts/testing-batches/particles-2d-subemitters/se03-step-budget'
& $editor --nographics --verify-particles-2d-subemitters "$out/editor.json" --project $project --scene $scene --frames 4 --particle-2d-subemitter-step-budget 2 --headless-capture "$out/editor-f4.png"
& $player --nographics --particle-2d-subemitters-report "$out/player.json" --project $project --scene $scene --frames 4 --particle-2d-subemitter-step-budget 2 --width 320 --height 180 --headless-capture "$out/player-f4.png"
```

- 旧碰撞无子发射对照可用 `assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron`，推进 `--frames 2`，省略预算参数。Player 可同时加 `--particle-2d-collision-report "$out/player-collision.json"`，逐帧核对旧文件的 `frames[].emitters` 与新报告的同名字段。旧 BIN 另换场景和输出路径复跑。
- 先合入 se-sim `ab63bd1` 与旧归档适配，再运行 `cargo check --locked --offline -p me-editor -p me-player --tests --message-format=short`。本单隔离联检的初次退出 101，旧归档三处构造缺少 `trigger_only` 与 `sub_emitters` 默认值。隔离树补默认值后的下一次退出 101 读到了同一共享缓存中的旧 ECS／VFX 元数据。静态检查、隔离联检和最终实测状态见 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/subtask_72185cba/receipt.json`。

## 2D CPU 子发射固定步、引用与双端探针合流（`task_23ad75cc`）

- 合流 `ab63bd1`、`a679752`、`ea6f120`，基线 `rewrite/v2@8d4456f`。`crates/me-vfx/src/simulation/` 沿用固定步碰撞和 PCG，普通发射先占槽，按父层级和 ordinal 消费一次命中或寿命事件。子出生当步可提取且年龄为零，步容量上限 4096，容量丢弃推进 ordinal。实现对应 [子发射规格 §1～3](designs/particles-2d-subemitters.md)。
- `crates/me-scene/src/{format/,particle_references.rs,particle_subemitter_evidence.rs}` 写 `MSCENE34`，旧档默认空槽且关闭 `trigger_only`。场景和 Prefab 用稳定记录恢复引用，事务拒绝向 `trigger_only` 发射器配置出站槽，保留已存坏槽供修复。`prefab_variant.rs` 校验组件尚未存在的子发射覆盖，拒绝跨模板记录。F0～F4 集成用例核对断链、同身份恢复、零年龄及同一步 Quad。双宿主离屏入口沿用上节命令。`crates/me-player/src/args.rs` 合流了子发射探针与 Canvas 读屏的无窗口选项，两种模式互斥，独立输出的旧碰撞报告可随子发射报告生成。
- 复用源码一致的 `ab63bd1` 内核回执 39/39。合流的场景与双宿主快检日志保存在 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_23ad75cc/`。固定同源 Release 的 SE-01～06、双端坐标与旧轨迹对账由 `task_d35f1849` 承接，Inspector 和 Scene 预览恢复由 `task_2df54be4`／`task_fdf0134d` 承接。
- 合流代码 `cdb8e62` 的受管复测均退出 0。`cargo test --locked --offline -q -p me-scene --lib --message-format=short -- particle_subemitter particle_2d_transaction:: prefab_transaction::` 通过 18/18。`cargo test --locked --offline -q -p me-player --bin me-player --message-format=short -- subemitter_report screen_reader_replay_is_headless` 通过 2/2。`cargo check --locked --offline -p me-editor --bin me-editor --message-format=short` 通过。
- 首轮快检读取了旧 VFX 元数据。受管脚本 `verify-managed.ps1` 仅刷新当前工作树的包入口时间戳并沿用共享 `target/`。刷新后的测试编译错误 E0433 由 `cdb8e62` 修复，最终 `managed-me-scene.log` 的 SHA-256 为 `180e81e1161cc0f0b4b0e91e60d2d1b9ba9a5b55b823f5e0e61dac4c1ea893c1`。
- 待固定候选运行 SE-01～06，两端各两轮。整数、顺序、原因和 seed 精确相等，世界坐标分量误差 ≤1e-4。重点核对 F0 零出生、预算丢弃仍推进 ordinal、断链时稳定 ID 保留、Stop 清理及旧碰撞轨迹。报告记录每步拒绝批数，实际会话 WARN 去重由双端日志单独计数。报告采样启用全量跟踪并保留每帧证据，正式验收使用规格中的短轨迹。
- 候选同步基线 `rewrite/v2@b197b05` 中的夹具后，`python -B assets/particles-2d-subemitters/fixture.py --check` 退出 0，核对 6 组场景与侧车、18 组真值轨迹及 1 组旧档对照。真值 SHA-256 为 `8e7d54924c68eb711296bdd4ec72c35ea361aca0da03f88ad944263d39fb9d1c`。运行命令与隔离方式见 [夹具 README](../assets/particles-2d-subemitters/README.md)。

## 2D CPU 子发射 Inspector 两槽引用事务（`subtask_aa117434`）

- 实现位于 `crates/me-editor/src/inspector_particle_2d*.rs`，由 `crates/me-editor/src/inspector_2d_actions.rs` 接入组件拾取器。两槽使用稳定场景记录 ID，新绑定默认 Count 1，重绑保留 Count。断链、自引用和不合格目标沿用运行时诊断标识，记录恢复时按原 ID 解析。
- `cargo test -q -p me-editor sub_emitter_inspector_ -- --test-threads=1` 通过 3/3，覆盖 200 px 命中、Play 只读、拾取候选变化后的复检、记录恢复以及绑定、清空、重绑、Count 的事务与撤销重做。
- 同一组件的局部回归 `cargo test -q -p me-editor inspector_particle_2d::tests -- --test-threads=1` 通过 14/14，包含新增 3 项。两轮均使用共享 `target/`，在后台运行。
- 待合流验证 `task_fdf0134d` 的引用与 Scene 预览走查，并由 `task_d35f1849` 汇总双端轨迹和旧档回归。联验风险集中在目标移除／恢复、Play／Stop 后 Inspector 与预览刷新的一致性。

## 2D CPU 子发射 Scene 独立预览与恢复（`subtask_358edb4e`）

- `crates/me-editor/src/particle_preview*.rs` 按 [子发射规格 §4 和 SE-06](designs/particles-2d-subemitters.md) 快照选中父发射器及命中的场景记录，沿用生产固定步、碰撞和预算。引用身份、设置和位姿变动换代，Restart 和 Scrub 重建时复用会话实际 seed。`canvas_preview.rs` 与 `crates/me-render/src/particle_2d_frame.rs` 接入每个发射器的 Scene 绘制批次，`scene_ops.rs` 在 Stop 完成归档恢复后立即重绑预览。
- 单包定向通过 18/18，退出 0。命令 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short particle_preview::tests -- --test-threads=1`。覆盖 Pause／Step／Restart／往返 Scrub、干净 Play F0→F4、Stop 还原 Edit F2、下一步等于独立 F3，以及目标配置／位姿／身份变动、种子与子粒子碰撞尾段。F2 的 Scene 离屏像素哈希、父子实际 seed、子池、序号、步号、播放状态和作者事务／脏标一致。恢复后 F3 的像素哈希、子池和消费计数与独立推进一致。
- 主工作区回执 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/subtask_358edb4e/me-editor.log` 的 SHA-256 为 `0e0ef3cbc4a6ae9233d41cadc93d0b0b9c310010c194d99bd043a8ae5ffc7b0b`。共享缓存遇到跨分支旧元数据时，同目录 `verify-managed.ps1` 在 `crew-build` 内刷新当前工作树的包入口时间戳，再用原共享 `target/` 执行同一 Editor 定向命令。
- 集成批次待固定 Editor／Player 候选复验 SE-01～06 和旧 RON／BIN 对照。需核对目标发射器的设置与 Scene 绘制顺序、Stop 后首次碰撞事件，以及旧档没有子发射数据时的轨迹一致性。

## 2D CPU 子发射 Inspector 引用与预览恢复（`task_2df54be4`）

- 集成 `c14278e` 的两槽 Inspector 事务和 `527e145` 的 Scene 预览恢复，依赖获批的 `7e7df24`。源码候选 `0652c4c` 已包含 `rewrite/v2@3099263`，两份子单均在候选祖先链。变更集中在 `crates/me-editor/src/{inspector_2d_actions.rs,inspector_particle_2d*.rs,particle_preview*.rs,canvas_preview.rs,scene_ops.rs}` 和 `crates/me-render/src/particle_2d_frame.rs`。
- Inspector 使用稳定记录 ID 和共享诊断，拾取时过滤、提交前再校验。Scene 预览独立保存父发射器及引用目标，沿用生产固定步、碰撞和实际 seed。Stop 在作者场景与事务恢复后重绑命中实体及绘制数据，下一步继续独立预览的消费顺序。
- 源码候选 `0652c4c` 执行 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- sub_emitter_inspector_ scene_subemitters_ --test-threads=1`，退出 `0`，6 通过、0 失败、236 过滤。Inspector 覆盖 200 px 命中、Play 只读、拒绝非法目标、按原 ID 恢复、单笔事务和撤销重做。Scene 离屏覆盖暂停、单步、重启、往返 Scrub、目标变更使旧 Scrub 失效，以及从 Play F4 停止后恢复 F2 的像素哈希、子池、实际 seed、序号、步号、播放状态、事务栈和脏标。恢复后首步与独立 F3 的像素、子池和消费计数一致。
- `python -B assets/particles-2d-subemitters/fixture.py --check` 退出 `0`，6 组场景及侧车、18 条新轨迹、1 条旧档对照，夹具集合 SHA-256 `8e7d54924c68eb711296bdd4ec72c35ea361aca0da03f88ad944263d39fb9d1c`，`truth.json` 文件 SHA-256 `8a59c348bbd6df26c50b9383c7d294523661ee571ee735931beebf05c282aab1`。`python scripts/check-arch.py` 退出 `0`，25 个 crate，21 项行数软告警。与 `rewrite/v2@40c6e08` 试合并无冲突，试合并树相对候选只增补相机规格和台账。
- **待固定候选验证。** `task_d35f1849` 按 [规格 §5](designs/particles-2d-subemitters.md#5-双端真值和产物) 固定同源 Release Editor／Player，双端各运行两轮 SE-01～06 和旧 RON／BIN 对照。`task_fdf0134d` 复用该 Editor 核对 200 px 命中、断链恢复及 F2 往返 Scrub 和 Play／Stop。联验关注目标绘制顺序、恢复后首个固定步和事务／脏标。原始回执放 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/`。

## 组件脚本热重载候选 VM、状态与调试（`subtask_bab9b72b`）

- `crates/me-script/src/{vm.rs,vm_runtime.rs,vm_runtime/,schema.rs,sdk_behavior.d.ts,debug_control.rs,debug_hook.rs}` 提供独立 QuickJS 候选、冻结源码诊断、作者字段严格验证、受限自有标量迁移及 SourceMap／断点接管。
- hr-swap 把冻结的 `ScriptSourceSnapshot` 作为 `ScriptSourceLoader` 传给 `QuickJsVm::new_reload_candidate`，以 Play 作者快照在 `ReloadHostBatch::run_module` 中调用 `prepare_reload_slot`，在 `run_callback` 内调用 `call_reload_hook`。提交前复查 `can_publish_reload` 与宿主和槽表条件，在同一提交区调用 `publish_reload` 并传入各发布域均已卸载的模块路径。发布代的诊断用 `reload_stack_mapper` 解析对应域的冻结坐标。
- 单包快检 `cargo check --locked -p me-script --message-format=short` 退出 0。定向测试 `cargo test --locked -q -p me-script reload_candidate_` 退出 0，4 通过、0 失败。覆盖语法、Schema、异步、超时和内存失败隔离，作者字段与迁移上限，以及失败保留 DAP 旧映射、成功重绑。内存夹具随测试销毁。
- 待 `task_e5d2b23a` 用固定候选按规格 §3～4 复验多域调度、暂停及 Step、宿主批次失败回滚、Stop 和 Player 生命周期。跨包风险集中在提交区内的宿主补丁、槽表及调试控制交接顺序。

## Prefab 变体稀疏归档、源解析与实例对账（`subtask_8721b6d7`）

- `crates/me-scene/src/prefab_variant.rs`、`crates/me-scene/src/prefab_instance/`、`crates/me-scene/src/prefab_diff/` 和 `crates/me-asset/src/prefab_index.rs` 提供稀疏 RON、直接模板与基础来源、失效对账和锁内基础指纹复检。夹具、UI、事务和 CLI 接线见 [RON 与接入接口](designs/prefab-variant-interfaces.md)。
- `cargo test --locked --offline -p me-scene --test prefab_variants --message-format=short -q --config profile.test.package.me-asset.debug=0 --config profile.test.package.me-scene.debug=0` 退出 0，6 通过、0 失败。共享缓存首轮命中旧工作树的包产物，复跑仅调整两个目标包的测试调试符号设置。覆盖稳定成员映射、实例引用隔离、同值覆盖、组件存在优先、孤儿与待恢复键、GUID 恢复、链错误、零写盘、锁内指纹复检、当前 BIN 往返与历史 v27 BIN 读取。
- 待集成批次验证 PV-01～08，重点检查真实项目 Apply／撤销重做、双端 Cook 和无源包启动，以及原 PF-AP-01～06 回归。全链路风险集中在源刷新后调用方是否使用最新 Registry、写回目标和发布依赖采集顺序。

## Prefab 变体单层解析、传播与 Cook 合流（`task_20c0b18a`）

- 平台在 `94b2171` 集成稀疏归档 `fb76020`、Apply／跨文件历史 `cb64386` 和 CLI `b779f54`。`crates/me-asset/src/prefab_index.rs` 与 `crates/me-scene/src/{prefab_variant.rs,prefab_instance/,prefab_diff/,prefab_transaction/,transaction.rs}` 共用源身份、受控字段、引用投影和写回前态校验。基础与变体传递未覆盖值，各场景实例保有自己的 ID 和引用。失效期保留已物化值，重扫恢复后重放覆盖。
- `crates/me-cli/src/{package_scenes.rs,cook.rs,build_cmd.rs,export.rs,web_manifest.rs,web_build.rs,font_pack.rs,sprite_normals/}` 在加载启用的作者 RON 后先物化变体，再复用记录收集依赖并编译 BIN。坏链提前终止，已发布目录保持原样。显式选中的 BIN 沿原字节发布。合流保留 Windows 启用场景预检错误码及缺失可选下拉 Sprite 的回退。
- 集成分支运行 `cargo test --locked --offline -p me-scene --test prefab_variants --test prefab_apply --message-format=short -q --config profile.test.package.me-asset.debug=0 --config profile.test.package.me-scene.debug=0`，退出 0，归档与解析 6/6、Apply 与跨文件历史 14/14。覆盖稳定身份、两实例引用隔离、同值与同键优先级、变体写回范围、失效期覆盖重放、非法链、撤销重做及冲突拒绝、旧 BIN 和只读加载零写盘。
- `cargo test --locked --offline -p me-cli --test prefab_variant_cook --message-format=short -q --config profile.test.package.me-asset.debug=0 --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-cli.debug=0` 复跑退出 0，1/1。夹具首轮因 GUID 使用显示字符串生成非法 RON 而退出 101，改用 RON 序列化后通过。用例实测启用场景的继承 Sprite／字体与 BIN 一致，作者文件字节保持，坏链退出非零且已发布目录指纹一致，原 Windows 启用场景预检退出码为 3，直接选择的 BIN 原字节发布。
- 原始日志和退出码见主工作区 `tmp/docs-artifacts/prefab-variants/task_20c0b18a/`。成功日志 SHA-256 为 `me-scene.log` 的 `59d558152ecfa852399e2bb45101234014306eed18bef704fafec8cfe97c3092` 和 `me-cli.log` 的 `fce6ab549dc90d49bf850830b3a4c67a308046ccff21ae3713905e204268763d`。
- 待固定候选批次验证 PV-01～08、原 PF-AP-01～06 与两档分辨率无源 Player。重点对账启动项目、源刷新时序、Inspector 来源和写回确认，以及 Player 仅用 BIN 和运行资产的启动。全新注册表中若直接源文件已消失且没有类型历史，旧链接按通用源缺失处理。

### 与 rewrite/v2 合流复验

- 在 `0e9700e` 解决 `1120b5a` 的六处冲突。Windows 保留物化后归档、动画依赖清单和启用场景预检。Web 与正式 Android APK 接线共用已物化的场景记录，同时保留严格动画诊断、Android 启动场景验证和载荷索引。Android 归档对显式选中的 BIN 执行字节复制。
- `cargo test --locked --offline -p me-cli --bin me-cli --test prefab_variant_cook --message-format=short -q --config profile.test.package.me-asset.debug=0 --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-cli.debug=0 -- prefab_variant_cook_materializes android_payload::tests:: web_build::animation_tests::` 退出 0，4/4 通过。Windows 用例核对 Cook、坏链保持原包与原字节 BIN。Android 用例核对变体继承的动画、Sprite 和脚本进入载荷，也核对损坏依赖预检。Web 用例核对动画依赖清单、错误码和暂存发布，使用测试绑定。主工作区日志为 `tmp/docs-artifacts/prefab-variants/task_20c0b18a/merge-1120b5a/me-cli.log`，SHA-256 `eda3fe2d266499e50f8f2563feed0a733cf6259ef13094ba37c48de59920bfe8`。
- 随后合入主线 `495c32b` 的 Canvas 读屏提交。增量涉及 Editor、Player、UI 桥接和相应锁文件条目，CLI、场景和本次测试输入一致，沿用上述定向回执。固定 Release 双端和正式 APK 验收仍按批次执行。
## Prefab 变体创建入口与资产还原面板（`subtask_0db61219`）

- `crates/me-editor/src/{asset_db.rs,context_menus.rs,control_actions.rs}` 在 Project 选择合法 Base 后创建相邻的空补丁变体，生成独立 GUID 与侧车并选中新资产。执行时重验来源身份、版本与精确字节。资产实例化读取同一 Registry 的物化模板。
- `crates/me-editor/src/{inspector_panel.rs,inspector_prefab.rs,inspector_prefab_variant_asset.rs,controls.rs,keyboard.rs}` 在 `InspPrefabVariantAsset` 锚点展示 Base／Variant 路径、成员和值来源、暂挂／孤儿覆盖及失效诊断。字段、组件和整资产还原接共享确认，支持键盘滚动露出、取消返焦和已写回待刷新时的重扫。
- 独立工作树首轮 `cargo check --locked --offline -p me-editor --bin me-editor --message-format=short` 在缺少并行 `open_variant_revert` 接口处退出 101。使用 `subtask_343b3dbd` 候选 `b917d9e` 的共享确认、交互与测试文件组合运行 `cargo test --locked --offline -p me-editor --bin me-editor --message-format=short -q --config profile.test.package.me-editor.debug=0 prefab_variant_asset_`，退出 0，4/4。核对 Base／侧车字节、新 GUID、选中与实例化、异 GUID 抢占、循环诊断、200 px 路径换行及各动作露出、192 px 确认区按钮命中、默认 Cancel 与取消零写盘。验证用的并行文件已恢复，随父任务合流。
- 主工作区日志与验证输入清单位于 `tmp/docs-artifacts/prefab-variants/subtask_0db61219/`，`integration.log` SHA-256 为 `a3b452ae55fc564fa23d0e77874cb3ad380ed7a9209802ed9ba8e700ca99b81f`。固定批次以 PV-05、PV-07 和 PF-AP-06 复验 880×640／200 px，重点观察真实 Project 选择、长路径、键盘确认、刷新失败和撤销后的覆盖来源。

## Prefab 变体六实例夹具（`task_948f92c3`）

- `assets/prefab-variants/` 固定 B、V1、V2、六实例场景和 [PV-01～08 真值](../assets/prefab-variants/repros/pv-truth.json)，共 29 个检查点。两档均取 `(60+72i,76)`。基础／变体的补丁与场景本地覆盖各自寻址，成员 12 的内部控件引用重映射到本实例成员 11。
- 本次快速检查通过。`python -B scripts/generate-prefab-variants-fixture.py --check` 核对 10 个可再生文件，`--stage` 生成健康副本与七种故障副本，原始文件字节一致。`cargo test -q -p me-scene --test prefab_variants_fixture` 通过 1/1，校验稀疏补丁、身份和引用。`npm run check:asset-meta` 退出 0，五组侧车由定向测试逐组核对。
- 既有 Release Player 用 `--frames 0 --headless-capture` 对物化 RON 离屏取样，1280×720 与 1024×768 共 12 点符合 `R,G,Y,G,R,M`。两次进程退出 0，命令、指纹和截图见 `tmp/docs-artifacts/testing-batches/prefab-variants/task_948f92c3/baseline-fixture/receipt.json`。
- 待 `task_1437de99` 固定包含变体实现的同源 Release Editor／Player／CLI，从 `python -B scripts/generate-prefab-variants-fixture.py --stage healthy` 建立隔离工程，按 [回放约定](../assets/prefab-variants/README.md) 执行 PV-01～08 及 PF-AP-01～06。重点验证写回撤销冲突、无效源恢复、Cook 拒绝与无源发布包。证据写至 `tmp/docs-artifacts/testing-batches/prefab-variants/`。

## Prefab 变体 Apply、资产还原与恢复（`subtask_343b3dbd`）

- `crates/me-editor/src/{prefab_apply.rs,prefab_ops.rs,inspector_prefab_confirm.rs,inspector_prefab_popup.rs,scene_document.rs,scene_ops.rs}` 共用确认区，显示直接写入路径、基础路径、变更与保留项。源变化要求重新审阅，写后待刷新由 `recover_prefab_source_edit` 只做对账和历史登记。外部冲突保留历史位置。
- 资产 Inspector 用 `InspPrefabVariantAsset` 和 `open_variant_revert(state, app, source, member, scope)`。资产反馈可由 `source_pending_reason`、`source_success` 读取，关闭确认后的恢复动作调用 `rescan_variant_source`。场景浮层用 `PrefabPopupSelectBaseBtn` 定位严格匹配身份的基础资产。
- `cargo test --locked -q -p me-editor --bin me-editor prefab_apply_` 退出 0，7 通过、0 失败。`inspector_prefab_apply_tests.rs` 使用隔离夹具覆盖实例单笔还原、变体写回与资产还原、重审、跨文件 Undo／Redo 冲突、恢复同 GUID 基础、默认 Cancel 和 200 px 中心命中。写后恢复断言源文件字节与修改时间保持，夹具随用例清理。
- 待集成验证 PV-03～06、PF-AP-01～06 和真实资产 Inspector 动作。重点复验外部文件观察与手动重扫的顺序，以及关闭待刷新卡片后资产侧恢复入口。只保留精简结论，批次原始产物进入 `tmp/docs-artifacts/testing-batches/prefab-variants/`。

## Prefab 变体场景 Inspector 来源与失效反馈（`subtask_e606d9de`）

- `crates/me-editor/src/inspector_prefab.rs`、`inspector_prefab_fields.rs` 和 `inspector_prefab_tests.rs` 覆盖按源成员 ID 标注来源、同值变体键、组件存在及待恢复键、基础请求身份与失效重扫。
- `cargo check --locked --offline -p me-editor --tests --message-format=short` 通过。`cargo test --locked --offline -q -p me-editor --bin me-editor -- prefab_variant_inspector_sources_and_recovery` 通过 1/1，验证六实例夹具的同值覆盖、组件存在、实例还原及 Undo／Redo、同名异 GUID 拒绝、同 GUID 恢复，以及 200 px 下路径换行和 24 px 重扫热区中心命中。
- 待固定候选复验 PV-01～03、PV-06 与 PF-AP-06 的 Inspector 显示、Apply 浮层接线和 200 px 窄栏。重点核对来源与实例值同步、失效时本地编辑、长路径下重扫热区和焦点，以及恢复后基础定位。原始产物统一写入 `tmp/docs-artifacts/testing-batches/prefab-variants/`。

## Prefab 变体编辑器合流（`task_95606711`）

- 父分支已包含签收的解析、传播与 Cook 前置 `cc08943` 及三个编辑器子候选 `24caa9e`、`6881f61`、`b917d9e`。`crates/me-editor/src/{inspector_prefab.rs,inspector_prefab_popup.rs,prefab_ops.rs,inspector_prefab_apply_tests.rs}` 对齐差异浮层与场景 Inspector 的来源判定和基础定位，定位动作执行时按 GUID 重验。
- 共享增量缓存上的无头定向命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor --config profile.test.package.me-editor.debug=0 -- prefab_apply_ prefab_variant_asset_ prefab_variant_inspector_`。首轮 11 通过、1 失败。失败用例在浮层还显示根名覆盖时点击了可视区外的颜色控件。夹具以 Esc 关闭浮层后重跑 `prefab_apply_variant_revert_write_and_history_conflicts`，退出 0，1/1 通过。合计 12 项通过，覆盖单笔实例还原、变体写回和资产还原的跨文件 Undo／Redo、源变化重审、失效重扫及 200 px 控件命中。
- 两轮日志与退出码保存在主工作区 `tmp/docs-artifacts/testing-batches/prefab-variants/task_95606711/`。SHA-256 分别为 `me-editor-integrated.log` 的 `b00e88539c9038b067e6ae38450e4b1aa6bc3d4d729d8793313338a06539f192` 和 `me-editor-retest.log` 的 `9617899526fa6ce90b04d755bbf03852b7fbd4e4bbeb6ba02812411f101e9be1`。
- 固定候选由 `task_1437de99` 运行 PV-01～08、原 PF-AP-01～06、同源 Release Editor／Player／CLI 与两档无源包验收，分别登记 Android 测试载荷和实际 APK 的覆盖。重点复验外部文件观察与手动重扫交错、失效期本地编辑重放、200 px 长路径和键盘返焦。

## Prefab 变体六实例事务回放（`task_b05a5ebd`）

- `crates/me-editor/src/headless_prefab_overrides/variants.rs` 及 `variants/{observe,invalid}.rs` 复用 Editor 的无头输入、Prefab 源重扫及 Game 抓帧。`pv-truth.json` 驱动 PV-01～07 的逐步核对，回执包含实际场景 ID、源 GUID、来源、覆盖键、事务游标、文件指纹和两档像素。坏链逐个隔离，执行 CLI Cook 与 Windows Build 的失败路径，并检查预置缓存和发布目录。原 `--verify-prefab-overrides <out> --prefab-apply-only` 仍可独立执行。
- 从候选对应的仓库根运行以下命令。`$editor` 和 `$cli` 为候选可执行文件路径，`$out` 每次使用新的空目录。

  ```powershell
  $out = 'tmp/docs-artifacts/pv-b05a5ebd/fixed'
  crew-build -- $editor --nographics --verify-prefab-variants $out --prefab-cli $cli
  ```

- 逐步回执为 `$out/summary.json`，旧档和 Apply 回归的详细回执为 `$out/legacy/summary.json`。交给 `task_1437de99` 的 PV-08 输入为 `$out/pv06-project`，启动场景为 `assets/prefab-variants/scenes/SixInstances.mscene.ron`。同次 Editor 的 `1280×720`、`1024×768` Game PNG 与 RGBA 指纹在 `$out/pv06-editor-game/`，供无源 Player 按尺寸全帧对账。正式同源构建、无源包及 Android 实际 APK 仍在下游批次验证。

- 单包 Debug `cargo build --locked --offline -p me-editor --bin me-editor --message-format=short` 通过。首轮离屏回放通过 21 项，在 PV-06 同 GUID 步骤以实际 `[B,Y,Y,C,B,M]` 对比真值 `[R,Y,Y,C,R,M]` 退出 1。夹具已改为在放回原 GUID 侧车时恢复原始红色 B 字节。首轮 `run01/summary.json` SHA-256 为 `8a9d450f6ce4669878379d2856abfaa97aff81773a9035e025ca29758763283a`，位于主工作区 `tmp/docs-artifacts/testing-batches/prefab-variants/task_b05a5ebd/`。

- 第二轮 Debug 回放通过 27 项，PV-06 存档重开通过，五类 PV-07 坏链均保留预置产物和作者输入。`run02/summary.json` SHA-256 `e20db2232706eede4d1389b1151adf73c004a286b79b5431f5853546173fcaff`。剩余 `PV-07/old-prefab` 的 T9b 检出 v4 拖入时来源版本误用升级后模板版本。`crates/me-scene/src/prefab_instance.rs` 改用已注册、已解析源的版本，旧档回执保留实际实例链接。

- 第二轮的同 GUID 恢复工程和两档 Game 帧已留存，存档重开后每档六点均为 `[R,Y,Y,C,R,M]`。`run02/pv06-editor-game/receipt.json` SHA-256 `fb1b93bb5b36e95c356565be131dfa90a5cb86a285db603fd0553771596391c1`。直接运行原 `--verify-prefab-overrides <out> --prefab-apply-only` 退出 0，24 个明细和 6 个汇总均通过。`standalone-apply/summary.json` SHA-256 `0f27a89247fa146f57ccf0cfb0fc31d815bf46e0347e49c9e8a0186356adb103`。

- **定向复验通过。** `cargo run --locked --offline -p me-editor --bin me-editor --message-format=short -- --nographics --verify-prefab-variants tmp/docs-artifacts/pv-b05a5ebd/run03 --prefab-cli $cli` 退出 0，使用增量 Debug Editor 和现有 CLI。PV-01～07 共 28/28，T9a/T9b 和 PF-AP-01～06 均通过。五类坏链的 Cook 和 Windows Build 预检均退出 1，作者文件、缓存与发布标记指纹保持一致。`run03/summary.json` SHA-256 `4934b28d237d49cfc2659b21d974b77204008003dcf5d064b6b6dab7b24c9dd5`。`run03/pv06-project` 和 `run03/pv06-editor-game/` 已留存在同一主工作区回执目录。最终两档 Game 回执与第二轮逐字节一致，使用 `run03` 交接固定候选批次。

## 组件脚本热重载固定夹具（`task_702393c1`）

- `assets/script-play-hot-reload/` 提供共享 TS 依赖的 JS 槽 A、TS 槽 B、独立槽 U、F2/F3 动画事件和七组资产侧车。固定热重载真值为 F2/F3/F4/F5 的 X `2/12/22/122`、三槽连续计数 `2/3/4/5` 和作者 `speed=7`。[HR-01～06 真值](../assets/script-play-hot-reload/hr-truth.json)
- `python -B scripts/stage-script-play-hot-reload.py stage` 建立隔离工程。既有 Release Editor 执行 `--nographics --animation-event-probe-worker $project replay assets/script-play-hot-reload/scenes/Main.mscene.ron 5`，10 个输入探针退出 0。覆盖 Rev1/2/3 冷启动、DAP 变体源码加载、新增依赖、全局入口、移出／移回、TS 语法错以及两种初始化注入。健康基线实测 A/B/U 按序初始化，F2/F3 各到达 A 的 11 号槽一次。初始化抛错的注入顺序实测为 A 写入和日志先发生、B 后抛错。七组资产 GUID 唯一，场景引用和侧车一致，注入前后作者夹具逐文件 SHA-256 一致。
- 本地回执为 `tmp/docs-artifacts/script-play-hot-reload/fixture-receipt.json`，SHA-256 为 `7cce20a497d597b9258ec749a8b19226b99223e7db994c544a74766031dddd64`，内含探针命令、二进制及输入指纹、退出码和日志路径。
- 待 `task_e5d2b23a` 固定同源 Release 候选，通过正常固定步运行 HR-01～06，并与 `task_7b760de8` 对账暂停、失败反馈、DAP 重绑和 Stop 恢复。重点核验候选的原子发布、共享全局组门控、暂存动画重播拒绝、诊断合并，以及停在 F2 的 TS 调试栈有效性。[隔离操作与观察约定](../assets/script-play-hot-reload/README.md)

## Hub 离线发行包生成（`task_c9229478`）

- `crates/me-project/examples/me-engine-package.rs`、`crates/me-project/Cargo.toml`、`Cargo.lock`。按 `docs/designs/native-hub-offline-engine-install.md` §1 读取已构建安装根的 `me-engine.ron`，无窗口核对 Editor、CLI 和声明的 Player。运行 `cargo run --locked -p me-project --example me-engine-package -- <安装根> <输出目录>/engine.me-engine.zip`。输出目录须存在且位于安装根之外，生成器以独占重命名发布 ZIP，成功时输出 RON 回执。
- ZIP 依 UTF-8 路径字节序写入载荷，最后写根清单 `me-engine-package.ron`。`files` 条目字段为 `path`、`size`、`blake3`。复算 `payload_fingerprint` 时，将 ASCII `MENGINE-OFFLINE-PAYLOAD-V1` 与一个零字节、文件数（LE u32），以及按同序排列的各条目串接后求 BLAKE3。每条目的编码依次为 UTF-8 路径字节数（LE u32）、路径字节、解压字节数（LE u64）、32 字节二进制摘要。
- `cargo build --locked --offline -p me-project --example me-engine-package --message-format=short` 退出 0。`crew-build -- python -B tmp/docs-artifacts/testing-batches/hub-offline-package/task_c9229478/smoke.py` 使用同版本两个无窗口角色夹具，4 个正例、12 个拒绝分支通过。独立复算 A／B 的 7／6 个文件，核对原样重打包逐字节一致、改压缩方式和条目顺序后载荷指纹一致，以及输入树保持不变。拒绝分支覆盖缺角色、构建／版本／平台／角色不符、超时、路径越界、Junction 和已有输出保护。`tmp/docs-artifacts/testing-batches/hub-offline-package/task_c9229478/run/report.json` SHA-256 `058576587a6644e7421facd487548fc9873cb352fab5116864936dd2ea12bd03`。
- 待 `task_43064184` 固定同版本双 build ID 的真实 Release Editor／CLI／Player，生成 A／B 两包并以冻结 Hub 执行 HI-01～04。重点核对实际发行文件、两套角色版本报告、生成端与导入端的指纹一致性及重压缩幂等。证据目录为 `tmp/docs-artifacts/testing-batches/hub-offline-package/`。

## Canvas 遮罩 Player 同帧失焦（`task_caf3f237`）

- `crates/me-player/src/{canvas.rs,native_canvas.rs,main.rs}` 将 `FocusLost` 按队列位置处理。失焦前的指针事件正常派发，失焦时取消捕获并清空待提交的键盘、文本与 IME，失焦后的同批次输入被丢弃，Resize／DPI 继续更新。原生窗口在失焦事件内用同一派发函数冲刷队列，保留即时的 IME 和无障碍焦点清理。
- 复用 `task_3f81d152/ef9d952` 的 `im-result.json` 与 `focus-grouped.ron`、`focus-split.ron`。旧 Player 的 21 步主回放只在 Step 16 缺少 `Cancel(Host)`。现有 Main 场景与 `mask_flow.ron` 和旧回执输入字节一致。验证目录为 `tmp/docs-artifacts/testing-batches/canvas-image-mask/task_caf3f237/`。
- `cargo test --locked --offline -q -p me-player canvas` 退出 0，12 通过、0 失败，含原生队列、IME／键盘清理及 Resize／DPI 断言。回放入口为 `crew-build -- <共享 target>/debug/me-player.exe --project <隔离工程> --scene assets/canvas-image-mask/scenes/Main.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture <输出 PNG> --canvas-event-script <输入 RON>`，依次使用两个最小回放与 `assets/canvas-image-mask/repros/mask_flow.ron`。
- `cargo build --locked --offline -p me-player --message-format=short` 退出 0。固定的 Debug Player SHA-256 为 `c05c15c3b50088da6c6c274d6f334001a16481d7f3baf37e23d679cdbfaab114`。三次离屏回放均退出 0，grouped 和 split 各为 0 Click、1 Host Cancel。主回放与旧报告逐步真值 21/21 一致，17 Click、2 Cancel，Step 15 为 Wheel、Step 16 为 Host，Step 17 进入 960×540。命令及逐步结果见验证目录 `focus-result.json`，SHA-256 为 `6850d4a12f6fa89945240e87ada7e79551ea000050b25aef8907e57e388400b7`。
- 固定 Release 双端批次待复核 IM Step 15～17 和原生输入顺序。重点覆盖失焦与尺寸变化相邻时的捕获、Surface 及 IME 状态。
- 合流复核以 `rewrite/v2@40474d1` 为基线。原 `5969fb0` 的 `git merge-tree --write-tree` 退出 1，唯一冲突为本台账。平台合流 `e115f35` 保留双方台账全文，重做试合并与 `git diff --check 40474d1 HEAD` 均退出 0。与已验证提交逐字节核对 Player 源码、锁文件、全部 14 个遮罩夹具及两份最小回放输入，复用上述 `focus-result.json` 回执。
- 签收合入后由 `task_3f81d152` 按 `canvas-image-mask.md` §7 恢复同源 Release IM／CGE 联验，复用 `task_b6c4a67f` 的 CGE 取证。通过后将同一 Editor 候选交给 `task_0400124b`。

## 2D 相机堆叠 Canvas 单次路由（`subtask_b78f5e08`）

- `crates/me-ui-bridge/src/canvas{,_input,_screen,_screen_tests,_stack_probe}.rs` 及 `canvas_draw/stream.rs` 从共享计划生成一份按实际绘制顺序排列的 Canvas，使用该序列的逆序命中。覆盖 CS-03、CS-05～06 的重排、尺寸更新、遮挡穿透、世界层过滤、辅助目标隔离及单次取消。
- `crates/me-editor/src/{game_input,game_nav_bridge,canvas_preview,compositor,frame_debugger_view}.rs`、`crates/me-player/src/{canvas,presentation,headless_capture,canvas_events}.rs` 接入常规呈现和两种离屏捕获。双端类型检查命令为 `cargo check --locked --offline --message-format=short --config profile.dev.package.me-render.debug=1 -p me-editor -p me-player`。
- 共用渲染候选 `4b7bbb2` 上执行 `cargo test --locked --offline -q --message-format=short -p me-ui-bridge --lib -- camera_stack_canvas canvas_modes_tests::fixture_gpu_pixels_hit_and_click_share_one_paint_order`，5 通过、0 失败。两档尺寸 320×180、400×240 的 Canvas 探针像素和即时命中一致，普通捕获与末步重放逐通道最大差均为 0。首轮在 `me-vfx` 编译阶段遇到 `E0463`，使用共享 `target/` 重跑后通过。
- 双端探针共用 `CameraStackProbe(frames:[(input:"[Press(95,90)]"),(before:[OverlayOrder("Base",[1,0])],input:"[Release(95,90)]"),(input:"[Frame([Resize(400,240),Press(135,120),Release(135,120)])]")])`。`before` 另支持 `CameraActive`、`StackEnabled`、`Target`（`Screen`、`AuxiliaryPresented`、`AuxiliaryUnavailable`）和 `Raycast`。每步输出 `Canvas stack:` JSON，记录尺寸、提交根顺序、归属、焦点、控件计数和诊断；取消事件输出 `Canvas cancel:`。`Target` 注入场景的目标分类，用于还未接入命名纹理生产的候选。
- Editor 用 `crew-build -- <Editor.exe> --nographics --canvas-stack-probe <工程> <场景相对路径> 320 180 <探针.ron> tmp/docs-artifacts/camera-stack-2d/editor --frame-debug-capture`，生成 `game.png`、`preview.png` 和 `report.ron`。Player 用 `crew-build -- <Player.exe> --project <工程> --scene <场景相对路径> --width 320 --height 180 --frames 0 --canvas-event-script <探针.ron> --headless-capture tmp/docs-artifacts/camera-stack-2d/player.png --frame-debug-capture tmp/docs-artifacts/camera-stack-2d/player`。两端支持 `--replay-step <索引>`，省略时重放末步。
- 同源 Release 批次由 `task_4667393c` 复验 CS-03、CS-05～06、CS-08～09。重点核对旧单相机 Pixel Perfect 和两档端间像素，以及 RT 生产合入后的首帧采样与诊断。

## 2D 相机堆叠 Inspector 后台输入探针（`subtask_ca16d91d`）

- `crates/me-editor/src/headless_frame_debugger.rs` 与 `headless_frame_debugger/camera_stack_inspector{.rs,/input.rs,/fixture.rs}`。从实际 Inspector 树核对节点中心命中，经 `EditorInputController` 注入鼠标和键盘。CS-02 对照草稿、释放、Undo／Redo、Tab＋Enter／Space、边界、同位及 Esc 后迟到松手。CS-07 对照掩码 Apply／Cancel、Layer 31、RON／二进制重开、断链 ID、带草稿进入 Play、Play／Pause 只读及 Stop 恢复 Undo／Redo。
- 正式复跑为 `crew-build -- <Editor.exe> --nographics --verify-camera-stack-2d-inspector tmp/docs-artifacts/camera-stack-2d/inspector`。输出 `inspector-report.json`，记录状态、控件中心、整窗尺寸、实际／预期像素、场景及侧车 BLAKE3。命中、事务或像素断言失败返回非零并保留已取到的报告。整窗取 `1280×720` 和 `880×640`，后者使用 `200 px` Inspector。Game 单独取 `320×180`，读 `(160,90)` 与 `(4,4)`。
- `inspector/project/assets/scenes/` 内的 `cs02-ab.mscene.ron`、`cs02-ba.mscene.ron`、`cs07-author.mscene.{ron,bin}` 与 `cs07-missing.mscene.{ron,bin}` 由 Editor 的 Ctrl＋S 保存。Player 对账用 `crew-build -- <Player.exe> --project tmp/docs-artifacts/camera-stack-2d/inspector/project --scene assets/scenes/cs02-ba.mscene.ron --width 320 --height 180 --frames 0 --headless-capture tmp/docs-artifacts/camera-stack-2d/inspector/player-ba.png`。报告 `scenes` 提供场景路径及 `expected_center_rgb`。Missing 样本的预期中心为 `null`，用于检查断链存档。
- 在 `05a3a49` 基线上使用共享 `target/` 执行 `cargo check --locked --offline --message-format=short -p me-editor --bin me-editor`，退出 0。基线尚无 Inspector 控件接线，端到端输入、像素及保存产物待 `task_4667393c` 在同提交 Release 候选验证。重点复核窄栏滚动后的中心命中、弹层返焦与运行前草稿取消。

## 2D 相机堆叠｜Inspector 作者入口与事务（`task_7647a467`）

- 合入 `9f16107` 的 `crates/me-editor/src/inspector_camera_stack_2d{.rs,/panel.rs,/popup.rs}` 与 `edc34ae` 的 `crates/me-editor/src/headless_frame_debugger/camera_stack_inspector{.rs,/input.rs,/fixture.rs}`。输入、Inspector 布局及场景生命周期接线按 [作者规格 §4](designs/camera-stack-2d.md#4-inspector快照与归档) 和 [交互规格](designs/camera-stack-2d-ue.md) 复核。Base 状态复用 Game 呈现计划，拖拽和掩码草稿留在 Editor，提交经场景事务保存整条稳定引用和掩码。
- 合流后使用共享 `target/` 定向运行 `cargo run --locked --offline --message-format=short -p me-editor --bin me-editor --config profile.dev.package.me-ui-bridge.debug=1 -- --nographics --verify-camera-stack-2d-inspector <输出目录>`。关注两档布局命中、拖拽及掩码草稿零写入、单笔 Undo／Redo、RON／BIN 重开、断链 ID 和 Play／Pause／Stop 快照。正式同源 Release 与 Player 场景对账由 `task_4667393c` 执行。
- 首轮 `cargo build --locked --offline --message-format=short -p me-editor --bin me-editor` 读取到缺少当前 API 的共享 Bridge 缓存，退出 101。指定单包 Debug 配置后构建成功，`7e27d1c` 上的无头回放走完 CS-02，并在 CS-07 命中 Layer 31 时退出 1。已让 `popup.rs` 的列表行距与固定行高、裁剪和滚动预算一致。原始证据位于 `tmp/docs-artifacts/camera-stack-2d/task_7647a467/debug-20261202T142242276Z/receipt.json`。
- `714dfeef867157717224f1a1e1a2f2df16d03196` 的定向 Debug 复跑退出 0。Vulkan 离屏记录 45 个状态检查点、36 条命中记录、11 个 Game 像素样本和 6 份正式保存场景。CS-02 的 `[A,B]`／`[B,A]` 中心分别为 `[137,188,137]`／`[188,137,137]`，拖拽草稿与取消零写入，提交单笔。CS-07 通过 Layer 31 命中、200 px 栏和 RON／BIN 重开，保留 `Missing(102)`，Stop 恢复 `[B,A]`、入场掩码、脏状态以及 1 笔 Undo 和 1 笔 Redo。证据位于 `tmp/docs-artifacts/camera-stack-2d/task_7647a467/debug-20261202T143631215Z/receipt.json`，`inspector-report.json` SHA-256 为 `1db53b8709b36fbbc9fa3f9d846a4fa7040465f67d1bf2ad16071293d523aa48`。
- 与 `rewrite/v2@2b68222` 的试合并退出 0。该基线新增 Sprite Mask 的呈现与归档改动，其合并树的 CS-02／07、Player 重放与历史档读回纳入 `task_4667393c` 的固定 Release 复验。

## Canvas 遮罩 MaskShown 投影真值校准（`task_18023c95`）

- 按 `canvas-graphic-effects.md` §2～3 与 `canvas-image-mask.md` §2.1，只校准 `assets/canvas-graphic-effects/manifest.json` 的 `mask_shown` 探针及对应生成器 `scripts/canvas-graphic-effects-fixture.py`，容差为 0。下表 Alpha 使用 0～255，局部整数坐标为实际 Nearest 纹素，偏移为局部 8 px。切片为 `Coverage.png` ID 3，源区 `[64,0,32,32]`。两档像素中心均在祖先 Rect／Scroll 交集 `[28,88) × [26,80)` 内，遮罩源效果绘于父深度 0，模板写掩码为 0。宽 2 px 的 Outline 在这些探针的覆盖增量均为 0。

| 320×180／1280×720 坐标 | 局部源纹素／Alpha | 偏移后纹素／Alpha | Shadow 开／关 |
| --- | --- | --- | --- |
| (34,38)／(138,154) | (2,8)／255 | 源区外／0 | 绿／绿，子图通过深度 1 |
| (44,46)／(178,186) | (12,16)／0 | (4,8)／255 | 红／黑，孔内源图不写模板 |
| (69,58)／(278,234) | 源区外／0 | (29,20)／255 | 红／黑，外扩仍在祖先裁剪内 |

- 复算 `ef9d952` 冻结双端指纹并重用该候选的原始抓帧。原版 `42cfd2c` 对账器的 `Compare.job` 覆盖 `mask_shown`／`mask_hidden`／`mask_control`，六对帧、36 个双端探针均通过。`Compare.equality` 的四组隐藏／无效果对照通过。原 `CGE-UE-06` 的孔径、隐藏颜色与效果零模板写入断言保留，三组 Frame Debugger 证据通过。Shadow 关闭隔离对照共 12 点符合推导。
- 生成器验证 69 个文件，原版 `--fixture-only` 和 `--self-test` 均退出 0。用相同旧捕获索引重跑原版整组 `--compare`，越过两档投影探针后在 `zero_fill_layers` 处失败（实际 2，预期 0），整组退出 1。本单校准范围通过。历史确认轮 20 条原始明细未找到，覆盖映射来自原版对账器，原失败和 Shadow 关闭对照均保留。命令、逐点推导、SHA-256 和覆盖映射见 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/task_18023c95/receipt.json`。

## Canvas 遮罩 CGE-UE-06 空覆盖分主体取证（`task_b6c4a67f`）

- 复用干净 `ef9d952` 的 Windows x64 Release 冻结候选和 `producer-133-3f8d0b3c` 实采。已核对候选树、工具链／构建配置、双端 SHA-256、生产命令、适配器及原始捕获。隔离副本保留主体、几何、CanvasGroup 与纹理导入设置，只移除其他主体的 Shadow／Outline。
- 320×180 和 1280×720 各自记录 `ZeroFill=0`、`EmptyText=0`、`ZeroGroupImage=0`、`ZeroParameters=1`。混合画面每档都是 1 层，原汇总误将两档混合值的合计 2 写入三个空覆盖计数。修正索引只更新 `zero_fill_layers`、`empty_text_layers`、`alpha_zero_layers`，零偏移 Shadow 单独留在主体证据。
- `scripts/verify-canvas-empty-coverage.py` 复核随后调用未改动的原版 `--compare`。定向驱动退出 0，`CGE-UE-06` 所有原断言通过。原版整组退出 1，其余用例缺少该输入范围之外的观测或抓帧。旧 `zero_fill_layers=2` 失败回执和原抓帧均保留，单独篡改生产计数的负例退出 1。
- 复跑用 `python -B scripts/verify-canvas-empty-coverage.py --candidate <candidate.json> --producer <producer receipt.json> --captures <原 captures.json> --previous-compare <task_18023c95 原版失败 receipt.json> --out <CGE 证据根下的新目录>`。实际命令和证据位于 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/task_b6c4a67f/final/receipt.json`，修正输入为同目录 `captures.json`。正式 IM／CGE 联验由 `task_3f81d152` 复用该取证，合入 `task_caf3f237` 的修正后继续。

## Sprite Mask 稳定切片与 Cook（`subtask_2f9c9186`）

- `crates/me-cli/src/sprite_normals/authored/sprite_masks.rs` 从选中场景和可解析的 Prefab 模板收集 Sprite Mask 切片，复用图集清单、页、源图及侧车的打包流程。已引用的无效切片按 Cook 依赖错误报告。
- `crates/me-render/src/sprite_assets/world_mask.rs`、`crates/me-editor/src/canvas_preview.rs`、`crates/me-player/src/presentation.rs` 接入原生实时和离屏帧。定向命令 `cargo test -q -p me-render --lib world_mask_stable_slice_republishes_and_recovers` 通过 1 项，覆盖稳定 GUID／切片从第 0 页移至第 1 页、缺页 Alpha 回退、缺片撤销与去重、资源放回后恢复。
- **待合入验证。** 本隔离分支的 Cook、Editor 和 Player 入口依赖并行的 `subtask_f9b63819` 归档字段与 `subtask_be75a010` 世界绑定接口。合入后执行 `cargo test -q -p me-cli world_mask_sprites_stage_scene_and_prefab_atlases_and_source_slices`，分别快检 `cargo check -p me-editor --message-format=short` 和 `cargo check -p me-player --message-format=short`。由 `task_310a3af8` 复验 SM-05 的固定双端探针、Cook 独立包和冻结回放。风险覆盖共享图集换页时的旧捕获、同 GUID 放回和 Prefab 专用图集。实采产物写入 `tmp/docs-artifacts/sprite-mask-2d/`。

## Sprite Mask｜作者入口无头回放（`subtask_a4d3eb28`）

- Editor 探针位于 `crates/me-editor/src/headless_frame_debugger.rs`、`crates/me-editor/src/headless_frame_debugger/sprite_mask_authoring.rs` 和 `crates/me-editor/src/headless_frame_debugger/sprite_mask_authoring/cases.rs`。从隔离夹具加载 `Range`、`Threshold`、`Overlap`。通过 `EditorInputController` 驱动 200 px Inspector、Hierarchy、Scene 和 Play 工具栏，逐步核对范围修复、Cutoff 草稿、断链保留及重绑、Undo／Redo、只读门控和 Stop 恢复。
- 仓库根目录复跑 `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-sprite-mask-authoring tmp/docs-artifacts/sprite-mask-2d/authoring`。报告 `tmp/docs-artifacts/sprite-mask-2d/authoring/authoring-report.json` 记录逐步结果、退出码、Scene 局部差异和 `320×180`／`640×360` Game 孔径像素。命令输出报告 BLAKE3。Scene 比较同一视口的选取前后帧，Game 比较合成区及独立离屏成品全帧。
- 基线 `2b68222` 上的单包 `cargo check -p me-editor --message-format=short` 退出 0，夹具 `python -B scripts/generate-sprite-mask-2d-fixture.py check` 退出 0，25 个文件逐字节一致。Debug 回放在 Vulkan／AMD Radeon RX 6800 XT 上退出 1，5 组失败。Range、Threshold 和 SM-03 双档的 17 个 Game 像素比对通过。缺失的布局控件为 `SpriteMask2D_LowerLayer`、`SpriteMask2D_Cutoff`、`SpriteMask2D_Source`、`SpriteMask2D_Interaction`，Scene 点击未选中 M1。该基线尚未集成作者控件和 Scene 选取实现。报告 BLAKE3 `b6b8eff080956c554150614cd94e198d3899806af616bdba63d17ee31fbb1109`，主工作区留存于 `tmp/docs-artifacts/sprite-mask-2d/subtask_a4d3eb28/authoring/`。
- 固定双端、Cook 和冻结回放批次由 `task_310a3af8` 执行。集成时以作者入口 `task_18df3e53` 的 Inspector 与 Scene 实现复跑本探针，重点核对资源刷新后的断链诊断、鼠标松手事务和 Scene 辅助层隔离。 [Sprite Mask 规格](designs/sprite-mask-2d.md)

## Sprite Mask 场景归档与历史迁移（`subtask_f9b63819`）

- [Sprite Mask 规格 §1、SM-07](designs/sprite-mask-2d.md)。`crates/me-scene/src/format.rs`、`format/{binary.rs,legacy/,spawn.rs,prefab_edit.rs}`、`prefab_diff/fields.rs` 和 `canvas_transaction.rs` 保存 `sprite_mask_2d`、`sprite.mask_interaction` 和原始范围／切片身份，复用记录的快照、Prefab、复制粘贴和撤销重做路径。此分支以 `MSCENE33` 为前版并写 `MSCENE34`。
- 固定见证 `crates/me-scene/src/format/fixtures/sprite_mask_v33.{ron,bin}` 由 `a6e3ecc` 的旧写入器生成，BIN 为 6,888 字节，SHA-256 `aa0904e545ac86e8c7d9b1cfebc57fc6a9315d035ad170eae9536a91adeb4422`。独立见证 Canvas 遮罩、碰撞配置和旧 Sprite 仍可读取，世界遮罩缺省、接收模式为 `None`。
- 复现命令为 `cargo test -q -p me-scene --lib --message-format=short -- format:: --test-threads=1`。合流后的 SM-07 双端实测由 `task_310a3af8` 汇总，核对旧档成品画面、无 World Mask 事件／附件，以及共帧 Canvas IM-06、IM-12 和效果零模板写入。若其他业务先写入同一 schema，合流时按实际布局顺延并保留对应历史读取路径。
- 在本单源码与 `subtask_be75a010` 当时的 `me-render` 快照上使用共享缓存执行，148/148 通过，包含 3 项新增用例。命令输出和 15 个依赖文件的指纹存于 `tmp/docs-artifacts/subtask_f9b63819/`。依赖清单 SHA-256 为 `0eacd91d6c3e717667c3b7aad168f2ab80e0cb069ba0cfe3604d5c84767639dd`。渲染快照已从本单工作区撤下，正式合流后复跑同命令。

## Canvas 文本链接解析与命中基线（`task_15412f5c`）

- 合入 `9996c77` 富文本解析与布局、`a77cf28` 场景组件与归档、`87c8ec1` 脚本路由。Bridge 的 `canvas_text_links.rs` 接入共享塑形、裁剪、指针捕获与同帧重排，`canvas_text_links_verify.rs` 提供双分辨率 CPU 回放。Editor 和 Player 均接受 `--nographics --verify-canvas-text-links <report.ron>`。
- 返工同步主线 `fce6b82` 后写入 `MSCENE36`。冻结多边形 `MSCENE35`，以字节复编码区分粒子子发射和文本链接各自的旧 `MSCENE34` 布局，保留 `MSCENE33` 及更早的迁移。
- 合流分支执行 `cargo test --locked --offline -q -p me-ui-bridge --lib --config profile.test.package.me-ui.debug=0 --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-script.debug=0 --config profile.test.package.me-ui-bridge.debug=0 -- canvas_text_links_`，2 项通过。内置 CPU 夹具在 1280×720 与 960×540 分别执行 LK-01～10，覆盖命中、失效原因、轨迹、父按钮隔离与单次派发。
- `cargo test --locked --offline -q -p me-scene --lib --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-script.debug=0 -- canvas_text_links particle_subemitter_tests` 通过 11 项，覆盖两种旧 `MSCENE34` 解码、原版 `MSCENE33`、旧 RON 原字节保存、组件撤销和子发射引用。日志 SHA-256 为 `bridge.log` 的 `1a477f6e4f1e65ed51f7714dfa9f42bf8f6abbd19e0d046e0b38d07ce874b061` 和 `scene.log` 的 `a88c0e77f414b0c5195161163c55273b6666776ee2fb5f87e470a40a77ad9fac`。
- 合流版 Player 和 Editor 单包类型检查均通过。Editor 默认配置首轮复用了旧分支元数据，复跑对 `me-ecs`、`me-vfx`、`me-scene`、`me-ui`、`me-script` 和 `me-ui-bridge` 添加 `--config profile.dev.package.<crate>.debug=0`，继续使用共享缓存。通过日志为 `editor-check-retest.log` 和 `player-check.log`。
- LK-09 Editor 返工走 `SaveSceneBtn` 和正常文档加载入口。`cargo test --locked --offline -q -p me-editor --bin me-editor lk09_editor_save_preserves_legacy_ron_and_existing_sidecar -- --nocapture` 退出 0，1/1 通过。含 CRLF、注释及独立标题的 `MSCENE33` RON 无修改保存字节差为 0。通过 Editor 事务编辑后文件更新，重开保留标题、字面量和编辑内容。再次无修改保存字节差为 0，原 `.meta` 全程字节一致。
- 返工后归档定向 13/13、退出 0。复用上方 `me-scene` 命令并追加过滤词 `pre_polygon`，覆盖冻结的多边形 `MSCENE35`、原主线 `MSCENE34` 碰撞体与子发射读回、两种 `MSCENE34` 兼容及 `MSCENE36` 写回。返工证据及最新主线预检在 `tmp/docs-artifacts/canvas-text-links/task_15412f5c/lk09/receipt.json` 所在目录。
- 返工候选用 `cargo check --locked --offline -p <crate> --message-format=short` 复查 `me-editor` 与 `me-player`，均退出 0。Editor 复用上方六个缓存配置，Player 使用默认配置。
- 固定字体、正式双端抓帧与像素取样留待 Release 候选批次。定向检查产物写入 `tmp/docs-artifacts/canvas-text-links/task_15412f5c/`。

## 2D 相机堆叠 Inspector 交互与状态 UE（`task_17fbb373`）

[Inspector 行布局、状态与离屏布置](designs/camera-stack-2d-ue.md)已交付。按系统 §1／§4 校对选择资格、稳定引用、整行重排、掩码事务及 Play 只读。待固定 Release 通过系统 §6 的后台驱动复验 CS-01／02／04／07，证据存 `tmp/docs-artifacts/camera-stack-2d/`。本条随相机堆叠登记。

## 组件脚本热重载固定 Release 复审（`task_e5d2b23a`）

**HR-01～06、生命周期和双端动画回归通过。D12 延迟门禁失败，候选暂缓签收。** 复用干净的 `fce6b82ec71133391835b1dc43b04ca6975a8e42` Windows x64 MSVC Release，Rust／Cargo 1.100.1、锁定离线构建。候选清单 SHA-256 为 `6e7b979537265773d7f1c644cd837aa02698b7924fd9c78d884e0d25fe579f01`，Editor 为 `1b0ec052bdffadd63881006f1bae0c60bd193b5db1d8c4a2dac8dbf490746236`，Player 为 `2eab42e444e47e95c0feb40c2e5f5e07da00bd23096e4b4bf87cf7fa5e49b10f`。[冻结清单](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/release-fce6b82/candidate.json)

- 复算 HR-01～06 的 37 条记录指纹，退出 0，无失败。生命周期退出 0。Player 健康夹具的 A／B／U 在同一 Rev1 初始化并推进到 F3，F2／F3 各向 A 的槽 11 派发一次，退出 0。独立短路径动画回归 42 条命令均退出 0，日志及矩阵指纹与回执一致。[HR 回执](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/producer-hr01-06-fce6b82-20261202T121712240089Z/receipt.json) · [生命周期与 Player](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/producer-hr01-06-fce6b82-20261202T121712240089Z/regression/receipt.json) · [动画矩阵](../tmp/docs-artifacts/hr158-121934059806/receipt.json)

| D12 测量 | 旧冻结 Editor `2b0d06e` p95／退出码 | 冻结 Editor `fce6b82` p95／退出码 |
| --- | ---: | ---: |
| 制作人首轮 | 未执行 | 108.288 ms／101 |
| 制作人短路径对照 | 108.385 ms／101 | 110.105 ms／101 |
| 本轮隔离短路径，旧基线先行 | 108.673 ms／101 | 109.142 ms／101 |

本轮用上一份回执已登记的 `2b0d06e` 做环境对照，其 Editor SHA-256 为 `d90c5849f299ab0d0fa8f6cef24391cd5ef8bdb686f4f15f09f4d9957f21aeb3`。两份冻结程序使用同一短路径工作目录，7 个夹具文件和侧车与两候选 Git 输入逐字节一致。每次测量保留 20 个按执行顺序记录的完整 DAP 往返样本，另存首轮预热。门禁是第 19 个排序样本严格小于 50 ms。[本轮逐命令和 40 个样本](../tmp/docs-artifacts/d12-135208504515/receipt.json)

最小复现从 `tmp/docs-artifacts/d12-135208504515/` 运行。输出目录分别用 `a`、`b`，复跑时另取空目录名。

```powershell
& 'G:/work/github/MEgine/target/animation-events-release-2b0d06e/bin/me-editor.exe' --nographics --verify-script-debugger a
& 'G:/work/github/MEgine/target/candidate-validation/fce6b82ec71133391835b1dc43b04ca6975a8e42/windows-x64-release/me-editor.exe' --nographics --verify-script-debugger b
```

当前环境未达到旧基线门禁。两版传输轮询代码一致，短路径实测 p95 差 0.470 ms，VM 直接探针分别为 0.171 和 0.120 ms。测量前后独立 Win32 `Sleep(1)` 探针多落在约 15–16 ms，共享 DAP 服务采用 1 ms 定时轮询。证据指向共同的等待与往返路径，尚未单独定位每个等待阶段。D12 归程序侧继续定位，同一冻结 Editor 的 `task_7b760de8` 放行保留至 D12 复审通过。[旧基线原始样本](../tmp/docs-artifacts/d12-135208504515/a/latency-report.ron) · [冻结候选原始样本](../tmp/docs-artifacts/d12-135208504515/b/latency-report.ron)

### D12 修复候选复验 · `559eb68`

**Windows x64 Release 复审通过，放行 `task_7b760de8`。** 当前分支包含 `rewrite/v2@72995a9` 和 D12 修复 `9ff9106`，保留 `8eab950` 及上方首轮、短路径失败记录。试合并与差异检查均退出 0。用共享缓存运行 `cargo build --locked --offline --release -p me-editor --message-format=json-render-diagnostics`，构建和 Editor 角色核验均退出 0。冻结 Editor SHA-256 为 `633eff0e4370e1d22eaf268d8b3bf624c74d49fa8863bd64ad8d5ff4a81cb414`。[候选清单](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/release-559eb68/candidate.json) · [同一 Editor 交接](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/release-559eb68/editor-handoff-task_7b760de8.json)

| 串行短路径对照 | 首帧 | 暖采样 | p95 | 退出码 |
| --- | ---: | ---: | ---: | ---: |
| 环境对照 `2b0d06e` | 106.322 ms | 20 | 109.454 ms | 101 |
| 原冻结 Editor `fce6b82` | 81.828 ms | 20 | 109.305 ms | 101 |
| 修复候选 `559eb68` | 0.400 ms | 20 | **0.450 ms** | **0** |

- 同一短路径 `tmp/docs-artifacts/d12r-151708692787/` 下依次执行三个冻结 Editor 的 `--nographics --verify-script-debugger anchor|before|fixed`。旧版均命中原延迟门禁。修复版 20 个暖样本最大 0.456 ms，`DebugMover.ts:21` 的 Locals `rawDelta=0.5` 断言通过，DAP S1–S9 通过，挂栈时 Stop 为 1.731 ms。三组逐次记录、实际 argv／退出码及原始报告 SHA-256 均收入回执。[Release 回执](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/release-559eb68/receipt.json)
- 同一 Editor 执行 `--nographics --verify-script-hot-reload hr` 退出 0。既有入口随 HR-06 运行整套夹具。HR-06 的 Editor 手动 Step、DAP 恢复／重绑及挂栈 Stop 三项通过。DAP 暂停与 F2 保持旧代、零提交，F3 一次发布，A／B／U 为 Rev2／Rev2／Rev1，A 的 X=12，重绑后的 `sharedDelta=10`，F2／F3 各派发一次。Pending Stop 零提交，恢复作者坐标、速度、选中项、脏标与 Undo／Redo，重开再从 F1 启动。退休回调的写入与日志禁用诊断随回执保留。
- 复核原候选及 73 个夹具／驱动文件的指纹后，沿用原 HR-01～05、生命周期、Player F2／F3 和 42 项动画证据。D12 唤醒路径由 Editor DAP 桥接启用，Player 会话保留空调试钩子。[复用核对](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_e5d2b23a/release-559eb68/reuse-audit.json)


## 2D 相机堆叠主屏计划、世界合成与帧调试（`subtask_85f507a2`）

- `crates/me-render/src/camera_stack_2d.rs` 和 `camera_stack_2d/` 提供运行时组件、主屏计划、诊断及提交接口。调用方提供候选实体的文档稳定 ID、层级顺序、活动状态和目标分类，提供世界及光照实体的场景层，并按计划顺序准备各相机的 WorldSpace／ScreenSpaceCamera 画布包及一个全局 Overlay 包。由 `plan_camera_stack_2d` 使用设备限制构建计划，常规渲染和 `capture_camera_stack_2d` 共用 `CameraStackDrawInput2D`。
- `frame_2d.rs`、`frame_camera.rs` 和 `pixel_perfect.rs` 复用 2D 有序世界流、画布效果及整数视口。`frame_debugger.rs` 使用同一计划逐步回放。`FrameCaptureReport::camera_stack_pass` 从已序列化的提交标签读取稳定相机身份、次序和阶段，附件字段保留实际 Load／Clear 及无深度附件状态。
- 单包定向 7 通过、0 失败，退出 0。命令 `cargo test --locked --offline -q -p me-render --lib --message-format=short -- camera_stack_ frame_debug_2d_ pixel_perfect --test-threads=1`。覆盖 CS-01／03／04 的渲染与计划侧条件、CS-06 的辅助目标排除及按成员提交、CS-09 的离屏截断回放。320×180 和 400×240 的常规帧与末步回放最大通道差均为 0，并核对 UNORM 目标、三段中间色、全局 Canvas 前后颜色、混合世界流顺序及逐相机光照。Base 一次颜色 Clear，Overlay 均 Load。有深度时逐相机清除到 1.0，无深度时报告无附件。
- 主工作区证据 `tmp/docs-artifacts/testing-batches/camera-stack-2d/subtask_85f507a2/me-render.log` 的 SHA-256 为 `9f14cccf987a8ff0575ebb2e91a54c1bd6cbd870a284fea494c0ab31cca22ac4`。同目录 `verify-managed.ps1` 复用共享 `target/` 在受管队列内执行定向命令。
- 集成批次需接入 Editor／Player 主屏与输入归属、场景往返，并在同一 Release 候选复验 CS-01～09。重点核对宿主在 Resize、零尺寸和成员恢复后共同更新计划与输入，以及辅助生产前序和 Base 回退时的画布筛选。

### 多边形 Collider2D · Windows Release 固定候选（`task_5c14ac13`）

候选源码 `2b682224a2ec3b7ae6d1383350b65f2d17270dbb`，构建前后工作树干净。使用受管共享缓存执行 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics`，Windows x64 MSVC Release 构建退出 0，双端角色标识通过。候选、指纹及两档离屏证据由本机共享目录 `G:/work/github/MEgine/tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/2b68222/` 发布。该验收登记计为 0 个新功能任务。

后台复跑入口为 `crew-build -- python scripts/verify-polygon-collider-2d.py --editor <候选 Editor.exe> --player <候选 Player.exe>`。两档 Editor（1280×720、880×640）各通过六项真实 Scene 输入回放并生成 21 张抓帧，涵盖 PC-03 修复、PC-06 顶点事务及 PC-07 重开与 Play／Pause／Stop。Player F0 成功加载 Editor 保存场景及两种 PC-08 旧档。Player 接缝位置抽样在 F105 到 F106 横跨 x=2，F210 位置为 (3.749986, 2.149929)。首轮通用抓帧的参数组合被拒绝，使用 `--headless-capture` 的补跑已通过，上述 Player 结果见 `run-17105250/player-retry/receipt.json`。

Player 专用多边形验收入口返回未知参数。F0 加载与位置抽样仍缺射线 TOI、字段、法线和逐步事件等门禁证据。PC-01～08 整单暂未签收，跨包与既有物理回归及双端分项复核由本单续记。

## Prefab 变体固定 Release 双端验收（`task_1437de99`）

复用 `9ee3cddf3a440594317556999901b4bf954d61a3` 同次构建的 Windows x64 MSVC Release Editor／Player／CLI，源码树 `c91edcc92874e56fd0ee6561010f13a2ad8654fc`。构建前后工作树干净，Rust／Cargo 1.100.1、锁定离线、ThinLTO、16 codegen units。候选清单 SHA-256 为 `65a6fbafc4caf079376a7de56c8c0b388081135fae3e5f94c176e938aca04eb0`。复算三个程序、构建日志及回放证据，均与清单一致。[候选清单](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/candidate.json)

| 验收项 | 固定候选结果 |
| --- | --- |
| PV-01～02 | 1／1、3／3。六实例身份、内部引用、继承传播及同值来源通过。 |
| PV-03～05 | 4／4、7／7、3／3。还原、Apply 影响、Undo／Redo 及外改冲突守恒通过。 |
| PV-06～07 | 4／4、6／6。缺源维持物化、异 GUID 拒恢复、同 GUID 原地恢复并保留 A3 本地覆盖。五类坏链 Cook／Build 拒绝，旧 Prefab 及版本来源回归通过。 |
| PF-AP-01～06 | 24 个明细与 6 个汇总通过，复用同次回放内的正式 Apply 入口。 |
| PV-08 | Windows Cook／打包退出 0，包内冻结 Player 两档空工作目录离屏均退出 0。1280×720 与 1024×768 各六点均为 R/Y/Y/C/R/M，Editor Game／Player 全帧 RGBA 最大通道差均为 0。 |

回放命令为 `<冻结 Editor> --nographics --verify-prefab-variants <当前检出下的空证据目录> --prefab-cli <冻结 CLI>`，退出 0。PV-08 用该次 PV-06 实测恢复态副本执行 `<冻结 CLI> build <副本> --target windows --out <独立包>`。递归包清单 SHA-256 为 `65523f7ea062a1b440209b14c1b39e61db76c6f23bb742927b4911093a69afc4`，包含 6 个发布文件，B／V1／V2 源及侧车均缺席。包内 Player SHA-256 匹配冻结候选，作者文件指纹保持。运行生成的 `Library/.project-active.lock` 有独立记录。首轮 Player 命令同时传 `--nographics`、`--headless-capture`，因未提供 `--out` 退出 1，随后使用单帧离屏入口 `--headless-capture` 复验通过。[事务与 Apply 回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/replay/receipt.json) · [逐命令、递归包与像素回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/pv08-final/receipt.json)

Android 测试载荷从 `9ee3cdd` 暂存取源码，执行 `cargo test --locked --offline -p me-cli --bin me-cli --message-format=short -q --config profile.test.package.me-asset.debug=0 --config profile.test.package.me-scene.debug=0 --config profile.test.package.me-cli.debug=0 -- android_payload::tests::`，退出 0，2／2。覆盖变体继承的动画、Sprite、脚本依赖及坏依赖的零写入拒绝。[测试载荷回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/android-payload-retest.json)

实际 Android 构建为 `crew-build -- <冻结 CLI> build <PV-06 副本> --target android-apk --release --abi arm64-v8a,x86_64 --out <新发布目录>`。首轮缺省环境报 `AndroidJdkMissing`、退出 4。补齐 JDK 21、SDK 35、NDK r27c、Gradle 8.10.2 后依次遇到宿主 libclang 搜索、动态加载及 QuickJS 资源头路径问题，均有退出 5 的失败回执。最终使用可独立加载的 libclang 18.1.1，并以 `BINDGEN_EXTRA_CLANG_ARGS` 指定 r27c sysroot 和 Clang 18 资源目录，两套原生库与 APK 打包均通过，退出 0。

APK SHA-256 为 `8a01056c8e956915072f8dc4965f073091713c216046775d33abcde47291de40`。发布清单为 `cargo_profile=release`、`debuggable=false`，APK 内 arm64-v8a／x86_64 两套原生库和 SixInstances BIN 均存在，B／V1／V2 源与侧车均缺席，作者输入指纹保持。文件名带 `-debug.apk`，使用 CLI 的本地 QA 签名路径。[实际 APK 构建回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/android-release-final.json) · [Windows 干净发布副本](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/pv08-published-package.json)

**Android 设备运行未通过首帧 Ready。** 对同一 APK 在独立无头 x86_64 AVD 上分别使用 SwiftShader 与宿主 GPU。两轮 `adb -s emulator-5578 install -r <APK>` 和 `adb -s emulator-5578 shell am start -W -n com.mengine.prefab_variant_replay/com.mengine.player.MEngineActivity` 均退出 0。日志均到达 `scene_restore`，SwiftShader 最后停在 Vulkan `surface_acquire`，宿主 GPU 达到 `frame_submit`。两轮 30 秒观察窗内均无 `MENGINE_LAUNCH_REPORT Ready` 或已呈现首帧，专用 AVD 随后正常关闭。设备回执保留实际命令、日志和 APK 指纹，允许程序在同一 APK 上定向复现。Windows 验收和 APK 打包可复用，整单签收及 `task_c0658a1a` 的 Editor 交接待设备首帧门禁复审。[SwiftShader 设备回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/android-device-run/receipt.json) · [宿主 GPU 设备回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/release-9ee3cdd/android-device-run-host/receipt.json)

### Android GLES 首帧复验 · `1b0374c`

**正式双 ABI APK 构建与宿主 GLES 设备门禁通过，放行 `task_c0658a1a`。** 当前分支已同步 `rewrite/v2@599c628`，包含 GLES 修正 `0683f8d`，试合并和差异检查均退出 0。**Windows PV-01～08 与 PF-AP-01～06** 沿用 `9ee3cdd`，复核 18 条回放证据、6 个发布文件及两档原始全帧。两档 RGBA 最大差为 0，B／V1／V2 源及侧车缺席。**Android 测试载荷**沿用旧候选 2／2 通过的独立回执。[原通过项复核](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/android-gles-1b0374c/reuse-audit.json)

| 复验层 | 实测 |
| --- | --- |
| 正式 APK | 在受管队列内，用冻结 CLI 对 PV-06 恢复态副本执行 `build <副本> --target android-apk --release --abi arm64-v8a,x86_64 --out <包目录>`，使用 `1b0374c` 的原生源码，退出 0。作者输入前后哈希一致，APK 内启动 BIN 与旧 APK 逐字节一致，两套原生库均重编并满足 16 KB 对齐，`zipalign` 和 V2 签名校验退出 0。 |
| 首次设备采集 | 同一 API 36 x86_64 AVD 宿主 GLES，`Ready`、`rendered_frames=1`。截图仍有系统 Splash 图层，颜色判定退出 1，保留该次记录。 |
| 设备补证 | 同一 APK 和 AVD 配置，安装、启动和截图均退出 0，启动目标 `assets/prefab-variants/scenes/SixInstances.mscene.bin`，837 ms 报 `Ready`、`rendered_frames=1`。640×320 画面六点 `R/Y/Y/C/R/M`，设备门禁退出 0。 |

APK SHA-256 为 `4c4cdc278f20d588a66c0db2bf2b7c4d14c5a517ddf84ad451ff650a1a4e1730`。同一无头 AVD 使用 `-gpu host -feature -Vulkan`，附完整启动、ADB 命令、退出码及截图指纹。宿主 Vulkan 的旧驱动崩溃证据保留，复核覆盖由 arm64 真机或更新驱动后的 AVD 承接。[正式 APK 清单](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/android-gles-1b0374c/candidate.json) · [首轮记录](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/android-gles-1b0374c/receipt.json) · [设备通过回执](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/android-gles-1b0374c/after-splash/receipt.json) · [原冻结 Editor 交接](../tmp/docs-artifacts/testing-batches/prefab-variants/task_1437de99/android-gles-1b0374c/editor-handoff-task_c0658a1a.json)


## Prefab 变体覆盖来源与写回反馈走查（`task_c0658a1a`）

- 走查记录 `551b865` 随 `f054551` 合入。沿用 `task_1437de99` 的 Windows x64 Release Editor `9ee3cdd` 和六实例夹具，覆盖 [Prefab 变体规格 §2～3](designs/prefab-variants.md) 与 [Apply UE §2～4](designs/prefab-apply-ue.md)。核对 Editor、CLI、交接清单和 12 份夹具相关输入。
- `python -B scripts/generate-prefab-variants-fixture.py --check` 退出 0。冻结 `me-editor --nographics --verify-prefab-variants <工作树相对输出目录> --prefab-cli <冻结CLI>` 首轮绝对路径被拒绝，退出 1，换相对路径复跑退出 0。PV-01～07 共 28 步、PF-AP-01～06 共 24 条观察通过。三层来源、直接模板与基础还原、单笔撤销重做、只写 V1、冲突重审及原 GUID 重扫通过。恢复色序为 R／Y／Y／C／R／M，两档 Game 帧指纹与上游一致。
- `880×640` 离屏布局的 200 px Inspector 共 8 组横向溢出 0 px、按钮中心 16/16 命中。变体确认专项沿用 `task_95606711` 的定向日志，本轮源码探针在共享队列中取消。真实分隔条、原生焦点／DPI、系统 IME／剪贴板待批次验证。[实际命令、退出码和证据](../tmp/docs-artifacts/testing-batches/prefab-variants/task_c0658a1a/receipt.json)

## D12 TCP 传输就绪唤醒（`subtask_a6ce0372`）

- `crates/me-script-dap/src/server.rs` 复用锁定的 `polling 3.11.0`，按监听与连接就绪推进，Engine 输出、停服、主动断开和端点释放通过 poller 通知唤醒。新增 `DapServer::start_with_wake`，在 Engine 入队成功后调用桥接回调。保留回环、TCP_NODELAY、单客户端、队列容量及 10 s 握手、2 s 写入停滞、250 ms 断开刷出期限。
- Windows Debug 真实 TCP 回环，客户端 `write_all` 返回至服务端最后一次 `read` 返回，取成功的 `threads` 请求 40 次，去掉一个预热样本。旧轮询中位数／p95 为 8044.6／14676.5 µs，新版为 24.3／35.7 µs，最大值 15240.4 → 39.4 µs。保留一个最小值 −14.4 µs，服务端读打点早于客户端写返回打点。两轮使用相同探针。
- 旧实现 `05a3a49` 加同一测试打点后，`cargo test --locked --offline -q -p me-script-dap --lib loopback_request_write_to_server_read -- --nocapture` 通过 1 项，退出 0。合入实现后，`cargo test --locked --offline -q -p me-script-dap --lib --test loopback --message-format=short -- --nocapture --test-threads=1` 通过 8 项，退出 0。覆盖入队唤醒、静默连接上的 Engine 输出、主动断开及端点释放，并复验单槽占用、异常帧和重连。
- 主工作区 `tmp/docs-artifacts/script-debugger/subtask_a6ce0372/` 的 `before.log` SHA-256 为 `28ad21804561ff3957782da1f6d55741598c94b1e5f7019cda7f16e7b79ec00d`，`after.log` 为 `c5549a75ac76062be6f203ee7fdd12c4c7bd57474635130426ec3d5ff666fb77`。Editor Bridge 集成后按 [调试器规格 §5.2–5.3](designs/script-debugger.md) 复验 S1–S9 与 Release 断点到变量可读门禁，重点覆盖暂停时断开及停止。

## 组件脚本热重载反馈走查（`task_7b760de8`）

按 [热重载规格 §3–4](designs/script-play-hot-reload.md) 走查 Console 和 Inspector，并核对 DAP 暂停条。复用 QA 台账 `6c7b586` 与交接的 Windows x64 Release Editor `559eb68`，Editor、候选清单、Release 回执、原 HR 步级回执的 SHA-256 均与交接相符。当前工作树的 17 个热重载夹具文件逐字节对应候选。走查涉及 `assets/script-play-hot-reload/`、`crates/me-editor/src/headless_script_hot_reload.rs`、`crates/me-editor/src/headless_script_hot_reload/debugger.rs`、`crates/me-editor/src/inspector_script.rs`、`crates/me-editor/src/inspector_script_input.rs`、`crates/me-editor/src/script_ui_state.rs` 和 `crates/me-editor/src/script_debug_ui/`。

| 检查项 | 判定与证据 |
| --- | --- |
| HR-06 暂停与恢复 | 通过。Editor 暂停原因为 `Gate(EditorPaused)`，手动 F3 仍为 Rev1，正常 F4 发布 Rev2。DAP F2 Pending 零提交，保留 `B.ts:14:5` 的栈及变量，单步沿用旧代，Continue 后 F3 发布一次并重绑断点，`sharedDelta=10`。Inspector 和 DAP 暂停条分别使用 `Pending · Editor paused` 和 `Pending · Debugger breakpoint`。Frame Debugger 冻结提示 `Pending · Frame Debugger frozen` 已核对源码，固定候选该状态缺单独抓帧。 |
| HR-02 TS 语法与初始化异常 | 通过。语法拒绝主位置为 `step.ts:2:21`，受影响组含槽 #11／#12。直接 `onStart` 抛错主位置为 `B.ts:12:49`，定位槽 #12。三类失败分支在 F4 均为 `x=22, counter=4`，A／B 留在 Rev2，U 连续运行。 |
| HR-02 不支持的宿主操作 | **主源码定位失败。** `replay-rejected / rejected_f4` 的主位置为 `eval_script:111:82`，栈内的原始调用位置为 `B.ts:12:63`。Inspector 的 Open Source 读取主位置，导航器要求工程资产内存在的脚本，因此主按钮无法跳转。Console 将同一主位置置顶，首选 IDE 动作禁用，作者帧仍可通过堆栈行访问。修复后复验主按钮与首条 Console 堆栈均以 `B.ts:12:63` 为目标，并保留原始堆栈供诊断。 |
| HR-03 成功与恢复 | 通过。正常换代为 `Applied`。三个失败分支修复后 F5 都返回 `Applied · Generation 2 · Recovered` 对应的回执，`x=122, counter=5`，同指纹再次通知零提交。 |
| HR-04 重新 Play 提示 | 通过。共享全局入口依赖返回 `Rejected / SharedGlobal`，提示「停止后重新 Play 生效」，F3 仍执行 Rev1。 |
| HR-06 Stop | 通过。DAP Pending 下 Stop 零提交，旧观察票据失效，运行时状态为空，Editor 退出会话时清空 Inspector 热重载状态。作者位置恢复为 `x=0`，速度为 `7`，选中 A，恢复原脏标及 Undo／Redo。再次 Play 读取磁盘 Rev2，从计数 0 初始化。 |

从仓库根运行，`$editor` 取 QA 交接里的 `editor.path`。复现缺陷时查看生成的 `steps.jsonl` 中 `replay-rejected / rejected_f4` 的 `observed.reload[0].state.failure`。

```powershell
& $editor --nographics --verify-script-hot-reload tmp/docs-artifacts/hr7b76
& $editor --nographics --verify-script-ui tmp/docs-artifacts/hr7b76/lifecycle-ui
```

- 两条固定候选命令均退出 0。热重载回放包含 37 条 JSONL 记录。原断言未覆盖宿主操作拒绝的主位置。脚本 UI 命令在 1600×900、1024×720、880×640 通过，抽检生命周期夹具的错误／Console 堆栈帧与 Stop 帧。该命令绑定生命周期夹具，固定候选的热重载回放只输出状态回执。上述截图作为同候选的界面参考。
- 共享验证后续目标为 Windows x64 Release `me-editor`，复用热重载夹具和生产 UI 树，为普通／DAP／Frame Debugger 暂停、拒绝、恢复、需重开 Play 和 Stop 增加离屏状态捕获及源码导航断言。程序先修复主源码选择，再按本轮复现定向复验。
- 主工作区 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_7b760de8/` 保留逐步回执、命令日志、抽检图和复核脚本。逐步回执 SHA-256 为 `7dcf1af042aa9d45f198f7bc7838442eb54ab98e663f559fb7c64a80d14f3bfe`。[本轮回执](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_7b760de8/receipt.json)

## Canvas 图像遮罩作者操作与窄栏走查（`task_0400124b`）

复用 `f926fc8` 冻结 Editor、隔离夹具及同候选双端证据。Editor 离屏 10/10 组通过，退出 `0`，四张抓帧指纹与 QA 一致。`native-fixture` 无窗口启动返回 Ready。逐项记录 IM-01～03、IM-08～13 的作者操作、Scene 探针、Stencil 回放和 `200 px` 中心命中。IM-DESK-01 系统 IME、IM-DESK-02 跨窗释放均未执行，待独立交互式 Windows 会话补证。[UE 回填](designs/canvas-image-mask-ue.md#51-固定候选走查回填task_0400124b) · [证据索引](../tmp/docs-artifacts/testing-batches/canvas-image-mask/task_0400124b/evidence-index.json)

## 2D 子发射固定候选验收补记（task_d35f1849）

- 固定候选 `fce6b82ec71133391835b1dc43b04ca6975a8e42`；冻结清单 SHA-256 `93c5ed20102682bd3c31a331f515f47e0fd95e92c3a1641ed2b7c0c76d185128`。Editor `1b0ec052bdffadd63881006f1bae0c60bd193b5db1d8c4a2dac8dbf490746236`、Player `2eab42e444e47e95c0feb40c2e5f5e07da00bd23096e4b4bf87cf7fa5e49b10f`，本次复算均匹配。清单记录构建前后干净、Release、x86_64-pc-windows-msvc、Rust/Cargo 1.100.1 和构建退出 0；当前工作树已前进至 `bac06a2`，夹具及旧 RON 相对固定提交差异检查退出 0。
- 原 `producer-smoke-fce6b82-20261202T121402614288Z/receipt.json` 记录 Lethal 双端首轮均退出 0、F0～F3 报告哈希一致；F2 两次 Collision 出生 ord 0、1，seed 37，坐标 `(0.5,0,0)`。这不是全量 SE-01～06 通过。原回执及 `release-fce6b82/inputs-audit.json` 保持不变。
- 本次提交受管队列运行 Lethal 第二轮、SameTick、Capacity、Recovery、LocalPose、Boundaries 两端各两轮的连续帧；队列未启动并在等待后中止，未产生运行结果，不能记录通过或失败退出码。完整真值对账与负例、预算变体、同身份恢复、Stop／停用、旧 RON／BIN 双端各两轮及 Editor F2／F3／Scrub 会话均待补验。原 `se01-05/summary.md` 与预期清单保留。


## Canvas 内联精灵｜72995a9 首轮验收（`task_57e18577`）

**候选 `72995a9` 验收未通过，`task_a708c34d` 暂不放行。** 固定 Windows x64 MSVC Release 三端已复算。Editor 复用 `559eb68` 的产物，两棵树只差验收台账。Player／CLI 由受管队列执行 `cargo build --locked --offline --release -p me-player -p me-cli --message-format=json-render-diagnostics`，退出 0。相对本次工作树 `599c628` 的唯一程序差异位于 GLES 专用分支和定向测试，本轮复跑实测为 Vulkan，沿用冻结候选。[三端候选清单](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-72995a9/candidate.json)

| 用例 | 判定 |
| --- | --- |
| IS-01／02 | 独立包 320×180、640×360 的混排边缘与孔、折行后的图标与旧位置均符合取样真值。Editor Game 指定尺寸输出、双端首选尺寸、基线及高图标布局证据缺失。 |
| IS-03 | **行外点击验收失败。** 原工程 Player 与包内 BIN 场景，两档点击透明孔 `(67,52)` 均派发一次 `reward`，按钮零点击。独立会话点击 `(51,70)` 均无链接事件，祖先按钮计数为 `[0,0,1]`，夹具要求零。该点在祖先按钮 `[40,40,80,96]` 内，链接规范只要求命中有效分片时抑制祖先按钮。请策划和程序确认行外点击契约及夹具；裁剪后取消仍缺证。 |
| IS-04 | Player 实测按钮朗读名为 `中金币A`，子单记录失效切片仍保留名称。空 alt 前后像素／布局、密码隐私及双端语义矩阵缺证。 |
| IS-05 | 独立包隔离副本移走图集页后，两档青色边缘与透明孔保持；移走源图后两档出现白色占位。需补取同会话换页和恢复、代际、链接分片及真实取样来源。 |
| IS-06 | 正例 Cook 和 Windows 打包退出 0，34 个包文件指纹全部匹配。坏切片 Cook 和 Build 均退出 1，Build 报 `InlineInputs/PlainMirror`、`coin`、切片 1。真值指定的 `InlineMixed/ProbeText` 诊断和旧文本字面量门禁仍缺证。 |
| LK-01～10 | 同候选双端 CPU 回放在 1280×720、960×540 各共 20 条 OK，报告逐字节相同。**LK-01 固定字体像素门禁失败。** 两档指定点均为背景，最大通道差 219 LSB。隔离对照仅将 `LinkMatrix` 场景头从 v33 改为 v34，两个采样点在两档均恢复为 `[61,185,255,255]`。v33 会走纯文本旧档迁移并清除链接字段，先修正夹具版本，再复跑固定字体像素和 LK-09 保存门禁。 |

最小复现为冻结 Player 的 `--nographics --project <工程或冻结包> --scene assets/scenes/InlineLink.mscene.<ron 或 bin> --width 320 --height 180 --canvas-screen-reader-script <outside.ron> --canvas-screen-reader-report <输出 JSON> --canvas-screen-reader-evidence`，输入 `[Press(51.0,70.0), Release(51.0,70.0)]`。两类工程、两档进程均退出 0，按钮计数断言失败。LK 对照以 `--headless-capture` 运行原版及 v34 隔离夹具，退出 0，逐点颜色见回执。补齐 Editor Game 固定尺寸采集、事件和资源刷新入口后方可双端对账。[逐项签收回执](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-72995a9/acceptance.json) · [父单实际命令](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-72995a9/final-audit/receipt.json) · [诊断对照](../tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/release-72995a9/final-audit/diagnostic-controls.json)


## 2D CPU 子发射引用与 Scene 预览走查（`task_fdf0134d`）

依据 [子发射规格 §4](designs/particles-2d-subemitters.md#4-inspector-与预览)。复用 `task_d35f1849` 的同源 Windows x64 Release 候选 `fce6b82`。清单、Editor、Player 和原 Lethal 冒烟回执中的双端报告指纹均经复算。当前两个粒子夹具目录的版本文件与冻结候选逐字节相符。运行证据按冻结 Editor 与源码操作探针标注。

| 检查项 | 判定与证据 |
| --- | --- |
| 两槽拾取过滤 | 通过。两个入口分别绑定 Collision 与 Lifetime End。共用过滤逻辑只列合法、无出站槽的 Trigger Only CPU 发射器。Collision 实测排除父自身、普通发射器和带出站槽的目标，候选失效后点旧菜单行会再次校验并拒绝写入。 |
| 断链、重绑和自引用 | 通过。Inspector 保留 `Record #70` 和断链提示，同名 #71 不抢绑。同身份恢复及 Undo 恢复后自动重连，显式换绑保留 Count 并独立于另一槽。保留已存自引用的原身份和提示，新建自引用拒绝且零事务。冻结 Editor 的 Recovery 断链 #42、自引用 #10 各一次拒绝及一条警告，父致死结算继续，子出生和预算消耗均为 0。 |
| 单笔事务与 200 px 命中 | 通过。绑定、清空、重绑、合法 Count 每次各加一笔，取消、同值、无效 Count 和定位均零笔。逐步 Undo／Redo 可还原两槽。200 px 栏两槽堆叠，9 个控件中心全部命中并位于栏内，Play 只读且点击零事务。 |
| Scene／Game 隔离 | 通过。子发射绘制批次只进入 Scene，隐藏子目标会改变 Scene 像素，Game 批次为 0，进入 Play 后独立 Scene 预览挂起。冻结 Editor 的基础粒子夹具也通过 Scene 与 Game 隔离，Edit Game 的 57,600 像素全为黑色。冻结 Lethal 的 Play F2 为两次子出生，目标 #42、seed 37、序号 0／1、坐标 (0.5, 0, 0)，Game 帧有 64 个非黑像素。 |
| Scrub／Play／Stop 恢复 | 通过。Lethal 会话变体从 paused F2 Scrub 到 F1 再回 F2，子池和 Scene 像素一致。从干净 Play F0 推进到 F4 后 Stop，恢复 paused F2、父／子 seed 11／37、子池与序号、场景文档、Undo／Redo 各 1 笔和脏标。恢复后下一步等于独立 F3 的像素、子池和消费计数。目标配置、位姿或身份变化会丢弃旧 Scrub 结果。冻结 Editor 另跑同一会话变体的 Play 轨迹，F0～F4 子出生为 0／0／2／2／0，F4 存活为 4。 |

从仓库根运行。冻结 `$editor` 从 QA 的 `candidate.json` 读取，报告输出使用当前工作树下的相对路径。两条最初的绝对输出路径被程序校验拒绝，改用相对路径后退出 0。

```powershell
python -B assets/particles-2d-subemitters/fixture.py --check
& $editor --nographics --verify-particles-2d-subemitters tmp/docs-artifacts/se-fdf/f2.json --project . --scene assets/particles-2d-subemitters/scenes/Lethal.mscene.ron --frames 2 --headless-capture tmp/docs-artifacts/se-fdf/game-f2.png
& $editor --nographics --verify-particles-2d tmp/docs-artifacts/se-fdf/particle-ui
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-editor.debug=0 -- sub_emitter_inspector_ scene_subemitters_ --test-threads=1
```

- 冻结 Editor 的基础粒子离屏套件 8 通过、0 失败。Lethal 两次运行的 F0～F2 精确相等，F0～F3 与 QA 首轮逐帧精确相等。抽检 880×640 的 Lethal 整窗和 320×180 的 Lethal F2 Game 帧。整窗捕获覆盖初始静态布局，200 px 子槽命中、拾取／重绑及 SE-06 往返由源码探针覆盖。
- 当前工作树源码 `599c628` 的定向操作探针 6 通过、0 失败、258 过滤，退出 0。源码走查覆盖 `crates/me-editor/src/inspector_particle_2d_sub_emitters.rs`、`crates/me-editor/src/inspector_particle_2d_sub_emitter_tests.rs`、`crates/me-editor/src/particle_preview_subemitter_tests.rs`、`crates/me-editor/src/headless_particles_2d.rs` 与 `crates/me-editor/src/headless_particles_2d/subemitters.rs`。本次交付范围为验证台账。
- 固定候选缺少 Lethal 的动作式 Inspector／Scene 记录入口。共享验证补证目标为 Windows x64 Release `me-editor`，同一夹具在 200 px 面板落盘双槽拾取与断链恢复的命中记录，并捕获 Scrub 前后、Play F4、Stop F2 与下一步 F3。
- 主工作区 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_fdf0134d/` 保存命令、退出码、回执、会话变体及抓帧。[证据回执](../tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_fdf0134d/receipt.json)

## 热重载 HR-02 · 固定 Release 源码导航复验（`task_f86a7a81`）

- 主干 `7b85a71` 纳入 `293c3b1`、`90358bd`、`2525847`。Windows x64 MSVC Release 源码候选为 `90358bd`，冻结 Editor 的 SHA-256 为 `6c8ae64aff705c275cd71dac99117793fcf71a1de32fc65d8332665e3ae2864e`。取证范围为 [热重载规格 §3～4](designs/script-play-hot-reload.md) 的拒绝诊断导航与回滚。
- 受管 `cargo build --locked --offline --release -p me-editor --message-format=json-render-diagnostics`、`<冻结 Editor> --engine-info`、`<冻结 Editor> --nographics --verify-script-hot-reload <输出目录> --capture-hr02` 和 `python -B <证据目录>/verify-navigation-release.py` 均退出 `0`。回放完成 41 条记录。Inspector 与 Console 的 IDE 参数一致，宿主拒绝定位 `B.ts:12:63`，初始化直接抛错定位 `B.ts:12:49`，TS 语法诊断定位 `step.ts:2:21`。三类拒绝均保留旧代 `[1,1,0]`、位置 X=22 和计数 4，候选零半提交。[命令、对照和抓帧](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/comparison.json)
- 保留 `559eb68` 将 `eval_script:111:82` 选为主位置的对照。首轮 720 px 抓帧裁掉 Inspector 按钮，回放退出 `1`。1280×1080 的复跑保留两处按钮和实际拒绝信息。IDE 实窗点击及落点由 `task_7b760de8` 用同一冻结 Editor 复核。原 D12、Player 和动画证据沿用，本次未重跑。[首轮回执](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-293c3b1/first-run-receipt.json) · [视觉交接回执](../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_f86a7a81/release-90358bd/editor-handoff-task_7b760de8.json)

## Canvas Scrollbar · 组件模型、稳定引用与归档（`task_889f21fb`）

- 主干 `46079a5` 纳入父单 `85ff6c3`、共享组件 `f4df95e`（`subtask_2dea2bc9`）、归档 `630f9c3` 及其测试记录 `e4673c2`（`subtask_7d6e8621`）、夹具与用例 `06c86f7`（`subtask_40d0cce0`）。覆盖 `crates/me-scene/` 的稳定引用、事务和场景／Prefab／Play 快照，以及 `assets/canvas-scrollbar/` 的新旧夹具和侧车。
- SB-05／SB-08 定向集成 6 项、组件与归档单测 9 项均通过，各退出 `0`。覆盖旧 `MSCENE39`／缺字段 RON 保留原 ScrollRect 且源文件字节不变，新 `MSCENE40`／RON、Prefab 及 Play 快照往返，Missing 保存重开、同名目标隔离、Undo／Redo 及子树复制。两次 Cargo 调用共用 `cargo test --locked --offline -q -p me-scene --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-scene.debug=0`，分别追加 `--test canvas_scrollbar_archive -- --test-threads=1` 和 `--lib -- scrollbar --test-threads=1`。父单 `git diff --cached --check` 与 `npm run check:asset-meta` 均退出 `0`。
- 父单 `tmp/docs-artifacts/task_889f21fb/{integration,unit}.log` 已在签收时复算 SHA-256，分别为 `df0584f76d22d23de156f469fa2a685845360dc09369a81ef55b76a897aa6a73` 与 `7eff6b0b4d4727ba9ce2fd60fba9a309d59e1d0ca6642599eeab444d69165b71`。回收任务工作树后原路径不可读，命令和摘要保留于 `git show 85ff6c3:docs/test-records/task_889f21fb.md`。
- 归档子单的 `--lib -- scrollbar_archive --test-threads=1` 通过 4 项，退出 `0`。首轮因访问私有字段退出 `101`。夹具子单的旧写入器在队列等待时终止，退出 `1`。父单用归档子单从原写入器 `8bd5bfa` 生成的完整 `Legacy39.mscene.bin` 完成集成验证，夹具 SHA-256 为 `03d7c7e60578b8e3d39f02e0d9605491f394c72e1417cd553aeaf725917ab7eb`。组件子单的 `cargo check -p me-scene --message-format=short` 与 `cargo test -q -p me-scene --lib scrollbar_tests` 均退出 `0`，后者通过 5 项，原日志位于该任务工作树 `tmp/docs-artifacts/subtask_2dea2bc9/scrollbar-tests.log`。[归档日志与原写入器回执](../tmp/docs-artifacts/testing-batches/subtask_7d6e8621/receipt.json)
- 正常宿主的输入路由、绘制、焦点、Play／Stop 和既有控件回归由 `task_e7783d35` 在运行时与 Inspector 合入后按 [Scrollbar 规格 §6](designs/canvas-scrollbar.md#6-候选与证据) 一次验证。

## 多边形碰撞体 · 离屏宿主取证入口（`task_74e4f801`）

- 主干 `b197537` 纳入 `7678a6d`。Editor 与 Player 共用 PC-01～05、PC-07～08 取证断言，调用各自的场景加载与会话入口。变更集中在 `crates/me-editor/src/headless_polygon_collider_2d/`、`crates/me-player/src/polygon_collider_replay.rs` 和 `crates/me-physics/src/world2d/polygon.rs`。
- `cargo check --locked --offline -q -p me-editor --bin me-editor --message-format=short` 退出 `0`。Player 执行 `cargo test --locked --offline -q -p me-player --bin me-player --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-player.debug=0 -- polygon_collider_replay::polygon_runtime_player --ignored --exact --nocapture`，以 `ME_POLYGON_SAVED_SCENE` 指向已有 Editor 保存件、`ME_POLYGON_PROOF_DIR` 指向新输出目录。首轮 PC-07 顶点按精确值比较，宿主退出 `1`、Cargo 退出 `101`。按规格采用 `1e-4` 后复跑退出 `0`，7 组通过、0 组失败。PC-04 F210 的 x 为 `3.749986`，全程 vx=1。PC-07 F0 TOI 为 `3.75`，加载副本与 Editor 保存件 SHA-256 相同。PC-08 F0 TOI 为 `[2.5, 2.5, 2.5, 2.0]`，完整碰撞体字段等值。[首轮报告](../tmp/docs-artifacts/polygon-collider-2d/task_74e4f801/player-debug/player-runtime-receipt.json) · [复跑报告](../tmp/docs-artifacts/polygon-collider-2d/task_74e4f801/player-debug-retry/player-runtime-receipt.json) · [复跑日志](../tmp/docs-artifacts/polygon-collider-2d/task_74e4f801/player-debug-retry.log)
- `task_5c14ac13` 正在按 [多边形碰撞体规格 §5～6](designs/polygon-collider-2d.md) 验证同源 Release 双端、两档 Scene 抓帧和原生 2D 物理回归。先运行 `<Editor> --nographics --verify-polygon-collider-2d <新输出目录>/main --polygon-collider-capture`，再运行 `<Player> --nographics --verify-polygon-collider-2d <新输出目录>/player-polygon --polygon-collider-scene <新输出目录>/main/project/assets/restore.mscene.ron`。两端分别生成 `editor-runtime-receipt.json` 和 `player-runtime-receipt.json`，PC-06 及 Play／Stop 证据另见 `editor-scene-receipt.json`。PC-08 随候选实际写出的新归档版本验收。

## Canvas 宽高比适配 · 功能规格（`task_748ff30c`）

- 主干 `830ae82` 纳入 `d2da827`，增加 [AspectRatioFitter 规格](designs/canvas-aspect-ratio-fitter.md) 并衔接 [Canvas 自动布局 §4](designs/canvas-auto-layout.md#4-仍需独立规格的后续布局能力)。以 PowerShell 将 Python 几何断言送入 `python -`，退出 `0`。核对 AR-01～08、引用、四种拟合模式、非中心枢轴、父框调整、Clip 探针与滚动钳制。复算确认 16:9 单轴解为 `320×180`，`400×300` 父框的适配为 `400×225`、覆盖为 `1600/3×300`，示例滚动偏移从 `180` 同帧钳到 `80`。Git 差异检查退出 `0`。本次静态证据为终端输出。
- `task_52e180ed` 已按规格 §5 完成 Release 验收，结果见下方双端回执。`task_54419eec` 复用同一 Editor 走查。

## AspectRatioFitter｜Release 双端验收（`task_52e180ed`）

- 同源 Windows x64 Release Editor／Player 固定在 `e113df3`，包含取证提交 `d23da6d` 和 L15 修正 `8cfc05a`。受管构建 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics` 与两端身份检查均退出 0。QA 记录 `b9b9b00` 已由 `484ad45` 合入。 [冻结候选清单](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/candidate.json)
- **AR-01～07 通过。** 按源码、配置和输入等价性复用原 16 组 Overlay 和 AR-01；在新候选上运行 `crew-build -- python -B scripts/verify-canvas-aspect-ratio-fitter.py --editor <Editor> --player <Player> --candidate <清单> --legacy-reference <历史回执> --output <新目录>`，21 个场景、42 次宿主运行、150 帧通过，退出 0。覆盖折行、0.5 倍投影、三种投影的裁剪与命中、降级和恢复首帧。AR-06 的 Clamped／Unrestricted 偏移为 80／180。 [逐帧矩阵](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/matrix/4b255bb8f4d54c61a36b7d235be20990/report.json)
- **AR-08 通过。** 历史基准使用构建输入与 `e6700b0` 等价的 `083da9a`。同一旧 RON／MSCENE40 在双端的静态和滚动全帧共 8 对，逐宿主最大差均为 0 LSB。历史 Editor 靠真实 Wheel 回执验证路由、消费和偏移，再以同偏移拖动取得像素对照帧。作者探针退出 0，172 条断言、35 张离屏帧。新 RON／BIN 四次宿主重开均退出 0，同宿主画面最大差 0 LSB。 [历史比较](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/history-comparison.json) · [滚轮路由](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/legacy-editor-routing/receipt.json) · [重开复验](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/authoring-reopen-retry/receipt.json)
- 复用原 19 项通过回执，新 Release Editor Auto Layout 16 项通过，L15 退出 0。保留 `0888a74` 历史对照 196 LSB、L15 退出 101，以及重开探针首轮坐标原点误判退出 1。 [原失败](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-0888a74/acceptance.json) · [重开首轮](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/authoring-reopen/receipt.json) · [最终回执](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/acceptance.json) · [视觉交接](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/editor-handoff-task_54419eec.json)
- **AR-UE-01～04 离屏走查通过。** `task_54419eec` 提交 `83f0e2b`，使用同指纹 `e113df3` Editor 运行 `--nographics --verify-canvas-aspect-ratio-fitter-authoring <新输出目录>`，退出 0。172 条检查和 26 条 Scene 记录覆盖 200 px Inspector 的 Tab 揭示与 Esc 返焦、两种单轴手柄及缩放后命中、四类冲突降级与解除首帧、零尺寸恢复和撤销重做反馈。复跑报告与 QA 逐字节相同，35 对帧中 7 对整帧一致，其余差异仅在 Console 时间戳区域，Inspector 与 Scene 像素一致。 [执行记录](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/review-e113df3/run.json) · [视觉对账](../tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/review-e113df3/visual-audit.json)

## AspectRatioFitter · 窄栏与驱动反馈设计（`task_e016ce46`）

- 主干 `9edb83e` 纳入 `170cb0d` 的 [Inspector 与 Scene 规格](designs/canvas-aspect-ratio-fitter-ue.md)。用 PowerShell 将静态断言送入 `python -`，退出 `0`。核对五种模式、四类诊断、AR-UE-01～04、引用与形状规则，并复算 `184 px` 的无滚动条内容宽及单轴、适配、覆盖尺寸。合入预检及 Git 差异检查退出 `0`。静态结果仅保存在终端输出。
- 实际点击、焦点、手柄命中和解除冲突的首帧由 `task_54419eec` 按规格 §4 使用 `task_52e180ed` 的同一冻结 Editor 验证。原始产物使用 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/`。

## 多边形碰撞体 · 同源 Release 双端验收返工（`task_5c14ac13`）

- Windows x64 MSVC Release 候选 `fd2f1e9` 含主干 `b197537` 及驱动 `1da0e0a`。`cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics` 退出 `0`。Editor 和 Player 的候选指纹已复算，保留前一候选 `d4b5d59` 的失败证据。[候选及产物清单](../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/candidate.json)
- 先后用命令行直接运行冻结 Editor 和 Player，Editor 两档作者回放各 6/6，双端运行时各 7/7，既有 Editor 2D 物理回归退出 `0`。PC-07 的 Editor 保存件与 Player 加载副本 SHA-256 均为 `da53f2819acc58b680ef0226f11edc0ebcb0603f9287ac64388d7b1c23356814`。PC-08 从 `MSCENE33` 重存为 `MSCENE40`。抽检的两档非法帧均显示交点标记。[双端步骤对照](../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/actual-host-comparison.json)
- `cargo test --locked --offline --release -p me-physics -p me-scene --lib -q` 退出 `101`。`me-physics` 64/64，`me-scene` 268/270。两条失败的 Prefab 用例在遍历全部 Canvas 绑定槽时对空 Scrollbar 绑定解包。队列中的单线程定向复测已取消，暂无该次结果。[跨包日志](../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/shared-test.log)
- `python -B scripts/verify-physics-2d-joints.py --editor <冻结 Editor> --player <冻结 Player>` 退出 `1`。JU-01～11 通过，四组双端像素和姿态差为零。JU-12 的 RON 保存保留作者场景名 `Physics 2D Joints Main`，归档探针仍期望文件名 `Main`。冻结 Editor 直跑同一入口再次退出 `1`。[关节报告](../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/joints-regression/report.json)
- `1da0e0a` 的多边形驱动先跑 Player，PC-07 因尚无 Editor 保存件而退出 `1`，驱动还保留写死的缺证判定。驱动、Prefab 夹具与 JU-12 修正合入后，在一次集成候选上补跑受影响项。`task_a2d4f0f3` 等 QA 复审签收后接收同一 Editor 和两档回执。[失败复现与汇总](../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/fd2f1e9/evidence/final-qa.json)

## 2D 关节 JU-12 · 作者场景名与归档往返（`task_2aa0d21a`）

- 主干 `016b3e1` 纳入 `c2b14ed`。`crates/me-editor/src/headless_canvas/physics_joints/archive.rs` 为 Main 和 BrokenRef 分别读取保存前的作者名作为归档预期，保留完整归档等值、有效与缺失的关节绑定以及侧车字节断言。原 `fd2f1e9` 的 JU-12 失败记录保留在上一节。
- 在任务工作树执行 `cargo run --locked --message-format=short -p me-editor -- --nographics --verify-physics-2d-joints tmp/docs-artifacts/testing-batches/physics-2d-joints/task_2aa0d21a/editor`，退出 `0`。Editor 后台 JU-01～12 共 12 项通过、0 失败。Main 和 BrokenRef 的完整 RON、`MSCENE40` BIN、Editor 重开和原始侧车字节均通过。冻结 v6 RON、v6／v7／v18 BIN 回读与旧 `physics-2d-mvp` Editor 回归通过。签收时复核两份报告 SHA-256、保存的作者场景名、二进制文件头和侧车字节，并将原始证据保全至主工作区。[执行日志](../tmp/docs-artifacts/testing-batches/physics-2d-joints/task_2aa0d21a/editor-verify.log) · [逐项结果](../tmp/docs-artifacts/testing-batches/physics-2d-joints/task_2aa0d21a/editor/editor-ju.json) · [归档回执](../tmp/docs-artifacts/testing-batches/physics-2d-joints/task_2aa0d21a/editor/archives.json)
- 同候选 Editor／Player 的位姿及像素对账留 `task_5c14ac13` 在其余修正合入后按 [2D 关节 UE §5.2 的 JU-12](designs/physics-2d-joints-ue.md) 完成。

## Scrollbar · Prefab 归档绑定夹具修正（`task_ae36781a`）

- 主干 `7a5dca4` 纳入 `04d7e1c`，在 `crates/me-scene/src/format/prefab_instance_tests.rs` 为 `ScrollbarHandle` 与 `ScrollbarScrollRect` 设置不同的合法目标。保留 `CanvasBindingSlot::ALL` 全量断言，并核对目标句柄、稳定 ID 和两个槽的解析结果。原 `fd2f1e9` 跨包失败记录保留在 `task_5c14ac13` 节。
- `cargo test -q -p me-scene --message-format=short --lib --test canvas_scrollbar_archive -- prefab_links_roundtrip_copy_and_restore_without_sources prefab_registry_tracks_four_states_and_rename_read_only sb05_ sb08_` 退出 `0`。两条原失败 Prefab 用例、2 条 SB-05 与 4 条 SB-08 均通过。语法与 Git 差异检查退出 `0`。主工作区已保全并复核日志 SHA-256 `a5bb968e9e6c1d442865bf28ba69de62f7aae3195649728723d4810b80df5742`。[定向测试日志](../tmp/docs-artifacts/task_ae36781a/targeted-tests.log)
- Release 跨包复验与同候选宿主对账仍由 `task_5c14ac13` 和 `task_e7783d35` 分别随各自候选执行。

## Hub 离线安装固定 Release 验收（task_43064184）

**门禁未签收。** 按 [离线安装规格 §5](designs/native-hub-offline-engine-install.md#5-固定候选验收) 复用 `fce6b82ec71133391835b1dc43b04ca6975a8e42`。冻结源码树 `5e325b93286135c6b543d6d14026a4149fedb172`，构建前后工作树均干净。Windows x64 MSVC、Release、Thin LTO、16 codegen units，Rust／Cargo 1.100.1。锁文件及 workspace manifest 的冻结 Git blob 指纹匹配。当前审查基线 `5b1ca59` 已前进，`Cargo.lock` 相对候选有变动，本次命令全部绑定旧冻结 Hub。独立复算 37 个原始文件及两包内角色载荷，退出 `0`。清单与审计位于 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/hub-offline-install/task_43064184/release-fce6b82/`。

| 冻结输入 | SHA-256 |
| --- | --- |
| `candidate.json` | `b340cb4dd59d24b93e755673e6fefcd60a5b96192bae1576950be7cc838c9c17` |
| `me-hub.exe` | `15fc218b6e7d4224221ed22ba6baec75e3474cc63f1f7050249547b635067bb2` |
| `me-engine-package.exe` | `5fa25f56c2aa93dbb9919796e51f5bb5e05bd6839c44cc2deb87fd84f7948d1e` |
| A ZIP / 清单 | `af4fb490519a6f27fd7c62ee89df64957d64d85ace0a6525b69d713cb94881db` / `84a3cb411dbc26316449b4ff126adc1326572c393da18368d9124530dd9fd50d` |
| B ZIP / 清单 | `ff94e7667926c072c3d050024b63b781771ab406ecf90bbf63330fd99b4ad1e9` / `3a30529731881c72a13763583e0be651755517e0f3e36244467017d276e70654` |
| A Editor / CLI / Player | `b7063b0a37ff67f29c8a023de3f0751a1187c4659f360b9eb4b0ea7e28c16085` / `5ef8b2008e2d97391ec6c153cf19515abf3dd25ab4d0e5fb50ad8c0200a04c67` / `1b50fdd6f4c0f3c1551ad299888a31783fd7c8de5d95acb0ecd1eeb30d47702c` |
| B Editor / CLI / Player | `d9246018205f7d28693ad849d2be9fbbf6d6f8c44578ffee23cbb549fcf4a7a0` / `2c06916a33c40b2fc536b92ef20ba77d5cd3193e9e01afb1297da7caa57e90bf` / `00ce175d7c8187030ed33e1e49f23b1bef141082f0d99cce8b1ae177f0cd0495` |

两包 SemVer 均为 `2.0.0-alpha.0`，分别注入 `hub-offline-fce6b82-a` 和 `hub-offline-fce6b82-b`。载荷 BLAKE3 指纹依次为 `835c540545251d95a9cef1a6ca92d2d24ff92fad391b569b10b3924ae1af921f` 和 `56d84dbaa7d97dfae04375e43808f00b778b4dde9abea6463e5e2be1956d6100`。两次原构建均退出 `0`，完整 Cargo 命令和各自环境见清单 `builds.A/B`。原 `me-engine-package.exe <安装根> <包路径>` 各退出 `0`。复算记录 `final-reuse-audit.json` SHA-256 为 `e4a891520365fc2b4a0302ec3e54a17e5644392ead18398bf0ec9b4dde630cf8`。

下表的 Hub 命令均以冻结 `me-hub.exe --state-dir <该回执中的隔离状态目录>` 为前缀。证据路径以 `G:/work/github/MEgine/tmp/docs-artifacts/` 为根，`F` 对应本节所列的 `release-fce6b82/`。命令回执保存实际完整 argv、工作目录、日志路径及退出码。

| 用例 | 命令与实际结果 | 实物回执 |
| --- | --- | --- |
| HI-01 安装与 Ready | 普通身份 `engine add <原安装>`、`engine import A.me-engine.zip` 均退出 `0`。锁 A 工程以 `project open <A工程> --target <editor 或 player> --headless` 启动，两次退出 `0`，Ready PID `39036`／`16664`，角色、构建、工程和场景相符。断网 AppContainer 的 HTTP 对照退出 `28`，同身份本地路径与发布探针退出 `0`，原 A／B 的 `engine import` 均在实际暂存根解析返回 `EnginePackagePathInvalid`、Windows 错误 `5`，退出 `4`，回滚且原登记、载荷和最近时间保持。常规身份独立断网客体未执行，本项未通过。 | `hi161-130812095019/receipt.json`、`F/hi01-02-retest/run-3027a1fc/receipt.json`、`F/hi01-02-retest/desktop-offline-retest/receipt.json` |
| HI-02 并存与选择 | 普通身份 `engine import B.me-engine.zip` 退出 `0`，A／B 目录不同，旧载荷不变。锁 B 的 Editor／Player 后台 Ready 均退出 `0`，PID `37820`／`39380`。实测界面选 B 并持久化，独立进程 `project open <Unlocked> --target editor --headless` 命中 B、Ready PID `65620`、退出 `0`。`project open <LockA> --target editor --engine <B目录> --headless` 返回 `VersionMismatch`、退出 `4`，无新启动尝试。三个工程清单哈希保持，只有匹配 Ready 的工程推进最近打开时间。普通身份子项通过，A／B 共同断网前置未达成。 | `hi161-130812095019/receipt.json`、`F/hi01-02-retest/handoff-task_f597dbb9.json` 及其索引的 `verified.json` |
| HI-03 重复与冲突 | 通过。重复执行 `engine import <包>`。原 A 与重压缩、重排后的 A 均为 `AlreadyInstalled`、退出 `0`。同 ID 不同载荷在 Verified 阶段返回 `EnginePackageConflict`、退出 `4`。三次操作后原登记、旧安装和根外见证保持，无自有残留。 | `hi-validation-kijjdwa4/receipt.json`，原包另见 `hi161-130812095019/receipt.json` |
| HI-04 路径与损坏 | 未通过。越界、绝对路径、Windows 等价名、ZIP 链接、缺件、等长损坏和声明大小错均按预期退出 `4`，诊断包含具体条目，登记、旧载荷和根外见证保持，无自有暂存。真实 Windows junction 同样退出 `4`、未触碰外部见证。角色错配的首次拒绝退出 `4`，报告 B Player 与 A 身份不符，但回滚返回 Windows 错误 `32`，遗留一个暂存目录与一条日志。显式恢复清理后再作同一导入，退出 `4`、`EngineIdentityMismatch`，自动清理通过。首次残留仍判失败。 | `hi-validation-kijjdwa4/receipt.json`、`hi-validation-kijjdwa4/role-followup/receipt.json`、`hi-reparse-f922ef1b/receipt.json` |
| HI-05 取消 | `engine import B.me-engine.zip --phase-control <目录> --pause-at <阶段>`。Extracting、Verified 屏障投递取消均退出 `6`、`Cancelled`。Registered 屏障迟到取消返回 `Installed`、退出 `0`，仅新增一次登记。三个样本均无自有暂存遗留，提交前的登记、旧载荷保持。 | `hi-phases-ij969dix/receipt.json` 的前两点及 `hi-phases-0vp0dnyc/receipt.json` 的 Registered |
| HI-06 中断恢复 | 同一导入命令在 Extracting／Renamed／Registered 屏障确认 PID 后终止测试子进程，终止码均 `1`。两次 `engine recover` 每次均退出 `0`。首次分别为 `RemovedStaging`／`RolledBack`／`Completed`，第二次均返回空列表。前两点旧登记字节保持，最后一点保留唯一 B 登记，旧 A／旧安装及根外见证一致，无残留。重试分别 `Installed`／`Installed`／`AlreadyInstalled`，退出 `0`，三次 `project open <工程> --target editor --headless` 均取得匹配 Ready，退出 `0`。 | `hi-phases-ij969dix/receipt.json` 的 Extracting 与 `hi-phases-yh5kupd2/receipt.json` 的 Renamed、Registered |
| HI-07 界面反馈 | `--verify-hub-offline-ui A.me-engine.zip <输出目录>`，退出 `0`。已登记 A／B 双卡、真实包预检，200 px 路径换 4 行。命中键盘入口、显式确认、进度、取消、失败路径、恢复重试及发布期取消门禁，离屏报告 10 项均通过。 | `hi161-130812095019/ui-ab/receipt.json` 与 `report/hub-offline-ui.ron`，报告 SHA-256 `96769e12c44b0754cb8c1423d32aacf82c77c86bd0dcfbacb44513f6e7b242ba` |

HI-05／06 复验驱动为 `python -B tmp/docs-artifacts/hub-release-retest.py <candidate.json> phases [阶段用例名]`，驱动副本为 `F/hub-release-retest.py`。两次全阶段驱动退出 `1`，保留普通身份间歇发布失败 `EngineInstallPublishFailed`（Windows 错误 `5`），例如首轮 `kill-renamed-retry.out` 与第二轮 `kill-registered.out`，Hub 退出 `4` 且清理暂存。定向 `phases kill-renamed kill-registered` 退出 `0`。各轮回执 SHA-256 依次为 `92b1d00eed3da0e7d5c146f9c42280939afd1749e417aeaf8103688648ae2cc1`、`60ad35ff1c7dd6a07327eee18c4b00a1ed9744493f9e1a075a9238a0990a2ebb`、`9e6b626c98680e9fb9775d0ec4195d8427382d194e210c1696dce24967e960d7`。

HI-03／04 执行 `crew-build -- python -B tmp/docs-artifacts/hub-release-retest.py <candidate.json> validation`，驱动退出 `1`。各 ZIP 输入按下表通过 `engine import <包>` 送入相同隔离目录。行名对应 `hi-validation-kijjdwa4/<行名>.out` 和回执里的 `runs`、`state` 键。原登记、旧安装树相对路径／长度／SHA-256、根外见证在每例前后均保持。

| ZIP 样本 | SHA-256 | Hub 退出／阶段／诊断 |
| --- | --- | --- |
| `original` | 同冻结 A ZIP | `0`／Registered／AlreadyInstalled |
| `recompressed` | `cd6d676a5564d86d32dc0aeeab8938279c7e753152908960b052f5eaf5d8745f` | `0`／Registered／AlreadyInstalled |
| `conflict` | `338e422b0e4e4aeb35c420249dd0732d04424c957b945a5159d45a58e82c693e` | `4`／Verified／EnginePackageConflict |
| `traversal` | `471334cdf7cee3d00c63edc2f226a9ca2e5283b8d1f5e3500a3b3ba0b5a51bbd` | `4`／Extracting／EnginePackagePathInvalid |
| `absolute` | `595091fa34c6b4900ee395e756630685501cca2c6d552f3fa71def1e2ac3863b` | `4`／Extracting／EnginePackagePathInvalid |
| `alias` | `ef40b48dd40c500ebd9bede1c0815c367cbada52ebe5c7429ca2061c1f25cdeb` | `4`／Extracting／EnginePackagePathInvalid |
| `reparse` | `cc9964fbb87c41013703f5f8f9f361e104f030361606a92b3ed65c3fcc87cf56` | `4`／Extracting／EnginePackagePathInvalid |
| `missing` | `8971d127411bc55172890c21ad7627ecd259b05df361b0053364d4201fb35cb4` | `4`／Extracting／EnginePackageIntegrityMismatch |
| `same-size` | `36c77370c7ce01073f3b814d947bfdf68e0e05fce7fe3662fca6be43f63a21db` | `4`／Extracting／EnginePackageIntegrityMismatch |
| `declared-size` | `e82676adf0e4f3e4610a75f7a0c1ef178a96efa3c64ac5538813820176e31c85` | `4`／Extracting／EnginePackageIntegrityMismatch |
| `role-identity` | `6729309a50ea974308122613a60006841776a25f45dc7aa28ea073afe38861d2` | 首次 `4`／Extracting／EngineInstallRecoveryRequired，内含 EngineIdentityMismatch 与错误 `32`。复跑 `4`／Extracting／EngineIdentityMismatch，无残留。 |

包矩阵回执 SHA-256 `cf740f812ad604b7911adfc9f8c5b7ee20fdcc6a552fd8907a5e63899d03a3f9`。角色错配首次残留的事务 ID 为 `88df4f58cc7489ba9466c176de3b2d76`。后续两次 `engine recover` 均退出 `0`，依次为 `RemovedStaging` 与空列表，登记、旧树和根外见证保持。后续回执 SHA-256 `b342014f9782e68d4de0d054e40e43a438ba1e084d7866e297d23f105b54a757`。真实 junction 使用冻结 A 包，`engine import A.me-engine.zip` 在 `engines/.offline-install` 报 `EngineInstallRecoveryRequired`，退出 `4`。原登记与根外见证哈希保持，回执 SHA-256 `5320235c8724c8612736482731691d64a82d553bcaecca59402f0b8e17d352b9`。

待程序复审项为断网身份下的暂存路径错误 `5`、普通身份下间歇发布错误 `5`，以及错配回滚错误 `32`。本机常规身份无法枚举 Hyper-V 测试客体，`Get-VM` 返回权限拒绝。复审需在具备本地路径发布能力的独立断网 Windows 环境复验 A／B，同时用上表的原构建和负例复测失败分支。门禁通过后将同一冻结 Hub、包和逐项事务回执交 `task_40a99dea`。

## 2D 相机堆叠 · 双端 Release 与离屏走查

- `task_4667393c` 的 `e6abe50` 已由 `9de116e` 合入。Windows x64 Release Editor／Player 固定在 `3420f5d`。受管构建 `cargo build --locked --offline --release -p me-editor -p me-player --message-format=json-render-diagnostics`、双端身份检查及 `crew-build -- python -B scripts/verify-camera-stack-2d.py --editor <冻结 Editor> --player <冻结 Player> --output <新目录>` 均退出 0。CS-01～09 通过，7 次作者与保存件回放、30 次输入运行、8 次旧档读取通过。15 对跨端输入终帧最大差为 0 LSB，所补跑的输入和旧档末步与各自普通帧逐通道一致。交换宿主的负例按预期退出 1。CS-06 使用规格中的目标分类替代用例，实际 RT 生产顺序留待接通该路径的候选验证。[双端回执](../tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-3420f5d/final-02/acceptance.json) · [原 Base 竞争失败](../tmp/docs-artifacts/producer-cs04-base-l4iumr9z/receipt.json)
- `task_52947de4` 的 `e829494` 已由 `ade0175` 合入。以 `3420f5d` 叠加 `59c588a` 三处取证文件固定 Release Editor，构建、身份检查、离屏回放及审计均退出 0。实际入口为 `--nographics --verify-camera-stack-2d-inspector <新目录> --cs04-fixture <隔离夹具> --no-gpu-timestamps`。在 880×640／200 px 下，CS-04 的 8 个检查点和 9 条命中均通过，6 张原帧与 Debug 对照最大差 0 LSB。沿用字节等价的旧档夹具和原双端证据。[候选清单](../tmp/docs-artifacts/testing-batches/camera-stack-2d/task_52947de4/release-3420f5d-59c588a/candidate.json) · [回放回执](../tmp/docs-artifacts/testing-batches/camera-stack-2d/task_52947de4/release-3420f5d-59c588a/replay-01/acceptance.json)
- `task_b524c8e1` 的补充探针 `59c588a` 及视觉签收 `c10853d` 已由 `1c9452e` 合入。保留 `194a490` 的重排、Resize、Play／Stop 与双端视觉结论。Release 复核退出 0，断链标签、禁用 Locate 和原因同屏可见。Replace 换绑保留第二行及掩码 `0x2`，只记一笔，撤销恢复 `Missing #102`。获胜者 `#101` 在 Hierarchy 高亮，Inspector 保持 `#105`，事务增量为 0。[Release 视觉核对](../tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/cs04-release-review/release-visual-review.json) · [Debug 原始复跑](../tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/cs04-recheck/replay-02/run.json)


## Canvas Image Alpha · 双端 Release 与离屏走查

- `task_3291335a` 的 `f3a5867` 已由 `8991f41` 合入。Windows x64 Release 候选 `57029e4` 的 Editor、Player 和 CLI 指纹复核一致。双端 `--verify-canvas-image-alpha-hit <out>` 和生产 Cook 均退出 0，AH-01～07 每端 559 步无失败，540 个共同事件逐项一致。Cook 的六个场景均为 MSCENE49，AH-07 阈值读回 128/255。复用已核对的 Image Mask 与 Image Fill 回执。用最终 Editor 重跑 `--nographics --verify-prefab-overrides <out>`，退出 0，50 项通过，含 CIFU-11 四键离屏回归。原生 Shift／Alt+Tab 和菜单操作见各原生任务。[候选清单](../tmp/shared-release-candidates/57029e4/candidate.json) · [逐事件与 Cook 回执](../tmp/docs-artifacts/canvas-image-alpha-hit/task_3291335a/retest-57029e4/audit.json) · [Prefab 回执](../tmp/docs-artifacts/canvas-image-alpha-hit/task_3291335a/retest-57029e4/prefab-summary.json)
- `task_afa97b4f` 复审记录为 `f2f2d0a`。同一 Editor 的 AH-07 七张 880×640 离屏原帧均为 200 px Inspector，模式、阈值、焦点、锁定和缺图恢复通过。以同一夹具补跑 `--nographics --project <Rectangle 对照工程> --verify-canvas-image-alpha-hit <out> --canvas-image-alpha-hit-case AH-05 --canvas-image-alpha-hit-capture`，修正对照真值的诊断标签后退出 0，四个变体共 24 步无失败。四对裁切帧的 14,082 个 RGBA 像素均一致，透明区命中随模式切换，祖先 RectMask2D 和 UiMask 继续生效。[原帧交接](../tmp/docs-artifacts/canvas-image-alpha-hit/task_3291335a/retest-57029e4/handoff-task_afa97b4f.json) · [逐像素回执](../tmp/docs-artifacts/canvas-image-alpha-hit/task_afa97b4f/pixel-comparison.json)

## RigidBody2D 显示插值 · 406a21d Release 补验

- 补验记录 `daab0a4`（`task_5aa36f53`）由 `85a0be5` 合入，同源归档探针 `1b8c872`（`task_cd13a4e5`）由 `4ac71cb` 合入。复用完整提交 `406a21d64afc9e0463349f92b4c859afe94a4c15` 的 Windows x64 Release Editor、Player 和 CLI。清单 SHA-256 为 `670099916b5e2948af6cb923b1e28a3b955bc6fab44f1b50365a75707b77b140`，三端指纹与清单相符。[冻结候选清单](../tmp/shared-release-candidates/406a21d/candidate.json)
- RI-06 的 Editor `--nographics --verify-rigidbody-2d-interpolation <out>` 和同帧审计均退出 0，共 12 对 Scene／Game 原图。复合碰撞体 Play 回退入口 `--verify-composite-collider-2d <out> --composite-collider-play-scene-only` 和像素审计均退出 0，6 个固定步通过。视觉单 `task_2f63ff5f` 使用同一 Editor 和图像签收，记录为 `746407b`。[RI-06 帧回执](../tmp/docs-artifacts/task_5aa36f53/ri06-editor/ri-06-frames.json) · [复合线框回执](../tmp/docs-artifacts/task_5aa36f53/composite-play/editor-play-fallback-receipt.json)
- 冻结 CLI 的四次 Windows Cook 均退出 0。Player 物理探针覆盖四组各 91 帧，双端插值对账通过 26 个会话、124 帧、98 步及 68 个事件。跟随相机 Case01 的源工程和新 Cook 包各 61 帧完全一致，35 项相机回归运行于源工程。队列中止、夹具误用和参数缺失均保存在对应日志，重试已通过。[Cook 与跨包原始回执](../tmp/docs-artifacts/task_5aa36f53/rework/)
- RI-08 探针使用候选同源解码器，构建和执行均退出 0。旧 MSCENE44、缺字段 RON、schema 48 保存件及 Main／RI08 Cook 文件共核对 671 个字段，差异为 0。旧档默认 `None`，32／64／128 Hz 共 30 帧显示位姿等于权威位姿。保存件仅按预期更改 Actor 的插值模式。验收覆盖指定候选，后续主干变更按影响进入对应批次。完整复现命令和指纹保留于 `git show daab0a4:docs/test-records/task_5aa36f53.md` 和 `git show 1b8c872:docs/test-records/task_cd13a4e5.md`。[探针命令回执](../tmp/docs-artifacts/task_cd13a4e5/commands.json) · [逐字段报告](../tmp/docs-artifacts/task_cd13a4e5/report.json)

## 动画片段事件 · 固定候选验收结论

- `task_51e958a6` 的回执 `f1c3ffe` 由 `f8e7d26` 合入。冻结 `85f2bec` 的 Editor／Player 回放退出 0，九场景 13 个检查点通过，Editor 离屏 UE-AE-01～06 及同进程两轮故障槽回滚和健康槽提交通过。`task_4a474137` 复用同一 Editor 执行原生走查，原生结果待该单回填。[冻结清单](../tmp/shared-release-candidates/85f2bec/candidate.json) · [双端与离屏记录](test-records/task_51e958a6.md)
- `task_e07fc2c2` 的回执 `f4d4862` 由 `f7377eb` 合入。固定 `af5fca8` 的 Windows 生产预检 13/13、独立包首帧与 F0 派发通过，WebGPU 最终矩阵 10/10，Edge 从发布包启动并逐帧验证事件。三项旧档用例通过，退出 0。[隔离候选清单](../tmp/shared-release-candidates/af5fca8/animation-events-tools/candidate.json) · [Windows 首帧](../tmp/docs-artifacts/task_e07fc2c2/af5fca8/windows/independent-windows.json) · [WebGPU 矩阵](../tmp/docs-artifacts/task_e07fc2c2/af5fca8/webgpu-final/receipt.json) · [旧档回执](../tmp/docs-artifacts/task_e07fc2c2/af5fca8/legacy-controls.json)
- `af5fca8` Android 双 ABI Release 构建、签名和对齐退出 0。API 36 `x86_64` AVD 的 SwiftShader Vulkan、宿主 Vulkan、SwANGLE、宿主 GLES 四模式均通过首帧和同 PID 恢复，F0／F1 各派发一次。`arm64-v8a` 已验证包体，未执行设备用例。缺件与容错逐项复核 9/9，原探针退出 1 的错误诊断断言及复核退出 0 均保留。[设备复核](../tmp/docs-artifacts/task_e07fc2c2/af5fca8/device-audit.json) · [缺件与容错复核](../tmp/docs-artifacts/task_e07fc2c2/af5fca8/android-variants-audit.json) · [完整发布记录](test-records/task_e07fc2c2.md)


## Canvas SpriteSwap · Release 双端与 SS-04 视觉收口

- `task_6f6a3e21` 的 `87f8a44` 由 `c1f10f0` 合入。固定 `4203219` 的 Release Editor／Player／CLI，构建、基线、Inspector、状态矩阵及补充 Cook 均退出 0。SS-01 的 32 个双端检查点和 96 组 ROI 通过。SS-02／03／05 的 55 步和 359 组双端 ROI 零像素差，覆盖 ColorTint、状态矩阵、图集重打包和缺图回退。旧汇总审计退出 1，缺少内嵌真值的 207 组由退出 0 的独立 Overlay 审计补齐，688 次比较零失败。变更前 Editor 的两个禁用态样本未复跑，保留历史退出码 101、101。[运行命令与退出码](../tmp/docs-artifacts/task_6f6a3e21/4203219/run-candidate-verification.py) · [矩阵](../tmp/docs-artifacts/task_6f6a3e21/4203219/sprite-swap-matrix/report.json) · [独立审计](../tmp/docs-artifacts/task_6f6a3e21/4203219/overlay-audit.json)
- `task_d69695c6` 的 `f410a8a` 由 `176c56d` 合入。SS-04 三帧探针的单包编译检查退出 0，定向离屏测试退出 0，1 项通过、0 项失败。待测 Release 项由下条回执覆盖。[原始回放](../tmp/docs-artifacts/task_d69695c6/0da56705942800f4a3c618e5de1636e4/ss-04.json)
- `task_14cb0d21` 的 `9de0f4f` 由 `c2b50aa` 合入。固定 `50f0525` 的 Release Editor，运行 `--nographics --verify-canvas-sprite-swap-inspector <证据目录>` 退出 0。编辑、Undo、Redo 保持 Toggle On／Pressed，切片 11→23→11，栈 11／0→10／1→11／0。2,700 个缩略图像素匹配夹具，200 px Inspector 的回退原因完整折为两行。首次辅助审计退出 1，修正取样范围后同组三帧重算退出 0，专项无待测项。[冻结清单](../tmp/shared-release-candidates/50f0525/candidate.json) · [逐步回执](../tmp/docs-artifacts/task_14cb0d21/50f0525/ss04/ss-04.json) · [审计](../tmp/docs-artifacts/task_14cb0d21/50f0525/audit.json)
- `task_82d5fee5` 的 `cbf1ecb` 由 `35c7b2f` 合入。复用 `4203219` 核对状态、勾选禁用组合、图集边缘与回退提示，独立像素审计退出 0。复用 `50f0525` 完成 SS-04 三帧目检及像素审计，退出 0，视觉范围无待测项。[双端矩阵](../tmp/docs-artifacts/task_6f6a3e21/4203219/sprite-swap-matrix/report.json) · [三帧证据](../tmp/docs-artifacts/task_14cb0d21/50f0525/ss04/)

## 共享骨架与部件换装 · SW-05 再次 Play F0 补证与视觉复核

- `task_122742d7` 的 F0 抓帧探针 `8c6c427` 经 `a1c9b24` 合入。定向 Debug 构建、夹具检查及 340／200 px 回放均退出 0。正式结果由下述 Release 回执覆盖。[定向记录](test-records/task_122742d7.md)
- `task_8867d93e` 的回执 `d7c889f` 经 `d97fc0a` 合入。复用 Windows x64 Release `14c7e3ce230a01c194c241914e0e41091c62ad25`，候选清单及 Editor／Player／CLI 的 SHA-256 复核一致。运行 `python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir <冻结目录> --commit 14c7e3ce230a01c194c241914e0e41091c62ad25 --output <证据目录>`，驱动与两个 Editor 进程均退出 0，两档各 18 项通过。[冻结清单](../tmp/shared-release-candidates/14c7e3c/candidate.json) · [运行回执](../tmp/docs-artifacts/task_8867d93e/release-14c7e3c/report.json)
- `task_4c4dcd7d` 的视觉回执为 `0134231`。340／200 px 的 F14 暂停排队前后 Game 原帧 RGBA 差异均为 0。再次 Play F0 在组根 #2 同帧显示 Badge Green #101 和 Sleeve Cyan #201，200 px 两行完整入镜，文字像素为 88／85。两档 F16 均显示组根和成员的拒绝反馈，各核对 125 条焦点记录及 4 次子节点点击，双向焦点和 Stop 恢复通过。专项无失败或待测项，Player、SW-01～04 与缺切片变体沿用原验收。[两档原帧及操作日志](../tmp/docs-artifacts/task_8867d93e/release-14c7e3c/) · [视觉复核证据](../tmp/docs-artifacts/task_4c4dcd7d/release-14c7e3c/)


## 第 3 轮｜场景叠加双端与 Windows 发布包

- `task_480c1742`（`040adc7` / `a81fda9`）、`task_3a3aeb72`（`a55fb21` / `daedf70`）和 `task_75f7585a`（`df86e49` / `fe38c95`）进入共享 Windows x64 Release `b13f91f7b28d95376fdb42bf5d0a799d66a9a2af`。`task_e5c466e8` 的冻结记录 `4350b30` 经 `9096bbf` 合入，构建退出 0，Editor／Player／CLI 指纹已复核。[冻结清单](../tmp/shared-release-candidates/b13f91f/candidate.json) · [共享批次记录](test-records/task_e5c466e8.md)
- `task_d451ba5c` 的复验记录 `774d9b0` 经 `bc3adce` 合入。使用 `python -B scripts/verify-additive-scene.py <冻结目录> --output <证据目录>`，作者工程两端 A1～A5 各 27 步通过，C1、C2 旧工程与重排、C4、C5 及纹理驻留通过，Editor C6 Play／Stop 通过。复用同批 Windows 正式 Cook 与包内 `--package` 回执，Cook、验证驱动和包内 Player 均退出 0，包内 27 步通过，原包 42 项指纹一致。本次未执行全仓测试或后续主干复验。[作者双端回执](../tmp/docs-artifacts/task_d451ba5c/b13f91f-author/summary.json) · [Cook 退出码](../tmp/docs-artifacts/task_e5c466e8/additive-cook.exit) · [包内回执](../tmp/docs-artifacts/task_e5c466e8/additive-validation/summary.json)
- 历史候选 `260854a` 的包内 Ready 与装卸通过，`me-scene` 和 `me-script` 跨包定向共 5/5 通过。该候选的完整包内探针曾因 RON／BIN 路径断言退出 1，已由包含探针修复的 `b13f91f` 包内回执覆盖。[历史回执](../tmp/docs-artifacts/task_d451ba5c/rework/verification.log) · [历史探针失败](../tmp/docs-artifacts/task_d451ba5c/rework/packaged-additive.log)

## Editor 性能恢复 · 原生桌面门禁（`task_995926b9`）

- **修复已合入，Release 已冻结，MIYU 原生门禁尚未签收。** 修复候选 `6a98d434785f7a71af7fd8e700235fa6953c5486` 覆盖 `3d0f5eb` 与 `74cd253`，三端哈希均与清单一致。两版 Editor 的 Scene／Game 离屏 PNG 同视口逐字节一致，本地化回放失败 0。冻结 Player 离屏、CLI 启动均退出 0。历史 MIYU 前台样本为 21 帧、1.1640 FPS、p95 906.3752 ms。MIYU 会话在线且 PresentMon／WPR 可用，三次查询均无可附加的 Editor。两版 Scene／Game 原生复测均为 0/3 轮，无本次逐帧 Present 和同窗 CPU 栈。保留历史问题及原机人工复审。[任务记录](test-records/task_995926b9.md) · [原始逐帧证据](../tmp/docs-artifacts/task_7eeea119/miyu-after-click-present.csv) · [复算回执](../tmp/docs-artifacts/task_995926b9/historical-present-recheck.json)

## 第 3 轮｜混音、本地化与渲染纹理共享 Release

- `task_8991cd35` 的回执 `d55b33e` 经 `6daeacc` 合入。Windows x64 Release `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e` 纳入混音 `3a0417e`、`82ccc55`，本地化 `907abfd`、`3462663` 及渲染纹理 `1225ae0`。统一构建 Editor／Player／CLI 退出 0，三端指纹复核一致。[冻结清单](../tmp/shared-release-candidates/a00cbf1/candidate.json) · [批次原始回执](../tmp/docs-artifacts/task_8991cd35/a00cbf1/validation-final.json)
- 混音 AMX-01～11 离屏通过，Windows Cook、包内 Player 和 WAV 对账均退出 0。`task_a7e4fc46` 走查回执为 `35dc6fd`，同候选 V1～V3 通过，8 张整窗覆盖三档 Mixer 与 200 px Inspector，750 次装饰节点命中归父。复跑 `python -B scripts/verify-audio-mixer-snapshots.py --editor <mixer/editor> --player <mixer/player.wav>` 退出 0，MX-01～08 通过，MX-07 双端各 9,600 帧最大差 0。离屏拾取夹具仍显示音频 backing 缺失红卡。AMX-DESK-01 的声卡听测、USB 热插拔、蓝牙重连、原生停靠及 DPI 未执行。[混音整窗及 WAV](../tmp/docs-artifacts/task_8991cd35/a00cbf1/mixer/)
- 本地化离屏 UE-LC-03／05／06 通过，进程退出 0，Scene 三态、两种 200 px 缺键卡和 Stop 恢复均有回执。`task_ee75df7a`、`task_95567b32` 接续专项与视觉复审。[本地化报告](../tmp/docs-artifacts/task_8991cd35/a00cbf1/localization/editor/editor_localization.json)
- `task_6c8796c1` 回执 `bb919c9` 经 `0c5eee8` 合入。冻结 Windows x64 Release `6a7eb8b89683f025ed47ff73cfd8c5e829869b2c` 纳入 `9bd0506`、`1a1d8fd` 和虚拟列表前置 `36fdd13`。三端共享构建退出 0，清单及二进制指纹一致。冻结 Editor 的 `--nographics --verify-localization`、包内 Player 双尺寸回放及 Cook 各退出 0。LC-01～08、UE-LC-01～06 通过，200 px 缺参行零相交、单步撤销及两张 L5 菜单同帧通过。14 个双端检查点零差异，四帧共 3,416,064 像素最大 RGBA 差为 0。五项启动策略和 22 个实体的 Cook 语义对账通过。旧包审计脚本首次退出 1，适配冻结清单后退出 0。本次无本地化矩阵待测项，`task_95567b32` 的视觉复审及虚拟列表专项另行登记。完整命令见 `git show bb919c9:docs/test-records/task_6c8796c1.md`。[冻结清单](../tmp/shared-release-candidates/6a7eb8b/candidate.json) · [逐命令回执](../tmp/docs-artifacts/task_6c8796c1/qa-run.json)
- 渲染纹理架构、资产和夹具检查退出 0。Editor 正式离屏退出 0，Player 12 次合法回放退出 0，两档 S2-5 按预期退出 1、无 PNG，12 对全画幅差异为 0。历史非法参数与汇总清理失败保存在回执。未引用纹理显存、旧 RON／BIN、CLI 正负闭包及 WebGPU／Android 实测状态交 `task_d77c1f64` 补齐。Editor 原生性能继续由 `task_995926b9` 验收。[渲染纹理对账](../tmp/docs-artifacts/task_8991cd35/a00cbf1/render-texture/reports/compare.json)

- `task_811f9828` 的本地化作者入口回执 `9987e70` 经 `ff1a117` 合入。定向编译与 `--nographics --verify-localization-author-routes` 离屏回放退出 0，九组通过，21 张整窗帧。覆盖 Project 两处新建及 F2 后即时解析、InputField 导览与单步撤销、L1～L4 落点、设置四态与撤销／重做同步，以及 200 px Inspector 的 Float 和按钮几何。保留 `ea415ee` 的 18 张初轮原帧及历次失败，合入阶段独立 `cargo check` 无终态回执。共享 Release 作者入口待 `task_f08b24e3` 复验，随后由 `task_95567b32` 视觉复审。完整命令见 `git show 9987e70:docs/test-records/task_811f9828.md`。[最终报告与原帧](../tmp/docs-artifacts/task_811f9828/merge-settings-sync-final/)
- `task_4b006823` 的 v57 旧档回执 `68e6ac9` 经 `92c433e` 合入，定向探针源码为 `0ea3174`。冻结 Player `ba47efd` 原样加载固定 RON／BIN，各退出 0，主屏相机均为稳定 ID `1`，无 RT 生产 Pass。定向探针在正式加载后为原 `UiImage` 补临时 Canvas、布局和素材。两档均实绘切片 `7` 和 9 个画布四边形，各通过 10/10 像素断言，最大 RGB 差为 0，RT 槽位及驻留字节均为 0。两份旧档指纹保持。探针首轮因共享缓存输出路径缺失退出 101，受管重试退出 0，1 通过、0 失败。`task_d77c1f64` 汇总该项。WebGPU／Android 正向发布与运行由 `task_e42e9571` 补验。完整命令见 `git show 68e6ac9:docs/test-records/task_4b006823.md`。[逐格式报告](../tmp/docs-artifacts/task_4b006823/v57-report.json) · [原样加载回执](../tmp/docs-artifacts/task_4b006823/candidate-observation.json)

- `task_f08b24e3` 的回执 `759516f` 经 `994810d` 合入。冻结 Release Editor `10e6bc7` 包含作者入口探针 `9987e70`。构建、正式离屏回放和独立审计均退出 0，首轮回放因输出目录校验退出 1。九组作者入口、90 项按钮高度及 Editor 的 LC-01～08、UE-LC-01～06 自动门禁通过。`task_95567b32` 在同候选复审确认，200 px Inspector 的 Float 两框实测为 80／80 px，均可命中，§5.2 要求的 124／56 px 分配未通过，待修复后定向复验。Player 与 Cook 沿用原批次回执。完整命令见 `git show 759516f:docs/test-records/task_f08b24e3.md`。[冻结清单](../tmp/shared-release-candidates/10e6bc7/candidate.json) · [作者入口报告及原帧](../tmp/docs-artifacts/task_f08b24e3/10e6bc7/editor/) · [视觉尺寸审计](../tmp/docs-artifacts/task_95567b32/10e6bc7/visual-audit.json)

## 第 3 轮｜空间音频双端验收与作者工具复审

- `task_084039e8` 的回执 `79b8ca2` 经 `d51ec5e` 合入。冻结 Windows x64 Release `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`，构建、正式 Cook、包内 Player 和双端回放均退出 0。L-SEL-01～10 由集成源码真值表逐项覆盖（`cargo test --config profile.test.package.me-audio.codegen-units=113 --locked --offline -q -p me-scene --lib --message-format=short -- audio_listener::tests`，2 通过）。SP-01～06、SAAU-01～12 自动探针及 AMX-04／05／11 通过。MSCENE57、旧 RON 与当前 RON／BIN 往返通过，Stop 后活动语音、打开流文件均为 0。包内 Player 指纹与清单一致，独立 MX-01～08 通过。[冻结清单](../tmp/shared-release-candidates/98757a0/candidate.json) · [原始证据](../tmp/docs-artifacts/spatial-audio/task_084039e8/)
- `task_ba3586e2` 的回执 `1de25ae` 经 `870acb2` 合入。固定含 `f190fef` 的 Release `9c71bae4687ca0954293a705434e6231301cb437`，三程序指纹与清单相符。Editor 的 `--nographics --verify-spatial-audio <out>/editor.json --spatial-player-reports <out>` 退出 0，12 项通过。Player 音频回放与独立 WAV 对账在 60 Hz 的 24 步中最大误差 `4.510307e-7`，低于 `1.5e-3`。加入音频组件前后的非空 Player 对照均为 `draws=3`，两个进程退出 0，PNG 逐字节一致。初次绝对输出路径和 Player 抓帧参数误用均退出 1，按历史记录中的命令重跑通过。[冻结清单](../tmp/shared-release-candidates/9c71bae/candidate.json) · [双端音频对账](../tmp/docs-artifacts/spatial-audio/task_ba3586e2/validated.json) · [非空 Player 对照](../tmp/docs-artifacts/spatial-audio/task_ba3586e2/nonempty/)
- `task_61c5d63f` 的回执 `6510807` 经 `7f444e6` 合入。首轮离屏走查 9 项通过、3 项视觉失败。复用 `9c71bae` 按 UE §5.3 复查 SAAU-04／07／12，冲突标题、Loop 与 Scene 增益读数完整，25 个热区最小 24×24 px。松手一笔撤销，Escape 零笔，Game 无音频 Gizmo。定向探针、完整探针和两次抓帧均退出 0，SAAU-01～12 最终通过，本轮范围无待测项。[复审探针和原帧](../tmp/docs-artifacts/spatial-audio/task_61c5d63f/review-9c71bae/)
- 完整命令、退出码和指纹可由 `git show 79b8ca2:docs/test-records/task_084039e8.md`、`git show 1de25ae:docs/test-records/task_ba3586e2.md`、`git show 6510807:docs/test-records/task_61c5d63f.md` 读取。

## 第 3 轮｜Canvas 固定行高虚拟列表修复后双端验收

- `task_eb874c17` 复用 Windows x64 MSVC Release `ef80ade4783c7f752196ebc5abb35b54abf4817b`，包含修复 `31e3ba3`。冻结构建退出 0，清单和 Editor／Player／CLI 指纹复算一致。子单依据 `c8419bc`（Editor）及 `60778af`（Player），历史 `6959791` 与 `98757a0` 隔离快照的 F06 首差及栈溢出仍见原记录。[候选清单](../tmp/shared-release-candidates/ef80ade/candidate.json) · [原始验收记录](test-records/task_eb874c17.md)
- VL-01～07、UE-VL-01～06 全部通过。万行扫掠 85,671 步到 599690 px，每步 active≤8、free≤4、total≤12。RON／BIN 瞬态行写入为 0，Stop 零残留且 `scene_dirty=false`。旧清焦和下一行同槽跟焦通过，键盘／手柄边沿源级专项 1 通过，桥接回归 8 通过。Editor 组合、独立 Controls／Content Fit、两档 Player、四组采集器均退出 0。[Editor 门禁](../tmp/docs-artifacts/task_eb874c17/ef80ade/editor/virtual-list/virtual-list-gates.json) · [桥接日志](../tmp/docs-artifacts/task_eb874c17/ef80ade/final-review/bridge.log)
- 四组 F00～F27 独立对账与 F28～F33 原始检查点复核均退出 0。三次 `RowIdentityStale`、F19 两档画幅／颜色／哨兵、F30 零新增点击与 F33 同键新位置回调全部通过。放行 `task_2880787f` 使用同一 `me-editor.exe` 和证据，渲染纹理续测由 `task_d77c1f64` 承接。[双端复核报告](../tmp/docs-artifacts/task_eb874c17/ef80ade/final-review/review.json)

## 第 3 轮｜Animator 二维方向混合树共享 Release

- `task_54e7af1f` 的验收回执 `1db19a8` 经 `6c76c60` 合入。冻结候选 `6bf8a3eece9a5ed891de11951177e576213c6b72` 纳入实现 `434db1c`（`task_355c47ae`）、夹具 `f605fce`（`task_a3cddf3a`）、对账 `602a382`（`task_3c07d3e9`）及专项修复 `task_ba245b27`。Editor／Player／CLI 三端 SHA-256 与冻结清单一致。[候选清单](../tmp/shared-release-candidates/6bf8a3e/candidate.json)
- 双端首跑与独立复跑各 11 份轨迹、58 步。独立真值、实收事件、双端及复跑对账均退出 0。228／200 px 作者事务通过。生产 Cook 退出 0，隔离 VFS 读回三组 Clip 与独立纹理，六项非法输入均按预期退出 1。BT1 和旧 Animator 通过，控制组 127 项通过、0 项失败。异采样率、最短弧和缺轨引用 `task_ba245b27` 的 Debug 定向回执。复现命令见 `git show 1db19a8:docs/test-records/task_54e7af1f.md`。[双端对账](../tmp/docs-artifacts/task_54e7af1f/directional/reconcile.log) · [Cook 原始回执](../tmp/docs-artifacts/task_54e7af1f/cook/) · [兼容控制组](../tmp/docs-artifacts/task_54e7af1f/legacy/controls/receipt.json)
- `task_888034f9` 在冻结 `6bf8a3e` 的 228／200 px 侧栏验证了行重排后的焦点与 Tab、重复射线与 Esc、撤销重做、保存重开及 F1／F2／F6 读数，证据对账退出 0。BT2D-03 长方向 Clip 聚焦后仍只显示截断名，两档均失败。源码复核发现同一过滤条件也排除了 Center 和 X／Y Float 控件，四类控件的聚焦与悬停待修复后用共享 Release 定向复验。走查回执为 `git show b9a2437:docs/test-records/task_888034f9.md`。[侧栏原件](../tmp/docs-artifacts/task_54e7af1f/directional/sidebar/) · [走查对账](../tmp/docs-artifacts/task_888034f9/audit-sidebar.log)
- `task_fe9d1c4e` 的回执 `51ce756` 经 `e7d166c` 合入。专项使用含 `85fd828` 的冻结 Release Editor `a7cb7cd`，Editor SHA-256 为 `e4207151cafc84acde45f279b167523e2b11ca9143959f14d56018b3109bcf66`。228／200 px 两档的 X Float、Y Float、Center Clip、方向 Clip 聚焦及悬停全名共 16/16 通过，滚入、排序后焦点、Tab 顺序和删除撤销通过。受管增量构建、无头回放和证据校验均退出 0。双端、Cook 和旧控制组沿用 `task_54e7af1f` 的 `6bf8a3e` 回执，`task_0bed3f56` 复用 `a7cb7cd` 做独立视觉复审。完整命令见 `git show 51ce756:docs/test-records/task_fe9d1c4e.md`。[冻结清单](../tmp/shared-release-candidates/a7cb7cd/candidate.json) · [两档原件及日志](../tmp/docs-artifacts/task_fe9d1c4e/)
- `task_19520129` 回执 `51f6e4f` 经 `1f3bc3a` 合入。冻结 `28016e38e00e8e046356016c475e335ce81f3bf0` 纳入拖放修复 `fef31a2` 和 Input Actions 修复 `50eb7cd`。构建退出 0，三端指纹复核一致。Editor 两档 DD-04.9 通过，Input Actions 两档 F01～F18 各 18/18。两条原 QA 单复用该候选。[冻结清单](../tmp/shared-release-candidates/28016e3/candidate.json) · [先导回执](../tmp/docs-artifacts/task_19520129/)
- `task_d4f324bc` 的阶段回执 `65ef47a` 显示，`28016e3` 的 DD-01～08 自动门禁通过。两个尺寸的双端 DD-01～05 十组原序对账全等，52 帧共 116 个像素断言通过。DD-04.9 当帧销毁 `#103`，依次发出 ReceiverInvalid、退出 Bag 和 DragAbort。归档与 Stop 探针通过。CDDU-01、03～06、09、12 仍有专项缺证，普通固定步 Tab 本轮未执行。待原 QA 单补证后放行 `task_56a2173a`。[双端回执](../tmp/docs-artifacts/task_d4f324bc/28016e3/trace/reconcile.json) · [像素回执](../tmp/docs-artifacts/task_d4f324bc/28016e3/visual/pixels.json)
- `task_2d90962b` 在同一 `28016e3` 通过 IAB-01、IAB-07～12，双端两档 F01～F18 共 72 个检查点。Player 冲突与恢复补充探针修正尺寸坐标后 14/14 通过，保留首轮失败日志。`87bd2eb` 的差异及合入预检通过，索引内 260 份原件 SHA-256 已复核。`task_26eba7bc` 复用同一 Editor 和原帧复审。Player 实测为离屏回放，原生桌面 IAB-DESK-01 待验，本候选未重新打包。[证据索引](../tmp/docs-artifacts/task_2d90962b/28016e3/evidence-sha256.txt) · [Player 补充回执](../tmp/docs-artifacts/task_2d90962b/28016e3/player/feedback-scaled-summary.log)
- `task_26eba7bc` 回执 `ba7dc6e` 经 `847d7e9` 合入。共享候选 `28016e3` 的 IAB-01、IAB-07～12 离屏复审通过，覆盖标准宽窗、200 px 动态布局、焦点与运行态重绑反馈。Editor 定向复跑、视觉对账和补充驱动均退出 0。双端双尺寸 F01～F18 各 18/18，Player 冲突与恢复 14/14，补齐隔离夹具后修饰键和鼠标捕键 2/2。IAB-DESK-01 的实体键盘防鬼键和 Windows 中文 IME 候选窗跟随待验。完整命令见 `git show ba7dc6e:docs/test-records/task_26eba7bc.md`。[视觉原帧与日志](../tmp/docs-artifacts/task_26eba7bc/28016e3/)
- `task_5fdbef47` 回执 `3634151` 经 `d8efa0e` 合入。CDDU-09 禁用色真值按线性色域合成校准为 `[91,91,97,255]`。复用冻结 `28016e3`，Player 双尺寸禁用帧 8/8 精确命中，基线及复启 4/4，12 次进程退出 0。两档松手均拒绝禁用接收区，接收钩子为零，捕获回到 Idle 且幽灵当步清除。Editor 双尺寸禁用色及 CDDU-03、05、12 继续由 `task_d4f324bc` 补验。复现命令见 `git show 3634151:docs/test-records/task_5fdbef47.md`。[新回执和原帧](../tmp/docs-artifacts/task_5fdbef47/28016e3/report.json) · [原失败回执](../tmp/docs-artifacts/task_d4f324bc/28016e3/supplement/disabled-truth.json)

## 第 3 轮｜2D 折线共享 Release 双端验收

- `task_4ec9bd36` 的回执 `275d0df` 经 `858decd` 合入。冻结 `02e4d9256f3316d2a41f4b6219bbc499afe61142` 纳入折线、开放边缘、双骨 IK 前置及 LR-06 修复 `d8373c1`。三端共享构建、Editor／Player `--nographics --verify-line-renderer-2d` 与像素对账各退出 0。LR-01～07 通过，双端 35 对 Game 帧 RGBA8 逐通道差为 0，缺图及失败探针均为 0。旧 RON／v61、存档重开和 BIN 加载均有原帧。保留 `ba47efd` 的 LR-06／07 失败回执。开放边缘和双骨 IK 由各自原单签收。完整命令见 `git show 275d0df:docs/test-records/task_4ec9bd36.md`。[候选清单](../tmp/shared-release-candidates/02e4d92/candidate.json) · [双端像素对账](../tmp/docs-artifacts/task_4ec9bd36/retest-02e4d92/pixel-comparison.json)
- `task_3ea1b76f` 的修复 `6194594` 经 `10e6bc7` 合入。原单定向构建、Editor 离屏回放及探针均退出 0，65 个状态通过，其中 Scene 30 个。历史探针以浅黄直接对红底的 3:1 断言退出 1，记录保留。最终按实际两条衬线边界判定，13.09:1 与 4.69:1 均通过。完整命令见 `git show 6194594:docs/test-records/task_3ea1b76f.md`。[定向原帧与日志](../tmp/docs-artifacts/task_3ea1b76f/editor/authoring/)
- `task_54d1acec` 的回执 `2cf8510` 经 `d765226` 合入。复验使用含修复的冻结 `994810d`。共享构建、双端无头回放及三个探针和对账命令均退出 0。Scene 普通编号和拥挤选中优先通过，插入后两处选中 `#1` 且只新增一笔事务。35 对双端 Game 帧逐通道差为 0，两端各自和 `02e4d92` 的 35 帧对照亦为 0。完整命令见 `git show 2cf8510:docs/test-records/task_54d1acec.md`。[冻结清单](../tmp/shared-release-candidates/994810d/candidate.json) · [复验原帧与回执](../tmp/docs-artifacts/task_54d1acec/)
- `task_924108f5` 的回执 `9564052` 经 `98bf309` 合入。沿用 `994810d` 的五张 Scene 原帧和既有拖动、撤销回执，LR-05／07 离屏视觉复审通过，三项校验均退出 0。修复后的两项视觉差异关闭，本单无待测项。完整命令见 `git show 9564052:docs/test-records/task_924108f5.md`。[视觉复审日志](../tmp/docs-artifacts/task_924108f5/review-994810d.txt)


## 第 3 轮｜Canvas 拖放最终共享 Release 验收

- `task_d4f324bc` 回执 `bc380b9` 经 `46e8375` 合入。冻结 Windows x64 Release 源码 `915a81b04fa3cf57ad2eef4b5922238986be66d1`，含 `task_510cb006` 的作者探针 `67fb7de` 和 `task_9092eb1d` 的失效事件修复 `fef31a2`。三端 SHA-256 复算一致，受管构建退出 0。[冻结清单](../tmp/shared-release-candidates/915a81b/candidate.json)
- DD-01～08 与 CDDU-01～12 通过。完整 Editor、DD-01 专项及十次 Player 回放均退出 0。双端两档十组有序 Trace 逐行相等，DD-04.9 当帧销毁 #103 并依次发出 ReceiverInvalid、Bag.Exit、DragAbort，残余输入零投递。幽灵零入档、RON 双存、BIN 与 v18／v19 兼容、Stop 及二次 Play 通过。[双端对账](../tmp/docs-artifacts/task_d4f324bc/915a81b/trace/reconcile.json)
- Player 52 帧的 116 项像素断言全部通过，双端两档禁用色为 `[91,91,97,255]`。CDDU-03 Missing／Undo 和实际射线修复、CDDU-05 四组滚轮遮源后的捕获与悬停、CDDU-12 的 880×640 原帧和 200 px Inspector 的 25 项几何、8 个焦点键均通过。视觉单 `task_56a2173a` 复用同一 Editor。Input Actions F01～F18 沿用 `task_19520129` 的 `28016e3` 回执，普通固定步 Tab 在 `915a81b` 未执行。实际命令与各项退出码见 `git show bc380b9:docs/test-records/task_d4f324bc.md`。[像素报告](../tmp/docs-artifacts/task_d4f324bc/915a81b/visual/pixels.json) · [作者探针与原帧](../tmp/docs-artifacts/task_d4f324bc/915a81b/supplement/)
- 历史对照 `6bf8a3e` 保留三份原回执。`subtask_54df36c7`（`736866a`）双端 Trace 对齐，DD-04 缺独立 ReceiverInvalid，完整脚本退出 1。`subtask_23450003`（`2e82d96`）作者、归档、Stop 和 Shift+Tab 探针通过，完整包装器退出 1，IME 优先级定向单测排队期间取消。`subtask_a0037a10`（`649607a`）52 帧 112 项像素断言中 98 通过、14 项幽灵色失败，脚本退出 1，200 px 原帧证据缺失。各子单命令可由 `git show bc380b9:docs/test-records/<子单ID>.md` 读取。[历史双端](../tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace/) · [历史作者回执](../tmp/docs-artifacts/task_d4f324bc/6bf8a3e/editor/) · [历史像素](../tmp/docs-artifacts/task_d4f324bc/6bf8a3e/visual/)
- `task_56a2173a` 在同一 `915a81b` 的视觉走查回执 `9533a3b` 记录 11 项通过、1 项失败。CDDU-02 的双挂、自动补齐和撤销通过，880×640 Hierarchy 双挂行两个徽标均被截为 `DR...`。原自动探针退出 0，仅断言节点存在。宽档和中档布局沿用源码核对，原帧覆盖 200 px Inspector 工作区。复现命令见 `git show 9533a3b:docs/test-records/task_56a2173a.md`。[同版原帧](../tmp/docs-artifacts/task_d4f324bc/915a81b/supplement/cddu-12-author-workspace.png)
- `task_56a2173a` 最终回执 `933c54f` 经 `b4968d3` 合入，CDDU-01～12 全部通过。CDDU-02 复用 `task_a0a67740` 的冻结 Editor `1635c51`，定向离屏探针退出 0，880×640 原帧和几何报告指纹一致。两枚徽标各完整绘制四个字形，选行、焦点、邻接控件命中和七个挂载／撤销状态通过。其余 11 项保留 `915a81b` 的证据。`1635c51` 的 Player 全量回归留待共享批次。复现命令和逐项回执见 `git show 933c54f:docs/test-records/task_56a2173a.md`。[复验原帧](../tmp/docs-artifacts/task_a0a67740/editor/cddu-02-hierarchy-880x640.png) · [几何报告](../tmp/docs-artifacts/task_a0a67740/editor/cddu-02-hierarchy.json)


## 第 3 轮｜2D Animator 单层子状态机

- `task_eaa3d0d8` 的实现 `d191334` 经 `739c342` 合入。初验 `task_483c35d1` 的回执 `f4c9258` 经 `c2d6a7e` 合入。冻结 Windows x64 Release `8cd6831` 的 SSM-05～07 双端真值、Cook 与包内 Player、旧 Controller、双状态混合、1D／2D 混合树及片段事件通过。2D 严格校验器因通道数变化退出 1，独立复核新增通道后兼容校验退出 0。命令与退出码见 `git show f4c9258:docs/test-records/task_483c35d1.md`。[初验候选](../tmp/shared-release-candidates/8cd6831/candidate.json)
- `task_3ecf3703` 的修复 `4a3d91c` 经 `a9f81ac` 合入。`task_4c16b140` 回执 `eb2a497` 经 `12ddaed` 合入。冻结 Windows x64 Release Editor `40578c2` 的构建、回放及独立校验均退出 0。SSM-08A～C 共 3 项通过、0 项失败。200 px 侧栏键盘定位与确认可达，删除预览七行完整，确认一笔事务，取消与非法拖线零事务。F4 双徽标净距 8 px，门槛 3 px。SSM-05～07 未受影响项复用初验；SSM-06 删除界面的事务已复测。本轮未重跑 Player 和 Cook。命令见 `git show eb2a497:docs/test-records/task_4c16b140.md`。[冻结清单](../tmp/shared-release-candidates/40578c2/candidate.json) · [QA 交接](../tmp/docs-artifacts/task_4c16b140/task_29c20e09-handoff.json)
- `task_29c20e09` 回执 `df0c078` 经 `4200b51` 合入。复用同一 Editor 离屏复审，SSM-08A～C 共 3 项通过、0 项失败。回放、校验和指纹比对均退出 0，16 张 PNG 和 17 份 JSON 与 QA 原件逐字节一致。子图导航、撤销重做和重开后的稳定 ID 与端点通过。命令见 `git show df0c078:docs/test-records/task_29c20e09.md`。[视觉复审回执](../tmp/docs-artifacts/task_29c20e09/40578c2/graph/ssm-08.json)

## 2D 相机多边形约束｜共享 Release 双端验收（`task_a1575f9c`）

- Windows x64 Release 候选 `56c58ca36e59efd39f946310330a3d573cc88fe5` 包含 `e557fe7`、`c59e6dc`。受管 Release 构建一次，退出 0。双端及 CLI SHA-256、实际命令和退出码见[任务回执](test-records/task_a1575f9c.md)与[冻结清单](../tmp/shared-release-candidates/56c58ca/candidate.json)。
- **通过。** CPC-01～08 标准探针及 CPC-09 显示对账覆盖 13 个场景、48 个双端样本。19 对含夹具精灵的帧最大 RGBA8 差 0。CPC-U01～06、U08 通过，Scene 首帧 43/43，200／260／300 px 横向溢出为 0。历史 v24 RON／BIN 回读及 CF-02／05 的 14 个组合通过。[双端对账](../tmp/docs-artifacts/task_a1575f9c/56c58ca/replay/task_a1575f9c_56c58ca/summary.json) · [Scene 与窄栏帧](../tmp/docs-artifacts/task_a1575f9c/56c58ca/visual-final/)
- **生产 Cook 通过。** 同候选受管 Cook、打包及六次离屏回读均退出 0。启用多边形、旧矩形与停用对照片逐项对齐，6 个样本一致，3 对含精灵的帧最大 RGBA8 差 0。包内 Player 指纹与冻结候选一致。[Cook 对账](../tmp/docs-artifacts/task_a1575f9c/56c58ca/cook/reconcile.json)
- **失败。** CPC-U07 在 RON 保存后报 `saving changed the draft or omitted save confirmation`，脚本及 Editor 退出 1，13 个 Player 回放各退出 0。已写出的 RON 保留启用开关、逆绕向顶点顺序和旧矩形端点。**未执行。** CPC-U07 的 Editor RON 重开、迟到释放及停用 BIN 保存和重开，CPC-09 的 Editor 归档分项随之未通过。标准探针之外的 CPC-05／U02 其余非法轮廓和 CPC-06 旧脚本入口未单独执行。[Editor 回执](../tmp/docs-artifacts/task_a1575f9c/56c58ca/replay/task_a1575f9c_56c58ca/editor/summary.json)
- 历史候选 `c54358336d01b99c4c1873ac31bc955f34a0bba6` 的[双端子单](test-records/subtask_aa909e6a.md)及[旧档与 Cook 子单](test-records/subtask_e55232d8.md)原文保留。

## 共享 Release｜2D 区域、浮力与 Canvas 多点触控

- `task_e6fb9c51` 冻结基线 `16a675a5605fc88c515db2a3d609269a23afcd6f`，包含区域 `91ddfda`、浮力 `b441c22`、触控 `5a0ced4`。三程序构建退出 0。[候选清单](../tmp/shared-release-candidates/16a675a/candidate.json) · [验收分片](test-records/task_e6fb9c51.md)
- 区域双端版本 2 的 30 条轨迹、159 步一致；触控 CMT-01～10 双端各 10/10，报告一致。浮力 Editor 6/7：BE2-U01 的 Layer 31 Apply 断言失败，U02～U06 和 BE2-07 通过。区域和浮力 Editor 已有基础离屏帧。生产 Cook、BIN 启动、浮力 Player 与完整视觉矩阵尚待本批回填。[证据](../tmp/docs-artifacts/task_e6fb9c51/)
- 浮力生产 Cook 退出 0，包内 Player 指纹与候选一致，离屏启动退出 0。Player 专用回放失败：内部参数缺少 `--out`，外部补该参数又被拒绝。具体位置、复现和日志见分片；双端逐步对账未完成。
- 浮力生产 Cook 定向测试退出 101：`Inherited` 场景读回浮力组件为 `None`，预期为有效组件（`crates/me-cli/tests/buoyancy_effector_cook.rs:96`）。区域 Cook 首轮遇跨盘移动错误，已改用同盘目录排队复跑。
- 为及时交付失败项，区域 Cook 同盘重试和触控共享单测在队列等待期间撤回，均无退出码。区域生产 BIN 和完整视觉矩阵仍未执行；浮力 Player 回放待修复后重测。


### `task_e6fb9c51` 返工复验（`18fe4b2`）

- 冻结 Windows Release Editor／Player／CLI；候选清单及 SHA-256 位于 `G:/work/github/MEgine/tmp/shared-release-candidates/18fe4b2/candidate.json`，构建退出 0。验证细节、命令和证据见 [任务分片](test-records/task_e6fb9c51.md) 与 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/`。
- 区域双端 30 条轨迹、159 步一致；生产 Cook 定向回归 1 通过，九个生产 BIN 启动与 Ready 路径通过，包内 Player 指纹匹配。Editor 定向回归 12 通过、1 失败：窄栏标题查找在 `crates/me-editor/src/physics_2d/area_force.rs:152` 触发 unwrap。九张区域／浮力离屏采样完成，完整视觉矩阵未签收。
- 多点触控 CMT-01～10 双端各 10/10 且报告一致，定向单测 7 通过。浮力 Editor 6/7，BE2-U01 Layer 31 Apply 失败；浮力生产 Cook 和 Player 离屏启动成功，Player 专用回放因 `--out` 参数冲突失败，双端逐步对账未完成。待程序修复后重测失败项。
- 浮力 Prefab Cook 在本候选定向重跑 0 通过、1 失败：Inherited 读回 None，预期浮力组件，断言 `crates/me-cli/tests/buoyancy_effector_cook.rs:96`。首次运行因共享缓存目录缺失未进用例，补建该目录后复现，详见任务分片及 `buoyancy-cook-retry.log`。

### `task_e6fb9c51` 再次核对主干

- 2026-12-12 获取的 `origin/rewrite/v2` 为 `f8804b75430efe8c97ebdcf951a02432df107694`；相对已验 `18fe4b2`，Cargo 配置、锁文件、crates 和 assets 仅外部工程目录提示文件变化。区域窄栏、浮力 Layer 31、Player 参数冲突和 Prefab Cook 失败项尚无修复后复验，不能签收。复现命令和原始退出码见 [任务记录](test-records/task_e6fb9c51.md)。
- 保留 `18fe4b2` 的区域 30 条双端轨迹与 9 个生产 BIN 启动、触控 CMT-01～10 双端回放以及浮力生产包启动证据；这些结果仍归属原候选。三程序清单 `G:/work/github/MEgine/tmp/shared-release-candidates/18fe4b2/candidate.json`。`2c8ab23` 清单仅有 Editor，不是同提交三程序候选。本次未重新编译或重复测试。
- 既有采样入口：区域 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/area-montage.jpg`；浮力 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/buoyancy-montage.jpg`；触控双端报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/rework/cmt-editor/` 和 `cmt-player/`。这些不是修复后同候选完整视觉矩阵；触控当前入口为回放报告而非视觉帧。

### `task_e6fb9c51` 修复后共享候选 `92eb1e2`

- 集成 `a22689a`、`e8c4a92`；共享 Release 三程序构建退出 0，候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/92eb1e2/candidate.json`，逐程序指纹和命令见 [任务记录](test-records/task_e6fb9c51.md)。原 `18fe4b2` 结果保留原版本归属。
- 区域双端 30 轨迹一致，AF-04 通过；窄栏测试重试 13/13，首次共享缓存目录缺失未运行用例。生产 Cook 与 9 个 BIN 启动退出 0，Ready 路径和包内 Player 指纹核对通过。浮力 Editor 7/7，Layer 31 Apply 通过，生产 Cook 和包内 Player 回放通过，首步逐字段一致；Prefab Cook 1/1、Prefab 差异回归 10/10。触控 CMT-01～10 双端各 10/10 且报告一致。
- 包内 Player 回放追加 `--out` 仍退出 1，提示 `unexpected buoyancy option "--out"`；不传该参数可通过。浮力完整多步对账、普通／变体／嵌套 Prefab 完整生产矩阵及完整视觉矩阵未完成。三个入口与具体限制见任务记录；触控入口是状态报告，尚无并发触控视觉帧。证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/92eb1e2/`。

### `task_e6fb9c51` 多步探针候选 `d7b2d47`

- Release Editor／Player／CLI 构建退出 0，包含 `aa490ec`；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/d7b2d47/candidate.json`，指纹、命令及此前 `18fe4b2`／`92eb1e2` 版本归属见 [任务记录](test-records/task_e6fb9c51.md)。
- 浮力 Editor 7/7，生产 Cook 与包内 Player 退出 0，BE2-07 八步逐字段一致；普通、变体、嵌套 Prefab 浮力生产 Cook 和 BIN 读回专项最终 2/2。区域双端 30 轨迹一致，触控双端 CMT-01～10 各 10/10。Player 附加 `--out` 的参数检查退出 1，报告 `unexpected buoyancy option "--out"`；正式专项以报告路径输出。
- 区域和浮力同候选离屏走查命令与采样位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/d7b2d47/`。触控同候选回放只提供状态报告，没有可观察并发触控的画面入口，仍需补充离屏绘制驱动；完整视觉矩阵由走查单负责。

## 共享 Release｜Mixer 与 Animator 覆盖层

- `task_f1ad6e6e`：基线 `4dbf631` 已含三项前置；隔离 Animator 夹具生成通过。受管 Release 构建排队期间中止，候选未冻结；ECHO、CMP、AOL、双端 PCM、Cook、发布和离屏均未执行，无功能通过或失败结论。命令与后续入口见 `docs/test-records/task_f1ad6e6e.md`。
- `task_f1ad6e6e` 返工冻结 `dfa4efd`：构建退出 0；6 案双端 PCM、隔离包、动态定向与压缩器释放通过，双端最大差 0；Web 发布通过。Mixer `AMX-11` 按钮越界失败，Animator 原始缺轨 F4 真值失败（循环夹具诊断见分片记录），Layers 作者离屏及其他列明项未执行。Android 补齐 NDK、Gradle 与 libclang 后双 ABI 编译完成，签名报 Bad pathname、退出 5，未生成 APK。候选哈希、命令和回执见 `docs/test-records/task_f1ad6e6e.md`。

- `task_f1ad6e6e` 整合候选 `a224d65`（含修复 `da5a4be`、`fac65e6`、`52b8436`）：Windows x64 Release 构建退出 0，三端指纹和清单位于 `G:/work/github/MEgine/tmp/shared-release-candidates/a224d65/candidate.json`。Mixer 作者回放 20/20 通过，AMX-11、ECHO、CMP、低通与混响均通过；回声和压缩器走查帧位于 `tmp/docs-artifacts/task_f1ad6e6e/a224d65/mixer/`。新 Cook 六案 Editor／隔离 Player PCM 最大差 0，动态四案双端差 0。Animator AOL-05～07 的 8 场景两端一致、缺轨 F4 和旧档通过。沿用 `dfa4efd` Web 发布通过证据。Animator Layers 作者离屏入口及 Cooked Player VFS 回放未执行，需补自动化入口；骨骼、打断锁定、事件预算及混合树／子状态机专项未执行。候选、命令、指纹和历史失败见 [分片记录](test-records/task_f1ad6e6e.md)。
- `task_f1ad6e6e` Android 整合候选 `a224d65`：受管 Release 双 ABI 构建、v1/v2 验签、16 KiB 对齐和 Mixer 包内字节对账均退出 0。APK SHA-256 `b3e2dcec0ab453f8da593eaa234b554aae149c778b3f709ef54a339a79763aa8`，使用调试密钥，正式商店签名与设备运行未验证；详见任务分片。

- `task_f1ad6e6e` 最终复验通过。主干 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39` 已含三项前置、`task_f019984e` 和 `task_2cd7cb97`。复用 Windows x64 Release 候选，清单 SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`。Mixer 20/20，Animator 三档作者回放 106 帧、骨骼四案、11 对双端轨迹、1D／2D／子状态机对照和隔离 VFS 两案均通过。缺 Sprite 负例退出码符合预期，无复验失败。沿用 `dfa4efd` 的 Web／PCM、`a224d65` 的 PCM／Android 验签、`f27f1b6` 的功能回执和 `289084e` 的源码测试。正式商店签名、浏览器实机及 Android 设备运行未执行。命令、退出码、二进制指纹和回声／压缩器／Animator 三项离屏入口见 [分片记录](test-records/task_f1ad6e6e.md)。

### `task_e6fb9c51` 触控入口合入后复验准备

- 本地跟踪主干 `f24768fc8eaec8c7795f2d241e1a3c6a5a11c1c2` 已包含 `91f48d5`。未找到输入一致的三程序候选。Release 构建在受管队列等待锁期间撤回，未开始编译，未冻结新候选；日志及复现命令见 [任务记录](test-records/task_e6fb9c51.md)。
- 新候选双宿主触控画面、报告比对及三个同候选走查入口均未执行。此前 `18fe4b2`、`92eb1e2`、`d7b2d47` 证据保留原版本归属。

### `task_e6fb9c51` 触控绘制入口候选 `f24768f`

- Windows x64 Release Editor／Player／CLI 构建退出 0；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/f24768f/candidate.json`，SHA-256 `aa66f585be3dfa224744e3df9df31623fbf43857d5f7d4b2c9e9a68ae8d33c32`。程序指纹和命令见 [任务记录](test-records/task_e6fb9c51.md)。
- 新触控视觉夹具双端各 15/15，原 CMT-01～10 各 10/10，均退出 0；新夹具报告与 72 对 PNG 双端一致。区域、浮力抓帧均退出 0；三个同候选走查命令、帧索引及证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_e6fb9c51/f24768f/` 见任务记录。完整视觉矩阵由既有走查单执行。此前浮力与 Prefab 等结果保留原候选版本归属。
