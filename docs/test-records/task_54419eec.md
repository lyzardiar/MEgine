# task_54419eec｜AspectRatioFitter 冻结 Editor 离屏视觉走查

走查依据为 [UE §4](../designs/canvas-aspect-ratio-fitter-ue.md#4-冻结候选验证) 和 [功能规格 §4](../designs/canvas-aspect-ratio-fitter.md#4-共用夹具与可执行真值)。本记录为本任务唯一提交文件。

## 候选与证据

- QA `task_52e180ed` 交接目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-0888a74/`，下文记作 `$qa`。交接文件 `editor-handoff-task_54419eec.json` 的 SHA-256 为 `19a8cee8fb1b2a8a7c3becdb3d4737cf9a0ffc67a242d8cda7fe90dfd30b62d7`。
- 候选提交 `0888a74505f0b5c807159a5872650d4d8fffb7f3`，Windows x64 MSVC Release。`candidate.json` SHA-256 为 `b03e012d07c101f7f01507e7c9f422d8064dc10bc5a515eb5effb08f9f08fc9e`。以交接文件 `editor.path` 定位实际程序，实读 SHA-256 为 `27991b9ba45b2bba8e67a72ad72e6de525c6b4f71265e3f32a38cf2faa1ec131`。
- `authoring/editor-authoring-report.json` SHA-256 为 `987e933e5fad58b6626c697255017571c9c7ae03e5315aaae94cf9dc4bc667e0`。作者探针退出码 `0`，记录 134 项检查及 7 帧。`acceptance.json` SHA-256 为 `95639d53bf578ec9e5eb327fce04a1e470cfe5ca41ae3d9f340d631997ee78d7`，Release 判定为 `rejected`。

## 逐项判定

| 用例 | 冻结候选已判定 | 缺证与定向补验 |
| --- | --- | --- |
| AR-UE-01 · 窄栏与焦点 | **已取证部分通过。** `880×640` 的 Inspector 裁剪矩形为 `[680,69,200,547]`，模式和比例值域均为 `184×24`。揭示前裁剪区外不可命中；滚动揭示后以及追加滚轮后，两值域中心、模式箭头均命中对应控件，两处边外点只命中 Inspector 内容。`authoring/ar-ue-01-mode-menu.png` 目视五个完整选项与 Fit 勾选均可辨，最长文本 `119 px`，排版宽 `138 px`。方向键预览、Enter 确认、Esc 和失焦取消有记录。坏档两行诊断均在裁剪范围内，诊断探针命中 Inspector 内容。 | 缺 Tab 顺序、Tab 滚动揭示、Esc 后焦点落点的明确记录，以及长冲突原因折行时的焦点对照。 |
| AR-UE-02 · 受控轴、定位与裁剪 | **Overlay 几何与裁剪通过。** Editor Game 两个单轴用例均为 `320×180`。`400×300` 父框下 Fit 在父局部 `(0,37.5)` 得 `400×225`，Envelope 在 `(-66.667,0)` 得约 `533.333×300`，尺寸字段双轴只读。Fit 菜单帧可见居中轮廓、四个锁定菱形、父框虚线和位置来源提示。`geometry/receipt.json` 与 `geometry-retry/receipt.json` 的 Editor AR-04 对照显示，父框外同点无 Clip 时为 `#45B86A` 且命中，开 Clip 后为 `#182028` 且无新增点击，内部点仍出图并命中。 | 缺两个单轴方向的 Scene 标记及缩放后可拖柄、锁定柄和四角的指针探针，缺 Envelope 的 Scene 引导帧和内部移动禁用命中。独立投影倍率与旋转缩放的 Camera／WorldSpace 对照缺证。 |
| AR-UE-03 · 冲突与首帧恢复 | **缺证。** 冻结交接未提供父 Layout Group 接管输出高、自身 Content Size Fitter 接管输出高、父组槽位及高度依赖四类连续画面与命中；共享求解已有记录，冻结 Editor 视觉判定尚无对应帧。 | 采首个降级帧、连续降级帧和解除首帧。分别核对 `96` 与 `72` 的有效高、真实胜出来源、参与槽位／高度依赖文字、Aspect 标记清除、实际可写尺寸和位置权限。 |
| AR-UE-04 · 非法值与撤销反馈 | **已取证部分通过。** `0`、`-2`、`NaN`、`Inf` 草稿被拒并保留焦点，组件值与 Undo 不动。四种坏档保留原比例并回退 `320×90`，尺寸可编辑；`authoring/ar-ue-04-bad-archive.png` 的 `0` 样例可见 Inspector 两行诊断、Scene 停用原因与方形手柄。报告另证溢出回退、合法零尺寸 `0×0`、缺父框、屏幕根 `800×600` 与世界根单轴 `320×180`。Fit → Envelope 增加一笔 Undo；撤销恢复 Fit、`400×225`、双轴只读及原锚点，重做恢复 Envelope、`533.333×300` 及双轴只读。`ar-08-fit-game.png` 与 `ar-08-undo-game.png` 哈希一致，Envelope 与 Redo 亦一致。比例确认 `2` 后为 `600×300`，撤销回 `1.7777778` 和 `533.333×300`。 | 缺比例重做画面、零尺寸恢复柄与根节点各状态的 Scene 命中、撤销／重做后的 Scene 辅助标记画面。历史档整帧差异单独记录为发布失败。 |

## 校验与复跑

- 本轮用 `python -` 读取 QA 现存产物，核对候选、交接、Editor、验收证据清单、作者日志和报告、七张交接帧及五组 Editor 几何帧与夹具指纹，并断言值域边界、滚动前后命中和撤销深度。退出码 `0`。抽检菜单及坏档两张 `880×640` 图，审阅副本位于任务工作树 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/`，原件位于 `$qa/authoring/`。沿用冻结引擎运行记录。
- 复跑作者探针可从仓库根执行 `& $editor --nographics --verify-canvas-aspect-ratio-fitter-authoring tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/authoring-rerun`。`$editor` 从 `$qa/editor-handoff-task_54419eec.json` 的 `editor.path` 读取。Overlay 定向复跑使用 `geometry/receipt.json` 和 `geometry-retry/receipt.json` 对应 Editor 行的 `argv`，将输出改到新的任务产物目录。
- **发布失败一，旧档同宿主像素差。** QA 六组可比较旧档帧均达 `196 LSB`，允许值为 `0`。本轮用 Pillow 独立比较 `legacy/legacy-editor-ron-static/game.png` 与 `legacy/current-editor-ron-static/game.png`，复核 `196 LSB`，差异框 `(40,40,284,240)`，脚本退出 `0`。复跑取 `legacy/receipt.json` 中这两行的 `argv`，保持原 `cwd`、夹具和输入，将两条命令的输出目录分别替换为新的路径，再比较 RGBA 全帧。Editor Wheel 四次退出 `1`，同回执中选对应 Wheel 行重现 `unsupported Editor camera stack probe event`。
- **发布失败二，Editor Auto Layout L15。** QA `regression/commands.json` 记录退出 `101`，`regression/auto-layout.log` 记录 `missing embedded SceneToolsOverlay`。从仓库根执行 `& $editor --nographics --verify-canvas-auto-layout tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/auto-layout-rerun` 可复现。两项发布失败及 Wheel 命令沿用 QA 实跑，未重复启动进程。

## 最终候选 `e113df3` 复审

**AR-UE-01～04 全部通过。** 上文保留 `aefeb2a` 对 `0888a74` 的原始判定。最终候选为 `e113df3455dd4ab7a3b90281d9fcfacda0bd3b18`，同提交 Windows x64 MSVC Release。QA 目录为 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_52e180ed/release-e113df3/`。

- `editor-handoff-task_54419eec.json` SHA-256 `313dbbb57bb827292dd8f0d14c1d63261297120cd799bb090adb0a7cc3479e0b`，候选清单 `2d2ad243aa825befe2081218fe78c775bf2b70b651349de4e4c166d023caf769`，Editor `53f7681fa51cdd50bdcd54516b3362b1dc26905c3a2afa36e5e87f471885316a`，验收汇总 `0d6071f4d0c65b527d1f670e42c413844e35eabe22f145e13fc63f6fe648e917`，均以实读文件核对。QA 验收状态 `PASS`。
- 比对 `0888a74..e113df3` 的作者探针、场景与布局相关路径，并复核 QA `reuse-audit.json` 的 48 项等价输入。原 Inspector、模式菜单以及 Fit、Envelope、Undo、Redo 的四张 Game 帧共 6 张跨候选 SHA-256 一致。保留原窄栏布局、16 组 Overlay 及事务判定，新增复核集中在焦点、Scene 画面与命中。坏档帧使用新候选证据。

| 用例 | 新候选实际判定 |
| --- | --- |
| AR-UE-01 · Tab 与返焦 | **通过。** Tab 顺序为模式 → 比例 → 图像 Sprite 选择器，Shift+Tab 反向逐项返回。比率输入从裁剪区外 `[688,798,184,24]` 滚动 `206 px` 到 `[688,592,184,24]`，下边与 Inspector 裁剪边界 `y=616` 齐平。模式菜单 Esc 后焦点返回 `CanvasPick_AspectMode`。`ar-ue-01-long-conflict.png` 的长来源诊断折行，最长实测行宽 `186 px`；点 `(739,194.5)` 命中 `InspectorContent`，没有字段获得编辑焦点。 |
| AR-UE-02 · 单轴与缩放 | **通过。** `ar-ue-02-{width,height}-{normal,zoom-out}.png` 四帧的有效尺寸均为 `320×180`。宽驱动高时，左右柄命中 `Resize(-1,0)`／`Resize(1,0)`，左柄由 `(388,314)` 移至 `(398,310)` 后仍正确命中；高驱动宽时，上下柄仅命中 Y 轴缩放，上柄由 `(427,291)` 移至 `(423,295)` 后仍正确命中。两个输出轴锁定点均无拖拽命中，四角均无 Resize 命中，普通内区保留 Move。`ar-ue-02-fit.png`、`ar-ue-02-envelope.png` 各有四个锁定标记，锁定点与内部移动探针均无命中。投影及裁剪复用 QA 最终矩阵的 0.5 倍与三种 Canvas 投影结果。 |
| AR-UE-03 · 冲突及解除首帧 | **通过。** 每类均有 `ar-ue-03-{group,fitter,placement,height}-{first,steady,recovered}.png`。降级首帧、连续帧的尺寸与诊断一致，Aspect 锁定标记均清除。父组接管高为 `96`，组位置继续受控且内部无 Move，解除后首帧恢复高 `180` 与两个输出轴锁标。自身 Content Size Fitter 接管高为 `72`，X 边柄仍命中，解除后首帧为 `180` 且 Aspect 锁标恢复。父组槽位冲突时 `320×90`、位置受组控制，高依赖时 `320×90`、作者位置可移动；解除首帧两者均恢复 `400×225`、四锁标和禁用内部移动。目视抽检 `height-first` 与 `height-recovered`，可由文字、普通方柄和锁定菱形区分。 |
| AR-UE-04 · Scene 恢复与事务 | **通过。** 坏档和结果溢出恢复 `320×90` 及八个实际可命中的缩放柄，缺父框同样恢复基线尺寸与缩放柄。合法零尺寸为 `0×0`，`(407,303)` 命中 `Recover([true,false])`，锁标 `(407,293)` 无命中。屏幕根 `800×600` 由 Viewport 接管，世界根 `320×180` 的 X 边柄实际命中，Y 锁标无命中。`ar-ue-04-{mode,ratio}-{undo,redo}.png` 分别显示模式撤销／重做 `400×225` ↔ `533.333×300`、比例撤销／重做 `533.333×300` ↔ `600×300`。四帧均恢复相应父框提示及四锁标，锁定点和内部移动均无命中。 |

### 复跑与证据

- 独立执行 `& $editor --nographics --verify-canvas-aspect-ratio-fitter-authoring $out/authoring`，退出 `0`，172 条检查、35 帧。`$editor` 取最终交接的 `editor.path`，`$out` 使用新目录。本轮原始产物在 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-aspect-ratio-fitter/task_54419eec/review-e113df3/`。`authoring/editor-authoring-report.json` SHA-256 `02385f1f5a53f993b38af000bf2827afb4ae686100ed407ded26646cb0669407`，与 QA 报告逐字节一致。
- `python -` 独立对账焦点、26 条 Scene 记录及 35 帧，退出 `0`。`visual-audit.json` 记录每帧 SHA-256、像素差异框和实际探针，SHA-256 `082238b9380677eae4c312fc20b3f9ffc21f3620bffcf30d7f4fb584f37d3b1f`。与 QA 同候选帧比较，7 张整帧一致，另 28 张差异仅落在 Console 时间戳区域 `(255,502)–(276,571)`，Inspector 和 Scene 像素一致。
- 发布回归复用最终 QA 签收，双端 21 场景、42 次宿主运行、150 帧通过。已修正旧档对照，8 对同宿主帧均 `0 LSB`，Editor 真实 Wheel 路由与偏移已验证，Auto Layout L15 退出 `0`。见最终交接目录 `acceptance.json`、`history-comparison.json`、`legacy-editor-routing/` 与 `l15.log`。
