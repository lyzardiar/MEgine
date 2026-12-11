# 外部项目适配插件层｜Cocos Creator 3.8.5 首期规格

## 1. 范围

编辑器提供「打开外部项目」入口。首期通过随宿主发行的 `cocos.creator` 插件读取 Creator 3.8.5 工程。用户可浏览工程树、资产引用和场景层级，可在独立视口查看静态 2D 预览并导出兼容性报告。外部项目和原生项目使用不同的会话，互不改动对方的选择、撤销栈或项目设置。首期不启动 Creator，也不要求本机安装 Creator。

适配器为宿主控制的内置插件。注册时提供唯一 `adapterId`、接口主版本、显示名、精确支持版本列表、必需标记和能力列表。启动时拒绝重复 ID 和接口主版本不匹配的注册。默认禁用，用户在宿主设置中显式启用。启用状态保存在宿主用户设置，按用户持久化。禁用时取消该适配器的在途请求，关闭全部关联会话，清除旧视图并撤回启动入口；首期仅保留入口中的启用提示。打开工程时禁止从工程目录加载插件、依赖或扩展。

## 2. 识别与会话

1. 用户选择一个根目录。宿主只向已启用适配器提供限界读取能力。Cocos 判定至少需要可解析的根 `package.json`、其中的 `creator` 对象和根 `assets/`。两者都缺失为 `NOT_RECOGNIZED`；标记只出现一部分或 JSON 损坏为 `INVALID_PROJECT`。关闭所有适配器时直接返回 `ADAPTER_DISABLED`，读取计数为零。多适配器同时匹配时让用户选择，选择前不开会话。
2. 本期以 `package.json` 的 `creator.version` 为版本依据。`3.8.5` 精确匹配。字段缺失、为空、非字符串或不合语义版本格式返回 `VERSION_UNKNOWN`。其余合法版本，包括预发布或构建标签，返回 `VERSION_UNSUPPORTED`。报告保留字段位置、原值及可接受列表。工程名、`settings/v2/` 目录和 `.meta` 的 `ver` 只作辅助信息，禁止用它们猜测 Creator 版本。未知或不支持时可显示识别摘要和诊断，不发布场景数据。
3. 宿主按打开、手动刷新生成递增的 `generation`。每代结果固定以同一份快照构建。刷新在后台准备完整新代，成功后原子替换。文件在读取间隔发生变化时返回 `SOURCE_CHANGED`，保留并标记上一代过期；重试由用户触发。关闭、禁用及请求取消后丢弃过时结果。稳定 ID 可用于刷新后恢复选择；对象消失时清除该选择。
4. 正规化根路径，拒绝绝对引用、越界路径、跨根链接和重解析点，不跟随链接。工程树只列入 `assets/` 下的普通目录及文件；隐藏导入缓存、`.meta` sidecar 和工具产物，不递归进入 `library/`、`temp/`、`local/`、`build/`、`node_modules/`、`extensions/` 或 VCS 目录。根之外的引用保持为未解析诊断。只读句柄不能提供改名、删除、写回、脚本执行或构建操作。宿主缓存及导出报告置于源根以外。以基准清单和文件 I/O 记录检查原文件字节和源目录写入次数。
5. 工作在宿主后台，分页及排序结果与文件枚举顺序无关。首期上限为 50,000 个树条目、每文件 64 MiB、每场景 100,000 个序列化对象和 256 层场景深度。超限返回 `LIMIT_EXCEEDED` 并指明输入与上限。跳过受限部分且清楚标记报告不完整，禁止将截断数据显示为完整解析。

## 3. 接口与数据

下表为接口契约。请求的 `requestId` 用于回执和取消；会话请求携带 `sessionId`、`generation`。响应回显三者并带 `schemaVersion=1`。沿用宿主线程安全与错误传递机制，以下为语义名称。

| 接口 | 输入 | 输出与失败行为 |
| --- | --- | --- |
| `register` / `listAdapters` / `setEnabled` | 插件声明或 ID、启用状态 | `adapterId`、`apiMajor`、`enabled`、`versions`、`capabilities`。重复 ID 或主版本不匹配会阻止该声明注册。 |
| `probe` | `root` | 格式标识、项目名、版本证据、状态和可用能力。探测与拒绝都可生成报告。 |
| `open` / `refresh` / `close` / `cancel` | 根目录或会话、请求 | 只读会话、代号和源指纹。关闭幂等。后续调用已关闭 ID 返回 `SESSION_CLOSED`，旧代返回 `STALE_GENERATION`。 |
| `listTree` | 目录 ID、分页游标 | 项目相对路径（`/` 分隔）、类型、稳定 ID、是否可展开。目录优先，同类按规范化相对路径排序。空目录正常返回空页。每页最多 256 项。 |
| `listReferences` | 场景、节点、组件或资产 ID、分页游标 | `ownerId`、`propertyPath`、原始 token、预期类型、可选目标 ID 和状态。支持 `resolved`、`null`、`missing`、`invalid`、`ambiguous`、`unsupported`。显式空值为 `null`。 |
| `readHierarchy` | 场景 ID、父节点 ID、分页游标 | 场景根、节点、组件与局部变换，保留序列化兄弟顺序。节点输出父 ID、激活状态、局部位置、四元数、缩放。组件输出原始类型、启用状态、支持级别及引用。附预览有效状态。 |
| `renderPreview` | 场景 ID、宽高、设备像素比 | RGBA8 sRGB 离屏帧、预览状态、相机和诊断摘要。首期上限 2048×2048。尺寸非法拒绝；没有支持的相机或画面能力不足返回 `UNAVAILABLE`。 |
| `compatibilityReport` | 探测或会话 ID | `adapterId`、版本证据、源指纹、阶段、能力状态、按级别计数、问题列表。允许导出 JSON 到源根外。 |

项目树资产 ID 优先用项目内唯一的 Creator UUID，目录及无有效 UUID 的文件用规范化相对路径。保留 `.meta` 根 UUID 及 `subMetas` 完整 UUID（含 `@` 后缀），兼容 Creator 序列化的标准及压缩表示。重复 UUID 保留全部候选并返回 `ambiguous`，禁止任选其一。`__uuid__` 通过索引解析，`__id__` 只解引用当前场景序列化数组，数组索引越界为 `invalid`。节点及组件优先用序列化 `_id`，以场景 ID 限定作用域；缺失或重复时用本代对象索引区分并标明仅同代有效。识别 `__expectedType__`，版本内无对应导入类型时保留来源并报告。结构损坏、父子环或多个父节点时诊断并跳过坏边，保留合法分支。

解析 `.scene` 的 `cc.SceneAsset`、`cc.Scene`、`cc.Node` 和首期组件。保留 `cc.Node` 的 `_lpos`、`_lrot`、`_lscale` 和父子关系，世界矩阵为父世界矩阵乘子节点局部矩阵。有效激活由自身和祖先共同决定。首期解析 `cc.Canvas`、`cc.Camera`、`cc.UITransform`、`cc.Sprite` 及模板根所需的 `cc.Widget` 静态画布对齐。未覆盖的 Widget 行为、相机混合与动态布局单独报告。以作者场景为源，不依赖 `library/` 的派生产物。脚本类型可由导入元数据 UUID 或引擎类标识识别，显示为 `unsupported` 组件，展示静态序列化字段和可解析引用，无生命周期、构造、导入或脚本 VM。其余组件同样保留原始类型和可读字段，勿把未知引擎组件标成用户脚本。

## 4. 画面与诊断

首期支持单 Canvas、单正交相机、简单 Sprite、独立 PNG 及其 SpriteFrame 子资产、UITransform 尺寸与锚点、Sprite 自身颜色及透明度，以及父子 TRS。尊重相机可见层、节点激活、组件启用、兄弟绘制顺序及源工程设计分辨率；保留长宽比，空白区域使用相机清屏色。SpriteFrame 的简单裁切、偏移与缩放来自 3.8.5 元数据。渲染器入口只消费宿主数据对象，禁止把源项目交给 Player。不可预览的材质、动态图集、粒子、动画、3D、复杂组件或绘制模式保留在层级并给出原因。缺失 SpriteFrame 的绘制跳过，显示在列表或诊断中，背景及其余精灵照常绘制。

| 代码 | 结果 |
| --- | --- |
| `ADAPTER_DISABLED` | 不读取工程。入口显示禁用原因与启用动作。 |
| `VERSION_UNKNOWN` / `VERSION_UNSUPPORTED` | 阻止会话。报告源字段与支持端点。 |
| `ASSET_MISSING` | 警告。记录原始 UUID、源场景、节点、组件和属性，能预览的区域继续绘制。 |
| `SCRIPT_UNSUPPORTED` | 警告。保留脚本组件及其引用，无项目 JavaScript 或 TypeScript 执行。 |
| `COMPONENT_UNSUPPORTED` | 警告。保留原始 `__type__`，跳过其行为。 |

每项问题给出 `severity`、`code`、规范化相对路径、可用的 `objectId`、`propertyPath` 和 `rawToken`，按路径、对象、属性、代码稳定排序并去重。严重度为 `info`、`warning`、`error`。阶段未通过为 `blocked`。会话可用且存在跳过或缺失为 `partial`。无影响项为 `complete`。预览另有 `READY`、`PARTIAL`、`UNAVAILABLE`，未知脚本同样将整帧标记为 `PARTIAL`，保留有效视觉输出。零问题需输出空问题列表及零计数。报告路径用相对路径，供跨机器比较。

## 5. 真实工程基准与验收

### 5.1 保存来源与文件清单

版本库工程根为 `fixtures/external-projects/Cocos385ReadOnlyDemo/`。制作时的工程根为 `G:/work/github/MEgine/tmp/docs-artifacts/task_3873fb60/source/Cocos385ReadOnlyDemo/`。Windows 官方发行包自带 `empty-2d` 模板。Creator 导入原创白色 PNG 与 `DemoMarker.ts`，通过场景脚本建立节点与引用，再通过 `scene/save-scene` 保存 `Main.scene`。保存回执和工程 `package.json` 均确认版本 `3.8.5`。发行包 SHA-256 为 `38463853621935855120f534852634fbde395c6eb293685ca1712c9f45b52b80`，发行包 `resources/info.json` 的编辑器提交为 `25fd6d2a6c6775b2347e31787f0b34a0843cf5f6`。在 Creator 3.8.5 导入上述工程根，打开 `assets/Main.scene`。[官方下载](https://download.cocos.com/CocosCreator/v3.8.5/CocosCreator-v3.8.5-win-122116.zip)

基准的 12 个文件为根 `.gitignore`、`package.json`、`tsconfig.json`，`.creator/default-meta.json`，`settings/v2/packages/{engine,project}.json`，以及 `assets/{Main.scene,DemoMarker.ts,Tile.png}` 各自的源文件和 `.meta`。`python -B scripts/verify-cocos385-fixture.py` 输出逐文件清单并校验固定基准。指纹算法为普通源文件逐个取 SHA-256，按 POSIX 相对路径字典序拼接 UTF-8 无 BOM 清单 `小写哈希  相对路径\n`，再对清单字节取 SHA-256。基准源指纹为 `1c9a60d24233c0477feaedf30cb9f83b48bd1ab45967f98bd64ca37abcad7784`。`Main.scene` 原始字节 SHA-256 为 `e9c152893eb1e67c9eba31fc3e1452ecb6a29572fbb81e96cb105f961e7dcf0b`。

### 5.2 预期节点、引用和画面

| 元素 | 保存值 |
| --- | --- |
| `Main.scene` | 场景资产 UUID `1b838a2a-3512-4b8e-826c-fd28399a63d8`。Canvas 局部位置 `(160,120,0)`；Canvas 子节点 `Camera` 位于 `(0,0,1000)`，正交半高 `120`。场景名为空时 UI 使用文件名。 |
| `Canvas/ParentSprite` | ID `f4Bd1EjM5CSaUJnGEJSXjj`，局部位置 `(-64,32,0)`，世界位置 `(96,152,0)`，尺寸 `72×48`。 |
| `Canvas/ParentSprite/ChildSprite` | ID `c4J4wdzrRGdKEyGko1spHL`，局部位置 `(128,-64,0)`，世界位置 `(224,88,0)`，尺寸 `48×32`。两个精灵的旋转均为单位四元数，缩放均为 `(1,1,1)`。 |
| 两个 `cc.Sprite._spriteFrame` | 指向 `Tile.png` 的 SpriteFrame `282446ac-f4bc-495e-853f-dd5475b3fb43@f9941`，PNG 源图 `16×16`。 |
| 父节点上的 `DemoMarker` | 脚本资产 UUID `7a0441e4-2ee2-484a-886d-4c20a4109722`，序列化类型 `7a044HkLuJISohtTCCkEJci`。`note` 为 `Cocos385-read-only`，`target` 指向 `ChildSprite`，`reference` 指向同一个 SpriteFrame。父节点还保存 `cc.BlockInputEvents`。 |

Creator Web 预览通过 Edge Headless 158.0.4370.61、WebGL/ANGLE Vulkan SwiftShader 取帧。画布为 `320×240`，设备像素比 `1`，原点在左上角。以解码后 RGBA8 读点，像素框包含两端坐标。

| 探针 | 坐标 | Creator 保存基准 | Creator 缺失变体 | MEgine 缺失变体验收 |
| --- | --- | --- | --- | --- |
| 清屏 | `(16,16)` | `(16,24,40,255)` | `(16,24,40,255)` | `(16,24,40,255)` |
| 父精灵中心 | `(96,88)` | `(224,80,48,255)` | `(224,80,48,255)` | `(224,80,48,255)` |
| 子精灵中心 | `(224,152)` | `(48,208,112,255)` | `(48,0,112,255)` | `(16,24,40,255)` |

父精灵边界为 `(60,64)–(131,111)`，子精灵边界为 `(200,136)–(247,167)`。Creator 缺失变体使用原生占位贴图，框内 1,536 像素变化，框外 0 像素变化。基准与缺失变体的 RGBA8 SHA-256 分别为 `243fa137d342e03bcf44f609ac5241f41851e0954d42244c6b2087e5afb36360` 和 `8b0f5675e21f33ccd23cadbc89d43d37ee0391cf9e6099cdc76d034b5afda31b`。MEgine 首期依 §4 对缺失贴图跳过绘制。PNG 与像素表存于共享证据目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_3873fb60/` 的 `baseline/` 和 `missing/`。

使用 `python -B scripts/verify-cocos385-fixture.py --make-missing tmp/docs-artifacts/task_3873fb60/Cocos385ReadOnlyDemo-missing` 生成源副本。脚本仅在 `ChildSprite` 的 `_spriteFrame.__uuid__` 写入 `00000000-0000-4000-8000-000000000001@f9941`。变体初始源指纹为 `caf334f3dee71cc153ea2bd0080a4099f091ff8a47574eee0ad084978f98e7c7`。Creator 实测报告同一 UUID、`Canvas/ParentSprite/ChildSprite` 与 `_spriteFrame`。

### 5.3 验收表

| 用例 | 预期 |
| --- | --- |
| EXT-01 真实工程 | Creator 3.8.5 打开工程并生成已保存场景的基准。比较完整源文件清单与 SHA-256；启用后探测给出 `creator.version=3.8.5`，树包括场景、脚本和图像。 |
| EXT-02 只读会话 | 打开、分页、读层级和引用、预览、刷新、关闭后源指纹一致，宿主源根写操作 0。禁用及同时关闭会话后的在途结果不进入界面。删除一份副本中的场景后刷新，新代取消旧选择。 |
| EXT-03 层级与引用 | 定位 Canvas 下的父精灵节点与其子精灵节点。按交付记录验证局部变换、世界坐标、SpriteFrame 引用、用户脚本字段及脚本内子节点引用。刷新后同一对象保持稳定 ID。 |
| EXT-04 画面真值 | 固定视口、相机和缩放配置，比对交付记录的三组 RGBA 探针与精灵包围框。纯色探针每通道误差 ≤ 2 LSB；对应图形边界偏差 ≤ 1 px；记录浏览器与宿主渲染后端。 |
| EXT-05 插件禁用 | 初始禁用、会话中禁用和重启各验证一次。关闭会话并使旧句柄失效，重新打开返回 `ADAPTER_DISABLED`，无源读取。显式重新启用后可以打开。 |
| EXT-06 版本异常 | 在副本依次删除 `creator.version`、填 `unknown`、填 `3.8.6` 和 `3.8.5-beta.1`。前两者返回 `VERSION_UNKNOWN`，后两者返回 `VERSION_UNSUPPORTED`。四者均无会话且报告有字段路径和原值（缺失时为空）。 |
| EXT-07 局部缺失 | 打开交付记录中的缺失变体。只把子精灵的 SpriteFrame 原始 UUID 改成找不到的 UUID，其余资产与层级保持有效。仅该字段报 `ASSET_MISSING`，父精灵照常显示，子精灵中心采到清屏色，恢复 UUID 后回到原基准。 |
| EXT-08 不支持组件 | 用户脚本报告 `SCRIPT_UNSUPPORTED`，其子节点引用仍可解析。内置非绘制组件报告 `COMPONENT_UNSUPPORTED`。各发出一次且原始类型可查，节点与 `cc.Sprite` 仍显示。放置会写入标记的脚本副本用于宿主回归，要求无标记产生。 |
| EXT-09 输入边界 | 在副本构造越界链接、重复 UUID、越界 `__id__`、父子环及解析中修改文件。分别验证诊断与保留健康分支，不读根外文件，变化时不提交混合代，超限提示同时标明报告不完整。 |

基准工程的 Creator 采集只为确立来源及画面。适配器的 EXT 验收用同一工程做后台无头回归，逐项记录报告和退出码。必要时在独立可写副本中生成变体，严禁修改版本库中的基准样本。

## 6. 后续里程碑

1. 扩版本及格式覆盖。逐版补充明确探测规则、工程夹具、预览真值及跨版本回归，单独评审 prefab 展开、更多 2D 渲染组件和材质。
2. 设计可逆编辑回写。明确原文件备份、冲突、Creator 重新导入、外部编辑合并和基于 Creator 的往返门禁。
3. 独立评审脚本执行。定义用户授权、服务隔离、预算、权限与退出回收，静态会话保持默认。
4. 独立评审构建发布。区分 Creator 官方构建链和 MEgine 转换目标，定义依赖、平台配置与产品验收。
