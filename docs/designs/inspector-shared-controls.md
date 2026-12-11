# Inspector 通用控件实机基线与整改规格

任务 `task_42fa76f2`。范围包括 Inspector 的属性行、数值框、选择器、复选框、折叠头和消息行。三个样本共用同一套验收条件，组件各自保留字段语义和 Undo 事务边界。

## 基线配置

| 项 | 固定值 |
| --- | --- |
| QA Editor | `tmp/shared-release-candidates/c3a8a1b/me-editor.exe`，`c3a8a1b5778f799cfa8e289461358f918bc56848`，Windows x86_64 MSVC Release，默认特性 |
| Editor 实算 SHA-256 | `c9b5b9b50385339d677507963fd64475b25f21f79b97b3d32bc1f2e8190cd8b9`，匹配 `candidate.json` |
| 实机环境 | AMD Radeon RX 6800 XT，Vulkan，离屏 Editor。DPI 缩放 `1.0`（100%，1 逻辑 px 对应 1 图像 px）。两档都用编辑模式、英文界面、Default 布局 |
| 常规／窄栏 | Inspector 外栏 368／200 px。静态捕获视口分别为 `1600×900`／`873×900`，按原图分隔条确认左边界 `x=1232`／`673`。粒子内置回放另报内容区宽度，见 INS-05 |
| Unity 参考 | 本机 `Unity 2022.3.62f3c1`，`Unity.exe` ProductVersion 含修订 `1623fc0bbb97`。查阅 Unity 2022.3 LTS 手册的字段、折叠及依赖语义。下文像素为 MEgine 实测或整改目标 |

Unity 参考对齐四点。Transform 保留 Position、Rotation、Scale 和各自 XYZ。Sprite Renderer 保留对象选择、颜色、绘制模式和排序控制。粒子 Main 与其他模块分组，Prewarm 受 Loop 约束。Inspector 使用可展开的组件头。[Transforms](https://docs.unity3d.com/2022.3/Documentation/Manual/class-Transform.html) · [Sprite Renderer](https://docs.unity3d.com/2022.3/Documentation/Manual/class-SpriteRenderer.html) · [Main module](https://docs.unity3d.com/2022.3/Documentation/Manual/PartSysMainModule.html) · [Inspector](https://docs.unity3d.com/2022.3/Documentation/Manual/UsingTheInspector.html)

| 样本 | 场景和对象 | 常规／窄栏原图 |
| --- | --- | --- |
| Transform | Editor 启动内置场景，`HeroSphere`，普通实体 | `transform-368.png`、`transform-200.png` |
| Sprite Renderer | `assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron`，`GemWest_FlipX`，Simple。相同实体的缺图与停用副本 | `sprite-368.png`、`sprite-200.png`，另有 `sprite-missing-*`、`sprite-disabled-*` |
| Particle System 2D | `assets/particles-2d/scenes/Main.mscene.ron`，`MainEmitter`。静态图保留样本原值，交互由候选自带夹具驱动 | `particles-368.png`、`particles-200.png`，另有 `particle-replay/` 和 Prewarm 的 Loop 开关副本 `prewarm-*` |

## 整改与验收

统一以布局树的实际矩形判定命中、溢出和对齐，以原图判定文字、图标和可见焦点。对齐容差 ≤1 逻辑 px。表内的实测边线长度来自原图，包含圆角的实际控件宽度按布局树取值。组件头 28 px，常规输入行 24 px，复用 5 px 行间距和 8 px 小组间距。复选框可保留较小的绘制图形，整个点击区域至少 20×20 px。Tab 顺序按实际行从上至下，同一行从左至右。相邻控件的 1 px 基线差不改变其 Tab 顺序。聚焦轮廓或底色相对相邻颜色的对比度至少 3∶1。这里的数值是本次 MEgine 整改口径。

| 编号 | 复现与实测 | 共享控件 | 可判定的通过条件 |
| --- | --- | --- | --- |
| INS-01 | 选 `HeroSphere`，查看 Position、Rotation、Scale。368 px 时 Position、Rotation 和 Scale 顶边 `y=166/195/224`，行高 24，间距 5，X 输入起列一致。Scale 预留等比锁后，Y/Z 起列向左移 10／18 px。200 px 仍同排，Position 三个顶边的直段依次为 `9/8/9 px`，轴标可见而默认值不可见。Scale 还与链锁争用同一行宽。 | `prop_row`、Transform `vec3_row`、数值框、等比锁 | 常规栏三行标签及 X 输入左对齐，Y/Z 同列，三行均为 Scale 等比锁预留同宽槽。同行可用宽度容不下完整标签、三轴和锁槽时，改用 20 px 标签行与 24 px 数值行。锁随标签移至右端。内容区左右各保留 ≥8 px，三轴输入各 ≥54 px，轴间 ≥4 px。静止态实际数字（含 `0.4`、`0.75`、`0`）完整绘制，三个中心分别命中对应轴。|
| INS-02 | 选 `GemWest_FlipX`。368 px 时 Sprite、Color、Sorting Layer、Order in Layer 的左边线距栏左 126 px。Sprite→Color 与 Sorting Layer→Order in Layer 的顶边差均为 29 px，行高 24。200 px 时排序两个标签出现省略，Sprite、Color、Sorting Layer、Order 的顶边直段从 `165/226/226/156 px` 缩至 `45/103/103/39 px`。同宽 Mask Interaction 已换行，字段起点移到内容左边，表明可用全宽作为后备布局。 | `prop_row`、`field_box`、`picker_field`、同行增减和定位按钮 | 短标签沿用同一分栏。窄栏先为控件的值、边距和附属按钮预留空间，再用布局字体的实际字宽判断标签能否完整呈现。任一不足时，整项改成标签 20 px、控件 24 px 的两行组合。排序标签完整，Order 输入 ≥64 px，增减与 Locate 点击区 ≥20×20 px 且彼此无交叠。Sprite 文件名可省略，聚焦及悬停可取得完整值。|
| INS-03 | 普通实体复验时，依次点击 Transform 与 Sprite Renderer 的组件标题两次，检查子字段移除和恢复。冻结候选已实测静态展开态。对粒子展开 `Appearance` 后打开 Color Curve。候选在 358／200 px 内容区均可通过鼠标打开这一入口，弹层正反向遍历与键盘 Apply、Cancel 可达。静态基线中粒子组件头在 200 px 显示 `Particle Syste…`。 | `component_header`、`component_header_checkable`、模块折叠头、键盘焦点 | 点击标题或聚焦后按 Enter/Space 可独立切换一层。键盘到达标题后显示可见焦点。折叠后子控件从命中和 Tab 顺序移除，子级有焦点时转移至对应标题，展开后可重新到达首项。勾选、菜单与折叠各有独立命中区。粒子组件标题在 200 px 完整，或允许标题区域撑高至两行并保持勾选与菜单独立。|
| INS-04 | 粒子 Main 的候选原图，两档 Loop 关闭时 Prewarm 呈不可用，显示 `Enable Loop to use Prewarm.`。Duration 输入两档行高均 24。Loop 与 Prewarm 的边线顶边为 `y=413/442`，绘制高度均 16，顶边差 29 px。368 px 的 Play On Awake 与上方复选框同列，200 px 时选框落到标签下一行。保持 Prewarm 勾选，分别抓取 Loop 开、关的副本。两档的 22×20 px 勾选框取样区在可用与禁用间均为 0 像素差，用户需读提示辨认禁用。候选内置回放的三个视口下的 `PPW-UE-01..04` 检查都未通过 Prewarm 命中尺寸与纵向顺序的联合断言。该分支先测 360 再测 200，失败报告只给断言文案，不能单凭用例名前缀定位失败栏宽。 | 复选框绘制与命中、属性行、依赖提示 | 两档保持 Loop → Prewarm → Play On Awake；可用状态的 Prewarm ≥20×20 px，中心命中。Loop 关或 Trigger Only 开时保留已存勾选值，禁用样式可区分，点击、Space、Tab 均跳过其输入，作者数据和历史增量为 0。提示贴近该行并显示完整原因。|
| INS-05 | 候选回放在粒子 Burst Time 键入 `999` 后 Enter。常规回放实际内容区 358 px，Time/Count 各 `99×24 px`、同排，提示 1 行。200 px 时各 `103×24 px`，左右边对齐、上下两行，行间 5 px，提示 2 行。两档横向溢出 0，错误保留草稿与焦点，作者数据、Undo、Dirty 均不变。Escape 后重新点击，Tab 到 Count，Shift+Tab 返回 Time，均可命中。 | 字段组、错误消息行、数值草稿与焦点 | 两档均保留已通过的草稿、焦点和 Tab 行为。错误就近显示字段名和允许范围，窄栏整句换行，依附字段变化独立清除。修正后 Enter 提交一次，Escape 恢复最近有效值，同一控件处理确认与撤销，焦点、草稿和提示随同一字段更新。|
| INS-06 | 在两个宽度的 Sprite Renderer 副本中将 Sprite 指向不存在的资源。原图均显示红色选择器边线，直段分别为 `167/47 px`；日志确认 `missing Sprite source or sidecar`。`Enabled` 关闭的副本保留排序和颜色等字段，两档的 Sprite、Color、Sorting Layer 和 Order 输入边线与开启时逐像素同位。 | 对象选择器、错误消息、组件开关与字段禁用态 | 缺资源仍可操作选择器、更换或清空。两档都直接提供可读的错误类型和解决动作，长文件名完整可访问；更换有效资源后错误消失。Sprite Enabled 仅控制渲染开关，保留作者字段及其焦点路线。|
| INS-07 | 两档分别点击 Position X 与 Order in Layer，执行 Tab／Shift+Tab、Enter 和 Escape。对 Position X 输入 `-`，对 Order in Layer 输入 `999999999999`（超出 32 位有符号整数范围）。记录高亮可见性、焦点对象、草稿、提交值与 Undo 增量。冻结候选的普通实体对照 `Static Pivot` 在 360／200 px 均可点击 Position X，命中矩形为 `70×24`／`17×24 px`，进入 `InspectorNumber`，输入 `4` 确认后历史从 `(2,0)` 到 `(3,0)`，Undo 至 `(2,1)`，Redo 回 `(3,0)`。候选源码中，两个字段都先清除焦点再解析。非法值提前退出且无字段错误行，见下方复验范围。 | 数值框、键盘遍历、提交验证 | 点击进入目标并显示 caret；Tab/Shift+Tab 沿视觉顺序走，XYZ 顺序稳定，越出可见区自动滚入。Enter 的无效草稿保留输入和可读错误，提交值、Dirty、Undo 增量为 0。Escape 恢复最近有效值。有效值 Enter 只生成一次事务。|

普通 Transform 为必备组件，只含数值和编辑方式开关。组件启停与资源缺失状态不适用。等比锁只改变缩放编辑方式。Sprite 的 Simple 模式没有 Size 与 Natural Size，这两项的焦点、禁用和错误状态不适用。粒子 Prewarm 用于验证依赖禁用，Sprite `Enabled` 用于验证关闭渲染后仍能编辑。

候选自带的 Prefab 正对照 `PF-10.geometry_keyboard` 通过。Prefab 关联对象在 200 px 的 Transform 轴宽已达 58 px，Sprite 颜色、排序和 Revert 控件可命中。将两行向量布局推广至普通实体时，保留关联对象的 Revert 槽、Override 标记与既有焦点路线。证据见 `prefab-positive-control/summary.json`。普通 Transform 的候选对照见 `transform-positive-control/summary.json` 中的 `RJ-UE-04`。其中 360 px 是该回放的常规栏宽。`GemWest_FlipX` 的 Normal Scale 在 360 px 实测 Escape 取消后作者数据、Undo、Dirty 均不变，完成一次拖动只增加一个事务，Undo 和 Redo 恢复正确。证据为 `sprite-ui-control/summary.json` 的 `NL-09 sliders, Undo/Redo and save/reopen`。

## 复现与证据

从仓库根目录执行。原帧、日志、夹具副本、像素采样与 Unity 手册副本位于 `tmp/docs-artifacts/task_42fa76f2/`。静态图名称与上表一致。脚本中的 `$editor` 指向共享 QA 候选，`$out` 是一个新建的证据目录。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/c3a8a1b/me-editor.exe'
$out = 'tmp/docs-artifacts/task_42fa76f2-repro'
New-Item -ItemType Directory -Force -Path $out | Out-Null
Get-FileHash $editor -Algorithm SHA256
& $editor --engine-info
$samples = @(
    @{ prefix='transform'; entity='HeroSphere' },
    @{ prefix='sprite'; entity='GemWest_FlipX'; scene='assets/sprite-normal-lighting-2d/scenes/FlipRotation.mscene.ron' },
    @{ prefix='particles'; entity='MainEmitter'; scene='assets/particles-2d/scenes/Main.mscene.ron' }
)
foreach ($size in @(@(1600, 368), @(873, 200))) {
    foreach ($sample in $samples) {
        $capture = @('--capture-editor', "$out/$($sample.prefix)-$($size[1]).png", '--width', "$($size[0])", '--height', '900', '--dpi-scale', '1', '--layout', 'default', '--select', $sample.entity)
        if ($sample.scene) { $capture += @('--mscene', $sample.scene) }
        & $editor --nographics @capture
        if ($LASTEXITCODE -ne 0) { throw "Capture failed for $($sample.entity) at $($size[1]) px" }
    }
}
& $editor --nographics --verify-particles-2d-narrow "$out/particle-replay"
& $editor --nographics --verify-prefab-overrides "$out/prefab-positive-control"
```

缺图和停用副本复用 Sprite 抓帧参数，将 `--mscene` 分别指向证据目录中的 `sprite-missing.mscene.ron` 和 `sprite-disabled.mscene.ron`。前者替换 `GemWest_FlipX` 的引用，后者只将该组件的 `enabled` 设为 `false`。用 `python tmp/docs-artifacts/task_42fa76f2/measure-captures.py` 可重算 PNG 分隔与边线样点。粒子报告 `particle-replay/summary.json` SHA-256 为 `7ad7202b31df1c2f98b8db54139cdc46c1f839680fb7e4da03dd87793b22f717`。

用粒子抓帧参数重放 `prewarm-enabled.mscene.ron` 和 `prewarm-disabled.mscene.ron`，仍选 `MainEmitter`。两个副本均保存 `prewarm: true`，Loop 分别为开、关。执行 `python tmp/docs-artifacts/task_42fa76f2/measure-prewarm.py` 复核两档勾选框像素。报告 SHA-256 `1e04324d44ece1ac293505ee8c74c4a8a6bb2903381d856df9847651ebdcaf69`。

### 普通实体交互复验

冻结候选在三样本两档均有离屏图像。粒子错误草稿、曲线弹层、普通 Transform 的成功提交和 Prefab 关联对象的焦点来自各自的候选内置回放。两档 `HeroSphere` 的 Position X、`GemWest_FlipX` 的 Order in Layer 的非法输入、双向 Tab、组件折叠焦点回退和 Sprite 停用后的实际编辑，以及 Prewarm 的禁用点击与 Tab 跳过，需使用能运行普通实体探针的构建复验。

探针位于本地证据目录的 `shared_probe.rs`。在源码 `84ec4b3e9f2d7da4f03404a83905656436b6e9ed` 中，从仓库根目录复制探针到 `tmp/docs-artifacts/task_42fa76f2/`，在 `crates/me-editor/src/main.rs` 末尾临时引用模块，执行下列命令。首次运行在 `crates/me-render/src/sprite_shape_2d.rs:154` 报 `E0425`，退出 `101`，探针未执行。`me-base` 源码含该导出，需核对构建使用的依赖产物。重试在共享队列中取消，未进入编译。完整记录见 `source-probe.log` 和 `source-probe-retry.log`。共享验证单需提供同一 Windows x86_64 Release 候选及其 SHA-256，并在 100% DPI、368／200 px 输出上述普通实体交互报告和关键状态原帧。

```rust
#[cfg(test)]
#[path = "../../../tmp/docs-artifacts/task_42fa76f2/shared_probe.rs"]
mod audit_inspector_shared_controls;
```

```powershell
cargo test --locked -p me-editor --bin me-editor inspector_shared_controls_observations -- --nocapture
```

普通数值确认失焦的源码检查用 `git show c3a8a1b:crates/me-editor/src/inspector_actions.rs` 查 `commit_inspector_number`，用 `git show c3a8a1b:crates/me-editor/src/inspector_2d_actions.rs` 查 `commit_field` 与 `OrderInLayer`。复验时记录 `source-probe.json` 中的焦点、布局矩形、作者值和 Undo 差量，同时用整改候选抓取输入中的可见焦点和贴近字段的错误提示。
