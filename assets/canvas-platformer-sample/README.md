# 萤石矿脉 · Cavern Lantern

合入样例的纹理、图集、瓦片、动画与玩法脚本后，在仓库根目录布置项目并启动 Player。Editor 可从同一项目打开 [Main](scenes/Main.mscene.ron) 后进入 Play。

    python assets/canvas-platformer-sample/generate_scenes.py --stage-project tmp/docs-artifacts/canvas-platformer-sample/project
    me-player --project tmp/docs-artifacts/canvas-platformer-sample/project

生成脚本将清单放到项目根目录，并按其启动路径把样例布置到项目的 `assets/canvas-platformer-sample/`。原生瓦片索引从该资产目录读取 Tile 和 RuleTile。重复布置时使用另一个空目录。

| 操作 | 键鼠 | 手柄 |
| --- | --- | --- |
| 移动 | A / D 或左右方向键 | 左摇杆或 D-pad |
| 跳跃 | W / Space | South |
| 背包 | I / B 或顶栏 Bag | North |
| 暂停与设置 | P 或顶栏 Settings / Pause | Start |
| 界面聚焦与确认 | Tab / 方向键，Enter / Space | D-pad，South |
| 返回 | Escape | East |

拾取两枚萤石，在背包选择 **Infuse Lantern**，再跳至右侧祭坛。设置可切换洞穴环境光和火把硬阴影，也可重开本局。

## 实体别名与引用

两场景共用稳定 ID 和实体名。运行期通过实体名或解析后的引用访问，表内 ID 用于场景和验证对账。

| 稳定 ID | 实体 | 契约 |
| --- | --- | --- |
| 1 | MainCamera2D | 正交相机，320×180，16 PPU |
| 2 / 3 / 4 | Grid / BackWall / SolidGround | 1×1 本地网格，半米世界格距。SolidGround 为固定刚体、跨块轮廓与地形投影源 |
| 10 / 11 | Hero / Hero_Lantern | Hero 的 PlayerController 槽为 1，序列化字段为 `auto_replay`。玩法脚本使用 4.5 m/s 移速与 8.5 m/s 起跳速度。提灯外半径初值 2.5 |
| 12 / 13 / 14 / 15 | Crystal_1 / Crystal_2 / Goal_Portal / Portal_Light | 两枚水晶为活动触发器。解锁时激活 Goal_Portal，其子光源随实体生效。Portal_Spin 与 Hero 动画均使用目标槽 1 |
| 16 / 17 / 18 / 19 | GlobalLight2D / Cave_Torch / Shadow_Pillar / StageManager | 环境光初值 0.12，火把硬阴影初始开启。StageManager 脚本槽为 1 |
| 100 / 101 / 102 | HUD_Canvas / Modal_Backdrop / TopBar_Root | UiPanels 脚本槽为 1。全屏遮罩位于顶栏与弹窗下方，接收两者以外的指针命中 |
| 106 / 109 / 111 / 115 | Crystal_Text / Lantern_Text / Banner_Text / Bag_ReadyDot | 计数、提灯状态、阶段横幅及充能提示。充能字色 `#FBBF24FF`，通关横幅 `#34D399FF` |
| 200 / 210 / 211 / 212 | Inventory_Panel / Inv_Scroll / Inv_Viewport / Inv_GridContent | ScrollRect 引用视口 211 和内容 212。四个槽顺序为萤石、提灯、矿石、符文 |
| 203 / 222 / 240 / 243 | Inv_CountText / Inv_Slot_0_Count / Inv_DetailText / Infuse_Label | 背包计数、萤石内容、槽位说明和充能提示 |
| 300 / 302 / 306 / 308 / 315 | Settings_Panel / Set_Title / Toggle_CaveVis_Label / Toggle_Shadows_Label / Restart_Label | 设置面板、标题、开关文案和重开按钮文案 |
| 114 / 117 / 119 | Bag_Label / Settings_Label / Pause_Label | 顶栏长短文案与通关后菜单文案入口 |

Hero 在物理层 0，SolidGround 在层 1，触发器在层 2。Hero 的碰撞掩码为 6，接地射线只查询层 1（掩码 2）。`TriggerEnter2D` 由玩法层据实体名分发拾取和过关。

## Canvas 回调

`UiButton.on_click` 绑定 `ScriptCallback`。集成玩法桥把下列回调名传给 HUD_Canvas 槽位的 `onCanvasAction(ctx, action, source, count)`。按钮内部图标与文字均不参与射线命中。

| 按钮（稳定 ID） | 回调 |
| --- | --- |
| Bag_Btn（113） | `toggleInventory` |
| Settings_Btn（116） | `openSettings` |
| Pause_Btn（118） | `togglePause` |
| Inv_Close_Btn（204）、Inv_Done_Btn（244） | `closeInventory` |
| Inv_Slot_0…3（220、224、228、232） | `selectLumite` / `selectLantern` / `selectOre` / `selectRune` |
| Infuse_Btn（242） | `infuseLantern` |
| Set_Close_Btn（303） | `closeSettings` |
| Resume_Btn（312） | `resume` |
| Toggle_CaveVis_Btn（305） | `toggleCaveVisibility` |
| Toggle_Shadows_Btn（307） | `toggleShadows` |
| Restart_Run_Btn（314） | `restartStage` |

画布初始无焦点，Tab 从顶栏入口进入。背包打开后首选已启用的 Infuse_Btn，否则选 Inv_Slot_0。设置初始落焦 Toggle_CaveVis_Btn，上下循环可到达关闭项和页脚，页脚左右切换。模态互斥、关窗清焦、输入消费与仿真冻结由玩法脚本管理。顶栏按钮的布局最小尺寸为 64×36。

背包与设置的画布根布局将宽度限制到屏宽减 32。背包默认四列，Flexible Grid 由实际内容宽度求列数，ContentSizeFitter 提供滚动内容高度。UE 的紧凑模式在联调时根据视口切换 Bag / Set / Pause 文案并压缩横幅。内容宽不足四列时，可用列宽限制在 218 至 331 逻辑单位，使 Flexible Grid 排成两列两行。当前 RON 无视口断点属性，420–540 px 分屏的短文案和两列规则需要集成脚本／Canvas 桥补齐。

## 重生成与验证

    python assets/canvas-platformer-sample/generate_scenes.py
    python assets/canvas-platformer-sample/generate_scenes.py --check
    npm run check:asset-meta

`BenchmarkRun.mscene.ron` 的唯一序列化差别是 Hero 的 `auto_replay = true`。完整运行需要合入纹理、图集、瓦片、动画和玩法脚本。双端固定步对账、PS-01～PS-12 和 1440p 基准按正式规格在集成版本执行。
