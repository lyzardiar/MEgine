# 外部项目适配插件层｜打开项目与只读预览 UE

任务 `task_ee159b35`。以[首期规格 §1～5](external-project-adapters.md)为行为和数据契约。首期支持 Cocos Creator `3.8.5`。

## 1. 入口与插件设置

- 在编辑器现有 `File` 菜单的打开类命令组加入 `Open Project…`，子项为 `Open MEgine Project…` 和 `Open External Project…`。原生项沿用 [Hub `Open in Editor`、工程清单和启动预检](native-hub-project-launch.md)，复用现有原生启动链。已有工程可继续从 Hub 正常打开。外部项直接打开目录选择器。原生与外部使用明确的入口分流，选错目录时留在当前流程并提示正确入口。
- 在 `Edit` 菜单提供 `Preferences…`，由宿主级 `External Project Adapters` 设置页承载。适配器行显示 `Cocos Creator`、支持版本 `3.8.5`、开关及 `Read-only preview`。开关默认关闭，按宿主用户持久化，即使未载入原生工程也能访问设置。设置提交失败时显示原因与 `Retry`，开关回到已生效值。
- 所有适配器关闭时，外部入口位置显示可聚焦的 `Enable External Project Adapters…`，直达设置页，跳过目录选择和项目读取。若选择器或请求已打开才发现插件被禁用，取消外部请求，显示 `ADAPTER_DISABLED` 和同一设置动作。显式重新启用后由用户再次发起打开。
- 禁用有活动会话或在途请求的适配器时，用现有确认弹窗提示 `Disable Cocos Creator and close its previews?`，提供 `Disable & Close` 和 `Cancel`，初始焦点落在 `Cancel`。确认且设置已保存后，取消请求、关闭全部关联会话、清除对应树、详情、报告和帧，再回到进入外部流程前的原生工作区或空壳。其余适配器会话保持可用。

## 2. 目录选择与反馈

外部目录选择器标题为 `Select External Project Folder`，确认按钮 `Select Folder`。沿用 Hub 文件夹选择交互，支持浏览与输入路径，可处理空格和中文；选择对象为包含 `package.json` 与 `assets/` 的工程根目录。选择器打开时保持原工作区。`Cancel` 或 `Esc` 关闭选择器并把焦点还给发起控件，菜单关闭时回到 `File`。取消发起的选择动作产生零次探测和载入。

确认目录后，在 `Open External Project` 弹窗按阶段显示 `Checking project…` 或 `Opening read-only preview…`，保留候选根目录和 `Cancel`。同一弹窗一次提交一个请求。取消忙碌步骤立即返回原工作区，迟到响应丢弃。加载完整的首代数据后切入只读工作区。打开另一外部工程时，已有会话保持到新会话提交，随后关闭被替换的外部会话。错误、取消或版本阻断后，原工作区仍可继续使用。

| 状态 | 可见信息 | 可执行动作 |
| --- | --- | --- |
| `NOT_RECOGNIZED` | `Project format not recognized`，显示所选目录，提示选择工程根目录。 | `Choose Folder…`、`Close` |
| `INVALID_PROJECT` 或打开失败 | `Could not open project`，显示失败阶段、原因及可用的文件相对路径。目录不可读时指明访问问题。 | `Choose Folder…`、`Close`。可重试的 I/O 故障提供 `Retry`。 |
| 多适配器匹配 | 单选列表显示适配器名和对应版本证据，初始无选项。 | 选择后 `Continue`，可 `Cancel`。选择前零会话。 |
| 版本有效且受支持 | 识别区显示工程名、`Cocos Creator 3.8.5` 和 `Read-only`，随后显示加载状态。 | 加载期间 `Cancel`。成功后焦点落在 Project 第一项，空树时落在 Project 标题。 |
| `VERSION_UNKNOWN` | `Creator version could not be determined`，显示 `package.json → creator.version`、原值和 `Supported: 3.8.5`。缺失显示 `Missing`，空字符串显示 `""`，非字符串保留原有类型和值。 | `Report`、`Choose Folder…`、`Close`。停留在识别反馈，零会话和预览请求。 |
| `VERSION_UNSUPPORTED` | `Creator version is unsupported`，显示同一证据字段、检测到的完整版本和 `Supported: 3.8.5`。 | `Report`、`Choose Folder…`、`Close`。停留在识别反馈，零会话和预览请求。 |

探测或失败阶段有报告时，`Report` 打开该候选的报告页。详情保留所选目录、阶段和错误代码。关闭报告回到候选反馈和原焦点。首次打开遇到 `SOURCE_CHANGED` 时提示 `Project files changed while opening` 并提供 `Retry`；已有代的刷新行为见 §5。

## 3. 只读工作区布局

复用 MEgine 面板标题、标签、分割条、树行和滚动条。只读面板使用独立会话数据及选择。顶栏固定显示工程名、`Cocos Creator 3.8.5`、锁图标与 `Read-only`、`Refresh`、`Close Preview`。根目录全路径可展开或复制。兼容性报告按钮显示问题数，点击进入同一会话的报告页并保留预览缩放和面板滚动位置。顶栏及 `File` 菜单均可发起 `Open MEgine Project…`。

```text
File   Edit        <Project>  Cocos Creator 3.8.5  [Read-only]
                   [Refresh] [Report (2)] [Close Preview] [Open MEgine Project…]
┌────────────────┬───────────────────────────────┬─────────────────────────┐
│ Project        │ Preview | Compatibility Report │ Details | References    │
│ assets/        │ Scene: Main   Fit   100%       │ Node / component / asset│
│   Main.scene   │ <static frame>                │ Read-only properties   │
├────────────────┤                               │ Reference status        │
│ Hierarchy      │                               │                         │
│   Canvas       │ Partial preview               │                         │
└────────────────┴───────────────────────────────┴─────────────────────────┘
```

| 区域 | 内容与交互 |
| --- | --- |
| `Project` 左上 | 从 `assets/` 展开，目录优先，同类保持契约顺序。普通场景、脚本和图片使用宿主图标，隐藏 sidecar 和工具产物。折叠状态按会话保存。目录空态显示 `No files in this folder`；无场景时仍可浏览资产。分页合并到同一树，滚到底部或键盘到达加载行可加载下一页，失败显示行内 `Retry`。单击选择资产，双击或按 `Enter` 打开场景资源。脚本资产仅展示静态元数据。 |
| `Hierarchy` 左下 | 选中场景后显示根节点和场景文件路径，保留源兄弟顺序，支持展开、滚动和分页。节点显示自身激活状态及因祖先停用而生效的状态。单击节点同步 `Details`，组件列在节点详情中；无场景选择时显示 `Select a scene in Project`。仅一个可读场景时自动选中，多场景等待用户选择。空场景显示 `No scene nodes`。 |
| `Details` 右侧 | 显示来源路径、场景或节点路径、局部位置、四元数、缩放和组件卡。卡片显示原始类型、启用状态、支持级别和只读字段。普通未知组件保留其原始类型。可复制值，字段无编辑状态。 |
| `References` 右侧标签 | 每条显示来源组件和属性、预期类型、状态及目标或原始 token。状态文案为 `Resolved`、`Empty`、`Missing`、`Invalid`、`Ambiguous`、`Unsupported`。`Empty` 表示显式空值。`Locate Source` 回到源字段；已解析条目提供 `Reveal Target`，资产目标定位 Project，节点目标定位 Hierarchy。缺失或无效条目只可定位来源；歧义显示候选供查阅，保持引用未解决。 |
| `Preview` 中部 | 静态 2D 视口显示场景名和相机摘要。提供 `Fit`、`100%`，支持滚轮缩放和手型平移。初始 `Fit`，保持比例，以相机清屏色显示空白；无选择时提示选场景。切换场景时清除前一帧并显示 `Rendering preview…`。`READY` 显示正常帧，`PARTIAL` 保留可渲染帧并在视口外显示 `Partial preview` 与 `View Report`，`UNAVAILABLE` 在视口内显示原因与 `View Report`。禁止叠加原生操纵器或选择轮廓到取证帧。 |

### 尺寸、主题与焦点

- 以工作区逻辑像素计，`≥ 1120 px` 为三栏。左栏默认 `240 px`、最小 `200 px`，Project 与 Hierarchy 默认各占一半。右栏默认 `300 px`、最小 `200 px`，中栏最小 `360 px`。分割条使用宿主拖拽命中区。首帧走查以 `1600×900` 为基准。
- 宽度不足 `1120 px` 时保留左栏 `Project | Hierarchy` 标签及中部内容，`Details | References` 作为中部标签。右侧定位动作自动切到对应标签，左侧保留源选中行。以 `1024×720` 和 `880×640` 验证。长路径与 UUID 在详情折行并可复制，列表省略中段且提示完整文本。顶栏可换行，`Open MEgine Project…` 始终可见。
- 沿用 PinK `pk::SIDE`、`pk::CANVAS`、`pk::LINE`、`pk::SEL` 和现有字号、间距、淡色背景及焦点描边。优先使用 `24 px` 树行与 `28 px` 操作控件。诊断用 `pk::INFO`、`pk::WARN`、`pk::ERR` 对应信息、警告、错误，并同时显示图标和文字。只读锁采用中性色。
- `Tab`／`Shift+Tab` 依视觉顺序遍历，弹窗约束焦点在弹窗内。树用上下键移动，左右键展开或折叠；`Enter` 激活当前可执行动作；`Esc` 先关闭子弹层。复制只处理选中文本。外部会话优先拦截 `F2`、`Delete`、`Ctrl+S`、`Ctrl+Z`、`Ctrl+Y`、剪切、粘贴和 Play／Build 快捷键。对应编辑、写回、脚本运行和构建命令从外部菜单与工具栏移除。原生快捷键在离开外部会话后恢复。

## 4. 兼容性报告与定位

- `Compatibility Report` 与 `Preview` 共用中栏。候选探测报告复用同一布局。顶部显示阶段 `Probe`／`Session`、结果 `Complete`／`Partial`／`Blocked`、适配器、版本证据、可用的源指纹及 `Export JSON…`。下方能力摘要和严重度计数使用整份报告，问题列表可按级别筛选，并按契约稳定排序。超限时同时显示受影响输入、上限及 `Report incomplete`。零问题时各级计数显示 `0`，列表显示 `No compatibility issues`。
- 列表行显示严重度、问题摘要、代码与源相对路径。宽栏显示列，窄栏改两行。选中行后在详情显示节点路径、组件原始类型、属性路径、原始 token 及解析原因，字段可复制。行的 `Enter` 和显式 `Locate` 执行同一定位动作。
- 会话内定位按当前代的稳定 ID 跳转，切到相应场景，展开祖先和组件，滚动至对应字段并将焦点交给字段行。在窄屏自动切换 `Hierarchy` 及 `Details`／`References` 标签。可返回报告，保持筛选和选中行。只有文件路径时定位 Project 文件；源文件也无法定位或报告只来自探测时，保留报告选中行，提供复制证据。等待或失败时在报告行显示反馈，避免用同名对象代替。
- `ASSET_MISSING` 定位 `Canvas/ParentSprite/ChildSprite` 的 `cc.Sprite._spriteFrame`；保持缺失 UUID，预览跳过该 Sprite，父精灵照常显示。`SCRIPT_UNSUPPORTED` 定位 `ParentSprite` 的 `DemoMarker` 组件，静态字段及 `target` 引用可查。`COMPONENT_UNSUPPORTED` 定位 `cc.BlockInputEvents`，显示原始类型及跳过原因。定位目标、字段状态和画面有效性各自独立。
- `Export JSON…` 导出整份当前报告，筛选不改变导出内容。选取路径后拒绝源根内的目的地，保留报告和路径选择反馈。导出成功显示保存路径，取消时零写入，失败时保留报告和重试入口。源根绝对路径仅用于界面显示，导出诊断使用项目相对路径。

## 5. 刷新、关闭与回到原生工程

- `Refresh` 启动后台新代，顶栏显示 `Refreshing…` 和 `Cancel Refresh`。旧代树、选择、报告和帧可查，公共状态标明 `Showing previous snapshot`。新代通过后一次替换各面板，并按稳定 ID 恢复选择和展开路径。对象消失或 ID 只在旧代有效时清除相应选择和详情。当前场景消失时清除层级及帧，返回未选场景状态。旧代分页、定位或预览响应仅在请求、会话和代号仍匹配时采用。
- `SOURCE_CHANGED` 或刷新失败后保留上一代，顶栏标记 `Snapshot out of date`，显示失败原因与 `Retry`。取消刷新恢复操作前的展示状态，保留原有过期标记。旧报告可查看，标题标明所属代。报告和预览响应属于同一快照。
- `Close Preview` 取消本会话请求、清除外部数据，恢复原生工作区的打开场景、布局、选择、未保存状态和撤销栈；起点为空壳时返回空壳。外部状态不进入原生最近工程。
- 任一外部状态均可重新打开原生工程。选择器、识别、忙碌、失败、报告和导出弹窗的 `Cancel`、`Close` 或 `Back` 返回可访问 `File > Open Project… > Open MEgine Project…` 的工作区；已载入时也可用顶栏按钮直接打开。原生选择使用既有目录／清单校验与打开流程。取消选路、预检失败、取消未保存确认或保存失败时，保持原活动工作区可继续使用。
- 打开挂起的同一原生工程时直接恢复其工作区。打开其他原生工程时，若要替换含未保存内容的原生会话，应先经宿主保存确认（`Save & Open`／`Discard & Open`／`Cancel`），保存失败可回退。原生切换提交后取消外部在途任务并释放会话；晚到数据无法覆盖原生界面。若已有挂起原生工程，`Close Preview` 始终能直接返回。

## 6. 验收用例

运行验收使用同一 QA 候选的无头交互、离屏帧、I/O 计数和报告。基准取自 [EXT §5](external-project-adapters.md#5-真实工程基准与验收)，变体在 `tmp/docs-artifacts/` 下复制生成。下表的编号供验证输出逐项引用。

| 编号 | 对应 | 操作与通过判定 |
| --- | --- | --- |
| EXT-U01 | EXT-05 | 新用户打开入口，只见启用提示，源读取数为 `0`。从提示启用后可选目录；重启后仍启用。模拟设置保存失败，旧状态保留并显示可重试原因。 |
| EXT-U02 | EXT-02、05 | 分别在打开和刷新仍在途时发起禁用。取消确认维持原会话；确认后全部关联会话、树、报告和帧清空，延迟响应全部丢弃；重启后保持禁用并零源读取。重新启用后可打开。 |
| EXT-U03 | EXT-01、02 | 从原生工程选择外部目录，分别用 `Cancel`、`Esc`、忙碌取消。前两者零 `probe`／`open` 且焦点返回；忙碌取消后晚到结果不入界面。用含空格和中文的副本路径可正常确认。 |
| EXT-U04 | EXT-01、02、03 | 载入真实基准，显示只读顶栏、场景／脚本／图片树和 Canvas 父子层级。首代只发布一次，引用可从源字段定位到 PNG 子资产或节点。保存、改名、删除、剪贴、撤销和运行快捷键不触发原生或外部写操作；原生草稿、选择及撤销栈保持原值。 |
| EXT-U05 | EXT-01、09 | 分别选空目录、单标记目录、坏 JSON 和不可读或注入打不开的输入。反馈可区分格式未识别、工程无效和 I/O 失败，能重新选目录；当前工作区保留。模拟双匹配，在选定适配器前零会话。 |
| EXT-U06 | EXT-06 | 在副本将版本字段改为缺失、空、非字符串、`unknown`、`3.8.6`、`3.8.5-beta.1` 和 `3.8.5+test`。前四项显示未知，后三项显示不支持。均显示字段路径、原值、`3.8.5`，可查看阻断报告，且零场景发布。 |
| EXT-U07 | EXT-04、08 | 基准场景取 `320×240`、DPR `1` 的 RGBA8 帧。三处颜色误差每通道 `≤ 2 LSB`、两个边界偏差 `≤ 1 px`。因脚本等跳过项显示 `Partial preview`。无支持相机的副本显示 `UNAVAILABLE` 的原因，视口清除旧帧。 |
| EXT-U08 | EXT-07 | 打开缺失变体。报告唯一新增 `ASSET_MISSING`，`Locate` 展开 Canvas 与 ParentSprite 并聚焦 `ChildSprite` 的 `_spriteFrame`，显示原始缺失 UUID。子精灵中心为清屏色，父精灵与背景探针符合真值。恢复 UUID 并刷新后缺失项移除，画面回到基准。 |
| EXT-U09 | EXT-03、08 | 分别从两条不支持项定位 `DemoMarker` 和 `cc.BlockInputEvents`。两者原始类型可查，前者的 `target` 可追踪到子节点，同一问题只列一次，脚本写入标记不存在。 |
| EXT-U10 | EXT-02、09 | 模拟读取中改动，旧代保留且标记过期；重试成功后所有面板一次切换。验证稳定 ID 恢复和删除当前场景后清除选择及帧。重复 UUID、越界引用、层级坏边与超限在报告可分辨；健康分支仍可读，根外读计数 `0`。 |
| EXT-U11 | EXT-01、07、08、09 | 在阻断和会话报告中验证计数、字段、筛选及定位。导出到源根外，文件含整份报告且路径为相对路径；取消或选择源根内时零写入。基准及变体的浏览、刷新、导出和关闭前后源指纹一致，宿主源写计数 `0`。 |
| EXT-U12 | EXT-02、05、06、09 | 从空壳、禁用提示、目录选择、探测中、加载中、失败、版本阻断、活动会话、报告、导出及过期刷新态，通过规定路径打开原生工程。分别覆盖取消选择、预检失败、取消未保存确认以及成功打开。成功后无外部残帧或迟到响应；返回原生保留原场景、选择、布局、草稿和撤销栈。 |
| EXT-U13 | EXT-02、03、07、08 | 在 `1600×900`、`1024×720`、`880×640` 和 `200 px` 侧栏以键盘验证焦点、树导航和诊断定位。长路径、UUID 和版本原值可完整读取或复制；可见控件无重叠或裁切，原生打开动作始终可达。 |
