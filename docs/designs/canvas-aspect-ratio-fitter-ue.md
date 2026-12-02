# AspectRatioFitter｜200 px Inspector 与 Scene 驱动反馈

适用于 Editor 的 Inspector 和 Scene Rect Tool。模式、布局仲裁及作者事务以 [功能规格 §2～3](canvas-aspect-ratio-fitter.md#2-轴控制权与单帧求解) 为准，视觉与命中使用同一选中实体、同一视图的 `CanvasFrame`。

## 1. Inspector 窄栏

`200 px` 指停靠栏逻辑宽，验收窗口为 `880×640`。沿用现有组件折叠头与 InspectorBody 纵向滚动，内容两侧各留 `8 px`。无滚动条时内容宽 `184 px`，滚动条及父级裁剪占用的宽度以排版实测为准，所有行均在剩余内容矩形内布局。按下列顺序堆叠，值域和说明分别占行。

```text
Aspect Ratio Fitter             ⋮
Aspect Mode
[ Width Controls Height        ▾ ]
Aspect Ratio (W/H)
[ 1.7777778                      ]
Effective Size
Width   320
Height  180
Height driven by Aspect Ratio Fitter
```

| 行 | 内容与交互 |
| --- | --- |
| `Aspect Mode` | 下拉值域全宽，控件高至少 `24 px`。值域文字及右侧箭头共用一个命中目标。菜单顺序 `None`、`Width Controls Height`、`Height Controls Width`、`Fit In Parent`、`Envelope Parent`。选中项带勾；触发区完整落在 Inspector 可见裁剪区时可触发。菜单锚定值域、保持在 Editor 客户区，空间不足时向上展开或纵向滚动，逐项可键盘到达。若文字在实际字体下超过可用宽度，按词增加按钮或菜单项高度，箭头保留独立排版空间。 |
| `Aspect Ratio (W/H)` | 全宽数值输入，高至少 `24 px`，保留输入框原有光标与横向文本滚动。接受现有浮点字段格式，校验解析后的 `f32` 有限且大于 0，例如 `1.7777778`。`None` 模式仍可编辑并保存比例。 |
| `Effective Size` | `Width` 和 `Height` 各占一行，取当前实际布局矩形的局部宽高，以 Canvas 布局单位显示。诊断降级时仍显示当帧实际尺寸。长数值可采用科学计数法，沿用现有精度；当帧无可用矩形时以 `—` 和 `Layout unavailable` 说明。两行均为只读文本。 |
| 驱动与诊断 | 有效状态、X/Y 的非作者来源及诊断均在尺寸下面，以独立文本行显示。状态按词折行，长路径等连续片段允许在字符边界折行；行高随内容增长。沿用现有状态配色和图标，状态首行始终包含可独立辨识的文字。 |

字段组之间留 `4 px`。值域以外的标签、尺寸及状态仅展示，跳过 Tab；控件内部文字、箭头和状态图标等纯展示节点沿用 `::` 命名。值域接续顺序为模式 → 比例 → 下一个可编辑控件。已完全可见的值域中心及箭头应命中该控件，值域外相邻标签和诊断行点击按其原有焦点行为处理，不触发菜单或输入编辑。Tab 聚焦时沿用 Inspector 滚动使值域整行进入可见区。

- 模式下拉可用 Enter 打开、方向键移动、Enter 确认，Esc 收起并返回触发器。菜单高亮及比例草稿在确认前只属于当次编辑。Esc 或失焦丢弃未提交值。
- 比例失效时，输入旁显示 `Enter a finite ratio greater than 0.`。Enter 校验失败时保留草稿与焦点供修正，现有组件值、有效矩形及 Undo 深度维持提交前状态。坏档原值直接显示，例如 `NaN`，并通过布局诊断说明当前降级；输入错误与坏档诊断语义各自对应草稿和已保存的作者值。
- 确认实际变化时，模式和比例各提交一笔作者事务。添加、移除沿用现有组件入口和事务；撤销、重做、Play／Stop 后从当前帧刷新尺寸、来源与诊断。

## 2. 驱动来源与降级

模式字段显示保存的配置，状态区显示实际结果。`Fold_Rect` 的尺寸与位置分别取当帧权限：只读字段显示有效值并附 `Driven by <来源>`，可写字段显示原作者值并按原锚点编辑方式呈现。X/Y 对应 Width/Height 和横向/纵向。单轴模式覆盖输出尺寸，位置仍可由作者枢轴位移或组槽位控制；父框模式覆盖两轴的尺寸和位置。仍可按现有权限编辑 Pivot 和 Rotate，保留父框模式的作者旋转枢轴。

| 当帧结果 | 状态文字与实际控制权 |
| --- | --- |
| `None` | `No aspect constraint`。沿用该实体的基线控制权。 |
| `WidthControlsHeight` 有效 | `Height driven by Aspect Ratio Fitter`。宽度沿用当帧来源，例如 `Width driven by Layout Group`；组控制位置时另示 `Position driven by Layout Group`。 |
| `HeightControlsWidth` 有效 | `Width driven by Aspect Ratio Fitter`。高度沿用当帧来源，位置按实际来源显示。 |
| `FitInParent` / `EnvelopeParent` 有效 | `Width, height and position driven by Aspect Ratio Fitter`。分别以 `Fits inside parent` / `Covers parent` 表达关系；覆盖时父框外区域沿用既有裁剪。 |
| `InvalidAspectRatio` | `Aspect inactive · Ratio must be finite and greater than 0.`，保留可修复的比例原值。 |
| `AspectAxisConflict` | `Aspect inactive · Height driven by Layout Group` 等，按诊断填真实轴与来源。自身 `Content Size Fitter` 保有输出轴时以该名称显示；多轴分别列出。 |
| `AspectParentPlacementConflict` | `Aspect inactive · Position driven by parent Layout Group`。父框模式整体降级，两轴尺寸继续按各自实际来源显示。 |
| `AspectHeightDependency` | `Aspect inactive · Height is unavailable during width layout`，下一行写明自身／父节点及可获取的驱动来源。 |
| 其他基线降级 | 首行 `Aspect inactive`，次行使用当前诊断原因，例如 `Parent bounds unavailable`、`Size is outside the supported range` 或 `Root size driven by Viewport`。 |

降级状态只呈现实际来源，各轴继续遵守 LayoutGroup、ContentSizeFitter 和 Viewport 的既有权限。清除冲突首帧恢复有效尺寸、来源文字和手柄。同一连续问题复用同一诊断，选中控件持续可见的文字随状态更新。

## 3. Scene Rect Tool

在选中矩形的 Scene 投影上绘制当前有效轮廓。现有实心方形表示可拖缩放，Aspect 锁定轴在对应边中点绘空心菱形，图元使用零圆角。位置受控时关闭内部移动，并沿用 Rect Tool 已有提示区显示实际来源。有效父框模式另绘父框虚线，在安全区显示 `Fits inside parent` 或 `Covers parent`。降级时清除 Aspect 菱形和父框引导，显示与 Inspector 一致的 `Aspect inactive` 和原因，矩形与手柄使用实际布局。图例与辅助线保持指针透传，锁定标记本身无拖拽命中；狭小视口优先保留轮廓和形状，文字放不下时可在 Inspector 读取完整状态。

| 当帧状态 | 缩放与移动 |
| --- | --- |
| 宽驱动高 | 上下边中点显示输出轴锁定菱形，四角隐藏。宽度由作者可写时，左右边中点可拖；输入宽由其他布局控制时，左右手柄沿用该来源的锁定态。 |
| 高驱动宽 | 左右边中点显示输出轴锁定菱形，四角隐藏。高度由作者可写时，上下边中点可拖；输入高由其他布局控制时，上下手柄沿用该来源的锁定态。 |
| 两种单轴模式 | 移动沿用位置控制权，普通节点可通过移动枢轴的位置平移，组槽位按既有受控规则过滤。拖动可写输入轴后输出轴同帧随动，按功能规格使用枢轴或组槽位定位；Shift 等比例修饰沿用拟合约束，避免产生第二套比例。 |
| 两种有效父框模式 | 四边中点显示锁定菱形，四角隐藏，全部缩放与内部移动命中关闭。Pivot、Rotate 沿用当前节点与工具的既有权限。 |
| `None`、降级和零尺寸 | `None`、降级使用基线手柄。有效拟合至零尺寸时仍显示零尺寸状态，重合点折叠标记；只允许现有零尺寸恢复柄写入实际可写的轴，受控父框通过修改父尺寸恢复。 |

绘制与命中使用同一投影和权限，跟随 Scene 相机缩放，手柄复用 Rect Tool 的逻辑屏幕尺寸与命中半径。值域或驱动刷新时，如果当前拖拽操作失去原权限，按现有取消路径结束预览，避免落下过期写入；有效拖拽释放时只提交作者可写字段。Scene 的辅助标记只用于编辑视图。

## 4. 冻结候选验证

复用功能规格 §4 的夹具和 §5 的同提交 Release Editor。收集 Editor、夹具指纹及逐帧状态，原始离屏画面和命中记录归于 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/`。

| 编号 | 候选判定 |
| --- | --- |
| AR-UE-01 · AR-08 | `880×640`、逻辑 Inspector `200 px`，记录内容裁剪矩形和模式、比例命中矩形。点两个值域中心、模式箭头及控件边外点，滚动后重复；用 Tab、方向键、Enter、Esc 和失焦走通确认或取消。检查五个模式项完整可读，诊断折行后仍无重叠或横向溢出。 |
| AR-UE-02 · AR-01～04 | 核对宽／高单轴模式均为 `320×180`，输出轴锁定的边中点与对应输入轴相反。父框 `400×300` 时，Fit 为 `400×225`，Envelope 约为 `533.333×300`；Scene 几何、菱形及父框引导与模式匹配。对可拖柄、锁定柄及四角分别发指针探针，并在 Scene 缩放后复测。 |
| AR-UE-03 · AR-05 | 父组接管输出高得到 `96`，自身 Content Size Fitter 接管得到 `72`。检查真实来源及 Aspect 锁定标记清除；同样检查父组位置冲突和高度依赖。记录首个降级帧、连续帧及解除首帧，确认实际可写轴和位置权限。 |
| AR-UE-04 · AR-07～08 | 输入 `0`、负数、`NaN`、`Inf`，验证草稿被拒与坏档降级分别走正确路径。再检查结果溢出、合法零尺寸、无父框、屏幕根基线及世界根有效单轴；核对 Undo／Redo 后配置、权限和尺寸随帧恢复。对照画面的文字与形状，确认去掉配色仍能判断可写、受控和降级。 |
