# Canvas 脚本命中栈

## 1. 接口

在有效脚本回调中，`ME` 与 `ctx` 共用以下 `ScriptHostApi` 接口。适用于 Editor Play、Native Player 与 Web Player 的主 Game 视图。

```ts
export type CanvasRaycastHit = Readonly<{
  entity: EntityId;
  canvas: EntityId;
  interactable: boolean;
}>;

raycastCanvasAll(screenPoint: readonly [number, number]): readonly CanvasRaycastHit[];
```

- 输入是宿主客户区的物理像素，左上为原点，X 向右，Y 向下，包含 Game slot 偏移。Web 宿主先将 CSS 坐标换为物理像素。查询沿用指针路径的视口换算、分数像素及边界判定，无额外 DPR 乘法或舍入。
- 参数须为恰好两个有限数值的数组，转换为宿主 `f32` 后仍须有限。缺参、错误类型、视口外点、无有效发布和无命中均返回 `[]`。有效回调内的参数失败不抛异常、不写日志，也不影响已暂存操作。回调作用域及令牌检查沿用现有 SDK。
- 输出按最前到最后排列，每个通过判定的节点返回一条。 `entity` 是实际命中的节点，`canvas` 是所属根。两个句柄都使用 SDK 的 `{lo, hi}` 格式，保留实体代次。`interactable` 取同帧 `CanvasHitDetail.interactable`，表示该节点按当前拾取规则是否具备可交互接收者。纯 Graphic 可以命中且返回 `false`。父子分别通过判定时各占一条，共用接收者也不合并。每次返回独立的只读数组和结果对象。
- 查询覆盖该视图收到的 Overlay、Screen Space Camera 和 World Space Canvas。范围以普通 Canvas 指针拾取为准。Scene 预览、辅助 RenderTexture 视图、3D 场景遮挡测试、下拉浮层的专用路由及捕获状态均不参与查询。

## 2. 命中与排序

从同一版 `CanvasFrame` 的 `nodes` 逆序遍历。把 `hit_test_detail_filtered` 现有候选遍历和单节点判定提为共享路径。指针仍按原有谓词取首个通过的节点，脚本使用全包含谓词收集全部通过的节点。按同一点对同一完整快照调用时，脚本首项的 `entity`、`canvas`、`interactable` 与 `hit_test_detail` 完全相等。两者都无项时对应 `[]` 与 `None`。指针事件随后仍可按控件祖先、文本、弹窗或捕获规则路由。

1. **投影与裁剪。** 复用各 Canvas 根的已呈现相机、可见域、视锥和现有命中几何。沿用 legacy 与像素对齐分支、节点本地逆变换、`RectMask2D`、滚动裁剪、`UiMask` 与图片 alpha 命中。四个条件 `in_view`、`in_frustum`、`in_rect`、`in_clip` 均须成立。矩形边界由对应指针分支决定，例如目标像素矩形左上包含、右下排除。
2. **候选与屏蔽。** 保留独立控件候选、Graphic 的 Raycast Target、富文本链接及文本屏蔽、滚动条手柄排除与滚动条热区规则。纯 Image 关闭 Raycast Target 后不入栈。自身或祖先禁止激活的节点不参加布局。有效 `CanvasGroup.blocks_raycasts=false` 的候选不入栈，沿用 `ignore_parent_groups` 的解析结果。有效 `interactable=false` 的控件若仍命中，则留在栈中并标记 `false`。现有指针仍由该首项屏蔽后层，脚本继续列出后层。
3. **根顺序。** `prepare_geometry` 已按绘制方向稳定排序。依次比较相机呈现顺序升序、模式 World → Camera → Overlay、`sorting_order` 升序、World 根的相机前向深度降序。Overlay 的相机序号为最大值，Camera 和 Overlay 的根深度键为 0。完整键相等时保留 `CanvasHierarchy.active_preorder`。脚本直接消费发布后的顺序，不按射线交点距离另排。
4. **树内顺序。** 每根按父在前的层级前序追加节点，嵌套 Canvas 按独立根处理。同层按 `SiblingIndex`（缺省取 ECS 索引）、`SiblingOrdinal`（缺省排在已有值之后）、ECS 索引依次升序。逆向拾取后，后追加的共面节点在前。完整根键相同也按这一层级前序的逆序输出。禁止使用哈希容器遍历顺序或脚本句柄字面值重新排序。

## 3. Game 快照

- 复用正常 Game 布局的既有发布点。与该次正式布局一同发布不可变拾取数据，保留节点顺序、投影、命中几何、裁剪、图片 alpha、文本链接和控件候选数据。沿用 `me-ui-bridge → me-script` 依赖方向，由桥接层发布共享引用及查询入口。拾取所需数据在发布时固定。脚本调用时只读该引用和传入的点。
- 在脚本回调入口锁定最近一次有效正式发布。同一回调的查询使用同一版。暂存写入以及已提交但尚未进入新发布的变更均不可见。`forceUpdateCanvases()` 的临时几何只供该规格定义的矩形与转换 API 使用，命中栈继续读取正式发布。实体在正常帧重建前被销毁时，旧发布仍可描述原命中，返回原代次，绝不解析为重用同一索引的新实体。换版后以新快照为准。
- 首次有效发布前返回空。退出 Play、场景或主表面替换、视图身份变化、slot 或目标尺寸或 DPR 变化、视口无效时，沿同一 Game 视图生命周期撤销旧版本。面向新视图分派回调前须完成撤销。下一次完整且匹配当前视图的正常布局才恢复查询。旧尺寸的延迟布局、编辑器 Scene 与辅助视图均不得覆盖。缓存键至少区分运行世界、场景、主视图及其视口参数。
- 查询不重跑布局、不加载资源、不读当前 ECS 组件、不消费输入、不改焦点或捕获、不派发事件、不写暂存队列。命中栈无持久化字段。

| 现有相对路径 | 核对点 |
| --- | --- |
| `crates/me-ui-bridge/src/canvas.rs`、`canvas_nodes.rs` | `hit_test_detail_filtered`、`local_at`、根排序与节点追加。后一文件在同一目录。 |
| `crates/me-ui-bridge/src/canvas_input.rs`、`canvas_pointer.rs` | 正常 Game 布局在 `relayout_tracking_owners` 末段发布坐标快照，指针在选出原始命中后路由。后一文件在同一目录。 |
| `crates/me-ecs/src/hierarchy.rs`、`crates/me-ui/src/rect_layout.rs` | 同级顺序键、窗口点到渲染目标的转换。 |
| `crates/me-script/src/sdk_behavior.d.ts`、`host_api.js`、`host_api/staging.rs`、`host_api/dispatch.rs`、`host_api/web_dispatch.rs` | 核对现有坐标查询的 SDK、回调快照与 QuickJS/Web 调度。本表后四个文件均相对于该 `src/` 目录。交付基线未暴露命中栈入口。 |
| `crates/me-editor/src/game_input.rs`、`crates/me-player/src/canvas.rs`、`crates/me-web-player/src/runner/frame.rs` | 核对三个宿主的主视图布局与视口入口。坐标与同步刷新契约见 [坐标转换](canvas-script-coordinates.md) 和 [强制布局刷新](canvas-script-layout-flush.md)。 |

## 4. 独立验收真值

各行重新建立夹具。默认主视图为 Overlay，Game slot 为 `(24,40,320,200)`，目标为 `640×400`，DPR 为 2，`ConstantPixelSize.scale_factor=1`，关闭像素吸附。夹具矩形以 slot 左上为原点，用物理窗口像素书写。用左上锚点和 pivot 布置 Overlay 节点，按此配置其布局单位与 slot 像素一一对应。默认矩形 `R=(40,30,100,60)`，默认输入 `P=(84,90)` 对应 slot 内 `(60,50)`、目标 `(120,100)`。未注明类型的命中节点为开启 Raycast Target 的纯 Image，背景与结构节点不具备独立命中资格。用夹具中的符号绑定完整实体句柄，`canvas` 逐项等于所属根。除用例中明确指定的可交互按钮外，`interactable` 均为 `false`。

| 用例 | 夹具与操作 | 预期栈 | 同版指针首项 |
| --- | --- | --- | --- |
| CRA-01 遮挡 | 根 `R0` 与 `R1` 的 `sorting_order` 分别为 −1 和 4。 `R0` 有 L，`R1` 有 M、H，其 sibling index 为 1、2。全部使用 R，查询 P。 | `[H,M,L]` | H |
| CRA-02 相同根键与同级键 | 两根 `R0/R1` 的根排序键相同，根 sibling index 均为 5，ordinal 为 1／2，按 R1、R0 的顺序创建。 `R0` 有 L，`R1` 有 A、B、C，同级 index 均为 7，ordinal 分别为 10、20、20。以 C、A、B 的顺序在新世界中分配递增 ECS 索引。全部使用 R，查询 P。 | `[B,C,A,L]` | B |
| CRA-03 矩形与滚动裁剪 | 同根 L、M、H 从后到前，皆覆盖 R。M 受最终裁剪域 `(40,30,46,60)` 约束，H 受滚动视口 `(40,30,20,60)` 约束。依次查询 `(79,90)`、P、`(110,90)`。 | `[H,M,L]` → `[M,L]` → `[L]` | H → M → L |
| CRA-04 禁用命中 | 同根从后到前为可交互按钮 L、`interactable=false` 的按钮 B、纯 Image I（Raycast Target 已关）、处在 `blocks_raycasts=false` 组内的 Image G、处在非激活祖先下的按钮 U。全部使用 R。查询 P 后左键按下再释放。另从独立初始状态把 B 改为交互开启并放入 `interactable=false, blocks_raycasts=true` 组再回放。 | 两次均为 `[B(false),L(true)]` | 两次均为 B，L 点击数为 0 |
| CRA-05 视口失效 | 主视图中仅 A。依次查询 P：首次发布前、正式发布后、将 slot 宽度改为 0 并撤销后、恢复旧尺寸但尚未正式发布、仅发布 Scene／辅助视图后、有效 Game 再发布后。 | `[] → [A] → [] → [] → [] → [A]` | 无 → A → 无 → 无 → 无 → A |
| CRA-06 空栈与无效输入 | 有效 Game 仅含 R 内的 A，依次传入 `(170,90)`（R 外且 slot 内）、`(344,90)`（slot 右边界）、`(164,90)`（R 右边界）、缺参、`[84]`、`[84,90,0]`、`["84",90]`、`[NaN,90]`、`[Infinity,90]`、`[1e100,90]`。末尾传入 `(64,90)`（R 左边界）。 | 前 10 次均 `[]`，最后 `[A]` | 前三点无，最后 A |
| CRA-07 正式发布与临时刷新 | 前层 T 同时具有 Image、关闭 Raycast Target 的 UiText 和纵向 PreferredSize 的 ContentSizeFitter。固定文本测量高度为每行 12，无额外间距。T 初始矩形为 `(40,30,100,12)`，后层 L 使用 R。暂存文本从一行改为两行，使 T 高度变为 24。依次在写入前、暂存后、同回调 `forceUpdateCanvases()` 后、下个回调但尚未正常发布、正常发布后查询 P。同步刷新须同时读到 T 的两行布局高度。 | `[L] → [L] → [L] → [L] → [T,L]` | L → L → L → L → T |
| CRA-08 图片 alpha | 同根 A 在 L 前，均使用 R。A 为无平铺、无填充裁切的普通 Image，使用最近邻采样的 2×1 alpha 数据，视觉左 0、右 255，阈值 0.5。分别查询 `(84,90)` 和 `(144,90)`。 | `[L]` → `[A,L]` | L → A |
| CRA-09 模式与相机排序 | 两台正交相机均呈现全目标。按 C0、C1 顺序叠加，C1 保留 C0 的颜色。每台相机正视其 Canvas，根平面处于有效视锥。布局使各 Graphic 投影覆盖目标中央的 `[240,400)×[160,240)`，查询窗口 `(184,140)`，即目标 `(320,200)`。C0 的 World 图元为 W8、W4，根排序键相同，根深度 8、4，另有 Screen Space Camera 图元 S0。C1 有 W1，Overlay 有 O。 | `[O,W1,S0,W4,W8]` | O |
| CRA-10 快照身份与独立返回 | 已发布 L 与前层 A。在查询后尝试改动返回对象，再次查询 P。回调之间销毁 A，由同索引新代次的 B 接替其矩形，但暂不发布。下一版正式发布后再次查询。 | `[A,L] → [A,L] → [A旧代次,L] → [B新代次,L]` | A → A → A旧代次 → B新代次 |

CRA-01 至 CRA-10 先按上表断言整栈，再对同一正式帧、同一点单独调用现有 `hit_test_detail` 核对首项。CRA-05 无有效帧阶段先断言没有可供指针使用的当前 Game 帧。CRA-06 非法参数只验证 SDK。预期栈由夹具的位置、属性与顺序直接写定，禁止从生产拾取、节点遍历、渲染快照或脚本返回值生成。CRA-04 的路由验证单独执行，所有查询阶段验证布局次数、事件计数与暂存写入数均无变化。

实现任务用共享拾取夹具验证完整矩阵，并让 QuickJS 与实际 Web WASM 通过同一 JS 回放检查参数、快照换版和句柄编码。Editor Play 与 Native Player 使用无头入口核对 Game 发布与视口撤销。可沿用 `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 的宿主回放结构。实际测试入口和命令由实现任务登记。
