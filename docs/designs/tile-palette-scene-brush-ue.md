# Tile Palette 与 Scene 画笔 UE

任务 `task_055ecbe4` · Phase 2C · 设计完成，待实现后离屏走查。

首版工作流是创建矩形 Grid 及 Tilemap，从 Project 的 Sprite 创建 Tile，选择目标层后在 Scene 2D 绘制、擦除和取样。几何、瓦片身份、分块与场景事务遵循 [Tilemap 技术规格](tilemap-grid-and-rendering.md)。停靠、行高、焦点和窄栏处理沿用 [Canvas 编辑器 UE](canvas-2d-editor-ue.md) 与 [Sprite Editor UE](sprite-atlas-pixel-perfect-ue.md)。

## 1. 创建、选层与选资产

| 入口 | 编辑器行为 |
| --- | --- |
| `GameObject > 2D Object > Tilemap` | 选中有效 Grid 实体时在其下创建 Tilemap 子层。其余情况创建新 Grid 与首层。新 Grid 使用 Rectangular、`1×1` 单元，新层使用单位局部 TRS、`Default` 排序层和 Order 0。整组创建只占一条撤销记录。 |
| `Window > General > Tile Palette` | 打开或聚焦唯一的 `tile_palette` 页签。首次与 Project 同组，沿用移停、关闭、布局恢复和 `Shift+Space` 最大化。创建 Tilemap 后打开 Palette 并切到 Scene 2D，选中新层，键盘焦点留在 Scene。 |
| Palette 的 `Target Layer` 和 `+ Layer` | 下拉列出场景内 Tilemap，按 Hierarchy 顺序以 `Grid / Layer` 分组。选层会同步 Hierarchy；`+ Layer` 在当前 Grid 创建子层并选中它。无可用 Grid 时提供 `Create Tilemap`，走同一创建命令。 |
| Project 的 Sprite 或 Sprite Editor 中选中的子图 → `Create Tile…` | 使用现有项目内位置选择器与文件名输入生成 `<Name>.tile.ron` 和同名 `.meta`。确认前显示源图、子图名与 ID。源图资产选整图（ID 0），子图入口用其现有稳定 ID。取消关闭弹窗。 |
| Palette 的 Tile 列表与 `Ping` | 列表随项目资产索引更新。按名称或项目相对路径筛选，从缩略图或列表行选择 Tile。当前选择显示名称和来源，`Ping` 在 Project 定位同 GUID 的 Tile 文件。 |

- `Target Layer` 是写入目标。Inspector 的 `Sorting Layer`、`Order in Layer` 和 `Color` 控制整张层的绘制，使用已有 Sprite 控件。Grid Inspector 显示 Rectangular 与单元 X/Y，两轴须有限且大于 0。移动、旋转、缩放通过 Grid 的 Transform 编辑。层本身显示单位局部变换说明。
- Hierarchy 选中另一张 Tilemap 时切换目标。选中 Grid 时仅切换分组，等待显式选层；选中其他场景对象时解除画笔。Project 的资产检视保持目标层。删除、禁用、失活或换场景后清除失效目标，界面给出原因，等待显式选层。相同名称用完整 Hierarchy 路径和稳定实体身份定位。
- Tile 的选择按 GUID 记忆。移动资产后更新标题与路径，筛选只影响列表可见性。已选 Tile 被筛选隐藏时，选择区显示 `Selected tile is filtered out` 和 `Clear Filter`。Tile 失效立即阻止 Paint。新建成功后列表选中新 Tile，状态同步到 Palette，Scene 仍等待用户显式激活工具。资产写入或重名冲突时留在弹窗，显示可修改的路径并保留之前的选择。

## 2. 布局与焦点

```text
┌ Hierarchy ────────┬ Scene · 2D ─────────────────┬ Inspector ───────┐
│ ▾ Grid            │ [View][Move]…   [2D][Grid]  │ Grid / Base       │
│   ▸ Base          │ [Tile Brush ▾]  Base        │ ▾ Tilemap         │
│   ▸ Front         │ ┄┼─┼─┼─┼┄  块边界            │   Enabled  [✓]    │
│                   │  ├─┼─▣─┤   当前格            │   Sorting [Default]│
│                   │ ┄┼─┼─┼─┼┄                   │   Order       -1  │
├ Project │ Tile Palette │ Console ───────────────┴──────────────────┤
│ Target Layer [Grid / Base ▾] [+ Layer]   [Paint][Erase][Pick]        │
│ [ Search Tiles                             ]  [Clear]              │
│ [ ▧ Red   ] [ ▧ Blue  ]                 Red · Swatches / #3 [Ping] │
└────────────────────────────────────────────────────────────────────┘
Status Bar   Base · Paint · Cell (-1,-1) · Chunk (-1,-1)
```

Palette 和 Scene 分别按自身内容区宽度选择布局。

| 可用逻辑宽度 | Palette 排布 | Scene 工具 |
| --- | --- | --- |
| ≥ 420 px | 层选择与三工具同行；搜索在下一行；下方为带缩略图的栅格，选中项来源和 `Ping` 在详情区。 | 现有 Scene 两组工具保持各自的换行规则。Tile Brush 模式与目标带独占一条紧凑行。 |
| 260–419 px | 层与 `+ Layer` 同行，工具另起一行。瓦片改用 22 px 单列列表，详情在列表下；名称可省略。 | 工具改成 `Tile Brush ▾`，下拉包含三模式；当前模式与层名可从 Status Bar 读全。 |
| 200–259 px | 层选择、工具、搜索分行。无结果按钮、错误原因与恢复动作可折行，列表和内容纵向滚动。 | Tile Brush 行仍位于 Scene 内容图像之上；工具、提示互不遮挡。先缩短层名，工具可点击。 |

Palette 使用现有深色面板、细分隔与 28 px 页签，交互焦点用粉色描边。工具图标与文本使用同一命中节点，纯装饰节点沿用 `::` 命名，确保点击缩略图或图标可冒泡到控件。200 px 时搜索框、模式、当前层和恢复动作均可通过键盘或滚动抵达。长名称在悬停或键盘聚焦时展示完整层路径／资产路径。

- Palette 的 `Tab / Shift+Tab` 顺序为目标层、创建层、工具组、搜索、Tile 列表、详情动作。方向键移动列表焦点，Enter 或 Space 选中，滚动让焦点可见。激活 Paint／Erase／Pick 后同步 Scene 工具，选择 Tile 或输搜索词时保留当前焦点。切换到 Project 页签不撤销已经明确激活的 Scene 工具，关闭 Palette 或退出 Scene 2D 时解除激活。
- 只有编辑态、可见的 Scene 2D 内容区、有效层和已激活 Tile 工具可接收画笔。带焦点的搜索、数值输入和菜单优先消费按键；弹层或文本编辑打开时，首次点击 Scene 关闭或完成编辑并聚焦，下一次按下才可起笔。Scene 工具栏、选层弹层、Game 以及其他 Dock 面板均为不可起笔区。
- Tile 工具作为 Scene 的独立模式，与 Transform 及 RectTool 互斥。现有编辑器快捷键沿用其作用域。中键、Space + 左键与滚轮继续负责 Scene 平移或缩放，导航时隐藏当前格预览，手势完成后恢复画笔。右键沿用 Scene 上下文菜单。Play／Pause 时工具可查看、按钮禁用，显示 `Tile editing is available in Edit Mode`。Stop 恢复编辑态图层与数据，明确点选工具后重新激活。

## 3. Scene 网格、画笔状态与事务

```text
Scene · 2D      [Tile Brush: Paint ▾]  Grid / Base
         -17       -16               -1        0               15    16
     ┄─────╂────────┬─────────────────╂─────────┬────────────────╂─────┄
  y=-1    [░][░][░][░] …             [░][░][░][░] …             [░][▣]
           ╂  16 格块边界               ╂         预览笔划           ╂  当前格
Status Bar   Paint in progress · 34 changed cells · 4 chunks · Esc cancels
```

- 从 Scene 的内容矩形获取指针，按 DPI 转到渲染坐标后构造编辑相机射线，与目标 Grid 平面求交。格计算和高亮共用 Tilemap 的 Grid 逆变换与 `floor`，绘制四角使用同一正向变换。覆盖平移、绕 Z 旋转、非均匀缩放、镜像及负坐标，整数格边界归右／上侧。平行、越界或无有效交点时移除目标格轮廓。
- 有效目标层的普通格线用中性细实线，每 16 格的块边界用虚线。按 Scene 实际可见范围裁剪；单元投影窄于 8 逻辑像素时收起普通格线。现有 `Grid` 开关控制整片格线，当前格轮廓和笔划仍可反馈。叠加层在 Scene 世界画面之上、工具栏之下，只在 Scene 内渲染且装饰节点透传命中。格与块坐标显示在 Status Bar。

| 模式或状态 | 指针反馈与结果 |
| --- | --- |
| Paint 悬停 | 橙色实线包住整格，半透明瓦片使用同一源图／切片、几何和乘色。鼠标进入有效格才显示。缺选择时轮廓使用中性线，状态栏给出 `Select a Tile to paint`。 |
| Erase 悬停 | 橙色框和斜杠。擦除占用格时预览移除，包含失效格。擦空格显示 `Empty cell` 并保持原数据。 |
| Pick | 青色角标和吸管图标。仅在当前目标层采样，即使更高层遮挡。单击有效格更新 Palette 选择并保留 Pick；单击空格清空 Tile 选择。单击失效格打开该引用诊断。 |
| 按住拖动 | 锁定场景代际、Grid 变换、目标层、工具和 Tile；每段用上游指定的整数 Bresenham 补齐格子。重复走格只留一次原值，以最后拟写值作结果。预览显示变化格、涉及块数，覆盖格以新内容预览。 |
| 指针离开内容区 | 保留已采集预览，断开插值链。重新进入从新格开始，离开区间不连线；有捕获且窗口仍聚焦时，在内容区外释放也可提交已采集格。 |
| 左键释放 | 用一次 `PatchTileCells` 原子提交整笔，Status Bar 显示 `Painted N cells · C chunks` 或 `Erased N cells · C chunks`。无变化时无撤销项和脏标记。擦空一块即时回收。 |
| Esc／窗口失焦／Play／换场景／层或网格变化 | 清除预览，释放本次指针捕获，反馈 `Stroke canceled` 并在适用时附原因。写入前校验每格原值和身份；有冲突时整笔取消，状态提供 `Layer changed · paint again`。 |
| 撤销／重做 | 活跃笔划的 `Ctrl+Z` 先取消预览，已存在的场景历史保持；提交后 `Ctrl+Z / Ctrl+Y` 一次作用于整笔。恢复格、块和 Scene 画面，编辑文档的 Undo History 显示 `Paint Tiles` 或 `Erase Tiles`。 |

Pick、悬停、改变工具和变更筛选无场景事务。笔划结束前锁定图层、工具和 Tile 选择；场景换代或锁定引用失效时取消整笔。显式保存只写已提交数据。当前没有笔划时，Esc 退出 Tile 工具并保留层与资产选择。删除层后执行撤销可恢复父关系、格数据及排序。用原目标实体身份重新定位后，画笔等待显式激活。

## 4. 空态与错误恢复

| 状态 | 面板提示与可执行动作 |
| --- | --- |
| 空场景／没有 Tilemap | Palette 显示 `No Tilemap in this scene` 与 `Create Tilemap`。Scene 继续普通编辑；创建后在 Hierarchy 展开并选择首层。 |
| 目标层存在但为空 | 显示 `0 cells` 与当前层名。有已选 Tile 时可以直接绘制，Erase／Pick 提示空格。 |
| 没有 Tile／搜索无结果 | 显示 `No Tiles yet` 与 `Open Project`，说明可从 Sprite 创建。搜索无结果时显示 `No matching Tiles` 和 `Clear Filter`。保持层选择，擦除和取样仍按当前格工作。 |
| 层停用／祖先失活 | 下拉保留条目并标注原因。若是当前目标，取消预览且停止画笔，提供 `Select Layer` 定位 Hierarchy。恢复启用后显式选择目标。 |
| 父级无 Grid、层局部 TRS 非单位、Grid 变换无效 | Status Bar 和 Inspector 显示具体原因。无父 Grid 时通过 Hierarchy 重新挂到 Grid；层局部 TRS 异常提供 `Reset Local Transform`，走可撤销事务；Grid 倾斜、退化或剪切时使用 `Select Grid` 定位源 Transform。格数据保持可保存。 |
| Tile 文件／侧车、源图／子图失效或 GUID 冲突 | 已放置格保留并显示整格洋红。Pick 后在 Palette 置顶失效引用，列出 Tile GUID、路径、原因；涉及源图时补充 Sprite GUID 与 Slice ID。可 `Ping` 找到仍存在的资产，用现有 `Reimport` 或恢复配对文件。恢复同 GUID 后自动刷新；若路径被其他 GUID 占用，先恢复原资产身份。Paint 禁用，Erase 可清格，也可另选有效 Tile 覆盖。Console 对同一持续错误去重。 |
| 图集页缺失或过期，源图可用 | 当前瓦片正常显示与绘制，详情区注明 `Source Sprite fallback`，可前往图集 Inspector 重烘焙。关联刷新后状态消失，已放置格的 Tile GUID 与切片 ID 保持。 |

## 5. 无窗口走查

实现后使用同一集成提交的 Release Editor 和 [上游固定夹具](tilemap-grid-and-rendering.md#61-固定夹具)。复用 `--verify-tilemap-editor`，在其输出下增加 `ue/` 截图、控件边界和用例结果。验证器按独立子目录复制夹具，使用 UiTree 的实际命中及编辑器鼠标、键盘与文本输入路由。仅固定几何与故障注入允许直接准备场景副本。Scene 取点用当前编辑相机投影，Player 的 `320×180` 采样坐标用于运行时渲染复核。

```powershell
# 从已构建的固定 Release 候选工作树运行。
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/tilemap-grid/ue' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null
git rev-parse HEAD | Set-Content "$proof/commit.txt"
$editor = '.\target\release\me-editor.exe'
Get-FileHash -Algorithm SHA256 $editor | Format-List | Out-File "$proof/editor-sha256.txt"
& $editor --nographics --verify-tilemap-editor "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor.log"
if ($LASTEXITCODE -ne 0) { throw "Tilemap editor verification failed ($LASTEXITCODE)" }
```

| 编号 | 模拟步骤 | 通过判据与证据 |
| --- | --- | --- |
| TP-01 创建与停靠 | 空层级用创建菜单建 Grid 与 Tilemap，再选 Grid 添加子层，按顺序撤销／重做。关闭 Palette 页签并从 Window 菜单重开，模拟 `Shift+Space` 最大化与还原。 | 新 Grid＋首层仅一条事务；再次添加只多一个子层。核对默认值、Scene 2D、Hierarchy 选择和唯一页签。 |
| TP-02 Tile 来源 | 在夹具中从 `Swatches.png` 创建整图 Tile，从 Sprite Editor 的蓝切片创建子图 Tile。再次用现有文件名，随后取消。筛选、键盘选择、Ping。 | 两份配对资产分别使用切片 ID 0、7；重名反馈保留原文件与选择。缩略图、来源、搜索和定位正确。 |
| TP-03 目标层及取样 | 选择 Base 的 `(15,0)` 使用 Pick，再切 Front 取同一格，最后取样 Front 的 `(1,1)` 空格。 | 先选蓝 Tile、后选红 Tile，空格清空选取；Pick 模式保留。格数据、脏标记和撤销栈无写入。 |
| TP-04 Scene 坐标 | 用 `(3,5)` 平移、`+90°` 旋转、`(2,3)` 缩放 Grid。将指针投影到世界点 `(1.5,4)`；镜像 X 后改用 `(1.5,6)`。另测单位 Grid 的 `(-0.125,0.5)` 与 `(0,0.5)`。 | 前两者均命中 `(-1,0)`，后两者依次命中 `(-1,0)`、`(0,0)`。四角轮廓与实际格一致。平行、超界或无有效交点无目标。记录格／块坐标和截图。 |
| TP-05 跨块绘制 | 在干净 Base 上选红 Tile，Scene 从 `(-17,-1)` 左键按下，直接移动到 `(16,-1)`，抓预览后释放。模拟 Undo／Redo。 | 释放前显示 34 格／4 块且格数据、历史保持；释放后写 34 格、增加四个块、恰一条事务。撤销释放四块，重做恢复。 |
| TP-06 擦除与覆盖 | TP-05 后擦 `(16,-1)`，重复擦同一空格。将 `(-17,0)` 从蓝覆盖为红，再撤销。 | 末格擦除回收块 `(1,-1)`，重复擦无历史变化。红覆盖、Undo 恢复蓝；原值记录准确。 |
| TP-07 出界与复入 | 空行 y=2 按下 x=-3、移至 x=-2，再离开 Scene 内容区；从 x=2 进入并移到 x=3，离开并在焦点保持时释放。 | 只提交 x=-3、-2、2、3 四格，间隙保持空白，且只占一条事务。抓取出界与释放图。 |
| TP-08 取消与冲突 | TP-05 的释放前分别注入 Esc、窗口失焦、开始 Play、场景换代、关闭目标层、改 Grid 矩阵及提交前原值冲突，每项从独立副本开始。另测活跃笔划的 Ctrl+Z。 | 预览清空且捕获释放，取消笔划零事务、零格写入。原值冲突保留外部改动；Undo 取消笔划后上一条已提交历史仍在。 |
| TP-09 失效和恢复 | 使用上游三组失效副本，分别移除 Tile、切片、生成页。取样失效格，试 Paint 和 Erase，恢复配对文件或重烘焙。 | Tile/切片失效时洋红格保留，诊断身份正确且去重，禁止新刷写但可擦除；同 GUID 恢复后未擦格还原颜色。仅缺页时保持红色、正常绘制，显示回退提示。 |
| TP-10 空态与坏层 | 开空场景，创建空层；搜索无结果并清除筛选。随后在独立副本为层注入非单位 TRS，点 `Reset Local Transform` 并撤销。 | 空场景创建入口和空层格数可见。清除筛选后恢复列表。无效层给出原因、画笔被阻止，修复后可显式选层继续绘制，Undo 恢复故障状态且格数据完整。 |
| TP-11 窄栏与焦点 | 在 1600×900、1024×720、880×640 以 Default／2 by 3 开 Palette，模拟分隔条调整至 200 逻辑 px。用 Tab/方向键选瓦片，输入搜索后点 Scene；测试工具栏、Game 和 Space + 左键导航。 | 核对截图与控件矩形，操作可达且无横向裁切或重叠。搜索居焦时按键进入文本，首次离开仅移焦，只有 Scene 合法起笔区触发绘制；导航不写格。 |
| TP-12 保存重开与 Play | TP-05、TP-06 后保存重开，核对层数据、侧车和 UI 选择。开始 Play、Pause 期间试画，Stop 后再次选择 Paint。 | Base 40 格、8 块，Front 1 格、1 块，身份和侧车字节一致。播放时写入被挡，Stop 恢复格与历史；选工具后可继续编辑。 |

每项记录候选全哈希、图形后端、窗口尺寸、逻辑缩放、输入坐标、控制命中、事务数和相关截图。未通过断言时退出非零。真实键鼠的跨窗捕获／释放、Alt+Tab、物理分隔条调整、中文 IME 与混合 DPI 单独登记，在独立会话验证。正式台账保留结论和临时产物路径。[测试台账](../testing-batches.md)
